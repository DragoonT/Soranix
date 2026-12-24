//! Smart lyrics: reads what plays like a person would, asks LRCLIB and NetEase (and Limusic for
//! YouTube Music), and takes the best of all answers with the timing that fits this version.
use super::*;
use regex::Regex;
use std::sync::LazyLock;

macro_rules! regex {
    ($text:expr) => {{
        static R: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
        &*R
    }};
}
/// Words in a title that say which version it is, or something about the upload.
fn is_version(text: &str) -> bool {
    regex!(
        r"(?i)\b(live|acoustic|unplugged|demo|remix|mix|edit|version|instrumental|karaoke|sessions?|remaster(ed)?|mono|stereo|radio|extended|bonus|take|rehearsal|cover|orchestral|piano|stripped|reprise|sped up|slowed|nightcore|official|video|audio|lyrics?|visuali[sz]er|hd|hq|4k|mv|explicit|clean|feat|ft|featuring|with|from|bbc|kexp|tiny desk)\b|\b\d{1,2}[-./]\d{1,2}[-./]\d{2,4}\b|\b(19|20)\d{2}\b"
    )
    .is_match(text)
}
const KINDS: [&str; 15] = [
    "live",
    "acoustic",
    "unplugged",
    "demo",
    "remix",
    "instrumental",
    "karaoke",
    "orchestral",
    "piano",
    "stripped",
    "reprise",
    "sped up",
    "slowed",
    "nightcore",
    "extended",
];
type Kinds = Vec<&'static str>;

