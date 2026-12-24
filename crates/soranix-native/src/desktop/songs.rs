//! Songs of YouTube Music and SoundCloud that were played, kept for the next time: then they
//! start at once and nothing is downloaded again. The one that comes next is fetched as well.
//! It is a cache: it stays below `ROOM`, what wasn't heard for the longest time goes first.
use super::*;
use reqwest::header::{CONTENT_RANGE, RANGE, USER_AGENT};
use std::{
    collections::{HashMap, HashSet},
    io::Write,
    sync::Mutex,
    time::SystemTime,
};

const ROOM: u64 = 1024 * 1024 * 1024;
/// Hour-long mixes would push out everything else.
const LONGEST: u64 = 20 * 60_000;
const BIGGEST: u64 = 60 * 1024 * 1024;
const PART: u64 = 512 * 1024;
/// Between two parts: what plays goes first.
const PAUSE: Duration = Duration::from_millis(300);
/// Who only skips through songs doesn't have them saved.
const HEARD: Duration = Duration::from_secs(6);
const LIST: &str = "songs.json";
const AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn key(service: usize, id: &str) -> String {
    format!("{service} {id}")
}
pub fn may(t: &Track) -> bool {
    matches!(t.service, 5 | YT) && t.kind == "track" && !t.id.is_empty() && t.dur <= LONGEST
}
pub struct Songs {
    dir: PathBuf,
    /// What was asked for, and the song that is played for it. (A video gives way to its song.)
    list: Mutex<HashMap<String, SavedTrack>>,
    /// The ones on their way, and those that could not be had.
    tried: Mutex<HashSet<String>>,
}
impl Songs {
    pub fn new(dir: PathBuf) -> Self {
        let list = std::fs::read(dir.join(LIST))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            dir,
            list: Mutex::new(list),
            tried: Default::default(),
        }
    }
    fn file(&self, service: usize, id: &str) -> PathBuf {
        self.dir.join(cache::name(&key(service, id)))
    }
    /// The song that plays for this one, and its file.
    pub fn find(&self, service: usize, id: &str) -> Option<(Track, url::Url)> {
        let song = self.list.lock().unwrap().get(&key(service, id))?.clone();
        let path = self.file(song.service, &song.id);
        if path.metadata().ok()?.len() == 0 {
            return None;
        }
        // (heard just now)
        if let Ok(f) = std::fs::File::options().append(true).open(&path) {
            let _ = f.set_modified(SystemTime::now());
        }
        Some((song.to_track()?, url::Url::from_file_path(path).ok()?))
    }
    /// It would not play. It isn't kept again before the next start.
    pub fn forget(&self, service: usize, id: &str) {
        let song = self.list.lock().unwrap().remove(&key(service, id));
        if let Some(s) = song {
            self.tried.lock().unwrap().insert(key(s.service, &s.id));
            let _ = std::fs::remove_file(self.file(s.service, &s.id));
        }
    }
    /// Fetches a song, for everything it was asked as.
    pub async fn keep(&self, asked: Vec<String>, t: &Track, from: &url::Url) -> bool {
        let me = key(t.service, &t.id);
        if !self.tried.lock().unwrap().insert(me.clone()) {
            return false;
        }
        let path = self.file(t.service, &t.id);
        let part = path.with_extension("part");
        let done = path.is_file()
            || std::fs::create_dir_all(&self.dir).is_ok()
                && fetch(t.service, from, &part).await.is_some()
                && std::fs::rename(&part, &path).is_ok();
        let _ = std::fs::remove_file(&part);
        if !done {
            return false;
        }
        self.tried.lock().unwrap().remove(&me);
        let mut song = SavedTrack::from_track(t);
        // (where it came from is good for some hours only)
        song.uri = "about:blank".into();
        {
            let mut list = self.list.lock().unwrap();
            for id in asked.iter().chain([&t.id]) {
                list.insert(key(t.service, id), song.clone());
            }
        }
        self.tidy();
        true
    }
    fn write(&self) {
        let text = serde_json::to_vec(&*self.list.lock().unwrap());
        if let Ok(text) = text {
            let _ = soranix_core::storage::write_private_file(&self.dir.join(LIST), &text);
        }
    }
    /// The files of this cache: when each was heard last, and its size.
    fn files(&self) -> Vec<(SystemTime, u64, PathBuf)> {
        let all = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        all.filter_map(|f| {
            let m = f.metadata().ok().filter(|m| m.is_file())?;
            let stem = f.path().file_stem()?.to_str()?.to_owned();
            let ours = stem.len() == 40 && stem.bytes().all(|b| b.is_ascii_hexdigit());
            ours.then_some((m.modified().ok()?, m.len(), f.path()))
        })
        .collect()
    }
    pub fn tidy(&self) {
        self.tidy_to(ROOM)
    }
    fn tidy_to(&self, room: u64) {
        let mut files = self.files();
        files.sort();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        if total > room {
            for (_, len, path) in files {
                if total <= room / 10 * 9 {
                    break;
                }
                // (the one that plays can't be removed, and stays)
                if std::fs::remove_file(path).is_ok() {
                    total -= len
                }
            }
        }
        let mut list = self.list.lock().unwrap();
        list.retain(|_, s| self.file(s.service, &s.id).is_file());
        drop(list);
        self.write()
    }
    /// What a stopped program left half done.
    pub fn start(&self) {
        if !self.dir.is_dir() {
            return;
        }
        let list = self.list.lock().unwrap();
        let known: HashSet<_> = list.values().map(|s| self.file(s.service, &s.id)).collect();
        drop(list);
        for (_, _, path) in self.files() {
            if !known.contains(&path) {
                let _ = std::fs::remove_file(path);
            }
        }
        self.tidy()
    }
    pub fn clear(&self) {
        self.list.lock().unwrap().clear();
        self.tried.lock().unwrap().clear();
        for (_, _, path) in self.files() {
            let _ = std::fs::remove_file(path);
        }
        let _ = std::fs::remove_file(self.dir.join(LIST));
    }
}
async fn ask(url: &url::Url, range: Option<(u64, u64)>) -> Option<reqwest::Response> {
    let mut ask = catalog::client()
        .ok()?
        .get(url.clone())
        .header(USER_AGENT, AGENT);
    if let Some((from, to)) = range {
        ask = ask.header(RANGE, format!("bytes={from}-{to}"))
    }
    ask.send().await.ok().filter(|a| a.status().is_success())
}
/// All of a song into a file, or nothing.
async fn fetch(service: usize, url: &url::Url, to: &Path) -> Option<()> {
    if url.scheme() != "https" && !cfg!(test) {
        return None;
    }
    let mut out = std::fs::File::create(to).ok()?;
    if url.path().ends_with(".m3u8") || url.path().contains("/manifest/") {
        // (YouTube's pieces are only for networks that cut off its files)
        if service == YT {
            return None;
        }
        let list = catalog::read_bounded(ask(url, None).await?, 2 * 1024 * 1024).await?;
        let (mut total, mut all) = (0, vec![]);
        for piece in pieces(std::str::from_utf8(&list).ok()?, url)? {
            let bytes = catalog::read_bounded(ask(&piece, None).await?, BIGGEST as usize).await?;
            total += bytes.len() as u64;
            if total > BIGGEST {
                return None;
            }
            all.push(bytes);
            tokio::time::sleep(PAUSE / 3).await
        }
        return out.write_all(&joined(all)?).ok();
    }
    let (mut at, mut all) = (0, u64::MAX);
    while at < all {
        let answer = ask(url, Some((at, at + PART - 1))).await?;
        let whole = answer.status() != reqwest::StatusCode::PARTIAL_CONTENT;
        if whole && at > 0 {
            return None;
        }
        let long = if whole {
            answer.content_length()
        } else {
            let range = answer.headers().get(CONTENT_RANGE)?.to_str().ok()?;
            range.rsplit_once('/')?.1.parse().ok()
        };
        all = long.filter(|l| (1..=BIGGEST).contains(l))?;
        let bytes = catalog::read_bounded(answer, BIGGEST as usize).await?;
        if bytes.is_empty() {
            return None;
        }
        out.write_all(&bytes).ok()?;
        at += bytes.len() as u64;
        tokio::time::sleep(PAUSE).await
    }
    (at == all).then_some(())
}
/// The parts of an MP4 file, one after the other: what each is, and all of it.
fn boxes(mut b: &[u8]) -> Option<Vec<(&[u8], &[u8])>> {
    let mut out = vec![];
    while !b.is_empty() {
        let long = u32::from_be_bytes(b.get(..4)?.try_into().ok()?) as usize;
        let (one, rest) = (long >= 8 && long <= b.len()).then(|| b.split_at(long))?;
        out.push((&one[4..8], one));
        b = rest
    }
    Some(out)
}
/// How long a piece is, in its own unit, and that unit.
fn length(index: &[u8]) -> Option<(u32, u32)> {
    let at = |i: usize| Some(u32::from_be_bytes(index.get(i..i + 4)?.try_into().ok()?));
    let refs = if index.get(8)? == &0 { 28 } else { 36 };
    let many = (at(refs)? & 0xffff) as usize;
    let mut all = 0u32;
    for i in 0..many {
        all = all.checked_add(at(refs + 8 + i * 12)?)?
    }
    Some((all, at(16)?))
}
/// One file out of a song's pieces. Each piece of an MP4 has an index of its own, and a player
/// takes the first for the whole song: one index for all of them goes in front instead.
fn joined(pieces: Vec<Vec<u8>>) -> Option<Vec<u8>> {
    if pieces.first()?.get(4..8) != Some(b"ftyp") {
        return Some(pieces.concat()).filter(|b| !b.is_empty());
    }
    let (mut out, mut index, mut sound) = (pieces[0].clone(), vec![], vec![]);
    let mut unit = None;
    for p in &pieces[1..] {
        let (mut size, mut long) = (0u32, None);
        for (name, all) in boxes(p)? {
            match name {
                b"sidx" if long.is_none() => long = length(all),
                b"moof" | b"mdat" => {
                    size += all.len() as u32;
                    sound.extend_from_slice(all)
                }
                b"styp" | b"emsg" | b"prft" | b"free" => {}
                _ => return None,
            }
        }
        let (long, of) = long?;
        if size == 0 || *unit.get_or_insert(of) != of {
            return None;
        }
        for v in [size, long, 0x9000_0000] {
            index.extend(v.to_be_bytes())
        }
    }
    let many = u16::try_from(pieces.len() - 1).ok().filter(|n| *n > 0)?;
    out.extend((32 + index.len() as u32).to_be_bytes());
    out.extend(b"sidx");
    // Version, track, unit, begins at 0, right behind this, reserved.
    for v in [0, 1, unit?, 0, 0] {
        out.extend(v.to_be_bytes())
    }
    out.extend([0, 0]);
    out.extend(many.to_be_bytes());
    out.extend(index);
    out.extend(sound);
    Some(out)
}
/// The pieces of a finished list, in their order. None for what is locked, or a list of lists.
fn pieces(list: &str, at: &url::Url) -> Option<Vec<url::Url>> {
    let locked = |l: &str| l.starts_with("#EXT-X-KEY") && !l.contains("METHOD=NONE");
    let strange = |l: &str| l.starts_with("#EXT-X-STREAM-INF") || l.starts_with("#EXT-X-BYTERANGE");
    let lines = || list.lines().map(str::trim).filter(|l| !l.is_empty());
    if !list.starts_with("#EXTM3U")
        || lines().any(|l| locked(l) || strange(l))
        || !lines().any(|l| l == "#EXT-X-ENDLIST")
    {
        return None;
    }
    let mut out = vec![];
    for l in lines() {
        if let Some(map) = l.strip_prefix("#EXT-X-MAP:") {
            if !out.is_empty() || map.contains("BYTERANGE") {
                return None;
            }
            let name = map.split_once("URI=\"")?.1.split_once('"')?.0;
            out.push(at.join(name).ok()?)
        } else if !l.starts_with('#') {
            out.push(at.join(l).ok()?)
        }
    }
    let safe = |u: &url::Url| u.scheme() == "https" || cfg!(test);
    (!out.is_empty() && out.iter().all(safe)).then_some(out)
}

