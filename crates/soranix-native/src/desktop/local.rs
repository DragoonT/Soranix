//! The music on this computer: reading and watching the folders, and albums out of the tags as
//! people really have them.
use super::*;
use soranix_core::local_tags::{TAGS_V, is_supported_or_known_ext, read_own_tags};
use std::collections::{HashMap, HashSet};
use std::sync::{OnceLock, RwLock};

/// What a file says about its place in an album.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    pub album_artist: String,
    pub disc: u32,
    pub track: u32,
    /// Songs of different artists on one album.
    pub various: bool,
    /// It has a picture in it.
    pub cover: bool,
}
/// The tags of a file as they were read, good for as long as the file stays the same.
#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    changed: f64,
    size: u64,
    title: String,
    artist: String,
    album: String,
    dur: u64,
    facts: Facts,
    #[serde(default)]
    tags_version: u32,
}
impl Kept {
    fn matches(&self, changed: f64, size: u64, ext: &str) -> bool {
        // Older scans could misread WAV duration or miss MP3 tags after an extended header.
        let needs_current_tags = ext.eq_ignore_ascii_case("wav") || ext.eq_ignore_ascii_case("mp3");
        (self.changed, self.size) == (changed, size)
            && (!needs_current_tags || self.tags_version == TAGS_V)
    }
}
#[derive(Default)]
struct Known {
    files: HashMap<PathBuf, Kept>,
    new: bool,
}
fn known_file() -> PathBuf {
    cover_dir().with_file_name("songs.json")
}
fn known() -> &'static RwLock<Known> {
    static ALL: OnceLock<RwLock<Known>> = OnceLock::new();
    ALL.get_or_init(|| {
        // (tests must not touch the user's own files)
        let kept = if cfg!(test) {
            None
        } else {
            std::fs::read(known_file()).ok()
        };
        let files = kept.and_then(|b| serde_json::from_slice(&b).ok());
        RwLock::new(Known {
            files: files.unwrap_or_default(),
            new: false,
        })
    })
}
/// Write down the tags that were read, without the files that are gone.
fn keep_known(all: &HashSet<PathBuf>) {
    let mut k = known().write().unwrap();
    let before = k.files.len();
    k.files.retain(|p, _| all.contains(p));
    if !(std::mem::take(&mut k.new) || k.files.len() != before) || cfg!(test) {
        return;
    }
    if let Ok(text) = serde_json::to_vec(&k.files) {
        let file = known_file();
        let _ = std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")));
        let _ = soranix_core::storage::write_private_file(&file, &text);
    }
}
fn metadata(path: &Path) -> Option<Track> {
    let ext = path.extension()?.to_str()?;
    if !is_supported_or_known_ext(&format!(".{ext}")) {
        return None;
    }
    // A file can be moved between listing its folder and reading it here.
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let mut t = Track::file(path)?;
    let modified = m.modified().ok();
    t.added = m.created().ok().or(modified)
        .and_then(|date| date.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|date| i64::try_from(date.as_secs()).ok());
    let since = modified.and_then(|c| c.duration_since(std::time::UNIX_EPOCH).ok());
    let (changed, size) = (since.map_or(0., |d| d.as_secs_f64() * 1000.), m.len());
    let kept = known().read().unwrap().files.get(path).cloned();
    let kept = kept
        .filter(|k| k.matches(changed, size, ext))
        .or_else(|| {
            let m = read_own_tags(path).ok()?;
            let k = Kept {
                changed,
                size,
                title: m.title,
                artist: m.artist,
                album: m.album,
                dur: m.dur,
                tags_version: m.v,
                facts: Facts {
                    album_artist: m.album_artist,
                    disc: m.disc,
                    track: m.track,
                    various: m.comp,
                    cover: m.has_cover,
                },
            };
            let mut all = known().write().unwrap();
            all.files.insert(path.to_owned(), k.clone());
            all.new = true;
            Some(k)
        })?;
    (t.title, t.artist, t.album, t.dur) = (kept.title, kept.artist, kept.album, kept.dur);
    t.file = Some(Arc::new(kept.facts));
    Some(t)
}
/// All songs of My music: single files first, then the folders. Without those the user took out.
fn scan(files: Vec<PathBuf>, folders: Vec<PathBuf>, out: &HashSet<PathBuf>) -> Vec<Track> {
    let mut seen = HashSet::new();
    let mut all: Vec<PathBuf> = files.into_iter().filter(|f| f.is_file()).collect();
    for d in folders {
        let found = walkdir::WalkDir::new(d).into_iter().flatten();
        let found = found.filter(|e| e.file_type().is_file());
        all.extend(found.map(|e| e.into_path()));
    }
    all.retain(|p| !out.contains(p) && seen.insert(p.clone()));
    let songs = read_all(&all);
    keep_known(&seen);
    songs
}
/// What the files say, in the same order. Reading them is mostly waiting for the disk, so several
/// are read at a time.
pub(super) fn read_all(files: &[PathBuf]) -> Vec<Track> {
    const FEW: usize = 16;
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let workers = cores.min(8).min(files.len().div_ceil(FEW)).max(1);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut out = vec![];
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some(part) = files.chunks(FEW).nth(i) else {
                return out;
            };
            out.push((
                i,
                part.iter().filter_map(|f| metadata(f)).collect::<Vec<_>>(),
            ));
        }
    };
    let mut parts: Vec<(usize, Vec<Track>)> = std::thread::scope(|s| {
        let others: Vec<_> = (1..workers).map(|_| s.spawn(work)).collect();
        let mut parts = work();
        for o in others {
            match o.join() {
                Ok(more) => parts.extend(more),
                Err(e) => std::panic::resume_unwind(e),
            }
        }
        parts
    });
    parts.sort_by_key(|p| p.0);
    parts.into_iter().flat_map(|p| p.1).collect()
}
/// The picture in a music file, or the one next to it.
pub(super) fn picture(t: &Track) -> Option<Vec<u8>> {
    let file = t.uri.to_file_path().ok()?;
    let m = soranix_core::local_tags::read_tags(&file, true).ok()?;
    let own = m.cover.map(|c| c.data);
    own.or_else(|| std::fs::read(&m.folder_cover).ok())
}
/// Text files (.lrc, .m3u) from everywhere: UTF-8, UTF-16 with its mark, else Western letters.
pub(super) fn text_of(bytes: &[u8]) -> String {
    let wide = |b: &[u8], join: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = b.chunks_exact(2).map(|c| join([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.trim_start_matches('\u{feff}').to_owned(),
            Err(_) => bytes.iter().map(|b| *b as char).collect(),
        },
    }
}

// ---- albums -------------------------------------------------------------------------------
pub(super) struct Group {
    pub id: String,
    pub name: String,
    pub by: String,
    pub songs: Vec<Track>,
}
fn plain(s: &str) -> String {
    let words: Vec<_> = s.split_whitespace().collect();
    words.join(" ").to_lowercase()
}
/// "Queen feat. David Bowie" and "Queen, David Bowie" are "queen".
fn main_artist(s: &str) -> String {
    let first = plain(s.split([',', ';']).next().unwrap_or(""));
    let cut = [" feat ", " feat. ", " ft ", " ft. ", " featuring "]
        .iter()
        .filter_map(|w| first.find(w))
        .min();
    first[..cut.unwrap_or(first.len())].trim().to_owned()
}
/// A number of one or two digits.
fn number(s: &str) -> Option<u32> {
    let ok = (1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    ok.then(|| s.parse().ok()).flatten()
}
/// The folder "CD2" or "Disc 2 - Live" inside an album's folder.
fn disc_folder(name: &str) -> Option<u32> {
    let low = name.to_ascii_lowercase();
    let rest = ["disc", "disk", "cd"]
        .iter()
        .find_map(|w| low.strip_prefix(w))?;
    let rest = rest.trim_start();
    let rest = rest
        .strip_prefix(['-', '_', '.'])
        .unwrap_or(rest)
        .trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if rest[end..].starts_with(char::is_alphanumeric) {
        return None;
    }
    number(&rest[..end])
}
/// "Album (Disc 2)", "Album [CD 1]" and "Album - Disc 2" without that, and the number.
fn disc_of_name(tag: &str) -> (&str, u32) {
    let low = tag.to_ascii_lowercase();
    let find = || {
        let end = low.trim_end();
        let (end, open) = match end.strip_suffix([')', ']']) {
            Some(e) => (e.trim_end(), &['(', '['][..]),
            None => (end, &['-', ',', ':'][..]),
        };
        let digits = end.trim_end_matches(|c: char| c.is_ascii_digit());
        let n = number(&end[digits.len()..])?;
        let word = digits.trim_end();
        let word = ["disc", "disk", "cd"]
            .iter()
            .find_map(|w| word.strip_suffix(w))?;
        let name = word.trim_end().strip_suffix(open)?.trim_end();
        (!name.is_empty()).then_some((name.len(), n))
    };
    match find() {
        Some((len, n)) => (&tag[..len], n),
        None => (tag, 0),
    }
}
/// Albums from tags as people really have them:
/// - no album tag: the folder's one tagged album when most of its songs have it, else the
///   folder's name;
/// - "Album (Disc 2)", or a folder "CD2" inside the album's: one album, in disc order;
/// - the same name twice ("Greatest Hits"): told apart by the album artist, without one by the
///   songs' artist when a folder's songs all have the same one, else by folder.
pub(super) fn albums(songs: &[Track]) -> Vec<Group> {
    struct Song<'a> {
        t: &'a Track,
        name: &'a str,
        disc: u32,
    }
    #[derive(Default)]
    struct Folder<'a> {
        name: String,
        songs: Vec<Song<'a>>,
    }
    let none = Facts::default();
    let facts = |t: &Track| -> Facts { t.file.as_deref().unwrap_or(&none).clone() };
    let mut order: Vec<String> = vec![];
    let mut folders: HashMap<String, Folder> = HashMap::new();
    for t in songs {
        let file = t.uri.to_file_path().unwrap_or_default();
        let mut dir = file.parent().unwrap_or(Path::new("")).to_path_buf();
        let last = |d: &Path| d.file_name().map(|n| n.to_string_lossy().into_owned());
        let cd = last(&dir).and_then(|n| disc_folder(&n));
        if cd.is_some() {
            dir.pop();
        }
        let key = dir.to_string_lossy().to_lowercase();
        let (name, named) = disc_of_name(t.album.trim());
        let disc = [facts(t).disc, named, cd.unwrap_or(0)];
        let f = folders.entry(key.clone()).or_insert_with(|| {
            order.push(key);
            Folder {
                name: last(&dir).unwrap_or_default(),
                songs: vec![],
            }
        });
        f.songs.push(Song {
            t,
            name,
            disc: disc.into_iter().find(|n| *n > 0).unwrap_or(1),
        });
    }
    struct Open<'a> {
        name: String,
        by: String,
        songs: Vec<Song<'a>>,
    }
    let mut ids: Vec<String> = vec![];
    let mut found: HashMap<String, Open> = HashMap::new();
    for dir in &order {
        let Some(folder) = folders.remove(dir) else {
            continue;
        };
        let tagged: Vec<&str> = folder.songs.iter().map(|s| s.name).collect();
        let tagged: Vec<&str> = tagged.into_iter().filter(|n| !n.is_empty()).collect();
        let kinds: HashSet<String> = tagged.iter().map(|n| plain(n)).collect();
        let most = kinds.len() == 1 && tagged.len() * 2 > folder.songs.len();
        let rest = if most {
            tagged[0].to_owned()
        } else {
            folder.name.clone()
        };
        let mut here: Vec<(String, String, Vec<Song>)> = vec![];
        for s in folder.songs {
            let name = if s.name.is_empty() { &rest } else { s.name };
            let k = plain(name);
            match here.iter_mut().find(|h| h.0 == k) {
                Some(h) => h.2.push(s),
                None => here.push((k, name.to_owned(), vec![s])),
            }
        }
        for (key, name, songs) in here {
            let owner = |s: &Song| {
                let f = facts(s.t);
                if f.various && f.album_artist.is_empty() {
                    "Various Artists".to_owned()
                } else {
                    f.album_artist
                }
            };
            let owners: HashMap<String, String> = songs
                .iter()
                .map(owner)
                .filter(|o| !o.is_empty())
                .map(|o| (main_artist(&o), o))
                .collect();
            let artists: HashSet<String> = songs
                .iter()
                .filter(|s| !s.t.artist.is_empty())
                .map(|s| main_artist(&s.t.artist))
                .collect();
            for s in songs {
                // (a song without an album artist goes with the folder's only one)
                let mut by = owner(&s);
                if by.is_empty() && owners.len() == 1 {
                    by = owners.values().next().cloned().unwrap_or_default()
                }
                let who = if !by.is_empty() {
                    main_artist(&by)
                } else if artists.len() == 1 {
                    artists.iter().next().cloned().unwrap_or_default()
                } else {
                    dir.clone()
                };
                let id = if key.is_empty() {
                    String::new()
                } else {
                    format!("{key}|{who}")
                };
                let g = found.entry(id.clone()).or_insert_with(|| {
                    ids.push(id);
                    Open {
                        name: name.clone(),
                        by: String::new(),
                        songs: vec![],
                    }
                });
                if g.by.is_empty() {
                    g.by = by
                }
                g.songs.push(s)
            }
        }
    }
    let mut all: Vec<Group> = vec![];
    for id in ids {
        let Some(mut g) = found.remove(&id) else {
            continue;
        };
        g.songs.sort_by_cached_key(|s| {
            let track = match facts(s.t).track {
                0 => 9999,
                n => n,
            };
            (s.disc, track, controls::natural(s.t.uri.path()))
        });
        if g.by.is_empty() {
            let mut names: Vec<&str> = g.songs.iter().map(|s| s.t.artist.as_str()).collect();
            names.retain(|n| !n.is_empty());
            let kinds: HashSet<String> = names.iter().map(|n| main_artist(n)).collect();
            g.by = match kinds.len() {
                0 => String::new(),
                1 => names[0].to_owned(),
                _ => "Various Artists".into(),
            }
        }
        all.push(Group {
            id,
            name: g.name,
            by: g.by,
            songs: g.songs.into_iter().map(|s| s.t.clone()).collect(),
        })
    }
    all.sort_by_cached_key(|g| (controls::natural(&g.name), controls::natural(&g.by)));
    all
}
fn artists(songs: &[Track]) -> Vec<Group> {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut all: Vec<Group> = vec![];
    for t in songs {
        let name = match t.artist.trim() {
            "" => "Unknown Artist",
            n => n,
        };
        let id = name.to_lowercase();
        let i = *at.entry(id.clone()).or_insert_with(|| {
            all.push(Group {
                id,
                name: name.into(),
                by: String::new(),
                songs: vec![],
            });
            all.len() - 1
        });
        all[i].songs.push(t.clone())
    }
    all.sort_by_cached_key(|g| controls::natural(&g.name));
    all
}
/// Title, artist, album, time or file name. By artist or album, the songs of an album stay
/// together in their own order.
pub(super) fn sort(rows: &mut Vec<Track>, by: usize, back: bool) {
    use controls::natural;
    if by == 5 {
        library::sort_songs(rows, by, back);
        return;
    }
    let mut place: HashMap<String, usize> = HashMap::new();
    if matches!(by, 1 | 2) {
        let all = albums(rows).into_iter().flat_map(|g| g.songs);
        place.extend(all.enumerate().map(|(i, t)| (t.uri.to_string(), i)));
    }
    let at = |t: &Track| place.get(t.uri.as_str()).copied().unwrap_or(usize::MAX);
    let path = |t: &Track| natural(&path_of(t));
    match by {
        1 => rows.sort_by_cached_key(|t| (natural(&t.artist), at(t))),
        2 => rows.sort_by_cached_key(at),
        3 => rows.sort_by_key(|t| t.dur),
        4 => rows.sort_by_cached_key(path),
        _ => rows.sort_by_cached_key(|t| (natural(&t.title), natural(&t.artist), path(t))),
    }
    if back {
        rows.reverse()
    }
}
pub(super) fn path_of(t: &Track) -> String {
    let file = t.uri.to_file_path();
    file.map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}
