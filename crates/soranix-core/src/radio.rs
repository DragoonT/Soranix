use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use regex::Regex;
use reqwest::header::{ACCEPT, CONTENT_TYPE, USER_AGENT};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use unicode_normalization::UnicodeNormalization;
use url::Url;

use crate::error::{CoreError, CoreResult};
use crate::http_server::StreamProxyRegistry;
use crate::models::{Account, NowPlayingInfo, PageResult, Shelf, ShelfMore, StreamInfo, Track};
use crate::storage::write_private_file;

const FALLBACK_SERVERS: &[&str] = &[
    "https://de1.api.radio-browser.info",
    "https://at1.api.radio-browser.info",
    "https://nl1.api.radio-browser.info",
];
const PAGE_SIZE: usize = 40;
const HOME_PAGE_SIZE: usize = 60;

const SHELVES: &[(&str, &str, Option<&str>)] = &[
    ("topvote", "Top Voted", None),
    ("topclick", "Most Played", None),
    ("lastclick", "Recently Played", None),
    ("lofi", "Lo-Fi & Chill", Some("lofi")),
    ("jazz", "Jazz", Some("jazz")),
    ("rock", "Rock", Some("rock")),
    ("pop", "Pop", Some("pop")),
    ("news", "News & Talk", Some("news")),
];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct RadioStore {
    favorites: Vec<Track>,
}

#[derive(Clone)]
struct CachedStation {
    raw: Value,
    track: Track,
}

#[derive(Clone)]
pub struct StreamEntry {
    pub url: String,
    pub hls: bool,
    pub name: String,
}

pub fn song_on_air(raw: &str, station_name: &str) -> Option<NowPlayingInfo> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let clean = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(|c| c.to_lowercase())
            .collect()
    };
    let c_raw = clean(trimmed);
    if c_raw.is_empty() {
        return None;
    }
    let c_st = clean(station_name);
    if !c_st.is_empty() && (c_raw.contains(&c_st) || c_st.contains(&c_raw)) {
        return None;
    }
    let ad_prefix = Regex::new(r"(?i)^(advert|commercial|spot)\b").unwrap();
    let ad_break = Regex::new(r"(?i)ad[ _-]?break").unwrap();
    if ad_prefix.is_match(trimmed) || ad_break.is_match(trimmed) {
        return None;
    }
    let split_re = Regex::new(r"^(.+?)\s+[-–—]\s+(.+)$").unwrap();
    if let Some(caps) = split_re.captures(trimmed) {
        Some(NowPlayingInfo {
            kind: None,
            artist: caps[1].trim().to_string(),
            title: caps[2].trim().to_string(),
            img: None,
        })
    } else {
        Some(NowPlayingInfo {
            kind: None,
            artist: String::new(),
            title: trimmed.to_string(),
            img: None,
        })
    }
}

fn is_public_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (o[0] == 100 && (o[1] & 0xc0) == 64)
        || o[0] == 0
        || o[0] >= 240)
}

fn is_public_ipv6(ip: std::net::Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_ipv4(v4);
    }
    let segs = ip.segments();
    if segs[..6] == [0; 6] {
        return false;
    }
    let seg0 = segs[0];
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg0 & 0xfe00) == 0xfc00
        || (seg0 & 0xffc0) == 0xfe80
        || (seg0 & 0xffc0) == 0xfec0)
}

pub(crate) fn is_public_url(uri: &url::Url) -> bool {
    if !matches!(uri.scheme(), "http" | "https")
        || !uri.username().is_empty()
        || uri.password().is_some()
    {
        return false;
    }
    match uri.host() {
        Some(url::Host::Ipv4(ip)) => is_public_ipv4(ip),
        Some(url::Host::Ipv6(ip)) => is_public_ipv6(ip),
        Some(url::Host::Domain(host)) => {
            let host = host.trim_end_matches('.');
            if host.is_empty() || host.starts_with('.') {
                return false;
            }
            if let Ok(ip) = host.parse::<std::net::IpAddr>() {
                return match ip {
                    std::net::IpAddr::V4(v4) => is_public_ipv4(v4),
                    std::net::IpAddr::V6(v6) => is_public_ipv6(v6),
                };
            }
            let lower = host.to_ascii_lowercase();
            !(lower == "localhost"
                || lower.ends_with(".localhost")
                || lower.ends_with(".local")
                || lower.ends_with(".internal")
                || lower.ends_with(".home.arpa"))
        }
        None => false,
    }
}

fn is_public_radio_url(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|u| is_public_url(&u))
}

/// An explicit station address may be local, but cannot carry HTTP credentials.
pub fn stream_address(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
        .then_some(url)
}

fn playlist_kind(url: &Url) -> Option<&'static str> {
    let (_, ext) = url.path().rsplit_once('.')?;
    ["pls", "m3u", "m3u8"]
        .into_iter()
        .find(|kind| ext.eq_ignore_ascii_case(kind))
}