impl App {
    /// The file of a song that was kept, and the song it plays.
    pub(super) fn kept_song(&self, t: &Track) -> Option<(Track, url::Url)> {
        if !self.cfg.borrow().keep_songs || !may(t) || t.service == 5 {
            return None;
        }
        let (song, file) = self.services.songs.find(t.service, &t.id)?;
        if song.id == t.id {
            return Some((t.clone(), file));
        }
        // (the video itself is wanted, not its song)
        (!ytm::itself(&t.id)).then_some((song, file))
    }
    /// Keeps the song that has begun, and after it the one that comes next.
    pub(super) fn keep_songs(self: &Rc<Self>, t: &Track) {
        // (SoundCloud's rules for its API don't allow keeping songs)
        if t.service != YT || !self.cfg.borrow().keep_songs {
            return;
        }
        let (a, t, id) = (self.clone(), t.clone(), self.play_id.get());
        // (what plays is the sound of its video)
        let video = self.now.movie.borrow().is_some();
        glib::timeout_add_local_once(HEARD, move || {
            if a.play_id.get() != id {
                return;
            }
            let next = {
                let p = a.p.borrow();
                let next = p.queue.upcoming().first().copied();
                next.and_then(|i| p.queue.tracks.get(i))
                    .filter(|n| may(n) && n.service != 5)
                    .cloned()
            };
            // (the next one plays as its video too)
            let next = next.filter(|n| !a.wants_video() && a.kept_song(n).is_none());
            let s = a.services.clone();
            a.services.rt.spawn(async move {
                let itself = |t: &Track| t.service == YT && ytm::itself(&t.id);
                if may(&t) && t.uri.scheme() != "file" && !video && !itself(&t) {
                    s.songs.keep(ytm::asked_as(&t.id), &t, &t.uri).await;
                }
                if let Some(mut n) = next.filter(|n| !itself(n)) {
                    let asked = n.id.clone();
                    if let Ok(from) = s.resolve(&mut n).await {
                        s.songs.keep(vec![asked], &n, &from).await;
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn song(service: usize, id: &str) -> Track {
        Track {
            service,
            id: id.into(),
            kind: "track".into(),
            title: format!("Song {id}"),
            ..Track::empty()
        }
    }
    /// Serves these files, in parts when it is asked for them.
    async fn serve(files: Vec<(&'static str, Vec<u8>)>) -> url::Url {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}/", server.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut s, _)) = server.accept().await {
                let mut text = vec![0; 4096];
                let n = s.read(&mut text).await.unwrap_or(0);
                let text = String::from_utf8_lossy(&text[..n]).to_lowercase();
                let name = text.split(' ').nth(1).unwrap_or("/")[1..].to_owned();
                let found = files.iter().find(|f| f.0 == name).map(|f| &f.1);
                let range = text.split_once("range: bytes=").and_then(|t| {
                    let (a, b) = t.1.split("\r\n").next()?.split_once('-')?;
                    Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?))
                });
                let (head, body) = match (found, range) {
                    (None, _) => ("404 No\r\n".to_owned(), &[][..]),
                    (Some(f), None) => ("200 OK\r\n".to_owned(), &f[..]),
                    (Some(f), Some((a, b))) => {
                        let b = b.min(f.len() - 1);
                        let range = format!("Content-Range: bytes {a}-{b}/{}", f.len());
                        (format!("206 Part\r\n{range}\r\n"), &f[a..=b])
                    }
                };
                let long = body.len();
                let head =
                    format!("HTTP/1.1 {head}Content-Length: {long}\r\nConnection: close\r\n\r\n");
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(body).await;
            }
        });
        at.parse().unwrap()
    }
    #[tokio::test]
    async fn songs_are_kept_and_found_again() {
        let dir = tempfile::tempdir().unwrap();
        let sound: Vec<u8> = (0..PART * 2 + 77).map(|i| i as u8).collect();
        let list =
            "#EXTM3U\n#EXT-X-MAP:URI=\"init\"\n#EXTINF:9,\none\n#EXTINF:9,\ntwo\n#EXT-X-ENDLIST\n";
        let at = serve(vec![
            ("song", sound.clone()),
            ("a.m3u8", list.into()),
            ("init", b"<ID3 0".to_vec()),
            ("one", b"1".to_vec()),
            ("two", b"2".to_vec()),
        ])
        .await;
        let songs = Songs::new(dir.path().join("songs"));
        let from = |name: &str| at.join(name).unwrap();
        assert!(
            songs
                .keep(vec!["video".into()], &song(YT, "a"), &from("song"))
                .await
        );
        assert!(songs.keep(vec![], &song(5, "1"), &from("a.m3u8")).await);
        assert!(!songs.keep(vec![], &song(5, "2"), &from("nothing")).await);
        // The next start finds them, the video's song too.
        let songs = Songs::new(dir.path().join("songs"));
        songs.start();
        let read = |s: usize, id: &str| {
            let (t, file) = songs.find(s, id)?;
            Some((t.id, std::fs::read(file.to_file_path().unwrap()).unwrap()))
        };
        assert_eq!(read(YT, "video"), Some(("a".into(), sound)));
        assert_eq!(read(5, "1"), Some(("1".into(), b"<ID3 012".to_vec())));
        assert_eq!((read(5, "2"), read(YT, "1")), (None, None));
        songs.forget(5, "1");
        assert_eq!(read(5, "1"), None);
        songs.clear();
        assert_eq!((read(YT, "a"), songs.files().len()), (None, 0));
    }
    #[tokio::test]
    async fn what_was_not_heard_for_long_goes_first() {
        let dir = tempfile::tempdir().unwrap();
        let songs = Songs::new(dir.path().to_owned());
        let at = serve(vec![("song", vec![1; 1000])])
            .await
            .join("song")
            .unwrap();
        for id in ["a", "b", "c"] {
            assert!(songs.keep(vec![], &song(5, id), &at).await);
            tokio::time::sleep(Duration::from_millis(30)).await
        }
        // (a stranger's file is never touched)
        std::fs::write(dir.path().join("mine.mp3"), "x").unwrap();
        assert!(songs.find(5, "a").is_some());
        songs.tidy_to(2500);
        let left = ["a", "b", "c"].map(|id| songs.find(5, id).is_some());
        assert_eq!(left, [true, false, true]);
        assert!(dir.path().join("mine.mp3").is_file());
    }
    #[test]
    fn one_index_for_all_pieces() {
        let part = |name: &[u8], b: &[u8]| [&(b.len() as u32 + 8).to_be_bytes(), name, b].concat();
        let piece = |long: u32, sound: &[u8]| {
            let mut index = [0u32, 1, 44_100, 7, 0].map(u32::to_be_bytes).concat();
            index.extend([1u32, 99, long, 0].map(u32::to_be_bytes).concat());
            [
                part(b"styp", b"x"),
                part(b"sidx", &index),
                part(b"moof", b"m"),
                part(b"mdat", sound),
            ]
            .concat()
        };
        let init = [part(b"ftyp", b"iso5"), part(b"moov", b"v")].concat();
        let song = joined(vec![
            init.clone(),
            piece(441_000, b"one"),
            piece(100, b"three"),
        ])
        .unwrap();
        let all = boxes(&song).unwrap();
        let names: Vec<_> = all
            .iter()
            .map(|b| std::str::from_utf8(b.0).unwrap())
            .collect();
        assert_eq!(
            names,
            ["ftyp", "moov", "sidx", "moof", "mdat", "moof", "mdat"]
        );
        assert_eq!(length(all[2].1), Some((441_100, 44_100)));
        // The size of the first piece: its moof and its mdat.
        assert_eq!(all[2].1[32..36], (9u32 + 11).to_be_bytes());
        assert_eq!(joined(vec![init, b"broken".to_vec()]), None);
        assert_eq!(
            joined(vec![b"ID3 mp3".to_vec(), b"more".to_vec()]).unwrap(),
            b"ID3 mp3more"
        );
    }
    #[test]
    fn locked_and_live_lists_are_left_alone() {
        let at = "https://a.example/x/list.m3u8?k=1".parse().unwrap();
        let good = "#EXTM3U\n#EXTINF:9,\nb.mp3?s=2\n#EXT-X-ENDLIST";
        let all = pieces(good, &at).unwrap();
        assert_eq!(all[0].as_str(), "https://a.example/x/b.mp3?s=2");
        for bad in [
            "#EXTM3U\n#EXTINF:9,\nb.mp3".to_owned(),
            good.replace(
                "#EXTINF",
                "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\"\n#EXTINF",
            ),
            good.replace("#EXTINF", "#EXT-X-STREAM-INF:X\n#EXTINF"),
        ] {
            assert_eq!(pieces(&bad, &at), None)
        }
        let mut long = song(5, "1");
        assert!(may(&long));
        long.dur = 3_600_000;
        assert!(!may(&long) && !may(&song(8, "1")) && !may(&song(0, "1")));
    }
}
