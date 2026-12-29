//! Spotify Premium through Soloist, Spotify's own headless player, for the accounts Spotify
//! doesn't let librespot stream for. It runs hidden and Soranix controls it over a socket on this
//! computer. Its sound goes through Soranix without a virtual sound card: see `tap`.
//!
//! The user gets a key of their own from Spotify, and Soranix fetches the program from Spotify's
//! server; it is never passed on. The key is kept locked by Windows and isn't written anywhere
//! else. The socket has no login, so it only listens on 127.0.0.1.
use super::{
    librespot_player::LibrespotClock,
    popup::tr,
    tap::{self, Level},
    *,
};
use futures_util::{SinkExt, StreamExt};
use std::{
    io::Read,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        mpsc, Mutex,
    },
    time::Instant,
};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::tungstenite::Message;

const DOWNLOAD: &str = "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip";
const KEY_PAGE: &str = "https://developer.spotify.com/dashboard/soloist";
/// The name in the device list of the Spotify apps.
/// Not just "Soranix": Spotify keeps listing players that are gone, and another Soranix used that.
const DEVICE: &str = "Soranix Player";
const MOST: u64 = 400 << 20;

// ---- the key and the program ----

fn home() -> PathBuf {
    root().join("soloist")
}
fn key_path() -> PathBuf {
    root().join("soloist_key.json")
}
fn valid_key(key: &str) -> bool {
    (16..=512).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.~+/=".contains(&b))
}
fn load_key() -> Option<String> {
    vault::load::<String>(&key_path()).filter(|k| valid_key(k))
}
/// The program in use: `builds/current` names its folder.
fn program() -> Option<PathBuf> {
    current_exe(&home().join("builds"))
}
fn current_exe(builds: &Path) -> Option<PathBuf> {
    let current = std::fs::read_to_string(builds.join("current")).ok()?;
    let name = current.trim();
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    find(&builds.join(name), 3)
}
fn find(dir: &Path, depth: u32) -> Option<PathBuf> {
    let exe = dir.join("soloist.exe");
    if exe.is_file() {
        return Some(exe);
    }
    if depth == 0 {
        return None;
    }
    let inside = std::fs::read_dir(dir).ok()?.flatten();
    inside
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .find_map(|e| find(&e.path(), depth - 1))
}
/// Fetches Spotify's current build. `part` gets how much of it is here, in percent.
async fn download(part: Arc<AtomicU32>) -> std::result::Result<(), String> {
    let lost = |_| "Couldn't reach Spotify's download server".to_string();
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(lost)?;
    let mut answer = client.get(DOWNLOAD).send().await.map_err(lost)?;
    if !answer.status().is_success() {
        return Err(format!(
            "Spotify's download server answered {}",
            answer.status().as_u16()
        ));
    }
    let all = answer.content_length().unwrap_or(25 << 20).max(1);
    let mut bytes = Vec::new();
    while let Some(more) = answer
        .chunk()
        .await
        .map_err(|_| "The download was interrupted. Try again".to_string())?
    {
        bytes.extend_from_slice(&more);
        if bytes.len() as u64 > MOST {
            return Err("The download is far bigger than it should be".into());
        }
        part.store((bytes.len() as u64 * 100 / all).min(99) as u32, Relaxed);
    }
    tokio::task::spawn_blocking(move || install(&bytes, &home().join("builds")))
        .await
        .map_err(|_| "Could not unpack Soloist".to_string())?
}
fn install(bytes: &[u8], builds: &Path) -> std::result::Result<(), String> {
    let name = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
        .to_string();
    let dir = builds.join(&name);
    let done = unpack(bytes, &dir).and_then(|()| {
        let exe = find(&dir, 3).ok_or("The download has no soloist.exe")?;
        if !tap::signed(&exe) {
            return Err("The download isn't signed by its maker, so it was thrown away".into());
        }
        std::fs::write(builds.join("current"), &name).map_err(|e| e.to_string())
    });
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
        return done;
    }
    // The older builds go, except one that still runs: Windows holds on to its files.
    for old in std::fs::read_dir(builds).into_iter().flatten().flatten() {
        let ours = old
            .file_name()
            .to_str()
            .is_some_and(|n| n != name && n.bytes().all(|b| b.is_ascii_digit()));
        if ours && old.path().is_dir() {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    Ok(())
}
fn unpack(bytes: &[u8], dir: &Path) -> std::result::Result<(), String> {
    let text = |e: std::io::Error| e.to_string();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| "The download is damaged. Try again".to_string())?;
    std::fs::create_dir_all(dir).map_err(text)?;
    let mut left = 2 * MOST;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        // (a name that leads out of the folder has no enclosed name)
        let path = dir.join(entry.enclosed_name().ok_or("The download has a bad path")?);
        if entry.is_dir() {
            std::fs::create_dir_all(&path).map_err(text)?;
            continue;
        }
        if let Some(up) = path.parent() {
            std::fs::create_dir_all(up).map_err(text)?;
        }
        let mut file = std::fs::File::create(&path).map_err(text)?;
        left -= std::io::copy(&mut (&mut entry).take(left), &mut file).map_err(text)?;
        if left == 0 {
            return Err("The download is far bigger than it should be".into());
        }
    }
    Ok(())
}

// ---- the sound ----

/// How far Soloist is turned down in Windows' mixer: 80 dB, which nobody hears under the same
/// song at its full level. The copy is brought back up by as much; floats lose nothing.
const DOWN: f32 = 0.0001;