fn words(text: &str) -> Vec<String> {
    use unicode_normalization::UnicodeNormalization;
    let plain: String = text
        .to_lowercase()
        .nfkd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .collect();
    let plain = plain.replace('&', " and ");
    let split = regex!(r"[^\p{L}\p{N}]+").split(&plain);
    split
        .filter(|w| !matches!(*w, "" | "the" | "a"))
        .map(str::to_owned)
        .collect()
}
/// How alike two names are by the words they share, from 0 to 1.
fn alike(a: &str, b: &str) -> f64 {
    let (a, b) = (words(a), words(b));
    if a.is_empty() || b.is_empty() {
        return 0.;
    }
    if a == b {
        return 1.;
    }
    let shared = a.iter().filter(|w| b.contains(w)).count();
    shared as f64 / a.len().max(b.len()) as f64
}
/// "Nothing Special (Acoustic, Milwaukee, 6-26-03)": "Nothing Special", acoustic and live.
fn split_title(raw: &str) -> (String, Kinds) {
    let mut extra: Vec<String> = vec![];
    let title =
        regex!(r"\s*[(\[（【]([^)\]）】]*)[)\]）】]").replace_all(raw, |c: &regex::Captures| {
            extra.push(c[1].to_owned());
            " "
        });
    let title = regex!(r"\s+[-–—]\s+([^-–—]+)$").replace(&title, |c: &regex::Captures| {
        if is_version(&c[1]) {
            extra.push(c[1].to_owned());
            String::new()
        } else {
            c[0].to_owned()
        }
    });
    let title = regex!(r"(?i)\s+(feat|ft|featuring)\.?\s.*$").replace(&title, "");
    let mut title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        title = raw.trim().to_owned()
    }
    let info = words(&extra.join(" ")).join(" ");
    let info = format!(" {info} ");
    let mut kinds: Kinds = KINDS
        .into_iter()
        .filter(|k| info.contains(&format!(" {k} ")))
        .collect();
    // A place or a date in the brackets means a concert.
    let date = regex!(r"(?i)\b\d{1,2}[-./]\d{1,2}[-./]\d{2,4}\b|\b(at|in)\s+[A-Z]");
    let place = regex!(r"^[A-Z][\w .'-]+(,\s*[A-Z][\w .'-]+)*$");
    let there = |e: &String| !is_version(e) && place.is_match(e.trim());
    if !kinds.contains(&"live")
        && (date.is_match(&extra.join(" ")) || !kinds.is_empty() && extra.iter().any(there))
    {
        kinds.push("live")
    }
    (title, kinds)
}
/// "Scott Lucas (Local H)": both; "A & B feat. C": all three.
fn artists(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut add = |name: &str| {
        let name = regex!(r"(?i)\s*-\s*Topic$").replace(name, "");
        let name = regex!(r"(?i)VEVO$").replace(&name, "");
        let name = regex!(r"(?i)\s+(official|music|tv|channel)$")
            .replace(&name, "")
            .trim()
            .to_owned();
        if !name.is_empty() && !out.iter().any(|o| o.to_lowercase() == name.to_lowercase()) {
            out.push(name)
        }
    };
    let brackets = regex!(r"\s*[(\[]([^)\]]+)[)\]]");
    let outer = brackets.replace_all(raw, " ").trim().to_owned();
    let inner = brackets.captures_iter(raw).map(|c| c[1].to_owned());
    let split = regex!(
        r"(?i)\s*(?:,|&|\band\b|\bx\b|\+|\bfeat\b\.?|\bft\b\.?|\bfeaturing\b|\bwith\b|\bvs\b\.?)\s*"
    );
    for part in std::iter::once(outer.clone()).chain(inner) {
        split.split(&part).for_each(&mut add)
    }
    add(&outer);
    out.truncate(4);
    out
}
/// What plays, as a song.
#[derive(Debug)]
pub(in super::super) struct Song {
    pub title: String,
    /// The first of the names it may go by.
    pub artist: String,
    pub album: String,
    names: Vec<String>,
    kinds: Kinds,
    dur: u64,
    video: bool,
}
pub(in super::super) fn as_song(t: &Track) -> Song {
    let (mut title, mut artist, mut album) = (t.title.clone(), t.artist.clone(), t.album.clone());
    let (mut names, mut video) = (vec![], false);
    if t.service == YT && ytm::missing_artist(t) {
        artist.clear()
    }
    // ("Song - Live 2012" has no artist in front; "Oasis - Live Forever" by Oasis has)
    let bare = regex!(r"[(\[（【][^)\]）】]*[)\]）】]").replace_all(&title, " ");
    let bare = regex!(r"(?i)\s+(feat|ft|featuring)\.?\s.*$").replace(&bare, "");
    let tail = regex!(r"^(.*)\s[-–—]\s([^-–—]+)$")
        .captures(bare.trim())
        .is_some_and(|c| {
            // ("LuisFonsiVEVO" is Luis Fonsi)
            let front = words(&c[1]).concat();
            let own = |a: &String| alike(a, &c[1]) >= 0.5 || words(a).concat() == front;
            is_version(&c[2]) && !artists(&artist).iter().any(own)
        });
    if matches!(t.service, YT | 5) && !tail && regex!(r" [-–—] |[「『|]").is_match(&title) {
        let (song, by) = video_song(&title, &artist);
        if by != artist {
            names.push(std::mem::replace(&mut artist, by));
        }
        title = song;
        if t.service == YT {
            video = true;
            album.clear()
        }
    }
    let (title, mut kinds) = split_title(&title);
    for k in split_title(&album).1 {
        if !kinds.contains(&k) {
            kinds.push(k)
        }
    }
    let first = artists(&artist)
        .into_iter()
        .next()
        .unwrap_or_else(|| artist.clone());
    names.insert(0, artist);
    Song {
        title,
        artist: first,
        album,
        names: artists(&names.join(", ")),
        kinds,
        dur: t.dur,
        video,
    }
}
/// Lyrics a service has for some song.
#[derive(Clone, Default, Debug)]
pub(in super::super) struct Row {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub dur: u64,
    pub synced: String,
    pub plain: String,
    pub instrumental: bool,
}
impl Row {
    fn read(v: &Value) -> Option<Self> {
        let text = |k: &str| v[k].as_str().unwrap_or("").trim().to_owned();
        let row = Self {
            id: v["id"].as_i64().unwrap_or(0),
            title: text("trackName"),
            artist: text("artistName"),
            album: text("albumName"),
            dur: (v["duration"].as_f64().unwrap_or(0.).max(0.) * 1000.) as u64,
            synced: Some(text("syncedLyrics"))
                .filter(|t| is_timed(t))
                .unwrap_or_default(),
            plain: text("plainLyrics"),
            instrumental: v["instrumental"].as_bool().unwrap_or(false),
        };
        (!row.text().is_empty()).then_some(row)
    }
    /// The best it has.
    pub fn text(&self) -> &str {
        match () {
            _ if !self.synced.is_empty() => &self.synced,
            _ if !self.plain.is_empty() => &self.plain,
            _ if self.instrumental => INSTRUMENTAL,
            _ => "",
        }
    }
    pub fn kind(&self) -> &'static str {
        match () {
            _ if !self.synced.is_empty() => "synced",
            _ if !self.plain.is_empty() => "plain",
            _ => "instrumental",
        }
    }
}
fn score(x: &Row, want: &Song, by_words: bool) -> f64 {
    let (title, mut kinds) = split_title(&x.title);
    let title = alike(&title, &want.title);
    if title < 0.6 {
        return -1.;
    }
    let theirs = std::iter::once(x.artist.clone()).chain(artists(&x.artist));
    let artist = theirs
        .flat_map(|a| want.names.iter().map(move |n| alike(&a, n)))
        .fold(0., f64::max);
    if artist < 0.5 && !(by_words && title == 1. && want.names.is_empty()) {
        return -1.;
    }
    kinds.extend(split_title(&x.album).1);
    let same = want.kinds.iter().filter(|k| kinds.contains(k)).count() as f64;
    let other = kinds.iter().filter(|k| !want.kinds.contains(k)).count() as f64;
    let kind = match x.kind() {
        "synced" => 15.,
        "plain" => 6.,
        _ => 2.,
    };
    // The same length means the same recording, whose timing fits: that counts most.
    let far = x.dur.abs_diff(want.dur) as f64 / 1000.;
    let loose = if want.video || !want.kinds.is_empty() {
        6.
    } else {
        1.
    };
    let length = match () {
        _ if want.dur == 0 => 5.,
        _ if far <= 2. => 25.,
        _ => (15. - far / loose).max(0.),
    };
    title * 40. + artist * 30. + same * 10. - other * 8. + kind + length
}
/// The shift and the speed these lyrics need for what plays.
fn timing(x: &Row, want: &Song) -> (i32, f64) {
    if x.synced.is_empty() || x.dur == 0 || want.dur == 0 {
        return (0, 0.);
    }
    let longer = want.dur as i64 - x.dur as i64;
    if longer.abs() <= 3000 {
        return (0, 0.);
    }
    // A video longer than its song: something before the song starts.
    if want.video && want.kinds.is_empty() && longer > 3000 && longer <= 60_000 {
        return (-(((longer + 50) / 100 * 100) as i32), 0.);
    }
    // Another version than the one the lyrics are for is stretched to its length.
    let mut got = split_title(&x.title).1;
    got.extend(split_title(&x.album).1);
    let by = want.dur as f64 / x.dur as f64;
    if want.kinds.iter().any(|k| !got.contains(k)) && (0.7..=1.45).contains(&by) {
        return (0, (by * 1000.).round() / 1000.);
    }
    (0, 0.)
}
fn best<'a>(all: &'a [(Row, bool)], want: &Song) -> Option<&'a Row> {
    let mut best: Option<(f64, &Row)> = None;
    for (x, by_words) in all {
        let points = score(x, want, *by_words);
        if points > best.map_or(0., |b| b.0) {
            best = Some((points, x))
        }
    }
    best.map(|b| b.1)
}

