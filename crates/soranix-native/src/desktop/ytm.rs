// Signed-out YouTube Music catalog and playback.
// Only renderer fields are read. No scripts, page cookies or user session.
use super::*;
use url::Url;
type Result<T> = std::result::Result<T, &'static str>;
pub type Shelves = Vec<(String, Vec<Track>)>;
pub const FILTERS: [(&str, &str); 6] = [
    ("All", ""),
    ("Songs", "EgWKAQIIAWoMEA4QChADEAQQCRAF"),
    ("Videos", "EgWKAQIQAWoMEA4QChADEAQQCRAF"),
    ("Albums", "EgWKAQIYAWoMEA4QChADEAQQCRAF"),
    ("Artists", "EgWKAQIgAWoMEA4QChADEAQQCRAF"),
    ("Playlists", "EgeKAQQoAEABagwQDhAKEAMQBBAJEAU="),
];
fn walk<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(m) => {
            if let Some(x) = m.get(key) {
                out.push(x)
            } else {
                for x in m.values() {
                    walk(x, key, out)
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                walk(x, key, out)
            }
        }
        _ => {}
    }
}
fn all<'a>(v: &'a Value, key: &str) -> Vec<&'a Value> {
    let mut out = vec![];
    walk(v, key, &mut out);
    out
}
fn first<'a>(v: &'a Value, key: &str) -> &'a Value {
    all(v, key).first().copied().unwrap_or(&Value::Null)
}
fn text(v: &Value) -> String {
    if let Some(s) = v["simpleText"].as_str() {
        return s.into();
    }
    v["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["text"].as_str())
        .collect()
}
fn page(v: &Value) -> &str {
    v.pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
        .and_then(Value::as_str)
        .unwrap_or_default()
}
fn ms(s: &str) -> Option<u64> {
    let n = s.trim().split(':').collect::<Vec<_>>();
    if !(2..=3).contains(&n.len()) {
        return None;
    }
    n.iter()
        .try_fold(0u64, |t, s| Some(t * 60 + s.parse::<u16>().ok()? as u64))
        .map(|t| t * 1000)
}
fn picture(v: &Value) -> String {
    first(v, "thumbnails")
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|t| t["width"].as_u64().unwrap_or(0) >= 144)
                .or_else(|| a.last())
        })
        .and_then(|t| t["url"].as_str())
        .filter(|s| {
            Url::parse(s).is_ok_and(|u| {
                u.scheme() == "https"
                    && u.port().is_none()
                    && u.host_str().is_some_and(|h| {
                        [".ytimg.com", ".googleusercontent.com", ".ggpht.com"]
                            .iter()
                            .any(|end| h.ends_with(end))
                    })
            })
        })
        .unwrap_or("")
        .to_owned()
}
fn is_stat(value: &str) -> bool {
    let value = value.trim().to_ascii_lowercase();
    value.starts_with(|c: char| c.is_ascii_digit())
        && [
            " play",
            " plays",
            " view",
            " views",
            " likes",
            " subscribers",
            " songs",
        ]
        .iter()
        .any(|suffix| value.ends_with(suffix))
}

pub(super) fn missing_artist(t: &Track) -> bool {
    t.artist.trim().is_empty() || is_stat(&t.artist)
}

