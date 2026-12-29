use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use regex::Regex;
use reqwest::header::USER_AGENT;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use url::Url;

use crate::error::{CoreError, CoreResult};
use crate::http_server::StreamProxyRegistry;
use crate::models::{Account, NowPlayingInfo, PageResult, Shelf, StreamInfo, Track};
use crate::radio::{icy_title_fetch_checked, is_public_url, no_redirect_client, song_on_air};
use crate::storage::write_private_file;

const OPML_BASE: &str = "https://opml.radiotime.com";
const FORMATS: &str = "mp3,aac,ogg,hls";
const SEEN_CAP: usize = 5000;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct TuneInStore {
    favorites: Vec<Track>,
}

#[derive(Clone)]
struct StreamState {
    url: String,
    hls: bool,
}

pub fn upgrade_https(u: &str) -> String {
    let re = Regex::new(r"^http://(cdn-[^.]+\.tunein\.com/)").unwrap();
    re.replace(u, "https://$1").to_string()
}

pub fn clean_name(t: &str) -> String {
    let re = Regex::new(r"^[\d.]+\s*\|\s*").unwrap();
    re.replace(t.trim(), "").trim().to_string()
}

pub struct TuneInClient {
    file_path: PathBuf,
    favorites_write: Mutex<()>,
    client: reqwest::Client,
    ua: String,
    base_url: String,
    seen: Mutex<(HashMap<String, Track>, VecDeque<String>)>,
    streams: Mutex<HashMap<String, StreamState>>,
    now_at: Mutex<(HashMap<String, Instant>, VecDeque<String>)>,
    pub on_stream: Arc<dyn Fn() + Send + Sync>,
    proxy: Option<(Arc<StreamProxyRegistry>, u16)>,
}

impl TuneInClient {
    pub fn new(
        user_data: PathBuf,
        client: reqwest::Client,
        version: &str,
        on_stream: Arc<dyn Fn() + Send + Sync>,
        proxy: Option<(Arc<StreamProxyRegistry>, u16)>,
    ) -> Arc<Self> {
        Self::with_base(user_data, client, version, OPML_BASE, on_stream, proxy)
    }

    pub fn with_base(
        user_data: PathBuf,
        client: reqwest::Client,
        version: &str,
        base_url: &str,
        on_stream: Arc<dyn Fn() + Send + Sync>,
        proxy: Option<(Arc<StreamProxyRegistry>, u16)>,
    ) -> Arc<Self> {
        Arc::new(Self {
            file_path: user_data.join("tunein.json"),
            favorites_write: Mutex::new(()),
            client,
            ua: format!("Soranix/{version}"),
            base_url: base_url.trim_end_matches('/').to_string(),
            seen: Mutex::new((HashMap::new(), VecDeque::new())),
            streams: Mutex::new(HashMap::new()),
            now_at: Mutex::new((HashMap::new(), VecDeque::new())),
            on_stream,
            proxy,
        })
    }

    fn load_favs(&self) -> Vec<Track> {
        fs::read_to_string(&self.file_path)
            .ok()
            .and_then(|s| serde_json::from_str::<TuneInStore>(&s).ok())
            .map(|st| st.favorites)
            .unwrap_or_default()
    }

    fn save_favs(&self, favs: &[Track]) -> CoreResult<()> {
        write_private_file(
            &self.file_path,
            serde_json::to_string_pretty(&TuneInStore {
                favorites: favs.to_vec(),
            })?
            .as_bytes(),
        )
    }