fn playlist_stream(
    base: &Url, text: &str, kind: &str, allow: impl Fn(&Url) -> bool,
) -> Option<(Url, bool)> {
    let text = text.trim_start_matches('\u{feff}');
    if kind != "pls" && text.lines().any(|line| line.trim_start().starts_with("#EXT-X-")) {
        return Some((base.clone(), true));
    }
    let (_, url) = text.lines()
        .map(str::trim)
        .filter_map(|line| {
            if kind == "pls" {
                let (key, value) = line.split_once('=')?;
                let key = key.trim().to_ascii_lowercase();
                let n = key.strip_prefix("file")?.parse::<u32>().ok()?;
                Some((n, value.trim()))
            } else {
                (!line.is_empty() && !line.starts_with('#')).then_some((0, line))
            }
        })
        .filter_map(|(n, address)| {
            let url = base.join(address).ok()?;
            let url = stream_address(url.as_str())?;
            (allow(&url) && !matches!(playlist_kind(&url), Some("pls" | "m3u"))).then_some((n, url))
        })
        .min_by_key(|(n, _)| *n)?;
    let hls = playlist_kind(&url) == Some("m3u8");
    Some((url, hls))
}

async fn resolve_station_playlist(start: Url, ua: &str, kind: &str) -> Option<(Url, bool)> {
    let client = no_redirect_client();
    let allow = |url: &Url| url.origin() == start.origin() || is_public_url(url);
    let mut url = start.clone();
    for _ in 0..=5 {
        let mut response = client
            .get(url.clone())
            .header(USER_AGENT, ua)
            .timeout(Duration::from_secs(10))
            .send().await.ok()?;
        if response.status().is_redirection() {
            let to = response.headers().get(reqwest::header::LOCATION)?.to_str().ok()?;
            url = url.join(to).ok()?;
            url = stream_address(url.as_str()).filter(&allow)?;
            continue;
        }
        if !response.status().is_success() {
            return None;
        }
        let resolved_kind = playlist_kind(&url);
        let mime = response.headers().get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|mime| mime.split(';').next())
            .unwrap_or_default().trim().to_ascii_lowercase();
        let mime_kind = match mime.as_str() {
            "audio/mpegurl" | "audio/x-mpegurl" => Some("m3u"),
            "audio/scpls" | "audio/x-scpls" => Some("pls"),
            _ => None,
        };
        // A station list can redirect to an endless audio stream. Let the player read it.
        if resolved_kind.is_none() && mime_kind.is_none() && mime.starts_with("audio/") {
            return Some((url, false));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if bytes.len() + chunk.len() > 64 * 1024 {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        return playlist_stream(
            &url, &String::from_utf8_lossy(&bytes), resolved_kind.or(mime_kind).unwrap_or(kind), allow,
        );
    }
    None
}

pub(crate) fn no_redirect_client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            let builder = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(10));
            #[cfg(test)]
            let builder = builder.no_proxy();
            builder.build().unwrap_or_else(|_| reqwest::Client::new())
        })
        .clone()
}

async fn read_icy_title(resp: reqwest::Response) -> Option<String> {
    if !resp.status().is_success() {
        return None;
    }
    let every: usize = resp
        .headers()
        .get("icy-metaint")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse().ok())
        .filter(|&n| n > 0 && n <= 256_000)?;

    let limit = every + 4081;
    let mut stream = resp.bytes_stream();
    let mut buf = Vec::with_capacity((every + 1024).min(limit));
    while let Some(chunk_res) = stream.next().await {
        let Ok(chunk) = chunk_res else {
            break;
        };
        let take = chunk.len().min(limit.saturating_sub(buf.len()));
        buf.extend_from_slice(&chunk[..take]);
        if buf.len() > every {
            let meta_len = (buf[every] as usize) * 16;
            if buf.len() >= every + 1 + meta_len {
                let meta = &buf[every + 1..every + 1 + meta_len];
                let text = String::from_utf8_lossy(meta);
                let re = Regex::new(r"(?s)StreamTitle='(.*?)';").unwrap();
                return re.captures(&text).map(|c| c[1].trim().to_string());
            }
            if buf.len() >= limit {
                break;
            }
        }
    }
    None
}

pub async fn icy_title_fetch(client: &reqwest::Client, url: &str, ua: &str) -> Option<String> {
    let resp = client
        .get(url)
        .header("Icy-MetaData", "1")
        .header(USER_AGENT, ua)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .ok()?;
    read_icy_title(resp).await
}

pub(crate) async fn icy_title_fetch_checked(
    url: &str,
    ua: &str,
    allow: impl Fn(&url::Url) -> bool,
) -> Option<String> {
    let client = no_redirect_client();
    let mut uri = url::Url::parse(url).ok()?;
    for _ in 0..=5 {
        if !allow(&uri) {
            return None;
        }
        let resp = client
            .get(uri.clone())
            .header("Icy-MetaData", "1")
            .header(USER_AGENT, ua)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .ok()?;
        if resp.status().is_redirection() {
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)?
                .to_str()
                .ok()?;
            uri = uri.join(loc).ok()?;
            continue;
        }
        return read_icy_title(resp).await;
    }
    None
}

