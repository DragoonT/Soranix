//! Saves and reads the settings and the playlist. A mistake in one of the files must not
//! cost the rest of it: what can be read stays, the file with the mistake is kept beside it, and
//! there is a copy from the last good start.
use super::*;
use serde::de::DeserializeOwned;
use std::hash::{Hash, Hasher};
use std::sync::mpsc;

#[derive(Clone, Copy)]
struct Written {
    digest: u64,
    list_version: u64,
}

pub(super) struct Writer {
    written: Written,
    pending: Option<mpsc::Receiver<Written>>,
}

impl Writer {
    pub fn new(list_version: u64) -> Self {
        Self { written: Written { digest: 0, list_version }, pending: None }
    }

    pub fn list_version(&self) -> u64 {
        self.written.list_version
    }

    /// Only one snapshot can write at a time. Normal saves never wait for the disk.
    pub fn collect(&mut self, exiting: bool) -> bool {
        if let Some(pending) = &self.pending {
            let result = if exiting {
                pending.recv().map_err(|_| mpsc::TryRecvError::Disconnected)
            } else {
                pending.try_recv()
            };
            match result {
                Ok(written) => self.written = written,
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => {}
            }
            self.pending = None;
        }
        true
    }

    pub fn save(
        &mut self,
        rt: &tokio::runtime::Runtime,
        settings: Settings,
        list: Option<(SavedQueue, u64)>,
        exiting: bool,
    ) {
        let before = self.written;
        let write = move || write_state(before, &config(), &queue_file(), &settings, list);
        if exiting {
            self.written = write();
        } else {
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            rt.spawn_blocking(move || {
                let _ = tx.send(write());
            });
        }
    }
}

fn write_state(
    mut written: Written,
    settings_path: &Path,
    queue_path: &Path,
    settings: &Settings,
    list: Option<(SavedQueue, u64)>,
) -> Written {
    let write = soranix_core::storage::write_private_file;
    if let Some((list, version)) = list {
        match serde_json::to_vec(&list).map_err(Into::into).and_then(|data| write(queue_path, &data)) {
            Ok(()) => written.list_version = version,
            Err(e) => eprintln!("Playlist: {e}"),
        }
    }
    if let Ok(data) = serde_json::to_vec(settings) {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        data.hash(&mut hash);
        let digest = hash.finish();
        if digest != written.digest {
            match write(settings_path, &data) {
                Ok(()) => written.digest = digest,
                Err(e) => eprintln!("Settings: {e}"),
            }
        }
    }
    written
}

