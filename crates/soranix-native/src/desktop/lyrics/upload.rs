//! Lyrics for everyone: LRCLIB takes them without an account, after a small riddle that keeps
//! spammers away. What it has once can't be changed or taken back.
use super::*;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};

/// Lyrics from a file or typed in, made ready to send.
#[derive(Default, Debug, PartialEq)]
pub(in super::super) struct Written {
    pub synced: String,
    pub plain: String,
    pub tags: std::collections::HashMap<String, String>,
}
pub(in super::super) fn written(text: &str) -> Written {
    let text = text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let (mut tags, mut lines, mut rows) = (std::collections::HashMap::new(), vec![], vec![]);
    let time = |t: &str| timestamp(t).filter(|_| !t.is_empty());
    for raw in text.split('\n') {
        let row = raw.trim();
        // [ar:Somebody]
        if let Some((key, value)) = row
            .strip_prefix('[')
            .and_then(|r| r.strip_suffix(']'))
            .and_then(|r| r.split_once(':'))
        {
            if !key.is_empty() && key.chars().all(|c| c.is_ascii_alphabetic() || c == '#') {
                tags.insert(key.to_lowercase(), value.trim().to_owned());
                continue;
            }
        }
        // The times of the line, and those of its words (<00:12.30>).
        let (mut words, mut at, mut rest) = (String::new(), vec![], row);
        while let Some(i) = rest.find(['[', '<']) {
            words.push_str(&rest[..i]);
            let line = rest[i..].starts_with('[');
            let end = rest[i..].find(if line { ']' } else { '>' });
            match end.and_then(|j| Some((time(&rest[i + 1..i + j])?, i + j + 1))) {
                Some((ms, next)) => {
                    if line {
                        at.push(ms)
                    }
                    rest = &rest[next..]
                }
                None => {
                    words.push_str(&rest[i..i + 1]);
                    rest = &rest[i + 1..]
                }
            }
        }
        words.push_str(rest);
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        lines.extend(at.into_iter().map(|ms| (ms, words.clone())));
        rows.push(words)
    }
    // "[offset:+500]": every line half a second earlier.
    let offset = tags
        .get("offset")
        .and_then(|o| o.trim_start_matches('+').parse::<i64>().ok());
    for l in &mut lines {
        l.0 = l.0.saturating_sub(offset.unwrap_or(0)).max(0)
    }
    lines.sort_by_key(|l| l.0);
    if !lines.is_empty() {
        rows = lines.iter().map(|l| l.1.clone()).collect()
    }
    let mut plain = rows.join("\n").trim().to_owned();
    while plain.contains("\n\n\n") {
        plain = plain.replace("\n\n\n", "\n\n")
    }
    Written {
        synced: lrc(&lines),
        plain,
        tags,
    }
}
/// "3:50" or "230" in seconds.
pub(in super::super) fn seconds(text: &str) -> u64 {
    let parts: Option<Vec<u64>> = text.trim().split(':').map(|p| p.parse().ok()).collect();
    match parts.as_deref() {
        Some([s]) => *s,
        Some([m, s]) if *s < 60 => m.saturating_mul(60).saturating_add(*s),
        Some([h, m, s]) if *m < 60 && *s < 60 => h.saturating_mul(3600).saturating_add(m * 60 + s),
        _ => 0,
    }
}
/// The number that makes SHA-256(prefix + number) small enough: millions of tries.
fn solve(prefix: &str, target: &[u8; 32], limit: Duration) -> Option<u64> {
    let threads = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .saturating_sub(1)
        .clamp(1, 8);
    let (base, done) = (Sha256::new_with_prefix(prefix), AtomicBool::new(false));
    let from = std::time::Instant::now();
    std::thread::scope(|s| {
        let work: Vec<_> = (0..threads as u64)
            .map(|first| {
                let (base, done) = (&base, &done);
                s.spawn(move || {
                    for (i, n) in (first..).step_by(threads).enumerate() {
                        if i % 4096 == 0 && (done.load(Ordering::Relaxed) || from.elapsed() > limit)
                        {
                            return None;
                        }
                        let hash = base.clone().chain_update(n.to_string()).finalize();
                        if hash[..] <= target[..] {
                            done.store(true, Ordering::Relaxed);
                            return Some(n);
                        }
                    }
                    None
                })
            })
            .collect();
        work.into_iter()
            .filter_map(|w| w.join().ok().flatten())
            .next()
    })
}
fn target(hex: &str) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?
    }
    Some(out)
}
pub(in super::super) struct Sheet {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub seconds: u64,
    pub lyrics: Written,
}
/// Sends them, once. `base` is LRCLIB's address.
pub(in super::super) async fn publish(
    client: reqwest::Client,
    base: &str,
    s: Sheet,
) -> Result<(), String> {
    const AWAY: &str = "LRCLIB can't be reached";
    let mut body = json!({
        "trackName": s.title, "artistName": s.artist, "albumName": s.album, "duration": s.seconds,
    });
    for (key, text) in [
        ("plainLyrics", s.lyrics.plain),
        ("syncedLyrics", s.lyrics.synced),
    ] {
        if !text.is_empty() {
            body[key] = text.into()
        }
    }
    // (without any lyrics LRCLIB would write the song down as an instrumental)
    if body["plainLyrics"].is_null() && body["syncedLyrics"].is_null() {
        return Err("there are no lyrics to upload".into());
    }
    let ask = |path: &str| {
        let r = client
            .post(format!("{base}/{path}"))
            .header("User-Agent", AGENT);
        r.timeout(Duration::from_secs(20))
    };
    let r = ask("request-challenge")
        .body("")
        .send()
        .await
        .map_err(|_| AWAY)?;
    if !r.status().is_success() {
        return Err(format!("LRCLIB answered {}", r.status().as_u16()));
    }
    let riddle: Value =
        serde_json::from_slice(&r.bytes().await.map_err(|_| AWAY)?).unwrap_or_default();
    let prefix = riddle["prefix"].as_str().unwrap_or("").to_owned();
    let plain = prefix
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    let goal = riddle["target"].as_str().and_then(target);
    let (Some(goal), true) = (goal, plain && (1..=256).contains(&prefix.len())) else {
        return Err("LRCLIB sent an unexpected check".into());
    };
    let from = prefix.clone();
    let answer = tokio::task::spawn_blocking(move || solve(&from, &goal, Duration::from_secs(180)));
    let answer = answer
        .await
        .ok()
        .flatten()
        .ok_or("LRCLIB's check took too long")?;
    let r = ask("publish")
        .header("Content-Type", "application/json")
        .header("X-Publish-Token", format!("{prefix}:{answer}"))
        .body(body.to_string())
        .send()
        .await
        .map_err(|_| AWAY)?;
    if r.status().is_success() {
        return Ok(());
    }
    let code = r.status().as_u16();
    let said: Value =
        serde_json::from_slice(&r.bytes().await.unwrap_or_default()).unwrap_or_default();
    Err(
        match said["message"].as_str().filter(|m| !m.trim().is_empty()) {
            Some(m) => m.chars().take(200).collect(),
            None => format!("LRCLIB answered {code}"),
        },
    )
}