fn item(v: &Value) -> Option<Track> {
    let cols = all(
        &v["flexColumns"],
        "musicResponsiveListItemFlexColumnRenderer",
    );
    let title = cols
        .first()
        .map(|col| text(&col["text"]))
        .unwrap_or_else(|| text(&v["title"]));
    if title.is_empty() {
        return None;
    }
    let nav = &v["navigationEndpoint"];
    let be = &nav["browseEndpoint"];
    let mut t = if let Some(id) = be["browseId"].as_str() {
        let kind = if page(be).contains("ARTIST") {
            "artist"
        } else if page(be).contains("ALBUM") {
            "album"
        } else {
            "playlist"
        };
        Track {
            service: YT,
            id: id.into(),
            kind: kind.into(),
            ..Track::empty()
        }
    } else {
        let id = v["playlistItemData"]["videoId"]
            .as_str()
            .or_else(|| nav["watchEndpoint"]["videoId"].as_str())
            .or_else(|| first(&v["overlay"], "watchEndpoint")["videoId"].as_str())
            .or_else(|| first(&v["flexColumns"], "watchEndpoint")["videoId"].as_str())?;
        catalog::track(YT, id)?
    };
    t.title = title;
    t.cover = picture(if cols.is_empty() {
        &v["thumbnailRenderer"]
    } else {
        &v["thumbnail"]
    });
    let mut who = vec![];
    let mut sub = String::new();
    for field in std::iter::once(&v["subtitle"]).chain(cols.iter().skip(1).map(|col| &col["text"]))
    {
        if !sub.is_empty() {
            sub.push_str(" • ")
        }
        sub.push_str(&text(field));
        for r in field["runs"].as_array().into_iter().flatten() {
            let typ = page(&r["navigationEndpoint"]["browseEndpoint"]);
            let s = r["text"].as_str().unwrap_or("");
            if typ.contains("ARTIST") || typ.contains("USER_CHANNEL") {
                who.push(s)
            }
            if typ.contains("ALBUM") {
                t.album = s.into();
            }
        }
    }
    t.dur = ms(&text(
        &first(
            &v["fixedColumns"],
            "musicResponsiveListItemFixedColumnRenderer",
        )["text"],
    ))
    .or_else(|| sub.split('•').find_map(ms))
    .unwrap_or(0);
    t.artist = if who.is_empty() {
        sub.split('•')
            .map(str::trim)
            .find(|s| {
                !s.is_empty()
                    && !matches!(
                        s.to_lowercase().as_str(),
                        "song" | "video" | "album" | "artist" | "playlist" | "single" | "ep"
                    )
                    && ms(s).is_none()
                    && !is_stat(s)
            })
            .unwrap_or("")
            .into()
    } else {
        who.join(", ")
    };
    Some(t)
}
fn rows(v: &Value) -> Vec<Track> {
    let mut seen = std::collections::HashSet::new();
    all(v, "musicResponsiveListItemRenderer")
        .into_iter()
        .chain(all(v, "musicTwoRowItemRenderer"))
        .filter_map(item)
        .filter(|t| seen.insert(t.id.clone()))
        .collect()
}
fn shelves(v: &Value) -> Shelves {
    all(v, "musicCarouselShelfRenderer")
        .into_iter()
        .filter_map(|s| {
            let title =
                text(&first(&s["header"], "musicCarouselShelfBasicHeaderRenderer")["title"]);
            let list = rows(&s["contents"]);
            (!list.is_empty() && !title.is_empty()).then_some((title, list))
        })
        .collect()
}
pub async fn api(op: &str, mut body: Value) -> Result<Value> {
    body["context"] =
        json!({"client":{"clientName":"WEB_REMIX","clientVersion":"1.20261213.16.00","hl":"en"}});
    let c = catalog::client()?;
    catalog::request(
        c.post(format!(
            "https://music.youtube.com/youtubei/v1/{op}?prettyPrint=false"
        ))
        .header("Origin", "https://music.youtube.com")
        .json(&body),
    )
    .await
}
pub async fn discover() -> Result<Shelves> {
    let (home, new) = tokio::join!(
        api("browse", json!({"browseId":"FEmusic_home"})),
        api("browse", json!({"browseId":"FEmusic_new_releases_albums"}))
    );
    let mut list = home.as_ref().map(shelves).unwrap_or_default();
    if !list
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case("New releases"))
    {
        if let Ok(data) = new {
            let mut latest = rows(&data);
            latest.truncate(24);
            if !latest.is_empty() {
                list.insert(0, ("New releases".into(), latest));
            }
        }
    }
    if list.is_empty() {
        return Err(home.err().unwrap_or("No public Discover shelves available"));
    }
    Ok(list)
}
pub async fn search(
    query: String,
    filter: usize,
    next: Option<String>,
) -> Result<(Vec<Track>, Option<String>)> {
    let mut body = json!({"query":query});
    if let Some(token) = next {
        body = json!({"continuation":token})
    } else if filter != 0 {
        body["params"] = json!(FILTERS[filter].1);
    }
    let v = api("search", body).await?;
    let token = first(&v, "continuationCommand")["token"]
        .as_str()
        .or_else(|| first(&v, "nextContinuationData")["continuation"].as_str())
        .map(String::from);
    let mut out = rows(&v);
    enrich(&mut out).await;
    Ok((out, token))
}

