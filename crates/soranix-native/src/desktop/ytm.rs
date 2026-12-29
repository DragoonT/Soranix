// YouTube Music catalog and playback. Only renderer fields are read, no scripts.
// Pages are opened as the user after a sign-in (`yt_login`); all else is asked signed out.
use super::*;
use std::future::Future;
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
pub(super) fn trusted_image_url(s: &str) -> bool {
    Url::parse(s).is_ok_and(|u| {
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.host_str().is_some_and(|h| {
                !h.starts_with('.')
                    && [".ytimg.com", ".googleusercontent.com", ".ggpht.com"]
                        .iter()
                        .any(|end| h.ends_with(end))
            })
    })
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
        .filter(|s| trusted_image_url(s))
        .unwrap_or("")
        .to_owned()
}
/// The same cover, big enough for Now Playing: lists get a small one. (`=w226-h226-l90-rj`)
pub fn large_cover(address: &str) -> Option<String> {
    let (picture, size) = address.rsplit_once('=')?;
    let host = Url::parse(address).ok()?.host_str()?.to_owned();
    let ours = host.ends_with(".googleusercontent.com") || host.ends_with(".ggpht.com");
    let side: u32 = size.strip_prefix('w')?.split_once("-h")?.0.parse().ok()?;
    (ours && side < 800).then(|| format!("{picture}=w800-h800-l90-rj"))
}
#[test]
fn now_playing_gets_a_large_cover() {
    let large = |a: &str| large_cover(a);
    assert_eq!(
        large("https://lh3.googleusercontent.com/abc=w226-h226-l90-rj").as_deref(),
        Some("https://lh3.googleusercontent.com/abc=w800-h800-l90-rj")
    );
    for same in ["https://lh3.googleusercontent.com/abc=w1200-h1200", "https://i.ytimg.com/vi/x/mqdefault.jpg?a=w1-h1", ""] {
        assert_eq!(large(same), None)
    }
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

/// What YouTube Music has a row for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Song,
    /// From the musicians themselves.
    Video,
    /// Put up by somebody else.
    Fan,
    /// A podcast, or a video that is wanted as it is.
    Other,
}
type Known<T> = std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, T>>>;
static KINDS: Known<Kind> = Known::new(Default::default);
/// The songs that were found for videos; None: there is none.
static SONGS: Known<Option<Track>> = Known::new(Default::default);
/// The videos those songs were found for.
static VIDEOS: Known<String> = Known::new(Default::default);
/// The ones YouTube shows only to grown-ups who are signed in.
static ADULT: Known<()> = Known::new(Default::default);
/// The songs of the last searches.
static SEEN: std::sync::Mutex<Vec<Track>> = std::sync::Mutex::new(vec![]);
fn only_songs(mut list: Vec<Track>) -> Vec<Track> {
    list.retain(|s| s.kind == "track" && kind(&s.id) == Some(Kind::Song));
    list
}
fn note(id: &str, v: &Value) {
    let kind = match first(v, "musicVideoType").as_str() {
        Some("MUSIC_VIDEO_TYPE_ATV") => Kind::Song,
        Some("MUSIC_VIDEO_TYPE_OMV" | "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC") => Kind::Video,
        Some("MUSIC_VIDEO_TYPE_UGC") => Kind::Fan,
        Some(_) => Kind::Other,
        None => return,
    };
    KINDS.lock().unwrap().insert(id.into(), kind);
}
fn kind(id: &str) -> Option<Kind> {
    KINDS.lock().unwrap().get(id).copied()
}
/// This video is wanted itself, not the song in it.
pub fn as_it_is(id: &str) {
    KINDS.lock().unwrap().insert(id.into(), Kind::Other);
}
/// The user picked this video, not its song.
pub fn itself(id: &str) -> bool {
    kind(id) == Some(Kind::Other)
}
/// What to call it; nothing when nobody said what it is.
pub fn kind_name(id: &str) -> &'static str {
    match kind(id) {
        Some(Kind::Song) => "Song",
        Some(Kind::Video) => "Music video",
        Some(Kind::Fan) => "Video",
        _ => "",
    }
}
/// The videos this song is played for.
pub fn asked_as(id: &str) -> Vec<String> {
    let songs = SONGS.lock().unwrap();
    let mine = songs.iter().filter(|(_, s)| s.as_ref().is_some_and(|s| s.id == id));
    mine.map(|(asked, _)| asked.clone()).collect()
}
pub fn for_adults(id: &str) -> bool {
    ADULT.lock().unwrap().contains_key(id)
}
const ADS: [&str; 23] = [
    "official", "oficial", "music", "video", "videoclip", "clip", "audio", "lyric", "lyrics",
    "letra", "visualizer", "visualiser", "hd", "hq", "4k", "uhd", "mv", "m", "v", "explicit",
    "with", "remastered", "remaster",
];
/// A video's title without "(Official Video)" and who else sings. What makes it another version,
/// like "live" or "slowed", stays.
fn plain_title(title: &str) -> String {
    let words = |s: &str| catalog::normalize_match_text(s);
    let empty = |s: &str| {
        let s = words(s);
        let with = ["feat ", "ft ", "featuring ", "prod "].iter().any(|w| s.starts_with(w));
        let ad = |w: &str| ADS.contains(&w);
        with || s.split(' ').any(ad)
            && s.split(' ').all(|w| ad(w) || w.chars().all(|c| c.is_ascii_digit()))
    };
    let mut out = String::new();
    let mut rest = title;
    while let Some(i) = rest.find(['(', '[', '【']) {
        let Some(n) = rest[i..].find([')', ']', '】']) else {
            break;
        };
        let end = i + n + rest[i + n..].chars().next().map_or(1, char::len_utf8);
        let open = rest[i..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&rest[..i]);
        if !empty(&rest[i + open..i + n]) {
            out.push_str(&rest[i..end])
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    let parts: Vec<&str> = out.split(" | ").filter(|p| !empty(p)).collect();
    let mut out = parts.join(" | ");
    for with in [" feat. ", " ft. ", " feat ", " ft ", " Feat. ", " Ft. ", " FT. "] {
        if let Some(i) = out.find(with) {
            let ends = [" - ", " (", " ["].iter().filter_map(|e| out[i + 1..].find(e));
            let end = ends.min().map_or(out.len(), |n| i + 1 + n);
            out.replace_range(i..end, "")
        }
    }
    let low = out.to_ascii_lowercase();
    for ad in [" official music video", " official video", " official audio", " official lyric video"] {
        if low.ends_with(ad) {
            out.truncate(out.len() - ad.len())
        }
    }
    out.trim().to_owned()
}
/// Who may have made what, as far as a video's title says: "Queen - Bohemian Rhapsody".
fn names(t: &Track) -> Vec<(String, String)> {
    let title = plain_title(&t.title);
    let mut out = vec![];
    for dash in [" - ", " – ", " — "] {
        if let Some((a, b)) = title.split_once(dash) {
            out.push((a.trim().into(), b.trim().into()));
            if same_artist(b, &t.artist) {
                out.push((b.trim().into(), a.trim().into()))
            }
            break;
        }
    }
    out.push((t.artist.clone(), title));
    out
}
/// A video under the names its song has.
pub fn named(t: &Track) -> Track {
    let mut t = t.clone();
    if let Some((artist, title)) = names(&t).into_iter().next() {
        (t.artist, t.title) = (artist, title)
    }
    t
}
fn same_artist(a: &str, b: &str) -> bool {
    let each = |s: &str| -> Vec<String> {
        s.to_lowercase()
            .replace(" feat. ", ",")
            .replace(" ft. ", ",")
            .replace(" x ", ",")
            .replace(" and ", ",")
            .split([',', '&'])
            .map(|s| {
                let s = catalog::normalize_match_text(s).replace(' ', "");
                let s = s.trim_end_matches("topic").trim_end_matches("vevo");
                s.trim_end_matches("official").to_owned()
            })
            .filter(|s| !s.is_empty())
            .collect()
    };
    let b = each(b);
    each(a).iter().any(|a| b.contains(a))
}
/// The song that a video has, if one of these is surely the same.
fn same_song<'a>(t: &Track, kind: Kind, songs: &'a [Track]) -> Option<&'a Track> {
    let title = |s: &str| catalog::normalize_match_text(s);
    let names = names(t);
    songs.iter().find(|s| {
        let theirs = title(&plain_title(&s.title));
        // The musicians' own video may have a long beginning, and other musicians play a cover.
        // Somebody else's with another length is another version, whatever its title says.
        let long = match kind {
            Kind::Video => same_artist(&t.artist, &s.artist),
            _ => t.dur > 0 && s.dur > 0 && t.dur.abs_diff(s.dur) <= 12_000,
        };
        long && !theirs.is_empty()
            && names
                .iter()
                .any(|(a, n)| title(n) == theirs && same_artist(a, &s.artist))
    })
}
/// YouTube Music's own recording of the song in a video.
async fn as_song(t: &Track) -> Option<Track> {
    if t.dur > 15 * 60_000 || t.title.is_empty() || missing_artist(t) {
        return None;
    }
    if let Some(found) = SONGS.lock().unwrap().get(&t.id) {
        return found.clone();
    }
    if kind(&t.id).is_none() {
        // (from a list that was kept)
        let v = api("music/get_queue", json!({"videoIds": [t.id]})).await.ok()?;
        note(&t.id, &v)
    }
    let kind = kind(&t.id).filter(|k| matches!(k, Kind::Video | Kind::Fan))?;
    let seen = same_song(t, kind, &SEEN.lock().unwrap()).cloned();
    if let Some(s) = seen {
        // It was in the same list, no need to ask.
        VIDEOS.lock().unwrap().insert(s.id.clone(), t.id.clone());
        return Some(s);
    }
    let name = named(t);
    let ask = json!({"query": format!("{} {}", name.artist, name.title), "params": FILTERS[1].1});
    let v = api("search", ask).await.ok()?;
    let found = same_song(t, kind, &only_songs(rows(&v))).cloned();
    if let Some(s) = &found {
        VIDEOS.lock().unwrap().insert(s.id.clone(), t.id.clone());
    }
    SONGS.lock().unwrap().insert(t.id.clone(), found.clone());
    found
}
/// Songs that have no music video.
static NO_VIDEO: Known<()> = Known::new(Default::default);
/// The music video of this song, if one of these is surely it: the musicians' own, or else
/// somebody's upload of the same length.
fn video_for<'a>(t: &Track, list: &'a [Track]) -> Option<&'a Track> {
    const OTHER: [&str; 17] = [
        "live", "remix", "cover", "acoustic", "slowed", "sped", "karaoke", "instrumental",
        "behind", "making", "teaser", "trailer", "reaction", "nightcore", "reverb", "tutorial",
        "loop",
    ];
    let words = |s: &str| catalog::normalize_match_text(s);
    let (title, whole) = (words(&plain_title(&t.title)), words(&t.title));
    if title.is_empty() {
        return None;
    }
    let has = |text: &str, part: &str| format!(" {text} ").contains(&format!(" {part} "));
    let same = |v: &Track| {
        names(v)
            .iter()
            .any(|(a, n)| words(n) == title && same_artist(a, &t.artist))
    };
    // ("Artist - Song | something of their own")
    let near = |v: &Track| {
        let theirs = words(&v.title);
        same_artist(&v.artist, &t.artist)
            && has(&theirs, &title)
            && !OTHER.iter().any(|w| has(&theirs, w) && !has(&whole, w))
    };
    let of = |k: Kind| list.iter().filter(move |v| v.kind == "track" && kind(&v.id) == Some(k));
    let long = |v: &&Track| t.dur > 0 && v.dur > 0 && t.dur.abs_diff(v.dur) <= 12_000;
    of(Kind::Video)
        .find(|v| same(v))
        .or_else(|| of(Kind::Video).find(|v| near(v)))
        .or_else(|| of(Kind::Fan).filter(long).find(|v| same(v)))
}
/// What to play for a song while its video is shown: the id of its music video, or its own if
/// it is one. None: it has none.
pub async fn movie(t: &Track) -> Option<String> {
    if t.exact_video {
        return Some(t.id.clone());
    }
    if kind(&t.id).is_none() {
        // (from a list that was kept)
        if let Ok(v) = api("music/get_queue", json!({"videoIds": [t.id]})).await {
            note(&t.id, &v)
        }
    }
    if matches!(kind(&t.id), Some(Kind::Video | Kind::Fan | Kind::Other)) {
        return Some(t.id.clone());
    }
    if let Some(id) = VIDEOS.lock().unwrap().get(&t.id) {
        return Some(id.clone());
    }
    if NO_VIDEO.lock().unwrap().contains_key(&t.id) || t.title.is_empty() || missing_artist(t) {
        return None;
    }
    let ask = json!({"query": format!("{} {}", t.title, t.artist), "params": FILTERS[2].1});
    let v = api("search", ask).await.ok()?;
    let found = video_for(t, &rows(&v)).map(|v| v.id.clone());
    match &found {
        Some(id) => VIDEOS.lock().unwrap().insert(t.id.clone(), id.clone()).is_some(),
        None => NO_VIDEO.lock().unwrap().insert(t.id.clone(), ()).is_some(),
    };
    found
}
/// The music video of a song and where its sound is.
pub async fn movie_sound(t: &Track) -> Option<(String, Url)> {
    let id = movie(t).await?;
    if cache_get(&id).is_none() {
        // Both at once: the picture is wanted right after.
        if let Ok(v) = player_answer(&id).await {
            keep_picture(&id, &v);
            if let (Ok(url), _) = tokio::join!(sound_of(&v), video(&id)) {
                cache_put(&id, &url)
            }
        }
    }
    let url = stream(&id).await?;
    Some((id, url))
}
/// Where the sound of a row is. A video gives way to the song it was made for.
pub async fn play(t: &mut Track) -> Option<Url> {
    if t.exact_video {
        return stream(&t.id).await;
    }
    let song = match kind(&t.id) {
        Some(Kind::Song | Kind::Other) => None,
        Some(Kind::Video) => as_song(t).await,
        // Most of these have none, so nobody waits for the answer.
        _ => tokio::join!(as_song(t), direct(&t.id)).0,
    };
    if let Some(song) = song {
        if let Ok(url) = direct(&song.id).await {
            *t = song;
            return Some(url);
        }
    }
    stream(&t.id).await
}