    async fn call(&self, path: &str, query: &[(&str, &str)]) -> CoreResult<(Vec<Value>, String)> {
        let qs_str = {
            let mut ser = url::form_urlencoded::Serializer::new(String::new());
            for (k, v) in query {
                if !v.is_empty() {
                    ser.append_pair(k, v);
                }
            }
            ser.append_pair("render", "json");
            ser.finish()
        };
        let url = format!("{}/{path}?{qs_str}", self.base_url);
        let resp = self
            .client
            .get(&url)
            .header(USER_AGENT, &self.ua)
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|_| {
                CoreError::upstream("Could not reach TuneIn. Check your internet.")
            })?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            return Err(CoreError::upstream(format!("TuneIn answered {status}.")));
        }
        let j: Value = resp
            .json()
            .await
            .map_err(|_| CoreError::upstream("TuneIn sent an answer Soranix could not read."))?;
        let head = j.get("head").unwrap_or(&Value::Null);
        let st = head.get("status").and_then(Value::as_str).unwrap_or("");
        if st != "200" {
            let fault = head
                .get("fault")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(|| format!("TuneIn answered {st}."));
            return Err(CoreError::upstream(fault));
        }
        let body = j
            .get("body")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let title = head
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        Ok((body, title))
    }

    fn cache_track(&self, t: &Track) {
        let mut g = self.seen.lock().unwrap();
        if !g.0.contains_key(&t.video_id) {
            while g.1.len() >= SEEN_CAP {
                if let Some(old) = g.1.pop_front() {
                    g.0.remove(&old);
                }
            }
            g.1.push_back(t.video_id.clone());
        }
        g.0.insert(t.video_id.clone(), t.clone());
    }

    fn map_song(&self, o: &Value, show: &str) -> Option<Track> {
        if o.get("type").and_then(Value::as_str) != Some("audio") {
            return None;
        }
        let gid = o.get("guide_id").and_then(Value::as_str)?.trim();
        if gid.is_empty() {
            return None;
        }
        let topic = o.get("item").and_then(Value::as_str) == Some("topic");
        let raw_text = o.get("text").and_then(Value::as_str).unwrap_or("");
        let title = if topic {
            let dur_re = Regex::new(r"\s*\(?(\d+h,?\s*)?(\d+m)\)?$").unwrap();
            dur_re.replace(raw_text, "").trim().to_string()
        } else {
            clean_name(raw_text)
        };
        let subtext = o.get("subtext").and_then(Value::as_str).unwrap_or("");
        let artist = if topic { show } else { subtext };
        let img = upgrade_https(o.get("image").and_then(Value::as_str).unwrap_or(""));
        let mut t = Track::new(gid, title);
        if !artist.is_empty() {
            t.artists = vec![artist.to_string()];
        }
        t.album = if topic {
            show.to_string()
        } else {
            "Live radio".to_string()
        };
        t.dur = if topic {
            o.get("topic_duration")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .saturating_mul(1000)
        } else {
            0
        };
        t.img = img.clone();
        t.img_large = img;
        t.live = Some(!topic);
        self.cache_track(&t);
        Some(t)
    }

    fn map_show(&self, o: &Value) -> Option<Value> {
        let id = o.get("guide_id").and_then(Value::as_str)?.trim();
        if id.is_empty() {
            return None;
        }
        let subtext = o.get("subtext").and_then(Value::as_str).unwrap_or("");
        let sub = ["Podcast", subtext]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" • ");
        let img = upgrade_https(o.get("image").and_then(Value::as_str).unwrap_or(""));
        Some(json!({
            "type": "album",
            "id": id,
            "name": o.get("text").and_then(Value::as_str).unwrap_or(""),
            "sub": sub,
            "img": img,
            "imgLarge": img,
        }))
    }

    fn map_folder(&self, o: &Value) -> Option<Value> {
        let raw_url = o.get("URL").and_then(Value::as_str)?;
        let parsed = Url::parse(raw_url).ok()?;
        if !parsed.path().to_ascii_lowercase().ends_with("browse.ashx") {
            return None;
        }
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in parsed.query_pairs() {
            if k != "render" && k != "formats" {
                ser.append_pair(&k, &v);
            }
        }
        let id = ser.finish();
        if id.is_empty() {
            return None;
        }
        let artist_re = Regex::new(r"(^|&)id=m\d").unwrap();
        if artist_re.is_match(&id) {
            return None;
        }
        let img = upgrade_https(o.get("image").and_then(Value::as_str).unwrap_or(""));
        Some(json!({
            "type": "playlist",
            "id": id,
            "name": o.get("text").and_then(Value::as_str).unwrap_or(""),
            "sub": "TuneIn",
            "img": img,
        }))
    }

    fn extract_items(&self, body: &[Value], show_name: &str) -> Vec<Value> {
        let mut flat = Vec::new();
        fn walk(nodes: &[Value], out: &mut Vec<Value>) {
            for n in nodes {
                if let Some(ch) = n.get("children").and_then(Value::as_array) {
                    walk(ch, out);
                } else {
                    out.push(n.clone());
                }
            }
        }
        walk(body, &mut flat);

        let mut out = Vec::new();
        let mut dedup = HashSet::new();
        for o in &flat {
            let ty = o.get("type").and_then(Value::as_str).unwrap_or("");
            let item = o.get("item").and_then(Value::as_str).unwrap_or("");
            let mapped = if ty == "audio" {
                self.map_song(o, show_name).map(|t| json!(t))
            } else if ty == "link" && item == "show" {
                self.map_show(o)
            } else if ty == "link" && item.is_empty() {
                self.map_folder(o)
            } else {
                None
            };
            if let Some(val) = mapped {
                let key = val
                    .get("videoId")
                    .or_else(|| val.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if !key.is_empty() && dedup.insert(key) {
                    out.push(val);
                }
            }
        }
        out
    }

    async fn describe(&self, id: &str) -> Track {
        if let Some(t) = self.seen.lock().unwrap().0.get(id).cloned() {
            return t;
        }
        let body = self
            .call("Describe.ashx", &[("id", id)])
            .await
            .map(|(b, _)| b)
            .unwrap_or_default();
        let items = self.extract_items(&body, "");
        if let Some(first) = items.into_iter().next() {
            if let Ok(t) = serde_json::from_value::<Track>(first) {
                return t;
            }
        }
        let mut t = Track::new(id, id);
        t.live = Some(id.starts_with('s'));
        t
    }

    pub async fn ping(&self) -> CoreResult<bool> {
        self.call("Browse.ashx", &[]).await?;
        Ok(true)
    }

    pub async fn find_page(&self, q: &str, filter: &str) -> CoreResult<PageResult> {
        let (body, _) = self
            .call("Search.ashx", &[("query", q.trim()), ("formats", FORMATS)])
            .await?;
        let items = self.extract_items(&body, "");
        let filtered: Vec<Value> = if filter == "albums" {
            items
                .into_iter()
                .filter(|x| x.get("type").and_then(Value::as_str) == Some("album"))
                .collect()
        } else {
            items
                .into_iter()
                .filter(|x| {
                    x.get("kind").and_then(Value::as_str) == Some("track")
                        && x.get("live").and_then(Value::as_bool).unwrap_or(false)
                })
                .collect()
        };
        Ok(PageResult {
            items: filtered,
            next: None,
        })
    }

    pub async fn home(&self) -> CoreResult<Vec<Shelf>> {
        let defs = [
            ("Trending", ("c", "trending")),
            ("Local radio", ("c", "local")),
            ("Music", ("c", "music")),
            ("News & talk", ("c", "talk")),
            ("Sports", ("c", "sports")),
            ("By location", ("id", "r0")),
            ("By language", ("c", "lang")),
            ("Podcasts", ("c", "podcast")),
        ];
        let queries: Vec<[(&str, &str); 2]> = defs
            .iter()
            .map(|(_, (k, v))| [(*k, *v), ("formats", FORMATS)])
            .collect();
        let futs: Vec<_> = queries
            .iter()
            .map(|q| self.call("Browse.ashx", q))
            .collect();
        let results = futures_util::future::join_all(futs).await;
        let mut out = Vec::new();
        for (idx, (title, _)) in defs.iter().enumerate() {
            if let Ok((body, _)) = &results[idx] {
                let mut items = self.extract_items(body, "");
                items.truncate(200);
                if !items.is_empty() {
                    out.push(Shelf {
                        title: (*title).to_string(),
                        items,
                        more: None,
                    });
                }
            }
        }
        Ok(out)
    }

    pub async fn browse(&self, id: &str) -> CoreResult<Vec<Value>> {
        let mut pairs: Vec<(String, String)> = url::form_urlencoded::parse(id.as_bytes())
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        pairs.push(("formats".to_string(), FORMATS.to_string()));
        let refs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let (body, _) = self.call("Browse.ashx", &refs).await?;
        let list = self.extract_items(&body, "");
        let has_tracks = list
            .iter()
            .any(|x| x.get("kind").and_then(Value::as_str) == Some("track"));
        if has_tracks {
            return Ok(list);
        }

        let folder_ids: Vec<String> = list
            .iter()
            .filter(|x| x.get("type").and_then(Value::as_str) == Some("playlist"))
            .filter_map(|x| x.get("id").and_then(Value::as_str).map(String::from))
            .take(6)
            .collect();
        if folder_ids.is_empty() {
            return Ok(list);
        }

        let mut futs = Vec::new();
        for fid in &folder_ids {
            futs.push(self.browse_flat_tracks(fid));
        }
        let sub_results = futures_util::future::join_all(futs).await;
        let mut tracks = Vec::new();
        let mut seen_ids = HashSet::new();
        for res in sub_results {
            for t in res {
                let vid = t.get("videoId").and_then(Value::as_str).unwrap_or("").to_string();
                if !vid.is_empty() && seen_ids.insert(vid) {
                    tracks.push(t);
                }
            }
        }
        tracks.extend(list);
        Ok(tracks)
    }

    async fn browse_flat_tracks(&self, id: &str) -> Vec<Value> {
        let mut pairs: Vec<(String, String)> = url::form_urlencoded::parse(id.as_bytes())
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        pairs.push(("formats".to_string(), FORMATS.to_string()));
        let refs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let Ok((body, _)) = self.call("Browse.ashx", &refs).await else {
            return Vec::new();
        };
        self.extract_items(&body, "")
            .into_iter()
            .filter(|x| x.get("kind").and_then(Value::as_str) == Some("track"))
            .collect()
    }

    pub async fn playlist(&self, id: &str) -> CoreResult<Vec<Value>> {
        let items = self.browse(id).await?;
        Ok(items
            .into_iter()
            .filter(|x| x.get("kind").and_then(Value::as_str) == Some("track"))
            .collect())
    }

    pub async fn album(&self, id: &str) -> CoreResult<Vec<Value>> {
        let (body, raw_title) = self
            .call(
                "Tune.ashx",
                &[("c", "pbrowse"), ("id", id), ("formats", FORMATS)],
            )
            .await?;
        let show_name = raw_title
            .strip_suffix(" Listening Options")
            .unwrap_or(&raw_title)
            .trim()
            .to_string();
        let tracks: Vec<Value> = self
            .extract_items(&body, &show_name)
            .into_iter()
            .filter(|x| x.get("kind").and_then(Value::as_str) == Some("track"))
            .collect();
        if tracks.is_empty() {
            return Err(CoreError::not_found(
                "TuneIn has no episodes of this podcast to play here.",
            ));
        }
        Ok(tracks)
    }

    pub async fn like(&self, ids: &[String]) -> CoreResult<bool> {
        let mut known: HashSet<_> = self.load_favs().into_iter().map(|t| t.video_id).collect();
        let mut added = Vec::new();
        for id in ids.iter().rev() {
            if known.insert(id.clone()) {
                let track = self.describe(id).await;
                known.insert(track.video_id.clone());
                added.push(track);
            }
        }
        if added.is_empty() {
            return Ok(true);
        }
        // Another favorite may have changed while TuneIn was looking up a station.
        let _write = self.favorites_write.lock().unwrap();
        let mut favs = self.load_favs();
        for track in added {
            if !favs.iter().any(|f| f.video_id == track.video_id) {
                favs.insert(0, track);
            }
        }
        self.save_favs(&favs)?;
        Ok(true)
    }

    pub fn unlike(&self, ids: &[String]) -> CoreResult<bool> {
        let remove: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let _write = self.favorites_write.lock().unwrap();
        let mut favs = self.load_favs();
        favs.retain(|f| !remove.contains(f.video_id.as_str()));
        self.save_favs(&favs)?;
        Ok(true)
    }

    fn allow_stream_url(&self, u: &Url) -> bool {
        if !matches!(u.scheme(), "http" | "https")
            || !u.username().is_empty()
            || u.password().is_some()
        {
            return false;
        }
        if is_public_url(u) {
            return true;
        }
        #[cfg(test)]
        if let Ok(base) = Url::parse(&self.base_url) {
            if base.scheme() == "http" && u.origin() == base.origin() {
                return true;
            }
        }
        false
    }

    async fn fetch_playlist_text(&self, url: &str) -> Option<String> {
        const MAX_PLAYLIST_BYTES: usize = 64 * 1024;
        let client = no_redirect_client();
        let mut uri = Url::parse(url).ok()?;
        for _ in 0..=5 {
            if !self.allow_stream_url(&uri) {
                return None;
            }
            let mut resp = client
                .get(uri.clone())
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
            if !resp.status().is_success() {
                return None;
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = resp.chunk().await.ok()? {
                if bytes.len().saturating_add(chunk.len()) > MAX_PLAYLIST_BYTES {
                    return None;
                }
                bytes.extend_from_slice(&chunk);
            }
            return String::from_utf8(bytes).ok();
        }
        None
    }

    pub async fn stream(&self, id: &str) -> CoreResult<StreamInfo> {
        let id_re = Regex::new(r"^[st]\d+$").unwrap();
        if !id_re.is_match(id) {
            return Err(CoreError::validation("not a TuneIn station or episode"));
        }
        let (body, _) = self
            .call("Tune.ashx", &[("id", id), ("formats", FORMATS)])
            .await?;
        let not_compat = Regex::new(r"(?i)notcompatible").unwrap();
        let mut candidates: Vec<&Value> = body
            .iter()
            .filter(|o| {
                o.get("element").and_then(Value::as_str) == Some("audio")
                    && o.get("url")
                        .and_then(Value::as_str)
                        .is_some_and(|u| {
                            Url::parse(u).is_ok_and(|parsed| self.allow_stream_url(&parsed))
                                && !not_compat.is_match(u)
                        })
            })
            .collect();
        if candidates.is_empty() {
            return Err(CoreError::not_found(
                "TuneIn has no stream of this station that plays here (it may be limited to some countries).",
            ));
        }
        candidates.sort_by(|a, b| {
            let ra = a.get("reliability").and_then(Value::as_i64).unwrap_or(0);
            let rb = b.get("reliability").and_then(Value::as_i64).unwrap_or(0);
            let ha = a
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .starts_with("https:");
            let hb = b
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .starts_with("https:");
            let ba = a.get("bitrate").and_then(Value::as_i64).unwrap_or(0);
            let bb = b.get("bitrate").and_then(Value::as_i64).unwrap_or(0);
            rb.cmp(&ra).then_with(|| hb.cmp(&ha)).then_with(|| bb.cmp(&ba))
        });

        let picked = candidates[0];
        let mut stream_url = picked.get("url").and_then(Value::as_str).unwrap().to_string();
        let media_type = picked
            .get("media_type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let pls_re = Regex::new(r"(?i)\.(pls|m3u)(\?|$)").unwrap();
        if media_type != "hls" && pls_re.is_match(&stream_url) {
            if let Some(text) = self.fetch_playlist_text(&stream_url).await {
                let url_re = Regex::new(r#"https?://[^\s"'<>]+"#).unwrap();
                for m in url_re.find_iter(&text) {
                    if let Ok(parsed) = Url::parse(m.as_str()) {
                        if self.allow_stream_url(&parsed) {
                            stream_url = parsed.to_string();
                            break;
                        }
                    }
                }
            }
        }
        let hls = media_type == "hls"
            || Regex::new(r"(?i)\.m3u8(\?|$)")
                .unwrap()
                .is_match(&stream_url);
        self.streams.lock().unwrap().insert(
            id.to_string(),
            StreamState {
                url: stream_url.clone(),
                hls,
            },
        );
        (self.on_stream)();
        let track = self.describe(id).await;
        let final_url = match &self.proxy {
            Some((reg, port)) if !hls && *port > 0 => reg.proxied_url(*port, &stream_url),
            _ => stream_url,
        };
        Ok(StreamInfo {
            url: final_url,
            hls,
            kbps: Some(picked.get("bitrate").and_then(Value::as_u64).unwrap_or(0) as u32),
            mime: Some(media_type),
            track,
        })
    }

    pub async fn now_playing(&self, id: &str) -> Option<NowPlayingInfo> {
        if !Regex::new(r"^s\d+$").unwrap().is_match(id) {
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

        let st_opt = { self.streams.lock().unwrap().get(id).cloned() };
        if let Some(st) = st_opt {
            if !st.hls {
                if let Some(raw) =
                    icy_title_fetch_checked(&st.url, &self.ua, |u| self.allow_stream_url(u)).await
                {
                    let desc = self.describe(id).await;
                    if let Some(mut info) = song_on_air(&raw, &desc.title) {
                        info.kind = Some("song".to_string());
                        return Some(info);
                    }
                }
            }
        }

        let feed_url = format!("https://feed.tunein.com/profiles/{id}/nowPlaying");
        let resp = self
            .client
            .get(&feed_url)
            .header(USER_AGENT, &self.ua)
            .timeout(Duration::from_secs(8))
            .send()
            .await
            .ok()?;
        let j: Value = resp.json().await.ok()?;
        let sec = j.get("Secondary")?;
        let title = sec.get("Title").and_then(Value::as_str)?.trim();
        if title.is_empty() {
            return None;
        }
        Some(NowPlayingInfo {
            kind: Some("show".to_string()),
            artist: String::new(),
            title: title.to_string(),
            img: sec
                .get("Image")
                .and_then(Value::as_str)
                .map(upgrade_https),
        })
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
                name: "TuneIn".to_string(),
                handle: "TuneIn".to_string(),
                base: None,
                server_name: None,
                kept: None,
            })?),
            "logout" => Ok(json!(true)),
            "ping" => Ok(json!(self.ping().await?)),
            "findPage" => Ok(serde_json::to_value(
                self.find_page(&str_arg(0), &str_arg(1)).await?,
            )?),
            "home" => Ok(serde_json::to_value(self.home().await?)?),
            "browse" => Ok(json!(self.browse(&str_arg(0)).await?)),
            "playlist" => Ok(json!(self.playlist(&str_arg(0)).await?)),
            "playlists" => Ok(json!([])),
            "album" => Ok(json!(self.album(&str_arg(0)).await?)),
            "artist" => Ok(json!([])),
            "liked" => Ok(serde_json::to_value(self.load_favs())?),
            "like" => Ok(json!(self.like(&str_vec(0)).await?)),
            "unlike" => Ok(json!(self.unlike(&str_vec(0))?)),
            "stream" => Ok(serde_json::to_value(self.stream(&str_arg(0)).await?)?),
            "nowPlaying" => Ok(serde_json::to_value(self.now_playing(&str_arg(0)).await)?),
            _ => Err(CoreError::validation("unknown TuneIn call")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn topic_duration_overflow_saturates() {
        let dir = tempfile::tempdir().unwrap();
        let ti = TuneInClient::new(
            dir.path().to_path_buf(),
            reqwest::Client::new(),
            "1.0",
            Arc::new(|| {}),
            None,
        );
        let track = ti
            .map_song(
                &json!({
                    "type": "audio",
                    "guide_id": "t99",
                    "item": "topic",
                    "text": "Episode 1 (1h)",
                    "topic_duration": u64::MAX
                }),
                "Podcast",
            )
            .unwrap();
        assert_eq!(track.dur, u64::MAX);
    }

    #[tokio::test]
    async fn a_slow_favorite_keeps_other_changes_to_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let mock = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", mock.local_addr().unwrap());
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let ti = TuneInClient::with_base(
            dir.path().to_path_buf(), http, "1.0", &base, Arc::new(|| {}), None,
        );
        ti.save_favs(&[Track::new("s1", "First")]).unwrap();
        ti.cache_track(&Track::new("s3", "Third"));

        let slow = {
            let ti = ti.clone();
            tokio::spawn(async move { ti.like(&["s2".into()]).await.unwrap() })
        };
        let (mut request, _) = tokio::time::timeout(Duration::from_secs(5), mock.accept())
            .await.unwrap().unwrap();
        ti.unlike(&["s1".into()]).unwrap();
        ti.like(&["s3".into()]).await.unwrap();

        let body = json!({"head": {"status": "200"}, "body": []}).to_string();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len(),
        );
        request.write_all(response.as_bytes()).await.unwrap();
        slow.await.unwrap();
        let ids: Vec<_> = ti.load_favs().into_iter().map(|track| track.video_id).collect();
        assert_eq!(ids, ["s2", "s3"]);
    }

    #[tokio::test]
    async fn stream_rejects_local_candidates_untrusted_pls_entries_redirects_and_huge_playlists() {
        let trap = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let trap_addr = trap.local_addr().unwrap();
        let trap_hits = Arc::new(AtomicUsize::new(0));
        let hits = trap_hits.clone();
        let trap_task = tokio::spawn(async move {
            while let Ok((mut s, _)) = trap.accept().await {
                hits.fetch_add(1, Ordering::SeqCst);
                let _ = s
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
            }
        });

        let mock = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_base = format!("http://{}", mock.local_addr().unwrap());
        let mock_base_srv = mock_base.clone();
        let mock_task = tokio::spawn(async move {
            while let Ok((mut s, _)) = mock.accept().await {
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first = req.lines().next().unwrap_or("");
                if first.contains(" /redir.pls ") {
                    let resp = format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://{trap_addr}/secret.pls\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = s.write_all(resp.as_bytes()).await;
                    continue;
                }
                let (ct, body) = if first.contains("/Describe.ashx") {
                    (
                        "application/json",
                        json!({"head": {"status": "200"}, "body": []}).to_string(),
                    )
                } else if first.contains("id=s1&") {
                    (
                        "application/json",
                        json!({
                            "head": {"status": "200"},
                            "body": [
                                {"element": "audio", "url": format!("http://{trap_addr}/trap.mp3"), "reliability": 100, "bitrate": 320, "media_type": "mp3"},
                                {"element": "audio", "url": "https://stream.example.org/ok.mp3", "reliability": 50, "bitrate": 128, "media_type": "mp3"}
                            ]
                        })
                        .to_string(),
                    )
                } else if first.contains("id=s2&") {
                    (
                        "application/json",
                        json!({
                            "head": {"status": "200"},
                            "body": [
                                {"element": "audio", "url": format!("http://{trap_addr}/only-trap.mp3"), "reliability": 100, "bitrate": 128, "media_type": "mp3"}
                            ]
                        })
                        .to_string(),
                    )
                } else if first.contains("id=s3&") {
                    (
                        "application/json",
                        json!({
                            "head": {"status": "200"},
                            "body": [
                                {"element": "audio", "url": format!("{mock_base_srv}/mixed.pls"), "reliability": 90, "bitrate": 128, "media_type": "mp3"}
                            ]
                        })
                        .to_string(),
                    )
                } else if first.contains("id=s4&") {
                    (
                        "application/json",
                        json!({
                            "head": {"status": "200"},
                            "body": [
                                {"element": "audio", "url": format!("{mock_base_srv}/redir.pls"), "reliability": 90, "bitrate": 128, "media_type": "mp3"}
                            ]
                        })
                        .to_string(),
                    )
                } else if first.contains("id=s5&") {
                    (
                        "application/json",
                        json!({
                            "head": {"status": "200"},
                            "body": [
                                {"element": "audio", "url": format!("{mock_base_srv}/huge.pls"), "reliability": 90, "bitrate": 128, "media_type": "mp3"}
                            ]
                        })
                        .to_string(),
                    )
                } else if first.contains(" /mixed.pls ") {
                    (
                        "audio/x-scpls",
                        format!(
                            "[playlist]\nFile1=http://{trap_addr}/secret.mp3\nFile2=https://stream.example.org/from-pls.mp3\n"
                        ),
                    )
                } else if first.contains(" /huge.pls ") {
                    let mut big = "x".repeat(70 * 1024);
                    big.push_str("\nFile1=https://stream.example.org/late.mp3\n");
                    ("audio/x-scpls", big)
                } else {
                    ("text/plain", String::new())
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(body.as_bytes()).await;
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let ti = TuneInClient::with_base(
            dir.path().to_path_buf(),
            client,
            "1.0",
            &mock_base,
            Arc::new(|| {}),
            None,
        );

        assert_eq!(ti.stream("s1").await.unwrap().url, "https://stream.example.org/ok.mp3");
        assert!(matches!(ti.stream("s2").await, Err(CoreError::NotFound(_))));
        assert_eq!(
            ti.stream("s3").await.unwrap().url,
            "https://stream.example.org/from-pls.mp3"
        );
        assert_eq!(ti.stream("s4").await.unwrap().url, format!("{mock_base}/redir.pls"));
        assert_eq!(ti.stream("s5").await.unwrap().url, format!("{mock_base}/huge.pls"));
        assert_eq!(trap_hits.load(Ordering::SeqCst), 0);

        trap_task.abort();
        mock_task.abort();
    }
}