fn apply_detail(t: &mut Track, p: &Value) {
    if t.title == format!("{} · {}", NAMES[YT], t.id) {
        let title = text(&p["title"]);
        if !title.is_empty() {
            t.title = title;
        }
    }
    if t.dur == 0 {
        t.dur = ms(&text(&p["lengthText"])).unwrap_or(0);
    }
    let mut artists = Vec::new();
    for run in p["longBylineText"]["runs"].as_array().into_iter().flatten() {
        let typ = page(&run["navigationEndpoint"]["browseEndpoint"]);
        if let Some(name) = run["text"].as_str() {
            if typ.contains("ALBUM") {
                t.album = name.into();
            } else if typ.contains("ARTIST") && !is_stat(name) {
                artists.push(name);
            }
        }
    }
    if missing_artist(t) {
        t.artist = artists.join(", ");
        if t.artist.is_empty() {
            let byline = text(&p["shortBylineText"]);
            if !is_stat(&byline) {
                t.artist = byline.trim().trim_end_matches(" - Topic").into();
            }
        }
    }
}

pub(super) async fn enrich(out: &mut [Track]) {
    let ids = out
        .iter()
        .filter(|t| t.kind == "track" && (missing_artist(t) || t.dur == 0 || t.album.is_empty()))
        .take(60)
        .map(|t| &t.id)
        .collect::<Vec<_>>();
    if ids.is_empty() {
        return;
    }
    let ask = json!({"videoIds":ids});
    let mut detail = api("music/get_queue", ask.clone()).await;
    if detail.is_err() {
        // Without it, a song has no name to show.
        detail = api("music/get_queue", ask).await;
    }
    if let Ok(detail) = detail {
        for p in all(&detail, "playlistPanelVideoRenderer") {
            if let Some(t) = out.iter_mut().find(|t| p["videoId"] == t.id) {
                apply_detail(t, p);
            }
        }
    }
}