fn mix_id(id: &str) -> Option<&str> {
    let tail = id.strip_prefix("RD")?;
    (!tail.is_empty() && id.len() <= 80
        && tail.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
        .then_some(id)
}

fn mix_in(card: &Value) -> Option<String> {
    let nav = &card["navigationEndpoint"];
    let watch = &nav["watchEndpoint"];
    if watch["videoId"].is_string() || card["playlistItemData"]["videoId"].is_string() {
        return None;
    }
    let id = nav["watchPlaylistEndpoint"]["playlistId"].as_str()
        .or_else(|| watch["playlistId"].as_str())
        .or_else(|| first(&card["title"], "watchPlaylistEndpoint")["playlistId"].as_str())
        .or_else(|| first(&card["overlay"], "watchPlaylistEndpoint")["playlistId"].as_str())?;
    Some(format!("VL{}", mix_id(id)?))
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
    } else if let Some(id) = mix_in(v) {
        Track { service: YT, id, kind: "playlist".into(), ..Track::empty() }
    } else {
        let id = v["playlistItemData"]["videoId"]
            .as_str()
            .or_else(|| nav["watchEndpoint"]["videoId"].as_str())
            .or_else(|| first(&v["overlay"], "watchEndpoint")["videoId"].as_str())
            .or_else(|| first(&v["flexColumns"], "watchEndpoint")["videoId"].as_str())?;
        note(id, v);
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
    rows_with_entries(v, false)
}

fn rows_with_entries(v: &Value, own: bool) -> Vec<Track> {
    let mut seen = std::collections::HashSet::new();
    let mut rows: Vec<Track> = all(v, "musicResponsiveListItemRenderer")
        .into_iter()
        .chain(all(v, "musicTwoRowItemRenderer"))
        .filter_map(|r| {
            let mut t = item(r)?;
            // (only one's own playlist can be deleted)
            t.mine = t.kind == "playlist" && first(&r["menu"], "deletePlaylistEndpoint").is_object();
            // Distinct playlist entries can point to the same recording.
            if own && t.kind == "track" {
                let edit = || first(&r["menu"], "playlistEditEndpoint")["actions"][0]["setVideoId"].as_str();
                if let Some(name) = r["playlistItemData"]["playlistSetVideoId"].as_str().or_else(edit) {
                    t.spot = Some(reorder::Spot::Name(name.into()));
                    return Some(t);
                }
            }
            seen.insert(t.id.clone()).then_some(t)
        })
        .collect();
    reorder::no_twins(&mut rows);
    rows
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
pub fn as_web(mut body: Value) -> Value {
    body["context"] =
        json!({"client":{"clientName":"WEB_REMIX","clientVersion":"1.20261213.16.00","hl":"en"}});
    body
}
pub fn account_name(menu: &Value) -> Option<String> {
    let name = text(&first(menu, "activeAccountHeaderRenderer")["accountName"]);
    (!name.is_empty()).then_some(name)
}
pub const PLAYLISTS: &str = "FEmusic_liked_playlists";
pub const ALBUMS: &str = "FEmusic_liked_albums";
pub const LIKED: &str = "VLLM";
/// Pages that only the user has.
fn own(body: &Value) -> bool {
    let id = body["browseId"].as_str();
    body["continuation"].is_string() || matches!(id, Some(PLAYLISTS | ALBUMS | LIKED))
}
/// All playlists or albums in the user's library.
pub async fn library(what: &str) -> Result<Vec<Track>> {
    let first = api("browse", json!({"browseId": what})).await?;
    Ok(library_with(what, first, |token| async move {
        api("browse", json!({"continuation": token})).await
    })
    .await)
}
async fn library_with<F>(what: &str, mut v: Value, mut page: impl FnMut(String) -> F) -> Vec<Track>
where
    F: Future<Output = Result<Value>>,
{
    let mut out: Vec<Track> = vec![];
    let mut seen_tokens = std::collections::HashSet::new();
    for _ in 0..40 {
        out.extend(library_rows(&v, what));
        let Some(token) = grid_goes_on(&v).filter(|t| !t.is_empty() && seen_tokens.insert(t.clone()))
        else {
            break;
        };
        v = match page(token).await {
            Ok(v) => v,
            Err(_) => break,
        };
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|t| seen.insert(t.id.clone()));
    out
}
#[tokio::test]
async fn a_repeated_library_continuation_is_not_requested_again() {
    let page = |id: &str, title: &str, token: Option<&str>| {
        let mut grid = json!({
            "items": [{
                "musicTwoRowItemRenderer": {
                    "title": {"runs": [{"text": title}]},
                    "navigationEndpoint": {"browseEndpoint": {
                        "browseId": id,
                        "browseEndpointContextSupportedConfigs": {
                            "browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_PLAYLIST"}
                        }
                    }}
                }
            }]
        });
        if let Some(token) = token {
            grid["continuations"] = json!([{"nextContinuationData": {"continuation": token}}]);
        }
        json!({"contents": {"gridRenderer": grid}})
    };
    let mut asked = Vec::new();
    let rows = library_with(PLAYLISTS, page("VLPL1", "First", Some("again")), |token| {
        asked.push(token);
        let next = (asked.len() < 3).then_some("again");
        std::future::ready(Ok(page("VLPL2", "Second", next)))
    })
    .await;
    assert_eq!(asked, ["again"]);
    assert_eq!(
        rows.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(),
        ["First", "Second"]
    );
}
fn library_rows(v: &Value, what: &str) -> Vec<Track> {
    let mut list = rows(v);
    // (liked songs have their own place, and "SE" holds podcasts)
    list.retain(|t| match what {
        PLAYLISTS => t.kind == "playlist" && t.id.starts_with("VL") && t.id != LIKED && t.id != "VLSE",
        _ => t.kind == "album",
    });
    list
}
fn grid_goes_on(v: &Value) -> Option<String> {
    let grid = ["gridRenderer", "gridContinuation", "appendContinuationItemsAction"]
        .into_iter()
        .map(|k| first(v, k))
        .find(|g| g.is_object())?;
    let token = first(grid, "nextContinuationData")["continuation"].as_str();
    token
        .or_else(|| first(grid, "continuationCommand")["token"].as_str())
        .map(String::from)
}
/// How many seconds an answer stays good. None: it isn't kept.
fn good_for(op: &str, body: &Value) -> Option<u64> {
    use cache::{HOUR, SHORT};
    match (op, body["browseId"].as_str()) {
        ("browse", _) if own(body) => None,
        ("browse", Some(id)) if id.starts_with("MPRE") => Some(7 * 24 * HOUR),
        ("browse", Some(id)) if id.starts_with("UC") => Some(24 * HOUR),
        ("browse", Some(id)) if id.starts_with("FEmusic_") => Some(3 * HOUR),
        ("browse", Some(_)) => Some(SHORT),
        ("search", _) => Some(3 * HOUR),
        // The names, artists and lengths of songs.
        ("music/get_queue", _) => Some(7 * 24 * HOUR),
        _ => None,
    }
}
#[test]
fn only_what_stays_the_same_is_kept_long() {
    let good = |id: &str| good_for("browse", &json!({"browseId": id}));
    assert_eq!([good(PLAYLISTS), good(ALBUMS), good(LIKED)], [None; 3]);
    assert!(good("MPREb_x") > good("UCx") && good("UCx") > good("FEmusic_home"));
    assert_eq!(good("VLPLx"), Some(600));
    assert_eq!(good_for("browse", &json!({"continuation": "x"})), None);
    assert_eq!(good_for("player", &json!({})), None);
}
/// Asks YouTube Music, or takes the answer from before.
pub async fn api(op: &str, body: Value) -> Result<Value> {
    let Some(good) = good_for(op, &body) else {
        return ask(op, body).await;
    };
    let (store, key) = (cache::store(), format!("{op} {body}"));
    if let Some(v) = store.get(YT, &key, good) {
        return Ok(v);
    }
    let era = store.era();
    let mut v = ask(op, body).await?;
    // (who asked is not kept)
    if let Some(v) = v.as_object_mut() {
        v.remove("responseContext");
    }
    store.put(YT, &key, &v, era);
    Ok(v)
}
async fn ask(op: &str, body: Value) -> Result<Value> {
    let body = as_web(body);
    if op == "browse" {
        match yt_login::ask(op, &body).await {
            Some(Err(e)) if own(&body) => return Err(e),
            Some(Ok(v)) => return Ok(v),
            // (everybody can see the other pages)
            _ => {}
        }
    }
    let c = catalog::client()?;
    let answer = catalog::request(
        c.post(format!(
            "https://music.youtube.com/youtubei/v1/{op}?prettyPrint=false"
        ))
        .header("Origin", "https://music.youtube.com")
        .json(&body),
    )
    .await?;
    keep_visitor(&answer);
    Ok(answer)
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
    } else if let Some((_, params)) = FILTERS.get(filter).filter(|_| filter != 0) {
        body["params"] = json!(params);
    }
    let v = api("search", body).await?;
    let token = first(&v, "continuationCommand")["token"]
        .as_str()
        .or_else(|| first(&v, "nextContinuationData")["continuation"].as_str())
        .map(String::from);
    let mut out = rows(&v);
    match filter {
        0 => songs_first(&v, &mut out),
        // Who looks for videos wants them.
        2 => out.iter().for_each(|t| as_it_is(&t.id)),
        _ => {}
    }
    enrich(&mut out).await;
    if let Ok(mut seen) = SEEN.lock() {
        seen.splice(0..0, only_songs(out.clone()));
        seen.truncate(200)
    }
    Ok((out, token))
}