/// Asks LRCLIB. An error when it can't be reached.
async fn lrclib(
    client: &reqwest::Client,
    query: &[(&str, &str)],
) -> Result<Vec<Row>, &'static str> {
    let v = catalog::request(
        client
            .get(format!("{LRCLIB}/search"))
            .header("User-Agent", AGENT)
            .timeout(Duration::from_secs(12))
            .query(query),
    )
    .await?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Row::read)
        .collect())
}
/// The search window: what LRCLIB has for these words, the best first.
pub(in super::super) async fn search(
    client: reqwest::Client,
    song: String,
    artist: String,
    dur: u64,
) -> Result<Vec<Row>, &'static str> {
    let mut rows = if artist.is_empty() {
        lrclib(&client, &[("q", &song)]).await?
    } else {
        let exact = lrclib(&client, &[("track_name", &song), ("artist_name", &artist)]).await?;
        if exact.is_empty() {
            lrclib(&client, &[("q", &format!("{artist} {song}"))]).await?
        } else {
            exact
        }
    };
    rows.sort_by_key(|x| (x.synced.is_empty(), x.dur.abs_diff(dur)));
    rows.truncate(30);
    Ok(rows)
}
/// NetEase answers like a web page: its own kind of request, and every failure is "nothing".
async fn netease(client: &reqwest::Client, want: &Song) -> Vec<Row> {
    let ask = |path: &str, query: Vec<(&'static str, String)>| {
        let r = client
            .get(format!("https://music.163.com/api/{path}"))
            .query(&query);
        r.header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .header("Referer", "https://music.163.com/")
            .timeout(Duration::from_secs(8))
    };
    let words = format!("{} {}", want.title, want.names.first().map_or("", |n| n));
    let query = vec![
        ("s", words.trim().to_owned()),
        ("type", "1".into()),
        ("limit", "10".into()),
    ];
    let Ok(v) = catalog::request(ask("search/get", query)).await else {
        return vec![];
    };
    let name = |v: &Value| v["name"].as_str().unwrap_or("").to_owned();
    let found = v
        .pointer("/result/songs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|x| {
            let by: Vec<_> = x["artists"]
                .as_array()
                .into_iter()
                .flatten()
                .map(name)
                .collect();
            Row {
                id: x["id"].as_i64().unwrap_or(0),
                title: name(x),
                artist: by.join(", "),
                album: name(&x["album"]),
                dur: x["duration"].as_u64().unwrap_or(0),
                synced: "?".into(),
                ..Default::default()
            }
        });
    // (the lyrics are asked for only for the best two)
    let mut top: Vec<_> = found
        .map(|x| (score(&x, want, true), x))
        .filter(|x| x.0 > 0.)
        .collect();
    top.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out = vec![];
    for (_, mut x) in top.into_iter().take(2) {
        let query = vec![
            ("id", x.id.to_string()),
            ("lv", "1".into()),
            ("kv", "1".into()),
            ("tv", "-1".into()),
        ];
        let Ok(v) = catalog::request(ask("song/lyric", query)).await else {
            continue;
        };
        let text = without_credits(
            v.pointer("/lrc/lyric")
                .and_then(Value::as_str)
                .unwrap_or(""),
        );
        let yes = |k: &str| v[k].as_bool().unwrap_or(false);
        x.synced.clear();
        if yes("pureMusic") || yes("nolyric") {
            x.instrumental = true;
        } else if parse(&text).iter().filter(|l| !l.1.is_empty()).count() >= 4 {
            x.synced = text
        } else {
            continue;
        }
        // (its numbers aren't LRCLIB's)
        x.id = 0;
        out.push(x)
    }
    out
}
/// NetEase starts its lyrics with who wrote what.
fn without_credits(text: &str) -> String {
    let credit = regex!(
        r"(?i)^\s*(\[[^\]]*\])+\s*(作词|作曲|编曲|制作人?|监制|混音|母带|和声|录音|吉他|贝斯|鼓|弦乐|出品|发行|OP|SP|词|曲|Lyricist|Composer|Arranger|Producer|Written by|Lyrics by|Music by)\s*[:：]"
    );
    text.lines()
        .filter(|l| !credit.is_match(l))
        .collect::<Vec<_>>()
        .join("\n")
}
/// Limusic files lyrics by the YouTube video they were timed to.
async fn limusic(client: &reqwest::Client, id: &str) -> Option<String> {
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
    if id.len() != 11 || !id.bytes().all(plain) {
        return None;
    }
    let ask = client.get(format!("https://lyrics.limusic.app/v1/lyrics/{id}"));
    let ask = ask
        .header("User-Agent", AGENT)
        .timeout(Duration::from_secs(4));
    let v = catalog::request(ask).await.ok()?;
    let lines: Vec<_> = v["lines"]
        .as_array()?
        .iter()
        .map(|l| {
            let ms = l["time_ms"].as_f64().unwrap_or(0.).max(0.) as i64;
            (ms, l["text"].as_str().unwrap_or("").trim().to_owned())
        })
        .collect();
    lines.iter().any(|l| !l.1.is_empty()).then(|| lrc(&lines))
}
/// The lyrics for a song and how they line up with it.
pub(super) async fn find(client: &reqwest::Client, t: &Track) -> Found {
    if t.service == YT {
        if let Some(text) = limusic(client, &t.id).await {
            return text.into();
        }
    }
    let want = as_song(t);
    if want.title.is_empty() {
        return Found::default();
    }
    let theirs = async {
        let mut tries: Vec<(Vec<(&str, String)>, bool)> = vec![];
        for name in want.names.iter().take(3) {
            let query = vec![
                ("track_name", want.title.clone()),
                ("artist_name", name.clone()),
            ];
            tries.push((query, false))
        }
        let first = want.names.first().map_or("", |n| n);
        tries.push((
            vec![("q", format!("{first} {}", want.title).trim().to_owned())],
            true,
        ));
        if !first.is_empty() {
            tries.push((vec![("q", want.title.clone())], true))
        }
        let mut all: Vec<(Row, bool)> = vec![];
        for (query, by_words) in tries {
            let query: Vec<_> = query.iter().map(|(k, v)| (*k, v.as_str())).collect();
            for x in lrclib(client, &query).await.unwrap_or_default() {
                if !all.iter().any(|(o, _)| o.id == x.id) {
                    all.push((x, by_words))
                }
            }
            // A timed one of exactly this length: no need to ask again.
            let fits = |x: &Row| want.dur == 0 || x.dur.abs_diff(want.dur) <= 2000;
            if all
                .iter()
                .any(|(x, w)| !x.synced.is_empty() && fits(x) && score(x, &want, *w) > 0.)
            {
                break;
            }
        }
        all
    };
    let (mut all, more) = tokio::join!(theirs, netease(client, &want));
    all.extend(more.into_iter().map(|x| (x, true)));
    match best(&all, &want) {
        Some(x) => {
            let (offset, speed) = timing(x, &want);
            Found {
                text: x.text().into(),
                offset,
                speed,
            }
        }
        None => Found::default(),
    }
}