/// A list of YouTube Music: its name, its songs and where it goes on.
pub struct List {
    pub title: String,
    pub cover: String,
    pub rows: Vec<Track>,
    pub next: Option<String>,
}
/// Open an album, a playlist or an artist, or the next page of one.
pub async fn open(id: &str, next: Option<&str>) -> Result<List> {
    let body = match next {
        Some(token) => json!({"continuation": token}),
        None => json!({"browseId": id}),
    };
    let v = api("browse", body).await?;
    let mut rows = rows(&v);
    if rows.iter().any(|t| t.kind == "track" && missing_artist(t)) {
        enrich(&mut rows).await;
    }
    let header = [
        "musicResponsiveHeaderRenderer",
        "musicImmersiveHeaderRenderer",
        "musicDetailHeaderRenderer",
        "musicVisualHeaderRenderer",
    ]
    .into_iter()
    .map(|k| first(&v, k))
    .find(|h| h.is_object())
    .unwrap_or(&Value::Null);
    Ok(List {
        title: text(&header["title"]),
        cover: picture(&header["thumbnail"]),
        next: goes_on(&v, id),
        rows,
    })
}
/// The token for a list's next page. Artist pages have none: their shelves are not lists.
fn goes_on(v: &Value, id: &str) -> Option<String> {
    if id.starts_with("UC") {
        return None;
    }
    let list = [
        "musicPlaylistShelfRenderer",
        "musicPlaylistShelfContinuation",
        "appendContinuationItemsAction",
    ]
    .into_iter()
    .map(|k| first(v, k))
    .find(|l| l.is_object())?;
    let token = first(list, "nextContinuationData")["continuation"].as_str();
    token
        .or_else(|| first(list, "continuationCommand")["token"].as_str())
        .map(String::from)
}
/// A song's album and artist.
pub async fn places(id: &str) -> Result<(Option<Track>, Option<Track>)> {
    let v = api("music/get_queue", json!({"videoIds": [id]})).await?;
    let p = first(&v, "playlistPanelVideoRenderer");
    let (mut album, mut artist) = (None, None);
    for run in p["longBylineText"]["runs"].as_array().into_iter().flatten() {
        let to = &run["navigationEndpoint"]["browseEndpoint"];
        let (typ, id) = (page(to), to["browseId"].as_str().unwrap_or(""));
        let item = |kind: &str| Track {
            service: YT,
            id: id.into(),
            kind: kind.into(),
            title: run["text"].as_str().unwrap_or("").into(),
            ..Track::empty()
        };
        if typ.contains("ALBUM") {
            album = Some(item("album"))
        } else if typ.contains("ARTIST") && artist.is_none() {
            artist = Some(item("artist"))
        }
    }
    Ok((album, artist))
}
/// All songs of a list.
pub async fn songs(id: &str) -> Result<Vec<Track>> {
    let mut list = open(id, None).await?;
    let mut out = std::mem::take(&mut list.rows);
    while let Some(next) = list.next.take().filter(|_| out.len() < 5000) {
        match open(id, Some(&next)).await {
            Ok(l) => list = l,
            Err(_) => break,
        }
        out.append(&mut list.rows);
    }
    Ok(out)
}
fn audio_url(s: &str) -> Option<Url> {
    let url = Url::parse(s).ok()?;
    (url.scheme() == "https"
        && url.port().is_none()
        && url.host_str()?.ends_with(".googlevideo.com")
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}
const STREAM_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const CACHE_TTL: Duration = Duration::from_secs(900);

fn stream_cache(
) -> &'static std::sync::Mutex<std::collections::HashMap<String, (Url, std::time::Instant)>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, (Url, std::time::Instant)>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn cache_get(id: &str) -> Option<Url> {
    let mut map = stream_cache().lock().ok()?;
    let now = std::time::Instant::now();
    if let Some((url, at)) = map.get(id) {
        if now.duration_since(*at) < CACHE_TTL {
            return Some(url.clone());
        }
        map.remove(id);
    }
    None
}

fn cache_put(id: &str, url: &Url) {
    if let Ok(mut map) = stream_cache().lock() {
        if map.len() > 256 {
            let now = std::time::Instant::now();
            map.retain(|_, (_, at)| now.duration_since(*at) < CACHE_TTL);
        }
        map.insert(id.to_owned(), (url.clone(), std::time::Instant::now()));
    }
}

pub fn invalidate_cache(id: &str) {
    if let Ok(mut map) = stream_cache().lock() {
        map.remove(id);
    }
}

fn compatible_audio_mime(mime: &str) -> bool {
    let m = mime.to_ascii_lowercase();
    if !m.starts_with("audio/") {
        return false;
    }
    if ["ec-3", "ac-3", "iamf", "dtsc", "flac", "drc"]
        .iter()
        .any(|bad| m.contains(bad))
    {
        return false;
    }
    if m.starts_with("audio/mp4") {
        return m.contains("mp4a");
    }
    if m.starts_with("audio/webm") {
        return m.contains("opus") || m.contains("vorbis");
    }
    false
}

