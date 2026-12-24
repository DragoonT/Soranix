//! Signs Soloist in with the account the user signed in to Soranix with.
//!
//! Soloist has no sign-in of its own: a Spotify app hands it the account when the user picks it in
//! the list of devices. A new Soloist isn't in that list until something finds it in the network,
//! so people had to go and get another device first. Soranix does here what the Spotify app does:
//! `getInfo` gives the player's public key, and `addUser` hands it the account, locked with that
//! key. After that every Spotify app knows the player, on any network.
//!
//! The account only goes to the program that Soranix has started itself, over 127.0.0.1.
use super::*;
use aes::cipher::{BlockEncrypt, KeyInit, KeyIvInit, StreamCipher};
use base64::{engine::general_purpose::STANDARD, Engine};
use hmac::Mac;
use librespot_core::{authentication::Credentials, diffie_hellman::DhLocalKeys};
use sha1::{Digest, Sha1};

type Answer<T> = std::result::Result<T, String>;

/// The ports this program listens on.
fn ports(pid: u32) -> Vec<u16> {
    use windows::Win32::NetworkManagement::IpHelper::*;
    const IPV4: u32 = 2;
    let mut size = 0u32;
    // (u32s: the table has to be aligned)
    let mut table: Vec<u32> = vec![];
    for _ in 0..4 {
        let at = (!table.is_empty()).then_some(table.as_mut_ptr().cast());
        // SAFETY: `size` is the room there is in `table`, in bytes; it gets what is needed.
        let done = unsafe {
            GetExtendedTcpTable(at, &mut size, false, IPV4, TCP_TABLE_OWNER_PID_LISTENER, 0)
        };
        if done == 0 && at.is_some() {
            // The number of rows, then six numbers for each: see MIB_TCPROW_OWNER_PID.
            let rows = table[1..].chunks_exact(6).take(table[0] as usize);
            return rows
                .filter(|r| r[5] == pid)
                .map(|r| u16::from_be(r[2] as u16))
                .collect();
        }
        size += 1024; // (more programs may have started meanwhile)
        table = vec![0; size as usize / 4 + 1];
        size = table.len() as u32 * 4;
    }
    vec![]
}

