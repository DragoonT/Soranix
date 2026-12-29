//! Yandex Music client: account, search, library (liked songs, albums, artists, playlists),
//! My Wave with feedback and mood/character/language settings, lyrics, scrobbling, and signed
//! stream URLs.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use reqwest::{Client, Method};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{CoreError, CoreResult};
use crate::models::{
    Account, Album, Artist, LyricsResult, PageResult, Playlist, Shelf, StreamInfo, Track,
};
use crate::storage::{
    load_locked_json, save_locked_json, write_private_file, NoopLocker, SecretLocker,
};

pub const DEFAULT_API_BASE: &str = "https://api.music.yandex.net";
pub const OAUTH_CLIENT_ID: &str = "23cabbbdc6cd418abb4b39c32c41195d";
pub const OAUTH_URL: &str =
    "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d";

const SIGN_SALT: &str = "XGRlBW9FXlekgbPrRHuSiA";
const LYRICS_SIGN_KEY: &str = "p93jhgh689SBReK6ghtw62";
const CLIENT_HEADER: &str = "YandexMusicAndroid/24023621";
const USER_AGENT: &str = "Yandex-Music-API";

const API_TIMEOUT: Duration = Duration::from_secs(25);
const FIRE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_API_BYTES: usize = 8 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 1024 * 1024;
const STREAM_TTL: Duration = Duration::from_secs(90);
const STREAM_CACHE_CAP: usize = 64;
const BATCH_SIZE: usize = 50;
const LIKED_PAGE_SIZE: usize = 150;
const SEARCH_PAGE_SIZE: usize = 20;
const MAX_ARTIST_PAGES: usize = 30;

const MOOD_VALUES: [&str; 5] = ["", "active", "fun", "calm", "sad"];
const DIVERSITY_VALUES: [&str; 4] = ["", "favorite", "discover", "popular"];
const LANGUAGE_VALUES: [&str; 4] = ["", "russian", "not-russian", "without-words"];

