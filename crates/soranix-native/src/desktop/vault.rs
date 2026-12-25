//! Keeps logins between starts. Windows encrypts them for the signed-in user (DPAPI), and Linux
//! keeps one master key in the desktop keyring (`org.freedesktop.secrets`, e.g. GNOME Keyring or
//! KWallet) and encrypts each login with AES-256-CTR + HMAC-SHA256. Where no keyring is running
//! (e.g. headless CI or macOS), logins stay in this process's memory.
#[cfg(not(windows))]
use soranix_core::error::{CoreError, CoreResult};
use soranix_core::storage::{load_locked_json, save_locked_json, SecretLocker};
use std::{path::Path, sync::Arc};

/// Whether logins survive a restart on this computer.
pub fn is_persistent() -> bool {
    #[cfg(windows)]
    {
        true
    }
    #[cfg(target_os = "linux")]
    {
        secret_service::master_key().is_some()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        false
    }
}

pub fn locker() -> Arc<dyn SecretLocker> {
    #[cfg(windows)]
    return Arc::new(dpapi::UserVault);
    #[cfg(target_os = "linux")]
    {
        if let Some(key) = secret_service::master_key() {
            return Arc::new(secret_service::KeyringVault::new(key));
        }
        Arc::new(Session::default())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    Arc::new(Session::default())
}

/// Write a secret of ours. Encrypted when a system vault is available; elsewhere as a private file.
pub fn save<T: serde::Serialize>(path: &Path, value: &T) {
    let persistent = is_persistent();
    let done = if persistent {
        save_locked_json(path, value, &locker(), true).is_ok()
    } else {
        serde_json::to_vec(value)
            .is_ok_and(|b| soranix_core::storage::write_private_file(path, &b).is_ok())
    };
    if !done {
        eprintln!("Could not keep the login in {:?}", path.file_name())
    }
}

/// Read one back. Older versions wrote plain files: those are locked the first time they are read.
pub fn load<T: serde::Serialize + serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let persistent = is_persistent();
    if persistent {
        if let Some(v) = load_locked_json(path, &locker()) {
            return Some(v);
        }
    }
    let old: T = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    if persistent {
        save(path, &old);
    }
    Some(old)
}

#[cfg(windows)]
mod dpapi {
    use soranix_core::{
        error::{CoreError, CoreResult},
        storage::SecretLocker,
    };
    use std::{ffi::c_void, ptr::null_mut};

    #[repr(C)]
    struct Blob {
        len: u32,
        data: *mut u8,
    }
    type Call = unsafe extern "system" fn(
        *const Blob,
        *mut c_void,
        *const Blob,
        *mut c_void,
        *mut c_void,
        u32,
        *mut Blob,
    ) -> i32;
    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            input: *const Blob,
            description: *mut c_void,
            entropy: *const Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
        fn CryptUnprotectData(
            input: *const Blob,
            description: *mut c_void,
            entropy: *const Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }
    const UI_FORBIDDEN: u32 = 1;

    fn run(call: Call, input: &[u8]) -> CoreResult<Vec<u8>> {
        let len = u32::try_from(input.len())
            .map_err(|_| CoreError::internal("Login data is too large"))?;
        let given = Blob {
            len,
            data: input.as_ptr().cast_mut(),
        };
        let mut out = Blob {
            len: 0,
            data: null_mut(),
        };
        // SAFETY: both blobs live through the call and `given` is only read. On success Windows
        // hands us `out`, a LocalAlloc block of `out.len` bytes that we copy and free once.
        unsafe {
            let ok = call(
                &given,
                null_mut(),
                std::ptr::null(),
                null_mut(),
                null_mut(),
                UI_FORBIDDEN,
                &mut out,
            );
            if ok == 0 || out.data.is_null() {
                return Err(CoreError::internal("Windows could not lock the login"));
            }
            let bytes = std::slice::from_raw_parts(out.data, out.len as usize).to_vec();
            LocalFree(out.data.cast());
            Ok(bytes)
        }
    }
    pub struct UserVault;
    impl SecretLocker for UserVault {
        fn is_available(&self) -> bool {
            true
        }
        fn encrypt(&self, plain: &[u8]) -> CoreResult<Vec<u8>> {
            run(CryptProtectData, plain)
        }
        fn decrypt(&self, locked: &[u8]) -> CoreResult<Vec<u8>> {
            run(CryptUnprotectData, locked)
        }
    }
}