/// The best answer has a card of its own. YouTube Music lists live versions, remixes and other
/// people's videos right below it, and the songs after them.
fn songs_first(v: &Value, out: &mut Vec<Track>) {
    let card = first(v, "musicCardShelfRenderer");
    let best = item(&json!({
        "title": card["title"],
        "subtitle": card["subtitle"],
        "navigationEndpoint": card["title"]["runs"][0]["navigationEndpoint"],
        "thumbnailRenderer": card["thumbnail"],
    }));
    if let Some(best) = best {
        out.retain(|t| t.id != best.id);
        out.insert(0, best)
    }
    out.sort_by_key(|t| match kind(&t.id) {
        Some(Kind::Video) => 1,
        Some(Kind::Fan | Kind::Other) => 2,
        _ => 0,
    });
    // The best answer is the video of a song: then it is the song.
    let video = |t: &Track| t.kind == "track" && kind(&t.id) != Some(Kind::Song);
    if item_id(card).is_some_and(|id| out.iter().any(|t| t.id == id && video(t))) {
        if let Some(i) = out.iter().position(|t| kind(&t.id) == Some(Kind::Song)) {
            let song = out.remove(i);
            out.insert(0, song)
        }
    }
}

fn item_id(card: &Value) -> Option<&str> {
    first(&card["title"], "watchEndpoint")["videoId"].as_str()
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
                if kind(&t.id).is_none() {
                    note(&t.id, p)
                }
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
    if let Some(mix) = id.strip_prefix("VL").and_then(mix_id) {
        let body = json!({"playlistId": mix, "isAudioOnly": true});
        let reply = match yt_login::ask("next", &as_web(body.clone())).await {
            Some(reply) => reply,
            None => api("next", body).await,
        }?;
        return mix_list(&reply);
    }
    let body = match next {
        Some(token) => json!({"continuation": token}),
        None => json!({"browseId": id}),
    };
    let v = api("browse", body).await?;
    let own = first(&v, "musicEditablePlaylistDetailHeaderRenderer").is_object();
    let mut rows = rows_with_entries(&v, own || next.is_some());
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

fn panel_song(row: &Value) -> Option<Track> {
    let id = row["videoId"].as_str()?;
    let t = catalog::track(YT, id)?;
    note(id, row);
    Some(Track {
        title: text(&row["title"]),
        artist: text(&row["shortBylineText"]),
        dur: ms(&text(&row["lengthText"])).unwrap_or_default(),
        cover: picture(row),
        ..t
    })
}

fn mix_list(v: &Value) -> Result<List> {
    let panel = first(v, "playlistPanelRenderer");
    let rows: Vec<_> = panel["contents"].as_array().into_iter().flatten()
        .filter_map(|item| {
            item.get("playlistPanelVideoRenderer").or_else(|| {
                item["playlistPanelVideoWrapperRenderer"]["primaryRenderer"]
                    .get("playlistPanelVideoRenderer")
            })
        })
        .filter_map(panel_song)
        .collect();
    if rows.is_empty() {
        return Err("This mix is empty or unavailable.");
    }
    Ok(List {
        title: panel["title"].as_str().map_or_else(|| text(&panel["title"]), str::to_owned),
        cover: rows[0].cover.clone(),
        rows,
        // A generated mix can keep going. Open the songs supplied with the first page.
        next: None,
    })
}

#[test]
fn existing_youtube_pages_keep_automatic_mix_cards() {
    let wrap = |title: &str, nav: Value| json!({"musicTwoRowItemRenderer": {
        "title": {"runs": [{"text": title}]}, "navigationEndpoint": nav
    }});
    let cards = [
        wrap("An automatic mix", json!({"watchPlaylistEndpoint": {"playlistId": "RDTMAK5_demo"}})),
        wrap("The same mix", json!({"browseEndpoint": {"browseId": "VLRDTMAK5_demo"}})),
        wrap("Listener's list", json!({"browseEndpoint": {"browseId": "VLPL_demo"}})),
        wrap("Just a song", json!({"watchEndpoint": {"videoId": "mixtrack010", "playlistId": "RDdemo"}})),
        wrap("Bad mix", json!({"watchPlaylistEndpoint": {"playlistId": "RD/unexpected"}})),
    ];
    let body = json!({"musicCarouselShelfRenderer": {
        "header": {"musicCarouselShelfBasicHeaderRenderer": {"title": {"simpleText": "For you"}}},
        "contents": cards
    }});
    let home = shelves(&body);
    assert_eq!(home.len(), 1);
    let titles: Vec<_> = home[0].1.iter().map(|t| (t.kind.as_str(), t.title.as_str())).collect();
    assert_eq!(titles, [
        ("playlist", "An automatic mix"), ("playlist", "Listener's list"), ("track", "Just a song")
    ]);
    let kept = library_rows(&body, PLAYLISTS);
    assert_eq!(kept.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["VLRDTMAK5_demo", "VLPL_demo"]);

    let opened = mix_list(&json!({"playlistPanelRenderer": {
        "title": "An automatic mix",
        "contents": [
            {"playlistPanelVideoRenderer": {"videoId": "mixtrack011", "title": {"simpleText": "First"}}},
            {"playlistPanelVideoRenderer": {"videoId": "mixtrack012", "title": {"simpleText": "Second"}}},
            {"automixPlaylistVideoRenderer": {"playlistId": "RDnext"}}
        ],
        "continuations": [{"nextContinuationData": {"continuation": "more"}}]
    }})).unwrap();
    assert_eq!(opened.title, "An automatic mix");
    assert_eq!(opened.rows.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["First", "Second"]);
    assert!(opened.next.is_none());
    assert!(mix_list(&Value::Null).is_err());
}

#[test]
fn a_mix_uses_the_primary_song_from_each_queue_row() {
    let row = |id| json!({"playlistPanelVideoRenderer": {"videoId": id}});
    let body = json!({"playlistPanelRenderer": {"contents": [
        row("mixtrack021"),
        {"playlistPanelVideoWrapperRenderer": {
            "primaryRenderer": row("mixtrack022"),
            "counterpart": [{"counterpartRenderer": row("mixtrack023")}]
        }},
        row("mixtrack024")
    ]}});
    let list = mix_list(&body).unwrap();
    assert_eq!(list.rows.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), [
        "mixtrack021", "mixtrack022", "mixtrack024"
    ]);
}
/// The thumb the account has on a song, in the page of that song.
pub fn thumb_in(v: &Value, id: &str) -> yt_thumbs::Thumb {
    let buttons = all(v, "likeButtonRenderer");
    let own = buttons.iter().find(|b| b["target"]["videoId"] == id);
    match own.and_then(|b| b["likeStatus"].as_str()) {
        Some("LIKE") => yt_thumbs::Thumb::Up,
        Some("DISLIKE") => yt_thumbs::Thumb::Down,
        _ => yt_thumbs::Thumb::None,
    }
}
/// A list changed: what was kept of it is old.
pub fn forget_list(id: &str) {
    cache::store().forget_one(YT, &format!("browse {}", json!({"browseId": id})));
}
/// Puts songs of the user's own playlist in another place.
pub async fn rearrange(id: &str, way: reorder::Way) -> Result<()> {
    let body = as_web(rearranging(id, way).ok_or("YouTube Music could not move this")?);
    let v = match yt_login::ask("browse/edit_playlist", &body).await {
        Some(v) => v?,
        None => return Err("Sign in to YouTube Music first"),
    };
    forget_list(id);
    if v["status"] == "STATUS_SUCCEEDED" {
        Ok(())
    } else {
        Err("YouTube Music did not save the new order")
    }
}
fn rearranging(id: &str, way: reorder::Way) -> Option<Value> {
    use reorder::Way;
    let go = |name: &String, next: Option<&String>| {
        let mut a = json!({"action": "ACTION_MOVE_VIDEO_BEFORE", "setVideoId": name});
        if let Some(next) = next {
            a["movedSetVideoIdSuccessor"] = json!(next)
        }
        a
    };
    let actions: Vec<Value> = match &way {
        Way::Names(names, next) => names.iter().map(|n| go(n, next.as_ref())).collect(),
        // (in front of the last one that is known, then that one in front of them)
        Way::Behind(names, last) => {
            let mut all: Vec<_> = names.iter().map(|n| go(n, Some(last))).collect();
            all.push(go(last, names.first()));
            all
        }
        _ => return None,
    };
    let list = id.strip_prefix("VL").unwrap_or(id);
    Some(json!({"playlistId": list, "actions": actions}))
}
#[test]
fn only_the_users_own_lists_can_be_rearranged() {
    let row = |id: &str, name: &str| {
        json!({"musicResponsiveListItemRenderer": {
            "playlistItemData": {"videoId": id, "playlistSetVideoId": name},
            "flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": id}]}}}]}})
    };
    let v = json!({"contents": [
        row("aaaaaaaaaaa", "N1"),
        row("bbbbbbbbbbb", "N2"),
        row("aaaaaaaaaaa", "N3"),
        row("aaaaaaaaaaa", "N1")
    ]});
    assert!(rows_with_entries(&v, false).iter().all(|t| t.spot.is_none()));
    let list = rows_with_entries(&v, true);
    let names: Vec<_> = list.iter().map(|t| t.spot.clone()).collect();
    assert_eq!(names, ["N1", "N2", "N3"].map(|n| Some(reorder::Spot::Name(n.into()))));
    let ask = |w| rearranging("VLPLx", w).unwrap();
    let n = |s: &str| s.to_owned();
    assert_eq!(ask(reorder::Way::Names(vec![n("N2")], Some(n("N1")))), json!({"playlistId": "PLx", "actions": [
        {"action": "ACTION_MOVE_VIDEO_BEFORE", "setVideoId": "N2", "movedSetVideoIdSuccessor": "N1"}]}));
    assert_eq!(ask(reorder::Way::Names(vec![n("N1")], None))["actions"][0]["movedSetVideoIdSuccessor"], Value::Null);
    let behind = ask(reorder::Way::Behind(vec![n("N1"), n("N2")], n("N9")));
    assert_eq!(behind["actions"][2], json!({
        "action": "ACTION_MOVE_VIDEO_BEFORE", "setVideoId": "N9", "movedSetVideoIdSuccessor": "N1"}));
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
    Ok(songs_from(id, open(id, None).await?).await)
}

