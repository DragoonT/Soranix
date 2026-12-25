//! Pictures and lists that were already fetched. Without this every scroll, tab and service
//! switch downloaded and decoded the same covers and lists again.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant, SystemTime},
};

const MEMORY: usize = 48 * 1024 * 1024;
const DISK: u64 = 150 * 1024 * 1024;
const LIST_AGE: Duration = Duration::from_secs(600);

/// Query names that carry a login in cover addresses (Navidrome, Plex, Jellyfin).
fn is_secret(service: usize, name: &str) -> bool {
    match service {
        1 => matches!(name, "u" | "t" | "s" | "p"),
        2 => name.eq_ignore_ascii_case("X-Plex-Token"),
        9 => name.eq_ignore_ascii_case("ApiKey") || name.eq_ignore_ascii_case("api_key"),
        _ => false,
    }
}
/// A cover address that may be written to disk: without the login, and nothing at all for
/// one that only works while this process runs.
pub fn public_cover(service: usize, cover: &str) -> String {
    if !matches!(service, 1 | 2 | 9) {
        return cover.to_owned();
    }
    let Ok(mut url) = url::Url::parse(cover) else {
        return String::new();
    };
    if url.path().starts_with("/proxy/stream/") {
        return String::new();
    }
    if url.query().is_none() {
        return cover.to_owned();
    }
    let keep: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| !is_secret(service, k))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    url.query_pairs_mut().clear().extend_pairs(keep);
    url.into()
}
/// A name for the file of something.
pub fn name(id: &str) -> String {
    let all = Sha256::digest(id.as_bytes());
    all.iter().take(20).map(|b| format!("{b:02x}")).collect()
}
#[derive(Default)]
struct Memory {
    map: HashMap<String, (Arc<Vec<u8>>, u64)>,
    size: usize,
    tick: u64,
}
impl Memory {
    fn get(&mut self, key: &str) -> Option<Arc<Vec<u8>>> {
        self.tick += 1;
        let entry = self.map.get_mut(key)?;
        entry.1 = self.tick;
        Some(entry.0.clone())
    }
    fn put(&mut self, key: String, bytes: Arc<Vec<u8>>, limit: usize) {
        self.tick += 1;
        self.size += bytes.len();
        if let Some((old, _)) = self.map.insert(key, (bytes, self.tick)) {
            self.size -= old.len()
        }
        if self.size > limit {
            let mut ages: Vec<_> = self.map.iter().map(|(k, v)| (v.1, k.clone())).collect();
            ages.sort_unstable();
            for (_, key) in ages {
                if self.size <= limit * 3 / 4 {
                    break;
                }
                if let Some((old, _)) = self.map.remove(&key) {
                    self.size -= old.len()
                }
            }
        }
    }
}
type Lock = tokio::sync::Mutex<()>;
pub struct Covers {
    dir: PathBuf,
    memory: Mutex<Memory>,
    busy: Mutex<HashMap<String, Weak<Lock>>>,
}
impl Covers {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            memory: Default::default(),
            busy: Default::default(),
        }
    }
    fn key(service: usize, address: &str) -> String {
        name(&format!("{service} {}", public_cover(service, address)))
    }
    pub fn remembered(&self, key: &str) -> Option<Arc<Vec<u8>>> {
        self.memory.lock().unwrap().get(key)
    }
    pub fn remember(&self, key: String, bytes: Arc<Vec<u8>>) {
        self.memory.lock().unwrap().put(key, bytes, MEMORY)
    }
    /// The picture, from memory, from disk or from `fetch`. Rows that show the same cover
    /// wait for one download instead of starting their own.
    pub async fn get(
        &self,
        service: usize,
        address: &str,
        fetch: impl std::future::Future<Output = Option<Vec<u8>>>,
    ) -> Option<Arc<Vec<u8>>> {
        // An address of the local proxy names nothing by itself and is only good for now.
        let temporary = address.contains("/proxy/stream/");
        let key = if temporary {
            format!("now {address}")
        } else {
            Self::key(service, address)
        };
        if let Some(hit) = self.remembered(&key) {
            return Some(hit);
        }
        let lock = {
            let mut busy = self.busy.lock().unwrap();
            busy.retain(|_, l| l.strong_count() > 0);
            match busy.get(&key).and_then(Weak::upgrade) {
                Some(l) => l,
                None => {
                    let l = Arc::new(Lock::default());
                    busy.insert(key.clone(), Arc::downgrade(&l));
                    l
                }
            }
        };
        let _one = lock.lock().await;
        if let Some(hit) = self.remembered(&key) {
            return Some(hit);
        }
        let path = self.dir.join(&key);
        if !temporary {
            if let Ok(bytes) = tokio::fs::read(&path).await {
                if !bytes.is_empty() {
                    let bytes = Arc::new(bytes);
                    self.remember(key, bytes.clone());
                    return Some(bytes);
                }
            }
        }
        let bytes = Arc::new(fetch.await.filter(|b| !b.is_empty())?);
        self.remember(key, bytes.clone());
        if !temporary {
            let copy = bytes.clone();
            tokio::task::spawn_blocking(move || {
                let _ = soranix_core::storage::write_private_file(&path, &copy);
            });
        }
        Some(bytes)
    }
    pub fn clear(&self) {
        *self.memory.lock().unwrap() = Memory::default();
        for f in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let _ = std::fs::remove_file(f.path());
        }
    }
    /// Keep the folder within its size, oldest pictures first. Runs once, off the UI thread.
    pub fn prune(&self) {
        let mut files: Vec<(SystemTime, u64, PathBuf)> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| {
                let m = f.metadata().ok().filter(|m| m.is_file())?;
                Some((m.modified().ok()?, m.len(), f.path()))
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        if total <= DISK {
            return;
        }
        files.sort();
        for (_, len, path) in files {
            if total <= DISK * 3 / 4 {
                break;
            }
            if std::fs::remove_file(path).is_ok() {
                total -= len
            }
        }
    }
}