/// Takes Soloist's sound to the player's pipeline.
struct Sound {
    slot: Arc<Mutex<Option<gst::Element>>>,
    /// Sound may pass: not between songs, while paused or while seeking.
    open: AtomicBool,
    /// The user wants to hear the song: not after a pause or a stop.
    wanted: AtomicBool,
    /// On the way to another place in the song.
    seeking: AtomicBool,
    /// What the copy is multiplied by; 0 while it isn't known how loud Soloist is.
    gain: AtomicU32,
    /// Windows can't copy it: Soloist plays straight to the speakers.
    direct: AtomicBool,
    level: Mutex<Option<mpsc::Sender<()>>>,
    /// When the first sound of a song passed, for the time it took to start.
    first: Mutex<Option<Instant>>,
}
impl Sound {
    fn new(slot: Arc<Mutex<Option<gst::Element>>>) -> Self {
        Self {
            slot,
            open: AtomicBool::new(false),
            wanted: AtomicBool::new(true),
            seeking: AtomicBool::new(false),
            gain: AtomicU32::new(0),
            direct: AtomicBool::new(false),
            level: Mutex::new(None),
            first: Mutex::new(None),
        }
    }
    /// It is shut, and nothing speaks against opening it once the song runs.
    fn may_open(&self) -> bool {
        !self.open.load(Relaxed) && self.wanted.load(Relaxed) && !self.seeking.load(Relaxed)
    }
    /// Have a look at Soloist's place in Windows' mixer right now.
    fn check(&self) {
        if let Some(tx) = self.level.lock().unwrap().as_ref() {
            let _ = tx.send(());
        }
    }
    /// The sound at the level it had before it was turned down, or nothing when it can't be
    /// told. This never makes loud what wasn't: somebody may move the slider in the mixer.
    fn restore(&self, sound: &[f32]) -> Option<Vec<f32>> {
        let gain = f32::from_bits(self.gain.load(Relaxed));
        let peak = sound.iter().fold(0f32, |a, x| a.max(x.abs()));
        if gain == 0. {
            return None;
        }
        if !peak.is_finite() || peak * gain > 1.6 {
            self.gain.store(0, Relaxed);
            self.check();
            return None;
        }
        Some(sound.iter().map(|x| x * gain).collect())
    }
    fn hear(&self, sound: &[f32]) {
        if !self.open.load(Relaxed) {
            return;
        }
        let Some(sound) = self.restore(sound) else {
            return;
        };
        if sound.iter().any(|x| x.abs() > 0.0005) {
            self.first.lock().unwrap().get_or_insert_with(Instant::now);
        }
        push(&self.slot, &sound);
    }
}
fn push(slot: &Mutex<Option<gst::Element>>, sound: &[f32]) {
    let bytes: Vec<u8> = sound.iter().flat_map(|x| x.to_le_bytes()).collect();
    let src = slot.lock().unwrap().clone();
    if let Some(src) = src {
        let _ = src
            .emit_by_name::<gst::FlowReturn>("push-buffer", &[&gst::Buffer::from_mut_slice(bytes)]);
    }
}
/// Keeps Soloist turned down for as long as it runs. Ends when the sender goes.
fn keep_down(pid: u32, sound: &Sound, rx: mpsc::Receiver<()>) {
    let mut mixer = tap::Mixer::new(pid);
    let (mut hurry, mut fights) = (Instant::now(), vec![]);
    loop {
        let wait = if hurry.elapsed() < Duration::from_secs(10) && mixer.is_empty() {
            Duration::from_millis(10)
        } else if sound.open.load(Relaxed) {
            Duration::from_millis(400)
        } else {
            Duration::from_secs(3600)
        };
        match rx.recv_timeout(wait) {
            Ok(()) => {
                hurry = Instant::now();
                mixer.forget()
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        if sound.direct.load(Relaxed) {
            continue;
        }
        match mixer.set(DOWN) {
            Level::Changed => {
                sound.gain.store(0, Relaxed);
                fights.retain(|t: &Instant| t.elapsed() < Duration::from_secs(10));
                fights.push(Instant::now());
                if fights.len() > 8 {
                    // Something else wants it loud. Then it plays without the equalizer.
                    sound.direct.store(true, Relaxed);
                    mixer.set(1.);
                    continue;
                }
                // What was on its way at the old level.
                std::thread::sleep(Duration::from_millis(50));
                sound.gain.store((1. / DOWN).to_bits(), Relaxed)
            }
            Level::Same if sound.gain.load(Relaxed) == 0 => {
                std::thread::sleep(Duration::from_millis(50));
                sound.gain.store((1. / DOWN).to_bits(), Relaxed)
            }
            Level::Same | Level::NoSound => {}
        }
    }
}

// ---- the conversation with Soloist ----

enum Cmd {
    /// A song, and the number Soranix gave to this playing of it.
    Play(Wanted, u64),
    /// The queued song plays already: this is its number.
    Follows(u64),
    /// This song comes right after the one that plays.
    Queue(String),
    Resume,
    Pause,
    Stop,
    Seek(u32),
    Volume(u32),
}
#[derive(Clone, Debug, PartialEq)]
enum News {
    Ready,
    /// It has no account yet.
    Pair,
    Playing(u64),
    /// Paused, maybe on the phone.
    Paused(u64),
    /// The song ended.
    Ended(u64),
    /// The song ended and the queued one plays already.
    Next(u64, String),
    /// It was asked for more than once, and Soloist plays something else.
    Failed(u64),
    Refused(String),
    Gone(Option<i32>),
}
/// A song as Soranix knows it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Wanted {
    uri: String,
    title: String,
    ms: u64,
}
impl Wanted {
    fn new(t: &Track) -> Self {
        Self {
            uri: uri_of(t),
            title: t.title.clone(),
            ms: t.dur,
        }
    }
    /// Another release of this song: Spotify may play that one instead, under its own name.
    fn is(&self, item: &Value) -> bool {
        let d = &item["decorations"];
        let title = d["identity"]["name"].as_str().map(plain).unwrap_or_default();
        let ms = d["playback"]["duration_ms"].as_f64().unwrap_or(0.);
        !title.is_empty() && title == plain(&self.title)
            || self.ms > 0 && ms > 0. && (ms - self.ms as f64).abs() < 1500.
    }
}
/// "Song - Remastered 2011" and "Song (feat. Band)" are "song".
fn plain(title: &str) -> String {
    let end = [" - ", " (", " ["].iter().filter_map(|c| title.find(c)).min();
    let start = title[..end.unwrap_or(title.len())].trim();
    let start = if start.is_empty() { title } else { start };
    start.trim().to_lowercase()
}

/// What Soloist plays, from its messages. Soranix has its own playlist: whatever Soloist goes on
/// with by itself only says that the song is over.
#[derive(Default)]
struct Follow {
    /// The song that should play.
    wanted: Wanted,
    /// It isn't there yet.
    asked: bool,
    /// When it has to be there. Unset until Soloist talks about something else instead.
    until: Option<Instant>,
    /// How often it was asked for once more.
    again: u32,
    /// What else Soloist talks about has no name: it may be another release of the song.
    nameless: Option<String>,
    /// Since when it plays. None: long enough, or the user went to another place in it.
    fresh: Option<Instant>,
    /// The song as Soloist calls it: Spotify may answer with another release of the same one.
    ours: Option<String>,
    queued: Option<String>,
    current: Option<String>,
    playing: bool,
    paired: bool,
    active: bool,
}
#[derive(Debug, PartialEq)]
enum Heard {
    Ready,
    Pair,
    /// The song asked for is there.
    Started,
    Position(u64, bool),
    Playing(bool),
    Paused,
    /// It was there and isn't any more, too early for its end.
    Lost,
    Ended,
    Next(String),
    Failed,
    Refused(String),
}
/// So long after its start a song can't be over: what sounds like its end is news from before.
const FRESH: Duration = Duration::from_secs(6);
/// How long the song may take to come while Soloist talks about another one.
const PATIENCE: Duration = Duration::from_millis(2500);
/// The same, when it was there and went away again.
const JUMPED: Duration = Duration::from_millis(900);
impl Follow {
    fn ask(&mut self, wanted: Wanted) {
        *self = Self {
            wanted,
            asked: true,
            current: self.current.take(),
            playing: self.playing,
            paired: self.paired,
            active: self.active,
            ..Default::default()
        }
    }
    fn forget(&mut self) {
        self.asked = false;
        self.until = None;
        self.fresh = None;
        self.ours = None
    }
    /// It has only just begun, so it can't be over.
    fn is_fresh(&self) -> bool {
        self.fresh.is_some_and(|t| t.elapsed() < FRESH)
            && (self.wanted.ms == 0 || self.wanted.ms > 15_000)
    }
    fn wait(&mut self, time: Duration) {
        // (a slow network gets more time each time)
        let time = time * (self.again + 1);
        self.until.get_or_insert_with(|| Instant::now() + time);
    }
    fn begins(&mut self, uri: &str, out: &mut Vec<Heard>) {
        self.asked = false;
        self.until = None;
        self.nameless = None;
        self.ours = Some(uri.into());
        self.fresh = Some(Instant::now());
        out.push(Heard::Started)
    }
    /// It is gone. That is its end, unless it has only just begun.
    fn gone(&mut self, out: &mut Vec<Heard>) {
        self.ours = None;
        if self.is_fresh() {
            self.asked = true;
            self.wait(JUMPED);
            out.push(Heard::Lost)
        } else {
            self.fresh = None;
            out.push(Heard::Ended)
        }
    }
    /// The song didn't come. True: ask for it again.
    fn late(&mut self, out: &mut Vec<Heard>) -> bool {
        self.until = None;
        if !self.asked {
            return false;
        }
        if self.again < 2 {
            self.again += 1;
            return true;
        }
        match self.nameless.take() {
            Some(uri) => self.begins(&uri, out),
            None => {
                self.forget();
                out.push(Heard::Failed)
            }
        }
        false
    }
    fn item(&mut self, item: &Value, out: &mut Vec<Heard>) {
        let Some(uri) = item["uri"].as_str().filter(|u| !u.is_empty()) else {
            return;
        };
        let before = self.current.replace(uri.into());
        if self.asked {
            // Soloist still names the song before, or the one from last time.
            if self.wanted.uri == uri || self.wanted.is(item) {
                self.begins(uri, out)
            } else if self.until.is_some() || before.as_deref() != Some(uri) {
                let name = &item["decorations"]["identity"]["name"];
                self.nameless = name.as_str().is_none_or(str::is_empty).then(|| uri.into());
                self.wait(PATIENCE)
            }
        } else if self.ours.as_deref().is_some_and(|o| o != uri) {
            if self.queued.as_deref() == Some(uri) {
                self.queued = None;
                self.ours = Some(uri.into());
                self.fresh = None;
                out.push(Heard::Next(uri.into()))
            } else if self.is_fresh() && self.wanted.is(item) {
                // (it gives the song the name of the release it really plays)
                self.ours = Some(uri.into())
            } else {
                self.queued = None;
                self.gone(out)
            }
        }
    }
    fn status(&mut self, status: &Value, out: &mut Vec<Heard>) {
        let Some(status) = status.as_str() else {
            return;
        };
        self.playing = status == "playing";
        if matches!(status, "idle" | "stopped") && !self.asked && self.ours.is_some() {
            self.gone(out);
            return;
        }
        if matches!(status, "idle" | "stopped") && self.asked {
            self.wait(PATIENCE)
        }
        out.push(Heard::Playing(self.playing));
        if status == "paused" {
            out.push(Heard::Paused)
        }
    }
    fn position(&self, p: &Value, out: &mut Vec<Heard>) {
        if let Some(ms) = p["position_ms"].as_f64() {
            let moves = p["speed"].as_f64().map_or(self.playing, |s| s > 0.);
            out.push(Heard::Position(ms.max(0.) as u64, moves))
        }
    }
    fn on(&mut self, v: &Value) -> Vec<Heard> {
        let mut out = vec![];
        if let Some(on) = v["is_active"].as_bool() {
            self.active = on
        }
        match v["type"].as_str().unwrap_or_default() {
            "auth_state" => {
                self.paired = v["logged_in"].as_bool() == Some(true);
                out.push(if self.paired {
                    Heard::Ready
                } else {
                    Heard::Pair
                })
            }
            "playback_state" => {
                self.item(&v["item"], &mut out);
                self.status(&v["status"], &mut out);
                self.position(&v["position"], &mut out)
            }
            "track_changed" => self.item(&v["item"], &mut out),
            "playback_changed" => self.status(&v["status"], &mut out),
            "position_sync" => self.position(&v["position"], &mut out),
            "error" => out.push(Heard::Refused(
                v["message"]
                    .as_str()
                    .unwrap_or("error")
                    .chars()
                    .take(160)
                    .collect(),
            )),
            _ => {}
        }
        out
    }
}

pub(super) struct Soloist {
    tx: UnboundedSender<Cmd>,
    pub clock: Arc<Mutex<LibrespotClock>>,
    sound: Arc<Sound>,
    asked_at: Cell<Instant>,
    /// The last button that was pressed here: what Soloist says right after may be older.
    pressed: Cell<Instant>,
    ready: Cell<bool>,
    /// It says it has no account.
    unpaired: Cell<bool>,
    /// Soranix is handing it the account.
    signing: Cell<bool>,
    /// That didn't work: the user has to pick it in a Spotify app.
    by_hand: Cell<bool>,
    tried: Cell<Option<Instant>>,
    /// The program, once it runs.
    pid: Arc<AtomicU32>,
    queued: RefCell<Option<String>>,
}
impl Soloist {
    fn new(
        tx: UnboundedSender<Cmd>,
        clock: Arc<Mutex<LibrespotClock>>,
        sound: Arc<Sound>,
        pid: Arc<AtomicU32>,
    ) -> Self {
        Self {
            tx,
            clock,
            sound,
            asked_at: Cell::new(Instant::now()),
            pressed: Cell::new(Instant::now()),
            ready: Cell::new(false),
            unpaired: Cell::new(false),
            signing: Cell::new(false),
            by_hand: Cell::new(false),
            tried: Cell::new(None),
            pid,
            queued: RefCell::new(None),
        }
    }
    pub fn is_active(&self) -> bool {
        self.clock.lock().unwrap().active
    }
    pub fn direct(&self) -> bool {
        self.sound.direct.load(Relaxed)
    }
    fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }
    fn play(&self, wanted: Wanted, id: u64) {
        // The song before falls silent now, not when Soloist gets to it.
        self.sound.open.store(false, Relaxed);
        self.sound.wanted.store(true, Relaxed);
        self.sound.seeking.store(false, Relaxed);
        self.sound.first.lock().unwrap().take();
        self.queued.take();
        self.asked_at.set(Instant::now());
        self.pressed.set(Instant::now());
        *self.clock.lock().unwrap() = LibrespotClock {
            active: true,
            duration_ms: wanted.ms,
            ..Default::default()
        };
        self.send(Cmd::Play(wanted, id))
    }
    /// The queued song plays already: it is this one now.
    fn adopt(&self, ms: u64, id: u64) {
        self.queued.take();
        self.send(Cmd::Follows(id));
        *self.clock.lock().unwrap() = LibrespotClock {
            active: true,
            playing: true,
            duration_ms: ms,
            ..Default::default()
        }
    }
    fn hold(&self, playing: bool) {
        self.sound.wanted.store(playing, Relaxed);
        self.sound.open.store(playing, Relaxed);
        let mut c = self.clock.lock().unwrap();
        c.position_ms = c.current_time_ns().0 / 1_000_000;
        c.playing = playing;
        c.updated_at = Instant::now();
    }
    pub fn pause(&self) {
        self.pressed.set(Instant::now());
        self.hold(false);
        self.send(Cmd::Pause)
    }
    pub fn resume(&self) {
        self.pressed.set(Instant::now());
        self.hold(true);
        self.send(Cmd::Resume)
    }
    pub fn seek(&self, ms: u32) {
        // Closed until Soloist is there; the old place would be heard for a moment.
        self.sound.seeking.store(true, Relaxed);
        self.sound.open.store(false, Relaxed);
        let mut c = self.clock.lock().unwrap();
        c.position_ms = ms as u64;
        c.updated_at = Instant::now();
        drop(c);
        self.queued.take();
        self.send(Cmd::Seek(ms))
    }
    pub fn stop(&self) {
        if !self.is_active() {
            return;
        }
        self.sound.wanted.store(false, Relaxed);
        self.sound.open.store(false, Relaxed);
        *self.clock.lock().unwrap() = Default::default();
        self.send(Cmd::Stop)
    }
    pub fn volume(&self, v: f64) {
        self.send(Cmd::Volume((v.clamp(0., 1.) * 100.).round() as u32))
    }
}