pub async fn songs_from(id: &str, first: List) -> Vec<Track> {
    songs_with(first, |next| async move { open(id, Some(&next)).await }).await
}

async fn songs_with<F>(mut list: List, mut page: impl FnMut(String) -> F) -> Vec<Track>
where
    F: Future<Output = Result<List>>,
{
    let mut out = std::mem::take(&mut list.rows);
    let mut seen = std::collections::HashSet::new();
    while let Some(next) = list.next.take().filter(|_| out.len() < 5000) {
        if !seen.insert(next.clone()) {
            break;
        }
        match page(next).await {
            Ok(l) => list = l,
            Err(_) => break,
        }
        out.append(&mut list.rows);
    }
    reorder::no_twins(&mut out);
    out
}

#[tokio::test]
async fn a_repeated_youtube_page_is_not_requested_again() {
    let page = |row, next: Option<&str>| List {
        title: String::new(),
        cover: String::new(),
        rows: vec![Track { title: format!("Song {row}"), ..Track::empty() }],
        next: next.map(str::to_owned),
    };
    let mut cursors = Vec::new();
    let rows = songs_with(page(1, Some("two")), |cursor| {
        cursors.push(cursor);
        let next = (cursors.len() < 3).then_some("two");
        std::future::ready(Ok(page(cursors.len() + 1, next)))
    }).await;
    assert_eq!(cursors, ["two"]);
    assert!(rows.iter().map(|t| t.title.as_str()).eq(["Song 1", "Song 2"]));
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

/// Where the file is really sent from. Its first server often names another one. It is asked
/// for past the first megabyte, where some networks are cut off.
async fn real_place(url: &Url, size: u64) -> Option<Url> {
    let at = if size > 1_300_000 { 1_200_000 } else { 0 };
    let client = catalog::client().ok()?;
    let mut url = url.clone();
    for _ in 0..4 {
        let resp = client
            .get(url.clone())
            .timeout(Duration::from_millis(2500))
            .header(reqwest::header::RANGE, format!("bytes={at}-{at}"))
            .header(reqwest::header::USER_AGENT, STREAM_USER_AGENT)
            .send()
            .await
            .ok()?;
        match resp.status().as_u16() {
            200 | 206 => return Some(url),
            301 | 302 | 303 | 307 | 308 => {
                let to = resp.headers().get(reqwest::header::LOCATION)?.to_str().ok()?;
                url = audio_url(url.join(to).ok()?.as_str())?
            }
            _ => return None,
        }
    }
    None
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
const PRODUCER_UA: &str = "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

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
        // (the others ask for the age, or are private)
        Some("UNPLAYABLE" | "ERROR" | "LOGIN_REQUIRED" | "AGE_VERIFICATION_REQUIRED") => No::Blocked,
        _ => No::Failed,
    }
}
/// The number YouTube gives a listener who isn't signed in. Who asks for a song without one
/// is taken for a robot. It says nothing about the user, and is new in every run.
static VISITOR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
fn keep_visitor(answer: &Value) {
    let id = answer.pointer("/responseContext/visitorData");
    if let Some(id) = id.and_then(Value::as_str).filter(|s| !s.is_empty()) {
        VISITOR.lock().unwrap().get_or_insert_with(|| id.to_owned());
    }
}
async fn visitor() -> Option<String> {
    let known = || VISITOR.lock().unwrap().clone();
    if known().is_none() {
        // (keeps the one in the answer)
        let _ = api("visitor_id", json!({})).await;
    }
    known()
}
/// The programs of YouTube's own that a song is asked for as.
#[derive(Clone, Copy)]
enum As {
    /// Plays nearly everything.
    Vision,
    /// Plays what is made for children, which the other one doesn't.
    Producer,
}
async fn ask_player(id: &str, who: As, visitor: Option<&str>) -> std::result::Result<Value, No> {
    let (name, number, version, model, os, os_version, agent) = match who {
        As::Vision => (
            "VISIONOS",
            "101",
            "1.02",
            "RealityDevice17,1",
            "visionOS",
            "26.5.23O471",
            VISIONOS_UA,
        ),
        As::Producer => (
            "IOS_PRODUCER",
            "92",
            "0.147.945",
            "iPhone16,2",
            "iPhone",
            "18.3.2.22D82",
            PRODUCER_UA,
        ),
    };
    let mut body = json!({
        "videoId": id,
        "contentCheckOk": true,
        "racyCheckOk": true,
        "context": {
            "client": {
                "clientName": name,
                "clientVersion": version,
                "deviceMake": "Apple",
                "deviceModel": model,
                "userAgent": agent,
                "osName": os,
                "osVersion": os_version,
                "hl": "en"
            }
        }
    });
    let mut ask = catalog::client()
        .map_err(|_| No::Failed)?
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .timeout(Duration::from_secs(6))
        .header(reqwest::header::USER_AGENT, agent)
        .header("X-YouTube-Client-Name", number)
        .header("X-YouTube-Client-Version", version);
    if let Some(v) = visitor {
        body["context"]["client"]["visitorData"] = v.into();
        ask = ask.header("X-Goog-Visitor-Id", v);
    }
    catalog::request(ask.json(&body)).await.map_err(|_| No::Failed)
}
/// What YouTube's player gets to know about a song: where its sound and its picture are.
async fn player_answer(id: &str) -> std::result::Result<Value, No> {
    if told_to_wait() {
        return Err(No::Robot);
    }
    let me = visitor().await;
    let mut v = ask_player(id, As::Vision, me.as_deref()).await?;
    if refused(&v) == No::Robot {
        // This number is worn out: once more with a new one.
        {
            let mut now = VISITOR.lock().unwrap();
            if *now == me {
                now.take();
            }
        }
        let me = visitor().await;
        v = ask_player(id, As::Vision, me.as_deref()).await?;
        if refused(&v) == No::Robot {
            // The other program is often still served.
            if let Ok(other) = ask_player(id, As::Producer, me.as_deref()).await {
                if other["playabilityStatus"]["status"] == "OK" {
                    return Ok(other);
                }
            }
            QUIET.lock().unwrap().replace(std::time::Instant::now());
        }
    }
    if refused(&v) == No::Blocked {
        let why = v["playabilityStatus"]["reason"].as_str().unwrap_or("");
        if why.contains("your age") {
            ADULT.lock().unwrap().insert(id.into(), ());
        }
        let me = visitor().await;
        if let Ok(other) = ask_player(id, As::Producer, me.as_deref()).await {
            if other["playabilityStatus"]["status"] == "OK" {
                return Ok(other);
            }
        }
    }
    Ok(v)
}
/// What a video is called, for one that YouTube Music doesn't list. False when nobody knows it.
pub async fn name_video(t: &mut Track) -> bool {
    let Ok(v) = player_answer(&t.id).await else {
        return false;
    };
    let about = &v["videoDetails"];
    let Some(title) = about["title"].as_str().filter(|t| !t.trim().is_empty()) else {
        return false;
    };
    t.title = title.into();
    let by = about["author"].as_str().unwrap_or("");
    t.artist = by.trim_end_matches(" - Topic").into();
    let long = about["lengthSeconds"].as_str().and_then(|s| s.parse::<u64>().ok());
    t.dur = long.unwrap_or(0) * 1000;
    true
}
/// The keys of a song's picture in the kept addresses: the list or file YouTube named, and what
/// of it is played.
fn video_key(id: &str) -> String {
    format!("{id} video")
}
fn picture_key(id: &str) -> String {
    format!("{id} picture")
}
/// The list with only the picture, up to 480 lines, out of the one with everything.
fn picture_list(all: &str) -> Option<Url> {
    let mut best: Option<(u32, bool, Url)> = None;
    let mut lines = all.lines();
    while let Some(l) = lines.next() {
        // (with a sound list of its own it has no sound in it)
        if !l.starts_with("#EXT-X-STREAM-INF:") || !l.contains("AUDIO=\"") {
            continue;
        }
        let high = l.split_once("RESOLUTION=").and_then(|(_, r)| {
            let r = r.split(',').next()?;
            r.split_once('x')?.1.parse::<u32>().ok()
        });
        let vp9 = l.contains("vp09");
        let known = vp9 || l.contains("avc1");
        let Some(high) = high.filter(|h| known && (1..=480).contains(h)) else {
            continue;
        };
        let Some(url) = lines.next().and_then(|u| audio_url(u.trim())) else {
            continue;
        };
        if best.as_ref().is_none_or(|b| (high, vp9) > (b.0, b.1)) {
            best = Some((high, vp9, url))
        }
    }
    Some(best?.2)
}
/// What is kept about the picture until it is wanted. YouTube often refuses to send the files as
/// a whole, so the list of pieces goes first.
fn keep_picture(id: &str, v: &Value) {
    let list = v.pointer("/streamingData/hlsManifestUrl");
    let list = list.and_then(Value::as_str).and_then(audio_url);
    if let Some(url) = list.or_else(|| picture_of(v)) {
        cache_put(&video_key(id), &url)
    }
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
    // (a song has only its cover there)
    let from = VIDEOS.lock().unwrap().get(id).cloned();
    let id = from.as_deref().unwrap_or(id);
    if let Some(url) = cache_get(&picture_key(id)) {
        return Some(url);
    }
    let from = cache_get(&video_key(id));
    let list = from.filter(|u| u.path().contains("/manifest/"));
    let mut found = match &list {
        Some(list) => pieces_list(list.clone()).await.and_then(|l| picture_list(&l)),
        None => None,
    };
    if found.is_none() {
        let v = player_answer(id).await.ok()?;
        keep_picture(id, &v);
        let again = cache_get(&video_key(id)).filter(|u| u.path().contains("/manifest/"));
        if let Some(new) = again {
            found = pieces_list(new).await.and_then(|l| picture_list(&l))
        }
        if found.is_none() {
            found = real_place(&picture_of(&v)?, 0).await
        }
    }
    let url = found?;
    cache_put(&picture_key(id), &url);
    Some(url)
}
async fn player_direct(id: &str) -> std::result::Result<Url, No> {
    let v = player_answer(id).await?;
    keep_picture(id, &v);
    sound_of(&v).await
}
async fn sound_of(v: &Value) -> std::result::Result<Url, No> {
    // The player can't jump within an MP4 file from here, but it can in the pieces.
    let webm = |f: &&Value| f["mimeType"].as_str().is_some_and(|m| m.starts_with("audio/webm"));
    if !sounds(v).first().is_some_and(webm) {
        if let Some(url) = in_pieces(v).await {
            return Ok(url);
        }
    }
    for f in sounds(v).into_iter().take(2) {
        if let Some(url) = f["url"].as_str().and_then(audio_url) {
            let size = f["contentLength"].as_str().and_then(|n| n.parse().ok());
            if let Some(url) = real_place(&url, size.unwrap_or(0)).await {
                return Ok(url);
            }
        }
    }
    match in_pieces(v).await {
        Some(url) => Ok(url),
        None => Err(refused(v)),
    }
}
/// The files with a song's sound, the best first.
fn sounds(v: &Value) -> Vec<&Value> {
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
    // A video with translated voices has each of them: only the one it was made in.
    if formats.iter().any(|f| own_voice(f)) {
        formats.retain(|f| own_voice(f));
    }
    if formats.iter().any(|f| !is_drc(f)) {
        formats.retain(|f| !is_drc(f));
    }
    formats.sort_by_key(|f| {
        let is_webm = f["mimeType"]
            .as_str()
            .is_some_and(|m| m.to_ascii_lowercase().starts_with("audio/webm"));
        std::cmp::Reverse((is_webm, f["bitrate"].as_u64().unwrap_or(0)))
    });
    formats
}
fn own_voice(f: &Value) -> bool {
    let name = f["audioTrack"]["displayName"].as_str().unwrap_or("");
    name.to_ascii_lowercase().contains("original")
        || f["audioTrack"]["audioIsDefault"].as_bool() == Some(true)
}
/// The list of a song's lists of pieces.
async fn pieces_list(list: Url) -> Option<String> {
    let answer = catalog::client()
        .ok()?
        .get(list)
        .timeout(Duration::from_secs(6))
        .header(reqwest::header::USER_AGENT, VISIONOS_UA)
        .send()
        .await
        .ok()?;
    if !answer.status().is_success() {
        return None;
    }
    let bytes = catalog::read_bounded(answer, 2 * 1024 * 1024).await?;
    String::from_utf8(bytes.to_vec()).ok()
}
/// The same sound as a list of short pieces. On some networks YouTube stops sending a file
/// after its first megabyte; this goes on there.
async fn in_pieces(v: &Value) -> Option<Url> {
    let list = audio_url(v.pointer("/streamingData/hlsManifestUrl")?.as_str()?)?;
    let list = pieces_list(list).await?;
    let voice = sounds(v).first().and_then(|f| f["audioTrack"]["id"].as_str());
    sound_list(&list, voice)
}
/// The list with only the sound, out of the one with every picture size.
fn sound_list(all: &str, voice: Option<&str>) -> Option<Url> {
    let value = |line: &str, name: &str| -> Option<String> {
        let rest = line.split_once(&format!("{name}=\""))?.1;
        Some(rest.split_once('"')?.0.to_owned())
    };
    let mut lists: Vec<(bool, u32, Url)> = all
        .lines()
        .filter(|l| l.starts_with("#EXT-X-MEDIA:") && l.contains("TYPE=AUDIO"))
        .filter_map(|l| {
            let mine = voice.is_some() && value(l, "YT-EXT-AUDIO-CONTENT-ID").as_deref() == voice;
            let quality = value(l, "GROUP-ID")?.parse().unwrap_or(0);
            Some((mine, quality, audio_url(&value(l, "URI")?)?))
        })
        .collect();
    // 234 is the better one, 233 the small one. Of the same, the first stays first.
    lists.sort_by_key(|l| std::cmp::Reverse((l.0, l.1)));
    lists.into_iter().next().map(|l| l.2)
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

pub async fn prefetch(mut next: Track) {
    let _ = play(&mut next).await;
}

#[tokio::test]
async fn exact_video_uses_its_own_stream_even_with_a_matching_song() {
    let mut cover = catalog::track(super::YT, "coverVID002").unwrap();
    cover.artist = "Fixture artist".into();
    cover.title = "Fixture title".into();
    let mut song = cover.clone();
    song.id = "songVID0002".into();
    let cover_url = Url::parse("http://127.0.0.1/cover").unwrap();
    let song_url = Url::parse("http://127.0.0.1/song").unwrap();
    KINDS.lock().unwrap().insert(cover.id.clone(), Kind::Video);
    SONGS.lock().unwrap().insert(cover.id.clone(), Some(song.clone()));
    cache_put(&cover.id, &cover_url);
    cache_put(&song.id, &song_url);

    let mut exact = cover.clone();
    exact.exact_video = true;
    assert_eq!(play(&mut exact).await, Some(cover_url.clone()));
    assert_eq!(movie(&exact).await, Some(cover.id.clone()));
    assert_eq!(movie_sound(&exact).await, Some((cover.id.clone(), cover_url)));
    assert_eq!(exact.id, cover.id);
    assert_eq!(play(&mut cover).await, Some(song_url));
    assert_eq!(cover.id, song.id);
}

pub async fn stream_fallback(id: &str, attempt: u8) -> Option<Url> {
    invalidate_cache(id);
    let track = catalog::track(YT, id)?;
    // The pieces go on where the file stopped; then a new address for the file.
    let again = if attempt <= 1 {
        match player_answer(id).await {
            Ok(v) => in_pieces(&v).await,
            Err(_) => None,
        }
    } else {
        player_direct(id).await.ok()
    };
    if let Some(url) = again {
        cache_put(id, &url);
        return Some(url);
    }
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
    fn the_picture_comes_without_sound_and_not_too_big() {
        let at = |n: &str| format!("https://manifest.googlevideo.com/api/manifest/hls_playlist/{n}");
        let one = |size: &str, codec: &str, sound: &str, n: &str| {
            format!("#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"{codec},mp4a.40.2\",RESOLUTION={size},FRAME-RATE=25{sound}\n{}\n", at(n))
        };
        let apart = ",AUDIO=\"234\"";
        let list = [
            one("640x360", "vp09.00.21.08", apart, "small"),
            one("854x480", "avc1.4D401E", apart, "h264"),
            one("854x480", "vp09.00.30.08", apart, "vp9"),
            one("854x480", "avc1.4D401E", "", "with-sound"),
            one("1920x1080", "avc1.640028", apart, "big"),
        ];
        let best = |l: &str| picture_list(l).map(|u| u.to_string());
        assert_eq!(best(&list.concat()), Some(at("vp9")));
        assert_eq!(best(&list[..2].concat()), Some(at("h264")));
        assert_eq!(best(&list[3..].concat()), None);
        assert_eq!(best(&list[0].replace("manifest.googlevideo", "example")), None);
    }
    #[test]
    fn a_song_finds_its_own_video() {
        let v = |id: &str, k: Kind, artist: &str, title: &str, dur| {
            KINDS.lock().unwrap().insert(id.into(), k);
            Track {
                service: YT,
                id: id.into(),
                kind: "track".into(),
                artist: artist.into(),
                title: title.into(),
                dur,
                ..Track::empty()
            }
        };
        let song = v("vf-song", Kind::Song, "The Weeknd", "Blinding Lights", 200_000);
        let list = [
            v("vf-1", Kind::Video, "The Weeknd", "Blinding Lights (Live)", 201_000),
            v("vf-2", Kind::Fan, "Some Fan", "The Weeknd - Blinding Lights (Lyrics)", 203_000),
            v("vf-3", Kind::Video, "Another Band", "Blinding Lights (Official Video)", 200_000),
            v("vf-4", Kind::Video, "The Weeknd", "Blinding Lights (Official Video)", 263_000),
        ];
        let found = |l: &[Track]| video_for(&song, l).map(|v| v.id.clone());
        assert_eq!(found(&list).as_deref(), Some("vf-4"));
        // Without the musicians' own: an upload as long as the song.
        assert_eq!(found(&list[..3]).as_deref(), Some("vf-2"));
        assert_eq!(found(&list[2..3]), None);
        let long = v("vf-5", Kind::Fan, "Some Fan", "The Weeknd - Blinding Lights", 3_600_000);
        assert_eq!(found(&[list[0].clone(), long]), None);
        let more = v("vf-6", Kind::Video, "The Weeknd", "The Weeknd's Blinding Lights, a film", 0);
        assert_eq!(found(&[more]).as_deref(), Some("vf-6"));
    }
    /// Asks YouTube Music for real.
    #[tokio::test]
    #[ignore]
    async fn known_songs_have_their_videos() {
        for q in ["Blinding Lights The Weeknd", "Bohemian Rhapsody Queen", "LYN I Believe"] {
            let (list, _) = search(q.into(), 1, None).await.unwrap();
            let t = &list[0];
            let at = std::time::Instant::now();
            let found = movie_sound(t).await;
            let picture = match &found {
                Some((id, _)) => video(id).await.is_some(),
                None => false,
            };
            let id = found.map(|f| f.0);
            println!("{} - {} ({}): {id:?} picture {picture} {:?}", t.artist, t.title, t.id, at.elapsed());
        }
    }
    #[test]
    fn the_users_library_is_read() {
        let card = |id: &str, kind: &str, title: &str| json!({"musicTwoRowItemRenderer": {
            "title": {"runs": [{"text": title}]},
            "navigationEndpoint": {"browseEndpoint": {"browseId": id, "browseEndpointContextSupportedConfigs":
                {"browseEndpointContextMusicConfig": {"pageType": kind}}}}}});
        let list = "MUSIC_PAGE_TYPE_PLAYLIST";
        let v = json!({"contents": {"gridRenderer": {"items": [
            {"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "New playlist"}]},
                "navigationEndpoint": {"createPlaylistEndpoint": {}}}},
            card("VLLM", list, "Liked Music"), card("VLSE", list, "Episodes for Later"),
            card("VLPL1", list, "Mine"), card("MPREb_1", "MUSIC_PAGE_TYPE_ALBUM", "An album")],
            "continuations": [{"nextContinuationData": {"continuation": "more"}}]}}});
        let names = |what| library_rows(&v, what).into_iter().map(|t| t.title).collect::<Vec<_>>();
        assert_eq!(names(PLAYLISTS), ["Mine"]);
        assert_eq!(names(ALBUMS), ["An album"]);
        assert_eq!(grid_goes_on(&v).as_deref(), Some("more"));
        let mut made = card("VLPL2", list, "Made");
        made["musicTwoRowItemRenderer"]["menu"] = json!({"menuRenderer": {"items": [{"menuNavigationItemRenderer": {
            "navigationEndpoint": {"confirmDialogEndpoint": {"content": {"confirmDialogRenderer": {"confirmButton":
                {"buttonRenderer": {"serviceEndpoint": {"deletePlaylistEndpoint": {"playlistId": "PL2"}}}}}}}}}}]}});
        let both = library_rows(&json!([card("VLPL1", list, "Saved"), made]), PLAYLISTS);
        assert_eq!(both.iter().map(|t| t.mine).collect::<Vec<_>>(), [false, true]);
        assert!(own(&json!({"browseId": "VLLM"})) && !own(&json!({"browseId": "FEmusic_home"})));
    }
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
    fn row(artist: &str, title: &str, secs: u64) -> Track {
        Track {
            service: YT,
            kind: "track".into(),
            artist: artist.into(),
            title: title.into(),
            dur: secs * 1000,
            ..Track::empty()
        }
    }
    #[test]
    fn a_video_finds_only_its_own_song() {
        let songs = [
            row("The Weeknd", "Blinding Lights", 201),
            row("Luis Fonsi & Daddy Yankee", "Despacito", 229),
            row("Queen", "Bohemian Rhapsody (Remastered 2011)", 355),
            row("Alan Walker", "Sing Me to Sleep (Marshmello Remix)", 192),
            row("Pitbull", "Fun (feat. Chris Brown)", 202),
        ];
        let found = |artist: &str, title: &str, secs, kind| {
            same_song(&row(artist, title, secs), kind, &songs).map(|s| s.title.as_str())
        };
        use Kind::{Fan, Video};
        assert_eq!(found("The Weeknd", "Blinding Lights (Official Video)", 263, Video), Some("Blinding Lights"));
        assert_eq!(found("TheWeekndVEVO", "The Weeknd - Blinding Lights [Official Audio]", 262, Video), Some("Blinding Lights"));
        assert_eq!(found("ReggaetonVibes", "Luis Fonsi - Despacito ft. Daddy Yankee (Lyrics/Letra)", 229, Fan), Some("Despacito"));
        assert_eq!(found("Queen", "Bohemian Rhapsody", 360, Video), Some("Bohemian Rhapsody (Remastered 2011)"));
        assert_eq!(found("Pitbull", "Fun (Official Video) (feat. Chris Brown)", 242, Video), Some("Fun (feat. Chris Brown)"));
        assert_eq!(found("Alan Walker", "Sing Me to Sleep (Marshmello remix)", 192, Video), Some("Sing Me to Sleep (Marshmello Remix)"));
        // Other versions, other people, another length.
        assert_eq!(found("The Weeknd", "Blinding Lights (Live On The 2020 MTV VMAs)", 199, Video), None);
        assert_eq!(found("x", "The Weeknd - Blinding Lights (slowed + reverb)", 201, Fan), None);
        assert_eq!(found("Alan Walker", "Sing Me to Sleep", 190, Video), None);
        assert_eq!(found("Madilyn Bailey", "Blinding Lights", 201, Video), None);
        assert_eq!(found("Madilyn Bailey", "The Weeknd - Blinding Lights", 201, Video), None);
        assert_eq!(found("x", "Luis Fonsi - Despacito ft. Daddy Yankee (Live)", 229, Fan), None);
        assert_eq!(found("somebody", "The Weeknd - Blinding Lights", 640, Fan), None);
        assert_eq!(found("somebody", "Blinding Lights", 201, Fan), None);
        assert_eq!(plain_title("(Official Video)"), "");
        assert_eq!(plain_title("عمرو دياب 【MV】 (live"), "عمرو دياب  (live");
    }
    #[test]
    fn songs_come_before_videos() {
        let to = |id: &str, kind: &str| json!({"watchEndpoint": {"videoId": id, "watchEndpointMusicSupportedConfigs":
            {"watchEndpointMusicConfig": {"musicVideoType": format!("MUSIC_VIDEO_TYPE_{kind}")}}}});
        let line = |id: &str, kind: &str| json!({"musicResponsiveListItemRenderer": {"playlistItemData": {"videoId": id},
            "overlay": to(id, kind), "flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": id}]}}}]}});
        let answer = |best: &str| json!({"contents": [{"musicCardShelfRenderer": {
            "title": {"runs": [{"text": "Best", "navigationEndpoint": to("order000000", best)}]},
            "subtitle": {"runs": [{"text": "Song • Somebody • 3:31"}]},
            "contents": [line("order000001", "OMV"), line("order000002", "UGC")]}},
            line("order000003", "ATV"), line("order000004", "ATV")]});
        let order = |best: &str| {
            let v = answer(best);
            let mut out = rows(&v);
            songs_first(&v, &mut out);
            out.iter().map(|t| t.id[10..].to_owned()).collect::<String>()
        };
        assert_eq!(order("ATV"), "03412");
        assert_eq!(order("OMV"), "34012");
    }
    #[tokio::test]
    #[ignore = "requires live public YouTube Music"]
    async fn videos_give_way_to_songs() {
        for (q, song) in [("blinding lights the weeknd", "J7p4bzqLvCw"), ("eminem without me", "tqxRidAWER8"), ("despacito", "FXovf5dsRTw"), ("shape of you", "xTvyyoF_LZY"), ("bohemian rhapsody queen", "BSTsnWoslP4")] {
            let (list, _) = search(q.into(), 0, None).await.unwrap();
            println!("{q}: first {} - {} ({:?})", list[0].artist, list[0].title, kind(&list[0].id));
            assert_eq!(list[0].id, song);
            for t in list.iter().filter(|t| t.kind == "track" && kind(&t.id) != Some(Kind::Song)).take(3) {
                let mut now = t.clone();
                let start = std::time::Instant::now();
                let url = play(&mut now).await;
                println!("   {} - {} ({:?}) -> {} in {:.1?}, plays {}", t.artist, t.title, kind(&t.id),
                    if now.id == t.id { "itself".into() } else { format!("{} - {}", now.artist, now.title) }, start.elapsed(), url.is_some());
            }
            let video = list.iter().find(|t| kind(&t.id) == Some(Kind::Video)).unwrap();
            let next = related(video).await.unwrap();
            let songs = next.iter().filter(|t| kind(&t.id) == Some(Kind::Song)).count();
            println!("   similar music: {songs} songs of {}", next.len());
        }
        // Only for grown-ups who are signed in: refused at once.
        let start = std::time::Instant::now();
        println!("{:?} {} {:.1?}", direct("6kLq3WMV1nU").await, for_adults("6kLq3WMV1nU"), start.elapsed());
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

pub(super) async fn related(t: &Track) -> Result<Vec<Track>> {
    // A video is followed by videos, a song by songs.
    let id = as_song(t).await.map_or_else(|| t.id.clone(), |s| s.id);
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
            panel_song(v)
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
    // (nothing gets around that one, so another version is looked for at once)
    assert_eq!(
        say("LOGIN_REQUIRED", "Sign in to confirm your age"),
        No::Blocked
    );
    assert_eq!(
        say("UNPLAYABLE", "This video is not available"),
        No::Blocked
    );
    assert_eq!(say("OK", ""), No::Failed);
}
#[test]
fn the_sound_list_and_the_own_voice_are_found() {
    let line = |group, voice, name| {
        format!("#EXT-X-MEDIA:URI=\"https://manifest.googlevideo.com/{name}\",TYPE=AUDIO,GROUP-ID=\"{group}\",YT-EXT-AUDIO-CONTENT-ID=\"{voice}\"\n")
    };
    let all = format!(
        "#EXTM3U\n{}{}{}#EXT-X-STREAM-INF:AUDIO=\"234\"\nhttps://manifest.googlevideo.com/picture\n",
        line(233, "en.4", "small"),
        line(234, "ar.3", "dub"),
        line(234, "en.4", "good"),
    );
    let found = |voice| sound_list(&all, voice).map(|u| u.path().to_owned());
    assert_eq!(found(Some("en.4")).as_deref(), Some("/good"));
    assert_eq!(found(None).as_deref(), Some("/dub"));
    assert_eq!(sound_list("#EXTM3U", None), None);
    let elsewhere = all.replace("googlevideo.com", "example.com");
    assert_eq!(sound_list(&elsewhere, None), None);
    let file = |name: &str, main, rate| json!({"url": "https://a.googlevideo.com/x", "bitrate": rate,
        "mimeType": "audio/webm; codecs=\"opus\"", "audioTrack": {"displayName": name, "audioIsDefault": main}});
    let v = json!({"streamingData": {"adaptiveFormats":
        [file("Arabic", false, 900), file("English original", true, 100)]}});
    assert_eq!(sounds(&v).len(), 1);
    assert_eq!(sounds(&v)[0]["bitrate"], 100);
}