#[cfg(target_os = "linux")]
mod secret_service {
    use aes::cipher::{KeyIvInit, StreamCipher};
    use base64::Engine;
    use gtk::{gio, glib, prelude::*};
    use hmac::{Hmac, Mac};
    use sha2::{Digest, Sha256};
    use soranix_core::{
        error::{CoreError, CoreResult},
        storage::SecretLocker,
    };
    use std::{collections::HashMap, sync::OnceLock};

    type Aes256Ctr = ctr::Ctr128BE<aes::Aes256>;
    type HmacSha256 = Hmac<Sha256>;

    const BUS: &str = "org.freedesktop.secrets";
    const SERVICE_PATH: &str = "/org/freedesktop/secrets";
    const DEFAULT_COLLECTION: &str = "/org/freedesktop/secrets/aliases/default";
    const SERVICE_IFACE: &str = "org.freedesktop.Secret.Service";
    const COLLECTION_IFACE: &str = "org.freedesktop.Secret.Collection";
    const ITEM_IFACE: &str = "org.freedesktop.Secret.Item";
    const SESSION_IFACE: &str = "org.freedesktop.Secret.Session";
    const TIMEOUT_MS: i32 = 2500;
    const MAGIC: [u8; 2] = *b"v1";

    static KEY: OnceLock<Option<[u8; 32]>> = OnceLock::new();

    /// Loads or creates the single 32-byte master key stored in the user's Linux Secret Service.
    /// Returns `None` when no unlocked keyring daemon is available (e.g. headless CI).
    pub fn master_key() -> Option<[u8; 32]> {
        if cfg!(test) {
            return None;
        }
        *KEY.get_or_init(fetch_or_create_key)
    }