/// What had to be done to read a file, the worst last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Hurt {
    No,
    /// Something in it was left out.
    Mended,
    /// The copy from an earlier start was used.
    Older,
    /// Nothing could be read.
    Lost,
}
impl Hurt {
    /// What the user is told.
    pub(super) fn says(self) -> Option<&'static str> {
        match self {
            Self::No => None,
            Self::Mended => Some("A part of your settings or playlist was damaged. The rest is still here."),
            Self::Older => Some("Your settings or playlist were damaged. Soranix uses its last good copy."),
            Self::Lost => Some("Your settings or playlist were damaged. Soranix starts with new ones."),
        }
    }
}
/// "settings.json" is kept as "settings.last.json" (good) and "settings.broken.json".
fn beside(file: &Path, what: &str) -> PathBuf {
    file.with_extension(format!("{what}.json"))
}
fn text_of(file: &Path) -> std::io::Result<Vec<u8>> {
    let mut turn = 0;
    loop {
        match std::fs::read(file) {
            // (another program, a virus scanner for one, may hold it for a moment)
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && turn < 10 => {
                turn += 1;
                std::thread::sleep(Duration::from_millis(30))
            }
            other => return other,
        }
    }
}
/// Some editors put a mark in front of the text.
fn plain(text: &[u8]) -> &[u8] {
    text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text)
}
/// The entries of `all` that can be read. Of lists and tables that hold a wrong value, the
/// other values stay.
fn entries<T: DeserializeOwned>(all: &Value) -> Option<T> {
    let fits = |k: &str, v: Value| serde_json::from_value::<T>(json!({ k: v })).is_ok();
    // In these the place says what a value is for: without one, the others would move up.
    const BY_PLACE: [&str; 3] = ["positions", "sizes", "visible"];
    let mut good = serde_json::Map::new();
    for (k, v) in all.as_object()? {
        if fits(k, v.clone()) {
            good.insert(k.clone(), v.clone());
            continue;
        }
        let left = match v {
            Value::Array(list) if !BY_PLACE.contains(&k.as_str()) => {
                let list = list.iter().filter(|one| fits(k, json!([one])));
                Value::Array(list.cloned().collect())
            }
            Value::Object(table) => {
                let table = table.iter().filter(|(name, one)| fits(k, json!({ *name: one })));
                Value::Object(table.map(|(name, one)| (name.clone(), one.clone())).collect())
            }
            _ => continue,
        };
        if fits(k, left.clone()) {
            good.insert(k.clone(), left);
        }
    }
    serde_json::from_value(Value::Object(good)).ok()
}
/// Takes the songs that can't be read out of the mixed playlists, or the whole list would go.
fn songs_only(all: &mut Value) {
    for list in all["mixed_playlists"].as_array_mut().into_iter().flatten() {
        if let Some(songs) = list.get_mut("tracks").and_then(Value::as_array_mut) {
            songs.retain(|t| SavedTrack::deserialize(t).is_ok())
        }
    }
}
fn parse<T: DeserializeOwned>(text: &[u8]) -> Option<(T, Hurt)> {
    let text = plain(text);
    if let Ok(good) = serde_json::from_slice(text) {
        return Some((good, Hurt::No));
    }
    let mut all: Value = serde_json::from_str(&String::from_utf8_lossy(text)).ok()?;
    if all.get("mixed_playlists").is_some() {
        songs_only(&mut all)
    }
    Some((entries(&all)?, Hurt::Mended))
}
pub(super) fn read<T: DeserializeOwned + Default>(file: &Path) -> (T, Hurt) {
    let keep = |what: &str, text: &[u8]| {
        if let Err(e) = soranix_core::storage::write_private_file(&beside(file, what), text) {
            eprintln!("Settings: {e}")
        }
    };
    let text = match text_of(file) {
        Ok(text) => Some(text),
        // The first start, or the user took the file away to begin anew.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (T::default(), Hurt::No),
        Err(_) => None,
    };
    let found = text.as_deref().and_then(parse);
    if let Some(text) = text {
        if let Some((good, Hurt::No)) = found {
            keep("last", &text);
            return (good, Hurt::No);
        }
        keep("broken", &text);
    }
    if let Some(mended) = found {
        return mended;
    }
    let older = std::fs::read(beside(file, "last")).ok();
    match older.and_then(|text| parse(&text)) {
        Some((good, _)) => (good, Hurt::Older),
        None => (T::default(), Hurt::Lost),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_save_keeps_the_newer_snapshot_waiting_until_exit() {
        let mut saver = Writer::new(1);
        let (done, pending) = mpsc::channel();
        saver.pending = Some(pending);
        assert!(!saver.collect(false));
        assert_eq!(saver.list_version(), 1);
        done.send(Written { digest: 2, list_version: 3 }).unwrap();
        assert!(saver.collect(true));
        assert_eq!(saver.list_version(), 3);
        assert!(saver.pending.is_none());
    }

    #[test]
    fn a_failed_playlist_write_can_be_retried_with_newer_settings() {
        let dir = tempfile::tempdir().unwrap();
        let settings_path = dir.path().join("settings.json");
        let queue_path = dir.path().join("queue.json");
        std::fs::create_dir(&queue_path).unwrap();
        let cfg = Settings { volume: 0.25, ..Settings::default() };
        let written = write_state(
            Writer::new(0).written, &settings_path, &queue_path, &cfg,
            Some((SavedQueue::default(), 1)),
        );
        assert_eq!(written.list_version, 0);
        assert_eq!(serde_json::from_slice::<Settings>(&std::fs::read(&settings_path).unwrap()).unwrap().volume, 0.25);

        std::fs::remove_dir(&queue_path).unwrap();
        let cfg = Settings { volume: 0.75, ..cfg };
        let written = write_state(
            written, &settings_path, &queue_path, &cfg, Some((SavedQueue::default(), 2)),
        );
        assert_eq!(written.list_version, 2);
        assert!(queue_path.is_file());
        assert_eq!(serde_json::from_slice::<Settings>(&std::fs::read(&settings_path).unwrap()).unwrap().volume, 0.75);
    }

    fn song(title: &str) -> Value {
        json!({"service": 0, "id": "", "kind": "track", "artist": "A", "album": "", "dur": 1000,
            "title": title, "cover": "", "uri": "file:///C:/a.mp3"})
    }

    #[test]
    fn a_cleared_library_queue_stays_empty_after_restart() {
        let track = |title| serde_json::from_value::<SavedTrack>(song(title)).unwrap().to_track().unwrap();
        let mut own_queue = Queue::default();
        own_queue.replace(vec![track("My song")]);
        let mut library_queue = Queue::beside(&own_queue, vec![track("Library song")]);
        library_queue.arrange(&[]);

        let saved = serde_json::to_vec(&SavedQueue::from_queues(&library_queue, Some(&own_queue))).unwrap();
        let saved: SavedQueue = serde_json::from_slice(&saved).unwrap();
        let mut active = Queue::default();
        let own = saved.restore(&mut active);
        assert!(active.tracks.is_empty());
        assert_eq!(own.unwrap().tracks[0].title, "My song");

        let old_file = json!({"tracks": [song("Old playlist")]});
        let saved: SavedQueue = serde_json::from_value(old_file).unwrap();
        assert!(saved.restore(&mut active).is_none());
        assert_eq!(active.tracks[0].title, "Old playlist");
    }
    fn full() -> Value {
        json!({
            "skin": "Classic", "volume": 0.4, "language": 2, "bands": [1., 2., 3., 4., 5., 6., 7., 8., 9., 10.],
            "folders": ["C:/Music"], "sizes": [[1, 2], [3, 4]],
            "sp_picks": {"one": "a", "two": "b"},
            "mixed_playlists": [
                {"name": "First", "tracks": [song("x"), song("y")]},
                {"name": "Second", "tracks": [song("z")]}
            ]
        })
    }
    fn file(dir: &tempfile::TempDir, text: impl AsRef<[u8]>) -> PathBuf {
        let file = dir.path().join("settings.json");
        std::fs::write(&file, text).unwrap();
        file
    }
    #[test]
    fn one_wrong_value_costs_only_itself() {
        // What Soranix writes itself for a number that is none: null.
        let bad = [
            ("volume", Value::Null),
            ("language", json!("Swedish")),
            ("sizes", json!([[1, 2], "x"])),
            ("bands", json!([1., 2.])),
        ];
        for (name, value) in bad {
            let dir = tempfile::tempdir().unwrap();
            let mut all = full();
            all[name] = value;
            let text = all.to_string();
            assert!(serde_json::from_str::<Settings>(&text).is_err(), "{name}");
            let file = file(&dir, &text);
            let (s, hurt) = read::<Settings>(&file);
            assert_eq!(hurt, Hurt::Mended, "{name}");
            assert_eq!((s.skin.as_str(), s.folders.len()), ("Classic", 1), "{name}");
            assert_eq!(s.mixed_playlists.len(), 2, "{name}");
            assert_eq!(s.volume, if name == "volume" { 0.7 } else { 0.4 });
            assert!(name != "sizes" || s.sizes.is_empty(), "the others must not move up");
            let kept = std::fs::read_to_string(dir.path().join("settings.broken.json"));
            assert_eq!(kept.unwrap(), text);
        }
    }
    #[test]
    fn a_wrong_song_costs_only_itself() {
        let dir = tempfile::tempdir().unwrap();
        let mut all = full();
        all["mixed_playlists"][0]["tracks"][0]["dur"] = json!(-4);
        all["sp_picks"]["one"] = json!(7);
        let (s, hurt) = read::<Settings>(&file(&dir, all.to_string()));
        assert_eq!(hurt, Hurt::Mended);
        let lists: Vec<_> = s.mixed_playlists.iter().map(|m| (m.name.as_str(), m.tracks.len())).collect();
        assert_eq!(lists, [("First", 1), ("Second", 1)]);
        assert_eq!(s.sp_picks.keys().collect::<Vec<_>>(), ["two"]);
        let list = json!({"tracks": [song("a"), {"title": 3}, song("b")]}).to_string();
        let (q, hurt) = read::<SavedQueue>(&file(&dir, list));
        assert_eq!((q.tracks.len(), hurt), (2, Hurt::Mended));
    }
    #[test]
    fn half_a_file_gives_the_last_good_one() {
        let dir = tempfile::tempdir().unwrap();
        let whole = full().to_string();
        let (s, hurt) = read::<Settings>(&file(&dir, &whole));
        assert_eq!((s.volume, hurt), (0.4, Hurt::No));
        for text in [&whole[..whole.len() / 2], "", "\0\0\0\0"] {
            let (s, hurt) = read::<Settings>(&file(&dir, text));
            assert_eq!((s.volume, s.mixed_playlists.len(), hurt), (0.4, 2, Hurt::Older));
            assert_eq!(std::fs::read(dir.path().join("settings.broken.json")).unwrap(), text.as_bytes());
        }
        // (the good copy isn't replaced by the damaged file)
        let kept = std::fs::read_to_string(dir.path().join("settings.last.json")).unwrap();
        assert_eq!(kept, whole);
    }
    #[test]
    fn first_start_and_nothing_to_save() {
        let dir = tempfile::tempdir().unwrap();
        let none = dir.path().join("settings.json");
        assert_eq!(read::<Settings>(&none).1, Hurt::No);
        assert_eq!(read::<Settings>(&file(&dir, "{\"vol")).1, Hurt::Lost);
        // An editor's mark in front is no damage.
        let (s, hurt) = read::<Settings>(&file(&dir, format!("\u{feff}{}", full())));
        assert_eq!((s.volume, hurt), (0.4, Hurt::No));
    }
}