/// Hands the account to the Soloist that runs as `pid`. It then says itself if it is signed in.
pub(super) async fn hand_over(pid: u32, name: &str, account: &Credentials) -> Answer<()> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .no_proxy()
        .build()
        .map_err(|e| e.to_string())?;
    let mut last = "Spotify's player doesn't take a sign-in yet".to_string();
    // (it opens this port a moment after it has started)
    for _ in 0..40 {
        for port in ports(pid) {
            let at = format!("http://127.0.0.1:{port}/zc");
            let Ok(info) = client.get(format!("{at}?action=getInfo")).send().await else {
                continue;
            };
            let Ok(info) = info.json::<Value>().await else {
                continue;
            };
            if info["remoteName"] != name {
                continue;
            }
            let form = add_user(&info, account)?;
            let reply = client.post(&at).form(&form).send().await;
            let reply = match reply {
                Ok(r) => r.json::<Value>().await.unwrap_or_default(),
                Err(_) => Value::Null,
            };
            // (101 is how this says "OK")
            if reply["status"] == 101 {
                return Ok(());
            }
            last = format!(
                "Spotify's player didn't take the sign-in ({})",
                reply["statusString"].as_str().unwrap_or("no answer")
            );
            return Err(last);
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    Err(last)
}
fn add_user(info: &Value, account: &Credentials) -> Answer<Vec<(&'static str, String)>> {
    let text = |name: &str| info[name].as_str().unwrap_or_default().to_owned();
    let user = account.username.clone().filter(|u| !u.is_empty());
    let user = user.ok_or("Spotify didn't say which account this is")?;
    let theirs = STANDARD.decode(text("publicKey")).unwrap_or_default();
    if theirs.is_empty() {
        return Err("Spotify's player has no key".into());
    }
    let inner = STANDARD.encode(locked_for_device(&user, account, &text("deviceID")));
    let keys = DhLocalKeys::random(&mut rand09::rng());
    let blob = locked_for_key(inner.into_bytes(), &keys.shared_secret(&theirs), rand::random());
    Ok(vec![
        ("action", "addUser".into()),
        ("version", text("version")),
        ("tokenType", "default".into()),
        ("clientKey", STANDARD.encode(keys.public_key())),
        ("loginId", user.clone()),
        ("userName", user),
        ("blob", STANDARD.encode(blob)),
        ("deviceName", "Soranix".into()),
        ("deviceId", format!("{:x}", Sha1::digest("Soranix"))),
    ])
}
/// The account, in a form that only the player with this id can read.
fn locked_for_device(user: &str, account: &Credentials, device: &str) -> Vec<u8> {
    fn number(out: &mut Vec<u8>, n: usize) {
        if n < 0x80 {
            out.push(n as u8)
        } else {
            out.extend([0x80 | (n & 0x7f) as u8, (n >> 7) as u8])
        }
    }
    let mut b = vec![0x49];
    number(&mut b, user.len());
    b.extend(user.as_bytes());
    b.push(0x50);
    number(&mut b, account.auth_type as usize);
    b.push(0x51);
    number(&mut b, account.auth_data.len());
    b.extend(&account.auth_data);
    let fill = 16 - b.len() % 16;
    b.resize(b.len() + fill - 1, 0);
    b.push(fill as u8);
    for i in 16..b.len() {
        b[i] ^= b[i - 16]
    }
    let mut key = [0u8; 24];
    let salt = user.as_bytes();
    pbkdf2::pbkdf2_hmac::<Sha1>(&Sha1::digest(device), salt, 0x100, &mut key[..20]);
    let hash = Sha1::digest(&key[..20]);
    key[..20].copy_from_slice(&hash);
    key[23] = 20;
    let cipher = aes::Aes192::new(&key.into());
    for block in b.chunks_exact_mut(16) {
        cipher.encrypt_block(block.into())
    }
    b
}
/// Locked with the key that only the two of them know, and signed.
fn locked_for_key(mut data: Vec<u8>, shared: &[u8], iv: [u8; 16]) -> Vec<u8> {
    let sign = |key: &[u8], data: &[u8]| {
        let mut mac = <hmac::Hmac<Sha1> as Mac>::new_from_slice(key).expect("any length will do");
        mac.update(data);
        mac.finalize().into_bytes()
    };
    let base = &Sha1::digest(shared)[..16];
    let key: [u8; 16] = sign(base, b"encryption")[..16].try_into().unwrap();
    ctr::Ctr128BE::<aes::Aes128>::new(&key.into(), &iv.into()).apply_keystream(&mut data);
    let seal = sign(&sign(base, b"checksum"), &data);
    [&iv[..], &data, &seal].concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, io::{Read, Write}};

    fn account() -> Credentials {
        // (long enough for lengths of two bytes)
        let mut c = Credentials::with_access_token("not a real one ".repeat(20));
        c.username = Some("somebody".into());
        c
    }
    /// A player as librespot has it: opens what it gets and gives the account in it.
    fn opened(form: &HashMap<String, String>, keys: &DhLocalKeys, device: &str) -> Credentials {
        let shared = keys.shared_secret(&STANDARD.decode(&form["clientKey"]).unwrap());
        let blob = STANDARD.decode(&form["blob"]).unwrap();
        let (iv, rest) = blob.split_at(16);
        let (data, seal) = rest.split_at(rest.len() - 20);
        let again = {
            // (the same key stream takes the lock off again)
            let sealed = locked_for_key(data.to_vec(), &shared, iv.try_into().unwrap());
            sealed[16..sealed.len() - 20].to_vec()
        };
        let sealed = locked_for_key(again.clone(), &shared, iv.try_into().unwrap());
        assert_eq!(&sealed[sealed.len() - 20..], seal);
        Credentials::with_blob(&form["userName"], again, device).unwrap()
    }
    #[tokio::test]
    async fn a_player_gets_the_account_and_nobody_else_does() {
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = door.local_addr().unwrap().port();
        let me = std::process::id();
        assert!(ports(me).contains(&port));
        assert!(!ports(0).contains(&port));
        let player = std::thread::spawn(move || {
            let keys = DhLocalKeys::random(&mut rand09::rng());
            loop {
                let (mut s, _) = door.accept().unwrap();
                let mut all = vec![];
                let body = loop {
                    let mut some = [0; 4096];
                    let n = s.read(&mut some).unwrap();
                    all.extend(&some[..n]);
                    let text = String::from_utf8_lossy(&all).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let head = head.to_lowercase();
                        let len = head.split("content-length: ").nth(1);
                        let len = len.map_or(0, |l| l.lines().next().unwrap().parse().unwrap());
                        if body.len() >= len {
                            break body.to_owned();
                        }
                    }
                };
                let mut say = |v: Value| {
                    let v = v.to_string();
                    let len = v.len();
                    write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{v}")
                        .unwrap()
                };
                if body.is_empty() {
                    say(json!({"status": 101, "remoteName": "Test", "deviceID": "abc123",
                        "version": "2.10.0", "publicKey": STANDARD.encode(keys.public_key())}));
                    continue;
                }
                let form: HashMap<String, String> =
                    url::form_urlencoded::parse(body.as_bytes()).into_owned().collect();
                say(json!({"status": 101}));
                assert_eq!(form["action"], "addUser");
                return opened(&form, &keys, "abc123");
            }
        });
        // Another program's port is never asked.
        let mine = account();
        let other = tokio::time::timeout(Duration::from_millis(600), hand_over(0, "Test", &mine));
        assert!(other.await.is_err());
        hand_over(me, "Test", &mine).await.unwrap();
        assert_eq!(player.join().unwrap(), account());
    }
    #[test]
    fn every_length_of_account_fits() {
        for n in 0..40 {
            let mut c = account();
            c.auth_data = vec![7; n];
            let b = STANDARD.encode(locked_for_device("somebody", &c, "abc123"));
            assert_eq!(Credentials::with_blob("somebody", b, "abc123").unwrap(), c)
        }
    }
}