    fn fetch_or_create_key() -> Option<[u8; 32]> {
        let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
        let session_reply = conn
            .call_sync(
                Some(BUS),
                SERVICE_PATH,
                SERVICE_IFACE,
                "OpenSession",
                Some(&("plain", "".to_variant()).to_variant()),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .ok()?;
        let session: glib::variant::ObjectPath = session_reply.child_value(1).get()?;
        let key = lookup_or_store(&conn, &session);
        let _ = conn.call_sync(
            Some(BUS),
            session.as_str(),
            SESSION_IFACE,
            "Close",
            None,
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            1000,
            gio::Cancellable::NONE,
        );
        key
    }

    fn attrs() -> HashMap<String, String> {
        HashMap::from([
            ("application".to_owned(), "soranix-native".to_owned()),
            ("purpose".to_owned(), "vault-key".to_owned()),
        ])
    }

    fn lookup_or_store(
        conn: &gio::DBusConnection,
        session: &glib::variant::ObjectPath,
    ) -> Option<[u8; 32]> {
        let search = conn
            .call_sync(
                Some(BUS),
                SERVICE_PATH,
                SERVICE_IFACE,
                "SearchItems",
                Some(&(attrs(),).to_variant()),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .ok()?;
        let unlocked: Vec<glib::variant::ObjectPath> = search.child_value(0).get().unwrap_or_default();
        let locked: Vec<glib::variant::ObjectPath> = search.child_value(1).get().unwrap_or_default();

        if let Some(item) = unlocked.first() {
            return read_item(conn, session, item);
        }
        if !locked.is_empty() {
            // Try non-interactive unlock; if the keyring demands a password prompt, stay in-memory.
            if let Some(item) = try_unlock_now(conn, &locked[0]) {
                return read_item(conn, session, &item);
            }
            return None;
        }

        // Ensure the default collection is unlocked before creating our key.
        let default_col = glib::variant::ObjectPath::try_from(DEFAULT_COLLECTION).ok()?;
        let _ = try_unlock_now(conn, &default_col)?;

        let new_key = rand::random::<[u8; 32]>();
        let encoded = base64::engine::general_purpose::STANDARD.encode(new_key);
        let mut props: HashMap<String, glib::Variant> = HashMap::new();
        props.insert(
            "org.freedesktop.Secret.Item.Label".to_owned(),
            "Soranix Vault Key".to_variant(),
        );
        props.insert(
            "org.freedesktop.Secret.Item.Attributes".to_owned(),
            attrs().to_variant(),
        );
        let secret = (
            session.clone(),
            Vec::<u8>::new(),
            encoded.into_bytes(),
            "text/plain",
        );
        let created = conn
            .call_sync(
                Some(BUS),
                DEFAULT_COLLECTION,
                COLLECTION_IFACE,
                "CreateItem",
                Some(&(props, secret, true).to_variant()),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .ok()?;
        let item: glib::variant::ObjectPath = created.child_value(0).get()?;
        let prompt: glib::variant::ObjectPath = created.child_value(1).get()?;
        if item.as_str() == "/" || prompt.as_str() != "/" {
            return None;
        }
        Some(new_key)
    }

    fn try_unlock_now(
        conn: &gio::DBusConnection,
        obj: &glib::variant::ObjectPath,
    ) -> Option<glib::variant::ObjectPath> {
        let reply = conn
            .call_sync(
                Some(BUS),
                SERVICE_PATH,
                SERVICE_IFACE,
                "Unlock",
                Some(&(vec![obj.clone()],).to_variant()),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .ok()?;
        let unlocked: Vec<glib::variant::ObjectPath> = reply.child_value(0).get().unwrap_or_default();
        let prompt: glib::variant::ObjectPath = reply.child_value(1).get()?;
        if prompt.as_str() != "/" {
            return None;
        }
        // Some Secret Service backends (e.g. KWallet/KeePassXC) return an empty list with
        // prompt "/" when the object was already unlocked.
        Some(unlocked.into_iter().next().unwrap_or_else(|| obj.clone()))
    }

    fn read_item(
        conn: &gio::DBusConnection,
        session: &glib::variant::ObjectPath,
        item: &glib::variant::ObjectPath,
    ) -> Option<[u8; 32]> {
        let reply = conn
            .call_sync(
                Some(BUS),
                item.as_str(),
                ITEM_IFACE,
                "GetSecret",
                Some(&(session.clone(),).to_variant()),
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .ok()?;
        let secret = reply.child_value(0);
        let value: Vec<u8> = secret.child_value(2).get()?;
        let decoded = base64::engine::general_purpose::STANDARD.decode(&value).ok()?;
        decoded.try_into().ok()
    }

    fn derive_keys(master: &[u8; 32]) -> ([u8; 32], [u8; 32]) {
        let enc: [u8; 32] = Sha256::new()
            .chain_update(master)
            .chain_update(b"soranix-vault-enc-v1")
            .finalize()
            .into();
        let mac: [u8; 32] = Sha256::new()
            .chain_update(master)
            .chain_update(b"soranix-vault-mac-v1")
            .finalize()
            .into();
        (enc, mac)
    }

    pub struct KeyringVault {
        enc_key: [u8; 32],
        mac_key: [u8; 32],
    }

    impl KeyringVault {
        pub fn new(master: [u8; 32]) -> Self {
            let (enc_key, mac_key) = derive_keys(&master);
            Self { enc_key, mac_key }
        }
    }

    impl SecretLocker for KeyringVault {
        fn is_available(&self) -> bool {
            true
        }

        fn encrypt(&self, plain: &[u8]) -> CoreResult<Vec<u8>> {
            let iv = rand::random::<[u8; 16]>();
            let mut cipher_bytes = plain.to_vec();
            let mut cipher = Aes256Ctr::new(&self.enc_key.into(), &iv.into());
            cipher.apply_keystream(&mut cipher_bytes);

            let mut mac = HmacSha256::new_from_slice(&self.mac_key)
                .map_err(|_| CoreError::internal("Invalid vault key"))?;
            mac.update(&MAGIC);
            mac.update(&iv);
            mac.update(&cipher_bytes);
            let tag = mac.finalize().into_bytes();

            let mut out = Vec::with_capacity(MAGIC.len() + iv.len() + tag.len() + cipher_bytes.len());
            out.extend_from_slice(&MAGIC);
            out.extend_from_slice(&iv);
            out.extend_from_slice(&tag);
            out.extend_from_slice(&cipher_bytes);
            Ok(out)
        }

        fn decrypt(&self, locked: &[u8]) -> CoreResult<Vec<u8>> {
            const HEADER: usize = 2 + 16 + 32;
            if locked.len() < HEADER || locked[..2] != MAGIC {
                return Err(CoreError::auth("Unsupported locked login format"));
            }
            let iv: [u8; 16] = locked[2..18]
                .try_into()
                .map_err(|_| CoreError::auth("Malformed IV"))?;
            let tag = &locked[18..50];
            let cipher_bytes = &locked[50..];

            let mut mac = HmacSha256::new_from_slice(&self.mac_key)
                .map_err(|_| CoreError::internal("Invalid vault key"))?;
            mac.update(&MAGIC);
            mac.update(&iv);
            mac.update(cipher_bytes);
            mac.verify_slice(tag)
                .map_err(|_| CoreError::auth("Login vault check failed"))?;

            let mut plain = cipher_bytes.to_vec();
            let mut cipher = Aes256Ctr::new(&self.enc_key.into(), &iv.into());
            cipher.apply_keystream(&mut plain);
            Ok(plain)
        }
    }

    #[test]
    fn keyring_vault_encrypts_and_rejects_tampering() {
        let vault = KeyringVault::new([7u8; 32]);
        let secret = b"{\"token\":\"secret-value\"}";
        let a = vault.encrypt(secret).unwrap();
        let b = vault.encrypt(secret).unwrap();
        assert_ne!(a, b);
        assert_eq!(vault.decrypt(&a).unwrap(), secret);
        assert_eq!(vault.decrypt(&b).unwrap(), secret);

        let mut tampered = a.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(vault.decrypt(&tampered).is_err());

        let other = KeyringVault::new([9u8; 32]);
        assert!(other.decrypt(&a).is_err());
    }
}

// The existing providers expect a locker. This one keeps logins in process memory and
// writes only random handles into its private session.
#[cfg(not(windows))]
#[derive(Default)]
struct Session(std::sync::Mutex<std::collections::HashMap<Vec<u8>, Vec<u8>>>);
#[cfg(not(windows))]
impl SecretLocker for Session {
    fn is_available(&self) -> bool {
        true
    }
    fn encrypt(&self, plain: &[u8]) -> CoreResult<Vec<u8>> {
        let key = rand::random::<[u8; 32]>().to_vec();
        self.0.lock().unwrap().insert(key.clone(), plain.to_vec());
        Ok(key)
    }
    fn decrypt(&self, key: &[u8]) -> CoreResult<Vec<u8>> {
        self.0
            .lock()
            .unwrap()
            .get(key)
            .cloned()
            .ok_or_else(|| CoreError::auth("Session expired"))
    }
}

#[test]
fn secrets_come_back_and_are_not_on_disk_in_the_clear() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("login.json");
    let secret = serde_json::json!({"token": "plain-secret-token"});
    // A file from an older version is read, and locked on the way.
    std::fs::write(&path, secret.to_string()).unwrap();
    assert_eq!(load::<serde_json::Value>(&path), Some(secret.clone()));
    if is_persistent() {
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("plain-secret-token"), "{raw}");
    }
    assert_eq!(load::<serde_json::Value>(&path), Some(secret.clone()));
    save(&path, &secret);
    assert_eq!(load::<serde_json::Value>(&path), Some(secret));
    std::fs::write(&path, b"{\"locked\":true,\"data\":\"AAAA\"}").unwrap();
    assert_eq!(
        load::<std::collections::HashMap<String, String>>(&path),
        None
    );
}