fn songs(n: usize) -> String {
    format!("{n} song{}", if n == 1 { "" } else { "s" })
}
pub(super) fn local_song_count(language: usize, n: usize) -> String {
    let key = match (language, n % 10, n % 100) {
        (3, 1, last) if last != 11 => "__I18N_0__ local song",
        (3, 2..=4, last) if !(12..=14).contains(&last) => "__I18N_0__ local songs (few)",
        (3, _, _) => "__I18N_0__ local songs",
        _ if n == 1 => "__I18N_0__ local song",
        _ => "__I18N_0__ local songs",
    };
    popup::tr(language, key).replace("__I18N_0__", &n.to_string())
}
#[test]
fn local_song_counts_use_the_languages_plural_forms() {
    for (language, one, two) in [
        (0, "1 local song", "2 local songs"),
        (1, "1 lagu tempatan", "2 lagu tempatan"),
        (2, "1 música local", "2 músicas locais"),
        (3, "1 локальная песня", "2 локальные песни"),
        (4, "1 lokal låt", "2 lokala låtar"),
    ] {
        assert_eq!(local_song_count(language, 1), one);
        assert_eq!(local_song_count(language, 2), two);
    }
    for (n, expected) in [
        (0, "0 локальных песен"),
        (5, "5 локальных песен"),
        (11, "11 локальных песен"),
        (14, "14 локальных песен"),
        (21, "21 локальная песня"),
        (24, "24 локальные песни"),
        (111, "111 локальных песен"),
    ] {
        assert_eq!(local_song_count(3, n), expected);
    }
}
fn folder_name(dir: &Path) -> String {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned());
    name.unwrap_or_else(|| dir.to_string_lossy().into_owned())
}

