//! Spotify counts how often an app asks, and then wants it to wait. The answers are kept, so
//! the same thing isn't asked twice. A short wait holds everything back; a long one is about one
//! kind of request (its quota is used up), unless a second kind is refused as well.
//!
//! Requests leave one after the other, and the kinds Spotify is quick to block are counted: past
//! a safe number per half hour, a kept answer or another way is used instead.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    time::{Instant, SystemTime},
};

/// What a request says that Spotify didn't take, or that wasn't sent because of the wait.
pub const LIMITED: &str = "The service asks to wait. Please try again later.";
/// So long an answer is as good as a new one.
const FRESH: u64 = 600;
const FRESH_RECENT: u64 = 60;
/// Older answers are only shown while Spotify wants us to wait.
const KEEP: u64 = 30 * 24 * 3600;
const LONGEST: u64 = 48 * 3600;
/// So short a wait is sat out: the user only sees that it still loads.
const SHORT: u64 = 20;
/// Longer waits are about one kind of request.
const LONG: u64 = 60;
/// The wait after "quota used up", when Spotify doesn't say how long.
const QUOTA: u64 = 1800;
/// How often a kind is asked for within `SPAN` before something else is used, if there is
/// something else.
const SAFE: [(&str, usize); 3] = [
    ("/artists/x/albums", 20),
    ("/me/playlists", 6),
    ("/playlists/x/items", 60),
];
const SPAN: u64 = 1800;
/// Requests at the same time, and the time between two; for long lists it is one at a time.
const AT_ONCE: usize = 3;
const GAP: Duration = Duration::from_millis(110);
const BULK_GAP: Duration = Duration::from_millis(350);

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    /// Until when (Unix seconds) each developer ID has to wait.
    until: HashMap<String, u64>,
    /// Until when a kind of request has to wait, by `named`.
    kinds: HashMap<String, u64>,
    /// When the kinds in `SAFE` were asked for lately.
    asked: HashMap<String, Vec<u64>>,
    /// Whose answers these are.
    user: String,
    /// Someone signed in since: nothing is shown before it is known who.
    unsure: bool,
    /// The library was changed then: what was kept before is old.
    changed: u64,
    /// The user changed the library then: what was kept before is wrong, not just old.
    edited: u64,
    /// Keys written after `changed` during this run, so same-second writes stay fresh.
    #[serde(skip)]
    refreshed: HashSet<String>,
}
pub struct Answers {
    dir: PathBuf,
    known: Mutex<Known>,
    /// Increments on sign-in, disconnect, and account switch so stale replies cannot write.
    session: AtomicU64,
    /// Something was held back since it was last looked at; true: a kept answer was shown.
    held: Mutex<Option<bool>>,
    /// The kind of request that was held back last.
    held_kind: Mutex<String>,
    held_changed: tokio::sync::watch::Sender<()>,
    line: Mutex<Line>,
    /// Serializes callers sitting out a short wait on this store.
    turn: tokio::sync::Mutex<()>,
}
#[derive(Default)]
struct Line {
    out: usize,
    last: Option<Instant>,
}
/// A place in the line, until the answer is here.
pub struct Turn<'a>(&'a Mutex<Line>);
impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap().out -= 1
    }
}
tokio::task_local! {
    static BULK: ();
}
/// Requests of a long list leave more room for what the user clicks on.
pub async fn bulk<T>(on: bool, work: impl std::future::Future<Output = T>) -> T {
    if on {
        BULK.scope((), work).await
    } else {
        work.await
    }
}
/// The kind of a request, without what it is about: ".../artists/<id>/albums?limit=50" is
/// "/artists/x/albums".
pub fn kind(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let path = path.find("/v1/").map_or(path, |i| &path[i + 3..]);
    let (mut out, mut user) = (String::new(), false);
    for part in path.split('/').filter(|p| !p.is_empty()) {
        let id = part.len() == 22 && part.bytes().all(|b| b.is_ascii_alphanumeric());
        out.push('/');
        out.push_str(if id || user { "x" } else { part });
        user = part == "users"
    }
    out
}
fn named(id: &str, kind: &str) -> String {
    format!("{id} {kind}")
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
/// The one for this program's folder.
pub fn answers() -> &'static Answers {
    static ALL: OnceLock<Answers> = OnceLock::new();
    ALL.get_or_init(|| Answers::new(root().join("spotify-saved")))
}
/// The name of an answer. None: it changes all the time, or isn't a list.
pub fn key(url: &str, query: &[(&str, &str)]) -> Option<String> {
    if url.contains("/me/player") && !url.contains("/recently-played") {
        return None;
    }
    let mut h = Sha256::new();
    h.update(url);
    for (k, v) in query {
        h.update(format!("\n{k}={v}"))
    }
    let name: String = h.finalize().iter().take(20).map(|b| format!("{b:02x}")).collect();
    let kind = if url.contains("/recently-played") { "r" } else { "a" };
    Some(format!("{kind}{name}"))
}
/// "4:12", or "1:04:12".
pub fn clock(s: u64) -> String {
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}
impl Answers {
    pub fn new(dir: PathBuf) -> Self {
        let known: Known = std::fs::read(dir.join("known.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let all = Self {
            dir,
            known: Mutex::new(known),
            session: AtomicU64::new(0),
            held: Mutex::new(None),
            held_kind: Default::default(),
            held_changed: tokio::sync::watch::channel(()).0,
            line: Default::default(),
            turn: tokio::sync::Mutex::new(()),
        };
        for f in all.files() {
            if Self::written(&f).is_none_or(|at| now().saturating_sub(at) > KEEP) {
                let _ = std::fs::remove_file(f);
            }
        }
        all
    }
    /// The kept answers, and nothing else that may be in the folder.
    fn files(&self) -> Vec<PathBuf> {
        let ours = |p: &PathBuf| {
            p.extension().is_some_and(|e| e == "json")
                && p.file_stem().is_some_and(|n| n.len() == 41)
        };
        let all = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        all.map(|f| f.path()).filter(ours).collect()
    }
    fn written(path: &std::path::Path) -> Option<u64> {
        let at = path.metadata().ok()?.modified().ok()?;
        Some(at.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs())
    }
    fn keep(&self, known: &Known) {
        if let Ok(b) = serde_json::to_vec(known) {
            let _ = soranix_core::storage::write_private_file(&self.dir.join("known.json"), &b);
        }
    }
    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.json"))
    }
    /// Spotify refused a request of this kind, and maybe said for how long; `quota`: it said
    /// that the quota is used up.
    pub fn refused(&self, id: &str, kind: &str, after: Option<u64>, quota: bool) {
        let wait = after.unwrap_or(if quota { QUOTA } else { LONG }).clamp(1, LONGEST);
        if !quota && wait <= LONG {
            return self.wait(id, Some(wait));
        }
        let (own, until) = (named(id, kind), now() + wait);
        let mut k = self.known.lock().unwrap();
        k.kinds.retain(|_, at| *at > now() && *at <= now() + LONGEST);
        let at = k.kinds.entry(own.clone()).or_default();
        *at = until.max(*at);
        let until = *at;
        // A second kind as well: then it isn't about the kind, and trying the others one by one
        // would only cost more requests.
        let start = named(id, "");
        let others = k.kinds.iter().filter(|(n, _)| **n != own && n.starts_with(&start));
        if let Some(other) = others.map(|(_, at)| *at).max() {
            let all = k.until.entry(id.into()).or_default();
            *all = other.min(until).max(if *all > now() + LONGEST { 0 } else { *all })
        }
        self.keep(&k)
    }
    /// The seconds until this kind of request may be sent.
    pub fn left_for(&self, id: &str, kind: &str) -> u64 {
        let own = self.known.lock().unwrap().kinds.get(&named(id, kind)).copied();
        let own = own.map_or(0, |at| at.saturating_sub(now()));
        self.left(id).max(if own > LONGEST { 0 } else { own })
    }
    /// The same for what was held back last.
    pub fn left_held(&self, id: &str) -> u64 {
        let kind = self.held_kind.lock().unwrap().clone();
        self.left_for(id, &kind)
    }
    /// Waits until it is this request's turn, and counts it.
    pub async fn turn(&self, id: &str, kind: &str) -> Turn<'_> {
        let bulk = BULK.try_with(|_| ()).is_ok();
        let (most, gap) = if bulk { (1, BULK_GAP) } else { (AT_ONCE, GAP) };
        let turn = loop {
            let wait = {
                let mut line = self.line.lock().unwrap();
                let since = line.last.map_or(gap, |l| l.elapsed());
                if line.out < most && since >= gap {
                    line.out += 1;
                    line.last = Some(Instant::now());
                    break Turn(&self.line);
                }
                gap.saturating_sub(since)
            };
            tokio::time::sleep(wait.max(Duration::from_millis(10))).await
        };
        if self.left_for(id, kind) == 0 && SAFE.iter().any(|(k, _)| *k == kind) {
            let mut k = self.known.lock().unwrap();
            let all = k.asked.entry(named(id, kind)).or_default();
            all.retain(|at| (now().saturating_sub(SPAN)..=now()).contains(at));
            all.push(now());
            self.keep(&k)
        }
        turn
    }
    /// This kind was asked for so often lately that Spotify may soon block it.
    pub fn enough(&self, id: &str, kind: &str) -> bool {
        let Some((_, most)) = SAFE.iter().find(|(k, _)| *k == kind) else {
            return false;
        };
        let k = self.known.lock().unwrap();
        let lately = k.asked.get(&named(id, kind)).into_iter().flatten();
        let from = now().saturating_sub(SPAN);
        lately.filter(|at| (from..=now()).contains(*at)).count() >= *most
    }
    #[cfg(test)]
    pub fn pretend_asked(&self, id: &str, kind: &str, times: usize) {
        let mut k = self.known.lock().unwrap();
        k.asked.insert(named(id, kind), vec![now(); times]);
    }
    /// The kept answer that is used when it was asked for often enough. Not one from before the
    /// user changed something: that would look as if the change was lost.
    pub fn instead(&self, id: &str, kind: &str, key: &str) -> Option<Value> {
        if !self.enough(id, kind) {
            return None;
        }
        let at = Self::written(&self.path(key))?;
        let good = at >= self.known.lock().unwrap().edited;
        good.then(|| self.read(key))?
    }
    /// It was asked for often enough, and there is no answer to show for it.
    pub fn needs_another_way(&self, id: &str, url: &str) -> bool {
        let kind = kind(url);
        self.enough(id, &kind)
            && key(url, &[]).is_none_or(|k| {
                self.fresh(&k).is_none() && self.instead(id, &kind, &k).is_none()
            })
    }
    /// Spotify said no more for now. Without a time it is asked again after a minute.
    pub fn wait(&self, id: &str, seconds: Option<u64>) {
        let mut k = self.known.lock().unwrap();
        let until = now() + seconds.unwrap_or(60).clamp(1, LONGEST);
        let at = k.until.entry(id.into()).or_default();
        *at = until.max(if *at > now() + LONGEST { 0 } else { *at });
        k.until.retain(|_, at| *at > now());
        self.keep(&k)
    }
    /// The seconds this developer ID still has to wait.
    pub fn left(&self, id: &str) -> u64 {
        let k = self.known.lock().unwrap();
        let left = k.until.get(id).map_or(0, |at| at.saturating_sub(now()));
        // (the clock of the computer was set back)
        if left > LONGEST {
            0
        } else {
            left
        }
    }
    /// Sits out a short wait, if there is one. False: it is a long one.
    pub async fn sit_out(&self, id: &str, kind: &str) -> bool {
        // (those that waited go on one after the other)
        for _ in 0..2 {
            match self.left_for(id, kind) {
                0 => return true,
                n if n > SHORT => return false,
                _ => {}
            }
            let _turn = self.turn.lock().await;
            let left = self.left_for(id, kind);
            if left > 0 && left <= SHORT {
                tokio::time::sleep(Duration::from_millis(left * 1000 + 200)).await
            }
        }
        self.left_for(id, kind) == 0
    }
    /// An answer that is still good.
    pub fn fresh(&self, key: &str) -> Option<Value> {
        let at = Self::written(&self.path(key))?;
        let good = if key.starts_with('r') { FRESH_RECENT } else { FRESH };
        let new = {
            let k = self.known.lock().unwrap();
            at > k.changed || (at == k.changed && k.refreshed.contains(key))
        };
        // (written "later" than now: the clock was set back)
        (new && at <= now() + 1 && now().saturating_sub(at) < good).then(|| self.read(key))?
    }
    pub fn session(&self) -> u64 {
        self.session.load(Ordering::SeqCst)
    }
    /// The last answer, however old, for the time of a wait of this kind.
    pub fn saved(&self, key: Option<&str>, kind: &str) -> Option<Value> {
        self.saved_if(key, kind, self.session())
    }
    pub fn saved_if(&self, key: Option<&str>, kind: &str, session: u64) -> Option<Value> {
        if self.session() != session {
            return None;
        }
        *self.held_kind.lock().unwrap() = kind.into();
        let v = key.and_then(|k| self.read(k));
        let mut held = self.held.lock().unwrap();
        *held = Some(v.is_some() || *held == Some(true));
        self.held_changed.send_replace(());
        v
    }
    fn read(&self, key: &str) -> Option<Value> {
        if self.known.lock().unwrap().unsure {
            return None;
        }
        serde_json::from_slice(&std::fs::read(self.path(key)).ok()?).ok()
    }
    #[cfg(test)]
    pub fn put(&self, key: &str, v: &Value) {
        let _ = self.put_if(key, v, self.session());
    }
    /// Writes an answer only if the signed-in session has not changed since the request began.
    pub fn put_if(&self, key: &str, v: &Value, session: u64) -> bool {
        if self.session() != session {
            return false;
        }
        let Ok(b) = serde_json::to_vec(v) else {
            return false;
        };
        let mut k = self.known.lock().unwrap();
        if self.session() != session {
            return false;
        }
        if soranix_core::storage::write_private_file(&self.path(key), &b).is_ok() {
            k.refreshed.insert(key.into());
            return true;
        }
        false
    }
    /// Something in the library was changed, or the user wants to see it anew.
    pub fn outdated(&self) {
        let mut k = self.known.lock().unwrap();
        k.changed = now();
        k.refreshed.clear();
        self.keep(&k)
    }
    /// The user changed the library.
    pub fn edited(&self) {
        self.known.lock().unwrap().edited = now();
        self.outdated()
    }
    /// Someone signs in. It may be another account.
    pub fn new_sign_in(&self) {
        let mut k = self.known.lock().unwrap();
        self.session.fetch_add(1, Ordering::SeqCst);
        k.unsure = true;
        self.keep(&k)
    }
    /// Spotify said who is signed in: what was kept for someone else goes.
    #[cfg(test)]
    pub fn owner(&self, user: &str) {
        let _ = self.owner_if(user, self.session());
    }
    /// Records the account owner only if the session is still current; returns the active session.
    pub fn owner_if(&self, user: &str, session: u64) -> Option<u64> {
        let mut k = self.known.lock().unwrap();
        if self.session() != session {
            return None;
        }
        if k.user == user && !k.unsure {
            return Some(session);
        }
        let next = if k.user != user {
            k.refreshed.clear();
            self.drop_all();
            if k.user.is_empty() {
                session
            } else {
                self.session.fetch_add(1, Ordering::SeqCst) + 1
            }
        } else {
            session
        };
        k.user = user.into();
        k.unsure = false;
        self.keep(&k);
        Some(next)
    }
    /// Forgets the answers, but not the wait.
    pub fn clear(&self) {
        let mut k = self.known.lock().unwrap();
        self.session.fetch_add(1, Ordering::SeqCst);
        k.refreshed.clear();
        self.drop_all()
    }
    fn drop_all(&self) {
        for f in self.files() {
            let _ = std::fs::remove_file(f);
        }
    }
    pub fn held(&self) -> Option<bool> {
        self.held.lock().unwrap().take()
    }
}
impl App {
    pub(super) fn watch_spotify_wait(self: &Rc<Self>) {
        let mut changes = answers().held_changed.subscribe();
        self.views[3].connect_map(|_| answers().held_changed.send_replace(()));
        self.views[3].connect_unmap(|_| answers().held_changed.send_replace(()));
        self.windows[3].connect_window_state_event(|_, event| {
            if event.changed_mask().contains(gtk::gdk::WindowState::ICONIFIED) {
                answers().held_changed.send_replace(());
            }
            glib::Propagation::Proceed
        });
        let app = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            while let Some(delay) = app.upgrade().map(|a| a.limit_tick()) {
                match delay {
                    Some(seconds) => tokio::select! {
                        _ = glib::timeout_future_seconds(seconds) => {}
                        changed = changes.changed() => if changed.is_err() { break },
                    },
                    None => if changes.changed().await.is_err() { break },
                }
            }
        });
    }
    /// Updates the visible countdown or waits until the service is due to answer again.
    fn limit_tick(self: &Rc<Self>) -> Option<u32> {
        let held = answers().held();
        let shows = self.lib.status.text();
        let ours = self.limit_says.borrow().as_ref().is_some_and(|s| *s == shows);
        let Some(tok) = (held.is_some() || self.limit_says.borrow().is_some())
            .then(|| self.sp_creds())
            .flatten()
        else {
            self.limit_says.take();
            return None;
        };
        let left = answers().left_held(tok.app_id());
        if left == 0 {
            // The wait is over.
            if self.limit_says.take().is_some() {
                if ours {
                    self.status("Spotify answers again.")
                }
                if self.svc() == SP {
                    if self.lib.sp_playlists.borrow().is_empty() {
                        self.spotify_bootstrap()
                    }
                    let empty = self.lib.rows.borrow().is_empty();
                    if empty && self.lib.title() == "Liked Songs" {
                        self.spotify_liked(None)
                    }
                }
            }
            return None;
        }
        if let Some(saved) = held {
            self.limit_saved.set(saved)
        }
        let text = format!(
            "Spotify asks to wait {}.{}",
            clock(left),
            if self.limit_saved.get() {
                " Showing your saved library."
            } else {
                " It loads after that."
            }
        );
        if held.is_some() {
            self.status(&text)
        } else if ours {
            self.lib.status.set_text(&text)
        }
        // Something else is shown now: stay quiet, but notice the end.
        self.limit_says.replace(Some(text));
        Some(if self.on_show(3) { 1 } else { left as u32 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_a_held_request_wakes_the_wait_display() {
        let dir = tempfile::tempdir().unwrap();
        let a = Answers::new(dir.path().to_path_buf());
        let mut changes = a.held_changed.subscribe();
        a.wait("mine", Some(30));
        assert!(!changes.has_changed().unwrap());
        assert_eq!(a.saved(None, "/me/tracks"), None);
        assert!(changes.has_changed().unwrap());
        changes.borrow_and_update();
        assert!(!changes.has_changed().unwrap());
    }
    #[test]
    fn answers_are_kept_and_the_wait_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let a = Answers::new(dir.path().to_path_buf());
        let k = key("https://api.spotify.com/v1/me/tracks?limit=50", &[]).unwrap();
        assert_eq!(a.fresh(&k), None);
        a.put(&k, &json!({"items": [1]}));
        assert_eq!(a.fresh(&k), Some(json!({"items": [1]})));
        a.wait("mine", Some(300));
        let a = Answers::new(dir.path().to_path_buf());
        assert!((298..=300).contains(&a.left("mine")));
        assert_eq!(a.left("shared"), 0, "each ID has its own limit");
        // A shorter answer later doesn't shorten it.
        a.wait("mine", None);
        assert!(a.left("mine") > 290);
        // After a change it is asked anew, and still there for a wait.
        a.outdated();
        assert_eq!(a.fresh(&k), None);
        assert_eq!(a.saved(Some(&k), "/me/tracks"), Some(json!({"items": [1]})));
        assert_eq!((a.held(), a.held()), (Some(true), None));
        // A fresh answer written in the same second as `outdated` is kept fresh.
        a.put(&k, &json!({"items": [2]}));
        assert_eq!(a.fresh(&k), Some(json!({"items": [2]})));
        a.outdated();
        assert_eq!(a.fresh(&k), None);
    }
    #[test]
    fn another_account_never_sees_the_kept_library() {
        let dir = tempfile::tempdir().unwrap();
        let a = Answers::new(dir.path().to_path_buf());
        let k = key("https://api.spotify.com/v1/me/tracks", &[]).unwrap();
        a.owner("jo");
        a.put(&k, &json!("jo's songs"));
        a.new_sign_in();
        let a = Answers::new(dir.path().to_path_buf());
        assert_eq!((a.fresh(&k), a.saved(Some(&k), "/me/tracks")), (None, None));
        a.owner("jo");
        assert_eq!(a.saved(Some(&k), "/me/tracks"), Some(json!("jo's songs")));
        a.new_sign_in();
        a.owner("sam");
        assert_eq!(a.saved(Some(&k), "/me/tracks"), None);
        assert!(!dir.path().join(format!("{k}.json")).exists());
    }
    #[test]
    fn stale_session_writes_cannot_overwrite_a_cleared_or_switched_cache() {
        let dir = tempfile::tempdir().unwrap();
        let a = Answers::new(dir.path().to_path_buf());
        let k = key("https://api.spotify.com/v1/me/tracks", &[]).unwrap();
        a.owner("jo");
        let jo_session = a.session();
        a.new_sign_in();
        let sam_session = a.owner_if("sam", a.session()).unwrap();
        assert!(a.put_if(&k, &json!("sam's songs"), sam_session));
        // Jo's late completion cannot overwrite Sam's cache or claim ownership.
        assert!(!a.put_if(&k, &json!("jo's songs"), jo_session));
        assert!(a.owner_if("jo", jo_session).is_none());
        assert_eq!(a.fresh(&k), Some(json!("sam's songs")));
        // Disconnecting rejects late writes from Sam too.
        a.clear();
        assert!(!a.put_if(&k, &json!("sam's late songs"), sam_session));
        assert_eq!(a.fresh(&k), None);
    }
    #[tokio::test]
    async fn a_moment_is_sat_out_and_a_long_wait_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let a = Answers::new(dir.path().to_path_buf());
        let start = std::time::Instant::now();
        assert!(a.sit_out("mine", "/me/tracks").await);
        a.wait("mine", Some(3600));
        assert!(!a.sit_out("mine", "/me/tracks").await);
        assert!(start.elapsed() < Duration::from_millis(500));
        a.wait("shared", Some(1));
        let (one, two) = tokio::join!(a.sit_out("shared", "/me/tracks"), a.sit_out("shared", "/me/tracks"));
        assert!(one && two && a.left("shared") == 0);
    }
    #[test]
    fn names_and_times() {
        assert_eq!(key("https://api.spotify.com/v1/me/player/devices", &[]), None);
        let page = |o| key("https://x/search", &[("q", "a"), ("offset", o)]);
        assert_ne!(page("0"), page("10"));
        assert_eq!((clock(252).as_str(), clock(3852).as_str()), ("4:12", "1:04:12"));
    }
    #[test]
    fn a_long_wait_is_for_its_kind_and_a_second_one_for_all() {
        assert_eq!(kind("https://api.spotify.com/v1/artists/1111111111111111111111/albums?limit=50"), "/artists/x/albums");
        assert_eq!(kind("https://api.spotify.com/v1/users/jo/playlists"), "/users/x/playlists");
        assert_eq!(kind("https://api.spotify.com/v1/me/player/recently-played"), "/me/player/recently-played");
        let dir = tempfile::tempdir().unwrap();
        let a = Answers::new(dir.path().to_path_buf());
        a.refused("me", "/me/playlists", Some(3600), false);
        let a = Answers::new(dir.path().to_path_buf());
        assert!((3598..=3600).contains(&a.left_for("me", "/me/playlists")), "it survives a restart");
        assert_eq!((a.left_for("me", "/me/tracks"), a.left("me")), (0, 0), "the others go on");
        assert_eq!(a.left_for("other", "/me/playlists"), 0);
        // Another kind, too: nothing is sent until the first of the two is over.
        a.refused("me", "/me/albums", None, true);
        assert!((1798..=1800).contains(&a.left_for("me", "/me/tracks")));
        assert!(a.left_for("me", "/me/playlists") > 3500);
        // Short ones, and those Spotify gives no time for, hold everything back as before.
        a.refused("two", "/me/albums", Some(30), false);
        assert!((28..=30).contains(&a.left_for("two", "/me/tracks")));
        a.refused("three", "/me/albums", None, false);
        assert!((58..=60).contains(&a.left_for("three", "/me/tracks")));
    }
    #[tokio::test]
    async fn asked_often_enough_the_kept_answer_is_used() {
        let dir = tempfile::tempdir().unwrap();
        let a = Answers::new(dir.path().to_path_buf());
        let (url, lists) = ("https://api.spotify.com/v1/me/playlists?limit=50", "/me/playlists");
        let k = key(url, &[]).unwrap();
        a.put(&k, &json!("lists"));
        for n in 0..6 {
            assert!(!a.enough("me", lists), "{n}");
            drop(a.turn("me", lists).await);
        }
        let a = Answers::new(dir.path().to_path_buf());
        assert!(a.enough("me", lists), "the count survives a restart");
        assert!(!a.enough("me", "/me/tracks") && !a.enough("other", lists));
        a.outdated();
        assert_eq!(a.instead("me", lists, &k), Some(json!("lists")));
        assert!(!a.needs_another_way("me", url));
        // A new playlist has to show up: then it is asked again.
        a.known.lock().unwrap().edited = now() + 5;
        assert_eq!(a.instead("me", lists, &k), None);
        assert!(a.needs_another_way("me", url));
        // After half an hour it starts anew.
        for at in a.known.lock().unwrap().asked.values_mut().flatten() {
            *at -= SPAN + 1
        }
        assert!(!a.enough("me", lists));
    }
    #[tokio::test]
    async fn requests_leave_one_after_the_other() {
        let dir = tempfile::tempdir().unwrap();
        let a = Answers::new(dir.path().to_path_buf());
        let (out, most) = (Mutex::new(0), Mutex::new(0));
        let ask = || async {
            let _turn = a.turn("me", "/me/tracks").await;
            let n = {
                let mut n = out.lock().unwrap();
                *n += 1;
                *n
            };
            let mut m = most.lock().unwrap();
            *m = n.max(*m);
            drop(m);
            tokio::time::sleep(Duration::from_millis(400)).await;
            *out.lock().unwrap() -= 1
        };
        let start = Instant::now();
        drop(a.turn("me", "/me/tracks").await);
        assert!(start.elapsed() < Duration::from_millis(50), "the first one doesn't wait");
        tokio::join!(ask(), ask(), ask(), ask(), ask());
        assert_eq!(*most.lock().unwrap(), 3);
        // A long list: one at a time, and more time between them.
        *most.lock().unwrap() = 0;
        let start = Instant::now();
        tokio::join!(bulk(true, ask()), bulk(true, ask()), bulk(true, ask()));
        assert_eq!(*most.lock().unwrap(), 1);
        assert!(start.elapsed() >= Duration::from_millis(1100));
    }
}
