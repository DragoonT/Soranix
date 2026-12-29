// Public catalog and OAuth requests stay separate from the media proxy.
// Provider links are never sent to GStreamer as audio URLs.
use super::*;
use url::Url;
pub const YT: usize = 7;
pub const SP: usize = 8;
#[cfg(target_os = "windows")]
pub(super) const SP_WEB_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";
#[cfg(not(target_os = "windows"))]
pub(super) const SP_WEB_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";
const DEFAULT_SP_WEB_CLIENT_ID: &str = "d8a5ed958d274c2e8ee717e6a4b0971d";
const SP_SECRETS_URL: &str =
    "https://raw.githubusercontent.com/Thereallo1026/spotify-secrets/main/secrets/secretBytes.json";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Flow {
    #[default]
    None,
    /// The sound output: the next song uses the same.
    Output,
    /// The song too: the next one plays already.
    Song,
}
#[derive(Default)]
pub struct Catalog {
    key: RefCell<String>,
    pub(super) spotify: RefCell<Option<Token>>,
    sp_product: RefCell<Option<String>>,
    sp_connect_device: RefCell<Option<String>>,
    /// The start (`play_id`) for which the Spotify app is being opened.
    sp_opening: Cell<Option<u64>>,
    /// The start for which the song was already sent there a second time.
    sp_again: Cell<Option<u64>>,
    /// The Spotify app songs were sent to last: id and name.
    sp_app: RefCell<Option<(String, String)>>,
    /// Did Spotify let this account stream directly? Nobody knows before the first song.
    sp_direct: Cell<Option<bool>>,
    sp_ytm_cache: RefCell<std::collections::HashMap<String, String>>,
    /// The sign-in whose playlists are being fetched.
    sp_loading: Cell<Option<u64>>,
    sp_login_cancel: RefCell<Option<Arc<std::sync::atomic::AtomicBool>>>,
    sp_oauth_cancel: RefCell<Option<Arc<spotify_auth::CancelSignal>>>,
    librespot: RefCell<Option<Arc<librespot_player::LibrespotEngine>>>,
    #[cfg(windows)]
    pub(super) soloist: RefCell<Option<Rc<soloist::Soloist>>>,
    /// What the next `stop` leaves running, for a song that comes right after.
    pub(super) sp_flow: Cell<Flow>,
    pub(super) login: Cell<u64>,
}
impl Catalog {
    /// Read the matches found in earlier runs.
    pub(super) fn load_matches(&self) {
        if let Some(m) = std::fs::read(matches_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
        {
            self.sp_ytm_cache.replace(m);
        }
    }
    pub(super) fn ytm_id(&self, spotify_id: &str) -> Option<String> {
        self.sp_ytm_cache.borrow().get(spotify_id).cloned()
    }
    pub(super) fn clear_connect_device(&self) {
        self.sp_connect_device.take();
    }
    /// Is this start still waiting for the Spotify app?
    pub(super) fn opening(&self, play_id: u64) -> bool {
        self.sp_opening.get() == Some(play_id)
    }
    /// True once for each start.
    pub(super) fn send_again(&self, play_id: u64) -> bool {
        self.sp_again.replace(Some(play_id)) != Some(play_id)
    }
    pub(super) fn has_connect_device(&self) -> bool {
        self.sp_connect_device.borrow().is_some()
    }
}
#[derive(Clone)]
pub(super) enum SpotifyAuth {
    OAuth {
        client_id: String,
        refresh: String,
    },
    WebSession {
        sp_dc: String,
        client_token: Option<String>,
    },
}
#[derive(Clone)]
pub(super) struct Token {
    pub(super) access: String,
    pub(super) auth: SpotifyAuth,
    pub(super) until: std::time::Instant,
}
impl Token {
    pub(super) fn new_oauth(
        access: String,
        client_id: String,
        refresh: String,
        expires_in: u64,
    ) -> Self {
        Self {
            access,
            auth: SpotifyAuth::OAuth { client_id, refresh },
            until: std::time::Instant::now()
                + Duration::from_secs(expires_in.min(86400).saturating_sub(60)),
        }
    }
    /// Signed in the way the web player is, without a Client ID.
    pub(super) fn is_web(&self) -> bool {
        matches!(self.auth, SpotifyAuth::WebSession { .. })
    }
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity((data.len() + 9 + 63) & !63);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha1(key: &[u8], msg: &[u8]) -> [u8; 20] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let digest = sha1(key);
        k_block[..20].copy_from_slice(&digest);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(64 + msg.len());
    for &b in &k_block {
        inner.push(b ^ 0x36);
    }
    inner.extend_from_slice(msg);
    let inner_hash = sha1(&inner);
    let mut outer = [0u8; 64 + 20];
    for i in 0..64 {
        outer[i] = k_block[i] ^ 0x5c;
    }
    outer[64..].copy_from_slice(&inner_hash);
    sha1(&outer)
}

fn spotify_totp(cipher_bytes: &[u8], unix_secs: u64) -> String {
    let mut joined = String::new();
    for (i, &b) in cipher_bytes.iter().enumerate() {
        let x = b ^ (((i % 33) + 9) as u8);
        joined.push_str(&x.to_string());
    }
    let counter = (unix_secs / 30).to_be_bytes();
    let digest = hmac_sha1(joined.as_bytes(), &counter);
    let offset = (digest[19] & 0x0f) as usize;
    let bin = ((digest[offset] as u32 & 0x7f) << 24)
        | ((digest[offset + 1] as u32) << 16)
        | ((digest[offset + 2] as u32) << 8)
        | (digest[offset + 3] as u32);
    format!("{:06}", bin % 1_000_000)
}

fn clean_sp_dc(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    if s.len() >= 6 && s[..6].eq_ignore_ascii_case("sp_dc=") {
        s = &s[6..];
    }
    if let Some((before, _)) = s.split_once(';') {
        s = before;
    }
    let s = s.trim().trim_matches('"').trim_matches('\'').trim();
    if s.is_empty()
        || s.bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return None;
    }
    Some(s.to_owned())
}

fn parse_session_script(html: &str) -> Option<(String, u64, String)> {
    let marker = r#"<script id="session" type="application/json">"#;
    let start = html.find(marker)? + marker.len();
    let rest = &html[start..];
    let end = rest.find("</script>")?;
    let v: Value = serde_json::from_str(rest[..end].trim()).ok()?;
    if v["isAnonymous"].as_bool() == Some(true) {
        return None;
    }
    let access = v["accessToken"].as_str()?.trim();
    if access.is_empty() {
        return None;
    }
    let client_id = v["clientId"].as_str().unwrap_or("").to_owned();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let expires_in = v["accessTokenExpirationTimestampMs"]
        .as_u64()
        .and_then(|exp| exp.checked_sub(now_ms))
        .map(|ms| (ms / 1000).clamp(60, 86400))
        .unwrap_or(3600);
    Some((access.to_owned(), expires_in, client_id))
}

fn parse_totp_secrets(v: &Value) -> Vec<(u32, Vec<u8>)> {
    let mut out = Vec::new();
    let to_bytes = |arr: &Value| -> Option<Vec<u8>> {
        let items = arr.as_array()?;
        let mut bytes = Vec::with_capacity(items.len());
        for item in items {
            let n = item.as_u64()?;
            if n > 255 {
                return None;
            }
            bytes.push(n as u8);
        }
        (!bytes.is_empty()).then_some(bytes)
    };
    if let Some(arr) = v.as_array() {
        for entry in arr {
            let Some(ver) = entry["version"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
            else {
                continue;
            };
            if let Some(bytes) = to_bytes(&entry["secret"]) {
                out.push((ver, bytes));
            }
        }
    } else if let Some(map) = v.as_object() {
        for (k, val) in map {
            let Ok(ver) = k.parse::<u32>() else {
                continue;
            };
            if let Some(bytes) = to_bytes(val) {
                out.push((ver, bytes));
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out
}

pub(super) async fn read_bounded(mut resp: reqwest::Response, max: usize) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        if data.len() + chunk.len() > max {
            return None;
        }
        data.extend_from_slice(&chunk);
    }
    Some(data)
}

async fn fetch_client_token(c: &reqwest::Client, client_id: &str) -> Option<String> {
    let cid = if client_id.is_empty() {
        DEFAULT_SP_WEB_CLIENT_ID
    } else {
        client_id
    };
    let os_name = if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    };
    let body = json!({
        "client_data": {
            "client_version": "1.2.59.354.g892d4f01",
            "client_id": cid,
            "js_sdk_data": {
                "device_brand": "unknown",
                "device_model": "unknown",
                "os": os_name,
                "os_version": "unknown",
                "device_id": format!("{:032x}", rand::random::<u128>()),
                "device_type": "computer"
            }
        }
    });
    let resp = c
        .post("https://clienttoken.spotify.com/v1/clienttoken")
        .header("User-Agent", SP_WEB_UA)
        .header("Accept", "application/json")
        .json(&body)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let data = read_bounded(resp, 256 * 1024).await?;
    let v: Value = serde_json::from_slice(&data).ok()?;
    v.pointer("/granted_token/token")
        .and_then(Value::as_str)
        .map(String::from)
}

#[derive(Serialize, Deserialize)]
struct SavedSpotifySession {
    sp_dc: String,
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    client_token: Option<String>,
    #[serde(default)]
    expires_at_unix: u64,
    #[serde(default)]
    account_name: Option<String>,
}

fn spotify_session_path() -> PathBuf {
    root().join("spotify_session.json")
}

fn spotify_hashes_path() -> PathBuf {
    root().join("spotify_hashes.json")
}

fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn save_spotify_session(tok: &Token, account_name: Option<&str>) {
    let SpotifyAuth::WebSession {
        sp_dc,
        client_token,
    } = &tok.auth
    else {
        return;
    };
    let remaining = tok
        .until
        .saturating_duration_since(std::time::Instant::now())
        .as_secs();
    let existing_name = load_spotify_session().and_then(|s| s.account_name);
    let saved = SavedSpotifySession {
        sp_dc: sp_dc.clone(),
        access_token: (!tok.access.is_empty()).then(|| tok.access.clone()),
        client_token: client_token.clone(),
        expires_at_unix: now_unix_secs().saturating_add(remaining),
        account_name: account_name.map(String::from).or(existing_name),
    };
    vault::save(&spotify_session_path(), &saved);
}

fn load_spotify_session() -> Option<SavedSpotifySession> {
    let saved: SavedSpotifySession = vault::load(&spotify_session_path())?;
    let sp_dc = clean_sp_dc(&saved.sp_dc)?;
    Some(SavedSpotifySession { sp_dc, ..saved })
}

#[derive(Serialize, Deserialize)]
pub(super) struct SavedSpotifyPremiumSession {
    pub(super) client_id: String,
    pub(super) refresh_token: String,
    #[serde(default)]
    pub(super) account_name: Option<String>,
    #[serde(default)]
    pub(super) account_id: Option<String>,
}

fn spotify_premium_session_path() -> PathBuf {
    root().join("spotify_premium_session.json")
}

pub(super) fn librespot_cache_dir() -> PathBuf {
    root().join("librespot-cache")
}

fn save_spotify_premium_session(
    tok: &Token,
    account_name: Option<&str>,
    account_id: Option<&str>,
) {
    let SpotifyAuth::OAuth { client_id, refresh } = &tok.auth else {
        return;
    };
    if refresh.is_empty() {
        return;
    }
    let existing = load_spotify_premium_session();
    let existing_name = existing.as_ref().and_then(|s| s.account_name.clone());
    let existing_id = existing.and_then(|s| s.account_id);
    let saved = SavedSpotifyPremiumSession {
        client_id: client_id.clone(),
        refresh_token: refresh.clone(),
        account_name: account_name.map(String::from).or(existing_name),
        account_id: account_id.map(String::from).or(existing_id),
    };
    vault::save(&spotify_premium_session_path(), &saved);
}

fn load_spotify_premium_session() -> Option<SavedSpotifyPremiumSession> {
    let saved: SavedSpotifyPremiumSession = vault::load(&spotify_premium_session_path())?;
    (!saved.client_id.is_empty() && !saved.refresh_token.is_empty()).then_some(saved)
}

fn clear_spotify_premium_session() {
    let _ = std::fs::remove_file(spotify_premium_session_path());
}

fn clear_spotify_session() {
    let _ = std::fs::remove_file(spotify_session_path());
}

async fn token_from_captured(session: sp_browser::CapturedSpotifySession) -> Result<Token> {
    let Some(access) = session.access_token.filter(|s| !s.is_empty()) else {
        return spotify_web_token(&session.sp_dc).await;
    };
    let c = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "Network unavailable")?;
    let client_token = match session.client_token {
        Some(ct) if !ct.is_empty() => Some(ct),
        _ => {
            fetch_client_token(
                &c,
                session
                    .client_id
                    .as_deref()
                    .unwrap_or(DEFAULT_SP_WEB_CLIENT_ID),
            )
            .await
        }
    };
    let expires_in = session.expires_in.unwrap_or(3600).clamp(60, 86400);
    Ok(Token {
        access,
        auth: SpotifyAuth::WebSession {
            sp_dc: session.sp_dc,
            client_token,
        },
        until: std::time::Instant::now() + Duration::from_secs(expires_in.saturating_sub(60)),
    })
}

async fn spotify_web_token(sp_dc: &str) -> Result<Token> {
    let c = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "Network unavailable")?;
    let cookie = format!("sp_dc={sp_dc}");

    // Strategy A: parse embedded session JSON from open.spotify.com.
    if let Ok(resp) = c
        .get("https://open.spotify.com/")
        .header("User-Agent", SP_WEB_UA)
        .header("Cookie", &cookie)
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Some(bytes) = read_bounded(resp, 4 * 1024 * 1024).await {
                if let Ok(html) = String::from_utf8(bytes) {
                    if let Some((access, expires_in, cid)) = parse_session_script(&html) {
                        let client_token = fetch_client_token(&c, &cid).await;
                        return Ok(Token {
                            access,
                            auth: SpotifyAuth::WebSession {
                                sp_dc: sp_dc.to_owned(),
                                client_token,
                            },
                            until: std::time::Instant::now()
                                + Duration::from_secs(expires_in.saturating_sub(60)),
                        });
                    }
                }
            }
        }
    }

    // Strategy B: TOTP token exchange using server-time and secretBytes.
    let local_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let server_secs = match c
        .get("https://open.spotify.com/api/server-time")
        .header("User-Agent", SP_WEB_UA)
        .timeout(Duration::from_secs(6))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => read_bounded(resp, 64 * 1024)
            .await
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v["serverTime"].as_u64())
            .unwrap_or(local_secs),
        _ => local_secs,
    };

    let mut candidates: Vec<(u32, Vec<u8>)> = Vec::new();
    if let Ok(resp) = c
        .get(SP_SECRETS_URL)
        .header("User-Agent", SP_WEB_UA)
        .timeout(Duration::from_secs(4))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Some(bytes) = read_bounded(resp, 256 * 1024).await {
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                    candidates = parse_totp_secrets(&v);
                }
            }
        }
    }
    // Small built-in fallback list of known TOTP secret versions.
    let fallback: &[(u32, &[u8])] = &[
        (
            61,
            &[
                44, 55, 47, 42, 70, 40, 34, 114, 76, 74, 50, 111, 120, 97, 75, 76, 94, 102, 43, 69,
                49, 120, 118, 80, 64, 78,
            ],
        ),
        (
            60,
            &[
                79, 109, 69, 123, 90, 65, 46, 74, 94, 34, 58, 48, 70, 71, 92, 85, 122, 63, 91, 64,
                87, 87,
            ],
        ),
        (
            59,
            &[
                123, 105, 79, 70, 110, 59, 52, 125, 60, 49, 80, 70, 89, 75, 80, 86, 63, 53, 123,
                37, 117, 49, 52, 93, 77, 62, 47, 86, 48, 104, 68, 72,
            ],
        ),
    ];
    for &(ver, secret) in fallback {
        if !candidates.iter().any(|(v, _)| *v == ver) {
            candidates.push((ver, secret.to_vec()));
        }
    }

    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    for (ver, secret) in candidates.into_iter().take(6) {
        let totp = spotify_totp(&secret, local_secs);
        let totp_server = spotify_totp(&secret, server_secs);
        let ver_str = ver.to_string();
        for reason in ["init", "transport"] {
            let Ok(resp) = c
                .get("https://open.spotify.com/api/token")
                .header("User-Agent", SP_WEB_UA)
                .header("Cookie", &cookie)
                .header("Accept", "application/json")
                .header("Referer", "https://open.spotify.com/")
                .query(&[
                    ("reason", reason),
                    ("productType", "web-player"),
                    ("totp", totp.as_str()),
                    ("totpServer", totp_server.as_str()),
                    ("totpVer", ver_str.as_str()),
                ])
                .timeout(Duration::from_secs(8))
                .send()
                .await
            else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let Some(bytes) = read_bounded(resp, 256 * 1024).await else {
                continue;
            };
            let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            if v["isAnonymous"].as_bool() == Some(true) {
                return Err(
                    "Spotify rejected this sp_dc cookie. Sign in on open.spotify.com and copy sp_dc again.",
                );
            }
            if let Some(access) = v["accessToken"].as_str().filter(|s| !s.is_empty()) {
                let cid = v["clientId"].as_str().unwrap_or("");
                let client_token = fetch_client_token(&c, cid).await;
                let expires_in = v["accessTokenExpirationTimestampMs"]
                    .as_u64()
                    .and_then(|exp| exp.checked_sub(now_ms))
                    .map(|ms| (ms / 1000).clamp(60, 86400))
                    .unwrap_or(3600);
                return Ok(Token {
                    access: access.to_owned(),
                    auth: SpotifyAuth::WebSession {
                        sp_dc: sp_dc.to_owned(),
                        client_token,
                    },
                    until: std::time::Instant::now()
                        + Duration::from_secs(expires_in.saturating_sub(60)),
                });
            }
        }
    }

    // Strategy C: headless Chromium/Edge exchange using the sp_dc cookie.
    if sp_browser::find_chromium_browser().is_some() {
        let captured = sp_browser::headless_spotify_token(sp_dc).await?;
        let access = captured
            .access_token
            .filter(|s| !s.is_empty())
            .ok_or("Spotify rejected this sp_dc cookie. Sign in again.")?;
        let client_token = match captured.client_token {
            Some(ct) if !ct.is_empty() => Some(ct),
            _ => {
                fetch_client_token(
                    &c,
                    captured
                        .client_id
                        .as_deref()
                        .unwrap_or(DEFAULT_SP_WEB_CLIENT_ID),
                )
                .await
            }
        };
        let expires_in = captured.expires_in.unwrap_or(3600).clamp(60, 86400);
        return Ok(Token {
            access,
            auth: SpotifyAuth::WebSession {
                sp_dc: sp_dc.to_owned(),
                client_token,
            },
            until: std::time::Instant::now() + Duration::from_secs(expires_in.saturating_sub(60)),
        });
    }

    Err("Could not start Spotify web session. Check your sp_dc cookie or use Spotify Premium (Client ID).")
}
pub(super) fn valid_id(svc: usize, id: &str) -> bool {
    id.len() == if svc == YT { 11 } else { 22 }
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || svc == YT && matches!(b, b'-' | b'_'))
}
pub(super) fn track(svc: usize, id: &str) -> Option<Track> {
    if !matches!(svc, YT | SP) || !valid_id(svc, id) {
        return None;
    }
    let link = if svc == YT {
        format!("https://music.youtube.com/watch?v={id}")
    } else {
        format!("https://open.spotify.com/track/{id}")
    };
    Some(Track {
        service: svc,
        id: id.into(),
        title: format!("{} · {id}", NAMES[svc]),
        uri: Url::parse(&link).ok()?,
        ..Track::empty()
    })
}
pub fn link(s: &str) -> Option<Track> {
    if let Some(id) = s.trim().strip_prefix("spotify:track:") {
        return track(SP, id);
    }
    let u = Url::parse(s.trim()).ok()?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
    {
        return None;
    }
    match u.host_str()? {
        "open.spotify.com" => track(SP, u.path().strip_prefix("/track/")?),
        "youtu.be" => track(YT, u.path().strip_prefix('/')?),
        "youtube.com" | "www.youtube.com" | "music.youtube.com" | "m.youtube.com"
            if u.path() == "/watch" =>
        {
            track(YT, &u.query_pairs().find(|(k, _)| k == "v")?.1)
        }
        _ => None,
    }
}
fn is_host_or_subdomain(host: &str, domain: &str) -> bool {
    host.eq_ignore_ascii_case(domain)
        || host
            .len()
            .checked_sub(domain.len() + 1)
            .filter(|&dot| dot > 0)
            .is_some_and(|dot| {
                host.as_bytes()[dot] == b'.'
                    && host[dot + 1..].eq_ignore_ascii_case(domain)
                    && !host.starts_with('.')
            })
}