/// What to do with files and folders that were opened or dropped.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Take {
    Show,
    Play,
    Append,
}
pub(super) type PendingTake = Box<dyn FnOnce(&Rc<App>)>;
/// The folders that are watched, and what watches them.
pub(super) type Watch = (Vec<PathBuf>, notify::RecommendedWatcher);

fn taken_songs(all: &[Track], files: &[PathBuf], folders: &[PathBuf]) -> Vec<Track> {
    if folders.is_empty() {
        let mut selected: HashMap<_, _> = files.iter().map(|path| (path.as_path(), None)).collect();
        for song in all {
            if let Ok(path) = song.uri.to_file_path() {
                if let Some(entry) = selected.get_mut(path.as_path()) {
                    *entry = Some(song);
                }
            }
        }
        return files.iter()
            .filter_map(|path| selected.remove(path.as_path()).flatten().cloned())
            .collect();
    }
    let new = |t: &&Track| {
        let p = t.uri.to_file_path().unwrap_or_default();
        files.contains(&p) || folders.iter().any(|d| p.starts_with(d))
    };
    let mut songs: Vec<Track> = all.iter().filter(new).cloned().collect();
    sort(&mut songs, 4, false);
    songs
}

impl App {
    /// Reads My music anew, and goes on.
    pub(super) fn read_local(self: &Rc<Self>, then: impl FnOnce(&Rc<Self>, bool) + 'static) {
        let (files, folders, out) = {
            let c = self.cfg.borrow();
            let out: HashSet<_> = c.left_out.iter().cloned().collect();
            (c.files.clone(), c.folders.clone(), out)
        };
        let turn = self.lib.local_turn.get() + 1;
        self.lib.local_turn.set(turn);
        let a = self.clone();
        self.services.task(
            async move {
                let read = move || scan(files, folders, &out);
                tokio::task::spawn_blocking(read).await.unwrap_or_default()
            },
            move |tracks| {
                if a.lib.local_turn.get() != turn {
                    return;
                }
                let facts = |t: &Track| {
                    let text = [&t.title, &t.artist, &t.album].map(String::from);
                    (t.uri.to_string(), text, t.dur, t.file.clone())
                };
                let new = !tracks
                    .iter()
                    .map(facts)
                    .eq(a.lib.all.borrow().iter().map(facts));
                a.lib.all.replace(tracks);
                let takes = a.lib.local_takes.take();
                then(&a, new);
                // A newer scan may replace an older scan, but still owes every file action.
                for take in takes {
                    take(&a)
                }
            },
        );
        self.watch_folders()
    }
    /// Shows a page of My music (or all songs) with what is known, and reads the files anew.
    pub(super) fn reload_local(self: &Rc<Self>, page: Option<(String, String)>) {
        let (kind, id) = page.unwrap_or_else(|| ("all".into(), String::new()));
        self.local_page(&kind, &id);
        let none = self.lib.all.borrow().is_empty();
        if none {
            self.status("Reading your music…")
        }
        self.read_local(move |a, new| {
            if a.svc() != 0 {
                return;
            }
            a.show_changes(new || none);
            if a.lib.all.borrow().is_empty() {
                a.status("No local music yet. Open a folder or files to start.")
            }
        })
    }
    /// The open page of My music with the songs as they are now.
    fn show_changes(self: &Rc<Self>, new: bool) {
        self.count_local();
        if let Some((kind, id)) = self.lib.local_page().filter(|_| new) {
            self.local_page(&kind, &id)
        }
    }
    /// The number of songs in the side bar.
    pub(super) fn count_local(&self) {
        if let Some(h) = self.lib.playlist_heading.borrow().as_ref() {
            let title = popup::tr(self.language(), "My music");
            h.set_text(&match self.lib.all.borrow().len() {
                0 => title,
                n => format!("{title} ({n})"),
            })
        }
    }
    /// Songs were added, changed or removed in one of the folders.
    fn folders_changed(self: &Rc<Self>) {
        self.read_local(|a, new| {
            if a.svc() == 0 {
                a.show_changes(new)
            }
        })
    }
    fn watch_folders(self: &Rc<Self>) {
        let folders = self.cfg.borrow().folders.clone();
        if self.watch.borrow().as_ref().is_some_and(|w| w.0 == folders) {
            return;
        }
        self.watch.take();
        if folders.is_empty() {
            return;
        }
        let (tell, mut told) = tokio::sync::mpsc::unbounded_channel();
        let list = folders.clone();
        let start = move || {
            use notify::Watcher;
            let mut w = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
                let music = |p: &PathBuf| match p.extension().and_then(|e| e.to_str()) {
                    Some(e) => is_supported_or_known_ext(&format!(".{e}")),
                    None => true,
                };
                if e.is_ok_and(|e| !e.kind.is_access() && e.paths.iter().any(music)) {
                    let _ = tell.send(());
                }
            })
            .ok()?;
            // (one that is missing now, on a disk that isn't plugged in, is tried again the next
            // time the music is read)
            let there = list.into_iter().filter(|dir| w.watch(dir, notify::RecursiveMode::Recursive).is_ok());
            Some((there.collect(), w))
        };
        let a = self.clone();
        self.services.task(
            async move { tokio::task::spawn_blocking(start).await.ok().flatten() },
            move |w| {
                let Some(w) = w.filter(|_| a.cfg.borrow().folders == folders) else {
                    return;
                };
                a.watch.replace(Some(w));
            },
        );
        let a = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            while told.recv().await.is_some() {
                // (a copied album comes file by file)
                loop {
                    glib::timeout_future(Duration::from_millis(1500)).await;
                    if std::iter::from_fn(|| told.try_recv().ok()).count() == 0 {
                        break;
                    }
                }
                let Some(a) = a.upgrade() else { return };
                a.folders_changed()
            }
        });
    }
    /// The songs of an album, an artist or a folder of My music.
    pub(super) fn local_songs(&self, t: &Track) -> Vec<Track> {
        let all = self.lib.all.borrow();
        let (by, back) = self.cfg.borrow().local_sort;
        match t.kind.as_str() {
            "album" => {
                let found = albums(&all).into_iter().find(|g| g.id == t.id);
                found.map(|g| g.songs).unwrap_or_default()
            }
            "artist" => {
                let found = artists(&all).into_iter().find(|g| g.id == t.id);
                let mut rows = found.map(|g| g.songs).unwrap_or_default();
                sort(&mut rows, by, back);
                rows
            }
            "dir" => {
                let dir = PathBuf::from(&t.id);
                let inside = |t: &&Track| t.uri.to_file_path().is_ok_and(|p| p.starts_with(&dir));
                let mut rows: Vec<Track> = all.iter().filter(inside).cloned().collect();
                sort(&mut rows, by, back);
                rows
            }
            "liked" => {
                let mut rows = all.clone();
                sort(&mut rows, by, back);
                rows
            }
            _ => vec![],
        }
    }
    /// Shows a page of My music: "all", "albums", "artists", or one "album", "artist" or "dir".
    pub(super) fn local_page(self: &Rc<Self>, kind: &str, id: &str) {
        let l = &self.lib;
        l.request_id();
        let item = Track {
            kind: kind.into(),
            id: id.into(),
            ..Track::empty()
        };
        let cards = |groups: Vec<Group>, kind: &str| -> Vec<Track> {
            let card = |g: Group| {
                let n = songs(g.songs.len());
                let with = |t: &&Track| t.file.as_ref().is_some_and(|f| f.cover);
                let first = g.songs.iter().find(with).or(g.songs.first());
                Track {
                    kind: kind.into(),
                    id: g.id,
                    title: match g.name.as_str() {
                        "" => "Unknown Album".into(),
                        _ => g.name,
                    },
                    artist: if g.by.is_empty() {
                        n
                    } else {
                        format!("{} • {n}", g.by)
                    },
                    uri: first.map_or_else(|| Track::empty().uri, |t| t.uri.clone()),
                    ..Track::empty()
                }
            };
            groups.into_iter().map(card).collect()
        };
        match kind {
            "albums" => {
                let rows = cards(albums(&l.all.borrow()), "album");
                let sub = format!("{} albums", rows.len());
                self.show_cards_page(rows, "Albums", &sub)
            }
            "artists" => {
                let rows = cards(artists(&l.all.borrow()), "artist");
                let sub = format!("{} artists", rows.len());
                self.show_cards_page(rows, "Artists", &sub)
            }
            "album" | "artist" | "dir" => {
                let rows = self.local_songs(&item);
                let n = songs(rows.len());
                let (name, sub) = match kind {
                    "dir" => (folder_name(Path::new(id)), format!("{n} · {id}")),
                    "artist" => {
                        let name = rows.first().map(|t| t.artist.clone());
                        (name.unwrap_or_default(), n)
                    }
                    _ => {
                        let all = l.all.borrow();
                        let g = albums(&all).into_iter().find(|g| g.id == id);
                        let (name, by) = g.map(|g| (g.name, g.by)).unwrap_or_default();
                        let sub = match by.as_str() {
                            "" => n,
                            by => format!("{by} • {n}"),
                        };
                        (name, sub)
                    }
                };
                let name = match name.trim() {
                    "" if kind == "album" => "Unknown Album",
                    "" => "Unknown Artist",
                    n => n,
                };
                l.show(rows, name);
                l.count.set_text(&sub)
            }
            _ => {
                let mut rows = l.all.borrow().clone();
                sort(&mut rows, l.sortby.get(), l.sort_desc.get());
                let sub = local_song_count(self.language(), rows.len());
                l.show_page(rows, "All songs");
                l.count.set_text(&sub)
            }
        }
        l.is_local(kind, id)
    }
    /// The album or the artist of a song in My music.
    pub(super) fn go_to_local(self: &Rc<Self>, t: &Track, album: bool) {
        let t = t.clone();
        let open = move |a: &Rc<Self>| {
            let all = a.lib.all.borrow().clone();
            let groups = if album { albums(&all) } else { artists(&all) };
            let found = groups
                .into_iter()
                .find(|g| g.songs.iter().any(|s| s.uri == t.uri));
            let Some(g) = found else {
                a.status("This song is not in My music");
                return;
            };
            a.to_service(0);
            a.local_page(if album { "album" } else { "artist" }, &g.id)
        };
        if self.lib.all.borrow().is_empty() {
            self.read_local(move |a, _| open(a))
        } else {
            open(self)
        }
    }
    /// Files and folders that were opened or dropped: they join My music.
    pub(super) fn take_local(self: &Rc<Self>, paths: Vec<PathBuf>, how: Take) {
        let (folders, mut files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| p.is_dir());
        files.retain(|p| {
            let ext = p.extension().and_then(|e| e.to_str());
            ext.is_some_and(|e| is_supported_or_known_ext(&format!(".{e}")))
        });
        if files.is_empty() && folders.is_empty() {
            self.status(&popup::tr(self.language(), "No supported audio files selected"));
            return;
        }
        {
            let mut c = self.cfg.borrow_mut();
            // (songs that were taken out come back when the user opens them, or their folder)
            c.left_out.retain(|p| !files.contains(p) && !folders.iter().any(|d| p.starts_with(d)));
            for f in &files {
                if !c.files.contains(f) {
                    c.files.push(f.clone())
                }
            }
            for d in &folders {
                if !c.folders.contains(d) {
                    c.folders.push(d.clone())
                }
            }
        }
        if how != Take::Append {
            self.service(0);
        }
        let last = folders.last().filter(|_| files.is_empty()).cloned();
        self.lib.local_takes.borrow_mut().push(Box::new(move |a| {
            let songs = taken_songs(&a.lib.all.borrow(), &files, &folders);
            if a.svc() == 0 {
                a.count_local();
                match &last {
                    Some(d) => a.local_page("dir", &d.to_string_lossy()),
                    None => a.local_page("all", ""),
                }
            }
            let n = songs.len();
            if n == 0 {
                a.status("No audio files found in this folder.");
                return;
            }
            match how {
                Take::Show => a.flash(
                    &format!("LOCAL LIBRARY: {} SONGS", a.lib.all.borrow().len()),
                    2000,
                ),
                Take::Play => a.play_apart(songs, None),
                Take::Append => {
                    a.p.borrow_mut().queue.append(songs);
                    a.refresh_queue();
                    let s = if n == 1 { "" } else { "S" };
                    a.flash(&format!("ADDED {n} LOCAL SONG{s} TO PLAYLIST"), 2200)
                }
            }
        }));
        self.read_local(|_, _| {});
    }
    /// Right-click on a folder in the side bar.
    pub(super) fn folder_menu(self: &Rc<Self>, dir: &Path) {
        let mut items: Actions = vec![];
        let (a, d) = (self.clone(), dir.to_owned());
        items.push((
            "Open folder in library".into(),
            Box::new(move || a.local_page("dir", &d.to_string_lossy())),
        ));
        let (a, d) = (self.clone(), dir.to_owned());
        items.push((
            "Remove folder from My music".into(),
            Box::new(move || {
                let ask = format!(
                    "Remove \"{}\" from My music?\n(Your files on disk are never deleted.)",
                    d.display()
                );
                if a.confirm(&ask) {
                    {
                        let mut c = a.cfg.borrow_mut();
                        c.folders.retain(|f| *f != d);
                        let c = &mut *c;
                        forget_out(&mut c.left_out, &d, &c.folders);
                    }
                    a.service(0)
                }
            }),
        ));
        menu(items)
    }
    /// Takes single songs out of My music. The files stay where they are.
    pub(super) fn take_out(self: &Rc<Self>, songs: &[PathBuf]) {
        {
            let mut c = self.cfg.borrow_mut();
            let c = &mut *c;
            leave_out(&mut c.files, &mut c.left_out, &c.folders, songs)
        }
        let gone = |t: &Track| t.uri.to_file_path().is_ok_and(|p| songs.contains(&p));
        self.lib.all.borrow_mut().retain(|t| !gone(t));
        self.show_changes(true);
        // A scan that started before this removal must not put the song back.
        self.folders_changed();
        self.status("Removed from My music. The files are still on your disk.")
    }
}
/// A song in one of the folders has to be remembered, or the next reading brings it back.
fn leave_out(files: &mut Vec<PathBuf>, out: &mut Vec<PathBuf>, folders: &[PathBuf], songs: &[PathBuf]) {
    files.retain(|f| !songs.contains(f));
    for p in songs {
        if folders.iter().any(|d| p.starts_with(d)) && !out.contains(p) {
            out.push(p.clone())
        }
    }
}
/// A folder is gone from My music, and what was taken out of it with it.
fn forget_out(out: &mut Vec<PathBuf>, gone: &Path, folders: &[PathBuf]) {
    out.retain(|p| !p.starts_with(gone) || folders.iter().any(|d| p.starts_with(d)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(path: &str, title: &str, artist: &str, album: &str, facts: Facts) -> Track {
        let root = if cfg!(windows) { "C:/Music" } else { "/Music" };
        Track {
            uri: url::Url::from_file_path(format!("{root}/{path}")).unwrap(),
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            file: Some(Arc::new(facts)),
            ..Track::empty()
        }
    }
    fn nr(disc: u32, track: u32) -> Facts {
        Facts {
            disc,
            track,
            ..Facts::default()
        }
    }
    fn list(songs: &[Track]) -> Vec<(String, String, String)> {
        let line = |g: Group| {
            let titles: Vec<_> = g.songs.iter().map(|t| t.title.clone()).collect();
            (g.name, g.by, titles.join(" "))
        };
        albums(songs).into_iter().map(line).collect()
    }
    fn row(a: &str, b: &str, c: &str) -> (String, String, String) {
        (a.into(), b.into(), c.into())
    }
    #[test]
    fn reopened_files_play_in_the_order_requested() {
        let tunes = [
            song("01.mp3", "First", "", "", Facts::default()),
            song("02.mp3", "Second", "", "", Facts::default()),
        ];
        let first = tunes[0].uri.to_file_path().unwrap();
        let second = tunes[1].uri.to_file_path().unwrap();
        let titles = |songs: Vec<Track>| songs.into_iter().map(|t| t.title).collect::<Vec<_>>();
        assert_eq!(
            titles(taken_songs(&tunes, &[second.clone(), first.clone(), second], &[])),
            ["Second", "First"]
        );
        assert_eq!(
            titles(taken_songs(&tunes, &[], &[first.parent().unwrap().into()])),
            ["First", "Second"]
        );
    }
    #[test]
    fn many_files_are_read_in_their_order() {
        let dir = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..133).map(|i| format!("{:03}", (i * 37) % 133)).collect();
        let mut files = vec![];
        for (i, n) in names.iter().enumerate() {
            let kind = if i % 10 == 9 { "txt" } else { "mp3" };
            let f = dir.path().join(format!("Band {n} - Song {n}.{kind}"));
            std::fs::write(&f, b"nothing").unwrap();
            files.push(f);
        }
        // The same file twice is one song, and a missing file none.
        let mut twice = files.clone();
        twice.push(files[0].clone());
        twice.push(dir.path().join("missing.mp3"));
        let songs = scan(twice, vec![dir.path().to_path_buf()], &HashSet::new());
        let wanted = names.iter().enumerate().filter(|(i, _)| i % 10 != 9);
        let wanted: Vec<_> = wanted.map(|(_, n)| format!("Song {n}")).collect();
        let titles = |s: &[Track]| s.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&songs), wanted);
        assert_eq!(songs[0].artist, "Band 000");
        // The second time they come from the notes, and a changed file is read again.
        assert_eq!(titles(&scan(files.clone(), vec![], &HashSet::new())), wanted);
        assert!(known().read().unwrap().files.contains_key(&files[0]));
        assert!(scan(vec![], vec![], &HashSet::new()).is_empty());
    }
    #[test]
    fn a_song_taken_out_stays_away_and_its_file_stays() {
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        let songs = [at("A - One.mp3"), at("A - Two.mp3")];
        for f in &songs {
            std::fs::write(f, b"nothing").unwrap()
        }
        let folders = vec![dir.path().to_path_buf()];
        // One of them was also opened as a single file, and another one from elsewhere.
        let elsewhere = std::env::temp_dir().join("elsewhere.mp3");
        let mut files = vec![songs[0].clone(), elsewhere.clone()];
        let mut out = vec![];
        leave_out(&mut files, &mut out, &folders, &[songs[0].clone(), elsewhere]);
        assert_eq!((files.len(), &out[..]), (0, &songs[..1]));
        let left = out.iter().cloned().collect();
        for _ in 0..2 {
            let found = scan(files.clone(), folders.clone(), &left);
            let names: Vec<_> = found.iter().map(|t| t.title.as_str()).collect();
            assert_eq!(names, ["Two"]);
        }
        assert!(songs[0].is_file());
        // Its folder goes: nothing has to be remembered. A folder above it still needs it.
        let mut same = out.clone();
        forget_out(&mut same, dir.path(), &folders);
        assert_eq!(same, out);
        forget_out(&mut out, dir.path(), &[]);
        assert!(out.is_empty());
    }
    #[test]
    fn discs_make_one_album() {
        let songs = [
            song("Wall/CD2/01.mp3", "c", "Pink Floyd", "The Wall", nr(0, 1)),
            song("Wall/CD1/02.mp3", "b", "Pink Floyd", "The Wall", nr(0, 2)),
            song("Wall/CD1/01.mp3", "a", "Pink Floyd", "The Wall", nr(0, 1)),
            song("X/1.mp3", "y", "Q", "Live (Disc 2)", nr(0, 1)),
            song("X/2.mp3", "x", "Q", "Live [CD 1]", nr(0, 1)),
        ];
        assert_eq!(
            list(&songs),
            [
                row("Live", "Q", "x y"),
                row("The Wall", "Pink Floyd", "a b c")
            ]
        );
        assert_eq!(disc_of_name("Now 100 - Disc 2"), ("Now 100", 2));
        assert_eq!(disc_of_name("Disc 2"), ("Disc 2", 0));
        assert_eq!(disc_of_name("Best of (2)"), ("Best of (2)", 0));
        assert_eq!(disc_folder("cd_10 live"), Some(10));
        assert_eq!(disc_folder("CD 1997"), None);
        assert_eq!(disc_folder("Discovery"), None);
    }
    #[test]
    fn album_names_that_start_like_disc_folders_are_kept() {
        let songs = [
            song("CD2Go/01.mp3", "One", "Artist", "", nr(0, 1)),
            song("Disc 2ology/01.mp3", "Two", "Artist", "", nr(0, 1)),
        ];
        assert_eq!(
            list(&songs),
            [row("CD2Go", "Artist", "One"), row("Disc 2ology", "Artist", "Two")]
        );
        assert_eq!(disc_folder("Disc 2 - Live"), Some(2));
    }
    #[test]
    fn files_that_disappear_during_a_scan_are_omitted() {
        let dir = tempfile::tempdir().unwrap();
        let still_here = dir.path().join("present.wav");
        let gone = dir.path().join("gone.wav");
        std::fs::write(&still_here, "").unwrap();
        std::fs::write(&gone, "").unwrap();
        let files = [still_here.clone(), gone.clone()];
        std::fs::remove_file(gone).unwrap();
        let songs = read_all(&files);
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].uri.to_file_path().unwrap(), still_here);
        assert_eq!(songs[0].title, "present");
    }
    #[test]
    fn old_wav_and_mp3_tags_are_read_again_once() {
        let mut entry: Kept = serde_json::from_value(json!({
            "changed": 12.0, "size": 8192, "title": "Song", "artist": "", "album": "",
            "dur": 1000, "facts": {}, "wav_duration_checked": true,
        })).unwrap();
        assert!(!entry.matches(12., 8192, "WAV"));
        assert!(!entry.matches(12., 8192, "mp3"));
        assert!(entry.matches(12., 8192, "flac"));
        entry.tags_version = TAGS_V;
        let saved = serde_json::to_vec(&entry).unwrap();
        let entry: Kept = serde_json::from_slice(&saved).unwrap();
        assert!(entry.matches(12., 8192, "WAV"));
        assert!(entry.matches(12., 8192, "mp3"));
        assert!(!entry.matches(13., 8192, "WAV"));
    }
    #[test]
    fn same_names_and_missing_tags() {
        let various = Facts {
            various: true,
            ..nr(0, 1)
        };
        let songs = [
            song("Q/1.mp3", "q", "Queen feat. X", "Greatest Hits", nr(0, 1)),
            song("A/1.mp3", "a", "Abba", "Greatest Hits", nr(0, 1)),
            // Most of the folder has the tag: the others belong to it.
            song("Q/2.mp3", "r", "Queen", "Greatest hits", nr(0, 2)),
            song("Q/3.mp3", "s", "Queen", "", nr(0, 3)),
            // No tags at all: the folder.
            song("Old tapes/2.mp3", "2", "", "", nr(0, 0)),
            song("Old tapes/10.mp3", "10", "", "", nr(0, 0)),
            song("S/1.mp3", "s1", "One", "Hits 9", various.clone()),
            song("S/2.mp3", "s2", "Two", "Hits 9", nr(0, 2)),
        ];
        assert_eq!(
            list(&songs),
            [
                row("Greatest Hits", "Abba", "a"),
                row("Greatest Hits", "Queen feat. X", "q r s"),
                row("Hits 9", "Various Artists", "s1 s2"),
                row("Old tapes", "", "2 10"),
            ]
        );
        let names: Vec<_> = artists(&songs).into_iter().map(|g| g.name).collect();
        assert_eq!(names[0], "Abba");
        assert!(names.contains(&"Unknown Artist".to_string()));
    }
    #[test]
    fn local_songs_are_sorted() {
        let songs = [
            song("b/2 x.mp3", "Zebra", "B", "One", nr(1, 2)),
            song("b/10 x.mp3", "Apple", "B", "One", nr(1, 10)),
            song("a/1.mp3", "Mango", "C", "Two", nr(1, 1)),
        ];
        let by = |n, back| {
            let mut rows = songs.to_vec();
            sort(&mut rows, n, back);
            rows.iter().map(|t| t.title.clone()).collect::<Vec<_>>()
        };
        assert_eq!(by(0, false), ["Apple", "Mango", "Zebra"]);
        assert_eq!(by(1, false), ["Zebra", "Apple", "Mango"]);
        assert_eq!(by(2, true), ["Mango", "Apple", "Zebra"]);
        assert_eq!(by(4, false), ["Mango", "Zebra", "Apple"]);
    }
    #[test]
    fn old_text_files_are_readable() {
        assert_eq!(text_of("\u{feff}é".as_bytes()), "é");
        assert_eq!(text_of(b"caf\xe9"), "café");
        assert_eq!(text_of(b"\xff\xfeh\0i\0"), "hi");
        assert_eq!(text_of(b"\xfe\xff\0h\0i"), "hi");
    }
}