#[test]
fn files_and_typed_lyrics_are_read() {
    let w = written("\u{feff}[ti:Song]\r\n[offset:+500]\r\n[00:12.30][01:00.00] First <00:12.90>line\r\n[00:01.00]  Second   line\r\n");
    assert_eq!(
        w.synced,
        "[00:00.50] Second line\n[00:11.80] First line\n[00:59.50] First line"
    );
    assert_eq!(w.plain, "Second line\nFirst line\nFirst line");
    assert_eq!(w.tags["ti"], "Song");
    let w = written("[Chorus]\nLa <3 la\n\n\n\nla [x]");
    assert_eq!(
        (w.synced.as_str(), w.plain.as_str()),
        ("", "[Chorus]\nLa <3 la\n\nla [x]")
    );
    assert_eq!(written(""), Written::default());
    assert_eq!(
        ["3:50", "230", "1:00:01", "3:70", "x", ""].map(seconds),
        [230, 230, 3601, 0, 0, 0]
    );
}
#[test]
fn riddles_are_solved() {
    let goal = target(&format!("000{}", "f".repeat(61))).unwrap();
    let n = solve("abc", &goal, Duration::from_secs(20)).unwrap();
    assert!(Sha256::digest(format!("abc{n}"))[..] <= goal[..]);
    assert_eq!(solve("abc", &[0; 32], Duration::from_millis(50)), None);
    assert_eq!(target("12"), None);
}
/// Everything up to the sending, with a stand-in for LRCLIB on this computer.
#[tokio::test]
async fn an_upload_is_sent_once_with_its_answer() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api", server.local_addr().unwrap());
    let seen = tokio::spawn(async move {
        let mut seen = vec![];
        for reply in [
            (
                "200 OK",
                json!({"prefix": "abc", "target": format!("00{}", "f".repeat(62))}).to_string(),
            ),
            ("201 Created", String::new()),
            (
                "200 OK",
                json!({"prefix": "abc", "target": format!("00{}", "f".repeat(62))}).to_string(),
            ),
            (
                "400 Bad Request",
                json!({"message": "The provided publish token is incorrect"}).to_string(),
            ),
        ] {
            let (mut s, _) = server.accept().await.unwrap();
            let (mut got, mut buf) = (vec![], [0; 4096]);
            loop {
                let n = s.read(&mut buf).await.unwrap();
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got).to_lowercase();
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let length = head
                    .split("content-length: ")
                    .nth(1)
                    .and_then(|l| l.lines().next()?.trim().parse().ok());
                if n == 0 || body.len() >= length.unwrap_or(0) {
                    break;
                }
            }
            let (code, body) = reply;
            let answer = format!(
                "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            s.write_all(answer.as_bytes()).await.unwrap();
            seen.push(String::from_utf8(got).unwrap());
        }
        seen
    });
    let sheet = |text: &str| Sheet {
        title: "Song".into(),
        artist: "Band".into(),
        album: "Album".into(),
        seconds: 230,
        lyrics: written(text),
    };
    let client = reqwest::Client::new();
    assert_eq!(
        publish(client.clone(), &base, sheet("[00:01.00] La")).await,
        Ok(())
    );
    let refused = publish(client.clone(), &base, sheet("La")).await;
    assert_eq!(
        refused,
        Err("The provided publish token is incorrect".into())
    );
    assert!(publish(client, &base, sheet(" ")).await.is_err());
    let seen = seen.await.unwrap();
    assert!(seen[0].starts_with("POST /api/request-challenge "));
    let (head, body) = seen[1].split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("POST /api/publish "));
    let token = head
        .to_lowercase()
        .split("x-publish-token: abc:")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .to_owned();
    assert_eq!(Sha256::digest(format!("abc{token}"))[0], 0);
    let sent: Value = serde_json::from_str(body).unwrap();
    assert_eq!(
        sent,
        json!({"trackName": "Song", "artistName": "Band", "albumName": "Album", "duration": 230,
        "plainLyrics": "La", "syncedLyrics": "[00:01.00] La"})
    );
}