pub struct RadioClient {
    file_path: PathBuf,
    client: reqwest::Client,
    ua: String,
    api_base: tokio::sync::Mutex<Option<String>>,
    countries: tokio::sync::Mutex<Option<Vec<(String, String)>>>,
    cache: Mutex<HashMap<String, CachedStation>>,
    streams: Mutex<(HashMap<String, StreamEntry>, VecDeque<String>)>,
    now_at: Mutex<(HashMap<String, Instant>, VecDeque<String>)>,
    pub on_stream: Arc<dyn Fn() + Send + Sync>,
    proxy: Option<(Arc<StreamProxyRegistry>, u16)>,
}

impl RadioClient {
    pub fn new(
        user_data: PathBuf,
        client: reqwest::Client,
        version: &str,
        on_stream: Arc<dyn Fn() + Send + Sync>,
        proxy: Option<(Arc<StreamProxyRegistry>, u16)>,
    ) -> Arc<Self> {
        Arc::new(Self {
            file_path: user_data.join("radio.json"),
            client,
            ua: format!("Soranix/{version} (https://github.com/mixooo/Soranix)"),
            api_base: tokio::sync::Mutex::new(None),
            countries: tokio::sync::Mutex::new(None),
            cache: Mutex::new(HashMap::new()),
            streams: Mutex::new((HashMap::new(), VecDeque::new())),
            now_at: Mutex::new((HashMap::new(), VecDeque::new())),
            on_stream,
            proxy,
        })
    }

    fn load_favs(&self) -> Vec<Track> {
        fs::read_to_string(&self.file_path)
            .ok()
            .and_then(|s| serde_json::from_str::<RadioStore>(&s).ok())
            .map(|st| st.favorites)
            .unwrap_or_default()
    }

    fn save_favs(&self, favs: &[Track]) -> CoreResult<()> {
        let store = RadioStore {
            favorites: favs.to_vec(),
        };
        write_private_file(
            &self.file_path,
            serde_json::to_string_pretty(&store)?.as_bytes(),
        )
    }

    fn fav_ids(&self) -> std::collections::HashSet<String> {
        self.load_favs().into_iter().map(|t| t.video_id).collect()
    }

    async fn pick_server(&self) -> String {
        if let Some(b) = self.api_base.lock().await.clone() {
            return b;
        }
        FALLBACK_SERVERS[0].to_string()
    }

    async fn api(&self, path: &str) -> CoreResult<Value> {
        let first = self.pick_server().await;
        let mut candidates = vec![first.clone()];
        for &fb in FALLBACK_SERVERS {
            if fb != first {
                candidates.push(fb.to_string());
            }
        }
        let mut last_err = None;
        for base in candidates {
            let url = format!("{base}{path}");
            match self
                .client
                .get(&url)
                .header(ACCEPT, "application/json")
                .header(USER_AGENT, &self.ua)
                .timeout(Duration::from_secs(15))
                .send()
                .await
            {
                Ok(resp) => {
                    if !resp.status().is_success() {
                        last_err = Some(CoreError::upstream(format!(
                            "Radio Browser answered {}",
                            resp.status().as_u16()
                        )));
                        continue;
                    }
                    match resp.json::<Value>().await {
                        Ok(j) => {
                            *self.api_base.lock().await = Some(base);
                            return Ok(j);
                        }
                        Err(e) => {
                            last_err = Some(CoreError::Http(e));
                        }
                    }
                }
                Err(e) => {
                    last_err = Some(CoreError::Http(e));
                }
            }
        }
        Err(last_err.unwrap_or_else(|| CoreError::upstream("Could not reach Radio Browser")))
    }