/// Answers of the services' reading calls, for ten minutes or until something changes there.
#[derive(Default)]
struct ListAnswers {
    entries: HashMap<(usize, String), (Instant, Value)>,
    revisions: HashMap<usize, u64>,
}
#[derive(Default)]
pub struct Lists(Mutex<ListAnswers>);
impl Lists {
    pub fn cacheable(service: usize, op: &str) -> bool {
        // Pandora hands out the next songs of a station: never the same list twice.
        service != 6
            && matches!(
                op,
                "home"
                    | "playlists"
                    | "album"
                    | "artist"
                    | "playlist"
                    | "liked"
                    | "likedAlbums"
                    | "likedArtists"
                    | "starredMore"
                    | "browse"
            )
            || service == 5 && matches!(op, "find" | "findPage")
    }
    /// Calls that leave every list as it was.
    pub fn harmless(op: &str) -> bool {
        matches!(
            op,
            "findPage"
                | "find"
                | "shelfMore"
                | "allSongs"
                | "stream"
                | "lyrics"
                | "scrobble"
                | "nowPlaying"
                | "comments"
                | "signedIn"
                | "ping"
                | "base"
                | "account"
                | "more"
                | "sections"
                | "link"
                | "dlLink"
                | "trackLink"
                | "postComment"
                | "startPinAuth"
                | "wave"
                | "waveFeedback"
                | "getWaveSettings"
                | "isLiked"
                | "likedSlice"
        )
    }
    fn key(op: &str, args: &[Value]) -> String {
        format!("{op} {}", Value::from(args.to_vec()))
    }
    pub fn get(&self, service: usize, op: &str, args: &[Value]) -> Option<Value> {
        let lists = self.0.lock().unwrap();
        let (at, v) = lists.entries.get(&(service, Self::key(op, args)))?;
        (at.elapsed() < LIST_AGE).then(|| v.clone())
    }
    pub fn revision(&self, service: usize) -> u64 {
        self.0.lock().unwrap().revisions.get(&service).copied().unwrap_or(0)
    }
    pub fn put(&self, service: usize, op: &str, args: &[Value], v: &Value, revision: u64) {
        let mut lists = self.0.lock().unwrap();
        if lists.revisions.get(&service).copied().unwrap_or(0) != revision {
            return;
        }
        let map = &mut lists.entries;
        if map.len() >= 200 {
            map.retain(|_, (at, _)| at.elapsed() < LIST_AGE);
            if map.len() >= 200 {
                map.clear()
            }
        }
        map.insert((service, Self::key(op, args)), (Instant::now(), v.clone()));
    }
    pub fn forget(&self, service: usize) {
        let mut lists = self.0.lock().unwrap();
        let revision = lists.revisions.entry(service).or_default();
        *revision = revision.wrapping_add(1);
        lists.entries.retain(|(s, _), _| *s != service)
    }
}