const ERR_NOT_SIGNED_IN: &str = "Not signed in to Yandex Music.";
const ERR_AUTH: &str = "Yandex Music rejected your token. Sign in again.";
const ERR_RATE_LIMIT: &str = "Yandex Music asked to slow down. Try again in a moment.";
const ERR_NOT_FOUND: &str = "Not found on Yandex Music.";
const ERR_TIMEOUT: &str = "Yandex Music took too long to answer.";
const ERR_NETWORK: &str = "Could not reach Yandex Music. Check your connection.";
const ERR_BAD_ANSWER: &str = "Yandex Music sent an answer Soranix could not read.";
const ERR_UPSTREAM: &str = "Yandex Music could not complete that request.";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct YandexLogin {
    token: String,
    uid: String,
    #[serde(default)]
    account_name: String,
    #[serde(default)]
    login: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveSettings {
    #[serde(default)]
    pub mood_energy: String,
    #[serde(default)]
    pub diversity: String,
    #[serde(default)]
    pub language: String,
}

impl WaveSettings {
    fn sanitized(self) -> Self {
        let pick = |v: String, allowed: &[&str]| {
            if allowed.contains(&v.as_str()) {
                v
            } else {
                String::new()
            }
        };
        Self {
            mood_energy: pick(self.mood_energy, &MOOD_VALUES),
            diversity: pick(self.diversity, &DIVERSITY_VALUES),
            language: pick(self.language, &LANGUAGE_VALUES),
        }
    }
}

#[derive(Debug, Clone)]
struct StreamCacheEntry {
    url: String,
    kbps: Option<u32>,
    at: Instant,
}

struct Session {
    login: Option<YandexLogin>,
    revision: u64,
}

#[derive(Clone)]
struct LikedTrack {
    id: String,
    added: Option<i64>,
}

pub struct YandexClient {
    file_path: PathBuf,
    wave_path: PathBuf,
    api_base: String,
    locker: Arc<dyn SecretLocker>,
    client: Client,
    session: Mutex<Session>,
    liked_ids: Mutex<Vec<LikedTrack>>,
    liked_set: Mutex<HashSet<String>>,
    liked_loaded: AtomicBool,
    wave_batch_id: Mutex<Option<String>>,
    wave_settings: Mutex<WaveSettings>,
    stream_cache: Mutex<HashMap<String, StreamCacheEntry>>,
}

/// RFC 2104 HMAC-SHA256 using `sha2::Sha256`.
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    use sha2::{Digest as _, Sha256};

    const BLOCK: usize = 64;
    let mut k = [0u8; BLOCK];
    if key.len() > BLOCK {
        let hashed = Sha256::digest(key);
        k[..32].copy_from_slice(&hashed);
    } else {
        k[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; BLOCK];
    let mut opad = [0x5cu8; BLOCK];
    for i in 0..BLOCK {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

fn md5_hex(input: &str) -> String {
    use md5::{Digest as _, Md5};

    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

/// Extracts an OAuth token from a full redirect URL (`#access_token=...` or `?access_token=...`),
/// an `OAuth <token>` header value, or a bare token string.
pub fn extract_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if let Some(pos) = trimmed.find("access_token=") {
        let rest = &trimmed[pos + "access_token=".len()..];
        let end = rest
            .find(|c: char| matches!(c, '&' | '#') || c.is_whitespace())
            .unwrap_or(rest.len());
        let part = &rest[..end];
        urlencoding::decode(part)
            .map(|s| s.into_owned())
            .unwrap_or_else(|_| part.to_owned())
    } else if trimmed
        .get(..6)
        .is_some_and(|start| start.eq_ignore_ascii_case("oauth "))
    {
        trimmed[6..].trim().to_owned()
    } else {
        trimmed.to_owned()
    };

    let valid = (10..=4096).contains(&candidate.len())
        && candidate
            .chars()
            .all(|c| c.is_ascii_graphic());
    valid.then_some(candidate)
}

/// Whether the sign-in may go along to this address, which came out of an answer: only to
/// Yandex itself, over https (or to the server that gave the answer).
fn may_have_token(address: &str, api_base: &str) -> bool {
    let (Ok(to), Ok(base)) = (url::Url::parse(address), url::Url::parse(api_base)) else {
        return false;
    };
    if !to.username().is_empty() || to.password().is_some() {
        return false;
    }
    let host = to.host_str().unwrap_or("");
    to.origin() == base.origin()
        || to.scheme() == "https"
            && to.port().is_none()
            && ["yandex.net", "yandex.ru", "yandex.com"].iter().any(|y| {
                host.strip_suffix(y)
                    .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
            })
}

fn unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn iso_now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn str_val(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn clean_track_id(id: &str) -> String {
    let s = id.trim();
    let s = s.strip_prefix("ym:").unwrap_or(s);
    s.split(':').next().unwrap_or("").trim().to_owned()
}

fn clean_album_id(id: &str) -> String {
    let s = id.trim();
    s.strip_prefix("ym-album:").unwrap_or(s).trim().to_owned()
}

fn clean_artist_id(id: &str) -> String {
    let s = id.trim();
    s.strip_prefix("ym-artist:").unwrap_or(s).trim().to_owned()
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn cover_url(raw: &str, size: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    if raw.starts_with("http://127.0.0.1") || raw.starts_with("http://localhost") {
        return raw.replace("%%", size);
    }
    let clean = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))
        .unwrap_or(raw)
        .replace("%%", size);
    format!("https://{clean}")
}

fn cover_from_value(v: &Value, size: &str) -> String {
    let uri = v["coverUri"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| v["ogImage"].as_str().filter(|s| !s.is_empty()))
        .or_else(|| v["cover"]["uri"].as_str().filter(|s| !s.is_empty()))
        .or_else(|| {
            v["cover"]["itemsUri"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            v["albums"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(|al| al["coverUri"].as_str())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("");
    cover_url(uri, size)
}

fn xml_tag(xml: &str, tag: &str) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    let open = format!("<{}>", tag.to_ascii_lowercase());
    let close = format!("</{}>", tag.to_ascii_lowercase());
    let start = lower.find(&open)? + open.len();
    let rel_end = lower[start..].find(&close)?;
    let val = xml[start..start + rel_end].trim();
    (!val.is_empty()).then(|| val.to_owned())
}

fn has_lrc_timestamps(text: &str) -> bool {
    text.lines().any(|line| {
        let bytes = line.trim_start().as_bytes();
        // Matches [mm:ss], [m:ss.xx], [mm:ss.xxx]
        if bytes.first() != Some(&b'[') {
            return false;
        }
        let Some(close) = bytes.iter().position(|&b| b == b']') else {
            return false;
        };
        let inside = &bytes[1..close];
        let Some(colon) = inside.iter().position(|&b| b == b':') else {
            return false;
        };
        let mins = &inside[..colon];
        let rest = &inside[colon + 1..];
        let (secs, frac) = match rest.iter().position(|&b| b == b'.') {
            Some(dot) => (&rest[..dot], Some(&rest[dot + 1..])),
            None => (rest, None),
        };
        (1..=2).contains(&mins.len())
            && mins.iter().all(u8::is_ascii_digit)
            && secs.len() == 2
            && secs.iter().all(u8::is_ascii_digit)
            && frac.is_none_or(|f| (1..=3).contains(&f.len()) && f.iter().all(u8::is_ascii_digit))
    })
}

fn map_track(raw: &Value, liked: Option<&HashSet<String>>, force_starred: Option<bool>) -> Option<Track> {
    let t = if raw["track"].is_object() {
        &raw["track"]
    } else {
        raw
    };
    let raw_id = {
        let s = str_val(&t["id"]);
        if s.is_empty() {
            str_val(&t["realId"])
        } else {
            s
        }
    };
    let id = clean_track_id(&raw_id);
    if id.is_empty() {
        return None;
    }
    let mut title = t["title"].as_str().unwrap_or("").trim().to_owned();
    let artists: Vec<String> = t["artists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["name"].as_str().map(str::trim))
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    if title.is_empty() || (t["available"].as_bool() == Some(false) && artists.is_empty()) {
        return None;
    }
    if let Some(ver) = t["version"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        if !title.to_lowercase().contains(&ver.to_lowercase()) {
            title = format!("{title} ({ver})");
        }
    }
    let artist_id = t["artists"]
        .as_array()
        .and_then(|a| a.first())
        .map(|a| str_val(&a["id"]))
        .filter(|s| !s.is_empty());
    let album_obj = t["albums"].as_array().and_then(|a| a.first());
    let album = album_obj
        .and_then(|a| a["title"].as_str())
        .unwrap_or("")
        .to_owned();
    let album_id = album_obj
        .map(|a| str_val(&a["id"]))
        .filter(|s| !s.is_empty());
    let dur = t["durationMs"].as_u64().unwrap_or(0);
    let img = cover_from_value(t, "200x200");
    let img_large = cover_from_value(t, "600x600");
    let starred = force_starred.or_else(|| {
        liked
            .filter(|s| !s.is_empty())
            .map(|s| s.contains(&id))
    });

    let mut track = Track::new(id.clone(), title);
    track.url = format!("ym:{id}");
    track.track_type = "track".into();
    track.artists = artists;
    track.album = album;
    track.dur = dur;
    track.img = img;
    track.img_large = img_large;
    track.album_id = album_id;
    track.artist_id = artist_id;
    track.starred = starred;
    if raw["track"].is_object() {
        track.added = crate::models::date_added(&raw["timestamp"]);
    }
    track.link = Some(format!("https://music.yandex.ru/track/{id}"));
    Some(track)
}

fn map_album(raw: &Value) -> Option<Album> {
    let a = if raw["album"].is_object() {
        &raw["album"]
    } else {
        raw
    };
    let id = str_val(&a["id"]);
    if id.is_empty() {
        return None;
    }
    let name = a["title"].as_str().unwrap_or("Album").to_owned();
    let artists = a["artists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x["name"].as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let year = str_val(&a["year"]);
    let mut sub_parts = vec!["Album".to_owned()];
    if !artists.is_empty() {
        sub_parts.push(artists);
    }
    if !year.is_empty() {
        sub_parts.push(year);
    }
    Some(Album {
        item_type: "album".into(),
        id,
        name,
        sub: sub_parts.join(" · "),
        img: cover_from_value(a, "200x200"),
        img_large: cover_from_value(a, "600x600"),
    })
}

fn map_artist(raw: &Value) -> Option<Artist> {
    let a = if raw["artist"].is_object() {
        &raw["artist"]
    } else {
        raw
    };
    let id = str_val(&a["id"]);
    if id.is_empty() {
        return None;
    }
    let name = a["name"].as_str().unwrap_or("Artist").to_owned();
    let count = a["counts"]["tracks"].as_u64().unwrap_or(0);
    let sub = if count > 0 {
        format!("Artist · {count} tracks")
    } else {
        "Artist".into()
    };
    Some(Artist {
        item_type: "artist".into(),
        id,
        name,
        sub,
        img: cover_from_value(a, "200x200"),
        img_large: cover_from_value(a, "600x600"),
    })
}

fn map_playlist(raw: &Value, default_uid: &str) -> Option<Playlist> {
    let p = if raw["playlist"].is_object() {
        &raw["playlist"]
    } else {
        raw
    };
    let owner_uid = {
        let from_owner = str_val(&p["owner"]["uid"]);
        if !from_owner.is_empty() {
            from_owner
        } else {
            let from_p = str_val(&p["uid"]);
            if !from_p.is_empty() {
                from_p
            } else {
                default_uid.to_owned()
            }
        }
    };
    let kind = str_val(&p["kind"]);
    if owner_uid.is_empty() || kind.is_empty() {
        return None;
    }
    let id = format!("{owner_uid}:{kind}");
    let name = p["title"].as_str().unwrap_or("Playlist").to_owned();
    let count = p["trackCount"].as_u64().unwrap_or(0);
    let owner_name = p["owner"]["name"]
        .as_str()
        .or_else(|| p["owner"]["login"].as_str())
        .unwrap_or("");
    let sub = if !owner_name.is_empty() && count > 0 {
        format!("{owner_name} · {count} tracks")
    } else if count > 0 {
        format!("{count} tracks")
    } else {
        owner_name.to_owned()
    };
    let img = cover_from_value(p, "200x200");
    let owner_login = p["owner"]["login"].as_str().unwrap_or(&owner_uid);
    let link = format!(
        "https://music.yandex.ru/users/{}/playlists/{}",
        urlencoding::encode(owner_login),
        urlencoding::encode(&kind)
    );
    Some(Playlist {
        id,
        name,
        sub,
        img,
        // Yandex Music playlist creation/editing is not supported in Soranix.
        own: false,
        item_type: Some("playlist".into()),
        sharing: None,
        description: p["description"].as_str().map(String::from),
        quick_mix: None,
        kind: Some(kind),
        num: Some(count),
        owner_id: owner_uid.parse().ok(),
        link: Some(link),
    })
}

fn account_of(l: &YandexLogin) -> Account {
    let name = if !l.account_name.is_empty() {
        l.account_name.clone()
    } else if !l.login.is_empty() {
        l.login.clone()
    } else {
        format!("ID {}", l.uid)
    };
    Account {
        name,
        handle: l.login.clone(),
        base: None,
        server_name: None,
        kept: None,
    }
}

async fn read_bounded(mut resp: reqwest::Response, max_bytes: usize) -> CoreResult<Vec<u8>> {
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| {
        if e.is_timeout() {
            CoreError::upstream(ERR_TIMEOUT)
        } else {
            CoreError::upstream(ERR_NETWORK)
        }
    })? {
        if buf.len() + chunk.len() > max_bytes {
            return Err(CoreError::upstream(ERR_BAD_ANSWER));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

fn map_status_err(status: u16) -> CoreError {
    match status {
        401 | 403 => CoreError::auth(ERR_AUTH),
        404 => CoreError::not_found(ERR_NOT_FOUND),
        429 => CoreError::upstream(ERR_RATE_LIMIT),
        _ => CoreError::upstream(ERR_UPSTREAM),
    }
}

fn load_wave_settings(path: &std::path::Path) -> WaveSettings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<WaveSettings>(&text).ok())
        .map(WaveSettings::sanitized)
        .unwrap_or_default()
}

impl YandexClient {
    pub fn new(
        session_dir: PathBuf,
        settings_dir: PathBuf,
        locker: Option<Arc<dyn SecretLocker>>,
        client: Client,
    ) -> Arc<Self> {
        Self::with_base(
            session_dir,
            settings_dir,
            locker,
            client,
            DEFAULT_API_BASE.to_owned(),
        )
    }

    pub fn with_base(
        session_dir: PathBuf,
        settings_dir: PathBuf,
        locker: Option<Arc<dyn SecretLocker>>,
        client: Client,
        api_base: String,
    ) -> Arc<Self> {
        let locker = locker.unwrap_or_else(|| Arc::new(NoopLocker));
        let file_path = session_dir.join("yandex.json");
        let wave_path = settings_dir.join("ym-wave-settings.json");
        let login = load_locked_json::<YandexLogin>(&file_path, &locker)
            .filter(|l| !l.token.is_empty() && !l.uid.is_empty());
        let wave_settings = load_wave_settings(&wave_path);
        Arc::new(Self {
            file_path,
            wave_path,
            api_base: api_base.trim_end_matches('/').to_owned(),
            locker,
            client,
            session: Mutex::new(Session { login, revision: 0 }),
            liked_ids: Mutex::new(Vec::new()),
            liked_set: Mutex::new(HashSet::new()),
            liked_loaded: AtomicBool::new(false),
            wave_batch_id: Mutex::new(None),
            wave_settings: Mutex::new(wave_settings),
            stream_cache: Mutex::new(HashMap::new()),
        })
    }

    pub fn signed_in(&self) -> bool {
        self.session.lock().unwrap().login.is_some()
    }

    fn need(&self) -> CoreResult<YandexLogin> {
        self.snapshot().map(|(login, _)| login)
    }

    fn snapshot(&self) -> CoreResult<(YandexLogin, u64)> {
        let session = self.session.lock().unwrap();
        let login = session.login.clone().ok_or_else(|| CoreError::auth(ERR_NOT_SIGNED_IN))?;
        Ok((login, session.revision))
    }

    // Hold this guard until the response has been applied, so logout can't race the write.
    fn current(&self, revision: u64) -> CoreResult<std::sync::MutexGuard<'_, Session>> {
        let session = self.session.lock().unwrap();
        if session.revision != revision {
            return Err(CoreError::auth(ERR_NOT_SIGNED_IN));
        }
        Ok(session)
    }

    fn clear_caches(&self) {
        self.liked_ids.lock().unwrap().clear();
        self.liked_set.lock().unwrap().clear();
        self.liked_loaded.store(false, Ordering::SeqCst);
        *self.wave_batch_id.lock().unwrap() = None;
        self.stream_cache.lock().unwrap().clear();
    }

    async fn api_request(
        &self,
        token: &str,
        path: &str,
        query: &[(&str, String)],
        json_body: Option<&Value>,
        form_body: Option<&[(&str, String)]>,
        timeout: Duration,
    ) -> CoreResult<Value> {
        let method = if json_body.is_some() || form_body.is_some() {
            Method::POST
        } else {
            Method::GET
        };
        let url = format!("{}{path}", self.api_base);
        let mut req = self
            .client
            .request(method, &url)
            .timeout(timeout)
            .header("Authorization", format!("OAuth {token}"))
            .header("X-Yandex-Music-Client", CLIENT_HEADER)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/json")
            .header("Accept-Language", "ru");
        if !query.is_empty() {
            req = req.query(query);
        }
        if let Some(body) = json_body {
            req = req.json(body);
        } else if let Some(form) = form_body {
            req = req.form(form);
        }
        let resp = req.send().await.map_err(|e| {
            if e.is_timeout() {
                CoreError::upstream(ERR_TIMEOUT)
            } else {
                CoreError::upstream(ERR_NETWORK)
            }
        })?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(map_status_err(status));
        }
        let bytes = read_bounded(resp, MAX_API_BYTES).await?;
        let parsed: Value =
            serde_json::from_slice(&bytes).map_err(|_| CoreError::upstream(ERR_BAD_ANSWER))?;
        if let Some(result) = parsed.get("result").filter(|r| !r.is_null()) {
            Ok(result.clone())
        } else {
            Ok(parsed)
        }
    }

    async fn get(&self, path: &str, query: &[(&str, String)]) -> CoreResult<Value> {
        let l = self.need()?;
        self.api_request(&l.token, path, query, None, None, API_TIMEOUT)
            .await
    }

    async fn post_json(
        &self,
        path: &str,
        query: &[(&str, String)],
        body: &Value,
        timeout: Duration,
    ) -> CoreResult<Value> {
        let l = self.need()?;
        self.api_request(&l.token, path, query, Some(body), None, timeout)
            .await
    }

    async fn post_form(
        &self,
        path: &str,
        form: &[(&str, String)],
        timeout: Duration,
    ) -> CoreResult<Value> {
        let l = self.need()?;
        self.api_request(&l.token, path, &[], None, Some(form), timeout)
            .await
    }

    pub async fn set_token(&self, raw_token: &str) -> CoreResult<Account> {
        let revision = self.session.lock().unwrap().revision;
        let token = extract_token(raw_token).ok_or_else(|| {
            CoreError::validation("Paste a valid Yandex Music token or sign-in link.")
        })?;
        let res = self
            .api_request(
                &token,
                "/account/status",
                &[],
                None,
                None,
                API_TIMEOUT,
            )
            .await?;
        let acct = &res["account"];
        let uid = str_val(&acct["uid"]);
        if uid.is_empty() {
            return Err(CoreError::auth(ERR_AUTH));
        }
        let login_name = acct["login"].as_str().unwrap_or("").to_owned();
        let display = acct["displayName"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| {
                if !login_name.is_empty() {
                    login_name.clone()
                } else {
                    format!("ID {uid}")
                }
            });
        let saved = YandexLogin {
            token,
            uid,
            account_name: display,
            login: login_name,
        };
        let mut session = self.current(revision)?;
        save_locked_json(&self.file_path, &saved, &self.locker, false)?;
        let out = account_of(&saved);
        session.login = Some(saved);
        session.revision = session.revision.wrapping_add(1);
        self.clear_caches();
        Ok(out)
    }

    pub async fn account(&self) -> CoreResult<Account> {
        let (l, revision) = self.snapshot()?;
        let response = self.api_request(&l.token, "/account/status", &[], None, None, API_TIMEOUT).await;
        let mut session = self.current(revision)?;
        match response {
            Ok(res) => {
                let acct = &res["account"];
                let uid = str_val(&acct["uid"]);
                if uid.is_empty() {
                    return Ok(account_of(&l));
                }
                let login_name = acct["login"].as_str().unwrap_or(&l.login).to_owned();
                let display = acct["displayName"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| {
                        if !login_name.is_empty() {
                            login_name.clone()
                        } else {
                            format!("ID {uid}")
                        }
                    });
                let updated = YandexLogin {
                    token: l.token,
                    uid,
                    account_name: display,
                    login: login_name,
                };
                let out = account_of(&updated);
                session.login = Some(updated);
                Ok(out)
            }
            Err(CoreError::Auth(m)) => Err(CoreError::Auth(m)),
            Err(_) => Ok(account_of(&l)),
        }
    }

    pub fn logout(&self) -> bool {
        let mut session = self.session.lock().unwrap();
        session.login = None;
        session.revision = session.revision.wrapping_add(1);
        self.clear_caches();
        let _ = std::fs::remove_file(&self.file_path);
        true
    }

    pub async fn find_page(
        &self,
        query: &str,
        filter: &str,
        cursor: Option<&str>,
    ) -> CoreResult<PageResult> {
        let l = self.need()?;
        let q = query.trim();
        if q.is_empty() {
            return Ok(PageResult {
                items: vec![],
                next: None,
            });
        }
        let page: usize = cursor.and_then(|c| c.parse().ok()).unwrap_or(0);
        let api_type = match filter {
            "songs" | "track" => "track",
            "albums" | "album" => "album",
            "artists" | "artist" => "artist",
            "playlists" | "playlist" => "playlist",
            _ => "all",
        };
        let res = self
            .get(
                "/search",
                &[
                    ("text", q.to_owned()),
                    ("type", api_type.to_owned()),
                    ("page", page.to_string()),
                ],
            )
            .await?;

        let liked = self.liked_set.lock().unwrap().clone();
        let mut items = Vec::new();
        let mut total = 0usize;

        if matches!(api_type, "all" | "track") {
            if let Some(arr) = res["tracks"]["results"].as_array() {
                for r in arr {
                    if let Some(t) = map_track(r, Some(&liked), None) {
                        items.push(json!(t));
                    }
                }
            }
            total = total.max(res["tracks"]["total"].as_u64().unwrap_or(0) as usize);
        }
        if matches!(api_type, "all" | "album") {
            if let Some(arr) = res["albums"]["results"].as_array() {
                for r in arr {
                    if let Some(a) = map_album(r) {
                        items.push(json!(a));
                    }
                }
            }
            total = total.max(res["albums"]["total"].as_u64().unwrap_or(0) as usize);
        }
        if matches!(api_type, "all" | "artist") {
            if let Some(arr) = res["artists"]["results"].as_array() {
                for r in arr {
                    if let Some(a) = map_artist(r) {
                        items.push(json!(a));
                    }
                }
            }
            total = total.max(res["artists"]["total"].as_u64().unwrap_or(0) as usize);
        }
        if matches!(api_type, "all" | "playlist") {
            if let Some(arr) = res["playlists"]["results"].as_array() {
                for r in arr {
                    if let Some(p) = map_playlist(r, &l.uid) {
                        items.push(json!(p));
                    }
                }
            }
            total = total.max(res["playlists"]["total"].as_u64().unwrap_or(0) as usize);
        }

        let next_page = page.saturating_add(1);
        let has_more = next_page.saturating_mul(SEARCH_PAGE_SIZE) < total && !items.is_empty();
        let next = has_more.then(|| next_page.to_string());
        Ok(PageResult { items, next })
    }

    async fn fetch_tracks_by_ids(
        &self,
        ids: &[String],
        force_starred: Option<bool>,
    ) -> CoreResult<Vec<Track>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let liked = self.liked_set.lock().unwrap().clone();
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(BATCH_SIZE) {
            let joined = chunk.join(",");
            let res = match self
                .get("/tracks", &[("track-ids", joined.clone())])
                .await
            {
                Ok(v) => v,
                Err(CoreError::Auth(m)) => return Err(CoreError::Auth(m)),
                Err(_) => {
                    self.post_form("/tracks", &[("track-ids", joined)], API_TIMEOUT)
                        .await?
                }
            };
            if let Some(arr) = res.as_array() {
                for r in arr {
                    if let Some(t) = map_track(r, Some(&liked), force_starred) {
                        out.push(t);
                    }
                }
            }
        }
        Ok(out)
    }

    async fn load_liked_ids(&self) -> CoreResult<Vec<LikedTrack>> {
        let (l, revision) = self.snapshot()?;
        let path = format!("/users/{}/likes/tracks", urlencoding::encode(&l.uid));
        let res = self.api_request(&l.token, &path, &[], None, None, API_TIMEOUT).await?;
        let arr = res["library"]["tracks"]
            .as_array()
            .or_else(|| res["tracks"].as_array())
            .or_else(|| res.as_array());
        let ids: Vec<LikedTrack> = arr
            .into_iter()
            .flatten()
            .filter_map(|x| {
                let id = clean_track_id(&str_val(&x["id"]));
                (!id.is_empty()).then(|| LikedTrack {
                    id,
                    added: crate::models::date_added(&x["timestamp"]),
                })
            })
            .collect();
        let _session = self.current(revision)?;
        // Only a recognized list can establish that the account has no likes.
        if arr.is_some() {
            *self.liked_ids.lock().unwrap() = ids.clone();
            *self.liked_set.lock().unwrap() = ids.iter().map(|row| row.id.clone()).collect();
            self.liked_loaded.store(true, Ordering::SeqCst);
        }
        Ok(ids)
    }

    async fn liked_tracks(&self, rows: &[LikedTrack], revision: u64) -> CoreResult<Vec<Track>> {
        let ids: Vec<_> = rows.iter().map(|row| row.id.clone()).collect();
        let songs = self.fetch_tracks_by_ids(&ids, Some(true)).await?;
        let _session = self.current(revision)?;
        let mut by_id: HashMap<_, _> = songs.into_iter().map(|t| (t.video_id.clone(), t)).collect();
        Ok(rows.iter().filter_map(|row| {
            let mut t = by_id.remove(&row.id)?;
            t.added = row.added;
            Some(t)
        }).collect())
    }

    pub async fn liked(&self) -> CoreResult<Value> {
        let (_, revision) = self.snapshot()?;
        let ids = self.load_liked_ids().await?;
        let total = ids.len();
        let end = total.min(LIKED_PAGE_SIZE);
        let items = self.liked_tracks(&ids[..end], revision).await?;
        let next = (end < total).then(|| end.to_string());
        Ok(json!({
            "items": items,
            "total": total,
            "next": next,
            "hasMore": end < total,
        }))
    }

    pub async fn liked_slice(&self, offset: usize, limit: usize) -> CoreResult<Value> {
        let (_, revision) = self.snapshot()?;
        let ids = {
            let cached = self.liked_ids.lock().unwrap().clone();
            if cached.is_empty() {
                self.load_liked_ids().await?
            } else {
                cached
            }
        };
        let total = ids.len();
        let take = limit.clamp(1, LIKED_PAGE_SIZE);
        if offset >= total {
            return Ok(json!({
                "items": Vec::<Track>::new(),
                "offset": offset,
                "total": total,
                "next": Value::Null,
                "hasMore": false,
            }));
        }
        let end = offset.saturating_add(take).min(total);
        let items = self.liked_tracks(&ids[offset..end], revision).await?;
        let next = (end < total).then(|| end.to_string());
        Ok(json!({
            "items": items,
            "offset": offset,
            "total": total,
            "next": next,
            "hasMore": end < total,
        }))
    }

    pub async fn liked_albums(&self) -> CoreResult<Vec<Album>> {
        let l = self.need()?;
        let path = format!("/users/{}/likes/albums", urlencoding::encode(&l.uid));
        let res = self.get(&path, &[]).await?;
        let raw = res
            .as_array()
            .or_else(|| res["albums"].as_array())
            .cloned()
            .unwrap_or_default();
        let ids: Vec<String> = raw
            .iter()
            .map(|x| {
                let direct = str_val(&x["id"]);
                if !direct.is_empty() {
                    direct
                } else {
                    str_val(&x["album"]["id"])
                }
            })
            .filter(|id| !id.is_empty())
            .collect();
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let mut out = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(BATCH_SIZE) {
            let joined = chunk.join(",");
            let fetched = match self
                .post_form("/albums", &[("album-ids", joined.clone())], API_TIMEOUT)
                .await
            {
                Ok(v) => v,
                Err(CoreError::Auth(m)) => return Err(CoreError::Auth(m)),
                Err(_) => self.get("/albums", &[("album-ids", joined)]).await?,
            };
            if let Some(arr) = fetched.as_array() {
                for a in arr {
                    if let Some(mapped) = map_album(a) {
                        out.push(mapped);
                    }
                }
            }
        }
        Ok(out)
    }

    pub async fn liked_artists(&self) -> CoreResult<Vec<Artist>> {
        let l = self.need()?;
        let path = format!("/users/{}/likes/artists", urlencoding::encode(&l.uid));
        let res = self.get(&path, &[]).await?;
        let arr = res
            .as_array()
            .or_else(|| res["artists"].as_array());
        Ok(arr
            .into_iter()
            .flatten()
            .filter_map(map_artist)
            .collect())
    }

    pub async fn playlists(&self) -> CoreResult<Vec<Playlist>> {
        let l = self.need()?;
        let own_path = format!("/users/{}/playlists/list", urlencoding::encode(&l.uid));
        let liked_path = format!("/users/{}/likes/playlists", urlencoding::encode(&l.uid));
        let (own_res, liked_res) =
            futures_util::future::join(self.get(&own_path, &[]), self.get(&liked_path, &[])).await;

        if let (Err(e1), Err(e2)) = (&own_res, &liked_res) {
            for e in [e1, e2] {
                if let CoreError::Auth(m) = e {
                    return Err(CoreError::Auth(m.clone()));
                }
            }
            return Err(match e1 {
                CoreError::NotFound(m) => CoreError::NotFound(m.clone()),
                CoreError::Validation(m) => CoreError::Validation(m.clone()),
                _ => CoreError::upstream(ERR_UPSTREAM),
            });
        }

        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for res in [own_res, liked_res].into_iter().flatten() {
            if let Some(arr) = res.as_array() {
                for item in arr {
                    if let Some(pl) = map_playlist(item, &l.uid) {
                        if seen.insert(pl.id.clone()) {
                            out.push(pl);
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    pub async fn playlist(&self, playlist_id: &str) -> CoreResult<Vec<Track>> {
        let l = self.need()?;
        let trimmed = playlist_id.trim();
        let (owner, kind) = match trimmed.split_once(':') {
            Some((o, k)) if !o.is_empty() && !k.is_empty() => (o, k),
            _ => (l.uid.as_str(), trimmed),
        };
        if kind.is_empty() {
            return Err(CoreError::validation("Missing playlist ID."));
        }
        let path = format!(
            "/users/{}/playlists/{}",
            urlencoding::encode(owner),
            urlencoding::encode(kind)
        );
        let res = self.get(&path, &[]).await?;
        let liked = self.liked_set.lock().unwrap().clone();
        Ok(res["tracks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| map_track(x, Some(&liked), None))
            .collect())
    }

    pub async fn album(&self, album_id: &str) -> CoreResult<Vec<Track>> {
        let id = clean_album_id(album_id);
        if id.is_empty() {
            return Err(CoreError::validation("Missing album ID."));
        }
        let path = format!("/albums/{}/with-tracks", urlencoding::encode(&id));
        let res = self.get(&path, &[]).await?;
        let liked = self.liked_set.lock().unwrap().clone();
        let mut tracks = Vec::new();
        for volume in res["volumes"].as_array().into_iter().flatten() {
            for item in volume.as_array().into_iter().flatten() {
                if let Some(t) = map_track(item, Some(&liked), None) {
                    tracks.push(t);
                }
            }
        }
        Ok(tracks)
    }

    pub async fn artist(&self, artist_id: &str) -> CoreResult<Vec<Track>> {
        let id = clean_artist_id(artist_id);
        if id.is_empty() {
            return Err(CoreError::validation("Missing artist ID."));
        }
        let liked = self.liked_set.lock().unwrap().clone();
        let mut seen = HashSet::new();
        let mut tracks = Vec::new();

        let brief_path = format!("/artists/{}/brief-info", urlencoding::encode(&id));
        if let Ok(brief) = self.get(&brief_path, &[]).await {
            for item in brief["popularTracks"].as_array().into_iter().flatten() {
                if let Some(t) = map_track(item, Some(&liked), None) {
                    if seen.insert(t.video_id.clone()) {
                        tracks.push(t);
                    }
                }
            }
        }

        let tracks_path = format!("/artists/{}/tracks", urlencoding::encode(&id));
        for page in 0..MAX_ARTIST_PAGES {
            let res = match self
                .get(
                    &tracks_path,
                    &[("page", page.to_string()), ("page-size", "100".to_owned())],
                )
                .await
            {
                Ok(v) => v,
                Err(CoreError::Auth(m)) => return Err(CoreError::Auth(m)),
                Err(e) if tracks.is_empty() && page == 0 => return Err(e),
                Err(_) => break,
            };
            let list = res["tracks"].as_array();
            let count = list.map_or(0, Vec::len);
            if count == 0 {
                break;
            }
            for item in list.into_iter().flatten() {
                if let Some(t) = map_track(item, Some(&liked), None) {
                    if seen.insert(t.video_id.clone()) {
                        tracks.push(t);
                    }
                }
            }
            let total = res["pager"]["total"].as_u64().unwrap_or(0) as usize;
            if count < 100 || (total > 0 && (page + 1) * 100 >= total) {
                break;
            }
        }
        Ok(tracks)
    }

    pub async fn wave(&self, queue_last_id: Option<&str>) -> CoreResult<Value> {
        let (l, revision) = self.snapshot()?;
        let mut query = vec![("settings2", "true".to_owned())];
        if let Some(last) = queue_last_id.map(clean_track_id).filter(|s| !s.is_empty()) {
            query.push(("queue", last));
        }
        let res = self
            .api_request(&l.token, "/rotor/station/user:onyourwave/tracks", &query, None, None, API_TIMEOUT)
            .await?;
        let _session = self.current(revision)?;
        if let Some(batch) = res["batchId"].as_str().filter(|s| !s.is_empty()) {
            *self.wave_batch_id.lock().unwrap() = Some(batch.to_owned());
        }
        let liked = self.liked_set.lock().unwrap().clone();
        let items: Vec<Track> = res["sequence"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| map_track(x, Some(&liked), None))
            .collect();
        let next = items.last().map(|t| t.video_id.clone());
        let has_more = next.is_some();
        Ok(json!({
            "items": items,
            "next": next,
            "hasMore": has_more,
        }))
    }

    pub async fn wave_feedback(
        &self,
        feedback_type: &str,
        track_id: Option<&str>,
        total_played_sec: Option<f64>,
    ) -> CoreResult<bool> {
        let kind = feedback_type.trim();
        if kind.is_empty() {
            return Ok(false);
        }
        let batch = self.wave_batch_id.lock().unwrap().clone();
        let mut query = Vec::new();
        if let Some(b) = batch {
            query.push(("batch-id", b));
        }
        let mut body = json!({
            "type": kind,
            "timestamp": iso_now(),
            "from": "desktop-home-rup_main-radio-default",
        });
        if let Some(id) = track_id.map(clean_track_id).filter(|s| !s.is_empty()) {
            body["trackId"] = json!(id);
        }
        if let Some(sec) = total_played_sec {
            body["totalPlayedSeconds"] = json!(sec.max(0.0));
        }
        self.post_json(
            "/rotor/station/user:onyourwave/feedback",
            &query,
            &body,
            FIRE_TIMEOUT,
        )
        .await?;
        Ok(true)
    }

    pub fn get_wave_settings(&self) -> WaveSettings {
        self.wave_settings.lock().unwrap().clone()
    }

    pub async fn set_wave_settings(&self, settings: WaveSettings) -> CoreResult<WaveSettings> {
        let (l, revision) = self.snapshot()?;
        let clean = settings.sanitized();
        let body = json!({
            "moodEnergy": if clean.mood_energy.is_empty() { "all" } else { clean.mood_energy.as_str() },
            "diversity": if clean.diversity.is_empty() { "default" } else { clean.diversity.as_str() },
            "language": if clean.language.is_empty() { "any" } else { clean.language.as_str() },
        });
        self.api_request(
            &l.token,
            "/rotor/station/user:onyourwave/settings2",
            &[],
            Some(&body),
            None,
            API_TIMEOUT,
        )
        .await?;
        let _session = self.current(revision)?;
        if let Ok(bytes) = serde_json::to_vec_pretty(&clean) {
            let _ = write_private_file(&self.wave_path, &bytes);
        }
        *self.wave_settings.lock().unwrap() = clean.clone();
        *self.wave_batch_id.lock().unwrap() = None;
        Ok(clean)
    }

    pub async fn home(&self) -> CoreResult<Vec<Shelf>> {
        let (wave_res, pl_res) = futures_util::future::join(self.wave(None), self.playlists()).await;
        if let (Err(e), Err(_)) = (&wave_res, &pl_res) {
            return Err(match e {
                CoreError::Auth(m) => CoreError::Auth(m.clone()),
                _ => CoreError::upstream(ERR_UPSTREAM),
            });
        }
        let mut shelves = Vec::new();
        if let Ok(wave) = wave_res {
            let items = wave["items"].as_array().cloned().unwrap_or_default();
            if !items.is_empty() {
                shelves.push(Shelf {
                    title: "My Wave · Recommended for you".into(),
                    items,
                    more: None,
                });
            }
        }
        if let Ok(playlists) = pl_res {
            let items: Vec<Value> = playlists.into_iter().map(|p| json!(p)).collect();
            if !items.is_empty() {
                shelves.push(Shelf {
                    title: "Your and saved playlists".into(),
                    items,
                    more: None,
                });
            }
        }
        Ok(shelves)
    }

    pub async fn lyrics(&self, track_id: &str) -> CoreResult<Option<LyricsResult>> {
        let id = clean_track_id(track_id);
        if !is_digits(&id) {
            return Ok(None);
        }
        let ts = unix_secs();
        let sig = hmac_sha256(LYRICS_SIGN_KEY.as_bytes(), format!("{id}{ts}").as_bytes());
        let sign_b64 = base64::engine::general_purpose::STANDARD.encode(sig);
        let lrc_path = format!("/tracks/{id}/lyrics");
        if let Ok(res) = self
            .get(
                &lrc_path,
                &[
                    ("format", "LRC".to_owned()),
                    ("timeStamp", ts.to_string()),
                    ("sign", sign_b64),
                ],
            )
            .await
        {
            if let Some(dl_url) = res["downloadUrl"]
                .as_str()
                .filter(|s| may_have_token(s, &self.api_base))
            {
                if let Ok(resp) = self
                    .client
                    .get(dl_url)
                    .timeout(API_TIMEOUT)
                    .header("User-Agent", CLIENT_HEADER)
                    .send()
                    .await
                {
                    if resp.status().is_success() {
                        if let Ok(bytes) = read_bounded(resp, MAX_TEXT_BYTES).await {
                            let text = String::from_utf8_lossy(&bytes).trim().to_owned();
                            if !text.is_empty() {
                                let synced = has_lrc_timestamps(&text);
                                return Ok(Some(LyricsResult {
                                    source: "yandex".into(),
                                    track_name: String::new(),
                                    artist_name: String::new(),
                                    instrumental: false,
                                    plain_lyrics: if synced { String::new() } else { text.clone() },
                                    synced_lyrics: if synced { text } else { String::new() },
                                }));
                            }
                        }
                    }
                }
            }
        }

        let supp_path = format!("/tracks/{id}/supplement");
        match self.get(&supp_path, &[]).await {
            Ok(res) => {
                let text = res["lyrics"]["fullLyrics"]
                    .as_str()
                    .map(str::trim)
                    .unwrap_or("");
                if text.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(LyricsResult {
                        source: "yandex".into(),
                        track_name: String::new(),
                        artist_name: String::new(),
                        instrumental: false,
                        plain_lyrics: text.to_owned(),
                        synced_lyrics: String::new(),
                    }))
                }
            }
            Err(CoreError::Auth(m)) => Err(CoreError::Auth(m)),
            Err(_) => Ok(None),
        }
    }

    pub async fn is_liked(&self, track_id: &str) -> CoreResult<bool> {
        let id = clean_track_id(track_id);
        if id.is_empty() {
            return Ok(false);
        }
        let loaded = self.liked_loaded.load(Ordering::SeqCst);
        let liked = self.liked_set.lock().unwrap().contains(&id);
        if liked || loaded {
            return Ok(liked);
        }
        // A local like can fill part of the cache before the account's list is loaded.
        self.load_liked_ids().await?;
        Ok(self.liked_set.lock().unwrap().contains(&id))
    }

    pub async fn like(&self, track_ids: &[String]) -> CoreResult<bool> {
        let (l, revision) = self.snapshot()?;
        let clean: Vec<String> = track_ids
            .iter()
            .map(|s| clean_track_id(s))
            .filter(|s| is_digits(s))
            .collect();
        if clean.is_empty() {
            return Err(CoreError::validation("Missing track ID."));
        }
        let path = format!(
            "/users/{}/likes/tracks/add-multiple",
            urlencoding::encode(&l.uid)
        );
        self.api_request(&l.token, &path, &[], None, Some(&[("track-ids", clean.join(","))]), API_TIMEOUT)
            .await?;
        let _session = self.current(revision)?;
        let mut set = self.liked_set.lock().unwrap();
        let mut ids = self.liked_ids.lock().unwrap();
        for id in clean {
            if set.insert(id.clone()) {
                ids.insert(0, LikedTrack { id, added: None });
            }
        }
        Ok(true)
    }

    pub async fn unlike(&self, track_ids: &[String]) -> CoreResult<bool> {
        let (l, revision) = self.snapshot()?;
        let clean: Vec<String> = track_ids
            .iter()
            .map(|s| clean_track_id(s))
            .filter(|s| is_digits(s))
            .collect();
        if clean.is_empty() {
            return Err(CoreError::validation("Missing track ID."));
        }
        let path = format!("/users/{}/likes/tracks/remove", urlencoding::encode(&l.uid));
        self.api_request(&l.token, &path, &[], None, Some(&[("track-ids", clean.join(","))]), API_TIMEOUT)
            .await?;
        let _session = self.current(revision)?;
        let mut set = self.liked_set.lock().unwrap();
        let mut ids = self.liked_ids.lock().unwrap();
        for id in &clean {
            set.remove(id);
        }
        ids.retain(|row| !clean.contains(&row.id));
        Ok(true)
    }

    fn cached_stream(&self, id: &str) -> Option<(String, Option<u32>)> {
        let cache = self.stream_cache.lock().unwrap();
        let entry = cache.get(id)?;
        (entry.at.elapsed() < STREAM_TTL).then(|| (entry.url.clone(), entry.kbps))
    }

    fn remember_stream(&self, id: String, url: String, kbps: Option<u32>) {
        let mut cache = self.stream_cache.lock().unwrap();
        if cache.len() >= STREAM_CACHE_CAP {
            cache.retain(|_, v| v.at.elapsed() < STREAM_TTL);
            if cache.len() >= STREAM_CACHE_CAP {
                cache.clear();
            }
        }
        cache.insert(
            id,
            StreamCacheEntry {
                url,
                kbps,
                at: Instant::now(),
            },
        );
    }

    pub async fn stream(&self, track_id: &str) -> CoreResult<StreamInfo> {
        let (l, revision) = self.snapshot()?;
        let id = clean_track_id(track_id);
        if id.is_empty() {
            return Err(CoreError::validation("Missing track ID."));
        }
        let cached = {
            let _session = self.current(revision)?;
            self.cached_stream(&id)
        };
        if let Some((url, kbps)) = cached {
            return Ok(StreamInfo {
                url,
                hls: false,
                kbps,
                mime: None,
                track: Track::new(id, String::new()),
            });
        }

        // Primary: HMAC-SHA256 signed /get-file-info (matches Electron's getDirectStreamUrl).
        let ts = unix_secs();
        let quality = "normal";
        let codecs = "mp3,aac";
        let transport = "raw";
        let sign_raw = format!("{ts}{id}{quality}{codecs}{transport}");
        let sig = hmac_sha256(SIGN_SALT.as_bytes(), sign_raw.as_bytes());
        let sign_b64 = base64::engine::general_purpose::STANDARD.encode(sig);

        let file_info = self
            .api_request(
                &l.token,
                "/get-file-info",
                &[
                    ("ts", ts.to_string()),
                    ("trackId", id.clone()),
                    ("quality", quality.to_owned()),
                    ("codecs", codecs.to_owned()),
                    ("transport", transport.to_owned()),
                    ("sign", sign_b64),
                ],
                None,
                None,
                API_TIMEOUT,
            )
            .await;

        if let Err(CoreError::Auth(m)) = file_info {
            return Err(CoreError::Auth(m));
        }

        if let Ok(info) = file_info {
            let direct = info["downloadInfo"]["url"]
                .as_str()
                .or_else(|| info["url"].as_str())
                .filter(|s| may_have_token(s, &self.api_base));
            if let Some(url) = direct {
                let kbps = info["downloadInfo"]["bitrate"]
                    .as_u64()
                    .or_else(|| info["downloadInfo"]["bitrateInKbps"].as_u64())
                    .or_else(|| info["bitrate"].as_u64())
                    .map(|n| n as u32);
                let _session = self.current(revision)?;
                self.remember_stream(id.clone(), url.to_owned(), kbps);
                return Ok(StreamInfo {
                    url: url.to_owned(),
                    hls: false,
                    kbps,
                    mime: None,
                    track: Track::new(id, String::new()),
                });
            }
        }

        // Fallback: /tracks/{id}/download-info + MD5-signed CDN URL (JSON or XML).
        let dl_path = format!("/tracks/{}/download-info", urlencoding::encode(&id));
        let infos = self.api_request(&l.token, &dl_path, &[], None, None, API_TIMEOUT).await?;
        let mut list = infos.as_array().cloned().unwrap_or_default();
        list.sort_by_key(|item| {
            let codec = item["codec"].as_str().unwrap_or("");
            let mp3_bonus: i64 = if codec.eq_ignore_ascii_case("mp3") {
                1000
            } else {
                0
            };
            let bitrate = item["bitrateInKbps"].as_i64().unwrap_or(0);
            std::cmp::Reverse(mp3_bonus + bitrate)
        });

        for item in list {
            let Some(raw_url) = item["downloadInfoUrl"]
                .as_str()
                .filter(|s| may_have_token(s, &self.api_base))
            else {
                continue;
            };
            let req_url = if raw_url.contains("format=json") {
                raw_url.to_owned()
            } else if raw_url.contains('?') {
                format!("{raw_url}&format=json")
            } else {
                format!("{raw_url}?format=json")
            };
            let mut ask = self
                .client
                .get(&req_url)
                .timeout(API_TIMEOUT)
                .header("User-Agent", USER_AGENT);
            if may_have_token(&req_url, &self.api_base) {
                ask = ask.header("Authorization", format!("OAuth {}", l.token));
            }
            let Ok(resp) = ask.send().await else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let Ok(bytes) = read_bounded(resp, MAX_TEXT_BYTES).await else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            let parsed = if let Ok(v) = serde_json::from_str::<Value>(&text) {
                let host = str_val(&v["host"]);
                let path = str_val(&v["path"]);
                let ts_s = str_val(&v["ts"]);
                let s = str_val(&v["s"]);
                if !host.is_empty() && !path.is_empty() && !ts_s.is_empty() && !s.is_empty() {
                    Some((host, path, ts_s, s))
                } else {
                    None
                }
            } else {
                match (
                    xml_tag(&text, "host"),
                    xml_tag(&text, "path"),
                    xml_tag(&text, "ts"),
                    xml_tag(&text, "s"),
                ) {
                    (Some(h), Some(p), Some(t), Some(s)) => Some((h, p, t, s)),
                    _ => None,
                }
            };
            let Some((host, path, ts_s, s)) = parsed else {
                continue;
            };
            if host.contains(['/', '\\', '?', '#', '@'])
                || host.chars().any(char::is_whitespace)
                || ts_s.contains(['/', '\\', '?', '#'])
                || ts_s.chars().any(char::is_whitespace)
            {
                continue;
            }
            let normalized_path = if path.starts_with('/') {
                path
            } else {
                format!("/{path}")
            };
            let hash_input = format!("{SIGN_SALT}{}{s}", &normalized_path[1..]);
            let md5 = md5_hex(&hash_input);
            let codec = item["codec"].as_str().unwrap_or("mp3");
            let prefix = if codec.eq_ignore_ascii_case("aac") {
                "get-aac"
            } else {
                "get-mp3"
            };
            let url = format!("https://{host}/{prefix}/{md5}/{ts_s}{normalized_path}");
            if !may_have_token(&url, &self.api_base) {
                continue;
            }
            let kbps = item["bitrateInKbps"].as_u64().map(|n| n as u32);
            let _session = self.current(revision)?;
            self.remember_stream(id.clone(), url.clone(), kbps);
            return Ok(StreamInfo {
                url,
                hls: false,
                kbps,
                mime: None,
                track: Track::new(id, String::new()),
            });
        }

        Err(CoreError::not_found(
            "This song cannot be played right now on Yandex Music.",
        ))
    }

    pub async fn scrobble(
        &self,
        track_id: &str,
        finished: bool,
        played_sec_or_ms: f64,
    ) -> CoreResult<bool> {
        let l = self.need()?;
        let id = clean_track_id(track_id);
        if id.is_empty() {
            return Ok(false);
        }
        // `similar.rs` passes duration in milliseconds; accept seconds or ms.
        let secs = if played_sec_or_ms > 10_000.0 {
            played_sec_or_ms / 1000.0
        } else {
            played_sec_or_ms
        }
        .max(0.0);
        let played = if finished { secs } else { 0.0 };
        let form = [
            ("track-id", id),
            ("from", "desktop-win-default".to_owned()),
            ("play-id", uuid::Uuid::new_v4().to_string()),
            ("uid", l.uid),
            ("timestamp", iso_now()),
            ("total-played-seconds", format!("{played:.1}")),
            ("end-position-seconds", format!("{played:.1}")),
        ];
        self.post_form("/play-audio", &form, FIRE_TIMEOUT).await?;
        Ok(true)
    }

    pub async fn resolve_link(&self, spec: &str) -> CoreResult<Value> {
        let (kind, id) = spec
            .split_once(':')
            .ok_or_else(|| CoreError::validation("Unsupported Yandex Music link."))?;
        match kind {
            "track" => {
                let songs = self.fetch_tracks_by_ids(&[clean_track_id(id)], None).await?;
                Ok(json!({ "title": "", "sub": "", "songs": songs }))
            }
            "album" => {
                let songs = self.album(id).await?;
                let title = songs
                    .first()
                    .map(|t| t.album.clone())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Album".into());
                Ok(json!({ "title": title, "sub": "Yandex Music", "songs": songs }))
            }
            "artist" => {
                let songs = self.artist(id).await?;
                let title = songs
                    .first()
                    .and_then(|t| t.artists.first().cloned())
                    .unwrap_or_else(|| "Artist".into());
                Ok(json!({ "title": title, "sub": "Yandex Music", "songs": songs }))
            }
            "playlist" => {
                let songs = self.playlist(id).await?;
                Ok(json!({ "title": "Playlist", "sub": "Yandex Music", "songs": songs }))
            }
            _ => Err(CoreError::validation("Unsupported Yandex Music link.")),
        }
    }

    pub async fn dispatch(&self, op: &str, args: Vec<Value>) -> CoreResult<Value> {
        let arg_str = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or("");
        match op {
            "signedIn" => Ok(json!(self.signed_in())),
            "account" => Ok(serde_json::to_value(self.account().await?)?),
            "setToken" => Ok(serde_json::to_value(self.set_token(arg_str(0)).await?)?),
            "logout" => Ok(json!(self.logout())),
            "findPage" => {
                let filter = args.get(1).and_then(Value::as_str).unwrap_or("all");
                let cursor = args
                    .get(2)
                    .and_then(|v| v.as_str().map(String::from).or_else(|| v.as_u64().map(|n| n.to_string())));
                Ok(serde_json::to_value(
                    self.find_page(arg_str(0), filter, cursor.as_deref()).await?,
                )?)
            }
            "home" => Ok(serde_json::to_value(self.home().await?)?),
            "liked" => {
                if let Some(off) = args.first().and_then(|v| {
                    v.as_u64()
                        .map(|n| n as usize)
                        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                }) {
                    self.liked_slice(off, LIKED_PAGE_SIZE).await
                } else {
                    self.liked().await
                }
            }
            "likedSlice" => {
                let offset = args
                    .first()
                    .and_then(|v| {
                        v.as_u64()
                            .map(|n| n as usize)
                            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                    })
                    .unwrap_or(0);
                let limit = args
                    .get(1)
                    .and_then(Value::as_u64)
                    .map(|n| n as usize)
                    .unwrap_or(LIKED_PAGE_SIZE);
                self.liked_slice(offset, limit).await
            }
            "likedAlbums" => Ok(serde_json::to_value(self.liked_albums().await?)?),
            "likedArtists" => Ok(serde_json::to_value(self.liked_artists().await?)?),
            "playlists" => Ok(serde_json::to_value(self.playlists().await?)?),
            "playlist" => Ok(serde_json::to_value(self.playlist(arg_str(0)).await?)?),
            "album" => Ok(serde_json::to_value(self.album(arg_str(0)).await?)?),
            "artist" => Ok(serde_json::to_value(self.artist(arg_str(0)).await?)?),
            "wave" => {
                let last = args
                    .first()
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty());
                self.wave(last).await
            }
            "waveFeedback" => {
                let track = args
                    .get(1)
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty());
                let sec = args.get(2).and_then(Value::as_f64);
                Ok(json!(self.wave_feedback(arg_str(0), track, sec).await?))
            }
            "getWaveSettings" => Ok(serde_json::to_value(self.get_wave_settings())?),
            "setWaveSettings" => {
                let parsed: WaveSettings = args
                    .first()
                    .cloned()
                    .and_then(|v| serde_json::from_value(v).ok())
                    .unwrap_or_default();
                Ok(serde_json::to_value(self.set_wave_settings(parsed).await?)?)
            }
            "lyrics" => Ok(serde_json::to_value(self.lyrics(arg_str(0)).await?)?),
            "isLiked" => Ok(json!(self.is_liked(arg_str(0)).await?)),
            "like" | "unlike" => {
                let ids: Vec<String> = match args.first() {
                    Some(Value::Array(arr)) => arr
                        .iter()
                        .map(str_val)
                        .filter(|s| !s.is_empty())
                        .collect(),
                    Some(v) => {
                        let s = str_val(v);
                        if s.is_empty() { vec![] } else { vec![s] }
                    }
                    None => vec![],
                };
                if op == "like" {
                    Ok(json!(self.like(&ids).await?))
                } else {
                    Ok(json!(self.unlike(&ids).await?))
                }
            }
            "stream" => Ok(serde_json::to_value(self.stream(arg_str(0)).await?)?),
            "scrobble" => {
                let finished = args.get(1).and_then(Value::as_bool).unwrap_or(false);
                let played = args.get(2).and_then(Value::as_f64).unwrap_or(0.0);
                Ok(json!(self.scrobble(arg_str(0), finished, played).await?))
            }
            "link" => self.resolve_link(arg_str(0)).await,
            _ => Err(CoreError::validation(format!(
                "Unsupported Yandex Music action: {op}"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_sha256_matches_rfc4231_vectors() {
        // RFC 4231 Test Case 2: key = "Jefe", data = "what do ya want for nothing?"
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            hex::encode(mac),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // Key longer than 64-byte block size (RFC 4231 Test Case 6).
        let long_key = vec![0xaau8; 131];
        let mac6 = hmac_sha256(
            &long_key,
            b"Test Using Larger Than Block-Size Key - Hash Key First",
        );
        assert_eq!(
            hex::encode(mac6),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn token_extraction_handles_urls_headers_and_raw_tokens() {
        assert_eq!(
            extract_token(
                "https://music.yandex.ru/#access_token=y0_AgAAAAAB12345&token_type=bearer&expires_in=31536000" // not a secret
            )
            .as_deref(),
            Some("y0_AgAAAAAB12345")
        );
        assert_eq!(
            extract_token("https://oauth.yandex.ru/verification_code?access_token=y0_QueryTok123&foo=1")
                .as_deref(),
            Some("y0_QueryTok123")
        );
        assert_eq!(
            extract_token("OAuth y0_HeaderToken99").as_deref(),
            Some("y0_HeaderToken99")
        );
        assert_eq!(
            extract_token("  y0_PlainToken99  ").as_deref(),
            Some("y0_PlainToken99")
        );
        assert_eq!(extract_token(""), None);
        assert_eq!(extract_token("short"), None);
        assert_eq!(extract_token("bad token with spaces"), None);
    }

    #[test]
    fn a_pasted_text_that_is_no_token_is_only_refused() {
        // (the sixth byte is in the middle of a letter)
        assert_eq!(extract_token("aтокен-не-токен"), None);
        assert_eq!(extract_token("é"), None);
    }

    #[test]
    fn the_sign_in_only_goes_to_yandex() {
        let ok = |a: &str| may_have_token(a, DEFAULT_API_BASE);
        assert!(ok("https://api.music.yandex.net/x"));
        assert!(ok("https://storage.mds.yandex.net/file-download-info/1"));
        assert!(!ok("http://storage.mds.yandex.net/x"));
        assert!(!ok("https://notyandex.net/x"));
        assert!(!ok("https://yandex.net.example.org/x"));
        assert!(!ok("https://user:pass@storage.mds.yandex.net/x"));
        assert!(!ok("https://storage.mds.yandex.net:8443/x"));
        assert!(!ok("nothing"));
        assert!(may_have_token("http://127.0.0.1:9/x", "http://127.0.0.1:9"));
        assert!(!may_have_token("http://127.0.0.1:10/x", "http://127.0.0.1:9"));
    }

    #[test]
    fn helpers_parse_xml_lrc_and_covers() {
        let xml = "<download-info><host>s1.yandex.net</host><path>/a/b.mp3</path><ts>123</ts><s>abc</s></download-info>";
        assert_eq!(xml_tag(xml, "host").as_deref(), Some("s1.yandex.net"));
        assert_eq!(xml_tag(xml, "path").as_deref(), Some("/a/b.mp3"));
        assert_eq!(xml_tag(xml, "missing"), None);

        assert!(has_lrc_timestamps("[00:12.34] Hello\n[01:02] World"));
        assert!(!has_lrc_timestamps("Just plain lyrics\nWithout timestamps"));

        assert_eq!(
            cover_url("avatars.yandex.net/get-music-content/1/%%", "600x600"),
            "https://avatars.yandex.net/get-music-content/1/600x600"
        );
        assert_eq!(
            cover_url("http://127.0.0.1:9999/img/%%", "200x200"),
            "http://127.0.0.1:9999/img/200x200"
        );
    }
}