    fn map_station(&self, st: &Value, favs: &std::collections::HashSet<String>) -> Option<Track> {
        let id = st.get("stationuuid").and_then(Value::as_str)?.trim();
        if id.is_empty() {
            return None;
        }
        let stream_url = st
            .get("url_resolved")
            .and_then(Value::as_str)
            // Radio Browser leaves this empty for stations it could not check lately.
            .filter(|s| !s.is_empty())
            .or_else(|| st.get("url").and_then(Value::as_str))
            .unwrap_or("");
        if !is_public_radio_url(stream_url) {
            return None;
        }
        let title = st.get("name").and_then(Value::as_str).unwrap_or("").trim();
        let country = st
            .get("country")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| st.get("countrycode").and_then(Value::as_str))
            .unwrap_or("Radio");
        let codec = st.get("codec").and_then(Value::as_str).unwrap_or("").trim();
        let bitrate = st.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
        let first_tag = st
            .get("tags")
            .and_then(Value::as_str)
            .and_then(|t| t.split(',').next())
            .unwrap_or("")
            .trim();
        let mut meta_parts = Vec::new();
        if !codec.is_empty() {
            meta_parts.push(codec.to_string());
        }
        if bitrate > 0 {
            meta_parts.push(format!("{bitrate} kbps"));
        }
        if !first_tag.is_empty() {
            meta_parts.push(first_tag.to_string());
        }
        let album = if meta_parts.is_empty() {
            "Live Radio".to_string()
        } else {
            meta_parts.join(" • ")
        };
        let fav_icon = st
            .get("favicon")
            .and_then(Value::as_str)
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            .unwrap_or("")
            .to_string();
        let homepage = st
            .get("homepage")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| format!("https://www.radio-browser.info/history/{id}"));

        let mut t = Track::new(id, title);
        t.artists = vec![country.to_string()];
        t.album = album;
        t.img = fav_icon.clone();
        t.img_large = fav_icon;
        t.starred = Some(favs.contains(id));
        t.link = Some(homepage);

        self.cache.lock().unwrap().insert(
            id.to_string(),
            CachedStation {
                raw: st.clone(),
                track: t.clone(),
            },
        );
        Some(t)
    }

    async fn country_code(&self, q: &str) -> Option<String> {
        let norm = normalize_country(q);
        if norm.is_empty() {
            return None;
        }
        let alias = match norm.as_str() {
            "uk" | "england" | "britain" => Some("GB"),
            "usa" | "america" => Some("US"),
            "uae" => Some("AE"),
            "holland" => Some("NL"),
            "turkey" => Some("TR"),
            _ => None,
        };
        if let Some(code) = alias {
            return Some(code.to_string());
        }
        if norm.len() == 2 && norm.bytes().all(|b| b.is_ascii_alphabetic()) {
            return Some(norm.to_ascii_uppercase());
        }

        let mut guard = self.countries.lock().await;
        if guard.is_none() {
            if let Ok(val) = self
                .api("/json/countries?order=stationcount&reverse=true")
                .await
            {
                if let Some(arr) = val.as_array() {
                    let mut list = Vec::new();
                    for c in arr {
                        let code = c
                            .get("iso_3166_1")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_ascii_uppercase();
                        let name = c.get("name").and_then(Value::as_str).unwrap_or("");
                        if !code.is_empty() && !name.is_empty() {
                            list.push((code, normalize_country(name)));
                        }
                    }
                    *guard = Some(list);
                }
            }
        }
        let list = guard.as_ref()?;
        if let Some((c, _)) = list.iter().find(|(_, n)| n == &norm) {
            return Some(c.clone());
        }
        if let Some((c, _)) = list.iter().find(|(_, n)| n.starts_with(&norm)) {
            return Some(c.clone());
        }
        list.iter()
            .find(|(_, n)| n.contains(&norm))
            .map(|(c, _)| c.clone())
    }

    pub async fn find_page(
        &self,
        q: &str,
        filter: &str,
        next: Option<&str>,
    ) -> CoreResult<PageResult> {
        let off: usize = next.and_then(|s| s.parse().ok()).unwrap_or(0);
        if filter == "url" || station_uuid(q).is_some_and(|id| id.len() == q.trim().len()) {
            return self.find_by_address(q.trim()).await;
        }
        let (param, val) = match filter {
            "tag" => ("tag", q.trim().to_string()),
            "country" => {
                let Some(code) = self.country_code(q).await else {
                    return Ok(PageResult {
                        items: Vec::new(),
                        next: None,
                    });
                };
                ("countrycode", code)
            }
            _ => ("name", q.trim().to_string()),
        };
        let path = format!(
            "/json/stations/search?{param}={}&order=votes&reverse=true&hidebroken=true&limit={PAGE_SIZE}&offset={off}",
            urlencoding::encode(&val)
        );
        let list = self.api(&path).await?;
        let favs = self.fav_ids();
        let arr = list.as_array().cloned().unwrap_or_default();
        let raw_len = arr.len();
        let items: Vec<Value> = arr
            .iter()
            .filter_map(|st| self.map_station(st, &favs))
            .map(|t| json!(t))
            .collect();
        Ok(PageResult {
            items,
            next: if raw_len >= PAGE_SIZE {
                off.checked_add(PAGE_SIZE).map(|n| n.to_string())
            } else {
                None
            },
        })
    }

    /// A station by its Radio Browser link or id, or by the address of its stream. An address the
    /// directory doesn't know plays as it is.
    async fn find_by_address(&self, q: &str) -> CoreResult<PageResult> {
        let is_web = q.to_ascii_lowercase().starts_with("http");
        let path = match station_uuid(q) {
            Some(id) => format!("/json/stations/byuuid?uuids={}", urlencoding::encode(&id)),
            None if is_web => format!("/json/stations/byurl?url={}", urlencoding::encode(q)),
            None => {
                return Ok(PageResult {
                    items: vec![],
                    next: None,
                })
            }
        };
        let list = self.api(&path).await;
        if station_uuid(q).is_some() {
            list.as_ref()
                .map_err(|e| CoreError::upstream(e.to_string()))?;
        }
        let favs = self.fav_ids();
        let list = list.unwrap_or_default();
        let mut items: Vec<Value> = list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|st| self.map_station(st, &favs))
            .map(|t| json!(t))
            .collect();
        if items.is_empty() && station_uuid(q).is_none() {
            let mut t = address_station(q);
            t.starred = Some(favs.contains(&t.video_id));
            items.push(json!(t))
        }
        Ok(PageResult { items, next: None })
    }

    fn shelf_path(kind: &str, limit: usize, off: usize) -> Option<String> {
        let (_, _, tag) = SHELVES.iter().find(|(id, _, _)| *id == kind)?;
        Some(match tag {
            Some(t) => format!(
                "/json/stations/search?tag={}&order=votes&reverse=true&hidebroken=true&limit={limit}&offset={off}",
                urlencoding::encode(t)
            ),
            None => format!("/json/stations/{kind}?hidebroken=true&limit={limit}&offset={off}"),
        })
    }

    pub async fn home(&self) -> CoreResult<Vec<Shelf>> {
        let paths: Vec<String> = SHELVES
            .iter()
            .map(|(id, _, _)| Self::shelf_path(id, HOME_PAGE_SIZE, 0).unwrap())
            .collect();
        let futs: Vec<_> = paths.iter().map(|p| self.api(p)).collect();
        let results = futures_util::future::join_all(futs).await;
        let favs = self.fav_ids();
        let mut out = Vec::new();
        for (idx, (id, title, _)) in SHELVES.iter().enumerate() {
            if let Ok(val) = &results[idx] {
                if let Some(arr) = val.as_array() {
                    let items: Vec<Value> = arr
                        .iter()
                        .filter_map(|st| self.map_station(st, &favs))
                        .map(|t| json!(t))
                        .collect();
                    if !items.is_empty() {
                        out.push(Shelf {
                            title: (*title).to_string(),
                            items,
                            more: Some(ShelfMore {
                                id: (*id).to_string(),
                                params: None,
                            }),
                        });
                    }
                }
            }
        }
        Ok(out)
    }

    pub async fn shelf_more(&self, id: &str, next: Option<&str>) -> CoreResult<PageResult> {
        let (kind, off) = match next.and_then(|s| s.split_once(':')) {
            Some((k, o)) => (k, o.parse::<usize>().unwrap_or(HOME_PAGE_SIZE)),
            None => (id, HOME_PAGE_SIZE),
        };
        let path = Self::shelf_path(kind, HOME_PAGE_SIZE, off)
            .ok_or_else(|| CoreError::validation("unknown section"))?;
        let val = self.api(&path).await?;
        let favs = self.fav_ids();
        let arr = val.as_array().cloned().unwrap_or_default();
        let raw_len = arr.len();
        let items: Vec<Value> = arr
            .iter()
            .filter_map(|st| self.map_station(st, &favs))
            .map(|t| json!(t))
            .collect();
        Ok(PageResult {
            items,
            next: if raw_len >= HOME_PAGE_SIZE {
                off.checked_add(HOME_PAGE_SIZE)
                    .map(|n| format!("{kind}:{n}"))
            } else {
                None
            },
        })
    }

    async fn fetch_station_by_uuid(&self, id: &str) -> Option<(Value, Track)> {
        if let Some(c) = self.cache.lock().unwrap().get(id).cloned() {
            return Some((c.raw, c.track));
        }
        let val = self
            .api(&format!(
                "/json/stations/byuuid?uuids={}",
                urlencoding::encode(id)
            ))
            .await
            .ok()?;
        let st = val.as_array()?.first()?.clone();
        let favs = self.fav_ids();
        let track = self.map_station(&st, &favs)?;
        Some((st, track))
    }

    pub async fn like(&self, ids: &[String]) -> CoreResult<bool> {
        let mut favs = self.load_favs();
        for id in ids {
            if favs.iter().any(|f| f.video_id == *id) {
                continue;
            }
            if let Some(address) = id.strip_prefix("url:") {
                let mut tr = address_station(address);
                tr.starred = Some(true);
                favs.insert(0, tr);
                continue;
            }
            if let Some((_, mut tr)) = self.fetch_station_by_uuid(id).await {
                tr.starred = Some(true);
                favs.insert(0, tr);
            }
        }
        self.save_favs(&favs)?;
        Ok(true)
    }

    pub fn unlike(&self, ids: &[String]) -> CoreResult<bool> {
        let remove: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
        let mut favs = self.load_favs();
        favs.retain(|f| !remove.contains(f.video_id.as_str()));
        self.save_favs(&favs)?;
        Ok(true)
    }

    pub async fn stream(&self, id: &str) -> CoreResult<StreamInfo> {
        (self.on_stream)();
        if let Some(address) = id.strip_prefix("url:") {
            let missing = || CoreError::not_found("Could not resolve radio stream URL.");
            let url = stream_address(address).ok_or_else(missing)?;
            let (url, hls) = match playlist_kind(&url) {
                // HLS is read by the player. Only resolve station lists that point to a stream.
                Some(kind @ ("pls" | "m3u")) => {
                    resolve_station_playlist(url, &self.ua, kind).await.ok_or_else(missing)?
                }
                kind => (url, kind == Some("m3u8")),
            };
            return Ok(self.opened(id, url.as_str(), hls, self.custom_station(address)));
        }
        let click = self
            .api(&format!("/json/url/{}", urlencoding::encode(id)))
            .await
            .ok();
        let (st, track) = self
            .fetch_station_by_uuid(id)
            .await
            .ok_or_else(|| CoreError::not_found("Could not resolve radio stream URL."))?;
        let click_url = click
            .as_ref()
            .and_then(|c| c.get("url"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let fallback_url = st
            .get("url_resolved")
            .and_then(Value::as_str)
            // Radio Browser leaves this empty for stations it could not check lately.
            .filter(|s| !s.is_empty())
            .or_else(|| st.get("url").and_then(Value::as_str))
            .unwrap_or("");
        let raw_url = if is_public_radio_url(click_url) {
            click_url
        } else if is_public_radio_url(fallback_url) {
            fallback_url
        } else {
            return Err(CoreError::not_found("Could not resolve radio stream URL."));
        };
        let hls = st.get("hls").and_then(Value::as_i64) == Some(1);
        Ok(self.opened(id, raw_url, hls, track))
    }

    /// Notes what plays (for the song on air), and gives the address to play.
    fn opened(&self, id: &str, address: &str, hls: bool, track: Track) -> StreamInfo {
        let hls = hls
            || Regex::new(r"(?i)\.m3u8(\?|$)")
                .unwrap()
                .is_match(address);
        {
            let mut g = self.streams.lock().unwrap();
            if !g.0.contains_key(id) {
                while g.1.len() >= 200 {
                    if let Some(old) = g.1.pop_front() {
                        g.0.remove(&old);
                    }
                }
                g.1.push_back(id.to_string());
            }
            g.0.insert(
                id.to_string(),
                StreamEntry {
                    url: address.to_string(),
                    hls,
                    name: track.title.clone(),
                },
            );
        }
        let url = match &self.proxy {
            Some((reg, port)) if !hls && *port > 0 => reg.proxied_url(*port, address),
            _ => address.to_string(),
        };
        StreamInfo {
            url,
            hls,
            kbps: None,
            mime: None,
            track,
        }
    }

    pub async fn now_playing(&self, id: &str) -> Option<NowPlayingInfo> {
        let entry = self.streams.lock().unwrap().0.get(id).cloned()?;
        if entry.hls {
            return None;
        }
        {
            let mut na = self.now_at.lock().unwrap();
            if let Some(prev) = na.0.get(id) {
                if prev.elapsed() < Duration::from_secs(15) {
                    return None;
                }
            }
            if !na.0.contains_key(id) {
                while na.1.len() >= 200 {
                    if let Some(old) = na.1.pop_front() {
                        na.0.remove(&old);
                    }
                }
                na.1.push_back(id.to_string());
            }
            na.0.insert(id.to_string(), Instant::now());
        }
        let raw_title = if id.starts_with("url:") {
            icy_title_fetch(&self.client, &entry.url, &self.ua).await?
        } else {
            icy_title_fetch_checked(&entry.url, &self.ua, is_public_url).await?
        };
        song_on_air(&raw_title, &entry.name)
    }

    pub async fn dispatch(&self, fn_name: &str, args: Vec<Value>) -> CoreResult<Value> {
        let str_arg = |i: usize| -> String {
            args.get(i)
                .and_then(Value::as_str)
                .map(String::from)
                .unwrap_or_default()
        };
        let str_vec = |i: usize| -> Vec<String> {
            args.get(i)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default()
        };
        match fn_name {
            "signedIn" => Ok(json!(true)),
            "account" => Ok(serde_json::to_value(Account {
                name: "Radio Browser".to_string(),
                handle: "radio-browser.info".to_string(),
                base: None,
                server_name: None,
                kept: None,
            })?),
            "logout" => Ok(json!(true)),
            "playlists" => Ok(json!([])),
            "liked" => Ok(serde_json::to_value(self.load_favs())?),
            "stationByAddress" => {
                let address = str_arg(0);
                stream_address(&address)
                    .ok_or_else(|| CoreError::validation("Could not resolve radio stream URL."))?;
                Ok(serde_json::to_value(self.custom_station(&address))?)
            }
            "findPage" => {
                let next = args.get(2).and_then(Value::as_str);
                Ok(serde_json::to_value(
                    self.find_page(&str_arg(0), &str_arg(1), next).await?,
                )?)
            }
            "home" => Ok(serde_json::to_value(self.home().await?)?),
            "shelfMore" => {
                let next = args.get(2).and_then(Value::as_str);
                Ok(serde_json::to_value(
                    self.shelf_more(&str_arg(0), next).await?,
                )?)
            }
            "like" => Ok(json!(self.like(&str_vec(0)).await?)),
            "unlike" => Ok(json!(self.unlike(&str_vec(0))?)),
            "stream" => Ok(serde_json::to_value(self.stream(&str_arg(0)).await?)?),
            "nowPlaying" => Ok(serde_json::to_value(self.now_playing(&str_arg(0)).await)?),
            _ => Err(CoreError::validation("unknown Radio Browser call")),
        }
    }

    fn custom_station(&self, address: &str) -> Track {
        let mut track = address_station(address);
        track.starred = Some(self.fav_ids().contains(&track.video_id));
        track
    }
}

/// The id of a station in a link or a text, if there is one.
fn station_uuid(q: &str) -> Option<String> {
    let hex = "[0-9a-f]";
    let re = Regex::new(&format!(
        r"(?i)\b({hex}{{8}}-{hex}{{4}}-{hex}{{4}}-{hex}{{4}}-{hex}{{12}})\b"
    ))
    .unwrap();
    Some(re.captures(q)?[1].to_ascii_lowercase())
}
/// A stream that Radio Browser has no entry for.
fn address_station(address: &str) -> Track {
    let title = url::Url::parse(address)
        .ok()
        .and_then(|u| {
            let host = u.host_str()?.to_owned();
            let tail = u.path_segments()?.rfind(|s| !s.is_empty());
            Some(match tail.filter(|t| t.chars().count() <= 40) {
                Some(t) => format!("{host}/{t}"),
                None => host,
            })
        })
        .unwrap_or_else(|| "Custom Stream".into());
    let mut t = Track::new(format!("url:{address}"), title);
    t.artists = vec!["Stream URL".into()];
    t.album = address.into();
    t.link = Some(address.into());
    t
}
#[test]
fn stations_by_link_and_address() {
    let id = "960e57c5-0601-11e8-ae97-52543be04c81";
    let link = format!("https://www.radio-browser.info/history/{}", id.to_uppercase());
    assert_eq!(station_uuid(&link).as_deref(), Some(id));
    assert_eq!(station_uuid("radio 1960"), None);
    let t = address_station("http://ice.example.org:8000/live/jazz.mp3?x=1");
    assert_eq!(t.title, "ice.example.org/jazz.mp3");
    assert_eq!(t.video_id, "url:http://ice.example.org:8000/live/jazz.mp3?x=1");
    assert_eq!(address_station("nonsense").title, "Custom Stream");
    assert!(is_public_radio_url("http://ice.example.org:8000/live.mp3"));
    assert!(is_public_radio_url("https://stream.example.org/radio"));
    for bad in [
        "http://127.0.0.1:8889/status",
        "http://localhost:8000/live.mp3",
        "http://router.local/stream",
        "http://192.168.1.10/stream",
        "http://169.254.169.254/latest/meta-data/",
        "http://[::1]/stream",
        "http://user:pass@ice.example.org/live.mp3",
        "file:///etc/passwd",
    ] {
        assert!(!is_public_radio_url(bad), "{bad}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn pasted_station_lists_resolve_and_keep_the_original_favorite() {
        let dir = tempfile::tempdir().unwrap();
        let radio = || RadioClient::new(
            dir.path().to_path_buf(), reqwest::Client::new(), "test", Arc::new(|| {}), None,
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            for (path, body) in [
                ("/a/list.pls", "[playlist]\nFile2=../other\nFile1=../live\n"),
                ("/a/list.m3u", "\u{feff}#EXTM3U\n#EXTINF:-1,Station\n../live\n"),
                ("/a/list.pls", "[playlist]\nFile1=../new-live\n"),
            ] {
                let (mut conn, _) = listener.accept().await.unwrap();
                let mut request = vec![];
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(conn.read_u8().await.unwrap());
                }
                assert!(request.starts_with(format!("GET {path} ").as_bytes()));
                let response = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                conn.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let rb = radio();
        let pls = format!("url:{base}/a/list.pls");
        for id in [pls.clone(), format!("url:{base}/a/list.m3u")] {
            let stream = rb.stream(&id).await.unwrap();
            assert_eq!(stream.url, format!("{base}/live"));
            assert_eq!(stream.track.video_id, id);
            assert!(!stream.hls);
        }
        rb.like(std::slice::from_ref(&pls)).await.unwrap();
        let reopened = radio();
        let replay = reopened.stream(&pls).await.unwrap();
        assert_eq!(replay.url, format!("{base}/new-live"));
        assert_eq!(replay.track.starred, Some(true));
        assert_eq!(reopened.load_favs()[0].video_id, pls);

        let hls = reopened.stream(&format!("url:{base}/live.m3u8?quality=high")).await.unwrap();
        assert_eq!(hls.url, format!("{base}/live.m3u8?quality=high"));
        assert!(hls.hls);
        assert_eq!(reopened.stream(&format!("url:{base}/direct")).await.unwrap().url, format!("{base}/direct"));
        server.await.unwrap();
    }

    #[test]
    fn station_list_uses_only_permitted_http_streams() {
        let base = Url::parse("https://radio.example/music/live.m3u").unwrap();
        let body = "#EXTM3U\nfile:///local.wav\nhttp://127.0.0.1:8000/live\n../live.mp3";
        assert_eq!(playlist_stream(&base, body, "m3u", is_public_url).unwrap().0.as_str(),
            "https://radio.example/live.mp3");
        let body = "#EXTM3U\n#EXT-X-VERSION:3\n#EXTINF:1.0,\nstart.ts";
        assert_eq!(playlist_stream(&base, body, "m3u", is_public_url), Some((base, true)));
    }

    #[tokio::test]
    async fn a_station_list_address_can_redirect_to_live_audio() {
        let dir = tempfile::tempdir().unwrap();
        let radio = RadioClient::new(
            dir.path().to_path_buf(), reqwest::Client::new(), "test", Arc::new(|| {}), None,
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            for (path, response) in [
                ("/station.pls", "HTTP/1.1 302 Found\r\nLocation: /live\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                ("/live", "HTTP/1.1 200 OK\r\nContent-Type: Audio/MPEG; charset=binary\r\nConnection: close\r\n\r\n"),
                ("/station-list.pls", "HTTP/1.1 302 Found\r\nLocation: /list\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                ("/list", "HTTP/1.1 200 OK\r\nContent-Type: audio/x-scpls\r\nConnection: close\r\n\r\n[playlist]\nFile1=live\n"),
                ("/to-m3u.pls", "HTTP/1.1 302 Found\r\nLocation: /m3u\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                ("/m3u", "HTTP/1.1 200 OK\r\nContent-Type: audio/x-mpegurl\r\nConnection: close\r\n\r\n#EXTM3U\n/live\n"),
                ("/to-pls.m3u", "HTTP/1.1 302 Found\r\nLocation: /pls\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                ("/pls", "HTTP/1.1 200 OK\r\nContent-Type: Audio/X-SCPLS; charset=utf-8\r\nConnection: close\r\n\r\n[playlist]\nFile1=live\n"),
            ] {
                let (mut conn, _) = listener.accept().await.unwrap();
                let mut request = vec![];
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(conn.read_u8().await.unwrap());
                }
                assert!(request.starts_with(format!("GET {path} ").as_bytes()));
                conn.write_all(response.as_bytes()).await.unwrap();
            }
        });
        for path in ["station.pls", "station-list.pls", "to-m3u.pls", "to-pls.m3u"] {
            let id = format!("url:{base}/{path}");
            let stream = radio.stream(&id).await.unwrap_or_else(|error| panic!("{path}: {error}"));
            assert_eq!(stream.url, format!("{base}/live"));
            assert_eq!(stream.track.video_id, id);
            assert!(!stream.hls);
        }
        server.await.unwrap();
    }

    #[tokio::test]
    async fn icy_title_fetch_checked_reads_metadata_and_refuses_local_redirects() {
        let trap = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let trap_addr = trap.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_c = hits.clone();
        let trap_task = tokio::spawn(async move {
            while let Ok((mut s, _)) = trap.accept().await {
                hits_c.fetch_add(1, Ordering::SeqCst);
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").await;
            }
        });

        let hop = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let hop_base = url::Url::parse(&format!("http://{}/", hop.local_addr().unwrap())).unwrap();
        let hop_task = tokio::spawn(async move {
            while let Ok((mut s, _)) = hop.accept().await {
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first = req.lines().next().unwrap_or("");
                if first.contains(" /to-trap ") {
                    let resp = format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://{trap_addr}/icy\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = s.write_all(resp.as_bytes()).await;
                } else if first.contains(" /to-ok ") {
                    let _ = s
                        .write_all(
                            b"HTTP/1.1 302 Found\r\nLocation: /icy\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                } else {
                    let meta = b"StreamTitle='Daft Punk - One More Time';";
                    let blocks = meta.len().div_ceil(16);
                    let mut body = vec![0u8; 16];
                    body.push(blocks as u8);
                    body.extend_from_slice(meta);
                    body.resize(16 + 1 + blocks * 16, 0);
                    body.extend(vec![0x41u8; 65_536]);
                    let _ = s
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nicy-metaint: 16\r\nConnection: close\r\n\r\n",
                        )
                        .await;
                    let _ = s.write_all(&body).await;
                }
            }
        });

        let hop_origin = hop_base.origin();
        let allow = |u: &url::Url| u.origin() == hop_origin || is_public_url(u);
        assert_eq!(
            icy_title_fetch_checked(hop_base.join("to-trap").unwrap().as_str(), "Soranix/test", &allow)
                .await,
            None
        );
        assert_eq!(hits.load(Ordering::SeqCst), 0);
        assert_eq!(
            icy_title_fetch_checked(hop_base.join("to-ok").unwrap().as_str(), "Soranix/test", &allow)
                .await
                .as_deref(),
            Some("Daft Punk - One More Time")
        );
        trap_task.abort();
        hop_task.abort();
    }

    #[test]
    fn community_stations_reject_local_network_stream_urls() {
        let dir = tempfile::tempdir().unwrap();
        let rb = RadioClient::new(
            dir.path().to_path_buf(),
            reqwest::Client::new(),
            "1.0",
            Arc::new(|| {}),
            None,
        );
        let favs = std::collections::HashSet::new();
        let local = json!({
            "stationuuid": "960e57c5-0601-11e8-ae97-52543be04c81",
            "name": "Local Trap",
            "url_resolved": "http://127.0.0.1:8889/status",
        });
        assert!(rb.map_station(&local, &favs).is_none());
        let public = json!({
            "stationuuid": "960e57c5-0601-11e8-ae97-52543be04c82",
            "name": "Public Jazz",
            "url_resolved": "https://ice.example.org/jazz.mp3",
        });
        assert!(rb.map_station(&public, &favs).is_some());
    }
}

fn normalize_country(s: &str) -> String {
    let nfd: String = s
        .trim()
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect();
    let lower = nfd.to_ascii_lowercase();
    lower
        .strip_prefix("the ")
        .unwrap_or(&lower)
        .trim()
        .to_string()
}