async fn probe_stream(url: &Url) -> bool {
    let Ok(client) = catalog::client() else {
        return false;
    };
    let Ok(resp) = client
        .get(url.clone())
        .timeout(Duration::from_millis(1500))
        .header(reqwest::header::RANGE, "bytes=0-0")
        .header(reqwest::header::USER_AGENT, STREAM_USER_AGENT)
        .send()
        .await
    else {
        return false;
    };
    matches!(resp.status().as_u16(), 200 | 206)
}

fn is_drc(format: &Value) -> bool {
    let mime = format["mimeType"].as_str().unwrap_or("");
    let track_id = format
        .pointer("/audioTrack/id")
        .and_then(Value::as_str)
        .unwrap_or("");
    mime.to_ascii_lowercase().contains("drc") || track_id.to_ascii_lowercase().contains("drc")
}

const VISIONOS_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

/// Why YouTube gave no sound for a song.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum No {
    /// Not for signed-out listeners, or not in this country.
    Blocked,
    /// YouTube wants to know that a person is asking. Nothing is asked for a while then.
    Robot,
    Failed,
}
pub const ROBOT: &str =
    "YouTube asks for a sign-in to check that you are not a robot. Try again in a few minutes.";
static QUIET: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
/// YouTube asked for that check a moment ago.
pub fn told_to_wait() -> bool {
    let quiet = QUIET.lock().unwrap();
    quiet.is_some_and(|since| since.elapsed() < Duration::from_secs(120))
}
/// What the player's answer says about a song that has no sound.
fn refused(v: &Value) -> No {
    let s = &v["playabilityStatus"];
    let why = s["reason"].as_str().unwrap_or("").to_lowercase();
    match s["status"].as_str() {
        Some("LOGIN_REQUIRED") if why.contains("bot") => No::Robot,
        Some("UNPLAYABLE" | "ERROR") => No::Blocked,
        _ => No::Failed,
    }
}
/// What YouTube's player gets to know about a song: where its sound and its picture are.
async fn player_answer(id: &str) -> std::result::Result<Value, No> {
    if told_to_wait() {
        return Err(No::Robot);
    }
    let client = catalog::client().map_err(|_| No::Failed)?;
    let body = json!({
        "videoId": id,
        "contentCheckOk": true,
        "racyCheckOk": true,
        "context": {
            "client": {
                "clientName": "VISIONOS",
                "clientVersion": "1.02",
                "deviceMake": "Apple",
                "deviceModel": "RealityDevice17,1",
                "userAgent": VISIONOS_UA,
                "osName": "visionOS",
                "osVersion": "26.5.23O471",
                "hl": "en"
            }
        }
    });
    catalog::request(
        client
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .timeout(Duration::from_secs(6))
            .header(reqwest::header::USER_AGENT, VISIONOS_UA)
            .header("X-YouTube-Client-Name", "101")
            .header("X-YouTube-Client-Version", "1.02")
            .json(&body),
    )
    .await
    .map_err(|_| No::Failed)
}
/// The key of a song's picture in the kept addresses.
fn video_key(id: &str) -> String {
    format!("{id} video")
}
/// The best picture up to 480 lines, in a form every system can show.
fn picture_of(v: &Value) -> Option<Url> {
    let formats = v.pointer("/streamingData/adaptiveFormats")?.as_array()?;
    let good = formats.iter().filter(|f| {
        let mime = f["mimeType"].as_str().unwrap_or("").to_ascii_lowercase();
        mime.starts_with("video/")
            && (mime.contains("vp9") || mime.contains("vp09") || mime.contains("avc1"))
            && f["height"].as_u64().is_some_and(|h| (1..=480).contains(&h))
    });
    let mut good: Vec<(u64, bool, Url)> = good
        .filter_map(|f| {
            let webm = f["mimeType"].as_str()?.starts_with("video/webm");
            Some((f["height"].as_u64()?, webm, audio_url(f["url"].as_str()?)?))
        })
        .collect();
    good.sort_by_key(|f| (f.0, f.1));
    Some(good.pop()?.2)
}
/// Where a song's video is.
pub async fn video(id: &str) -> Option<Url> {
    let key = video_key(id);
    if let Some(url) = cache_get(&key) {
        return Some(url);
    }
    let url = picture_of(&player_answer(id).await.ok()?)?;
    cache_put(&key, &url);
    Some(url)
}
async fn player_direct(id: &str) -> std::result::Result<Url, No> {
    let v = player_answer(id).await?;
    if let Some(url) = picture_of(&v) {
        cache_put(&video_key(id), &url)
    }
    let mut formats: Vec<&Value> = v
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|f| {
            f["mimeType"].as_str().is_some_and(compatible_audio_mime)
                && f["url"].as_str().and_then(audio_url).is_some()
        })
        .collect();
    if formats.iter().any(|f| !is_drc(f)) {
        formats.retain(|f| !is_drc(f));
    }
    formats.sort_by_key(|f| {
        let is_webm = f["mimeType"]
            .as_str()
            .is_some_and(|m| m.to_ascii_lowercase().starts_with("audio/webm"));
        std::cmp::Reverse((is_webm, f["bitrate"].as_u64().unwrap_or(0)))
    });
    for f in formats.into_iter().take(2) {
        if let Some(url) = f["url"].as_str().and_then(audio_url) {
            if probe_stream(&url).await {
                return Ok(url);
            }
        }
    }
    let no = refused(&v);
    if no == No::Robot {
        QUIET.lock().unwrap().replace(std::time::Instant::now());
    }
    Err(no)
}