fn is_spotifycdn_script_url(raw: &str) -> bool {
    Url::parse(raw).is_ok_and(|u| {
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.host_str()
                .is_some_and(|h| is_host_or_subdomain(h, "spotifycdn.com"))
            && u.path().ends_with(".js")
    })
}

fn spotify_cover(images: &Value) -> String {
    images
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|img| {
                    let w = img["width"].as_u64().unwrap_or(0);
                    (200..=640).contains(&w)
                })
                .or_else(|| arr.first())
        })
        .and_then(|img| img["url"].as_str())
        .filter(|s| {
            Url::parse(s).is_ok_and(|u| {
                u.scheme() == "https"
                    && u.port().is_none()
                    && u.username().is_empty()
                    && u.password().is_none()
                    && u.host_str().is_some_and(|h| {
                        is_host_or_subdomain(h, "scdn.co")
                            || is_host_or_subdomain(h, "spotifycdn.com")
                    })
            })
        })
        .unwrap_or("")
        .to_owned()
}

/// An artist of whom only the id and the name are known.
pub(super) fn sp_artist(id: &str, name: &str) -> Option<Track> {
    decode_sp_artist(&json!({"id": id, "name": name}))
}
/// Several artists, each with its id.
fn singers(all: &Value) -> Vec<(String, String)> {
    let one = |a: &Value| {
        let (id, name) = (a["id"].as_str()?, a["name"].as_str()?);
        (valid_id(SP, id) && !name.is_empty()).then(|| (id.to_owned(), name.to_owned()))
    };
    let all: Vec<_> = all.as_array().into_iter().flatten().map(one).collect();
    // (when one is missing here, the names have to do)
    all.into_iter().collect::<Option<Vec<_>>>().filter(|a| a.len() > 1).unwrap_or_default()
}
pub(super) fn decode_sp_track(
    item: &Value,
    fallback_album: &str,
    fallback_cover: &str,
) -> Option<Track> {
    let mut t = track(SP, item["id"].as_str()?)?;
    t.title = item["name"].as_str()?.into();
    t.artist = item["artists"]
        .as_array()?
        .iter()
        .filter_map(|a| a["name"].as_str())
        .collect::<Vec<_>>()
        .join(", ");
    t.artists = singers(&item["artists"]);
    t.dur = item["duration_ms"].as_u64().unwrap_or_default();
    t.album = item["album"]["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_album)
        .into();
    let cov = spotify_cover(&item["album"]["images"]);
    t.cover = if cov.is_empty() {
        fallback_cover.into()
    } else {
        cov
    };
    Some(t)
}

pub(super) fn decode_sp_album(item: &Value) -> Option<Track> {
    let id = item["id"].as_str()?;
    let title = item["name"].as_str()?;
    if !valid_id(SP, id) {
        return None;
    }
    let artists = item["artists"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let year = item["release_date"]
        .as_str()
        .and_then(|s| s.get(..4))
        .unwrap_or("");
    let sub = if !artists.is_empty() && !year.is_empty() {
        format!("{artists} • {year}")
    } else if !artists.is_empty() {
        artists
    } else {
        year.into()
    };
    Some(Track {
        service: SP,
        id: id.into(),
        kind: "album".into(),
        title: title.into(),
        artist: sub,
        cover: spotify_cover(&item["images"]),
        uri: Url::parse(&format!("https://open.spotify.com/album/{id}")).ok()?,
        ..Track::empty()
    })
}

pub(super) fn decode_sp_artist(item: &Value) -> Option<Track> {
    let id = item["id"].as_str()?;
    let title = item["name"].as_str()?;
    if !valid_id(SP, id) {
        return None;
    }
    let genres = item["genres"]
        .as_array()
        .map(|g| {
            g.iter()
                .filter_map(Value::as_str)
                .take(3)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    Some(Track {
        service: SP,
        id: id.into(),
        kind: "artist".into(),
        title: title.into(),
        artist: genres,
        cover: spotify_cover(&item["images"]),
        uri: Url::parse(&format!("https://open.spotify.com/artist/{id}")).ok()?,
        ..Track::empty()
    })
}

fn decode_sp_playlist(item: &Value) -> Option<Track> {
    let id = item["id"].as_str()?;
    let title = item["name"].as_str()?;
    if !valid_id(SP, id) {
        return None;
    }
    let owner = item["owner"]["display_name"].as_str().unwrap_or("");
    Some(Track {
        service: SP,
        id: id.into(),
        kind: "playlist".into(),
        title: title.into(),
        artist: owner.into(),
        cover: spotify_cover(&item["images"]),
        uri: Url::parse(&format!("https://open.spotify.com/playlist/{id}")).ok()?,
        ..Track::empty()
    })
}

fn decode_sp_show(item: &Value) -> Option<Track> {
    let id = item["id"].as_str()?;
    let title = item["name"].as_str()?;
    if !valid_id(SP, id) {
        return None;
    }
    let publisher = item["publisher"].as_str().unwrap_or("");
    Some(Track {
        service: SP,
        id: id.into(),
        kind: "show".into(),
        title: title.into(),
        artist: publisher.into(),
        cover: spotify_cover(&item["images"]),
        uri: Url::parse(&format!("https://open.spotify.com/show/{id}")).ok()?,
        ..Track::empty()
    })
}

pub(super) fn decode_sp_episode(item: &Value, show_name: &str, show_cover: &str) -> Option<Track> {
    let id = item["id"].as_str()?;
    let title = item["name"].as_str()?;
    if !valid_id(SP, id) {
        return None;
    }
    let cov = spotify_cover(&item["images"]);
    Some(Track {
        service: SP,
        id: id.into(),
        kind: "track".into(),
        title: title.into(),
        artist: show_name.into(),
        album: item["release_date"].as_str().unwrap_or("").into(),
        dur: item["duration_ms"].as_u64().unwrap_or_default(),
        cover: if cov.is_empty() {
            show_cover.into()
        } else {
            cov
        },
        uri: Url::parse(&format!("https://open.spotify.com/episode/{id}")).ok()?,
        ..Track::empty()
    })
}

pub(super) fn added_at(row: &Value) -> Option<i64> {
    let date = row["added_at"].as_str().or_else(|| row.pointer("/addedAt/isoString")?.as_str())?;
    glib::DateTime::from_iso8601(date, None).ok().map(|date| date.to_unix())
}

pub(super) fn decode(svc: usize, data: &Value) -> Vec<Track> {
    data.pointer("/tracks/items")
        .or_else(|| data.get("items"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let item = row.get("track").unwrap_or(row);
            if svc == YT {
                let mut t = track(YT, item.pointer("/id/videoId")?.as_str()?)?;
                let s = &item["snippet"];
                t.title = s["title"]
                    .as_str()?
                    .replace("&quot;", "\"")
                    .replace("&#39;", "'")
                    .replace("&amp;", "&");
                t.artist = s["channelTitle"].as_str().unwrap_or_default().into();
                Some(t)
            } else {
                let mut t = decode_sp_track(item, "", "")?;
                t.added = added_at(row);
                Some(t)
            }
        })
        .collect()
}

/// Keep a renewed sign-in for the next start. Spotify replaces the refresh token now and then,
/// and the old one stops working.
impl Token {
    /// The developer ID that Spotify counts the requests for.
    pub(super) fn app_id(&self) -> &str {
        match &self.auth {
            SpotifyAuth::OAuth { client_id, .. } => client_id,
            SpotifyAuth::WebSession { .. } => "web",
        }
    }
    /// Scopes in-flight GET coalescing to one account and sign-in session without keeping secrets.
    pub(super) fn flight_scope(&self, session: u64) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(self.app_id().as_bytes());
        h.update([0]);
        match &self.auth {
            SpotifyAuth::OAuth { refresh, .. } if !refresh.is_empty() => {
                h.update(b"rt:");
                h.update(refresh.as_bytes());
            }
            SpotifyAuth::OAuth { .. } => {
                h.update(b"ac:");
                h.update(self.access.as_bytes());
            }
            SpotifyAuth::WebSession { sp_dc, .. } => {
                h.update(b"dc:");
                h.update(sp_dc.as_bytes());
            }
        }
        let digest: String = h.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect();
        format!("{}:{session}:{digest}", self.app_id())
    }
}
pub(super) fn keep_token(t: &Token) {
    match t.auth {
        SpotifyAuth::WebSession { .. } => save_spotify_session(t, None),
        SpotifyAuth::OAuth { .. } => save_spotify_premium_session(t, None, None),
    }
}

pub(super) async fn ensure_active_token(tok: &Token) -> Result<(Token, Option<Token>)> {
    ensure_active_token_with(
        tok,
        spotify_auth::RefreshGate::global(),
        &spotify_auth::SpotifyEndpoints::production(),
        &keep_token,
    )
    .await
}

pub(super) async fn ensure_active_token_with(
    tok: &Token,
    gate: &spotify_auth::RefreshGate,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<(Token, Option<Token>)> {
    if std::time::Instant::now() < tok.until {
        return Ok((tok.clone(), None));
    }
    let next = renew_token_with(tok, gate, endpoints, persist).await?;
    Ok((next.clone(), Some(next)))
}

pub(super) async fn renew_token_with(
    tok: &Token,
    gate: &spotify_auth::RefreshGate,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<Token> {
    match &tok.auth {
        SpotifyAuth::OAuth { client_id, refresh } => {
            gate.refresh_oauth(client_id, refresh, &endpoints.token, persist)
                .await
        }
        SpotifyAuth::WebSession { sp_dc, .. } => {
            let epoch = gate.epoch();
            let next = spotify_web_token(sp_dc).await?;
            if gate.epoch() != epoch {
                return Err(EXPIRED);
            }
            persist(&next);
            Ok(next)
        }
    }
}

fn apply_sp_headers(mut req: reqwest::RequestBuilder, tok: &Token) -> reqwest::RequestBuilder {
    req = req.bearer_auth(&tok.access);
    if let SpotifyAuth::WebSession { client_token, .. } = &tok.auth {
        req = req
            .header("App-Platform", "WebPlayer")
            .header("User-Agent", SP_WEB_UA);
        if let Some(ct) = client_token {
            req = req.header("client-token", ct);
        }
    }
    req
}

const LIKED: &str = "https://api.spotify.com/v1/me/tracks?limit=50";
/// Asks Spotify, unless the answer is known already or Spotify wants us to wait.
pub(super) async fn spotify_get(
    tok: &Token,
    url: &str,
    query: &[(&str, &str)],
) -> Result<(Value, Option<Token>)> {
    spotify_get_with(
        tok,
        url,
        query,
        limit::answers(),
        spotify_auth::RefreshGate::global(),
        spotify_auth::InFlightGets::global(),
        &spotify_auth::SpotifyEndpoints::production(),
        &keep_token,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn spotify_get_with(
    tok: &Token,
    url: &str,
    query: &[(&str, &str)],
    kept: &limit::Answers,
    gate: &spotify_auth::RefreshGate,
    in_flight: &spotify_auth::InFlightGets,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<(Value, Option<Token>)> {
    let session = kept.session();
    let (key, kind) = (limit::key(url, query), limit::kind(url));
    if let Some(v) = key.as_deref().and_then(|k| kept.fresh(k)) {
        return Ok((v, None));
    }
    let fetch = async {
        if kept.session() != session {
            return Err(EXPIRED);
        }
        if let Some(v) = key.as_deref().and_then(|k| kept.fresh(k)) {
            return Ok((v, None));
        }
        let saved = || {
            kept.saved_if(key.as_deref(), &kind, session)
                .map(|v| (v, None))
                .ok_or(limit::LIMITED)
        };
        if let Some(v) = key.as_deref().and_then(|k| kept.instead(tok.app_id(), &kind, k)) {
            return Ok((v, None));
        }
        if !kept.sit_out(tok.app_id(), &kind).await {
            return saved();
        }
        if kept.session() != session {
            return Err(EXPIRED);
        }
        let mut res =
            spotify_get_now_with(tok, url, query, kept, gate, endpoints, persist).await;
        // (only a moment, then it is asked once more)
        let left = kept.left_for(tok.app_id(), &kind);
        if matches!(res, Err(limit::LIMITED))
            && kept.session() == session
            && left > 0
            && kept.sit_out(tok.app_id(), &kind).await
            && kept.session() == session
        {
            res = spotify_get_now_with(tok, url, query, kept, gate, endpoints, persist).await
        }
        match res {
            Ok((v, fresh)) => {
                let mut active = Some(session);
                if url.ends_with("/v1/me") {
                    if let Some(id) = v["id"].as_str() {
                        active = kept.owner_if(id, session);
                    }
                }
                let Some(active) = active else {
                    return Err(EXPIRED);
                };
                if let Some(k) = &key {
                    kept.put_if(k, &v, active);
                }
                if kept.session() != active {
                    return Err(EXPIRED);
                }
                Ok((v, fresh))
            }
            Err(limit::LIMITED) => {
                if kept.left_for(tok.app_id(), &kind) == 0 {
                    kept.wait(tok.app_id(), None)
                }
                saved()
            }
            Err(e) => Err(e),
        }
    };
    let scope = tok.flight_scope(session);
    match key.as_deref() {
        Some(k) => in_flight.run(&scope, k, fetch).await,
        None => fetch.await,
    }
}

async fn spotify_get_now_with(
    tok: &Token,
    url: &str,
    query: &[(&str, &str)],
    kept: &limit::Answers,
    gate: &spotify_auth::RefreshGate,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<(Value, Option<Token>)> {
    let epoch = gate.epoch();
    let (active, mut refreshed) =
        ensure_active_token_with(tok, gate, endpoints, persist).await?;
    if matches!(active.auth, SpotifyAuth::WebSession { .. }) {
        if let Some(pf_res) = spotify_pathfinder_get(&active, url, query).await {
            let (val, r2) = pf_res?;
            if gate.epoch() != epoch {
                return Err(EXPIRED);
            }
            let final_ref = r2.or(refreshed);
            if let Some(t) = &final_ref {
                persist(t);
            }
            return Ok((val, final_ref));
        }
    }
    let c = client()?;
    let ask = |t: &Token| {
        let r = apply_sp_headers(c.get(url).query(query), t);
        let id = t.app_id().to_owned();
        let kind = limit::kind(url);
        async move {
            let _turn = kept.turn(&id, &kind).await;
            // (one that left before this one may have been told to wait)
            if kept.left_for(&id, &kind) > 0 {
                return Err(limit::LIMITED);
            }
            let mut no = None;
            let res = request_timed(r, &mut no).await;
            if let Some(Refusal { after, quota }) = no {
                kept.refused(&id, &kind, after, quota)
            }
            res
        }
    };
    let val = match ask(&active).await {
        // Refused before its time (signed out elsewhere, or the clock was changed).
        Err(EXPIRED) if refreshed.is_none() => {
            let next = renew_token_with(&active, gate, endpoints, persist).await?;
            let val = ask(&next).await?;
            refreshed = Some(next);
            val
        }
        other => other?,
    };
    Ok((val, refreshed.take()))
}

// ---------------------------------------------------------------------------
// Pathfinder persisted query hash scanner & Web-API-shaped translators
// ---------------------------------------------------------------------------

#[derive(Default, Serialize, Deserialize)]
struct PfHashDisk {
    main_url: String,
    hashes: std::collections::HashMap<String, String>,
}

#[derive(Default)]
struct PfHashCache {
    main_url: String,
    hashes: std::collections::HashMap<String, String>,
    loaded_disk: bool,
}

static PF_HASHES: std::sync::OnceLock<tokio::sync::Mutex<PfHashCache>> = std::sync::OnceLock::new();

fn pf_hash_cache() -> &'static tokio::sync::Mutex<PfHashCache> {
    PF_HASHES.get_or_init(|| tokio::sync::Mutex::new(PfHashCache::default()))
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn scan_hashes_in_js(js: &str, out: &mut std::collections::HashMap<String, String>) {
    for marker in [r#"","query",""#, r#"","mutation",""#] {
        let mut search_from = 0usize;
        while let Some(rel) = js[search_from..].find(marker) {
            let pos = search_from + rel;
            search_from = pos + marker.len();
            // Hash is the 64 chars right after marker, followed by '"'.
            let end = search_from + 64;
            let Some(hash) = js.get(search_from..end) else {
                continue;
            };
            if !is_hex64(hash) || js.as_bytes().get(end) != Some(&b'"') {
                continue;
            }
            // Operation name is between the preceding '"' and pos.
            let prefix = &js[..pos];
            let Some(quote_idx) = prefix.rfind('"') else {
                continue;
            };
            let op_name = &prefix[quote_idx + 1..];
            if !op_name.is_empty()
                && op_name.len() <= 128
                && op_name.bytes().all(|b| b.is_ascii_alphanumeric())
            {
                out.entry(op_name.to_owned())
                    .or_insert_with(|| hash.to_ascii_lowercase());
            }
        }
    }
}

fn balanced_braces(s: &str, start_from: usize) -> Option<(&str, usize)> {
    let rel = s[start_from..].find('{')?;
    let open = start_from + rel;
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    for (off, b) in s[open..].bytes().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    let end = open + off + 1;
                    return Some((&s[open + 1..end - 1], end));
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_js_id_str_map(body: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && !bytes[i].is_ascii_digit() {
            i += 1;
        }
        let id_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if id_start == i || i >= bytes.len() || bytes[i] != b':' {
            continue;
        }
        let id = &body[id_start..i];
        i += 1;
        if i >= bytes.len() || bytes[i] != b'"' {
            continue;
        }
        i += 1;
        let val_start = i;
        while i < bytes.len() && bytes[i] != b'"' {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let val = &body[val_start..i];
        i += 1;
        map.insert(id.to_owned(), val.to_owned());
    }
    map
}

fn parse_rspack_chunk_urls(main_js: &str, main_url: &str) -> Vec<(String, String)> {
    let Some(base) = Url::parse(main_url).ok() else {
        return vec![];
    };
    let Some(u_pos) = main_js
        .find(".u=e=>\"\"+(({")
        .or_else(|| main_js.find(".u=e=>"))
    else {
        return vec![];
    };
    let Some((names_body, next)) = balanced_braces(main_js, u_pos) else {
        return vec![];
    };
    let Some((hashes_body, _)) = balanced_braces(main_js, next) else {
        return vec![];
    };
    let names = parse_js_id_str_map(names_body);
    let hashes = parse_js_id_str_map(hashes_body);
    let mut out = Vec::with_capacity(hashes.len());
    for (id, hash) in hashes {
        if hash.is_empty() || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let stem = names.get(&id).cloned().unwrap_or(id);
        let file = format!("{stem}.{hash}.js");
        if let Ok(full) = base.join(&file) {
            let full = full.to_string();
            if is_spotifycdn_script_url(&full) {
                out.push((stem, full));
            }
        }
    }
    out
}

fn extract_spotifycdn_scripts(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut from = 0usize;
    while let Some(rel) = html[from..].find("https://") {
        let start = from + rel;
        let rest = &html[start..];
        let end = rest
            .find(|c: char| matches!(c, '"' | '\'' | ' ' | '>' | '<' | '\\'))
            .unwrap_or(rest.len());
        let url = &rest[..end];
        from = start + end.max(1);
        if is_spotifycdn_script_url(url) && !out.iter().any(|u| u == url) {
            out.push(url.to_owned());
        }
    }
    out
}

fn is_priority_chunk(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [
        "search", "artist", "album", "playlist", "library", "podcast", "show", "profile", "home",
        "browse",
    ]
    .iter()
    .any(|k| n.contains(k))
}

async fn fetch_js_text(c: &reqwest::Client, url: &str) -> Option<String> {
    let resp = c
        .get(url)
        .header("User-Agent", SP_WEB_UA)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = read_bounded(resp, 12 * 1024 * 1024).await?;
    String::from_utf8(bytes).ok()
}

fn save_pf_hashes_disk(main_url: &str, hashes: &std::collections::HashMap<String, String>) {
    let disk = PfHashDisk {
        main_url: main_url.to_owned(),
        hashes: hashes.clone(),
    };
    if let Ok(bytes) = serde_json::to_vec(&disk) {
        let _ = soranix_core::storage::write_private_file(&spotify_hashes_path(), &bytes);
    }
}

async fn get_pathfinder_hash(c: &reqwest::Client, op: &str, force_rescan: bool) -> Option<String> {
    let mut cache = pf_hash_cache().lock().await;
    if !cache.loaded_disk {
        cache.loaded_disk = true;
        if let Ok(bytes) = std::fs::read(spotify_hashes_path()) {
            if let Ok(disk) = serde_json::from_slice::<PfHashDisk>(&bytes) {
                cache.main_url = disk.main_url;
                cache.hashes = disk.hashes;
            }
        }
    }
    if !force_rescan {
        if let Some(h) = cache.hashes.get(op) {
            return Some(h.clone());
        }
    }

    let html_resp = c
        .get("https://open.spotify.com/")
        .header("User-Agent", SP_WEB_UA)
        .header("Accept", "text/html,application/xhtml+xml")
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .ok()?;
    let html_bytes = read_bounded(html_resp, 4 * 1024 * 1024).await?;
    let html = String::from_utf8(html_bytes).ok()?;
    let scripts = extract_spotifycdn_scripts(&html);
    let main_url = scripts
        .iter()
        .find(|u| {
            u.contains("/web-player.")
                && !u.contains("vendor~web-player.")
                && !u.contains("encore~web-player.")
        })
        .cloned()
        .unwrap_or_default();

    if !force_rescan && !main_url.is_empty() && cache.main_url == main_url {
        if let Some(h) = cache.hashes.get(op) {
            return Some(h.clone());
        }
    }
    if !main_url.is_empty() && cache.main_url != main_url {
        cache.main_url = main_url.clone();
        cache.hashes.clear();
    }

    let mut main_js = String::new();
    for url in &scripts {
        if let Some(js) = fetch_js_text(c, url).await {
            scan_hashes_in_js(&js, &mut cache.hashes);
            if *url == main_url {
                main_js = js;
            }
        }
    }

    if !cache.hashes.contains_key(op) && !main_js.is_empty() && !main_url.is_empty() {
        let mut chunks = parse_rspack_chunk_urls(&main_js, &main_url);
        chunks.retain(|(_, u)| !scripts.contains(u));
        chunks.sort_by_key(|(name, _)| !is_priority_chunk(name));
        let (priority, rest): (Vec<_>, Vec<_>) =
            chunks.into_iter().partition(|(n, _)| is_priority_chunk(n));
        for group in [priority, rest] {
            for batch in group.chunks(8) {
                let mut set = tokio::task::JoinSet::new();
                for (_, u) in batch {
                    let cc = c.clone();
                    let uu = u.clone();
                    set.spawn(async move { fetch_js_text(&cc, &uu).await });
                }
                while let Some(joined) = set.join_next().await {
                    if let Ok(Some(js)) = joined {
                        scan_hashes_in_js(&js, &mut cache.hashes);
                    }
                }
                if cache.hashes.contains_key(op) {
                    break;
                }
            }
            if cache.hashes.contains_key(op) {
                break;
            }
        }
    }

    if !cache.hashes.is_empty() {
        save_pf_hashes_disk(&cache.main_url, &cache.hashes);
    }
    cache.hashes.get(op).cloned()
}

async fn pathfinder_send_once(
    c: &reqwest::Client,
    tok: &Token,
    op: &str,
    hash: &str,
    variables: &Value,
) -> Result<(u16, Value)> {
    let mut req = c
        .post("https://api-partner.spotify.com/pathfinder/v2/query")
        .bearer_auth(&tok.access)
        .header("App-Platform", "WebPlayer")
        .header("User-Agent", SP_WEB_UA)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json;charset=UTF-8")
        .json(&json!({
            "variables": variables,
            "operationName": op,
            "extensions": {
                "persistedQuery": {
                    "version": 1,
                    "sha256Hash": hash,
                }
            }
        }));
    if let SpotifyAuth::WebSession {
        client_token: Some(ct),
        ..
    } = &tok.auth
    {
        req = req.header("client-token", ct);
    }
    let resp = req
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "Unable to contact Spotify")?;
    let code = resp.status().as_u16();
    let bytes = read_bounded(resp, 4 * 1024 * 1024)
        .await
        .unwrap_or_default();
    let val = serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null);
    Ok((code, val))
}

pub(super) async fn pathfinder_query(
    tok: &Token,
    op: &str,
    variables: Value,
) -> Result<(Value, Option<Token>)> {
    let c = client()?;
    let (mut active, mut refreshed) = ensure_active_token(tok).await?;

    // Ensure client-token is attached for WebPlayer Pathfinder requests.
    if let SpotifyAuth::WebSession {
        sp_dc,
        client_token,
    } = &active.auth
    {
        if client_token.is_none() {
            if let Some(ct) = fetch_client_token(&c, DEFAULT_SP_WEB_CLIENT_ID).await {
                active.auth = SpotifyAuth::WebSession {
                    sp_dc: sp_dc.clone(),
                    client_token: Some(ct),
                };
                refreshed = Some(active.clone());
            }
        }
    }

    let mut hash = get_pathfinder_hash(&c, op, false)
        .await
        .ok_or("Could not resolve Spotify query hash")?;
    let mut auth_retried = false;
    let mut hash_retried = false;

    loop {
        let (code, body) = pathfinder_send_once(&c, &active, op, &hash, &variables).await?;
        if code == 401 && !auth_retried {
            auth_retried = true;
            if let SpotifyAuth::WebSession { sp_dc, .. } = &active.auth {
                active = spotify_web_token(sp_dc).await?;
                refreshed = Some(active.clone());
                continue;
            }
            return Err("Spotify session expired — please sign in again.");
        }
        if code == 429 {
            return Err(limit::LIMITED);
        }
        let persisted_not_found = body["errors"].as_array().is_some_and(|errs| {
            errs.iter().any(|e| {
                e["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("PersistedQueryNotFound"))
            })
        });
        if persisted_not_found && !hash_retried {
            hash_retried = true;
            if let Some(new_hash) = get_pathfinder_hash(&c, op, true).await {
                hash = new_hash;
                continue;
            }
        }
        if code != 200 {
            return Err("Spotify could not complete the request.");
        }
        let data = body.get("data").cloned().unwrap_or(Value::Null);
        if data.is_null() {
            if let Some(err_msg) = body.pointer("/errors/0/message").and_then(Value::as_str) {
                if err_msg.to_ascii_lowercase().contains("rate limit") {
                    return Err(limit::LIMITED);
                }
            }
            return Err("Spotify returned an empty response.");
        }
        return Ok((data, refreshed));
    }
}

fn pf_id(uri: &str) -> &str {
    uri.rsplit(':').next().unwrap_or("")
}

fn pf_imgs(sources: &Value) -> Value {
    let mut items: Vec<&Value> = sources
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["url"].as_str().is_some_and(|u| !u.is_empty()))
        .collect();
    items.sort_by_key(|s| std::cmp::Reverse(s["width"].as_u64().unwrap_or(0)));
    Value::Array(
        items
            .into_iter()
            .map(|s| {
                json!({
                    "url": s["url"].as_str().unwrap_or(""),
                    "width": s["width"],
                    "height": s["height"],
                })
            })
            .collect(),
    )
}

fn pf_date(d: &Value) -> String {
    if let Some(iso) = d["isoString"].as_str() {
        let len = match d["precision"].as_str() {
            Some("YEAR") => 4,
            Some("MONTH") => 7,
            _ => 10,
        };
        return iso.chars().take(len).collect();
    }
    if let Some(y) = d["year"].as_u64() {
        return y.to_string();
    }
    String::new()
}

fn pf_artists(a: &Value) -> Value {
    Value::Array(
        a["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| {
                let uri = x["uri"].as_str().unwrap_or("");
                json!({
                    "type": "artist",
                    "id": pf_id(uri),
                    "uri": uri,
                    "name": x.pointer("/profile/name").and_then(Value::as_str).unwrap_or(""),
                })
            })
            .collect(),
    )
}

fn pf_map_profile(d: &Value) -> Option<Value> {
    let p = d
        .pointer("/me/profile")
        .or_else(|| d.get("profile"))
        .unwrap_or(d);
    let uri = p["uri"].as_str().unwrap_or("");
    let id = p["username"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| (!uri.is_empty()).then(|| pf_id(uri)))
        .or_else(|| p["id"].as_str().filter(|s| !s.is_empty()))?;
    let name = p["name"]
        .as_str()
        .or_else(|| p["display_name"].as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(id);
    Some(json!({
        "id": id,
        "display_name": name,
        "images": pf_imgs(p.pointer("/avatar/sources").unwrap_or(&p["images"])),
        "product": "free",
    }))
}

fn pf_map_track(d: &Value, album_override: Option<&Value>) -> Option<Value> {
    let uri = d["uri"].as_str()?;
    if !uri.starts_with("spotify:track:") {
        return None;
    }
    let id = pf_id(uri);
    if !valid_id(SP, id) {
        return None;
    }
    let dur = d
        .pointer("/trackDuration/totalMilliseconds")
        .or_else(|| d.pointer("/duration/totalMilliseconds"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let mut obj = json!({
        "type": "track",
        "id": id,
        "uri": uri,
        "name": d["name"].as_str().unwrap_or(""),
        "duration_ms": dur,
        "artists": pf_artists(&d["artists"]),
    });
    let al = album_override.or_else(|| d.get("albumOfTrack"));
    if let Some(al) = al {
        if let Some(al_uri) = al["uri"].as_str().filter(|s| !s.is_empty()) {
            obj["album"] = json!({
                "type": "album",
                "id": pf_id(al_uri),
                "uri": al_uri,
                "name": al["name"].as_str().unwrap_or(""),
                "images": pf_imgs(al.pointer("/coverArt/sources").unwrap_or(&Value::Null)),
            });
        }
    }
    Some(obj)
}

fn pf_map_album(a: &Value) -> Option<Value> {
    let uri = a["uri"].as_str()?;
    let id = pf_id(uri);
    if !valid_id(SP, id) {
        return None;
    }
    Some(json!({
        "type": "album",
        "id": id,
        "uri": uri,
        "name": a["name"].as_str().unwrap_or(""),
        "artists": pf_artists(&a["artists"]),
        "release_date": pf_date(&a["date"]),
        "images": pf_imgs(a.pointer("/coverArt/sources").unwrap_or(&Value::Null)),
    }))
}

fn pf_map_artist(a: &Value) -> Option<Value> {
    let uri = a["uri"].as_str()?;
    let id = pf_id(uri);
    if !valid_id(SP, id) {
        return None;
    }
    Some(json!({
        "type": "artist",
        "id": id,
        "uri": uri,
        "name": a.pointer("/profile/name").and_then(Value::as_str).unwrap_or(""),
        "genres": [],
        "images": pf_imgs(a.pointer("/visuals/avatarImage/sources").unwrap_or(&Value::Null)),
    }))
}

fn pf_map_playlist(p: &Value) -> Option<Value> {
    let uri = p["uri"].as_str()?;
    let id = pf_id(uri);
    if !valid_id(SP, id) {
        return None;
    }
    let owner_name = p
        .pointer("/ownerV2/data/name")
        .and_then(Value::as_str)
        .unwrap_or("");
    let owner = pf_id(
        p.pointer("/ownerV2/data/uri")
            .and_then(Value::as_str)
            .unwrap_or(""),
    );
    let imgs = p.pointer("/images/items/0/sources").unwrap_or(&Value::Null);
    Some(json!({
        "type": "playlist",
        "id": id,
        "uri": uri,
        "name": p["name"].as_str().unwrap_or(""),
        "owner": { "display_name": owner_name, "id": owner },
        "images": pf_imgs(imgs),
    }))
}

fn pf_map_library_playlist(x: &Value) -> Option<Value> {
    let d = x
        .pointer("/item/data")
        .or_else(|| x.get("data"))
        .unwrap_or(x);
    let uri = d["uri"]
        .as_str()
        .or_else(|| x.pointer("/item/_uri").and_then(Value::as_str))?;
    if !uri.starts_with("spotify:playlist:") {
        return None;
    }
    let id = pf_id(uri);
    if !valid_id(SP, id) {
        return None;
    }
    let owner_name = d
        .pointer("/ownerV2/data/name")
        .and_then(Value::as_str)
        .unwrap_or("");
    let owner = pf_id(
        d.pointer("/ownerV2/data/uri")
            .and_then(Value::as_str)
            .unwrap_or(""),
    );
    let imgs = d.pointer("/images/items/0/sources").unwrap_or(&Value::Null);
    Some(json!({
        "type": "playlist",
        "id": id,
        "uri": uri,
        "name": d["name"].as_str().unwrap_or(""),
        "owner": { "display_name": owner_name, "id": owner },
        "collaborative": d["collaborative"],
        "images": pf_imgs(imgs),
    }))
}

fn pf_map_show(raw: &Value, fallback_uri: &str) -> Option<Value> {
    let d = raw.get("data").unwrap_or(raw);
    let uri = d["uri"]
        .as_str()
        .or_else(|| raw["_uri"].as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_uri);
    if !uri.starts_with("spotify:show:") {
        return None;
    }
    let id = pf_id(uri);
    if !valid_id(SP, id) {
        return None;
    }
    let publisher = d
        .pointer("/publisher/name")
        .and_then(Value::as_str)
        .or_else(|| d["publisher"].as_str())
        .unwrap_or("");
    Some(json!({
        "type": "show",
        "id": id,
        "uri": uri,
        "name": d["name"].as_str().unwrap_or(""),
        "publisher": publisher,
        "images": pf_imgs(d.pointer("/coverArt/sources").unwrap_or(&d["images"])),
    }))
}

fn pf_map_episode(x: &Value) -> Option<Value> {
    let raw = x
        .pointer("/entity/data")
        .or_else(|| x.pointer("/itemV2/data"))
        .or_else(|| x.get("data"))
        .unwrap_or(x);
    let uri = raw["uri"]
        .as_str()
        .or_else(|| x.pointer("/entity/_uri").and_then(Value::as_str))?;
    if !uri.starts_with("spotify:episode:") {
        return None;
    }
    let id = pf_id(uri);
    if !valid_id(SP, id) {
        return None;
    }
    Some(json!({
        "type": "episode",
        "id": id,
        "uri": uri,
        "name": raw["name"].as_str().unwrap_or(""),
        "duration_ms": raw.pointer("/duration/totalMilliseconds").and_then(Value::as_u64).unwrap_or(0),
        "release_date": pf_date(&raw["releaseDate"]),
        "images": pf_imgs(raw.pointer("/coverArt/sources").unwrap_or(&Value::Null)),
    }))
}

fn pf_page(base_url: &Url, items: Vec<Value>, total: u64, offset: u64, limit: u64) -> Value {
    let next = if !items.is_empty() && offset.saturating_add(limit) < total {
        let mut next_u = base_url.clone();
        let pairs: Vec<(String, String)> = next_u
            .query_pairs()
            .filter(|(k, _)| k != "offset" && k != "limit")
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        {
            let mut qp = next_u.query_pairs_mut();
            qp.clear();
            for (k, v) in pairs {
                qp.append_pair(&k, &v);
            }
            qp.append_pair("offset", &offset.saturating_add(limit).to_string());
            qp.append_pair("limit", &limit.to_string());
        }
        Value::String(next_u.to_string())
    } else {
        Value::Null
    };
    json!({
        "items": items,
        "total": total,
        "offset": offset,
        "limit": limit,
        "next": next,
    })
}

fn pf_library_vars(filter: &str, offset: u64, limit: u64, flatten: bool) -> Value {
    json!({
        "filters": [filter],
        "order": null,
        "textFilter": "",
        "features": [],
        "limit": limit,
        "offset": offset,
        "flatten": flatten,
        "expandedFolders": [],
        "folderUri": null,
        "includeFoldersWhenFlattening": !flatten,
    })
}

async fn spotify_pathfinder_get(
    tok: &Token,
    url: &str,
    query: &[(&str, &str)],
) -> Option<Result<(Value, Option<Token>)>> {
    let mut parsed = Url::parse(url).ok()?;
    if !query.is_empty() {
        let mut qp = parsed.query_pairs_mut();
        for (k, v) in query {
            qp.append_pair(k, v);
        }
    }
    let path = parsed.path().strip_prefix("/v1").unwrap_or(parsed.path());
    let q_get = |name: &str| -> Option<String> {
        parsed
            .query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    let off = q_get("offset")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let lim = q_get("limit")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(50)
        .clamp(1, 100);

    // /me
    if path == "/me" {
        return Some(
            async {
                let (d, r) = pathfinder_query(tok, "profileAttributes", json!({})).await?;
                let me = pf_map_profile(&d).ok_or("Could not read your Spotify profile")?;
                Ok((me, r))
            }
            .await,
        );
    }

    // /me/tracks
    if path == "/me/tracks" {
        return Some(
            async {
                let (d, r) = pathfinder_query(
                    tok,
                    "fetchLibraryTracks",
                    json!({ "offset": off, "limit": lim }),
                )
                .await?;
                let tracks = d.pointer("/me/library/tracks").unwrap_or(&Value::Null);
                let items: Vec<Value> = tracks["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| {
                        let raw = x
                            .pointer("/track/data")
                            .or_else(|| x.pointer("/itemV2/data"))
                            .or_else(|| x.get("track"))?;
                        let mut raw_owned = raw.clone();
                        if raw_owned.get("uri").and_then(Value::as_str).is_none() {
                            if let Some(u) = x
                                .pointer("/track/_uri")
                                .or_else(|| x.pointer("/track/uri"))
                                .or_else(|| x.pointer("/itemV2/_uri"))
                                .or_else(|| x.get("uri"))
                                .and_then(Value::as_str)
                            {
                                raw_owned["uri"] = Value::String(u.to_owned());
                            }
                        }
                        let t = pf_map_track(&raw_owned, None)?;
                        Some(json!({ "track": t, "added_at": x["addedAt"]["isoString"] }))
                    })
                    .collect();
                let total = tracks["totalCount"]
                    .as_u64()
                    .unwrap_or(off.saturating_add(items.len() as u64));
                Ok((pf_page(&parsed, items, total, off, lim), r))
            }
            .await,
        );
    }

    // /me/playlists
    if path == "/me/playlists" {
        return Some(
            async {
                let (d, r) = pathfinder_query(
                    tok,
                    "libraryV3",
                    pf_library_vars("Playlists", off, lim, true),
                )
                .await?;
                let lib = d.pointer("/me/libraryV3").unwrap_or(&Value::Null);
                let items: Vec<Value> = lib["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(pf_map_library_playlist)
                    .collect();
                let total = lib["totalCount"]
                    .as_u64()
                    .unwrap_or(off.saturating_add(items.len() as u64));
                Ok((pf_page(&parsed, items, total, off, lim), r))
            }
            .await,
        );
    }

    // /me/albums
    if path == "/me/albums" {
        return Some(
            async {
                let (d, r) =
                    pathfinder_query(tok, "libraryV3", pf_library_vars("Albums", off, lim, false))
                        .await?;
                let lib = d.pointer("/me/libraryV3").unwrap_or(&Value::Null);
                let items: Vec<Value> = lib["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| {
                        let raw = x.pointer("/item/data").or_else(|| x.get("item"))?;
                        let mut raw_owned = raw.clone();
                        if raw_owned.get("uri").and_then(Value::as_str).is_none() {
                            if let Some(u) = x.pointer("/item/_uri").and_then(Value::as_str) {
                                raw_owned["uri"] = Value::String(u.to_owned());
                            }
                        }
                        Some(json!({ "album": pf_map_album(&raw_owned)? }))
                    })
                    .collect();
                let total = lib["totalCount"]
                    .as_u64()
                    .unwrap_or(off.saturating_add(items.len() as u64));
                Ok((pf_page(&parsed, items, total, off, lim), r))
            }
            .await,
        );
    }

    // /me/following?type=artist
    if path == "/me/following" && q_get("type").as_deref() == Some("artist") {
        return Some(
            async {
                let (d, r) = pathfinder_query(
                    tok,
                    "libraryV3",
                    pf_library_vars("Artists", off, lim, false),
                )
                .await?;
                let lib = d.pointer("/me/libraryV3").unwrap_or(&Value::Null);
                let items: Vec<Value> = lib["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| {
                        let raw = x.pointer("/item/data").or_else(|| x.get("item"))?;
                        let mut raw_owned = raw.clone();
                        if raw_owned.get("uri").and_then(Value::as_str).is_none() {
                            if let Some(u) = x.pointer("/item/_uri").and_then(Value::as_str) {
                                raw_owned["uri"] = Value::String(u.to_owned());
                            }
                        }
                        pf_map_artist(&raw_owned)
                    })
                    .collect();
                let total = lib["totalCount"].as_u64().unwrap_or(items.len() as u64);
                Ok((
                    json!({ "artists": pf_page(&parsed, items, total, off, lim) }),
                    r,
                ))
            }
            .await,
        );
    }

    // /me/shows
    if path == "/me/shows" {
        return Some(
            async {
                let (d, r) = pathfinder_query(
                    tok,
                    "libraryV3",
                    pf_library_vars("Podcasts & Shows", off, lim, false),
                )
                .await?;
                let lib = d.pointer("/me/libraryV3").unwrap_or(&Value::Null);
                let items: Vec<Value> = lib["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| {
                        let fallback = x
                            .pointer("/item/_uri")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let raw = x.pointer("/item/data").or_else(|| x.get("item"))?;
                        Some(json!({ "show": pf_map_show(raw, fallback)? }))
                    })
                    .collect();
                let total = lib["totalCount"]
                    .as_u64()
                    .unwrap_or(off.saturating_add(items.len() as u64));
                Ok((pf_page(&parsed, items, total, off, lim), r))
            }
            .await,
        );
    }

    // /playlists/{id}/tracks
    if let Some(rest) = path.strip_prefix("/playlists/") {
        if let Some(id) = rest
            .strip_suffix("/tracks")
            .or_else(|| rest.strip_suffix("/items"))
        {
            if valid_id(SP, id) {
                return Some(
                    async {
                        let (d, r) = pathfinder_query(
                            tok,
                            "fetchPlaylist",
                            json!({
                                "uri": format!("spotify:playlist:{id}"),
                                "offset": off,
                                "limit": lim,
                                "enableWatchFeedEntrypoint": false,
                            }),
                        )
                        .await?;
                        let content = d.pointer("/playlistV2/content").unwrap_or(&Value::Null);
                        let items: Vec<Value> = content["items"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|x| {
                                let t = pf_map_track(x.pointer("/itemV2/data")?, None)?;
                                Some(json!({
                                    "track": t, "uid": x["uid"], "added_at": x["addedAt"]["isoString"]
                                }))
                            })
                            .collect();
                        let total = content["totalCount"]
                            .as_u64()
                            .unwrap_or(off.saturating_add(items.len() as u64));
                        Ok((pf_page(&parsed, items, total, off, lim), r))
                    }
                    .await,
                );
            }
        }
    }

    // /albums/{id}/tracks
    if let Some(rest) = path.strip_prefix("/albums/") {
        if let Some(id) = rest.strip_suffix("/tracks") {
            if valid_id(SP, id) {
                return Some(
                    async {
                        let (d, r) = pathfinder_query(
                            tok,
                            "getAlbum",
                            json!({
                                "uri": format!("spotify:album:{id}"),
                                "locale": "",
                                "offset": off,
                                "limit": lim,
                            }),
                        )
                        .await?;
                        let tracks = d.pointer("/albumUnion/tracksV2").unwrap_or(&Value::Null);
                        let items: Vec<Value> = tracks["items"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|x| pf_map_track(&x["track"], None))
                            .collect();
                        let total = tracks["totalCount"]
                            .as_u64()
                            .unwrap_or(off.saturating_add(items.len() as u64));
                        Ok((pf_page(&parsed, items, total, off, lim), r))
                    }
                    .await,
                );
            }
        }
    }

    // /artists/{id}/albums
    if let Some(rest) = path.strip_prefix("/artists/") {
        if let Some(id) = rest.strip_suffix("/albums") {
            if valid_id(SP, id) {
                return Some(
                    async {
                        let disc_res = pathfinder_query(
                            tok,
                            "queryArtistDiscographyAll",
                            json!({
                                "uri": format!("spotify:artist:{id}"),
                                "offset": off,
                                "limit": lim,
                                "order": "DATE_DESC",
                            }),
                        )
                        .await;
                        if let Ok((d, r)) = disc_res {
                            let all = d
                                .pointer("/artistUnion/discography/all")
                                .unwrap_or(&Value::Null);
                            let items: Vec<Value> = all["items"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|x| pf_map_album(x.pointer("/releases/items/0")?))
                                .collect();
                            let total = all["totalCount"]
                                .as_u64()
                                .unwrap_or(off.saturating_add(items.len() as u64));
                            return Ok((pf_page(&parsed, items, total, off, lim), r));
                        }
                        // Fallback to queryArtistOverview discography sections
                        let (d, r) = pathfinder_query(
                            tok,
                            "queryArtistOverview",
                            json!({
                                "uri": format!("spotify:artist:{id}"),
                                "locale": "",
                                "includePrerelease": false,
                            }),
                        )
                        .await?;
                        let mut items = Vec::new();
                        for sec in ["albums", "singles"] {
                            let arr = d
                                .pointer(&format!("/artistUnion/discography/{sec}/items"))
                                .and_then(Value::as_array);
                            for x in arr.into_iter().flatten() {
                                if let Some(al) =
                                    x.pointer("/releases/items/0").and_then(pf_map_album)
                                {
                                    items.push(al);
                                }
                            }
                        }
                        let total = items.len() as u64;
                        Ok((pf_page(&parsed, items, total, 0, total), r))
                    }
                    .await,
                );
            }
        }
    }

    // /shows/{id}/episodes
    if let Some(rest) = path.strip_prefix("/shows/") {
        if let Some(id) = rest.strip_suffix("/episodes") {
            if valid_id(SP, id) {
                return Some(
                    async {
                        let (d, r) = pathfinder_query(
                            tok,
                            "queryPodcastEpisodes",
                            json!({
                                "uri": format!("spotify:show:{id}"),
                                "offset": off,
                                "limit": lim,
                            }),
                        )
                        .await?;
                        let eps = d
                            .pointer("/podcastUnionV2/episodesV2")
                            .unwrap_or(&Value::Null);
                        let items: Vec<Value> = eps["items"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(pf_map_episode)
                            .collect();
                        let total = eps["totalCount"]
                            .as_u64()
                            .unwrap_or(off.saturating_add(items.len() as u64));
                        Ok((pf_page(&parsed, items, total, off, lim), r))
                    }
                    .await,
                );
            }
        }
    }

    // /search
    if path == "/search" {
        let term = q_get("q").unwrap_or_default();
        let types_raw = q_get("type").unwrap_or_else(|| "track".into());
        let types: Vec<String> = types_raw
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .collect();
        return Some(
            async {
                let (d, r) = pathfinder_query(
                    tok,
                    "searchDesktop",
                    json!({
                        "searchTerm": term,
                        "offset": off,
                        "limit": lim,
                        "numberOfTopResults": 5,
                        "includeAudiobooks": false,
                        "includePreReleases": false,
                        "includeLocalConcertsField": false,
                        "includeArtistHasConcertsField": false,
                    }),
                )
                .await?;
                let s = d.get("searchV2").unwrap_or(&Value::Null);
                let mut out = json!({});
                if types.iter().any(|t| t == "track") {
                    let sec = &s["tracksV2"];
                    let items: Vec<Value> = sec["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| pf_map_track(x.pointer("/item/data")?, None))
                        .collect();
                    let total = sec["totalCount"].as_u64().unwrap_or(items.len() as u64);
                    out["tracks"] = pf_page(&parsed, items, total, off, lim);
                }
                if types.iter().any(|t| t == "album") {
                    let sec = &s["albumsV2"];
                    let items: Vec<Value> = sec["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| pf_map_album(&x["data"]))
                        .collect();
                    let total = sec["totalCount"].as_u64().unwrap_or(items.len() as u64);
                    out["albums"] = pf_page(&parsed, items, total, off, lim);
                }
                if types.iter().any(|t| t == "artist") {
                    let sec = &s["artists"];
                    let items: Vec<Value> = sec["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| pf_map_artist(&x["data"]))
                        .collect();
                    let total = sec["totalCount"].as_u64().unwrap_or(items.len() as u64);
                    out["artists"] = pf_page(&parsed, items, total, off, lim);
                }
                if types.iter().any(|t| t == "playlist") {
                    let sec = &s["playlists"];
                    let items: Vec<Value> = sec["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| pf_map_playlist(&x["data"]))
                        .collect();
                    let total = sec["totalCount"].as_u64().unwrap_or(items.len() as u64);
                    out["playlists"] = pf_page(&parsed, items, total, off, lim);
                }
                if types.iter().any(|t| t == "show") {
                    let sec = &s["podcasts"];
                    let items: Vec<Value> = sec["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| pf_map_show(&x["data"], ""))
                        .collect();
                    let total = sec["totalCount"].as_u64().unwrap_or(items.len() as u64);
                    out["shows"] = pf_page(&parsed, items, total, off, lim);
                }
                Ok((out, r))
            }
            .await,
        );
    }

    None
}
/// One client for every call, so an open connection is used again. Building a client anew
/// reads the system's certificates and makes each call start with a new TLS handshake.
pub(super) fn client() -> Result<reqwest::Client> {
    static CLIENT: std::sync::OnceLock<Option<reqwest::Client>> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(20))
                .build()
                .ok()
        })
        .clone()
        .ok_or("Network unavailable")
}
/// The service no longer takes this sign-in.
const EXPIRED: &str = "Your sign-in has expired. Please sign in again.";
fn retry_after(resp: &reqwest::Response) -> Option<u64> {
    let v = resp.headers().get("retry-after")?;
    v.to_str().ok()?.trim().parse().ok()
}
/// The service wants to be left alone, maybe for so many seconds, or because its quota is used up.
pub(super) struct Refusal {
    pub after: Option<u64>,
    pub quota: bool,
}
impl Refusal {
    pub async fn read(resp: reqwest::Response) -> Self {
        let after = retry_after(&resp);
        let why = read_bounded(resp, 64 * 1024).await.unwrap_or_default();
        let quota = String::from_utf8_lossy(&why).contains("QUOTA_EXCEEDED");
        Self { after, quota }
    }
}
/// For everything but Spotify, whose waits are kept in limit.rs: a wait of a few seconds is
/// sat out here.
pub(super) async fn request(r: reqwest::RequestBuilder) -> Result<Value> {
    let again = r.try_clone();
    let mut wait = None;
    let res = request_timed(r, &mut wait).await;
    match (again, wait) {
        (Some(again), Some(Refusal { after: Some(n), .. })) if (1..=5).contains(&n) => {
            tokio::time::sleep(Duration::from_secs(n)).await;
            request_timed(again, &mut None).await
        }
        _ => res,
    }
}
/// `no` is what the service said when it was asked too often.
async fn request_timed(r: reqwest::RequestBuilder, no: &mut Option<Refusal>) -> Result<Value> {
    let mut resp = r
        .send()
        .await
        .map_err(|_| "Unable to contact the music service")?;
    match resp.status().as_u16() {
        200 => {}
        401 => return Err(EXPIRED),
        400 | 403 => return Err("Access denied. Check your developer app, sign-in and API quota."),
        429 => {
            *no = Some(Refusal::read(resp).await);
            return Err(limit::LIMITED);
        }
        _ => return Err("The music service could not complete the request"),
    }
    let mut data = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| "Incomplete reply")? {
        if data.len() + chunk.len() > 4 * 1024 * 1024 {
            return Err("Response too large");
        }
        data.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&data).map_err(|_| "Unexpected response from the service")
}
#[cfg(test)]
fn callback(line: &str, state: &str, expected_path: &str) -> Option<Result<String>> {
    match spotify_auth::parse_callback(line, state, expected_path, 8888) {
        spotify_auth::CallbackAction::Code(code) => Some(Ok(code)),
        spotify_auth::CallbackAction::OAuthError(err) => Some(Err(err.message())),
        spotify_auth::CallbackAction::NotFound | spotify_auth::CallbackAction::BadState => None,
    }
}
pub fn open(url: &str) -> bool {
    // GIO can pick a browser that isn't the default any more: Windows 11 keeps the choice in
    // a newer place than the one it reads.
    #[cfg(windows)]
    return win::open_link(url);
    #[cfg(not(windows))]
    open_with_gio(url)
}
#[cfg(not(windows))]
fn open_with_gio(url: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        // Prefer xdg-open with a clean environment so host browsers/file managers do not inherit
        // the AppImage's bundled GIO/GSettings/GdkPixbuf paths.
        let mut cmd = std::process::Command::new("xdg-open");
        cmd.arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        package::clean_env(&mut cmd);
        if cmd.spawn().is_ok() {
            return true;
        }
    }
    if gtk::gio::AppInfo::launch_default_for_uri(url, None::<&gtk::gio::AppLaunchContext>).is_ok() {
        return true;
    }
    #[cfg(target_os = "macos")]
    {
        return std::process::Command::new("open").arg(url).spawn().is_ok();
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}
/// The Spotify app a song goes to: the one on this computer, or another desktop app. With
/// `any` also what plays right now, such as a phone.
fn pick_app(devices: &Value, computer: &str, any: bool) -> Option<(String, String)> {
    let all = devices["devices"].as_array()?;
    let usable = |d: &&Value| d["id"].is_string() && d["is_restricted"].as_bool() != Some(true);
    let desk = |d: &&Value| d["type"].as_str() == Some("Computer");
    let here = |d: &&Value| {
        !computer.is_empty()
            && d["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(computer))
    };
    let on = |d: &&Value| d["is_active"].as_bool() == Some(true);
    let list = || all.iter().filter(usable);
    let found = list()
        .find(|d| desk(d) && here(d))
        .or_else(|| list().find(|d| desk(d) && on(d)))
        .or_else(|| list().find(desk))
        .or_else(|| list().find(on).filter(|_| any))?;
    Some((
        found["id"].as_str()?.into(),
        found["name"].as_str().unwrap_or("Spotify").into(),
    ))
}
/// Starts Spotify's own app in the background. False: it isn't installed, or not known where.
fn start_spotify_app() -> bool {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA")
            .map(|d| PathBuf::from(d).join(r"Spotify\Spotify.exe"))
            .filter(|p| p.is_file())
            .is_some_and(|p| {
                std::process::Command::new(p)
                    .arg("--minimized")
                    .spawn()
                    .is_ok()
            })
    }
    #[cfg(target_os = "linux")]
    {
        let mut cmd = std::process::Command::new("spotify");
        cmd.arg("--minimized")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        package::clean_env(&mut cmd);
        cmd.spawn().is_ok()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    false
}
/// Sends a song to the Spotify app. The app used before is tried first: that is one request
/// to Spotify for a song instead of two. Also gives back a renewed login.
async fn start_in_spotify_app(
    mut tok: Token,
    uri: String,
    known: Option<(String, String)>,
) -> (Option<Token>, Result<(String, String)>) {
    const DEVICES: &str = "https://api.spotify.com/v1/me/player/devices";
    const PLAY: &str = "https://api.spotify.com/v1/me/player/play";
    let mut renewed = None;
    let computer = std::env::var("COMPUTERNAME")
        .or_else(|_| std::fs::read_to_string("/etc/hostname"))
        .unwrap_or_default()
        .trim()
        .to_owned();
    let mut target = known;
    let mut asked = false;
    // Spotify goes on listing an app that was closed, and even takes songs for it: only an
    // app that runs can play.
    #[cfg(windows)]
    let cold = {
        let runs = tokio::task::spawn_blocking(|| super::tap::runs("spotify.exe")).await;
        !runs.unwrap_or(true)
    };
    #[cfg(not(windows))]
    let cold = false;
    if cold {
        target = None;
        if !start_spotify_app() {
            return (
                renewed,
                Err("Open the Spotify app on this computer and sign in there, then press play."),
            );
        }
    }
    loop {
        let again = target.is_some();
        if target.is_none() {
            asked = true;
            let mut started = cold;
            // (the app needs some seconds until Spotify lists it)
            for wait in [if cold { 5 } else { 0 }, 4, 3, 4, 5] {
                tokio::time::sleep(Duration::from_secs(wait)).await;
                let (devices, new) = match spotify_get(&tok, DEVICES, &[]).await {
                    Ok(v) => v,
                    Err(e) => return (renewed, Err(e)),
                };
                if let Some(t) = new {
                    tok = t.clone();
                    renewed = Some(t);
                }
                target = pick_app(&devices, &computer, false);
                if target.is_none() && !started {
                    started = start_spotify_app();
                    if !started {
                        target = pick_app(&devices, &computer, true);
                        break;
                    }
                }
                if target.is_some() {
                    break;
                }
            }
        }
        let Some((id, name)) = target.take() else {
            return (
                renewed,
                Err("Open the Spotify app on this computer and sign in there, then press play."),
            );
        };
        let sent = spotify_api_send(
            &tok,
            reqwest::Method::PUT,
            PLAY,
            &[("device_id", id.as_str())],
            Some(json!({ "uris": [uri] })),
        )
        .await;
        let code = match sent {
            Ok((code, _, new)) => {
                if let Some(t) = new {
                    tok = t.clone();
                    renewed = Some(t);
                }
                code
            }
            Err(e) => return (renewed, Err(e)),
        };
        let done = match code {
            200..=299 => Ok((id, name)),
            // The app was closed since: look for it once more.
            404 if again && !asked => continue,
            401 => Err("Spotify wants you to sign in again."),
            403 => Err("Spotify didn't allow it. Playing needs Spotify Premium."),
            429 => Err("Spotify asks to wait. Try again in a few minutes."),
            _ => Err("The Spotify app didn't take the song. Press play to try again."),
        };
        return (renewed, done);
    }
}
pub(super) fn normalize_match_text(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Songs that were found on YouTube Music for Spotify songs. Safe to delete at any time.
fn matches_path() -> PathBuf {
    root().join("spotify-matches.json")
}
/// Find a song on YouTube Music that plays here, and its sound. Many album songs are not
/// available in every country, and then another version of the same song (its video) often is.
pub(super) async fn sound_for(target: &Track, known: Option<String>) -> Result<(String, Url)> {
    // A song that may still play with yt-dlp, which is slow.
    let mut slow = None;
    if let Some(id) = &known {
        match ytm::direct(id).await {
            Ok(url) => return Ok((id.clone(), url)),
            Err(ytm::No::Robot) => return Err(ytm::ROBOT),
            Err(ytm::No::Failed) => slow = Some(id.clone()),
            Err(ytm::No::Blocked) => {}
        }
    }
    let q = format!("{} {}", target.artist, target.title);
    let (songs, all) = tokio::join!(ytm::search(q.clone(), 1, None), ytm::search(q, 0, None));
    let mut rows = vec![];
    let mut failed = None;
    for part in [songs, all] {
        match part {
            Ok((more, _)) => rows.extend(more),
            Err(e) => failed = Some(e),
        }
    }
    let ids: Vec<String> = ytm_matches(target, &rows)
        .into_iter()
        .map(|t| t.id.clone())
        .filter(|id| known.as_ref() != Some(id) && *id != target.id)
        .take(3)
        .collect();
    if ids.is_empty() && known.is_none() {
        return Err(failed.unwrap_or("Not found on YouTube Music."));
    }
    for id in ids {
        match ytm::direct(&id).await {
            Ok(url) => return Ok((id, url)),
            Err(ytm::No::Robot) => return Err(ytm::ROBOT),
            Err(ytm::No::Failed) => slow = slow.or(Some(id)),
            Err(ytm::No::Blocked) => {}
        }
    }
    const NOT_HERE: &str = "YouTube Music doesn't play this song here.";
    let id = slow.ok_or(NOT_HERE)?;
    match ytm::stream(&id).await {
        Some(url) => Ok((id, url)),
        None => Err(NOT_HERE),
    }
}
/// The candidates that are the same song, the best first.
fn ytm_matches<'a>(target: &Track, candidates: &'a [Track]) -> Vec<&'a Track> {
    let t_title = normalize_match_text(&target.title);
    let t_artist = normalize_match_text(&target.artist);
    let artist_words: Vec<&str> = t_artist
        .split_whitespace()
        .filter(|w| w.len() >= 2)
        .collect();
    // Other people's versions, unless that is what was asked for.
    const OTHER: [&str; 11] = [
        "karaoke",
        "originally performed",
        "made popular",
        "tribute",
        "backing",
        "instrumental",
        "cover",
        "nightcore",
        "sped up",
        "slowed",
        "8d",
    ];
    let mut ranked: Vec<(i32, &Track)> = candidates
        .iter()
        .filter(|c| c.kind == "track" && c.service == YT)
        .filter_map(|c| {
            let mut score: i32 = 0;
            let c_title = normalize_match_text(&c.title);
            let c_artist = normalize_match_text(&c.artist);
            if !t_title.is_empty() {
                if c_title == t_title {
                    score += 60;
                } else if c_title.contains(&t_title) || t_title.contains(&c_title) {
                    score += 30;
                }
            }
            if !artist_words.is_empty() {
                let hits = artist_words
                    .iter()
                    .filter(|w| c_artist.contains(**w) || c_title.contains(**w))
                    .count() as i32;
                if hits == 0 {
                    return None;
                }
                score += hits.min(4) * 15;
            }
            if target.dur > 0 && c.dur > 0 {
                let diff_ms = target.dur.abs_diff(c.dur);
                if diff_ms <= 5_000 {
                    score += 30;
                } else if diff_ms <= 10_000 {
                    score += 20;
                } else if diff_ms <= 25_000 {
                    score += 5;
                } else if diff_ms > 60_000 {
                    score -= 35;
                }
            }
            if OTHER
                .iter()
                .any(|w| c_title.contains(w) && !t_title.contains(w))
            {
                score -= 80;
            }
            (score >= 60).then_some((score, c))
        })
        .collect();
    ranked.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    let mut seen = std::collections::HashSet::new();
    ranked.retain(|(_, c)| seen.insert(c.id.clone()));
    ranked.into_iter().map(|(_, c)| c).collect()
}

pub(super) async fn spotify_api_send(
    tok: &Token,
    method: reqwest::Method,
    url: &str,
    query: &[(&str, &str)],
    body: Option<Value>,
) -> Result<(u16, Option<Value>, Option<Token>)> {
    spotify_api_send_with(
        tok,
        method,
        url,
        query,
        body,
        limit::answers(),
        spotify_auth::RefreshGate::global(),
        &spotify_auth::SpotifyEndpoints::production(),
        &keep_token,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn spotify_api_send_with(
    tok: &Token,
    method: reqwest::Method,
    url: &str,
    query: &[(&str, &str)],
    body: Option<Value>,
    kept: &limit::Answers,
    gate: &spotify_auth::RefreshGate,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<(u16, Option<Value>, Option<Token>)> {
    // (its other addresses count for themselves)
    let counts = !url.contains("spclient");
    // Play, pause and the like are for now: seconds later they would come as a surprise.
    let waits = !url.contains("/me/player");
    let kind = limit::kind(url);
    let free = match waits {
        true => kept.sit_out(tok.app_id(), &kind).await,
        false => kept.left_for(tok.app_id(), &kind) == 0,
    };
    if counts && !free {
        kept.saved(None, &kind);
        return Ok((429, None, None));
    }
    let changes = method != reqwest::Method::GET && !url.contains("/me/player");
    let c = client()?;
    let (mut active, mut refreshed) =
        ensure_active_token_with(tok, gate, endpoints, persist).await?;
    let mut retried_limit = false;
    let resp = loop {
        let mut req = apply_sp_headers(c.request(method.clone(), url).query(query), &active);
        if let Some(Value::String(picture)) = body.as_ref() {
            // (a playlist's picture is sent as it is, in letters)
            req = req.header(reqwest::header::CONTENT_TYPE, "image/jpeg").body(picture.clone());
        } else if let Some(b) = body.as_ref() {
            req = req.json(b);
        } else if matches!(method, reqwest::Method::PUT | reqwest::Method::POST) {
            // Spotify refuses a change that doesn't say how long it is (411), also an empty one.
            req = req.header(reqwest::header::CONTENT_LENGTH, 0);
        }
        // (the buttons of the player don't stand in line)
        let turn = match counts && waits {
            true => Some(kept.turn(active.app_id(), &kind).await),
            false => None,
        };
        if turn.is_some() && kept.left_for(active.app_id(), &kind) > 0 {
            // (one that left before this one was told to wait)
            drop(turn);
            if !retried_limit && kept.sit_out(active.app_id(), &kind).await {
                retried_limit = true;
                continue;
            }
            kept.saved(None, &kind);
            return Ok((429, None, refreshed));
        }
        let resp = req.send().await.map_err(|_| "Unable to contact Spotify")?;
        drop(turn);
        let code = resp.status().as_u16();
        if code == 401 && refreshed.is_none() {
            let next = renew_token_with(&active, gate, endpoints, persist).await?;
            active = next.clone();
            refreshed = Some(next);
            continue;
        }
        if code == 429 && counts {
            let Refusal { after, quota } = Refusal::read(resp).await;
            kept.refused(active.app_id(), &kind, after, quota);
            if waits && !retried_limit && kept.sit_out(active.app_id(), &kind).await {
                retried_limit = true;
                continue;
            }
            kept.saved(None, &kind);
            return Ok((429, None, refreshed));
        }
        break resp;
    };
    let code = resp.status().as_u16();
    if changes && (200..300).contains(&code) {
        kept.edited()
    }
    if code == 204 {
        return Ok((code, None, refreshed));
    }
    let bytes = read_bounded(resp, 2 * 1024 * 1024)
        .await
        .unwrap_or_default();
    let val = if bytes.is_empty() {
        None
    } else {
        serde_json::from_slice(&bytes).ok()
    };
    Ok((code, val, refreshed))
}

impl App {
    fn cancel_sp_login(&self) {
        if let Some(flag) = self.catalog.sp_login_cancel.take() {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(sig) = self.catalog.sp_oauth_cancel.take() {
            sig.cancel();
        }
        self.catalog.login.set(self.catalog.login.get() + 1);
        spotify::forget_liked();
    }
    pub(super) fn cancel_spotify_login(self: &Rc<Self>) {
        self.cancel_sp_login();
        self.set_sp_login_busy(false);
        self.set_sp_login_error("Spotify sign-in was cancelled.");
        self.status("Spotify sign-in was cancelled.");
    }
    pub fn disconnect_catalog(&self) {
        if self.svc() == YT {
            self.catalog.key.take();
        } else {
            self.cancel_sp_login();
            spotify_auth::RefreshGate::global().clear();
            if let Some(engine) = self.catalog.librespot.borrow().clone() {
                engine.disconnect(&librespot_cache_dir());
            }
            #[cfg(windows)]
            self.leave_soloist();
            self.catalog.spotify.take();
            self.catalog.sp_product.take();
            self.catalog.sp_direct.set(None);
            self.catalog.sp_app.take();
            self.catalog.clear_connect_device();
            self.lib.sp_account.take();
            self.lib.sp_playlists.borrow_mut().clear();
            self.lib.sp_user.take();
            self.lib.sp_own.take();
            self.lib.sp_mine.take();
            self.lib.sp_collaboration.take();
            self.lib.sp_collaboration_pending.take();
            self.lib.sp_albums.take();
            self.lib.sp_artists.take();
            self.lib.sp_shows.take();
            self.lib.sp_filter.take();
            clear_spotify_session();
            clear_spotify_premium_session();
            limit::answers().clear();
            self.name_service();
        }
        self.status("Disconnected from catalog");
    }
    /// A renewed access of the same sign-in.
    #[cfg(windows)]
    pub(super) fn keep_premium_token(&self, t: Token) {
        save_spotify_premium_session(&t, None, None);
        self.catalog.spotify.replace(Some(t));
    }
    pub(super) fn spotify_connected(&self) -> bool {
        self.catalog.spotify.borrow().is_some()
    }
    pub(super) fn spotify_is_free_mode(&self) -> bool {
        if self
            .catalog
            .sp_product
            .borrow()
            .as_deref()
            .is_some_and(|p| p != "premium")
        {
            return true;
        }
        match self.catalog.spotify.borrow().as_ref().map(|t| &t.auth) {
            Some(SpotifyAuth::WebSession { .. }) => true,
            Some(SpotifyAuth::OAuth { .. }) => false,
            None => self.cfg.borrow().spotify_free,
        }
    }
    pub(super) fn spotify_auth_label(&self) -> &'static str {
        if self.spotify_is_free_mode() {
            "Spotify Free"
        } else {
            "Spotify Premium"
        }
    }
    pub(super) fn sp_creds(&self) -> Option<Token> {
        self.catalog.spotify.borrow().clone()
    }
    pub fn connect_catalog(self: &Rc<Self>) {
        if self.svc() == YT {
            if let Some(v) = self.prompt(
                "YouTube Data API · Search this session",
                &["API key"],
                false,
            ) {
                let key = v[0].as_str().unwrap_or_default().trim();
                if key.is_empty() {
                    return;
                }
                self.catalog.key.replace(key.into());
                self.status("Search YouTube Music or paste a track link");
            }
            return;
        }
        self.show_sp_login(None);
        self.windows[3].present();
    }
    pub(super) fn connect_spotify_free_window(self: &Rc<Self>) {
        if sp_browser::find_login_browser().is_none() {
            if !open(
                "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F",
            ) {
                self.set_sp_login_error("Could not open Spotify sign-in in your browser.");
            } else {
                self.set_sp_login_error(
                    "No supported browser found for automatic capture. Copy sp_dc and paste it below.",
                );
            }
            self.reveal_sp_dc_box();
            return;
        }
        self.cancel_sp_login();
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.catalog.sp_login_cancel.replace(Some(cancel.clone()));
        let n = self.catalog.login.get();
        self.set_sp_login_busy(true);
        self.set_sp_login_error(
            "Sign in on the Spotify window — Soranix will capture your cookie automatically…",
        );
        self.status("Sign in on the Spotify window…");
        let app = self.clone();
        self.services.task(
            async move {
                let captured = sp_browser::capture_spotify_login(cancel).await?;
                let tok = token_from_captured(captured).await?;
                limit::answers().new_sign_in();
                let (me, refreshed) =
                    spotify_get(&tok, "https://api.spotify.com/v1/me", &[]).await?;
                let final_tok = refreshed.unwrap_or(tok);
                let name = me["display_name"]
                    .as_str()
                    .or_else(|| me["id"].as_str())
                    .map(String::from);
                let product = me["product"].as_str().map(String::from);
                Ok::<_, &'static str>((final_tok, name, product))
            },
            move |res| {
                if app.catalog.login.get() != n {
                    return;
                }
                app.catalog.sp_login_cancel.take();
                app.set_sp_login_busy(false);
                match res {
                    Ok((tok, name, product)) => {
                        spotify_auth::RefreshGate::global().clear();
                        save_spotify_session(&tok, name.as_deref());
                        app.catalog.spotify.replace(Some(tok));
                        app.catalog.sp_product.replace(product);
                        app.lib.sp_account.replace(name);
                        app.cfg.borrow_mut().spotify_free = true;
                        app.set_sp_login_visible(false);
                        if app.svc() == SP {
                            app.status("Spotify Free connected. Loading your library…");
                            app.spotify_bootstrap();
                            app.spotify_liked(None);
                        }
                    }
                    Err(e) => {
                        app.set_sp_login_error(e);
                        app.status(e);
                    }
                }
            },
        );
    }
    fn ensure_librespot_engine(self: &Rc<Self>) -> Arc<librespot_player::LibrespotEngine> {
        if let Some(eng) = self.catalog.librespot.borrow().clone() {
            return eng;
        }
        let slot = self.p.borrow().a.appsrc.clone();
        let eng = Arc::new(librespot_player::LibrespotEngine::new(slot));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        eng.set_ui_callback(move |ev| {
            let _ = tx.send(ev);
        });
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            while let Some(ev) = rx.recv().await {
                let Some(app) = weak.upgrade() else { return };
                match ev {
                    librespot_player::LibrespotUiEvent::EndOfTrack(pid) => {
                        if app.play_id.get() == pid {
                            app.advance(false, true);
                        }
                    }
                    librespot_player::LibrespotUiEvent::Unavailable(pid) => {
                        if app.play_id.get() == pid {
                            // (an account that never got a song won't get the next one either)
                            if app.catalog.sp_direct.get().is_none() {
                                app.catalog.sp_direct.set(Some(false));
                                #[cfg(windows)]
                                app.offer_soloist();
                            }
                            let track = app.p.borrow().queue.current().cloned();
                            if let Some(t) = track {
                                app.play_in_spotify_app(t, None);
                            }
                        }
                    }
                    librespot_player::LibrespotUiEvent::Playing(pid)
                    | librespot_player::LibrespotUiEvent::Paused(pid) => {
                        if app.play_id.get() == pid {
                            if matches!(ev, librespot_player::LibrespotUiEvent::Playing(_)) {
                                app.catalog.sp_direct.set(Some(true))
                            }
                            app.update_timer();
                        }
                    }
                }
            }
        });
        self.catalog.librespot.replace(Some(eng.clone()));
        eng
    }
    pub(super) fn stop_librespot(&self) {
        #[cfg(windows)]
        if let Some(s) = self.soloist() {
            s.stop()
        }
        if let Some(eng) = self.catalog.librespot.borrow().clone() {
            eng.stop();
        }
    }
    pub(super) fn librespot_command(
        self: &Rc<Self>,
        action: &'static str,
        value: Option<f64>,
    ) -> bool {
        #[cfg(windows)]
        if let Some(s) = self.soloist_playing() {
            return self.soloist_command(&s, action, value);
        }
        let Some(eng) = self.catalog.librespot.borrow().clone() else {
            return false;
        };
        if !eng.is_active() {
            return false;
        }
        match action {
            "PlayPause" => {
                let mut p = self.p.borrow_mut();
                let next = match p.a.state {
                    State::Playing => {
                        eng.pause();
                        State::Paused
                    }
                    State::Paused => {
                        eng.resume();
                        State::Playing
                    }
                    _ => return false,
                };
                let _ = p.a.set(next);
                drop(p);
                self.update_timer();
                true
            }
            "Play" => {
                eng.resume();
                let _ = self.p.borrow_mut().a.set(State::Playing);
                self.update_timer();
                true
            }
            "Stop" => {
                eng.stop();
                true
            }
            "Seek" => {
                let dur_ms = {
                    let c = eng.clock.lock().unwrap();
                    if c.duration_ms > 0 {
                        c.duration_ms
                    } else {
                        self.p.borrow().queue.current().map(|t| t.dur).unwrap_or(0)
                    }
                };
                if dur_ms == 0 {
                    return true;
                }
                let ms = (dur_ms as f64 * value.unwrap_or(0.).clamp(0., 1.)).round() as u32;
                eng.seek(ms);
                self.p.borrow().a.flush_pcm();
                true
            }
            _ => false,
        }
    }
    #[cfg(windows)]
    fn soloist_command(
        self: &Rc<Self>,
        s: &soloist::Soloist,
        action: &'static str,
        value: Option<f64>,
    ) -> bool {
        let state = self.p.borrow().a.state;
        let next = match action {
            "PlayPause" if state == State::Playing => State::Paused,
            "PlayPause" | "Play" => State::Playing,
            "Stop" => {
                s.stop();
                return true;
            }
            "Seek" => {
                let len = s.clock.lock().unwrap().duration_ms;
                s.seek((len as f64 * value.unwrap_or(0.).clamp(0., 1.)).round() as u32);
                return true;
            }
            _ => return false,
        };
        if next == State::Paused {
            s.pause()
        } else {
            s.resume()
        }
        let _ = self.p.borrow_mut().a.set(next);
        self.update_timer();
        true
    }
    /// From one Spotify song to another the sound output stays open.
    #[cfg(windows)]
    pub(super) fn keep_flowing(&self) {
        let p = self.p.borrow();
        let spotify = p.queue.current().is_some_and(|t| t.service == SP);
        if !spotify || self.spotify_is_free_mode() || !p.a.is_live() {
            drop(p);
            self.catalog.sp_flow.take();
        } else if self.catalog.sp_flow.get() == Flow::None {
            self.catalog.sp_flow.set(Flow::Output)
        }
    }
    pub(super) fn try_restore_spotify_session(self: &Rc<Self>) -> bool {
        let prefer_free = self.cfg.borrow().spotify_free;
        if !prefer_free {
            if let Some(prem) = load_spotify_premium_session() {
                return self.restore_spotify_premium_session(prem);
            }
        }
        if self.restore_spotify_free_session() {
            return true;
        }
        if prefer_free {
            if let Some(prem) = load_spotify_premium_session() {
                return self.restore_spotify_premium_session(prem);
            }
        }
        false
    }
    fn restore_spotify_premium_session(self: &Rc<Self>, saved: SavedSpotifyPremiumSession) -> bool {
        self.cancel_sp_login();
        let n = self.catalog.login.get();
        self.show_sp_login(Some("Restoring saved Spotify Premium session…"));
        self.set_sp_login_busy(true);
        self.status("Restoring saved Spotify Premium session…");
        let app = self.clone();
        self.services.task(
            async move {
                let endpoints = spotify_auth::SpotifyEndpoints::production();
                let tok = spotify_auth::RefreshGate::global()
                    .refresh_oauth(
                        &saved.client_id,
                        &saved.refresh_token,
                        &endpoints.token,
                        &keep_token,
                    )
                    .await?;
                Ok::<_, &'static str>((tok, saved.account_name, saved.account_id))
            },
            move |res| {
                if app.catalog.login.get() != n {
                    return;
                }
                app.set_sp_login_busy(false);
                match res {
                    Ok((tok, name, account_id)) => {
                        save_spotify_premium_session(
                            &tok,
                            name.as_deref(),
                            account_id.as_deref(),
                        );
                        app.catalog.spotify.replace(Some(tok));
                        app.lib.sp_account.replace(name);
                        app.lib.sp_user.replace(account_id);
                        app.cfg.borrow_mut().spotify_free = false;
                        #[cfg(windows)]
                        app.spotify_signed_in(false, false);
                        app.set_sp_login_visible(false);
                        if app.svc() == SP {
                            app.status("Spotify Premium restored. Loading your library…");
                            app.spotify_bootstrap();
                            app.spotify_liked(None);
                        }
                    }
                    Err(e) => {
                        let lower = e.to_ascii_lowercase();
                        if lower.contains("denied")
                            || lower.contains("expired")
                            || lower.contains("refused")
                        {
                            clear_spotify_premium_session();
                        }
                        app.show_sp_login(Some(e));
                        app.status(e);
                    }
                }
            },
        );
        true
    }
    fn restore_spotify_free_session(self: &Rc<Self>) -> bool {
        let Some(saved) = load_spotify_session() else {
            return false;
        };
        let now = now_unix_secs();
        if let (Some(access), Some(ct)) = (saved.access_token.clone(), saved.client_token.clone()) {
            if !access.is_empty() && !ct.is_empty() && saved.expires_at_unix > now + 60 {
                let remaining = saved.expires_at_unix.saturating_sub(now);
                let tok = Token {
                    access,
                    auth: SpotifyAuth::WebSession {
                        sp_dc: saved.sp_dc,
                        client_token: Some(ct),
                    },
                    until: std::time::Instant::now() + Duration::from_secs(remaining),
                };
                self.catalog.spotify.replace(Some(tok));
                self.catalog.sp_product.replace(Some("free".into()));
                self.lib.sp_account.replace(saved.account_name);
                self.cfg.borrow_mut().spotify_free = true;
                self.set_sp_login_visible(false);
                if self.svc() == SP {
                    self.status("Restored saved Spotify session. Loading your library…");
                    self.spotify_bootstrap();
                    self.spotify_liked(None);
                }
                return true;
            }
        }
        self.cancel_sp_login();
        let n = self.catalog.login.get();
        self.show_sp_login(Some("Restoring saved Spotify session…"));
        self.set_sp_login_busy(true);
        self.status("Restoring saved Spotify session…");
        let sp_dc = saved.sp_dc;
        let cached_name = saved.account_name;
        let app = self.clone();
        self.services.task(
            async move {
                let tok = spotify_web_token(&sp_dc).await?;
                let (me, refreshed) =
                    spotify_get(&tok, "https://api.spotify.com/v1/me", &[]).await?;
                let final_tok = refreshed.unwrap_or(tok);
                let name = me["display_name"]
                    .as_str()
                    .or_else(|| me["id"].as_str())
                    .map(String::from)
                    .or(cached_name);
                let product = me["product"].as_str().map(String::from);
                Ok::<_, &'static str>((final_tok, name, product))
            },
            move |res| {
                if app.catalog.login.get() != n {
                    return;
                }
                app.set_sp_login_busy(false);
                match res {
                    Ok((tok, name, product)) => {
                        save_spotify_session(&tok, name.as_deref());
                        app.catalog.spotify.replace(Some(tok));
                        app.catalog.sp_product.replace(product);
                        app.lib.sp_account.replace(name);
                        app.cfg.borrow_mut().spotify_free = true;
                        app.set_sp_login_visible(false);
                        if app.svc() == SP {
                            app.status("Spotify Free connected. Loading your library…");
                            app.spotify_bootstrap();
                            app.spotify_liked(None);
                        }
                    }
                    Err(e) => {
                        if e.to_ascii_lowercase().contains("rejected")
                            || e.to_ascii_lowercase().contains("expired")
                        {
                            clear_spotify_session();
                        }
                        app.show_sp_login(Some(e));
                        app.status(e);
                    }
                }
            },
        );
        true
    }
    pub(super) fn connect_spotify_free(self: &Rc<Self>, raw_sp_dc: String) {
        let Some(sp_dc) = clean_sp_dc(&raw_sp_dc) else {
            self.set_sp_login_error("Paste the sp_dc cookie value from open.spotify.com.");
            return;
        };
        self.cancel_sp_login();
        let n = self.catalog.login.get();
        self.set_sp_login_busy(true);
        self.set_sp_login_error("");
        self.status("Checking Spotify session…");
        let app = self.clone();
        self.services.task(
            async move {
                let tok = spotify_web_token(&sp_dc).await?;
                limit::answers().new_sign_in();
                let (me, refreshed) =
                    spotify_get(&tok, "https://api.spotify.com/v1/me", &[]).await?;
                let final_tok = refreshed.unwrap_or(tok);
                let name = me["display_name"]
                    .as_str()
                    .or_else(|| me["id"].as_str())
                    .map(String::from);
                let product = me["product"].as_str().map(String::from);
                Ok::<_, &'static str>((final_tok, name, product))
            },
            move |res| {
                if app.catalog.login.get() != n {
                    return;
                }
                app.set_sp_login_busy(false);
                match res {
                    Ok((tok, name, product)) => {
                        spotify_auth::RefreshGate::global().clear();
                        save_spotify_session(&tok, name.as_deref());
                        app.catalog.spotify.replace(Some(tok));
                        app.catalog.sp_product.replace(product);
                        app.lib.sp_account.replace(name);
                        app.cfg.borrow_mut().spotify_free = true;
                        app.set_sp_login_visible(false);
                        if app.svc() == SP {
                            app.status("Spotify Free connected. Loading your library…");
                            app.spotify_bootstrap();
                            app.spotify_liked(None);
                        }
                    }
                    Err(e) => {
                        app.set_sp_login_error(e);
                        app.status(e);
                    }
                }
            },
        );
    }
    fn start_spotify_oauth(
        self: &Rc<Self>,
        sp_app: spotify_auth::SpotifyApp,
        allow_fallback: bool,
    ) {
        self.cancel_sp_login();
        let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", 8888)) else {
            let msg = "Port 8888 is in use. Close the other player and retry.";
            self.set_sp_login_error(msg);
            self.status(msg);
            return;
        };
        if listener.set_nonblocking(true).is_err() {
            let msg = "Unable to start sign-in";
            self.set_sp_login_error(msg);
            self.status(msg);
            return;
        }
        let pkce = spotify_auth::new_pkce();
        let endpoints = spotify_auth::SpotifyEndpoints::production();
        // The browser goes on to the page for the key by itself, if there is none yet.
        #[cfg(windows)]
        let (show_dialog, next) = {
            let other = self.lib.sp_login.soloist.other.take();
            (other, soloist::key_page())
        };
        #[cfg(not(windows))]
        let (show_dialog, next) = (false, None);
        let url = spotify_auth::build_authorize_url(
            &endpoints,
            &sp_app.client_id,
            sp_app.redirect_uri,
            sp_app.scopes,
            &pkce,
            show_dialog,
        );
        if !open(url.as_str()) {
            let msg = "Could not open sign-in in your browser";
            self.set_sp_login_error(msg);
            self.status(msg);
            return;
        }
        let cancel = spotify_auth::CancelSignal::new();
        self.catalog.sp_oauth_cancel.replace(Some(cancel.clone()));
        let n = self.catalog.login.get();
        self.set_sp_login_busy(true);
        #[cfg(windows)]
        self.soloist_asks();
        #[cfg(not(windows))]
        self.set_sp_login_error("Finish Spotify sign-in in your browser…");
        self.status("Finish Spotify sign-in in your browser");
        let app = self.clone();
        let sp_app_bg = sp_app.clone();
        self.services.task(
            async move {
                spotify_auth::complete_oauth_sign_in(
                    listener,
                    &sp_app_bg,
                    sp_app_bg.redirect_uri,
                    pkce,
                    next,
                    &endpoints,
                    cancel,
                    Duration::from_secs(180),
                    limit::answers(),
                )
                .await
            },
            move |result| {
                if app.catalog.login.get() != n {
                    return;
                }
                app.catalog.sp_oauth_cancel.take();
                match result {
                    Ok(done) => {
                        app.set_sp_login_busy(false);
                        spotify_auth::RefreshGate::global().clear();
                        let prev_user = app
                            .lib
                            .sp_user
                            .borrow()
                            .clone()
                            .or_else(|| load_spotify_premium_session().and_then(|s| s.account_id));
                        let account_changed =
                            spotify_auth::another_account(&prev_user, &done.account_id);
                        save_spotify_premium_session(
                            &done.token,
                            done.account_name.as_deref(),
                            done.account_id.as_deref(),
                        );
                        app.cfg.borrow_mut().spotify_free = false;
                        app.catalog.spotify.replace(Some(done.token));
                        app.catalog.sp_product.replace(done.product);
                        app.lib.sp_account.replace(done.account_name);
                        app.lib.sp_user.replace(done.account_id);
                        // The library loads already; it opens once songs can play.
                        #[cfg(windows)]
                        {
                            app.set_sp_login_error("");
                            app.spotify_bootstrap();
                            app.spotify_signed_in(true, account_changed)
                        }
                        #[cfg(not(windows))]
                        {
                            let _ = account_changed;
                            app.set_sp_login_visible(false);
                            if app.svc() == SP {
                                app.status("Spotify Premium connected. Loading your library…");
                                app.spotify_bootstrap();
                                app.spotify_liked(None);
                            }
                        }
                    }
                    Err(spotify_auth::AuthFailure::RefusedByApp(_))
                        if allow_fallback && sp_app.kind == spotify_auth::ClientIdKind::BuiltIn =>
                    {
                        app.cfg.borrow_mut().spotify_refused_builtin = sp_app.client_id.clone();
                        app.status("Continuing Spotify sign-in…");
                        app.start_spotify_oauth(spotify_auth::shared_spotify_app(), false);
                    }
                    Err(e) => {
                        app.set_sp_login_busy(false);
                        let msg = e.message();
                        app.set_sp_login_error(msg);
                        if app.svc() == SP {
                            app.status(msg);
                        }
                    }
                }
            },
        );
    }
    #[cfg(not(windows))]
    pub(super) fn connect_spotify_premium_direct(self: &Rc<Self>) {
        let sp_app = {
            let mut cfg = self.cfg.borrow_mut();
            cfg.spotify_free = false;
            // (an own Client ID is for its own button: this one never needs setting up)
            spotify_auth::resolve_spotify_app(
                "",
                spotify_auth::BUILTIN_SPOTIFY_CLIENT_ID,
                &cfg.spotify_refused_builtin,
            )
        };
        let allow_fallback = sp_app.kind == spotify_auth::ClientIdKind::BuiltIn;
        self.start_spotify_oauth(sp_app, allow_fallback);
    }
    pub(super) fn connect_spotify_premium(self: &Rc<Self>, raw_id: String) {
        let id = raw_id.trim().to_owned();
        if !spotify_auth::is_valid_client_id(&id) {
            self.set_sp_login_error("That does not look like a Client ID (32 letters/numbers).");
            return;
        }
        {
            let mut cfg = self.cfg.borrow_mut();
            cfg.spotify_client_id = id.clone();
            cfg.spotify_free = false;
        }
        self.start_spotify_oauth(
            spotify_auth::SpotifyApp {
                client_id: id,
                redirect_uri: spotify_auth::REDIRECT,
                scopes: spotify_auth::SP_SCOPES,
                kind: spotify_auth::ClientIdKind::User,
            },
            false,
        );
    }
    pub(super) fn play_spotify_via_ytm(self: &Rc<Self>, track: Track) {
        if track.uri.as_str().contains("/episode/") {
            self.song_failed("Podcast episodes need Spotify Premium");
            return;
        }
        let id = self.play_id.get();
        let cached = self.matched(&track.id);
        let sp_id = track.id.clone();
        let target = track.clone();
        self.status(&format!("Finding on YouTube Music: {}…", track.title));
        let app = self.clone();
        self.services.task(
            async move { sound_for(&target, cached).await },
            move |res| {
                if app.play_id.get() != id {
                    return;
                }
                match res {
                    Ok((vid, url)) => {
                        app.keep_match(sp_id, vid);
                        let mut playable = track;
                        playable.uri = url;
                        app.start(playable);
                    }
                    Err(why) => app.song_failed(why),
                }
            },
        );
    }
    /// The YouTube Music song that plays for a Spotify song: the user's pick, or the one
    /// found before.
    pub(super) fn matched(&self, id: &str) -> Option<String> {
        let pick = self.cfg.borrow().sp_picks.get(id).cloned();
        pick.or_else(|| self.catalog.ytm_id(id))
    }
    fn keep_match(&self, id: String, vid: String) {
        let mut all = self.catalog.sp_ytm_cache.borrow_mut();
        if all.get(&id) != Some(&vid) {
            all.insert(id, vid);
            let _ = std::fs::write(matches_path(), json!(*all).to_string());
        }
    }
    /// Look for the next song while this one plays, so it starts without a pause.
    pub(super) fn prepare_spotify(self: &Rc<Self>, next: Track) {
        if next.uri.path().starts_with("/episode/") {
            return;
        }
        let (a, id, known) = (self.clone(), next.id.clone(), self.matched(&next.id));
        self.services.task(
            async move { sound_for(&next, known).await.ok() },
            move |found| {
                if let Some((vid, _)) = found {
                    a.keep_match(id, vid)
                }
            },
        );
    }
    /// "Wrong song? Pick another": choose what plays for a Spotify song.
    pub(super) fn pick_match(self: &Rc<Self>, t: &Track) {
        let (a, t) = (self.clone(), t.clone());
        let q = format!("{} {}", t.title, t.artist);
        self.status("Searching YouTube Music…");
        self.services
            .task(async move { ytm::search(q, 1, None).await }, move |res| {
                let rows = match res {
                    Ok((rows, _)) => rows,
                    Err(e) => return a.status(e),
                };
                let now = a.matched(&t.id);
                let mut items: Actions = vec![];
                for r in rows.into_iter().filter(|r| r.kind == "track").take(12) {
                    let on = if now.as_ref() == Some(&r.id) {
                        "● "
                    } else {
                        ""
                    };
                    let label = format!("{on}{} ({})", r.label(), ui::duration(r.dur));
                    let (b, t) = (a.clone(), t.clone());
                    items.push((
                        label,
                        Box::new(move || {
                            b.cfg
                                .borrow_mut()
                                .sp_picks
                                .insert(t.id.clone(), r.id.clone());
                            b.play_again(&t)
                        }),
                    ))
                }
                let (b, t) = (a.clone(), t.clone());
                items.push((
                    "Automatic match".into(),
                    Box::new(move || {
                        b.cfg.borrow_mut().sp_picks.remove(&t.id);
                        b.catalog.sp_ytm_cache.borrow_mut().remove(&t.id);
                        b.play_again(&t)
                    }),
                ));
                a.status("Pick the song that should play");
                menu(items)
            });
    }
    /// Start a song from its beginning when it is the one that plays.
    fn play_again(self: &Rc<Self>, t: &Track) {
        let now = self
            .p
            .borrow()
            .queue
            .current()
            .is_some_and(|c| c.id == t.id);
        if now {
            self.play()
        } else {
            self.status("Saved. It plays the next time.")
        }
    }
    pub(super) fn play_spotify(self: &Rc<Self>, track: Track) {
        if self.spotify_is_free_mode() {
            self.play_spotify_via_ytm(track);
            return;
        }
        #[cfg(windows)]
        if self.play_in_soloist(&track) {
            return;
        }
        let tok = self
            .sp_creds()
            .filter(|t| matches!(t.auth, SpotifyAuth::OAuth { .. }));
        if tok.is_some() && self.catalog.sp_direct.get() == Some(false) {
            self.play_in_spotify_app(track, None);
            return;
        }
        let id = self.play_id.get();
        let login = self.catalog.login.get();
        let eng = self.ensure_librespot_engine();
        let app = self.clone();
        glib::MainContext::default().spawn_local(async move {
            let track_uri = if track.uri.as_str().contains("/episode/") {
                format!("spotify:episode:{}", track.id)
            } else {
                format!("spotify:track:{}", track.id)
            };
            let mut direct_err: Option<String> = None;
            if let Some(tok) = tok.clone() {
                app.say(
                    &format!("Connecting to Spotify stream: {}…", track.title),
                    8000,
                );
                let eng_bg = eng.clone();
                let cache_dir = librespot_cache_dir();
                let connect_job = app.services.rt.spawn(async move {
                    let (active, refreshed) = ensure_active_token(&tok).await.ok()?;
                    let res = eng_bg.ensure_connected(&active.access, &cache_dir).await;
                    Some((refreshed, res))
                });
                if let Ok(Some((refreshed, res))) = connect_job.await {
                    if app.play_id.get() != id || app.catalog.login.get() != login {
                        return;
                    }
                    if let Some(t) = refreshed {
                        save_spotify_premium_session(&t, None, None);
                        app.catalog.spotify.replace(Some(t));
                    }
                    match res {
                        Ok(true) => {
                            app.recall_eq(&track);
                            if let Some(sink) = app.desktop.sink.take() {
                                app.p.borrow().a.player.set_property("audio-sink", sink);
                            }
                            if app.p.borrow_mut().a.load_pcm().is_ok() {
                                if let Ok(()) = eng.load_track(&track_uri, track.dur, id) {
                                    let mut p = app.p.borrow_mut();
                                    p.librespot_clock = Some(eng.clock.clone());
                                    p.kbps = 320;
                                    p.khz = 44;
                                    drop(p);
                                    app.notify_song(&track);
                                    app.song_cover(&track);
                                    app.controls.message.take();
                                    app.status(&format!("{} (Spotify 320 kbps)", track.label()));
                                    app.update_timer();
                                    return;
                                }
                            }
                        }
                        Ok(false) => {
                            app.say(
                                "This Spotify account has no Premium. Choose Spotify Free in Connect.",
                                12000,
                            );
                            return;
                        }
                        Err(e) => {
                            let safe = spotify_auth::sanitize_error(&e);
                            eprintln!("librespot error: {safe}");
                            direct_err = Some(safe);
                        }
                    }
                }
            }
            if app.play_id.get() != id || (tok.is_some() && app.catalog.login.get() != login) {
                return;
            }
            if tok.is_some() {
                app.play_in_spotify_app(track, direct_err);
                return;
            }
            if media::has_mpris_spotify().await {
                app.open_external(track);
                return;
            }
            if app.play_id.get() == id {
                // Nobody signed in and no Spotify app: the way it plays without Premium.
                app.play_spotify_via_ytm(track);
            }
        });
    }
    /// Premium, when Spotify doesn't let Soranix stream the song itself: its own app on this
    /// computer plays it, and Soranix controls it. Never YouTube Music: that is Spotify Free.
    pub(super) fn play_in_spotify_app(self: &Rc<Self>, track: Track, direct_err: Option<String>) {
        let Some(tok) = self
            .sp_creds()
            .filter(|t| matches!(t.auth, SpotifyAuth::OAuth { .. }))
        else {
            self.say("Connect Spotify Premium again", 8000);
            return;
        };
        self.stop_librespot();
        {
            let mut p = self.p.borrow_mut();
            p.librespot_clock = None;
            p.kbps = 0;
            p.khz = 0;
            let _ = p.a.set(State::Null);
        }
        self.update_timer();
        self.catalog.sp_opening.set(Some(self.play_id.get()));
        self.say(
            &format!("Opening in the Spotify app: {}…", track.title),
            20000,
        );
        let kind = if track.uri.as_str().contains("/episode/") {
            "episode"
        } else {
            "track"
        };
        let uri = format!("spotify:{kind}:{}", track.id);
        let known = self.catalog.sp_app.borrow().clone();
        let (app, id, login) = (self.clone(), self.play_id.get(), self.catalog.login.get());
        self.services.task(
            async move { start_in_spotify_app(tok, uri, known).await },
            move |(refreshed, res)| {
                if app.catalog.login.get() != login {
                    return;
                }
                if let Some(t) = refreshed {
                    save_spotify_premium_session(&t, None, None);
                    app.catalog.spotify.replace(Some(t));
                }
                if app.play_id.get() != id {
                    return;
                }
                app.catalog.sp_opening.take();
                match res {
                    Ok((dev, name)) => {
                        app.controls.message.take();
                        app.recall_eq(&track);
                        app.catalog.sp_connect_device.replace(Some(dev.clone()));
                        app.catalog.sp_app.replace(Some((dev, name.clone())));
                        app.notify_song(&track);
                        app.song_cover(&track);
                        app.status(&format!("{} (Spotify app, {name})", track.label()));
                        app.attach_external_mpris(track);
                    }
                    Err(why) => {
                        app.catalog.sp_app.take();
                        let text = match direct_err {
                            Some(e) => format!("{why} ({e})"),
                            None => why.to_string(),
                        };
                        app.say(&text, 12000);
                        // The player that needs no other app is one setup away.
                        #[cfg(windows)]
                        if !app.soloist_ready() {
                            app.show_soloist_setup();
                            app.set_sp_login_error(&format!(
                                "{why} Or set up the player below: then songs play here without the Spotify app."
                            ))
                        }
                    }
                }
            },
        );
    }
    pub(super) fn spotify_web_command(
        self: &Rc<Self>,
        action: &'static str,
        value: Option<f64>,
    ) -> bool {
        let Some(dev_id) = self.catalog.sp_connect_device.borrow().clone() else {
            return false;
        };
        let Some(tok) = self
            .sp_creds()
            .filter(|t| matches!(t.auth, SpotifyAuth::OAuth { .. }))
        else {
            return false;
        };
        let dur_ms = self.p.borrow().queue.current().map(|t| t.dur).unwrap_or(0);
        let app = self.clone();
        let id = self.play_id.get();
        let login = self.catalog.login.get();
        self.services.task(
            async move {
                let (method, path, extra): (reqwest::Method, &str, Vec<(&str, String)>) =
                    match action {
                        "PlayPause" | "Stop" => (
                            reqwest::Method::PUT,
                            "https://api.spotify.com/v1/me/player/pause",
                            vec![],
                        ),
                        "Play" => (
                            reqwest::Method::PUT,
                            "https://api.spotify.com/v1/me/player/play",
                            vec![],
                        ),
                        "Next" => (
                            reqwest::Method::POST,
                            "https://api.spotify.com/v1/me/player/next",
                            vec![],
                        ),
                        "Previous" => (
                            reqwest::Method::POST,
                            "https://api.spotify.com/v1/me/player/previous",
                            vec![],
                        ),
                        "Volume" => {
                            let pct = (value.unwrap_or(0.7).clamp(0., 1.) * 100.).round() as u32;
                            (
                                reqwest::Method::PUT,
                                "https://api.spotify.com/v1/me/player/volume",
                                vec![("volume_percent", pct.to_string())],
                            )
                        }
                        "Seek" => {
                            if dur_ms == 0 {
                                return None;
                            }
                            let ms =
                                (dur_ms as f64 * value.unwrap_or(0.).clamp(0., 1.)).round() as u64;
                            (
                                reqwest::Method::PUT,
                                "https://api.spotify.com/v1/me/player/seek",
                                vec![("position_ms", ms.to_string())],
                            )
                        }
                        _ => return None,
                    };
                let mut q: Vec<(&str, &str)> = vec![("device_id", dev_id.as_str())];
                for (k, v) in &extra {
                    q.push((k, v.as_str()));
                }
                spotify_api_send(&tok, method, path, &q, None)
                    .await
                    .ok()
                    .and_then(|(_, _, r)| r)
            },
            move |refreshed| {
                if app.play_id.get() == id && app.catalog.login.get() == login {
                    if let Some(t) = refreshed {
                        app.catalog.spotify.replace(Some(t));
                    }
                }
            },
        );
        true
    }
    pub(super) fn spotify_bootstrap(self: &Rc<Self>) {
        let Some(creds) = self.sp_creds() else {
            return;
        };
        let mut user = self.lib.sp_user.borrow().clone();
        let need_me = self.lib.sp_account.borrow().is_none() || user.is_none();
        let app = self.clone();
        let login = self.catalog.login.get();
        let collab_version = self.lib.sp_collaboration_version.get();
        // (it is on its way already)
        if self.catalog.sp_loading.replace(Some(login)) == Some(login) {
            return;
        }
        self.services.task(
            async move {
                const LISTS: &str = "https://api.spotify.com/v1/me/playlists?limit=50";
                let mut active = creds;
                let mut refreshed = None;
                let mut product = None;
                let mut me_err = None;
                // Fetch /v1/me before playlists so `limit::answers().owner(id)` never wipes
                // newly fetched playlists when signing in as another account.
                let name = if need_me {
                    match spotify_get(&active, "https://api.spotify.com/v1/me", &[]).await {
                        Ok((v, t)) => {
                            if let Some(t) = t {
                                active = t.clone();
                                refreshed = Some(t);
                            }
                            product = v["product"].as_str().map(String::from);
                            user = v["id"].as_str().map(String::from).or(user);
                            v["display_name"]
                                .as_str()
                                .or_else(|| v["id"].as_str())
                                .map(String::from)
                        }
                        Err(e) => {
                            me_err = Some(e);
                            None
                        }
                    }
                } else {
                    None
                };
                let pl_res = spotify::all(&active, LISTS, None).await;
                // (nothing came: the lists that are there stay)
                let came = pl_res.is_ok();
                let (lists, t) = pl_res.unwrap_or_default();
                refreshed = t.or(refreshed);
                let mut own = std::collections::HashSet::new();
                let mut made = std::collections::HashSet::new();
                let mut collaboration = std::collections::HashMap::new();
                for p in &lists {
                    let Some(id) = p["id"].as_str() else { continue };
                    let collaborative = p["collaborative"].as_bool();
                    let mine = spotify::owns_playlist(p, user.as_deref());
                    if mine || collaborative == Some(true) {
                        own.insert(id.to_owned());
                    }
                    if mine {
                        made.insert(id.to_owned());
                        if let Some(on) = collaborative {
                            collaboration.insert(id.to_owned(), on);
                        }
                    }
                }
                let pls: Vec<Track> = lists.iter().filter_map(decode_sp_playlist).collect();
                (name, product, (user, pls, own, made, collaboration), refreshed, me_err, came)
            },
            move |(name, product, (user, pls, own, made, collaboration), tok, me_err, came)| {
                if app.catalog.login.get() != login {
                    return;
                }
                if let Some(t) = tok {
                    app.catalog.spotify.replace(Some(t));
                }
                if product.is_some() {
                    app.catalog.sp_product.replace(product);
                }
                if name.is_some() {
                    app.lib.sp_account.replace(name.clone());
                } else if let Some(e) = me_err {
                    app.set_sp_login_error(e);
                }
                app.lib.sp_user.replace(user.clone());
                if need_me && (name.is_some() || user.is_some()) {
                    if let Some(cur) = app.sp_creds() {
                        if matches!(cur.auth, SpotifyAuth::OAuth { .. }) {
                            save_spotify_premium_session(&cur, name.as_deref(), user.as_deref());
                        }
                    }
                }
                if came {
                    app.lib.sp_own.replace(own);
                    app.lib.sp_mine.replace(made);
                    app.lib.sp_playlists.replace(pls);
                    if app.lib.sp_collaboration_version.get() == collab_version {
                        app.lib.sp_collaboration.replace(collaboration);
                    }
                }
                app.catalog.sp_loading.take();
                #[cfg(windows)]
                app.soloist_page();
                if app.svc() == SP {
                    app.render_sp_sidebar();
                }
            },
        );
    }
    pub(super) fn spotify_liked(self: &Rc<Self>, next: Option<String>) {
        let Some(creds) = self.sp_creds() else {
            self.status("Connect to Spotify to view Liked Songs");
            return;
        };
        let append = next.is_some();
        let retry_url = next.clone();
        let url = next.unwrap_or_else(|| LIKED.into());
        if append {
            self.lib.next.take();
        }
        let app = self.clone();
        let serial = self.lib.request_id();
        let login = self.catalog.login.get();
        if !append {
            self.lib.show_page(vec![], "Liked Songs");
        }
        self.lib.count.set_text("Spotify");
        self.status("Loading Liked Songs…");
        self.services.task(
            async move { spotify_get(&creds, &url, &[]).await },
            move |res| {
                if !app.lib.is_current(serial)
                    || app.svc() != SP
                    || app.catalog.login.get() != login
                {
                    return;
                }
                match res {
                    Ok((v, tok)) => {
                        if let Some(t) = tok {
                            app.catalog.spotify.replace(Some(t));
                        }
                        let mut rows = if append { app.lib.rows.take() } else { vec![] };
                        rows.extend(decode(SP, &v));
                        let next_url = v["next"]
                            .as_str()
                            .and_then(|u| spotify::trusted_next_url(u, "https://api.spotify.com/v1"));
                        if append {
                            app.lib.show_longer(rows, "Liked Songs");
                        } else {
                            app.lib.show_page(rows, "Liked Songs");
                        }
                        app.lib.count.set_text("Spotify");
                        let liked = Track {
                            service: SP,
                            kind: "liked".into(),
                            title: "Liked Songs".into(),
                            ..Track::empty()
                        };
                        app.lib.came_from(&liked, next_url);
                    }
                    Err(msg) => {
                        app.lib.next.replace(retry_url);
                        app.status(msg)
                    }
                }
            },
        );
    }
    pub(super) fn spotify_recent(self: &Rc<Self>) {
        let Some(creds) = self.sp_creds() else {
            self.status("Connect to Spotify to view Recently Played");
            return;
        };
        let app = self.clone();
        let serial = self.lib.request_id();
        let login = self.catalog.login.get();
        self.lib.show_page(vec![], "Recently Played");
        self.lib.count.set_text("Spotify");
        self.status("Loading Recently Played…");
        self.services.task(
            async move {
                spotify_get(
                    &creds,
                    "https://api.spotify.com/v1/me/player/recently-played",
                    &[("limit", "50")],
                )
                .await
            },
            move |res| {
                if !app.lib.is_current(serial)
                    || app.svc() != SP
                    || app.catalog.login.get() != login
                {
                    return;
                }
                match res {
                    Ok((v, tok)) => {
                        if let Some(t) = tok {
                            app.catalog.spotify.replace(Some(t));
                        }
                        app.lib.show_page(decode(SP, &v), "Recently Played");
                        app.lib.count.set_text("Spotify");
                    }
                    Err(msg) => app.status(msg),
                }
            },
        );
    }
    pub(super) fn spotify_top(self: &Rc<Self>, is_artists: bool, range: &'static str) {
        let Some(creds) = self.sp_creds() else {
            self.status("Connect to Spotify to view your top items");
            return;
        };
        let kind_path = if is_artists { "artists" } else { "tracks" };
        let heading = if is_artists {
            "Your Top Artists"
        } else {
            "Your Top Songs"
        };
        let active_idx = match range {
            "short_term" => 0,
            "long_term" => 2,
            _ => 1,
        };
        let app = self.clone();
        let serial = self.lib.request_id();
        let login = self.catalog.login.get();
        self.lib.show_page(vec![], heading);
        self.lib.count.set_text("Spotify");
        self.status("Loading…");
        let url = format!("https://api.spotify.com/v1/me/top/{kind_path}");
        self.services.task(
            async move {
                spotify_get(&creds, &url, &[("limit", "50"), ("time_range", range)]).await
            },
            move |res| {
                if !app.lib.is_current(serial)
                    || app.svc() != SP
                    || app.catalog.login.get() != login
                {
                    return;
                }
                match res {
                    Ok((v, tok)) => {
                        if let Some(t) = tok {
                            app.catalog.spotify.replace(Some(t));
                        }
                        if is_artists {
                            let rows: Vec<Track> = v["items"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(decode_sp_artist)
                                .collect();
                            app.show_cards_page(rows, heading, "Spotify");
                        } else {
                            app.lib.show_page(decode(SP, &v), heading);
                            app.lib.count.set_text("Spotify");
                        }
                        let a = app.clone();
                        app.show_tabs(
                            vec![
                                "Last 4 weeks".into(),
                                "Last 6 months".into(),
                                "All time".into(),
                            ],
                            active_idx,
                            move |i| {
                                let r = ["short_term", "medium_term", "long_term"][i];
                                a.spotify_top(is_artists, r);
                            },
                        );
                    }
                    Err(msg) => app.status(msg),
                }
            },
        );
    }
    pub(super) fn spotify_saved_albums(self: &Rc<Self>, next: Option<String>) {
        let Some(creds) = self.sp_creds() else {
            self.status("Connect to Spotify to view Saved Albums");
            return;
        };
        let (append, before) = (next.is_some(), next.clone());
        let url = next.unwrap_or_else(|| "https://api.spotify.com/v1/me/albums?limit=50".into());
        let app = self.clone();
        let serial = self.lib.request_id();
        let login = self.catalog.login.get();
        if append {
            self.lib.next.take();
        } else {
            self.lib.show_page(vec![], "Saved Albums");
        }
        self.lib.count.set_text("Spotify");
        self.status("Loading Saved Albums…");
        self.services.task(
            async move { spotify_get(&creds, &url, &[]).await },
            move |res| {
                if !app.lib.is_current(serial)
                    || app.svc() != SP
                    || app.catalog.login.get() != login
                {
                    return;
                }
                match res {
                    Ok((v, tok)) => {
                        if let Some(t) = tok {
                            app.catalog.spotify.replace(Some(t));
                        }
                        let mut rows = if append { app.lib.rows.take() } else { vec![] };
                        rows.extend(
                            v["items"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|row| decode_sp_album(&row["album"])),
                        );
                        let next_url = v["next"]
                            .as_str()
                            .and_then(|u| spotify::trusted_next_url(u, "https://api.spotify.com/v1"));
                        app.show_cards_page(rows, "Saved Albums", "Spotify");
                        app.lib.next.replace(next_url);
                    }
                    Err(msg) => {
                        // (the page can be asked for again)
                        if append {
                            app.lib.next.replace(before);
                        }
                        app.status(msg)
                    }
                }
            },
        );
    }
    pub(super) fn spotify_discover(self: &Rc<Self>) {
        let Some(creds) = self.sp_creds() else {
            self.status("Connect to Spotify to discover new music");
            return;
        };
        let app = self.clone();
        let serial = self.lib.request_id();
        let login = self.catalog.login.get();
        self.lib.show_page(vec![], "Discover new music");
        self.lib.count.set_text("Spotify");
        self.status("Loading Discover…");
        self.services.task(
            async move {
                let fallback_genres = ["indie", "rock", "electronic", "hip hop", "jazz", "soul"];
                let mut genre =
                    fallback_genres[rand::random::<usize>() % fallback_genres.len()].to_string();
                let mut refreshed = None;
                if let Ok((top, t)) = spotify_get(
                    &creds,
                    "https://api.spotify.com/v1/me/top/artists",
                    &[("limit", "50"), ("time_range", "medium_term")],
                )
                .await
                {
                    if t.is_some() {
                        refreshed = t;
                    }
                    let genres: Vec<String> = top["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .flat_map(|a| {
                            a["genres"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                                .map(String::from)
                                .collect::<Vec<_>>()
                        })
                        .collect();
                    if !genres.is_empty() {
                        genre = genres[rand::random::<usize>() % genres.len()].clone();
                    }
                }
                let q = format!("genre:\"{genre}\"");
                // (a few at a time: some logins may not ask for more at once)
                let songs = |v: &Value| -> Vec<Track> {
                    let items = v["items"].as_array().into_iter().flatten();
                    items.filter_map(|t| decode_sp_track(t, "", "")).collect()
                };
                let (v, t2) = spotify::search(&creds, &q, "track", None).await?;
                if t2.is_some() {
                    refreshed = t2;
                }
                let mut rows = songs(&v);
                if rows.is_empty() {
                    let (v2, t3) = spotify::search(&creds, &genre, "track", None).await?;
                    if t3.is_some() {
                        refreshed = t3;
                    }
                    rows = songs(&v2);
                }
                Ok::<_, &'static str>((genre, rows, refreshed))
            },
            move |res| {
                if !app.lib.is_current(serial)
                    || app.svc() != SP
                    || app.catalog.login.get() != login
                {
                    return;
                }
                match res {
                    Ok((genre, rows, tok)) => {
                        if let Some(t) = tok {
                            app.catalog.spotify.replace(Some(t));
                        }
                        app.show_cards(rows, &format!("Discover: {genre}"), "Spotify");
                    }
                    Err(msg) => app.status(msg),
                }
            },
        );
    }
    pub(super) fn spotify_discover_podcasts(self: &Rc<Self>, topic: &'static str) {
        let Some(creds) = self.sp_creds() else {
            self.status("Connect to Spotify to discover podcasts");
            return;
        };
        const TOPICS: [(&str, &str); 10] = [
            ("podcast", "Popular"),
            ("comedy", "Comedy"),
            ("true crime", "True crime"),
            ("news", "News"),
            ("sports", "Sports"),
            ("business", "Business"),
            ("health", "Health"),
            ("technology", "Technology"),
            ("history", "History"),
            ("music", "Music"),
        ];
        let active_idx = TOPICS.iter().position(|(k, _)| *k == topic).unwrap_or(0);
        let app = self.clone();
        let serial = self.lib.request_id();
        let login = self.catalog.login.get();
        self.lib.show_page(vec![], "Discover podcasts");
        self.lib.count.set_text("Spotify");
        self.status("Loading podcasts…");
        self.services.task(
            async move { spotify::search(&creds, topic, "show", None).await },
            move |res| {
                if !app.lib.is_current(serial)
                    || app.svc() != SP
                    || app.catalog.login.get() != login
                {
                    return;
                }
                match res {
                    Ok((v, tok)) => {
                        if let Some(t) = tok {
                            app.catalog.spotify.replace(Some(t));
                        }
                        let rows: Vec<Track> = v["items"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(decode_sp_show)
                            .collect();
                        app.show_cards_page(rows, "Discover podcasts", "Spotify");
                        let a = app.clone();
                        app.show_tabs(
                            TOPICS.iter().map(|(_, lbl)| (*lbl).into()).collect(),
                            active_idx,
                            move |i| {
                                a.spotify_discover_podcasts(TOPICS[i].0);
                            },
                        );
                    }
                    Err(msg) => app.status(msg),
                }
            },
        );
    }
    pub(super) fn spotify_search(
        self: &Rc<Self>,
        query: String,
        tab: &'static str,
        next: Option<String>,
    ) {
        let Some(creds) = self.sp_creds() else {
            self.status("Connect for catalog search, or paste a track link without signing in");
            return;
        };
        const TABS: [(&str, &str); 5] = [
            ("track", "Songs"),
            ("album", "Albums"),
            ("artist", "Artists"),
            ("playlist", "Playlists"),
            ("show", "Podcasts"),
        ];
        let active_idx = TABS.iter().position(|(k, _)| *k == tab).unwrap_or(0);
        let append = next.is_some();
        let before = next.clone();
        let heading = format!("Search: {query}");
        self.lib.filter.replace(tab.into());
        let app = self.clone();
        let serial = self.lib.request_id();
        let login = self.catalog.login.get();
        if append {
            self.lib.next.take();
        } else {
            self.lib.show(vec![], &heading);
        }
        self.lib.count.set_text("Spotify");
        self.status("Searching…");
        let q_req = query.clone();
        self.services.task(
            async move {
                let q = searchcmd::Search::parse(&q_req).for_spotify();
                spotify::search_page(&creds, &q, tab, next.as_deref()).await
            },
            move |res| {
                if !app.lib.is_current(serial)
                    || app.svc() != SP
                    || app.catalog.login.get() != login
                {
                    return;
                }
                match res {
                    Ok((v, tok)) => {
                        if let Some(t) = tok {
                            app.catalog.spotify.replace(Some(t));
                        }
                        let mut rows = if append { app.lib.rows.take() } else { vec![] };
                        let section = &v;
                        let next_url = section["next"].as_str().map(String::from);
                        let had = rows.len();
                        rows.extend(
                            section["items"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|item| match tab {
                                    "album" => decode_sp_album(item),
                                    "artist" => decode_sp_artist(item),
                                    "playlist" => decode_sp_playlist(item),
                                    "show" => decode_sp_show(item),
                                    _ => decode_sp_track(item, "", ""),
                                }),
                        );
                        let grew = rows.len() > had;
                        if tab == "track" {
                            if append {
                                app.lib.show_longer(rows, &heading);
                            } else {
                                app.lib.show(rows, &heading);
                            }
                            app.lib.count.set_text("Spotify");
                        } else {
                            app.show_cards(rows, &heading, "Spotify");
                        }
                        app.lib.next.replace(next_url);
                        let a = app.clone();
                        let q = query.clone();
                        app.show_tabs(
                            TABS.iter().map(|(_, lbl)| (*lbl).into()).collect(),
                            active_idx,
                            move |i| {
                                a.spotify_search(q.clone(), TABS[i].0, None);
                            },
                        );
                        if grew {
                            app.fill_window(app.lib.look())
                        }
                    }
                    Err(msg) => {
                        app.lib.next.replace(before);
                        app.status(msg);
                    }
                }
            },
        );
    }
    pub(super) fn spotify_browse(self: &Rc<Self>, item: &Track) {
        self.spotify_open(item.clone(), None)
    }
    pub(super) fn spotify_load_chip(self: &Rc<Self>, chip: &'static str) {
        if chip == "playlists" {
            return;
        }
        let Some(creds) = self.sp_creds() else {
            return;
        };
        let app = self.clone();
        let login = self.catalog.login.get();
        let (url, section) = match chip {
            "podcasts" => ("https://api.spotify.com/v1/me/shows?limit=50", None),
            "albums" => ("https://api.spotify.com/v1/me/albums?limit=50", None),
            "artists" => (
                "https://api.spotify.com/v1/me/following?type=artist&limit=50",
                Some("artists"),
            ),
            _ => return,
        };
        self.services.task(
            async move { spotify::all(&creds, url, section).await },
            move |res| {
                if app.catalog.login.get() != login {
                    return;
                }
                if let Ok((rows, tok)) = res {
                    if let Some(t) = tok {
                        app.catalog.spotify.replace(Some(t));
                    }
                    match chip {
                        "podcasts" => {
                            let items: Vec<Track> = rows
                                .iter()
                                .filter_map(|row| decode_sp_show(&row["show"]))
                                .collect();
                            app.lib.sp_shows.replace(Some(items));
                        }
                        "albums" => {
                            let items: Vec<Track> = rows
                                .iter()
                                .filter_map(|row| decode_sp_album(&row["album"]))
                                .collect();
                            app.lib.sp_albums.replace(Some(items));
                        }
                        "artists" => {
                            let items: Vec<Track> =
                                rows.iter().filter_map(decode_sp_artist).collect();
                            app.lib.sp_artists.replace(Some(items));
                        }
                        _ => {}
                    }
                    if app.svc() == SP {
                        app.render_sp_sidebar();
                    }
                }
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_tracks_only() {
        assert_eq!(
            link("https://youtu.be/abcdefghijk?t=2")
                .unwrap()
                .uri
                .as_str(),
            "https://music.youtube.com/watch?v=abcdefghijk"
        );
        assert!(link("spotify:track:1234567890123456789012").is_some());
        for s in [
            "https://youtube.com.fake/watch?v=abcdefghijk",
            "https://open.spotify.com/track/abc",
            "https://user@youtu.be/abcdefghijk",
            "https://youtu.be/abc%2Fdefghij",
        ] {
            assert!(link(s).is_none());
        }
    }
    #[test]
    fn spotify_decoders() {
        let img = json!([{"url":"https://i.scdn.co/image/abc123","width":300,"height":300}]);
        assert_eq!(spotify_cover(&img), "https://i.scdn.co/image/abc123");
        let bad_img = json!([{"url":"https://example.com/evil.jpg","width":300}]);
        assert_eq!(spotify_cover(&bad_img), "");
        let al = decode_sp_album(&json!({
            "id":"1234567890123456789012","name":"Night Drive",
            "artists":[{"name":"Demo Tapes"}],"release_date":"2024-05-01","images":img
        }))
        .unwrap();
        assert_eq!(al.kind, "album");
        assert_eq!(al.artist, "Demo Tapes • 2024");
        assert_eq!(al.cover, "https://i.scdn.co/image/abc123");
        let ar = decode_sp_artist(&json!({
            "id":"1234567890123456789012","name":"Paper Satellites",
            "genres":["indie","dreampop"],"images":img
        }))
        .unwrap();
        assert_eq!(ar.kind, "artist");
        assert_eq!(ar.artist, "indie, dreampop");
        let pl = decode_sp_playlist(&json!({
            "id":"1234567890123456789012","name":"Evening drive",
            "owner":{"display_name":"demo"},"images":img
        }))
        .unwrap();
        assert_eq!(pl.kind, "playlist");
        assert_eq!(pl.artist, "demo");
        let sh = decode_sp_show(&json!({
            "id":"1234567890123456789012","name":"Late Radio",
            "publisher":"Studio X","images":img
        }))
        .unwrap();
        assert_eq!(sh.kind, "show");
        assert_eq!(sh.artist, "Studio X");
    }
    #[test]
    fn provider_rows() {
        let v = json!({"items":[{"id":{"videoId":"abcdefghijk"},"snippet":{"title":"A &amp; B","channelTitle":"Band"}}]});
        assert_eq!(decode(YT, &v)[0].title, "A & B");
        let v = json!({"items":[{"track":{"id":"1234567890123456789012","name":"Test","artists":[{"name":"One"}],"duration_ms":1234}}]});
        assert_eq!(decode(SP, &v)[0].artist, "One");
    }
    #[test]
    fn sha1_and_hmac_vectors() {
        let hex = |bytes: [u8; 20]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            hex(sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        // RFC 2202 test case 2
        assert_eq!(
            hex(hmac_sha1(b"Jefe", b"what do ya want for nothing?")),
            "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
        );
    }
    #[test]
    fn spotify_totp_derivation() {
        let secret = [44u8, 55, 47, 42, 70, 40, 34, 114];
        let code1 = spotify_totp(&secret, 1_700_000_000);
        let code2 = spotify_totp(&secret, 1_700_000_000);
        assert_eq!(code1.len(), 6);
        assert!(code1.bytes().all(|b| b.is_ascii_digit()));
        assert_eq!(code1, code2);
        // Same 30s window produces same code.
        assert_eq!(
            spotify_totp(&secret, 1_700_000_010),
            spotify_totp(&secret, 1_700_000_015)
        );
    }
    #[test]
    fn clean_sp_dc_variants() {
        assert_eq!(clean_sp_dc("abc123").as_deref(), Some("abc123"));
        assert_eq!(
            clean_sp_dc("  sp_dc=AQD_token_val; Path=/; HttpOnly ").as_deref(),
            Some("AQD_token_val")
        );
        assert_eq!(clean_sp_dc("SP_DC=\"quoted\"").as_deref(), Some("quoted"));
        assert!(clean_sp_dc("").is_none());
        assert!(clean_sp_dc("sp_dc=;").is_none());
        assert!(clean_sp_dc("bad\r\ntoken").is_none());
        assert!(clean_sp_dc("has space").is_none());
    }
    #[test]
    fn parse_session_and_secrets() {
        let html = r#"<html><script id="session" type="application/json">{"accessToken":"tok123","accessTokenExpirationTimestampMs":9999999999999,"isAnonymous":false,"clientId":"cid1"}</script></html>"#;
        let (tok, exp, cid) = parse_session_script(html).unwrap();
        assert_eq!(tok, "tok123");
        assert!(exp >= 60);
        assert_eq!(cid, "cid1");

        let anon = r#"<script id="session" type="application/json">{"accessToken":"tok123","isAnonymous":true}</script>"#;
        assert!(parse_session_script(anon).is_none());

        let arr = parse_totp_secrets(&json!([
            {"version": 59, "secret": [1, 2, 3]},
            {"version": 61, "secret": [4, 5]}
        ]));
        assert_eq!(arr[0], (61, vec![4, 5]));
        assert_eq!(arr[1], (59, vec![1, 2, 3]));

        let map = parse_totp_secrets(&json!({
            "58": [9, 8],
            "62": [7, 6]
        }));
        assert_eq!(map[0], (62, vec![7, 6]));
        assert_eq!(map[1], (58, vec![9, 8]));
    }
    #[test]
    fn ytm_match_scoring() {
        let target = Track {
            service: SP,
            id: "1234567890123456789012".into(),
            title: "Midnight City".into(),
            artist: "M83".into(),
            dur: 243_000,
            ..Track::empty()
        };
        let wrong_cover = Track {
            service: YT,
            id: "aaaaaaaaaaa".into(),
            title: "Midnight City (Acoustic Piano Cover)".into(),
            artist: "Random Pianist".into(),
            dur: 320_000,
            ..Track::empty()
        };
        let exact = Track {
            service: YT,
            id: "bbbbbbbbbbb".into(),
            title: "Midnight City".into(),
            artist: "M83".into(),
            dur: 244_000,
            ..Track::empty()
        };
        let candidates = [wrong_cover, exact];
        let picked = ytm_matches(&target, &candidates)[0];
        assert_eq!(picked.id, "bbbbbbbbbbb");
    }
    #[test]
    fn sign_in_state() {
        assert!(callback("GET /?code=a&state=b HTTP/1.1", "c", "/").is_none());
        assert_eq!(
            callback("GET /?code=a&state=b HTTP/1.1", "b", "/"),
            Some(Ok("a".into()))
        );
        assert_eq!(
            callback("GET /login?code=x&state=b HTTP/1.1", "b", "/login"),
            Some(Ok("x".into()))
        );
        assert!(callback("GET /?code=x&state=b HTTP/1.1", "b", "/login").is_none());
        assert_eq!(
            callback("GET /?error=access_denied&state=b HTTP/1.1", "b", "/"),
            Some(Err("Spotify sign-in was cancelled."))
        );
    }
    #[test]
    fn pathfinder_scanner_ignores_unicode_in_a_hash_field() {
        let mut hashes = std::collections::HashMap::new();
        let text = format!(r#"f("example","query","{}")"#, "音".repeat(23));
        scan_hashes_in_js(&text, &mut hashes);
        assert!(hashes.is_empty());
    }

    #[test]
    fn pathfinder_hash_scan_and_chunk_urls() {
        let h1 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let h2 = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
        let js = format!(
            r#"var a=new p("fetchLibraryTracks","query","{h1}",null),b=new p("addToPlaylist","mutation","{h2}",null);u.u=e=>""+(({{123:"xpui-routes-search",456:"xpui-routes-artist"}})[e]||e)+"."+({{123:"aaaa1111",456:"bbbb2222",789:"cccc3333"}})[e]+".js""#
        );
        let mut hashes = std::collections::HashMap::new();
        scan_hashes_in_js(&js, &mut hashes);
        assert_eq!(
            hashes.get("fetchLibraryTracks").map(String::as_str),
            Some(h1)
        );
        assert_eq!(hashes.get("addToPlaylist").map(String::as_str), Some(h2));

        let chunks = parse_rspack_chunk_urls(
            &js,
            "https://open.spotifycdn.com/cdn/build/web-player/web-player.c46c3d13.js",
        );
        assert_eq!(chunks.len(), 3);
        assert!(chunks.iter().any(|(n, u)| {
            n == "xpui-routes-search"
                && u == "https://open.spotifycdn.com/cdn/build/web-player/xpui-routes-search.aaaa1111.js"
        }));
        assert!(chunks.iter().any(|(n, u)| {
            n == "789" && u == "https://open.spotifycdn.com/cdn/build/web-player/789.cccc3333.js"
        }));

        // Foreign, local-network, credentialed, or non-default-port script/cover URLs are refused.
        let html = concat!(
            r#"<script src="https://open.spotifycdn.com/cdn/build/web-player/web-player.1111.js"></script>"#,
            r#"<script src="https://127.0.0.1/spotifycdn.com/evil.js"></script>"#,
            r#"<script src="https://evil.example/spotifycdn.com/evil.js"></script>"#,
            r#"<script src="https://user@open.spotifycdn.com/a.js"></script>"#,
            r#"<script src="https://open.spotifycdn.com:8443/a.js"></script>"#,
        );
        assert_eq!(
            extract_spotifycdn_scripts(html),
            vec!["https://open.spotifycdn.com/cdn/build/web-player/web-player.1111.js"]
        );
        let hostile_js = r#"u.u=e=>""+(({1:"//127.0.0.1/evil",2:"safe"})[e]||e)+"."+({1:"aaaa",2:"bbbb"})[e]+".js""#;
        let hostile_chunks = parse_rspack_chunk_urls(
            hostile_js,
            "https://open.spotifycdn.com/cdn/build/web-player/web-player.c46c3d13.js",
        );
        assert_eq!(hostile_chunks.len(), 1);
        assert_eq!(hostile_chunks[0].0, "safe");
        assert_eq!(
            spotify_cover(&json!([{"url":"https://user@i.scdn.co/image/abc","width":300}])),
            ""
        );
        assert_eq!(
            spotify_cover(&json!([{"url":"https://.scdn.co/image/abc","width":300}])),
            ""
        );
    }
    #[test]
    fn pathfinder_mappers_feed_spotify_decoders() {
        let me = pf_map_profile(&json!({
            "me": {
                "profile": {
                    "uri": "spotify:user:demo123",
                    "username": "demo123",
                    "name": "Demo User",
                    "avatar": { "sources": [{ "url": "https://i.scdn.co/image/av1", "width": 300, "height": 300 }] }
                }
            }
        }))
        .unwrap();
        assert_eq!(me["display_name"], "Demo User");
        assert_eq!(me["id"], "demo123");

        let tr_json = pf_map_track(
            &json!({
                "uri": "spotify:track:1234567890123456789012",
                "name": "Night Song",
                "duration": { "totalMilliseconds": 210000 },
                "artists": { "items": [{ "uri": "spotify:artist:aaaaaaaaaaaaaaaaaaaaaa", "profile": { "name": "Synth" } }] },
                "albumOfTrack": {
                    "uri": "spotify:album:bbbbbbbbbbbbbbbbbbbbbb",
                    "name": "Midnight",
                    "coverArt": { "sources": [{ "url": "https://i.scdn.co/image/cov1", "width": 300, "height": 300 }] }
                }
            }),
            None,
        )
        .unwrap();
        let tr = decode_sp_track(&tr_json, "", "").unwrap();
        assert_eq!(tr.title, "Night Song");
        assert_eq!(tr.artist, "Synth");
        assert_eq!(tr.album, "Midnight");
        assert_eq!(tr.dur, 210000);
        assert_eq!(tr.cover, "https://i.scdn.co/image/cov1");

        let al_json = pf_map_album(&json!({
            "uri": "spotify:album:bbbbbbbbbbbbbbbbbbbbbb",
            "name": "Midnight",
            "artists": { "items": [{ "uri": "spotify:artist:aaaaaaaaaaaaaaaaaaaaaa", "profile": { "name": "Synth" } }] },
            "date": { "isoString": "2025-02-01T00:00:00Z", "precision": "DAY" },
            "coverArt": { "sources": [{ "url": "https://i.scdn.co/image/cov1", "width": 300, "height": 300 }] }
        }))
        .unwrap();
        let al = decode_sp_album(&al_json).unwrap();
        assert_eq!(al.title, "Midnight");
        assert_eq!(al.artist, "Synth • 2025");

        let ar_json = pf_map_artist(&json!({
            "uri": "spotify:artist:aaaaaaaaaaaaaaaaaaaaaa",
            "profile": { "name": "Synth" },
            "visuals": { "avatarImage": { "sources": [{ "url": "https://i.scdn.co/image/ar1", "width": 300, "height": 300 }] } }
        }))
        .unwrap();
        let ar = decode_sp_artist(&ar_json).unwrap();
        assert_eq!(ar.title, "Synth");

        let pl_json = pf_map_library_playlist(&json!({
            "item": {
                "_uri": "spotify:playlist:cccccccccccccccccccccc",
                "data": {
                    "uri": "spotify:playlist:cccccccccccccccccccccc",
                    "name": "Roadtrip",
                    "ownerV2": { "data": { "name": "Demo User" } },
                    "images": { "items": [{ "sources": [{ "url": "https://i.scdn.co/image/pl1", "width": 300, "height": 300 }] }] }
                }
            }
        }))
        .unwrap();
        let pl = decode_sp_playlist(&pl_json).unwrap();
        assert_eq!(pl.title, "Roadtrip");
        assert_eq!(pl.artist, "Demo User");

        let sh_json = pf_map_show(
            &json!({
                "uri": "spotify:show:dddddddddddddddddddddd",
                "name": "Tech Cast",
                "publisher": { "name": "Studio" },
                "coverArt": { "sources": [{ "url": "https://i.scdn.co/image/sh1", "width": 300, "height": 300 }] }
            }),
            "",
        )
        .unwrap();
        let sh = decode_sp_show(&sh_json).unwrap();
        assert_eq!(sh.title, "Tech Cast");
        assert_eq!(sh.artist, "Studio");

        let ep_json = pf_map_episode(&json!({
            "entity": {
                "data": {
                    "uri": "spotify:episode:eeeeeeeeeeeeeeeeeeeeee",
                    "name": "Ep 1",
                    "duration": { "totalMilliseconds": 1800000 },
                    "releaseDate": { "isoString": "2026-01-10T00:00:00Z", "precision": "DAY" },
                    "coverArt": { "sources": [{ "url": "https://i.scdn.co/image/ep1", "width": 300, "height": 300 }] }
                }
            }
        }))
        .unwrap();
        let ep = decode_sp_episode(&ep_json, "Tech Cast", "").unwrap();
        assert_eq!(ep.title, "Ep 1");
        assert_eq!(ep.dur, 1800000);
    }

    #[test]
    fn pathfinder_pagination_stops_on_empty_or_complete_pages() {
        let base = Url::parse("https://api.spotify.com/v1/artists/1234567890123456789012/albums?limit=50").unwrap();
        let partial = pf_page(&base, vec![json!({"id": "1"})], 100, 0, 50);
        assert_eq!(
            partial["next"].as_str(),
            Some("https://api.spotify.com/v1/artists/1234567890123456789012/albums?offset=50&limit=50")
        );
        // An empty page must never emit a next link even when totalCount is higher.
        let empty = pf_page(&base, vec![], 100, 0, 50);
        assert!(empty["next"].is_null());
        // Single-shot fallback responses (such as queryArtistOverview) end cleanly even when > 50 items.
        let all: Vec<Value> = (0..60).map(|i| json!({"id": i})).collect();
        let complete = pf_page(&base, all, 60, 0, 60);
        assert!(complete["next"].is_null());
        // Extreme offsets saturate cleanly without panicking or emitting another page.
        let max = pf_page(&base, vec![json!({"id": "1"})], u64::MAX, u64::MAX, 50);
        assert!(max["next"].is_null());
    }
}
#[test]
#[ignore = "network"]
fn songs_play_without_an_account() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    // The album version of the second one is not available everywhere.
    for (artist, title, dur) in [
        ("Rick Astley", "Never Gonna Give You Up", 213_000),
        ("Pitbull, TJR", "Don't Stop the Party (feat. TJR)", 206_000),
    ] {
        let t = Track {
            service: SP,
            kind: "track".into(),
            artist: artist.into(),
            title: title.into(),
            dur,
            ..Track::empty()
        };
        let at = std::time::Instant::now();
        let found = rt.block_on(sound_for(&t, None)).map(|(id, _)| id);
        println!("{}: {found:?} after {:?}", t.label(), at.elapsed());
        assert!(found.is_ok() || found == Err(ytm::ROBOT));
    }
}
#[test]
fn songs_go_to_the_spotify_app_on_this_computer() {
    let d = |id: &str, name: &str, kind: &str, on: bool| json!({"id": id, "name": name, "type": kind, "is_active": on});
    let all = json!({"devices": [d("tv", "TV", "TV", true), d("other", "LAPTOP", "Computer", false), d("me", "Desk-PC", "Computer", false)]});
    let id = |v: &Value, pc: &str, any: bool| pick_app(v, pc, any).map(|(id, _)| id);
    assert_eq!(id(&all, "DESK-PC", false).as_deref(), Some("me"));
    assert_eq!(id(&all, "", false).as_deref(), Some("other"));
    // A TV or phone in another room starts only when there is nothing else.
    let phone = json!({"devices": [d("tv", "TV", "TV", true)]});
    assert_eq!(id(&phone, "DESK-PC", false), None);
    assert_eq!(id(&phone, "DESK-PC", true).as_deref(), Some("tv"));
    assert_eq!(id(&json!({"devices": []}), "DESK-PC", true), None);
}
/// The real requests, against a pretend Spotify that has enough after the first answer.
#[test]
fn a_wait_sends_nothing_and_shows_what_was_kept() {
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://127.0.0.1:{}/v1", door.local_addr().unwrap().port());
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    std::thread::spawn(move || {
        for mut guest in door.incoming().flatten() {
            let _ = guest.read(&mut [0; 8192]);
            let answer = if count.fetch_add(1, SeqCst) == 0 {
                "HTTP/1.1 200 OK\r\nContent-Length: 13\r\nConnection: close\r\n\r\n{\"items\":[1]}"
            } else {
                "HTTP/1.1 429 No\r\nRetry-After: 90\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            };
            let _ = guest.write_all(answer.as_bytes());
        }
    });
    let tok = |id: &str| Token {
        access: "test".into(),
        until: std::time::Instant::now() + Duration::from_secs(600),
        auth: SpotifyAuth::OAuth {
            client_id: format!("{id} {at}"),
            refresh: String::new(),
        },
    };
    let (mine, shared) = (tok("mine"), tok("shared"));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let (songs, albums) = (format!("{at}/me/tracks"), format!("{at}/me/albums"));
        let kept = json!({"items": [1]});
        assert_eq!(spotify_get(&mine, &songs, &[]).await.unwrap().0, kept);
        assert_eq!(spotify_get(&mine, &songs, &[]).await.unwrap().0, kept);
        assert_eq!(asked.load(SeqCst), 1, "the same list isn't asked twice");
        // Something new: now Spotify wants a rest, and gets it.
        let no = |r: Result<(Value, Option<Token>)>| r.err() == Some(limit::LIMITED);
        assert!(no(spotify_get(&mine, &albums, &[]).await));
        assert_eq!(asked.load(SeqCst), 2);
        assert!((88..=90).contains(&limit::answers().left_for(mine.app_id(), "/me/albums")));
        for _ in 0..5 {
            assert!(no(spotify_get(&mine, &albums, &[]).await));
        }
        let play = format!("{at}/me/player/play");
        let sent = spotify_api_send(&mine, reqwest::Method::PUT, &play, &[], None).await;
        assert_eq!(sent.unwrap().0, 429);
        assert_eq!(asked.load(SeqCst), 3, "a long wait is for its kind only");
        // Refused as well: from now on nothing is sent, and what was kept still shows.
        limit::answers().outdated();
        for _ in 0..3 {
            assert_eq!(spotify_get(&mine, &songs, &[]).await.unwrap().0, kept);
            assert!(no(spotify_get(&mine, &format!("{at}/me/shows"), &[]).await));
            let sent = spotify_api_send(&mine, reqwest::Method::PUT, &play, &[], None).await;
            assert_eq!(sent.unwrap().0, 429);
        }
        assert_eq!(asked.load(SeqCst), 3, "nothing was sent during the wait");
        // The other ID has its own limit.
        assert!(no(spotify_get(&shared, &albums, &[]).await));
        assert_eq!(asked.load(SeqCst), 4);
    });
}
