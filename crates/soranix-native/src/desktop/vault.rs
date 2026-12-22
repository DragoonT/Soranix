//! Keeps logins between starts. Windows encrypts them for the signed-in user (DPAPI), the same
//! protection the original gets from Electron. Elsewhere there is no system store wired up yet,
//! so the logins stay in this process's memory, as before.
#[cfg(not(windows))]
use soranix_core::error::{CoreError, CoreResult};
use soranix_core::storage::{load_locked_json, save_locked_json, SecretLocker};
use std::{path::Path, sync::Arc};

/// Logins survive a restart.
pub const PERSISTENT: bool = cfg!(windows);

pub fn locker() -> Arc<dyn SecretLocker> {
    #[cfg(windows)]
    return Arc::new(dpapi::UserVault);
    #[cfg(not(windows))]
    Arc::new(Session::default())
}
/// Write a secret of ours. Never in the clear on Windows; elsewhere as a private file.
pub fn save<T: serde::Serialize>(path: &Path, value: &T) {
    let done = if PERSISTENT {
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
    if PERSISTENT {
        if let Some(v) = load_locked_json(path, &locker()) {
            return Some(v);
        }
    }
    let old: T = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    if PERSISTENT {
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
    if PERSISTENT {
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