#[test]
fn titles_and_names_are_read_like_a_person_would() {
    let is = |raw: &str, title: &str, kinds: &[&str]| {
        let got = split_title(raw);
        assert_eq!((got.0.as_str(), got.1.as_slice()), (title, kinds), "{raw}")
    };
    is(
        "Nothing Special (Acoustic, Milwaukee, 6-26-03)",
        "Nothing Special",
        &["acoustic", "live"],
    );
    is("One - Live at Wembley", "One", &["live"]);
    is("Song [Remastered 2011]", "Song", &[]);
    is("Song (feat. X)", "Song", &[]);
    is("Anti-Hero", "Anti-Hero", &[]);
    is("Run (Reprise)", "Run", &["reprise"]);
    is("(Official Video)", "(Official Video)", &[]);
    assert_eq!(artists("Scott Lucas (Local H)"), ["Scott Lucas", "Local H"]);
    assert_eq!(artists("A & B feat. C"), ["A", "B", "C", "A & B feat. C"]);
    assert_eq!(artists("QueenVEVO"), ["Queen"]);
    assert_eq!(artists("Coldplay - Topic"), ["Coldplay"]);
    assert_eq!(alike("Beyoncé", "beyonce"), 1.);
    assert_eq!(alike("The Wall", "Wall"), 1.);
    let mut t = Track::empty();
    t.service = YT;
    (t.title, t.artist) = (
        "Pitbull - Feel This Moment (Official Video) ft. Christina Aguilera".into(),
        "PitbullVEVO".into(),
    );
    let s = as_song(&t);
    assert_eq!(
        (s.title.as_str(), s.artist.as_str(), s.video),
        ("Feel This Moment", "Pitbull", true)
    );
    (t.title, t.artist) = ("Yesterday - Remastered 2009".into(), "The Beatles".into());
    let s = as_song(&t);
    assert_eq!(
        (s.title.as_str(), s.artist.as_str(), s.video),
        ("Yesterday", "The Beatles", false)
    );
    (t.title, t.artist) = (
        "Oasis - Live Forever (Official Video)".into(),
        "OasisVEVO".into(),
    );
    let s = as_song(&t);
    assert_eq!(
        (s.title.as_str(), s.artist.as_str(), s.video),
        ("Live Forever", "Oasis", true)
    );
    for (title, by) in [
        ("Luis Fonsi - Despacito ft. Daddy Yankee", "LuisFonsiVEVO"),
        ("Luis Fonsi - Despacito (Live)", "LuisFonsiVEVO"),
        ("Luis Fonsi - Despacito", "Some uploader"),
    ] {
        (t.title, t.artist) = (title.into(), by.into());
        let s = as_song(&t);
        assert_eq!(
            (s.title.as_str(), s.artist.as_str()),
            ("Despacito", "Luis Fonsi"),
            "{title}"
        );
    }
}
#[test]
fn the_right_version_wins_and_gets_its_timing() {
    let row = |title: &str, artist: &str, dur: u64, synced: bool| Row {
        title: title.into(),
        artist: artist.into(),
        dur: dur * 1000,
        synced: if synced {
            "[00:01.00] a".into()
        } else {
            String::new()
        },
        plain: "a".into(),
        ..Default::default()
    };
    let mut t = Track::empty();
    t.service = SP;
    (t.title, t.artist, t.dur) = ("Song".into(), "Band".into(), 200_000);
    let all = [
        (row("Song", "Band", 200, false), false),
        (row("Song (Live)", "Band", 200, true), false),
        (row("Song", "Band", 201, true), false),
        (row("Song", "Somebody", 200, true), true),
        (row("Other words", "Band", 200, true), true),
    ];
    let want = as_song(&t);
    let got = best(&all, &want).unwrap();
    assert_eq!(
        (got.dur, got.kind(), got.title.as_str()),
        (201_000, "synced", "Song")
    );
    assert_eq!(timing(got, &want), (0, 0.));
    // A concert that is a tenth longer than the lyrics' version.
    (t.title, t.dur) = ("Song (Live in Paris)".into(), 220_000);
    assert_eq!(
        timing(&row("Song", "Band", 200, true), &as_song(&t)),
        (0, 1.1)
    );
    assert_eq!(
        timing(&row("Song (Live)", "Band", 200, true), &as_song(&t)),
        (0, 0.)
    );
    // A video with twenty seconds before the song.
    (t.service, t.title) = (YT, "Band - Song (Official Video)".into());
    assert_eq!(
        timing(&row("Song", "Band", 200, true), &as_song(&t)),
        (-20_000, 0.)
    );
    assert_eq!(
        without_credits("[00:00.00] 作词 : X\n[00:01.00] Composer: Y\n[00:02.00] op"),
        "[00:02.00] op"
    );
}