/// Soloist ends with Soranix, however Soranix ends.
struct Running {
    child: Child,
    _job: tap::Job,
    level: Arc<Sound>,
}
impl Drop for Running {
    fn drop(&mut self) {
        self.level.level.lock().unwrap().take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Wires {
    rx: UnboundedReceiver<Cmd>,
    news: UnboundedSender<News>,
    clock: Arc<Mutex<LibrespotClock>>,
    sound: Arc<Sound>,
    pid: Arc<AtomicU32>,
}
impl Wires {
    /// With SORANIX_TRACE set, what the player says goes to the error output: its kind, status
    /// and place, never the song or the account.
    fn trace(&self, v: &Value) {
        static ON: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| std::env::var_os("SORANIX_TRACE").is_some());
        if !*ON {
            return;
        }
        let (now, s) = (glib::DateTime::now_local(), &self.sound);
        let now = now.and_then(|t| t.format("%H:%M:%S")).unwrap_or_default();
        let (running, at) = {
            let c = self.clock.lock().unwrap();
            (c.playing, c.current_time_ns().0 / 1_000_000)
        };
        eprintln!(
            "{now} player: {} {} place {} speed {} active {} | here: runs {running} place {at} \
             sound {} wanted {} jumping {} level known {} direct {}",
            v["type"],
            v["status"],
            v["position"]["position_ms"],
            v["position"]["speed"],
            v["is_active"],
            s.open.load(Relaxed),
            s.wanted.load(Relaxed),
            s.seeking.load(Relaxed),
            s.gain.load(Relaxed) != 0,
            s.direct.load(Relaxed),
        )
    }
}
/// Two of them can't share the folder: the one before has to be gone first.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// After logging out (`leave_soloist` leaves a mark): everything Soloist knows about the account
/// goes. Its device number stays, or the Spotify apps would list the old one as "Unavailable"
/// and not know the new one.
fn forget_account(dir: &Path) {
    let (mark, data) = (dir.join("logged-out"), dir.join("data"));
    if !mark.exists() {
        return;
    }
    let mut left = false;
    for f in std::fs::read_dir(&data).into_iter().flatten().flatten() {
        if f.file_name() == ".device_id" {
            continue;
        }
        let gone = if f.file_type().is_ok_and(|t| t.is_dir()) {
            std::fs::remove_dir_all(f.path())
        } else {
            std::fs::remove_file(f.path())
        };
        left |= gone.is_err()
    }
    if !left {
        let _ = std::fs::remove_file(mark);
    }
}
/// Starts Soloist and talks with it until it ends or Soranix lets go of it.
async fn run(exe: PathBuf, key: String, dir: PathBuf, mut w: Wires) {
    let _one = ONE.lock().await;
    forget_account(&dir);
    let news = w.news.clone();
    let code = match start(&exe, &key, &dir, &w).await {
        Ok((mut running, port)) => {
            drop(key);
            let _ = talk(port, &mut w).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
            running.child.try_wait().ok().flatten().and_then(|s| s.code())
        }
        Err(code) => code,
    };
    *w.clock.lock().unwrap() = Default::default();
    let _ = news.send(News::Gone(code));
}
async fn start(
    exe: &Path,
    key: &str,
    dir: &Path,
    w: &Wires,
) -> std::result::Result<(Running, u16), Option<i32>> {
    use std::os::windows::process::CommandExt;
    let (data, cache) = (dir.join("data"), dir.join("cache"));
    let _ = std::fs::create_dir_all(&data);
    let _ = std::fs::create_dir_all(&cache);
    let port_file = data.join("ws.port");
    let _ = std::fs::remove_file(&port_file);
    let child = Command::new(exe)
        .args(["--device-name", DEVICE, "--initial-volume", "100"])
        .args(["--ws", "127.0.0.1:0", "--api-key", key])
        .arg("--data-dir")
        .arg(&data)
        .arg("--cache-dir")
        .arg(&cache)
        .args(["--cache-size", "2048"])
        .current_dir(exe.parent().unwrap_or(dir))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000) // no console window
        .spawn()
        .map_err(|_| None)?;
    let job = tap::Job::hold(&child);
    let pid = child.id();
    w.pid.store(pid, Relaxed);
    let mut running = Running {
        child,
        _job: job,
        level: w.sound.clone(),
    };
    let sound = w.sound.clone();
    let heard = sound.clone();
    let listening = tokio::task::spawn_blocking(move || {
        match tap::listen(pid, move |s| heard.hear(s)) {
            Ok(tap) => {
                let (tx, rx) = mpsc::channel();
                sound.level.lock().unwrap().replace(tx);
                std::thread::spawn(move || {
                    keep_down(pid, &sound, rx);
                    drop(tap)
                });
            }
            Err(why) => {
                eprintln!("Spotify plays without the equalizer: {why}");
                sound.direct.store(true, Relaxed)
            }
        }
    });
    let from = Instant::now();
    let port = loop {
        let port = std::fs::read_to_string(&port_file)
            .ok()
            .and_then(|s| s.trim().parse::<u16>().ok());
        if let Some(p) = port {
            break p;
        }
        if let Ok(Some(s)) = running.child.try_wait() {
            return Err(s.code());
        }
        if from.elapsed() > Duration::from_secs(25) {
            return Err(None);
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    };
    let _ = listening.await;
    Ok((running, port))
}
fn command(name: &str) -> Value {
    json!({"type": "command", "command": name})
}
async fn talk(port: u16, w: &mut Wires) -> Option<()> {
    let stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .ok()?;
    // A command is a small packet: it mustn't wait for the next one.
    let _ = stream.set_nodelay(true);
    let (mut ws, _) = tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/"), stream)
        .await
        .ok()?;
    let mut f = Follow::default();
    let mut waiting: Option<Wanted> = None;
    // The song all of this is about. What Soloist said before it was asked for it is about the
    // one before, however late it's read.
    let mut id = 0;
    let mut told = false;
    // A stop is followed by the next song within the same moment, or by nothing.
    let mut stop_at: Option<tokio::time::Instant> = None;
    // Soloist doesn't always say when a seek is done.
    let mut open_at: Option<tokio::time::Instant> = None;
    let never = Duration::from_secs(86_400);
    let mut volume_at = Instant::now();
    loop {
        let soon = |t: Option<tokio::time::Instant>| {
            t.unwrap_or_else(|| tokio::time::Instant::now() + never)
        };
        tokio::select! {
            cmd = w.rx.recv() => {
                let mut out = vec![];
                match cmd? {
                    Cmd::Play(song, number) => {
                        id = number;
                        stop_at = None;
                        open_at = None;
                        if !f.paired {
                            // It is still signing in: the song plays right after.
                            f.forget();
                            waiting = Some(song);
                            if told { let _ = w.news.send(News::Pair); }
                            continue;
                        }
                        out = play(&mut f, song);
                        w.sound.check();
                    }
                    Cmd::Follows(number) => id = number,
                    Cmd::Queue(uri) => {
                        let mut c = command("add_to_queue");
                        c["uri"] = json!(uri);
                        f.queued = Some(uri);
                        out.push(c)
                    }
                    Cmd::Resume => {
                        if !f.active { out.push(command("activate")) }
                        out.push(command("play"));
                        w.sound.check()
                    }
                    Cmd::Pause => out.push(command("pause")),
                    Cmd::Stop => {
                        waiting = None;
                        f.forget();
                        stop_at = Some(tokio::time::Instant::now() + Duration::from_millis(60))
                    }
                    Cmd::Seek(ms) => {
                        // (near the end it may be over in a moment)
                        f.fresh = None;
                        let mut c = command("seek");
                        c["position_ms"] = json!(ms);
                        open_at = Some(tokio::time::Instant::now() + Duration::from_millis(400));
                        out.push(c)
                    }
                    Cmd::Volume(v) => {
                        let mut c = command("set_volume");
                        c["volume"] = json!(v);
                        out.push(c)
                    }
                }
                for c in out {
                    ws.send(Message::Text(c.to_string().into())).await.ok()?
                }
            }
            _ = tokio::time::sleep_until(soon(stop_at)) => {
                stop_at = None;
                ws.send(Message::Text(command("pause").to_string().into())).await.ok()?
            }
            _ = tokio::time::sleep_until(soon(f.until.map(Into::into))) => {
                let mut heard = vec![];
                if f.late(&mut heard) {
                    diary("Spotify's player has another song: asked for ours again");
                    for c in play_again(&mut f) {
                        ws.send(Message::Text(c.to_string().into())).await.ok()?
                    }
                }
                match heard.first() {
                    Some(Heard::Failed) => {
                        diary("Spotify's player doesn't play this song: gave up");
                        w.sound.open.store(false, Relaxed);
                        ws.send(Message::Text(command("pause").to_string().into())).await.ok()?;
                        let _ = w.news.send(News::Failed(id));
                    }
                    Some(_) => {
                        // (it plays already, and may not say so again)
                        w.sound.open.store(w.sound.wanted.load(Relaxed), Relaxed);
                        w.sound.check();
                        ws.send(Message::Text(command("get_state").to_string().into())).await.ok()?
                    }
                    None => {}
                }
            }
            _ = tokio::time::sleep_until(soon(open_at)) => {
                open_at = None;
                w.sound.seeking.store(false, Relaxed)
            }
            msg = ws.next() => {
                let Message::Text(text) = msg?.ok()? else { continue };
                let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                // Somebody turned it down in another Spotify app: here Soranix does that, and
                // its equalizer needs the whole signal.
                if v["type"] == "volume_changed"
                    && v["volume"].as_f64().is_some_and(|n| (1. ..100.).contains(&n))
                    && !w.sound.direct.load(Relaxed)
                    && volume_at.elapsed() > Duration::from_secs(2)
                {
                    volume_at = Instant::now();
                    let mut c = command("set_volume");
                    c["volume"] = json!(100);
                    ws.send(Message::Text(c.to_string().into())).await.ok()?
                }
                let mut out = vec![];
                for h in f.on(&v) {
                    match h {
                        Heard::Ready => {
                            told = true;
                            let _ = w.news.send(News::Ready);
                            if let Some(song) = waiting.take() {
                                out.extend(play(&mut f, song));
                                w.sound.check()
                            }
                        }
                        Heard::Pair => {
                            told = true;
                            let _ = w.news.send(News::Pair);
                        }
                        Heard::Started => {
                            w.sound.open.store(w.sound.wanted.load(Relaxed), Relaxed);
                            w.sound.check();
                            let mut c = w.clock.lock().unwrap();
                            c.position_ms = 0;
                            c.updated_at = Instant::now()
                        }
                        Heard::Position(ms, moves) => {
                            // (not while the song before is still the one it talks about)
                            if f.ours.is_none() { continue }
                            let mut c = w.clock.lock().unwrap();
                            // (it is late with this when the user has paused meanwhile)
                            if c.active && (!moves || w.sound.wanted.load(Relaxed)) {
                                c.position_ms = ms;
                                c.playing = moves;
                                c.updated_at = Instant::now();
                                if moves && open_at.is_some() {
                                    open_at = Some(tokio::time::Instant::now());
                                }
                            }
                        }
                        Heard::Playing(on) => {
                            if f.ours.is_none() { continue }
                            // (played on the phone after a pause here: the window decides)
                            let wanted = w.sound.wanted.load(Relaxed);
                            let mut c = w.clock.lock().unwrap();
                            if c.active && c.playing != on && (wanted || !on) {
                                c.position_ms = c.current_time_ns().0 / 1_000_000;
                                c.playing = on;
                                c.updated_at = Instant::now();
                            }
                            drop(c);
                            if on {
                                let _ = w.news.send(News::Playing(id));
                            }
                        }
                        Heard::Paused => {
                            if f.ours.is_some() {
                                let _ = w.news.send(News::Paused(id));
                            }
                        }
                        Heard::Lost => {
                            w.sound.open.store(false, Relaxed);
                            let mut c = w.clock.lock().unwrap();
                            c.playing = false;
                            c.position_ms = 0;
                            drop(c);
                            diary("Spotify's player went to another song right after the start: waiting for ours")
                        }
                        // (only `late` says so)
                        Heard::Failed => {}
                        Heard::Ended => {
                            w.sound.open.store(false, Relaxed);
                            out.push(command("pause"));
                            let _ = w.news.send(News::Ended(id));
                        }
                        Heard::Next(uri) => {
                            let _ = w.news.send(News::Next(id, uri));
                        }
                        Heard::Refused(why) => {
                            let _ = w.news.send(News::Refused(why));
                        }
                    }
                }
                w.trace(&v);
                for c in out {
                    ws.send(Message::Text(c.to_string().into())).await.ok()?
                }
            }
        }
        // It may take Soloist a while to load the place it was sent to: the sound comes back
        // whenever the song runs again, not only if it does so at once.
        if !f.asked && f.ours.is_some() && w.sound.may_open() {
            let runs = {
                let c = w.clock.lock().unwrap();
                c.active && c.playing
            };
            if runs {
                w.sound.open.store(true, Relaxed);
                w.sound.check()
            }
        }
    }
}
fn play(f: &mut Follow, song: Wanted) -> Vec<Value> {
    f.ask(song);
    play_again(f)
}
fn play_again(f: &mut Follow) -> Vec<Value> {
    let mut out = vec![];
    // Takes over from the phone or whatever played last.
    if !f.active {
        f.active = true;
        out.push(command("activate"))
    }
    let mut c = command("play");
    c["uri"] = json!(f.wanted.uri);
    out.push(c);
    out
}

// ---- in the window ----

/// The saved steps before browser sign-in. The Client ID and sign-in have their own storage.
#[derive(Clone, Copy, Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub(super) struct SetupProgress {
    devices_opened: bool,
    paired: bool,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Step {
    ClientId,
    Devices,
    Player,
    Connect,
    Done,
}
impl Step {
    fn before_player(self) -> Option<&'static str> {
        match self {
            Self::ClientId => Some("Save your Client ID first."),
            Self::Devices => Some("Open Connect to a device in Spotify first."),
            _ => None,
        }
    }