/// A song's sound, asked from YouTube itself: quick, but not every song has it.
pub async fn direct(id: &str) -> std::result::Result<Url, No> {
    if let Some(cached) = cache_get(id) {
        return Ok(cached);
    }
    let url = player_direct(id).await?;
    cache_put(id, &url);
    Ok(url)
}
pub async fn stream(id: &str) -> Option<Url> {
    let track = catalog::track(YT, id)?;
    match direct(id).await {
        Ok(url) => return Some(url),
        // yt-dlp asks the same place, and gets the same answer.
        Err(No::Blocked | No::Robot) => return None,
        Err(No::Failed) => {}
    }
    let url = resolve_format(
        &track,
        "bestaudio[protocol=https][ext=webm]/bestaudio[protocol=https][acodec=opus]/bestaudio[protocol=https]",
    )
    .await?;
    cache_put(id, &url);
    Some(url)
}

pub async fn prefetch(id: String) {
    if cache_get(&id).is_none() {
        let _ = stream(&id).await;
    }
}

pub async fn stream_fallback(id: &str, attempt: u8) -> Option<Url> {
    invalidate_cache(id);
    let track = catalog::track(YT, id)?;
    let format = if attempt <= 1 {
        "bestaudio[protocol=https][ext=m4a]/bestaudio[protocol=https][acodec^=mp4a]/bestaudio[protocol=https]"
    } else {
        "bestaudio[protocol=https][ext=webm]/bestaudio[protocol=https]"
    };
    let url = resolve_format(&track, format).await?;
    cache_put(id, &url);
    Some(url)
}
pub(super) async fn resolve_format(track: &Track, format: &str) -> Option<Url> {
    let track = catalog::track(YT, &track.id)?;
    // Optional local resolver. Never read user configuration, browser cookies or playlists.
    let exe_dir = std::env::current_exe().ok()?;
    let bundled = exe_dir.with_file_name("soranix-yt.pyz");
    #[cfg(not(target_os = "windows"))]
    let mut cmd = if bundled.is_file() && Path::new("/usr/bin/python3").is_file() {
        let mut c = tokio::process::Command::new("/usr/bin/python3");
        c.arg("-I").arg(bundled);
        c
    } else {
        let helper = ["/usr/bin/yt-dlp", "/usr/local/bin/yt-dlp"]
            .into_iter()
            .find(|s| Path::new(s).is_file())?;
        tokio::process::Command::new(helper)
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let bundled_exe = exe_dir.with_file_name("yt-dlp.exe");
        let mut c = if bundled_exe.is_file() {
            tokio::process::Command::new(bundled_exe)
        } else if bundled.is_file() {
            let mut p = tokio::process::Command::new("python");
            p.arg("-I").arg(bundled);
            p
        } else {
            tokio::process::Command::new("yt-dlp")
        };
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };
    cmd.kill_on_drop(true).env_remove("LD_LIBRARY_PATH").args([
        "--ignore-config",
        "--no-plugin-dirs",
        "--no-cache-dir",
        "--no-playlist",
        "--no-warnings",
        "--socket-timeout",
        "8",
        "-f",
        format,
        "--get-url",
        "--",
        track.uri.as_str(),
    ]);
    let out = tokio::time::timeout(Duration::from_secs(24), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    audio_url(std::str::from_utf8(&out.stdout).ok()?.trim())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn album_play_count_is_not_an_artist() {
        let mut song = item(&json!({"playlistItemData":{"videoId":"abcdefghijk"},
            "title":{"simpleText":"Ball Tongue"},"subtitle":{"simpleText":"18M plays • 4:29"}}))
        .unwrap();
        assert_eq!(song.artist, "");
        assert_eq!(song.dur, 269000);
        song.artist = "18M plays".into();
        apply_detail(
            &mut song,
            &json!({"shortBylineText":{"runs":[{"text":"Korn"}]}}),
        );
        assert_eq!(song.artist, "Korn");
        assert!(!is_stat("21 Savage"));
    }
    #[test]
    fn the_video_is_the_best_one_up_to_480_lines() {
        let one = |mime: &str, height: u32| {
            json!({"mimeType": mime, "height": height,
                "url": format!("https://a.googlevideo.com/{height}{}", &mime[6..9])})
        };
        let v = json!({"streamingData": {"adaptiveFormats": [
            {"mimeType": "audio/webm; codecs=\"opus\"", "url": "https://a.googlevideo.com/a"},
            one("video/mp4; codecs=\"avc1.640028\"", 1080),
            one("video/webm; codecs=\"vp9\"", 480),
            one("video/mp4; codecs=\"avc1.4d401f\"", 480),
            one("video/mp4; codecs=\"av01.0.04M.08\"", 480),
            one("video/webm; codecs=\"vp9\"", 360),
        ]}});
        assert_eq!(picture_of(&v).unwrap().path(), "/480web");
        assert_eq!(picture_of(&json!({})), None);
        let elsewhere = json!({"streamingData": {"adaptiveFormats": [{
            "mimeType": "video/mp4; codecs=\"avc1\"", "height": 360, "url": "https://x.example/v"
        }]}});
        assert_eq!(picture_of(&elsewhere), None);
    }
    #[test]
    fn stream_url_cache_roundtrip() {
        let u = Url::parse("https://rr1---sn.googlevideo.com/videoplayback").unwrap();
        cache_put("cachetest01", &u);
        assert_eq!(cache_get("cachetest01"), Some(u));
        invalidate_cache("cachetest01");
        assert!(cache_get("cachetest01").is_none());
    }
    #[test]
    fn compatible_audio_codecs() {
        assert!(compatible_audio_mime(r#"audio/mp4; codecs="mp4a.40.2""#));
        assert!(compatible_audio_mime(r#"audio/webm; codecs="opus""#));
        assert!(!compatible_audio_mime(r#"audio/mp4; codecs="ec-3""#));
        assert!(!compatible_audio_mime(r#"audio/mp4; codecs="ac-3""#));
        assert!(!compatible_audio_mime(r#"audio/mp4; codecs="iamf""#));
    }
    #[test]
    fn parse_catalog() {
        let v = json!({"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":"abcdefghijk"},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Song name"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Artist name • 3:46"}]}}}]}});
        let songs = rows(&v);
        assert_eq!(songs[0].artist, "Artist name");
        assert_eq!(songs[0].dur, 226000);
        assert_eq!(songs[0].service, YT);
        assert!(audio_url("https://googlevideo.com.example.com/file").is_none());
    }
    #[tokio::test]
    #[ignore = "requires live public YouTube Music"]
    async fn public_catalog() {
        let tabs = discover().await.unwrap();
        assert!(!tabs.is_empty());
        let (r, _) = search("bby wow".into(), 0, None).await.unwrap();
        assert!(r.iter().any(|t| t.kind == "track" && !t.cover.is_empty()));
        println!(
            "{} shelves, {} rows, {} durations",
            tabs.len(),
            r.len(),
            r.iter().filter(|t| t.dur > 0).count()
        );
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Bookmark {
    id: String,
    title: String,
    artist: String,
    album: String,
    dur: u64,
}
impl Bookmark {
    pub fn holds(list: &[Self], t: &Track) -> bool {
        list.iter().any(|b| b.id == t.id)
    }
    pub fn repair(list: &mut [Self], track: &Track) {
        for b in list.iter_mut().filter(|b| b.id == track.id) {
            b.title.clone_from(&track.title);
            b.artist.clone_from(&track.artist);
            b.album.clone_from(&track.album);
            b.dur = track.dur;
        }
    }
    pub fn update(list: &mut Vec<Self>, t: &Track, on: bool) {
        if t.service != YT || t.kind != "track" {
            return;
        }
        list.retain(|b| b.id != t.id);
        if on {
            list.insert(
                0,
                Self {
                    id: t.id.clone(),
                    title: t.title.clone(),
                    artist: t.artist.clone(),
                    album: t.album.clone(),
                    dur: t.dur,
                },
            )
        }
    }
    pub fn track(&self) -> Option<Track> {
        Some(Track {
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            dur: self.dur,
            ..catalog::track(YT, &self.id)?
        })
    }
}

pub(super) async fn related(id: String) -> Result<Vec<Track>> {
    let v = api(
        "next",
        json!({"videoId":id,"playlistId":format!("RDAMVM{id}"),"isAudioOnly":true}),
    )
    .await?;
    let mut seen = std::collections::HashSet::from([id]);
    Ok(all(&v, "playlistPanelVideoRenderer")
        .into_iter()
        .filter_map(|v| {
            let id = v["videoId"].as_str()?;
            if !seen.insert(id.to_string()) {
                return None;
            }
            Some(Track {
                title: text(&v["title"]),
                artist: text(&v["shortBylineText"]),
                dur: ms(&text(&v["lengthText"])).unwrap_or_default(),
                cover: picture(v),
                ..catalog::track(YT, id)?
            })
        })
        .take(25)
        .collect())
}

pub async fn lyrics(id: &str) -> Option<String> {
    let v = api("next", json!({"videoId":id,"isAudioOnly":true}))
        .await
        .ok()?;
    let tab = all(&v, "tabRenderer")
        .into_iter()
        .find(|t| t["title"] == "Lyrics")?;
    let page = tab.pointer("/endpoint/browseEndpoint/browseId")?.as_str()?;
    let v = api("browse", json!({"browseId":page})).await.ok()?;
    Some(text(
        &first(&v, "musicDescriptionShelfRenderer")["description"],
    ))
}
#[test]
fn reasons_without_sound() {
    let say = |status: &str, reason: &str| {
        refused(&json!({"playabilityStatus": {"status": status, "reason": reason}}))
    };
    let robot = "Sign in to confirm you\u{2019}re not a bot";
    assert_eq!(say("LOGIN_REQUIRED", robot), No::Robot);
    assert_eq!(
        say("LOGIN_REQUIRED", "Sign in to confirm your age"),
        No::Failed
    );
    assert_eq!(
        say("UNPLAYABLE", "This video is not available"),
        No::Blocked
    );
    assert_eq!(say("OK", ""), No::Failed);
}