const MINUTE: u64 = 60;
pub const HOUR: u64 = 60 * MINUTE;
pub const SHORT: u64 = 10 * MINUTE;
const STORE: u64 = 60 * 1024 * 1024;
const STORE_AGE: u64 = 14 * 24 * HOUR;
/// Answers of YouTube Music and SoundCloud that are still good after a restart.
pub struct Store {
    dir: PathBuf,
    /// Goes up when a service's answers are thrown away: what was asked before that is not kept.
    era: std::sync::atomic::AtomicU64,
}
/// The one for this program's folder.
pub fn store() -> &'static Store {
    static ALL: std::sync::OnceLock<Store> = std::sync::OnceLock::new();
    ALL.get_or_init(|| Store::new(super::cache_place("answers")))
}
impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            era: Default::default(),
        }
    }
    fn path(&self, service: usize, key: &str) -> PathBuf {
        self.dir.join(format!("{service}-{}.json", name(key)))
    }
    /// The files of it: how old, how big, whose.
    fn files(&self) -> Vec<(u64, u64, PathBuf)> {
        let all = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        all.filter_map(|f| {
            let (m, path) = (f.metadata().ok()?, f.path());
            let ours = path.extension()? == "json" && path.file_stem()?.len() == 42;
            ours.then(|| (Self::age(&m), m.len(), path))
        })
        .collect()
    }
    fn age(m: &std::fs::Metadata) -> u64 {
        // (from "later" than now: the clock was set back)
        let at = m.modified().ok().and_then(|at| at.elapsed().ok());
        at.map_or(0, |d| d.as_secs())
    }
    pub fn era(&self) -> u64 {
        self.era.load(std::sync::atomic::Ordering::SeqCst)
    }
    pub fn get(&self, service: usize, key: &str, good: u64) -> Option<Value> {
        let path = self.path(service, key);
        if Self::age(&path.metadata().ok()?) >= good {
            return None;
        }
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }
    /// `era` is the one from before it was asked.
    pub fn put(&self, service: usize, key: &str, v: &Value, era: u64) {
        if let (true, Ok(text)) = (self.era() == era, serde_json::to_vec(v)) {
            let _ = soranix_core::storage::write_private_file(&self.path(service, key), &text);
        }
    }
    pub fn forget(&self, service: usize) {
        self.era.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let whose = format!("{service}-");
        for (_, _, path) in self.files() {
            let name = path.file_name().and_then(|n| n.to_str());
            if name.is_some_and(|n| n.starts_with(&whose)) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    /// One answer isn't right any more.
    pub fn forget_one(&self, service: usize, key: &str) {
        let _ = std::fs::remove_file(self.path(service, key));
    }
    /// The old ones go, and more of them while there are too many.
    pub fn tidy(&self) {
        let mut files = self.files();
        files.sort();
        let mut total = 0;
        for (age, len, path) in files {
            total += len;
            if age > STORE_AGE || total > STORE {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn saved_cover_addresses_hold_no_login() {
        let nd = "https://m.example/rest/getCoverArt?u=jo&t=abc123&s=salt&v=1.16&c=Soranix&id=al-1&size=600";
        let saved = public_cover(1, nd);
        assert_eq!(
            saved,
            "https://m.example/rest/getCoverArt?v=1.16&c=Soranix&id=al-1&size=600"
        );
        assert_eq!(
            public_cover(
                2,
                "http://p:32400/library/metadata/1/thumb/2?X-Plex-Token=SECRET"
            ),
            "http://p:32400/library/metadata/1/thumb/2?"
        );
        assert_eq!(
            public_cover(1, "http://127.0.0.1:5000/proxy/stream/abc"),
            ""
        );
        let yt = "https://i.example/x?t=1&s=2";
        assert_eq!(public_cover(7, yt), yt);
        // The same picture is found again after signing in anew.
        assert_eq!(
            Covers::key(1, nd),
            Covers::key(1, &nd.replace("abc123", "zzz"))
        );
    }
    #[test]
    fn one_download_serves_every_row_and_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Builder::new_multi_thread().build().unwrap();
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let covers = Arc::new(Covers::new(dir.path().join("covers")));
        rt.block_on(async {
            let jobs: Vec<_> = (0..12)
                .map(|_| {
                    let (c, n) = (covers.clone(), count.clone());
                    tokio::spawn(async move {
                        c.get(7, "https://i.example/a.jpg", async move {
                            n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            tokio::task::yield_now().await;
                            Some(vec![1, 2, 3])
                        })
                        .await
                    })
                })
                .collect();
            for j in jobs {
                assert_eq!(*j.await.unwrap().unwrap(), vec![1, 2, 3]);
            }
        });
        assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 1);
        drop(rt); // waits for the picture to be written
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let next = Covers::new(dir.path().join("covers"));
        let hit = rt.block_on(next.get(7, "https://i.example/a.jpg", async { None }));
        assert_eq!(*hit.unwrap(), vec![1, 2, 3]);
    }
    #[test]
    fn answers_outlive_the_program_but_not_the_login() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::new(dir.path().join("answers"));
        let v = json!({"a": 1});
        s.put(7, "home", &v, s.era());
        s.put(5, "home", &v, s.era());
        let s = Store::new(dir.path().join("answers"));
        assert_eq!(s.get(7, "home", HOUR), Some(v.clone()));
        assert_eq!((s.get(7, "home", 0), s.get(7, "x", HOUR)), (None, None));
        let asked = s.era();
        s.forget(7);
        s.put(7, "home", &v, asked);
        assert_eq!(s.get(7, "home", HOUR), None);
        s.tidy();
        assert_eq!(s.get(5, "home", HOUR), Some(v));
    }
    #[test]
    fn memory_drops_the_oldest_pictures() {
        let mut m = Memory::default();
        for i in 0..20 {
            m.put(i.to_string(), Arc::new(vec![0; 10]), 100);
            m.get("0");
        }
        assert!(m.size <= 100);
        assert!(m.get("0").is_some() && m.get("19").is_some() && m.get("1").is_none());
    }
    #[test]
    fn lists_are_kept_until_something_changes() {
        let l = Lists::default();
        let revision = l.revision(1);
        l.put(1, "album", &[json!("a")], &json!([1]), revision);
        assert_eq!(l.get(1, "album", &[json!("a")]), Some(json!([1])));
        assert_eq!(l.get(1, "album", &[json!("b")]), None);
        l.forget(2);
        assert!(l.get(1, "album", &[json!("a")]).is_some());
        l.forget(1);
        l.put(1, "album", &[json!("a")], &json!([1]), revision);
        assert!(l.get(1, "album", &[json!("a")]).is_none());
        assert!(!Lists::cacheable(6, "playlist") && !Lists::harmless("like"));
    }
}