    fn before_connect(self) -> Option<&'static str> {
        self.before_player().or(match self {
            Self::Player => Some("Click Start it and choose Soranix Player in Spotify first."),
            _ => None,
        })
    }
}
const STEPS: [(Step, &str); 5] = [
    (Step::ClientId, "Your Client ID"),
    (Step::Devices, "Open Spotify"),
    (Step::Player, "Choose Soranix Player"),
    (Step::Connect, "Connect Spotify"),
    (Step::Done, "You’re done"),
];
fn next_step(id: bool, opened: bool, paired: bool, signed: bool) -> Step {
    match (id, opened || paired, paired, signed) {
        (false, _, _, _) => Step::ClientId,
        (_, false, _, _) => Step::Devices,
        (_, _, false, _) => Step::Player,
        (_, _, _, false) => Step::Connect,
        _ => Step::Done,
    }
}

/// The page that connects Spotify Premium on Windows.
pub(super) struct Setup {
    /// The lines of the steps, and what belongs to each.
    heads: [gtk::Button; 5],
    bodies: [gtk::Box; 5],
    /// The step the user clicked on. None: the first one that isn't done.
    open: Cell<Option<Step>>,
    state: gtk::Label,
    bar: gtk::ProgressBar,
    cancel: gtk::Button,
    /// The key, the first time.
    steps: gtk::Box,
    key: gtk::Entry,
    paste: gtk::Box,
    connect: gtk::Button,
    connect_hint: gtk::Label,
    pair: gtk::Box,
    back: gtk::Button,
    switch: gtk::Button,
    forget: gtk::Button,
    /// The player is being downloaded.
    busy: Cell<bool>,
    /// Soranix waits for Spotify's answer to a sign-in; `browser`: for the user, there.
    pub(super) asking: Cell<bool>,
    pub(super) browser: Cell<bool>,
    /// A start or sign-in is waiting for the player.
    finish: Cell<bool>,
    /// Another account: Spotify asks who it is.
    pub(super) other: Cell<bool>,
    /// What went wrong.
    failed: RefCell<String>,
    /// The key wasn't used yet.
    new_key: Cell<bool>,
    /// How often something was copied before the key was asked for. None: it isn't asked for.
    before: Cell<Option<u32>>,
    moves: Cell<bool>,
    tries: Cell<u32>,
    asked: Cell<bool>,
    renewed: Cell<bool>,
}
impl Setup {
    pub fn new() -> Self {
        let column = || gtk::Box::new(gtk::Orientation::Vertical, 6);
        let set = Self {
            heads: std::array::from_fn(|_| gtk::Button::with_label("")),
            bodies: std::array::from_fn(|_| column()),
            open: Cell::new(None),
            state: gtk::Label::new(None),
            bar: gtk::ProgressBar::new(),
            cancel: gtk::Button::with_label("Cancel"),
            steps: column(),
            key: gtk::Entry::new(),
            paste: gtk::Box::new(gtk::Orientation::Horizontal, 6),
            connect: gtk::Button::with_label("Start it"),
            connect_hint: gtk::Label::new(None),
            pair: column(),
            back: gtk::Button::with_label("Go to my library"),
            switch: gtk::Button::with_label("Use another account"),
            forget: gtk::Button::with_label("Remove the key"),
            busy: Cell::new(false),
            asking: Cell::new(false),
            browser: Cell::new(false),
            finish: Cell::new(false),
            other: Cell::new(false),
            failed: Default::default(),
            new_key: Cell::new(false),
            before: Cell::new(None),
            moves: Cell::new(false),
            tries: Cell::new(0),
            asked: Cell::new(false),
            renewed: Cell::new(false),
        };
        for w in [
            set.state.upcast_ref::<gtk::Widget>(),
            set.bar.upcast_ref(),
            set.cancel.upcast_ref(),
            set.steps.upcast_ref(),
            set.paste.upcast_ref(),
            set.connect.upcast_ref(),
            set.pair.upcast_ref(),
            set.back.upcast_ref(),
            set.switch.upcast_ref(),
            set.forget.upcast_ref(),
        ] {
            w.set_no_show_all(true)
        }
        for b in &set.bodies {
            b.set_margin_start(20);
            b.set_no_show_all(true)
        }
        set
    }
}
/// Where the user gets a key, unless there is one.
pub(super) fn key_page() -> Option<&'static str> {
    (!key_path().exists()).then_some(KEY_PAGE)
}
/// Copied text that can be a key. Words and names aren't.
fn looks_like_key(text: &str) -> bool {
    valid_key(text)
        && text.bytes().any(|b| b.is_ascii_digit())
        && text.bytes().any(|b| b.is_ascii_alphabetic())
}
fn uri_of(t: &Track) -> String {
    let kind = if t.uri.as_str().contains("/episode/") {
        "episode"
    } else {
        "track"
    };
    format!("spotify:{kind}:{}", t.id)
}
/// Show or hide something that stays as it is when the page around it is shown.
fn seen(w: &impl IsA<gtk::Widget>, on: bool) {
    w.set_no_show_all(false);
    if on {
        w.show_all()
    } else {
        w.hide()
    }
    w.set_no_show_all(true)
}
impl App {
    pub(super) fn soloist_ready(&self) -> bool {
        key_path().exists() && program().is_some()
    }
    pub(super) fn soloist(&self) -> Option<Rc<Soloist>> {
        self.catalog.soloist.borrow().clone()
    }
    /// The one that plays right now.
    pub(super) fn soloist_playing(&self) -> Option<Rc<Soloist>> {
        self.soloist().filter(|s| s.is_active())
    }
    /// Runs it, unless it runs already. It takes a few seconds to sign in, so this happens
    /// before the first song.
    pub(super) fn start_soloist(self: &Rc<Self>) -> Option<Rc<Soloist>> {
        if let Some(s) = self.soloist() {
            return Some(s);
        }
        let (exe, key) = (program()?, load_key()?);
        let (tx, rx) = unbounded_channel();
        let (news, mut heard) = unbounded_channel();
        let clock = Arc::new(Mutex::new(LibrespotClock::default()));
        let sound = Arc::new(Sound::new(self.p.borrow().a.appsrc.clone()));
        let pid = Arc::new(AtomicU32::new(0));
        self.services.rt.spawn(run(
            exe,
            key,
            home(),
            Wires {
                rx,
                news,
                clock: clock.clone(),
                sound: sound.clone(),
                pid: pid.clone(),
            },
        ));
        let s = Rc::new(Soloist::new(tx, clock, sound, pid));
        self.catalog.soloist.replace(Some(s.clone()));
        let (weak, me) = (Rc::downgrade(self), Rc::downgrade(&s));
        glib::MainContext::default().spawn_local(async move {
            while let Some(n) = heard.recv().await {
                let (Some(app), Some(s)) = (weak.upgrade(), me.upgrade()) else {
                    return;
                };
                app.soloist_says(&s, n)
            }
        });
        Some(s)
    }
    fn soloist_says(self: &Rc<Self>, s: &Rc<Soloist>, news: News) {
        if !self.soloist().is_some_and(|current| Rc::ptr_eq(&current, s)) {
            return;
        }
        let now = |id: u64| self.play_id.get() == id && s.is_active();
        match news {
            News::Ready => {
                s.ready.set(true);
                s.unpaired.set(false);
                s.by_hand.set(false);
                if s.signing.replace(false) {
                    self.status("Spotify is connected: songs play here")
                }
                let set = &self.lib.sp_login.soloist;
                set.new_key.set(false);
                set.failed.take();
                if set.open.get() == Some(Step::Player) {
                    set.open.set(None)
                }
                self.remember_spotify_pairing(true);
                if s.direct() {
                    s.volume(self.p.borrow().vol)
                }
                self.soloist_page();
                self.spotify_done()
            }
            News::Pair => {
                s.ready.set(false);
                s.unpaired.set(true);
                if self.premium_sign_in().is_none() {
                    self.remember_spotify_pairing(false);
                }
                // (not again and again when Spotify keeps throwing it out)
                let lately = |t: Instant| t.elapsed() < Duration::from_secs(60);
                if s.signing.get() {
                    return;
                }
                if s.tried.get().is_some_and(lately) {
                    self.soloist_by_hand(s, "Spotify signed the player out")
                } else {
                    self.sign_soloist_in(s, false)
                }
            }
            News::Paused(id) if now(id) => self.soloist_state(s, State::Paused),
            News::Playing(id) if now(id) => {
                self.soloist_state(s, State::Playing);
                self.update_timer();
                self.soloist_took(s, id, 0)
            }
            News::Ended(id) if now(id) => self.advance(false, true),
            News::Failed(id) if now(id) => self.song_failed("Spotify doesn't play this song."),
            News::Next(id, uri) if now(id) => {
                let same = self
                    .p
                    .borrow()
                    .queue
                    .follows()
                    .is_some_and(|t| t.service == SP && uri_of(t) == uri);
                if same {
                    self.catalog.sp_flow.set(Flow::Song)
                }
                self.advance(false, true)
            }
            News::Refused(why) => self.status(&format!("Spotify: {why}")),
            News::Gone(code) => self.soloist_gone(s, code),
            _ => {}
        }
    }
    /// Paused or resumed in another Spotify app.
    fn soloist_state(self: &Rc<Self>, s: &Soloist, state: State) {
        let now = self.p.borrow().a.state;
        if now == state || now == State::Null || s.pressed.get().elapsed() < Duration::from_secs(2)
        {
            return;
        }
        s.hold(state == State::Playing);
        let _ = self.p.borrow_mut().a.set(state);
        self.update_timer()
    }
    /// Says how long a song took to start, once it's heard.
    fn soloist_took(self: &Rc<Self>, s: &Rc<Soloist>, id: u64, tries: u32) {
        let first = *s.sound.first.lock().unwrap();
        if let Some(took) = first.and_then(|f| f.checked_duration_since(s.asked_at.get())) {
            let song = self.p.borrow().queue.current().map(|t| t.label());
            if let Some(song) = song.filter(|_| self.play_id.get() == id) {
                self.status(&format!(
                    "{song} (Spotify, started in {:.1} s)",
                    took.as_secs_f64()
                ))
            }
        } else if tries < 40 && !s.direct() {
            let (a, s) = (self.clone(), s.clone());
            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                if a.play_id.get() == id {
                    a.soloist_took(&s, id, tries + 1)
                }
            });
        }
    }
    fn soloist_gone(self: &Rc<Self>, s: &Rc<Soloist>, code: Option<i32>) {
        if !self.soloist().is_some_and(|now| Rc::ptr_eq(&now, s)) {
            return;
        }
        let playing = self.p.borrow().librespot_clock.as_ref().is_some_and(|c| Arc::ptr_eq(c, &s.clock));
        self.catalog.soloist.take();
        if playing {
            self.stop()
        }
        let set = &self.lib.sp_login.soloist;
        if code.is_some_and(|c| c != 10) && !s.unpaired.get() && set.new_key.take() {
            // It didn't even start with the key that was just copied.
            let _ = std::fs::remove_file(key_path());
            self.set_sp_login_error("Spotify didn't take that key. Copy it once more.");
            self.soloist_page();
            return;
        }
        if code == Some(10) && !set.renewed.replace(true) {
            // Spotify's builds stop working after 90 days. The next one comes by itself.
            self.status("Getting the new version of Spotify's player…");
            self.fetch_soloist();
            return;
        }
        let why = match code {
            Some(c) => format!("Spotify's player stopped ({c}). Is the key still right?"),
            None => "Spotify's player stopped. Play a song to start it again.".into(),
        };
        self.status(&why);
        set.failed.replace(why);
        self.soloist_page()
    }
    /// Plays a song through Soloist. False: it isn't set up.
    pub(super) fn play_in_soloist(self: &Rc<Self>, track: &Track) -> bool {
        let flow = self.catalog.sp_flow.take();
        let Some(s) = self.start_soloist() else {
            return false;
        };
        let id = self.play_id.get();
        self.recall_eq(track);
        if flow == Flow::Song {
            s.adopt(track.dur, id)
        } else {
            let sink = self.desktop.sink.take();
            let mut p = self.p.borrow_mut();
            let fresh = sink.is_some() || !p.a.is_live();
            if let Some(sink) = sink {
                let _ = p.a.set(State::Null);
                p.a.choose_sink(sink)
            }
            // The song is asked for first: it loads while the sound card opens.
            s.play(Wanted::new(track), id);
            let done = if fresh {
                p.a.load_live().is_ok()
            } else {
                p.a.set(State::Playing).is_ok()
            };
            if !done {
                drop(p);
                s.stop();
                self.song_failed("Cannot open the sound output.");
                return true;
            }
        }
        {
            let mut p = self.p.borrow_mut();
            p.librespot_clock = Some(s.clock.clone());
            p.kbps = 320;
            p.khz = 44;
        }
        self.notify_song(track);
        self.song_cover(track);
        self.status(&if s.ready.get() {
            track.label()
        } else {
            format!("Signing in to Spotify: {}…", track.label())
        });
        self.update_timer();
        true
    }
    /// Shortly before the end the next song is given to Soloist, so it follows without a gap.
    pub(super) fn soloist_line_up(&self) {
        let Some(s) = self.soloist_playing().filter(|s| s.queued.borrow().is_none()) else {
            return;
        };
        let (pos, len) = self.p.borrow().time();
        if pos == 0 || len <= 1_000_000_000 || len.saturating_sub(pos) > 12_000_000_000 {
            return;
        }
        let next = {
            let p = self.p.borrow();
            p.queue.follows().filter(|t| t.service == SP).map(uri_of)
        };
        if let Some(uri) = next {
            s.queued.replace(Some(uri.clone()));
            s.send(Cmd::Queue(uri))
        }
    }

    // ---- signing it in ----

    fn premium_sign_in(&self) -> Option<catalog::Token> {
        self.sp_creds()
            .filter(|t| matches!(t.auth, catalog::SpotifyAuth::OAuth { .. }))
    }
    fn setup_step(&self) -> Step {
        let cfg = self.cfg.borrow();
        let own = cfg.spotify_client_id.trim();
        let valid = spotify_auth::is_valid_client_id(own);
        let progress = cfg.spotify_setup.unwrap_or_default();
        let signed = self.premium_sign_in().is_some_and(|t| match &t.auth {
            catalog::SpotifyAuth::OAuth { client_id, .. } => !valid || client_id.eq_ignore_ascii_case(own),
            _ => false,
        });
        let linked = self.soloist().is_some_and(|s| s.ready.get())
            || (progress.paired && key_path().exists());
        next_step(valid || signed, progress.devices_opened, linked, signed)
    }
    fn remember_spotify_pairing(&self, paired: bool) {
        let changed = {
            let mut cfg = self.cfg.borrow_mut();
            let progress = cfg.spotify_setup.get_or_insert_with(SetupProgress::default);
            std::mem::replace(&mut progress.paired, paired) != paired
        };
        if changed {
            self.save()
        }
    }
    /// It has no account yet, and Soranix has: hand it over. Without this the user has to find
    /// the player in a Spotify app, where a new one isn't listed.
    fn sign_soloist_in(self: &Rc<Self>, s: &Rc<Soloist>, fresh: bool) {
        let Some(tok) = self.premium_sign_in() else {
            // (or the saved sign-in is still on its way: `spotify_signed_in` comes back here)
            self.soloist_page();
            if s.is_active() {
                self.show_soloist_setup()
            }
            return;
        };
        s.signing.set(true);
        s.by_hand.set(false);
        s.tried.set(Some(Instant::now()));
        self.soloist_page();
        self.status("Signing in Spotify's player…");
        let (pid, dir) = (s.pid.load(Relaxed), catalog::librespot_cache_dir());
        let session = limit::answers().session();
        let (a, s) = (self.clone(), s.clone());
        self.services.task(
            async move {
                let (now, renewed) = catalog::ensure_active_token(&tok)
                    .await
                    .map_err(|e| (e.to_string(), None))?;
                let done = async {
                    let engine = librespot_player::LibrespotEngine::lasting;
                    let account = engine(&now.access, &dir, fresh).await?;
                    soloist_login::hand_over(pid, DEVICE, &account).await
                };
                done.await.map_err(|e| (e, renewed.clone()))?;
                Ok(renewed)
            },
            move |done: std::result::Result<_, (String, _)>| {
                let (why, renewed) = match done {
                    Ok(renewed) => (None, renewed),
                    Err((why, renewed)) => (Some(why), renewed),
                };
                let same_session = limit::answers().session() == session;
                if let Some(t) = renewed.filter(|_| same_session && a.spotify_connected()) {
                    a.keep_premium_token(t)
                }
                if !same_session {
                    s.signing.set(false);
                    return;
                }
                match why {
                    // It says so itself once Spotify has let it in.
                    None => {
                        glib::timeout_add_local_once(Duration::from_secs(12), move || {
                            if s.signing.get() && limit::answers().session() == session {
                                a.soloist_not_in(&s, fresh, "Spotify didn't let the player in")
                            }
                        });
                    }
                    Some(why) => a.soloist_not_in(&s, fresh, &why),
                }
            },
        )
    }
    fn soloist_not_in(self: &Rc<Self>, s: &Rc<Soloist>, fresh: bool, why: &str) {
        if !self.soloist().is_some_and(|now| Rc::ptr_eq(&now, s)) || s.ready.get() {
            return;
        }
        if fresh {
            self.soloist_by_hand(s, why)
        } else {
            // The sign-in from last time may have ended: once more with a new one.
            self.sign_soloist_in(s, true)
        }
    }
    /// The way that always works: the user picks it in a Spotify app.
    fn soloist_by_hand(self: &Rc<Self>, s: &Soloist, why: &str) {
        s.signing.set(false);
        s.by_hand.set(true);
        self.lib.sp_login.soloist.failed.replace(format!("{why}."));
        self.soloist_page();
        self.status(&format!(
            "{why}. Or pick \"{DEVICE}\" in the list of devices of a Spotify app"
        ));
        if s.is_active() {
            self.show_soloist_setup()
        }
    }
    /// The user signed in to Spotify Premium, or the saved sign-in is back. `new`: fresh sign-in;
    /// `account_changed`: a different Spotify account than before.
    pub(super) fn spotify_signed_in(self: &Rc<Self>, new: bool, account_changed: bool) {
        if new {
            // Keep existing lasting credentials when the same account re-signs-in; only drop them
            // when switching accounts.
            if account_changed {
                let _ =
                    std::fs::remove_file(catalog::librespot_cache_dir().join("credentials.json"));
            }
            if key_path().exists() {
                self.windows[3].present()
            }
            self.connect_soloist_with(account_changed)
        } else if self.soloist_ready() {
            match self.soloist() {
                Some(s) if s.unpaired.get() && !s.signing.get() => self.sign_soloist_in(&s, false),
                Some(_) => {}
                None => {
                    self.start_soloist();
                }
            }
        }
    }
    /// The browser is open for the sign-in. The player is fetched in the meantime.
    pub(super) fn soloist_asks(self: &Rc<Self>) {
        let set = &self.lib.sp_login.soloist;
        set.browser.set(true);
        set.finish.set(true);
        set.failed.take();
        self.set_sp_login_error("");
        if program().is_none() {
            self.fetch_soloist()
        }
        self.soloist_page()
    }
    /// Mark setup complete and let the user open the library from the last step.
    fn spotify_done(self: &Rc<Self>) {
        if self.setup_step() == Step::Done {
            let set = &self.lib.sp_login.soloist;
            set.finish.set(false);
            set.open.set(None);
            self.soloist_page()
        }
    }
    fn open_spotify_library(self: &Rc<Self>) {
        self.lib.sp_login.soloist.finish.set(false);
        self.set_sp_login_visible(false);
        if self.svc() == SP {
            if self.lib.sp_playlists.borrow().is_empty() {
                self.spotify_bootstrap()
            }
            self.spotify_liked(None)
        }
    }

    // ---- setting it up ----

    /// `id` is how to get a Client ID, and where it goes; `connect` signs in with it.
    pub(super) fn build_soloist_setup(
        self: &Rc<Self>,
        pane: &gtk::Box,
        note: &dyn Fn(&str) -> gtk::Label,
        id: &gtk::Box,
        connect: &gtk::Button,
    ) {
        let set = &self.lib.sp_login.soloist;
        let lang = self.language();
        let note = |text: &str| note(&tr(lang, text));
        let add = |w: &gtk::Widget| pane.pack_start(w, false, false, 0);
        let named = |b: &gtk::Button, name: &str| {
            b.set_widget_name(name);
            b.set_halign(gtk::Align::Start);
            if name == "sp-login-link" {
                b.set_relief(gtk::ReliefStyle::None)
            }
        };
        let button = |text: &str, name: &str| {
            let b = gtk::Button::with_label(&tr(lang, text));
            named(&b, name);
            b
        };
        for ((step, _), (head, body)) in STEPS.into_iter().zip(set.heads.iter().zip(&set.bodies)) {
            named(head, "sp-step");
            head.set_label(" ");
            if let Some(label) = head.child().and_downcast::<gtk::Label>() {
                label.set_line_wrap(true);
                label.set_max_width_chars(28);
            }
            let a = self.clone();
            head.connect_clicked(move |_| {
                let set = &a.lib.sp_login.soloist;
                if !set.asking.get() {
                    a.set_sp_login_error("");
                    set.open.set(Some(step));
                    a.soloist_page()
                }
            });
            add(head.upcast_ref());
            add(body.upcast_ref());
        }
        let [own, devices, link, authorize, done] = &set.bodies;
        own.pack_start(id, false, false, 0);
        devices.pack_start(
            &note("Open the Spotify app with your Premium account. Play a song, then open Connect to a device. If you use your phone, connect it to the same Wi-Fi."),
            false,
            false,
            0,
        );
        let opened = button("Devices are open", "sp-free-btn");
        let a = self.clone();
        opened.connect_clicked(move |_| {
            if a.setup_step() == Step::ClientId {
                a.set_sp_login_error("Save your Client ID first.");
                return;
            }
            a.cfg.borrow_mut().spotify_setup.get_or_insert_with(SetupProgress::default).devices_opened = true;
            a.save();
            a.lib.sp_login.soloist.open.set(None);
            a.soloist_page()
        });
        devices.pack_start(&opened, false, false, 0);
        authorize.pack_start(
            &note("Click Connect Spotify. Sign in with the same Premium account in your browser and allow access."),
            false, false, 0,
        );
        connect.set_label(&tr(lang, "Connect Spotify"));
        connect.set_halign(gtk::Align::Start);
        authorize.pack_start(connect, false, false, 0);
        set.connect_hint.set_widget_name("sp-login-note");
        set.connect_hint.set_xalign(0.);
        set.connect_hint.set_line_wrap(true);
        set.connect_hint.set_max_width_chars(1);
        set.connect_hint.set_no_show_all(true);
        authorize.pack_start(&set.connect_hint, false, false, 0);
        set.state.set_widget_name("sp-login-note");
        set.state.set_xalign(0.);
        set.state.set_line_wrap(true);
        set.state.set_max_width_chars(1);
        add(set.state.upcast_ref());
        add(set.bar.upcast_ref());
        named(&set.cancel, "sp-login-link");
        set.cancel.set_label(&tr(lang, "Cancel"));
        let a = self.clone();
        set.cancel.connect_clicked(move |_| {
            a.lib.sp_login.soloist.finish.set(false);
            a.cancel_spotify_login()
        });
        authorize.pack_start(&set.cancel, false, false, 0);

        // The key, the first time.
        let text = |markup: &str| set.steps.pack_start(&note(markup), false, false, 0);
        text("Spotify's player needs a key first, only this once.");
        text("• Open the key page, make a key and <b>copy</b> it.");
        text("• Come back here. Soranix takes it by itself.");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let get = button("Open the key page", "sp-free-btn");
        let a = self.clone();
        get.connect_clicked(move |_| {
            if !catalog::open(KEY_PAGE) {
                a.set_sp_login_error("Could not open browser")
            }
        });
        row.pack_start(&get, false, false, 0);
        let by_hand = button("Paste it myself", "sp-login-link");
        let a = self.clone();
        by_hand.connect_clicked(move |_| {
            let set = &a.lib.sp_login.soloist;
            seen(&set.paste, !set.paste.is_visible());
            set.key.grab_focus()
        });
        row.pack_start(&by_hand, false, false, 0);
        set.steps.pack_start(&row, false, false, 0);
        set.key.set_widget_name("sp-cid-entry");
        set.key.set_placeholder_text(Some(&tr(lang, "Your key")));
        set.key.set_visibility(false);
        let a = self.clone();
        set.key.connect_activate(move |e| a.save_soloist_key(&e.text()));
        let use_it = button("Use this key", "sp-free-btn");
        let a = self.clone();
        use_it.connect_clicked(move |_| {
            let typed = a.lib.sp_login.soloist.key.text().to_string();
            a.save_soloist_key(&typed)
        });
        set.paste.pack_start(&set.key, true, true, 0);
        set.paste.pack_start(&use_it, false, false, 0);
        set.steps.pack_start(&set.paste, false, false, 0);
        text("The key stays on this computer, locked by Windows. Don't show it to anyone.");
        link.pack_start(&set.steps, false, false, 0);
        for w in &self.windows {
            let a = Rc::downgrade(self);
            w.connect_is_active_notify(move |w| {
                if let Some(a) = a.upgrade().filter(|_| w.is_active()) {
                    a.take_copied_key()
                }
            });
        }

        link.pack_start(&note("Click Start it, then choose Soranix Player under Connect to a device in Spotify."), false, false, 0);
        named(&set.connect, "sp-free-btn");
        let a = self.clone();
        set.connect.connect_clicked(move |_| {
            if let Some(message) = a.setup_step().before_player() {
                a.set_sp_login_error(message);
                return;
            }
            a.set_sp_login_error("");
            a.connect_soloist()
        });
        link.pack_start(&set.connect, false, false, 0);
        set.pair.pack_start(&note("Waiting for you to choose Soranix Player in Spotify."), false, false, 0);
        link.pack_start(&set.pair, false, false, 0);

        done.pack_start(&note("Soranix connects by itself next time. You can leave the Spotify app closed."), false, false, 0);
        named(&set.back, "sp-free-btn");
        let a = self.clone();
        set.back.connect_clicked(move |_| {
            if a.premium_sign_in().is_some() {
                a.open_spotify_library()
            }
        });
        add(set.back.upcast_ref());
        named(&set.forget, "sp-login-link");
        set.forget.set_label(&tr(lang, "Remove the key"));
        let a = self.clone();
        set.forget.connect_clicked(move |_| {
            if a.soloist_playing().is_some() {
                a.stop()
            }
            a.catalog.soloist.take();
            let _ = std::fs::remove_file(key_path());
            a.remember_spotify_pairing(false);
            a.lib.sp_login.soloist.open.set(None);
            a.soloist_page()
        });
        link.pack_start(&set.forget, false, false, 0);
        named(&set.switch, "sp-login-link");
        set.switch.set_label(&tr(lang, "Use another account"));
        let a = self.clone();
        set.switch.connect_clicked(move |_| {
            if a.soloist_playing().is_some() {
                a.stop()
            }
            a.cfg.borrow_mut().spotify_refused_builtin.clear();
            a.disconnect_catalog();
            let set = &a.lib.sp_login.soloist;
            set.open.set(None);
            set.other.set(true);
            a.show_soloist_setup()
        });
        add(set.switch.upcast_ref());
        self.soloist_page()
    }
    /// Goes on with whatever is missing: the player, the key, or the account in the player.
    fn connect_soloist(self: &Rc<Self>) {
        self.connect_soloist_with(true)
    }
    fn connect_soloist_with(self: &Rc<Self>, fresh: bool) {
        const LONG: Duration = Duration::from_secs(60);
        let set = &self.lib.sp_login.soloist;
        set.finish.set(true);
        set.failed.take();
        if key_path().exists() && program().is_none() {
            // (it comes back here)
            self.fetch_soloist();
        } else if key_path().exists() {
            match self.soloist() {
                Some(s) if s.ready.get() => return self.spotify_done(),
                Some(s) if s.unpaired.get() => {
                    if !s.signing.get() {
                        self.sign_soloist_in(&s, fresh)
                    }
                }
                _ => {
                    self.catalog.soloist.take();
                    self.start_soloist();
                }
            }
            let this = set.tries.get().wrapping_add(1);
            set.tries.set(this);
            let a = Rc::downgrade(self);
            glib::timeout_add_local_once(LONG, move || {
                let Some(a) = a.upgrade() else { return };
                let set = &a.lib.sp_login.soloist;
                let ready = a.soloist().is_some_and(|s| s.ready.get());
                if set.finish.get() && set.tries.get() == this && !ready && !set.busy.get() {
                    if set.failed.borrow().is_empty() {
                        set.failed.replace("Still waiting. Check that both devices are on the same network, then click Start it again.".into());
                    }
                    a.soloist_page()
                }
            });
        }
        self.soloist_page()
    }
    /// The user comes back from the page where the key was copied. Only what was copied since is
    /// looked at, and nothing a password manager put there.
    fn take_copied_key(self: &Rc<Self>) {
        let set = &self.lib.sp_login.soloist;
        let copied = win::copies();
        if !self.lib.sp_login.visible.get() || set.before.get().is_none_or(|n| n == copied) {
            return;
        }
        set.before.set(Some(copied));
        if win::copied_is_private() {
            return;
        }
        let a = self.clone();
        gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).request_text(move |_, text| {
            let text = text.unwrap_or_default().trim();
            if a.lib.sp_login.soloist.before.get().is_some() && looks_like_key(text) {
                a.save_soloist_key(text)
            }
        })
    }
    /// Shows where it is, and only what the user can do there.
    pub(super) fn soloist_page(self: &Rc<Self>) {
        let set = &self.lib.sp_login.soloist;
        let lang = self.language();
        let (key, running) = (key_path().exists(), self.soloist());
        let signed_in = self.premium_sign_in().is_some();
        let (asking, browser) = (set.asking.get(), set.browser.get());
        let next = self.setup_step();
        let at = set.open.get().unwrap_or(next);
        for (i, ((step, title), (head, body))) in STEPS.into_iter().zip(set.heads.iter().zip(&set.bodies)).enumerate() {
            let mark = if step < next || next == Step::Done { "✓" } else { "•" };
            head.set_label(&format!("{mark}  {}. {}", i + 1, tr(lang, title)));
            let style = head.style_context();
            if step == next {
                style.add_class("sp-step-now")
            } else {
                style.remove_class("sp-step-now")
            }
            seen(body, step == at && (!asking || step == Step::Connect) && (step != Step::Done || next == Step::Done));
        }
        let unpaired = running.as_ref().is_some_and(|s| s.unpaired.get() && !s.signing.get());
        let wants_key = at == Step::Player && next >= Step::Player && !key && !asking;
        seen(&set.steps, wants_key);
        if !wants_key {
            set.paste.hide();
            set.before.take();
        } else if set.before.get().is_none() {
            set.before.set(Some(win::copies()))
        }
        let blocked = next.before_connect();
        seen(&set.connect_hint, blocked.is_some());
        set.connect_hint.set_text(&blocked.map_or_else(String::new, |text| tr(lang, text)));
        let failed = set.failed.borrow().clone();
        let waiting = at == Step::Player && next == Step::Player && key && unpaired && failed.is_empty();
        seen(&set.pair, waiting);
        let (text, moves) = match running.as_ref() {
            _ if browser => ("Finish signing in in your browser. Click Cancel to try again.", true),
            _ if asking => ("", false),
            _ if set.busy.get() => ("Getting Spotify's player…", true),
            _ if at == Step::Player && !failed.is_empty() => (&*failed, false),
            Some(s) if s.signing.get() => ("Signing Spotify's player in…", true),
            Some(_) if at == Step::Player && next == Step::Player && !waiting => ("Starting Spotify's player…", true),
            Some(s) if at == Step::Done && s.direct() => ("Spotify plays here. The equalizer is unavailable for Spotify on this computer.", false),
            _ => ("", false),
        };
        seen(&set.connect, at == Step::Player && key && next == Step::Player && !moves && !waiting && !asking);
        set.connect.set_label(&tr(lang, "Start it"));
        seen(&set.cancel, browser);
        seen(&set.back, signed_in && !asking);
        set.back.set_label(&tr(lang, "Go to my library"));
        seen(&set.switch, signed_in && !asking);
        seen(&set.forget, key && at == Step::Player && !asking && !set.busy.get());
        seen(&set.state, !text.is_empty());
        set.state.set_text(&tr(lang, text));
        // (for as long as something goes on)
        seen(&set.bar, moves);
        if set.moves.replace(moves) || !moves {
            return;
        }
        set.bar.set_pulse_step(0.04);
        let a = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(60), move || {
            let Some(a) = a.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let set = &a.lib.sp_login.soloist;
            if !set.moves.get() {
                return glib::ControlFlow::Break;
            }
            if set.bar.is_mapped() && (set.browser.get() || !set.busy.get()) {
                set.bar.pulse()
            }
            glib::ControlFlow::Continue
        });
    }
    pub(super) fn show_soloist_setup(self: &Rc<Self>) {
        self.cfg.borrow_mut().spotify_free = false;
        self.show_sp_login(None);
        self.soloist_page();
        self.windows[3].present()
    }
    /// Once in a run: Spotify refused to stream directly, and this is the way around it.
    pub(super) fn offer_soloist(self: &Rc<Self>) {
        if !self.soloist_ready() && !self.lib.sp_login.soloist.asked.replace(true) {
            self.show_soloist_setup();
            self.set_sp_login_error(
                "Spotify needs one more thing before songs can play here.",
            )
        }
    }
    /// Save the first step before starting the player setup.
    pub(super) fn save_client_id(self: &Rc<Self>, raw: &str) {
        let id = raw.trim();
        if !spotify_auth::is_valid_client_id(id) {
            self.set_sp_login_error("Check the Client ID. It has 32 characters using 0–9 and A–F.");
            return;
        }
        {
            let mut cfg = self.cfg.borrow_mut();
            cfg.spotify_client_id = id.to_owned();
            cfg.spotify_setup.get_or_insert_with(SetupProgress::default);
        }
        self.save();
        self.lib.sp_login.soloist.open.set(None);
        self.set_sp_login_error("");
        self.soloist_page()
    }
    /// Open browser sign-in after the local player is paired.
    pub(super) fn connect_with_client_id(self: &Rc<Self>) {
        let step = self.setup_step();
        if let Some(message) = step.before_connect() {
            self.set_sp_login_error(message);
            return;
        }
        if step == Step::Connect {
            let own = self.cfg.borrow().spotify_client_id.clone();
            self.lib.sp_login.soloist.open.set(Some(Step::Connect));
            self.connect_spotify_premium(own);
        }
    }
    fn save_soloist_key(self: &Rc<Self>, key: &str) {
        let key = key.trim();
        if !valid_key(key) {
            self.set_sp_login_error("That isn't a key. Copy it on Spotify's page.");
            return;
        }
        vault::save(&key_path(), &key.to_string());
        let set = &self.lib.sp_login.soloist;
        set.key.set_text("");
        set.new_key.set(true);
        set.failed.take();
        set.open.set(None);
        self.set_sp_login_error("");
        self.catalog.soloist.take();
        self.remember_spotify_pairing(false);
        self.soloist_page()
    }
    fn fetch_soloist(self: &Rc<Self>) {
        let set = &self.lib.sp_login.soloist;
        if set.busy.replace(true) {
            return;
        }
        self.soloist_page();
        let part = Arc::new(AtomicU32::new(0));
        let (weak, now) = (Rc::downgrade(self), part.clone());
        glib::timeout_add_local(Duration::from_millis(150), move || {
            let Some(a) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let set = &a.lib.sp_login.soloist;
            let n = now.load(Relaxed);
            if set.bar.is_mapped() && !set.browser.get() {
                set.bar.set_fraction(n as f64 / 100.);
                let text = tr(a.language(), "Getting Spotify's player…");
                set.state.set_text(&format!("{text} {n} %"))
            }
            if set.busy.get() {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
        let a = self.clone();
        self.services.task(download(part), move |done| {
            let set = &a.lib.sp_login.soloist;
            set.busy.set(false);
            match done {
                Ok(()) if set.finish.get() => a.connect_soloist(),
                Ok(()) => {
                    a.start_soloist();
                }
                Err(why) => {
                    a.status(&why);
                    set.failed.replace(why);
                }
            }
            a.soloist_page()
        })
    }
    /// Logging out: Soloist forgets the account too. The key stays.
    pub(super) fn leave_soloist(&self) {
        let set = &self.lib.sp_login.soloist;
        set.finish.set(false);
        set.failed.take();
        self.cfg.borrow_mut().spotify_setup = Some(SetupProgress::default());
        if let Some(s) = self.catalog.soloist.take() {
            s.stop()
        }
        let _ = std::fs::remove_file(catalog::librespot_cache_dir().join("credentials.json"));
        if !home().join("data").exists() || std::fs::write(home().join("logged-out"), "").is_err() {
            return;
        }
        std::thread::spawn(|| {
            // (it holds on to its files until it is gone; if Soranix ends first, the next start
            // does this)
            let _one = ONE.blocking_lock();
            for _ in 0..10 {
                forget_account(&home());
                if !home().join("logged-out").exists() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        });
    }
    /// At the start: have it signed in before the first song.
    pub(super) fn wake_soloist(self: &Rc<Self>) {
        let cfg = self.cfg.borrow();
        // Existing installs and paired players already have permission to start on launch.
        if cfg.spotify_free || cfg.spotify_setup.is_some_and(|p| !p.paired) || !key_path().exists() {
            return;
        }
        drop(cfg);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(800), move || {
            if let Some(a) = weak.upgrade() {
                if program().is_some() {
                    a.start_soloist();
                } else {
                    a.fetch_soloist()
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(uri: &str) -> Value {
        json!({"type": "track_changed", "item": {"uri": uri}})
    }
    fn want(uri: &str) -> Wanted {
        Wanted {
            uri: uri.into(),
            title: format!("The song {uri}"),
            ms: 200_000,
        }
    }
    fn named(uri: &str, name: &str, ms: u64) -> Value {
        json!({"type": "track_changed", "item": {"uri": uri, "decorations":
            {"identity": {"name": name}, "playback": {"duration_ms": ms}}}})
    }
    /// It has played for a while.
    fn later(f: &mut Follow) {
        f.fresh = Instant::now().checked_sub(FRESH);
        assert!(f.fresh.is_some())
    }
    fn status(s: &str) -> Value {
        json!({"type": "playback_changed", "status": s})
    }
    #[test]
    fn a_song_starts_and_what_soloist_adds_is_its_end() {
        let mut f = Follow::default();
        f.on(&song("old"));
        f.ask(want("a"));
        assert_eq!(f.on(&song("old")), [], "still the one before");
        assert_eq!(f.on(&song("a")), [Heard::Started]);
        assert_eq!(f.on(&status("playing")), [Heard::Playing(true)]);
        later(&mut f);
        assert_eq!(f.on(&song("radio")), [Heard::Ended]);
        assert_eq!(f.on(&song("radio 2")), [], "said once");
    }
    #[test]
    fn another_release_of_the_song_is_the_song() {
        let mut f = Follow::default();
        f.on(&song("old"));
        f.ask(want("a"));
        assert_eq!(f.on(&named("a2", "THE SONG A - Remastered 2011", 1)), [Heard::Started]);
        assert_eq!(f.on(&named("a3", "Das Lied", 200_900)), [], "and its name may change");
        later(&mut f);
        assert_eq!(f.on(&status("idle")), [Heard::Ended]);
        // Without a name it could be anything: only once ours didn't come after all.
        f.ask(want("b"));
        assert_eq!(f.on(&song("b2")), []);
        let mut out = vec![];
        assert!(f.late(&mut out) && f.on(&song("b2")).is_empty());
        f.wait(PATIENCE);
        assert!(f.late(&mut out) && f.on(&song("b2")).is_empty());
        assert!(!f.late(&mut out));
        assert_eq!((out, f.ours.as_deref()), (vec![Heard::Started], Some("b2")));
        // Another song isn't played in its place.
        f.ask(want("c"));
        for (n, more) in [true, true, false].into_iter().enumerate() {
            assert_eq!(f.on(&named(&format!("other {n}"), "Something else", 90_000)), []);
            assert!(f.until.is_some());
            let mut out = vec![];
            assert_eq!(f.late(&mut out), more);
            assert_eq!(out.is_empty(), more, "{out:?}")
        }
        assert!(!f.asked && f.ours.is_none());
    }
    #[test]
    fn the_queued_song_follows_without_an_end() {
        let mut f = Follow::default();
        f.ask(want("a"));
        f.on(&song("a"));
        f.queued = Some("b".into());
        assert_eq!(f.on(&song("b")), [Heard::Next("b".into())]);
        assert_eq!(f.on(&song("c")), [Heard::Ended]);
    }
    /// Right after the start Soloist still has the session from last time: it names other songs
    /// before the one that was asked for, and says things late. Nothing of that ends a song.
    #[test]
    fn the_session_from_last_time_skips_nothing() {
        let mut f = Follow::default();
        f.on(&song("last time"));
        let mut ended = 0;
        for n in 0..6 {
            f.ask(want(&format!("mine {n}")));
            for uri in ["restored".into(), format!("mine {n}"), "restored".into(), format!("mine {n}")] {
                ended += f.on(&song(&uri)).iter().filter(|h| **h == Heard::Ended).count()
            }
        }
        assert_eq!(ended, 0);
    }
    /// The player is only just waking up: it says "idle" once more after the song has begun.
    #[test]
    fn a_player_that_wakes_up_ends_nothing() {
        let mut f = Follow::default();
        f.ask(want("a"));
        f.on(&song("a"));
        assert!(!f.on(&status("idle")).contains(&Heard::Ended));
    }
    #[test]
    fn a_new_song_forgets_the_queued_one() {
        let mut f = Follow::default();
        f.ask(want("a"));
        f.on(&song("a"));
        f.queued = Some("b".into());
        f.ask(want("x"));
        f.on(&song("x"));
        later(&mut f);
        assert_eq!(f.on(&song("b")), [Heard::Ended]);
    }
    #[test]
    fn sound_is_never_made_loud_by_mistake() {
        let s = Sound::new(Default::default());
        assert!(s.restore(&[0.5]).is_none(), "level not known yet");
        s.gain.store((1. / DOWN).to_bits(), Relaxed);
        let back = s.restore(&[0.8 * DOWN, -DOWN]).unwrap();
        assert!((back[0] - 0.8).abs() < 1e-4 && (back[1] + 1.).abs() < 1e-4);
        assert!(s.restore(&[0.5]).is_none(), "somebody turned it up");
        assert!(s.restore(&[0.5 * DOWN]).is_none(), "and it stays shut");
        s.gain.store((1. / DOWN).to_bits(), Relaxed);
        assert!(s.restore(&[f32::NAN, f32::INFINITY]).is_none());
    }
    /// Something that answers like Soloist, on this computer.
    #[tokio::test]
    async fn a_whole_evening_with_a_pretended_soloist() {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        let (tx, rx) = unbounded_channel();
        let (news, mut heard) = unbounded_channel();
        let clock = Arc::new(Mutex::new(LibrespotClock::default()));
        let sound = Arc::new(Sound::new(Default::default()));
        let mut w = Wires {
            rx,
            news,
            clock: clock.clone(),
            sound: sound.clone(),
            pid: Default::default(),
        };
        tokio::spawn(async move { talk(port, &mut w).await });
        let (stream, _) = server.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        macro_rules! say {
            ($($v:tt)*) => {
                ws.send(Message::Text(json!($($v)*).to_string().into())).await.unwrap()
            };
        }
        macro_rules! told {
            () => {{
                let m = tokio::time::timeout(Duration::from_secs(2), ws.next());
                let Some(Ok(Message::Text(t))) = m.await.unwrap() else { panic!() };
                let v: Value = serde_json::from_str(&t).unwrap();
                format!("{} {}", v["command"].as_str().unwrap(), v["uri"].as_str().unwrap_or(""))
            }};
        }
        clock.lock().unwrap().active = true;
        // Asked for before it has signed in: it plays right after.
        tx.send(Cmd::Play(want("a"), 1)).unwrap();
        say!({"type": "auth_state", "logged_in": true, "is_active": false});
        assert_eq!((told!(), told!()), ("activate ".into(), "play a".into()));
        assert_eq!(heard.recv().await, Some(News::Ready));
        assert!(!sound.open.load(Relaxed));
        say!({"type": "track_changed", "item": {"uri": "a"}});
        say!({"type": "playback_changed", "status": "playing"});
        assert_eq!(heard.recv().await, Some(News::Playing(1)));
        assert!(sound.open.load(Relaxed) && clock.lock().unwrap().playing);
        // Another song: no pause in between, which would only take time.
        tx.send(Cmd::Stop).unwrap();
        tx.send(Cmd::Play(want("b"), 2)).unwrap();
        assert_eq!(told!(), "play b");
        say!({"type": "track_changed", "item": {"uri": "b"}});
        // The next one follows by itself.
        tx.send(Cmd::Queue("c".into())).unwrap();
        assert_eq!(told!(), "add_to_queue c");
        say!({"type": "track_changed", "item": {"uri": "c"}});
        assert_eq!(heard.recv().await, Some(News::Next(2, "c".into())));
        assert!(sound.open.load(Relaxed), "without a gap");
        // What Soloist would go on with is cut.
        tx.send(Cmd::Follows(3)).unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        say!({"type": "track_changed", "item": {"uri": "radio"}});
        assert_eq!(told!(), "pause ");
        assert_eq!(heard.recv().await, Some(News::Ended(3)));
        assert!(!sound.open.load(Relaxed));
        // A stop alone does pause.
        tx.send(Cmd::Stop).unwrap();
        assert_eq!(told!(), "pause ");
    }
    /// The first seconds after the start: the session from last time comes up first, and the
    /// song goes away again. Soranix asks for its own song until it plays, and never skips.
    #[tokio::test]
    async fn a_restless_start_skips_nothing() {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        let (tx, rx) = unbounded_channel();
        let (news, mut heard) = unbounded_channel();
        let clock = Arc::new(Mutex::new(LibrespotClock::default()));
        let sound = Arc::new(Sound::new(Default::default()));
        let mut w = Wires {
            rx,
            news,
            clock: clock.clone(),
            sound: sound.clone(),
            pid: Default::default(),
        };
        tokio::spawn(async move { talk(port, &mut w).await });
        let (stream, _) = server.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        let open = || sound.open.load(Relaxed);
        let soon = || tokio::time::sleep(Duration::from_millis(100));
        macro_rules! say {
            ($($v:expr),*) => {{ $(ws.send(Message::Text($v.to_string().into())).await.unwrap();)* soon().await }};
        }
        macro_rules! told {
            () => {{
                let m = tokio::time::timeout(Duration::from_secs(9), ws.next());
                let Some(Ok(Message::Text(t))) = m.await.unwrap() else { panic!() };
                let v: Value = serde_json::from_str(&t).unwrap();
                format!("{} {}", v["command"].as_str().unwrap(), v["uri"].as_str().unwrap_or(""))
            }};
        }
        let old = || named("old", "From last time", 150_000);
        clock.lock().unwrap().active = true;
        tx.send(Cmd::Play(want("a"), 7)).unwrap();
        say!(json!({"type": "auth_state", "logged_in": true, "is_active": false}));
        assert_eq!((told!(), told!()), ("activate ".into(), "play a".into()));
        say!(old(), status("playing"));
        assert!(!open(), "the old one isn't heard");
        say!(song("a"), status("playing"));
        assert!(open());
        // News from before, and the right thing right after it.
        say!(old());
        assert!(!open());
        say!(song("a"), status("playing"));
        assert!(open());
        // This time it really went away.
        say!(old(), status("playing"));
        assert!(!open());
        assert_eq!(told!(), "play a");
        say!(song("a"), status("playing"));
        assert!(open());
        say!(status("idle"));
        assert_eq!(told!(), "play a");
        // Now it plays nothing but that other one. That is said, and nothing else plays.
        say!(old(), status("playing"));
        assert_eq!(told!(), "pause ");
        assert!(!open());
        let mut all = vec![];
        while let Ok(n) = heard.try_recv() {
            all.push(n)
        }
        all.retain(|n| *n != News::Playing(7));
        assert_eq!(all, [News::Ready, News::Failed(7)]);
        // What is still said about the song before isn't about the new one.
        tx.send(Cmd::Play(want("b"), 8)).unwrap();
        assert_eq!(told!(), "play b");
        say!(status("idle"), song("b"), status("playing"));
        assert!(open());
        assert_eq!(heard.try_recv(), Ok(News::Playing(8)));
        assert!(heard.try_recv().is_err());
    }
    /// A line of the lyrics is clicked, and Soloist has to load that part of the song first.
    /// `says`: it also tells its status; else only that the position stands and moves again.
    async fn a_jump_that_has_to_load(says: bool) {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        let (tx, rx) = unbounded_channel();
        let (news, _heard) = unbounded_channel();
        let clock = Arc::new(Mutex::new(LibrespotClock::default()));
        let sound = Arc::new(Sound::new(Default::default()));
        let mut w = Wires {
            rx,
            news,
            clock: clock.clone(),
            sound: sound.clone(),
            pid: Default::default(),
        };
        tokio::spawn(async move { talk(port, &mut w).await });
        let (stream, _) = server.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        let s = Soloist::new(tx, clock.clone(), sound.clone(), Default::default());
        let at = |ms: u64, speed: f64| json!({"type": "position_sync", "position": {"position_ms": ms, "speed": speed}});
        let soon = || tokio::time::sleep(Duration::from_millis(100));
        macro_rules! say {
            ($v:expr) => {
                ws.send(Message::Text($v.to_string().into())).await.unwrap()
            };
        }
        say!(json!({"type": "auth_state", "logged_in": true, "is_active": true}));
        soon().await;
        s.play(want("a"), 1);
        soon().await;
        for v in [song("a"), status("playing"), at(0, 1.)] {
            say!(v)
        }
        soon().await;
        let runs = || {
            let c = clock.lock().unwrap();
            (sound.open.load(Relaxed), c.playing, c.position_ms)
        };
        assert_eq!(runs(), (true, true, 0));
        s.seek(60_000);
        assert!(!sound.open.load(Relaxed), "the old place isn't heard");
        soon().await;
        if says {
            say!(status("buffering"))
        }
        say!(at(60_000, 0.));
        tokio::time::sleep(Duration::from_millis(700)).await;
        if says {
            say!(status("playing"))
        }
        say!(at(60_000, 1.));
        soon().await;
        assert_eq!(runs(), (true, true, 60_000), "it goes on once it is loaded");
        // Paused here: what Soloist says late doesn't start it again.
        s.pause();
        soon().await;
        say!(status("playing"));
        say!(at(61_000, 1.));
        soon().await;
        assert!(matches!(runs(), (false, false, _)), "{:?}", runs());
        s.resume();
        soon().await;
        assert!(matches!(runs(), (true, true, _)), "{:?}", runs());
    }
    #[tokio::test]
    async fn a_jump_that_has_to_load_is_heard() {
        a_jump_that_has_to_load(true).await
    }
    #[tokio::test]
    async fn a_jump_that_only_tells_its_place_is_heard() {
        a_jump_that_has_to_load(false).await
    }
    #[tokio::test]
    #[ignore = "downloads from Spotify"]
    async fn the_real_one_downloads_and_starts() {
        let from = Instant::now();
        download(Default::default()).await.unwrap();
        let exe = program().unwrap();
        println!("installed in {:.1?}: {}", from.elapsed(), exe.display());
        let (_tx, rx) = unbounded_channel();
        let (news, mut heard) = unbounded_channel();
        let sound = Arc::new(Sound::new(Default::default()));
        let w = Wires {
            rx,
            news,
            clock: Default::default(),
            sound: sound.clone(),
            pid: Default::default(),
        };
        let from = Instant::now();
        tokio::spawn(run(exe, "not-a-real-key-0000".into(), home(), w));
        let said = tokio::time::timeout(Duration::from_secs(20), heard.recv()).await;
        println!("{said:?} after {:.1?}, direct {}", from.elapsed(), sound.direct.load(Relaxed));
    }
    #[test]
    fn logging_out_keeps_only_the_device_number() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir_all(data.join("cache").join("Users")).unwrap();
        for f in [".device_id", "settings", "cache/Users/somebody"] {
            std::fs::write(data.join(f), "x").unwrap()
        }
        // (nobody logged out)
        forget_account(dir.path());
        assert!(data.join("settings").exists());
        std::fs::write(dir.path().join("logged-out"), "").unwrap();
        forget_account(dir.path());
        let left: Vec<_> = std::fs::read_dir(&data).unwrap().map(|f| f.unwrap().file_name()).collect();
        assert_eq!(left, [".device_id"]);
        assert!(!dir.path().join("logged-out").exists());
    }
    #[test]
    fn the_steps_go_from_top_to_bottom() {
        use Step::*;
        assert_eq!(STEPS.map(|(step, _)| step), [ClientId, Devices, Player, Connect, Done]);
        for (state, step) in [
            ([false; 4], ClientId),
            ([true, false, false, false], Devices),
            ([true, true, false, false], Player),
            ([true, true, true, false], Connect),
            ([true; 4], Done),
        ] {
            let [id, opened, paired, signed] = state;
            assert_eq!(next_step(id, opened, paired, signed), step);
            assert_eq!(step.before_connect().is_some(), step < Connect);
        }
    }
    #[test]
    fn the_setup_resumes_after_devices_or_pairing() {
        for (before, next) in [(false, Step::Player), (true, Step::Connect)] {
            let progress = SetupProgress { devices_opened: true, paired: before };
            let saved = serde_json::to_string(&progress).unwrap();
            let after: SetupProgress = serde_json::from_str(&saved).unwrap();
            assert_eq!(next_step(true, after.devices_opened, after.paired, false), next);
        }
        let old: SetupProgress = serde_json::from_str("{}").unwrap();
        assert_eq!(next_step(true, old.devices_opened, true, true), Step::Done);
        let invalid_id = "g".repeat(32);
        assert_eq!(next_step(spotify_auth::is_valid_client_id(&invalid_id), true, false, false), Step::ClientId);
    }
    #[test]
    fn only_what_can_be_a_key_is_taken_from_what_was_copied() {
        assert!(looks_like_key("AbC123-def456_GHI789"));
        for no in ["", "a few words 123", "https://open.spotify.com/track/1", "short1", "onlylettersinthisone", "12345678901234567890"] {
            assert!(!looks_like_key(no), "{no}")
        }
    }
    #[test]
    fn keys_are_checked() {
        assert!(!valid_key("short") && !valid_key("has spaces in the middle of it"));
        assert!(valid_key("abcDEF0123456789-_abcdef"));
    }
    #[test]
    fn a_download_stays_in_its_folder_and_must_be_signed() {
        let zip = |name: &str| {
            let mut buf = std::io::Cursor::new(vec![]);
            let mut w = zip::ZipWriter::new(&mut buf);
            w.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut w, b"x").unwrap();
            w.finish().unwrap();
            buf.into_inner()
        };
        let dir = tempfile::tempdir().unwrap();
        let builds = dir.path().join("builds");
        assert!(install(&zip("../evil.txt"), &builds).is_err());
        assert!(!builds.join("evil.txt").exists() && !dir.path().join("evil.txt").exists());
        let why = install(&zip("soloist.exe"), &builds).unwrap_err();
        assert!(why.contains("signed"), "{why}");
        assert!(!builds.join("current").exists());

        // `builds/current` must name only a numeric build directory inside `builds`.
        std::fs::create_dir_all(builds.join("12345")).unwrap();
        std::fs::write(builds.join("12345/soloist.exe"), b"x").unwrap();
        std::fs::write(dir.path().join("soloist.exe"), b"outside").unwrap();
        for bad in ["", "  ", "..", "../", "12345/..", "abc"] {
            std::fs::write(builds.join("current"), bad).unwrap();
            assert!(current_exe(&builds).is_none(), "{bad:?}");
        }
        std::fs::write(builds.join("current"), "12345\n").unwrap();
        assert_eq!(current_exe(&builds), Some(builds.join("12345/soloist.exe")));
    }

    /// Another program's sound on its whole way: turned down, copied, brought back up, through
    /// the equalizer and out of the speakers (too quiet to hear). Gives what went in and what
    /// came out, each with the time its last sample was played.
    type Record = Arc<Mutex<Vec<(Instant, Vec<f32>)>>>;
    fn whole_way(sound: &str, secs: u64) -> (Record, Record) {
        gst::init().unwrap();
        let mut child = tap::another_program(sound);
        let pid = child.id();
        let mut a = audio::Audio::new(false).unwrap();
        a.volume(0.02);
        let s = Arc::new(Sound::new(a.appsrc.clone()));
        let (went, came) = (Record::default(), Record::default());
        let (to, me) = (went.clone(), s.clone());
        let _in = tap::listen(pid, move |x| {
            me.hear(x);
            to.lock().unwrap().push((Instant::now(), x.to_vec()))
        })
        .unwrap();
        let (tx, rx) = mpsc::channel();
        s.level.lock().unwrap().replace(tx);
        let me = s.clone();
        let down = std::thread::spawn(move || keep_down(pid, &me, rx));
        a.load_live().unwrap();
        s.open.store(true, Relaxed);
        s.check();
        std::thread::sleep(Duration::from_millis(2500));
        assert!(s.gain.load(Relaxed) != 0, "it wasn't turned down");
        let to = came.clone();
        let _out = tap::listen(std::process::id(), move |x| {
            to.lock().unwrap().push((Instant::now(), x.to_vec()))
        })
        .unwrap();
        went.lock().unwrap().clear();
        std::thread::sleep(Duration::from_secs(secs));
        s.level.lock().unwrap().take();
        down.join().unwrap();
        a.set(State::Null).unwrap();
        let _ = child.kill();
        let _ = child.wait();
        (went, came)
    }
    fn ticks(sound: &Record, over: f32) -> Vec<Instant> {
        let mut found: Vec<Instant> = vec![];
        for (at, x) in sound.lock().unwrap().iter() {
            if let Some(i) = x.iter().position(|x| x.abs() > over) {
                let t = *at - Duration::from_secs_f64((x.len() - i) as f64 / 96_000.);
                if found.last().is_none_or(|l| t.duration_since(*l) > Duration::from_millis(100)) {
                    found.push(t)
                }
            }
        }
        found
    }
    #[test]
    #[ignore = "needs a sound output"]
    fn the_way_through_the_equalizer_is_short() {
        let (went, came) =
            whole_way("audiotestsrc wave=ticks tick-interval=300000000 volume=0.02", 8);
        let (went, came) = (ticks(&went, 0.004 * DOWN), ticks(&came, 0.004 * 0.02));
        let mut late: Vec<f64> = went
            .iter()
            .filter_map(|w| {
                let c = came.iter().find(|c| **c > *w)?;
                Some(c.duration_since(*w).as_secs_f64() * 1000.)
            })
            .collect();
        late.sort_by(f64::total_cmp);
        println!("{} ticks in, {} out, delays {late:.0?} ms", went.len(), came.len());
        assert!(late.len() > 15 && late[late.len() / 2] < 100.);
    }
    #[test]
    #[ignore = "needs a sound output"]
    fn the_way_through_the_equalizer_has_no_gaps() {
        let (_, came) = whole_way("audiotestsrc freq=1000 volume=0.02", 25);
        let sound: Vec<f64> = came
            .lock()
            .unwrap()
            .iter()
            .flat_map(|(_, x)| x.iter().step_by(2).map(|x| *x as f64).collect::<Vec<_>>())
            .collect();
        // Every sample of a tone follows from the two before it.
        let k = 2. * (std::f64::consts::TAU / 48.).cos();
        let peak = sound.iter().fold(0f64, |a, x| a.max(x.abs()));
        let bad: Vec<usize> = (2..sound.len())
            .filter(|&i| (sound[i] - k * sound[i - 1] + sound[i - 2]).abs() > peak * 0.02)
            .collect();
        let mut breaks: Vec<f64> = vec![];
        for i in bad {
            let t = i as f64 / 48_000.;
            if breaks.last().is_none_or(|l| t - l > 0.02) {
                breaks.push(t)
            }
        }
        println!("{:.1} s, peak {peak:.2e}, breaks at {breaks:.2?}", sound.len() as f64 / 48_000.);
        assert!(peak > 1e-4 && breaks.len() <= 1);
    }
}
