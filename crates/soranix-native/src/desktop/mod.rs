mod about;
mod artist;
mod artwork;
mod audio;
mod cache;
mod catalog;
mod choose;
mod classic;
mod comments;
mod controls;
mod dock;
mod drag;
mod equalizer;
mod extras;
mod font;
mod group;
mod import;
mod integration;
mod items;
mod jingle;
mod kept;
mod library;
mod librespot_player;
mod links;
mod lists;
mod local;
mod lyrics;
mod media;
mod mixes;
mod now;
mod osd;
mod outputs;
mod popup;
mod queue;
mod resize;
mod searchcmd;
mod services;
mod similar;
mod skin;
mod social;
mod sp_browser;
mod spotify;
mod ui;
mod vault;
mod visual;
#[cfg(windows)]
mod win;
mod ytm;
use catalog::{SP, YT};
use gstreamer::{self as gst, prelude::*, State};
use gtk::{glib, prelude::*};
use queue::{Queue, Track};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use services::{Services, COLORS, JF, NAMES, ORDER, SHORT_NAMES};
use skin::{skin, SKINS};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};
use ui::*;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct SavedTrack {
    pub service: usize,
    pub id: String,
    pub kind: String,
    pub artist: String,
    pub album: String,
    pub dur: u64,
    pub title: String,
    pub cover: String,
    pub uri: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub station: String,
}
impl SavedTrack {
    pub fn from_track(t: &Track) -> Self {
        Self {
            service: t.service,
            id: t.id.clone(),
            kind: t.kind.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            dur: t.dur,
            title: t.title.clone(),
            // Neither a login nor an address that is only good for this run goes to disk.
            cover: cache::public_cover(t.service, &t.cover),
            uri: if matches!(t.service, 0 | YT | SP) {
                t.uri.to_string()
            } else {
                "about:blank".into()
            },
            station: t.station.clone(),
        }
    }
    pub fn to_track(&self) -> Option<Track> {
        if self.service >= NAMES.len() {
            return None;
        }
        let uri = url::Url::parse(&self.uri)
            .ok()
            .unwrap_or_else(|| url::Url::parse("about:blank").unwrap());
        Some(Track {
            service: self.service,
            id: self.id.clone(),
            kind: self.kind.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            dur: self.dur,
            title: self.title.clone(),
            cover: self.cover.clone(),
            station: self.station.clone(),
            uri,
            ..Track::empty()
        })
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct MixedPlaylist {
    pub name: String,
    pub tracks: Vec<SavedTrack>,
}

/// The playlist as it is kept between starts.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedQueue {
    tracks: Vec<SavedTrack>,
    /// The list from the library that plays instead of the playlist.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    apart: Vec<SavedTrack>,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// Where the playlist was: the row and, with "resume" on, the position in milliseconds.
    place: Option<(usize, u64)>,
    repeat_one: bool,
    /// The version whose news were shown.
    seen_version: String,
    /// "Not now" to a new version: which one, and when (Unix time in seconds).
    update_later: Option<(String, u64)>,
    comments_geometry: Option<(i32, i32, i32, i32)>,
    mini_vis: u8,
    hide_art: bool,
    hide_lyrics: bool,
    lyrics_theme: String,
    covers: bool,
    hide_logo: bool,
    plain_frames: bool,
    language: usize,
    on_top: bool,
    taskbar: bool,
    notify: bool,
    resume: bool,
    cue: Option<(PathBuf, u64)>,
    discord: bool,
    discord_ids: std::collections::HashMap<usize, String>,
    sink: String,
    /// The start-up sound: a copy in the settings folder, its own name, and whether it rests.
    startup: Option<PathBuf>,
    startup_name: String,
    startup_off: bool,
    /// The order of Pandora's stations, and when each one played last.
    stations: String,
    stations_played: std::collections::BTreeMap<String, i64>,
    /// The addresses and names typed when signing in, for the next time. Never a password.
    logins: std::collections::BTreeMap<usize, Vec<String>>,
    /// How local songs are sorted, and whether backwards.
    local_sort: (usize, bool),
    radio: bool,
    overlay_lyrics: bool,
    overlay_comments: bool,
    duck: u8,
    #[serde(rename = "close_to_tray")]
    tray: bool,
    hotkeys: bool,
    visual: usize,
    visual_auto: bool,
    allowed: Vec<usize>,
    base_eq: [f64; 11],
    base_on: Option<bool>,
    song_eq: std::collections::HashMap<String, equalizer::SongEq>,
    /// Equalizer settings saved under a name.
    my_eq: std::collections::BTreeMap<String, [f64; 11]>,
    mini: bool,
    /// Ask to play music links that are copied in other programs.
    link_copy: bool,
    /// `spotify:` links open Soranix (Windows).
    spotify_links: bool,
    /// The YouTube Music songs picked by hand for Spotify songs.
    sp_picks: std::collections::BTreeMap<String, String>,
    skin: String,
    volume: f64,
    balance: f32,
    bands: [f64; 10],
    pre: f64,
    enabled: bool,
    auto: bool,
    remaining: bool,
    shuffle: bool,
    repeat: bool,
    service: usize,
    spotify_client_id: String,
    spotify_free: bool,
    folders: Vec<PathBuf>,
    files: Vec<PathBuf>,
    favorites: Vec<PathBuf>,
    recent: Vec<PathBuf>,
    yt_recent: Vec<ytm::Bookmark>,
    yt_favorites: Vec<ytm::Bookmark>,
    /// Playlists, albums and stations of every service.
    kept_favorites: Vec<kept::Kept>,
    kept_recent: Vec<kept::Kept>,
    kept_filled: bool,
    mixed_playlists: Vec<MixedPlaylist>,
    rolled: Vec<usize>,
    sizes: Vec<(i32, i32)>,
    positions: Vec<(i32, i32)>,
    visible: Vec<bool>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            place: None,
            repeat_one: false,
            seen_version: String::new(),
            update_later: None,
            // (macOS can ask each time a program looks at what was copied)
            link_copy: !cfg!(target_os = "macos"),
            spotify_links: false,
            sp_picks: Default::default(),
            covers: true,
            hide_logo: false,
            plain_frames: false,
            language: popup::system_language(),
            on_top: false,
            taskbar: false,
            notify: false,
            resume: false,
            cue: None,
            discord: false,
            discord_ids: Default::default(),
            sink: String::new(),
            startup: None,
            startup_name: String::new(),
            startup_off: false,
            stations: "recent".into(),
            stations_played: Default::default(),
            logins: Default::default(),
            local_sort: (0, false),
            radio: true,
            comments_geometry: None,
            mini_vis: 0,
            hide_art: false,
            hide_lyrics: false,
            lyrics_theme: "Default".into(),
            overlay_lyrics: false,
            overlay_comments: false,
            duck: 0,
            tray: true,
            hotkeys: false,
            visual: 0,
            visual_auto: false,
            allowed: vec![],
            base_eq: [0.; 11],
            base_on: None,
            song_eq: Default::default(),
            my_eq: Default::default(),
            mini: false,
            skin: "Classic".into(),
            volume: 0.7,
            balance: 0.,
            bands: [0.; 10],
            pre: 0.,
            enabled: true,
            auto: false,
            remaining: false,
            shuffle: false,
            repeat: false,
            service: 0,
            spotify_client_id: String::new(),
            spotify_free: true,
            folders: vec![],
            files: vec![],
            favorites: vec![],
            recent: vec![],
            yt_recent: vec![],
            yt_favorites: vec![],
            kept_favorites: vec![],
            kept_recent: vec![],
            kept_filled: false,
            mixed_playlists: vec![],
            rolled: vec![],
            sizes: vec![],
            positions: vec![],
            visible: vec![],
        }
    }
}
/// With a file "portable.txt" next to the program, everything it keeps stays in the "data"
/// folder there. The portable package says its folder in SORANIX_PORTABLE_DIR.
fn portable() -> Option<&'static Path> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        if !cfg!(windows) {
            return None;
        }
        if let Some(dir) = std::env::var_os("SORANIX_PORTABLE_DIR").map(PathBuf::from) {
            if dir.is_absolute() {
                return Some(dir.join("Soranix Data"));
            }
        }
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        let found = [Some(dir), dir.parent().filter(|_| dir.ends_with("bin"))]
            .into_iter()
            .flatten()
            .find(|d| d.join("portable.txt").is_file())
            .map(|d| d.join("data"));
        found
    })
    .as_deref()
}
fn root() -> PathBuf {
    match portable() {
        Some(dir) => dir.to_path_buf(),
        None => glib::user_config_dir().join("soranix-native"),
    }
}
/// Covers that were already fetched. Safe to delete at any time.
fn cover_dir() -> PathBuf {
    match portable() {
        Some(dir) => dir.join("covers"),
        None => glib::user_cache_dir().join("soranix-native").join("covers"),
    }
}
fn queue_file() -> PathBuf {
    root().join("queue.json")
}
fn config() -> PathBuf {
    root().join("settings.json")
}
struct Player {
    /// Shown in place of the song's name for a moment.
    message: controls::Message,
    /// Where the seek slider is held, while it is.
    seek: Option<f64>,
    mini_vis: u8,
    mono: bool,
    scroll_start: std::time::Instant,
    /// The song a radio station has on air, in place of the station.
    on_air: Option<Track>,
    logo: bool,
    external: Option<media::External>,
    librespot_clock: Option<Arc<std::sync::Mutex<librespot_player::LibrespotClock>>>,
    classic: bool,
    art: skin::Sheets,
    /// Changes with the skin.
    look: i32,
    regions: skin::SkinRegion,
    a: audio::Audio,
    /// What plays: the playlist, or a list from the library while `own` keeps the playlist.
    queue: Queue,
    own: Option<Queue>,
    vol: f64,
    attenuation: f64,
    balance: f32,
    service: usize,
    remaining: bool,
    shaded: bool,
    eq_visible: bool,
    list_visible: bool,
    enabled: bool,
    auto: bool,
    gains: [f64; 11],
    meter: audio::MiniMeter,
    spectrum: [f32; 36],
    kbps: u32,
    khz: u32,
}
impl Player {
    /// What the playlist window shows.
    fn list(&self) -> &Queue {
        self.own.as_ref().unwrap_or(&self.queue)
    }
    fn list_mut(&mut self) -> &mut Queue {
        self.own.as_mut().unwrap_or(&mut self.queue)
    }
    /// The playlist window's list is the one that plays from now on.
    fn back_to_list(&mut self) {
        if let Some(mut own) = self.own.take() {
            own.like(&self.queue);
            self.queue = own
        }
    }
    fn lists_version(&self) -> u64 {
        let own = self.own.as_ref().map_or(0, |q| q.version);
        self.queue.version.max(own)
    }
    fn caption(&self) -> String {
        self.shown()
            .map(Track::label)
            .unwrap_or_else(|| NAMES[self.service].to_uppercase())
    }
    fn apply(&self) {
        let volume = self.vol * self.attenuation;
        self.a.volume(volume);
        if let Ok(mut tone) = self.a.tone.lock() {
            *tone = equalizer::Tone {
                on: self.enabled,
                gains: self.gains,
                balance: self.balance as f64,
                volume,
            }
        }
    }
    /// The position to show: the one the seek slider is held at, or the song's.
    fn shown_time(&self) -> (u64, u64) {
        let (pos, len) = self.time();
        match self.seek {
            Some(f) => ((len as f64 * f) as u64, len),
            None => (pos, len),
        }
    }
}
struct App {
    controls: controls::Controls,
    corner: osd::Corner,
    group: group::WindowGroup,
    now: now::Now,
    hidden_pos: RefCell<std::collections::HashMap<usize, (i32, i32)>>,
    mini_click: Cell<u32>,
    comments_feed: RefCell<Vec<String>>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    duck_check: Cell<bool>,
    /// Similar music after a searched song, and that the player waits for more of it.
    mix: RefCell<Option<similar::Mix>>,
    mix_waits: Cell<bool>,
    /// Counts the sign-ins in the browser: only the last one is waited for.
    sign_in: Cell<u32>,
    /// The player of the start-up sound, while it plays.
    jingle: RefCell<Option<gst::Element>>,
    blinks: Cell<bool>,
    /// Since when the song really plays (for stations that drop out).
    live_from: Cell<Option<std::time::Instant>>,
    /// When Pandora was last asked for songs in place of old ones.
    fresh: Cell<i64>,
    /// When a radio station is asked again what it has on air.
    air_at: Cell<Option<std::time::Instant>>,
    /// What the user's server knows of this play: nothing, that it started, that it counts.
    counted: Cell<u8>,
    desktop: integration::Desktop,
    mini: RefCell<Option<(Vec<bool>, bool)>>,
    rpc: Arc<soranix_core::discord_rpc::DiscordRpcClient>,
    pulled: RefCell<Option<drag::Drag>>,
    /// What watches the music folders.
    watch: RefCell<Option<local::Watch>>,
    shown: RefCell<social::Shown>,
    /// When the songs that wait for Last.fm are sent again, and whether some are on their way.
    fm_retry: Cell<Option<std::time::Instant>>,
    fm_busy: Cell<bool>,
    /// When this song started, in seconds.
    fm_start: Cell<i64>,
    /// What Last.fm complained about, said once.
    fm_warned: RefCell<String>,
    fm: RefCell<Value>,
    fm_now: Cell<bool>,
    fm_sent: Cell<bool>,
    /// Milliseconds of the current song that were heard.
    fm_heard: Cell<u64>,
    /// Songs Last.fm did not take yet.
    fm_left: RefCell<Vec<Value>>,
    catalog: catalog::Catalog,
    drag: RefCell<Option<dock::Drag>>,
    rolls: RefCell<std::collections::HashMap<usize, (i32, Vec<gtk::Widget>)>>,
    panels: RefCell<std::collections::HashMap<usize, resize::Panel>>,
    library_width: i32,
    playlist_height: i32,
    cover: gtk::DrawingArea,
    song: gtk::Label,
    artist: gtk::Label,
    timing: lyrics::Timing,
    lyrics_text: gtk::Label,
    visual: Cell<usize>,
    fx: RefCell<visual::Visual>,
    p: RefCell<Player>,
    cfg: RefCell<Settings>,
    services: Arc<Services>,
    windows: Vec<gtk::Window>,
    views: Vec<gtk::DrawingArea>,
    css: gtk::CssProvider,
    lib: library::Library,
    playlist: Table,
    next: Table,
    media_serial: Cell<u64>,
    play_id: Cell<u64>,
    play_retry: Cell<u8>,
    /// Songs in a row that would not play: after a few the player stops instead of running
    /// through the whole list.
    failures: Cell<u32>,
    /// Where the next song has to start, in milliseconds.
    resume_at: Cell<Option<u64>>,
    /// What was last written to disk: the settings' digest and the playlist's version.
    saved: Cell<(u64, u64)>,
    progress: RefCell<Option<glib::SourceId>>,
}
impl App {
    fn status(&self, text: &str) {
        // The library shows it; with the library closed the player's title does.
        if !self.windows[3].is_visible() {
            self.flash(text, 3000)
        }
        self.lib.status.set_text(text);
        self.lib.status.set_tooltip_text(Some(text));
        self.views[0].set_tooltip_text(Some(text))
    }
    fn redraw(&self) {
        for v in &self.views {
            v.queue_draw()
        }
    }
    fn refresh_queue(&self) {
        let p = self.p.borrow();
        // Songs the user picked in the list stay picked: only the mark on the song that was
        // playing moves along with it.
        let picked = self.playlist.selected();
        let before = self.playlist.current();
        let follow = picked.is_empty() || before.is_some_and(|b| picked == [b]);
        self.playlist.fill(&p.list().tracks);
        self.next.fill_indices(&p.queue.tracks, p.queue.upcoming());
        // The playing song is marked while the playlist is what plays.
        let now = p.queue.index().filter(|_| p.own.is_none());
        self.playlist.set_current(now);
        if let Some(i) = now.filter(|_| follow && now != before) {
            self.playlist.select(i)
        }
        drop(p);
        self.redraw()
    }
    fn toggle(&self, i: usize) {
        let w = &self.windows[i];
        if w.is_visible() {
            w.hide()
        } else {
            w.show();
            w.present()
        }
        let mut p = self.p.borrow_mut();
        p.eq_visible = self.windows[4].is_visible();
        p.list_visible = self.windows[2].is_visible();
        drop(p);
        self.redraw()
    }
    /// Play a list from the library (or a link, a mix...) and leave the playlist as it is.
    fn play_apart(self: &Rc<Self>, tracks: Vec<Track>, index: Option<usize>) {
        if tracks.is_empty() {
            return;
        }
        {
            let mut p = self.p.borrow_mut();
            let next = Queue::beside(&p.queue, vec![]);
            let was = std::mem::replace(&mut p.queue, next);
            if p.own.is_none() {
                p.own = Some(was);
                p.list_mut().settle();
                // What is picked in the playlist from now on was picked to be played.
                self.playlist.tree.selection().unselect_all()
            }
        }
        self.play_list(tracks, index)
    }
    /// Play these songs as the new playlist.
    fn replace(self: &Rc<Self>, tracks: Vec<Track>, index: Option<usize>) {
        if tracks.is_empty() {
            return;
        }
        self.p.borrow_mut().back_to_list();
        self.play_list(tracks, index)
    }
    fn play_list(self: &Rc<Self>, tracks: Vec<Track>, index: Option<usize>) {
        let mut p = self.p.borrow_mut();
        self.mix.take();
        self.failures.set(0);
        self.resume_at.set(None);
        p.queue.replace(tracks);
        if let Some(i) = index {
            p.queue.select(i)
        }
        drop(p);
        self.play();
        self.learn_files()
    }
    fn advance(self: &Rc<Self>, back: bool, automatic: bool) {
        // Where the song from last time was left says nothing about the next one.
        self.resume_at.set(None);
        if automatic && self.sleep_now() {
            self.p.borrow_mut().queue.advance(false, true);
            self.stop();
            self.refresh_queue();
            self.flash("SLEEP TIMER: GOOD NIGHT", 4000);
            return;
        }
        if !back && !automatic {
            self.mix_skipped()
        }
        let more = self.p.borrow_mut().queue.advance(back, automatic);
        if more {
            self.play()
        } else {
            self.stop();
            if automatic && self.mix.borrow().is_some() {
                self.mix_waits.set(true);
                self.mix_more()
            }
        }
    }
    fn stop(self: &Rc<Self>) {
        self.stop_librespot();
        self.now.stop_video();
        self.fm_now.set(false);
        self.fm_sent.set(false);
        self.fm_heard.set(0);
        self.mix_waits.set(false);
        self.air_at.take();
        self.counted.set(0);
        self.live_from.set(None);
        self.play_id.set(self.play_id.get() + 1);
        self.catalog.clear_connect_device();
        let mut p = self.p.borrow_mut();
        p.external = None;
        p.on_air = None;
        p.librespot_clock = None;
        let _ = p.a.set(State::Null);
        p.meter = Default::default();
        p.spectrum.fill(0.);
        p.a.wave.lock().unwrap().clear();
        p.scroll_start = std::time::Instant::now();
        p.mono = false;
        p.kbps = 0;
        p.khz = 0;
        drop(p);
        self.discord_update();
        self.update_title();
        if let Some(timer) = self.progress.borrow_mut().take() {
            timer.remove()
        }
        self.redraw()
    }
    /// Once a song really plays: go to where it was left, and forget earlier failures.
    fn settle(self: &Rc<Self>) {
        let (pos, len) = self.p.borrow().time();
        if pos > 1_000_000_000 && self.live_from.get().is_none() {
            self.live_from.set(Some(std::time::Instant::now()));
            self.failures.set(0)
        }
        if len <= 1 {
            return;
        }
        if let Some(ms) = self.resume_at.take() {
            let at = ms as f64 * 1e6;
            if at < len as f64 {
                self.seek_to(at / len as f64);
                self.flash(
                    &format!("PICKED UP AT {}", controls::clock(at as u64)),
                    2000,
                )
            }
        } else if pos > 1_000_000_000 {
            self.failures.set(0)
        }
    }
    /// A song would not play. Say why, and go on with the next one instead of falling silent.
    fn song_failed(self: &Rc<Self>, why: &str) {
        let n = self.failures.get() + 1;
        self.failures.set(n);
        let more = !self.p.borrow().queue.upcoming().is_empty();
        self.stop();
        // (after YouTube's check every other song would fail as well)
        if !more || n >= 5 || why == ytm::ROBOT {
            self.failures.set(0);
            self.status(why);
            return;
        }
        self.status(&format!("{why} Going on with the next song…"));
        let id = self.play_id.get();
        let a = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            if a.play_id.get() == id {
                a.advance(false, false)
            }
        });
    }
    fn update_timer(self: &Rc<Self>) {
        if let Some(timer) = self.progress.borrow_mut().take() {
            timer.remove()
        }
        self.discord_update();
        if self.p.borrow().state() == State::Paused {
            self.blink()
        }
        if self.p.borrow().a.state == State::Playing {
            let weak = Rc::downgrade(self);
            self.progress.replace(Some(glib::timeout_add_local(
                Duration::from_millis(250),
                move || {
                    let Some(app) = weak.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    app.update_title();
                    app.fm_update();
                    app.listen();
                    app.discord_update();
                    app.settle();
                    if app.views[6].is_mapped() || app.cfg.borrow().overlay_lyrics {
                        app.tick_lyrics();
                    }
                    for i in [0, 2] {
                        if app.views[i].is_mapped() {
                            app.views[i].queue_draw()
                        }
                    }
                    glib::ControlFlow::Continue
                },
            )));
        }
        self.update_title();
        self.redraw()
    }
    /// The time blinks for as long as the song is paused, like Winamp's.
    fn blink(self: &Rc<Self>) {
        if self.blinks.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(500), move || {
            let Some(a) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            a.views[0].queue_draw();
            if a.p.borrow().state() == State::Paused {
                return glib::ControlFlow::Continue;
            }
            a.blinks.set(false);
            glib::ControlFlow::Break
        });
    }
    fn pause(self: &Rc<Self>) {
        if self.librespot_command("PlayPause", None) {
            return;
        }
        if self.external_command("PlayPause", None) {
            return;
        }
        if self.spotify_web_command("PlayPause", None) {
            return;
        }
        let mut p = self.p.borrow_mut();
        let next = match p.a.state {
            State::Playing => State::Paused,
            State::Paused => State::Playing,
            _ => return,
        };
        if p.a.set(next).is_err() {
            self.status("Cannot change playback state")
        }
        drop(p);
        self.update_timer();
        if next == State::Paused {
            self.sink_bars()
        }
    }
    fn play(self: &Rc<Self>) {
        self.play_retry.set(0);
        if self.cfg.borrow().visual_auto {
            self.cycle_visual(2);
        }
        self.external_command("Pause", None);
        self.stop_jingle();
        self.stop();
        self.refresh_queue();
        let Some(t) = self.p.borrow().queue.current().cloned() else {
            return;
        };
        self.comments_feed.borrow_mut().clear();
        self.mix_step();
        self.sync_now();
        self.resume_video();
        if self.now.comments.get().is_some_and(|w| w.is_visible()) {
            self.comments(false);
        }
        if matches!(t.service, 5 | YT)
            && self.cfg.borrow().overlay_comments
            && !self.now.comments.get().is_some_and(|w| w.is_visible())
        {
            self.comments(true)
        }
        // These servers send the song's tags and cover along with the stream.
        if !matches!(t.service, 1 | JF)
            && (self.windows[6].is_visible() || self.cfg.borrow().overlay_lyrics)
        {
            self.update_song(&t);
        }
        if t.service == SP {
            self.play_spotify(t);
            return;
        }
        if t.service == 0 {
            self.start(t);
            return;
        }
        self.status("Loading stream…");
        let id = self.play_id.get();
        let app = self.clone();
        let s = self.services.clone();
        self.services.task(
            async move {
                let mut t = t;
                let uri = s.resolve(&mut t).await;
                (t, uri)
            },
            move |(mut t, uri)| {
                if app.play_id.get() != id {
                    return;
                }
                if matches!(t.service, 1 | JF) {
                    if let Some(now) = app.p.borrow_mut().queue.current_mut() {
                        *now = t.clone();
                    }
                    app.refresh_queue();
                    if app.windows[6].is_visible() || app.cfg.borrow().overlay_lyrics {
                        app.update_song(&t);
                    }
                }
                match uri {
                    Ok(url) => {
                        t.uri = url;
                        app.start(t)
                    }
                    Err(why) if why == services::EXPIRED => app.pandora_fresh(&t),
                    Err(why) => app.song_failed(&why),
                }
            },
        )
    }
    fn remember_eq(&self, p: &Player) {
        if !p.auto {
            return;
        }
        if let Some(key) = p.queue.current().and_then(Track::key) {
            let own = equalizer::SongEq::new(p.enabled, p.gains);
            equalizer::remember(&mut self.cfg.borrow_mut().song_eq, key, own)
        }
    }
    /// With AUTO on, a song gets the equalizer settings that were made for it.
    pub(super) fn recall_eq(&self, t: &Track) {
        let mut p = self.p.borrow_mut();
        if !p.auto {
            return;
        }
        let cfg = self.cfg.borrow();
        let own = t.key().and_then(|k| cfg.song_eq.get(&k).copied());
        let (on, gains) = own.map_or((None, cfg.base_eq), |e| e.parts());
        p.enabled = on.or(cfg.base_on).unwrap_or(p.enabled);
        p.gains = gains.map(|v| v.clamp(-12., 12.));
        p.apply();
        drop((p, cfg));
        if own.is_some() {
            self.flash("EQ: THIS SONG'S SETTINGS", 1500)
        }
    }
    fn start(self: &Rc<Self>, t: Track) {
        self.recall_eq(&t);
        if let Some(sink) = self.desktop.sink.take() {
            self.p.borrow().a.player.set_property("audio-sink", sink);
        }
        if self.p.borrow_mut().a.load(&t).is_err() {
            self.song_failed("Cannot start playback.");
            return;
        }
        self.pandora_refill(&t);
        match t.service {
            3 | 4 => self.note_played(&t, 0, &[]),
            6 => self.station_played(&t.station),
            _ => {}
        }
        if t.service == YT {
            let mut c = self.cfg.borrow_mut();
            ytm::Bookmark::update(&mut c.yt_recent, &t, true);
            c.yt_recent.truncate(100);
        }
        let next_yt = {
            let p = self.p.borrow();
            p.queue
                .upcoming()
                .first()
                .and_then(|&i| p.queue.tracks.get(i))
                .filter(|next| next.service == YT && !next.id.is_empty())
                .map(|next| next.id.clone())
        };
        if let Some(next_id) = next_yt {
            self.services.rt.spawn(ytm::prefetch(next_id));
        }
        self.prepare_next();
        if let Ok(path) = t.uri.to_file_path() {
            let mut cfg = self.cfg.borrow_mut();
            cfg.recent.retain(|p| p != &path);
            cfg.recent.insert(0, path.clone());
            cfg.recent.truncate(100);
            let id = self.play_id.get();
            let app = self.clone();
            self.services.task(
                async move {
                    tokio::task::spawn_blocking(move || {
                        soranix_core::local_tags::read_tags(&path, false).ok()
                    })
                    .await
                    .ok()
                    .flatten()
                },
                move |tags| {
                    if app.play_id.get() != id {
                        return;
                    }
                    let read = tags.is_some();
                    if let Some(tags) = tags {
                        let mut p = app.p.borrow_mut();
                        p.kbps = tags.kbps;
                        p.khz = tags.khz;
                        if let Some(track) = p.queue.current_mut() {
                            track.title = tags.title;
                            track.artist = tags.artist;
                            track.album = tags.album;
                            track.dur = tags.dur;
                        }
                    }
                    let song = app.p.borrow().queue.current().cloned();
                    if let Some(song) = song {
                        if read && app.windows[6].is_visible() {
                            app.song.set_text(&song.title);
                            app.artist.set_text(&song.artist);
                        }
                        app.notify_song(&song);
                        app.corner_cover();
                    }
                    if read {
                        app.refresh_queue();
                    }
                },
            );
        }
        if t.service != 0 {
            // (a file's name and artist are read from it first)
            self.notify_song(&t);
        }
        self.song_cover(&t);
        self.controls.message.take();
        self.lib.status.set_text(&t.label());
        self.views[0].set_tooltip_text(Some(&t.label()));
        self.update_timer()
    }
    /// Find the Spotify song that comes next, when its sound comes from YouTube Music.
    fn prepare_next(self: &Rc<Self>) {
        let next = {
            let p = self.p.borrow();
            let next = p
                .queue
                .upcoming()
                .first()
                .and_then(|&i| p.queue.tracks.get(i));
            next.filter(|t| t.service == SP).cloned()
        };
        if let Some(next) = next {
            if self.spotify_is_free_mode() || !self.spotify_connected() {
                self.prepare_spotify(next)
            }
        }
    }
    /// Pandora gives a station's songs a few at a time: ask for the next ones in time.
    fn pandora_refill(self: &Rc<Self>, t: &Track) {
        if t.service != 6 || t.station.is_empty() || self.p.borrow().queue.upcoming().len() > 1 {
            return;
        }
        let (a, s, station) = (self.clone(), self.services.clone(), t.station.clone());
        let ask = station.clone();
        self.services.task(
            async move { s.dispatch(6, "more", vec![json!(ask)]).await },
            move |res| {
                let still =
                    a.p.borrow()
                        .queue
                        .current()
                        .is_some_and(|t| t.service == 6 && t.station == station);
                match res {
                    Ok(v) if still => {
                        let mut rows = services::items(6, &v);
                        let mut p = a.p.borrow_mut();
                        rows.retain(|r| !p.queue.tracks.iter().any(|t| t.id == r.id));
                        p.queue.append(rows);
                        drop(p);
                        a.refresh_queue()
                    }
                    Err(e) if still => a.status(&services::explain(&e)),
                    _ => {}
                }
            },
        );
    }
    /// Write the settings and the playlist when they differ from what is on disk.
    fn save(&self) {
        {
            let p = self.p.borrow();
            let (digest, version) = self.saved.get();
            if version != p.lists_version() {
                let kept = |q: &Queue| q.tracks.iter().map(SavedTrack::from_track).collect();
                let list = SavedQueue {
                    tracks: kept(p.list()),
                    apart: p.own.as_ref().map_or(vec![], |_| kept(&p.queue)),
                };
                match serde_json::to_vec(&list)
                    .map_err(Into::into)
                    .and_then(|d| soranix_core::storage::write_private_file(&queue_file(), &d))
                {
                    Ok(()) => self.saved.set((digest, p.lists_version())),
                    Err(e) => eprintln!("Playlist: {e}"),
                }
            }
        }
        let mut cfg = self.cfg.borrow_mut();
        let p = self.p.borrow();
        cfg.mini_vis = p.mini_vis;
        cfg.hide_art = !self.now.media();
        cfg.hide_lyrics = !self.now.lyrics.get();
        cfg.comments_geometry = self.now.geometry.get();
        cfg.visual = self.visual.get();
        cfg.hide_logo = !p.logo;
        cfg.cue = None; // (older versions: a file and its position)
        cfg.place = p.queue.place().map(|row| {
            let pos = if !cfg.resume || p.queue.index().is_none() {
                0
            } else if let Some(waiting) = self.resume_at.get() {
                waiting
            } else if p.state() == State::Null {
                0
            } else {
                p.time().0 / 1_000_000
            };
            (row, pos)
        });
        cfg.repeat_one = p.queue.one;

        cfg.volume = p.vol;
        cfg.balance = p.balance;
        cfg.repeat = p.queue.repeat;
        cfg.remaining = p.remaining;
        cfg.shuffle = p.queue.shuffle;
        cfg.enabled = p.enabled;
        cfg.auto = p.auto;
        cfg.pre = p.gains[0];
        cfg.bands.copy_from_slice(&p.gains[1..]);
        cfg.service = p.service;
        let rolls = self.rolls.borrow();
        cfg.rolled = rolls.keys().copied().collect();
        cfg.sizes = self
            .views
            .iter()
            .enumerate()
            .map(|(i, v)| {
                (
                    v.width_request(),
                    rolls.get(&i).map_or(v.height_request(), |r| r.0),
                )
            })
            .collect();
        cfg.positions = self
            .windows
            .iter()
            .enumerate()
            .map(|(i, w)| {
                self.hidden_pos
                    .borrow()
                    .get(&i)
                    .copied()
                    .unwrap_or_else(|| w.position())
            })
            .collect();
        cfg.visible = self
            .group
            .visible
            .borrow()
            .clone()
            .unwrap_or_else(|| self.windows.iter().map(|w| w.is_visible()).collect());
        cfg.mini = self.mini.borrow().is_some();
        if let Some((visible, rolled)) = self.mini.borrow().as_ref() {
            cfg.visible = visible.clone();
            if !rolled {
                cfg.rolled.retain(|i| *i != 0);
            }
        }
        if let Ok(data) = serde_json::to_vec(&*cfg) {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            data.hash(&mut h);
            let digest = h.finish();
            let (before, version) = self.saved.get();
            if digest == before {
                return;
            }
            match soranix_core::storage::write_private_file(&config(), &data) {
                Ok(()) => self.saved.set((digest, version)),
                Err(e) => eprintln!("Settings: {e}"),
            }
        }
    }
    fn exit(self: &Rc<Self>) {
        self.desktop.api.stop_server();
        self.save();
        self.stop();
        gtk::main_quit()
    }
}
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none() && std::env::var_os("DISPLAY").is_some() {
        std::env::set_var("GDK_BACKEND", "x11,wayland");
    }
    let mut args: Vec<String> = std::env::args_os()
        .skip(1)
        .filter_map(|a| a.into_string().ok())
        .collect();
    let mut waits = false;
    args.retain(|a| match a.strip_prefix("--after=") {
        Some(pid) => {
            #[cfg(windows)]
            if let Ok(pid) = pid.parse() {
                win::wait_for(pid)
            }
            let _ = pid;
            false
        }
        None if a == "--tray" => {
            waits = true;
            false
        }
        None => true,
    });
    // Another copy may run in another folder.
    for a in &mut args {
        if let Some(path) = std::path::absolute(&*a).ok().filter(|p| p.is_file()) {
            if let Some(path) = path.to_str() {
                *a = path.into()
            }
        }
    }
    #[cfg(windows)]
    let inbox = {
        use sha2::Digest;
        let id = sha2::Sha256::digest(root().to_string_lossy().to_lowercase().as_bytes());
        let id: String = id[..8].iter().map(|b| format!("{b:02x}")).collect();
        match win::first_copy(&id, &args) {
            Some(inbox) => inbox,
            None => return Ok(()), // the copy that runs already does the rest
        }
    };
    gtk::init()?;
    gst::init()?;
    let mut cfg: Settings = std::fs::read(config())
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default();
    cfg.allowed.retain(|i| *i < NAMES.len());
    // Earlier versions kept cover addresses with the server login in them.
    for t in cfg.mixed_playlists.iter_mut().flat_map(|m| &mut m.tracks) {
        t.cover = cache::public_cover(t.service, &t.cover);
    }
    let art = skin::wear(&cfg.skin, !cfg.plain_frames).or_else(|_| skin(SKINS[0].1))?;
    let regions = skin::load_regions(&cfg.skin);
    let mut queue = Queue::default();
    queue.shuffle = cfg.shuffle;
    queue.repeat = cfg.repeat;
    queue.one = cfg.repeat_one;
    let kept: SavedQueue = std::fs::read(queue_file())
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default();
    let songs = |list: &[SavedTrack]| list.iter().filter_map(SavedTrack::to_track).collect();
    queue.replace(songs(&kept.tracks));
    let mut own = None;
    if !kept.apart.is_empty() {
        let apart = Queue::beside(&queue, songs(&kept.apart));
        own = Some(std::mem::replace(&mut queue, apart))
    }
    let mut resume_at = None;
    if let Some((row, ms)) = cfg.place {
        queue.select(row);
        resume_at = Some(ms).filter(|ms| cfg.resume && *ms > 0);
    }
    let list_version = own.as_ref().map_or(0, |q| q.version).max(queue.version);
    let mut gains = [0.; 11];
    gains[0] = cfg.pre;
    gains[1..].copy_from_slice(&cfg.bands);
    for v in &mut gains {
        *v = v.clamp(-12., 12.)
    }
    let controls = controls::Controls::default();
    let p = Player {
        message: controls.message.clone(),
        seek: None,
        mini_vis: cfg.mini_vis % 3,
        mono: false,
        scroll_start: std::time::Instant::now(),
        on_air: None,
        own,
        external: None,
        librespot_clock: None,
        logo: !cfg.hide_logo,
        classic: cfg.skin == "Soranix",
        art,
        look: 0,
        regions,
        a: audio::Audio::new(false)?,
        queue,
        attenuation: 1.,
        vol: cfg.volume.clamp(0., 1.),
        balance: cfg.balance.clamp(-1., 1.),
        eq_visible: false,
        list_visible: true,
        service: if cfg.service < NAMES.len() {
            cfg.service
        } else {
            0
        },
        remaining: cfg.remaining,
        shaded: false,
        enabled: cfg.enabled,
        auto: cfg.auto,
        gains,
        meter: Default::default(),
        spectrum: [0.; 36],
        kbps: 0,
        khz: 0,
    };
    p.apply();
    let bus = p.a.player.bus().ok_or("No playback bus")?;
    let css = gtk::CssProvider::new();
    gtk::StyleContext::add_provider_for_screen(
        &gtk::gdk::Screen::default().ok_or("No display")?,
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let mut windows = vec![];
    let mut views = vec![];
    let screen = workarea();
    let library_width = (screen.width() - 582).clamp(720, 1030);
    let playlist_height = ((screen.height() - 496).clamp(260, 408) / 2) * 2;
    for (title, w, h) in [
        ("Soranix", 550, 232),
        ("Soranix Up Next", 550, 232),
        ("Soranix Playlist", 550, playlist_height),
        ("Soranix Library", library_width, 470),
        ("Soranix Equalizer", 550, 232),
        ("Soranix Visualizer", 550, 308),
        ("Soranix Now Playing", 480, 500),
    ] {
        let win = gtk::Window::new(gtk::WindowType::Toplevel);
        win.set_title(title);
        if let Some(icon) = skin::decode(include_bytes!("../../assets/icons/icon-64.png"), 128) {
            win.set_icon(Some(&icon));
        }
        win.set_decorated(false);
        win.set_resizable(false);
        win.set_widget_name("native");
        win.set_skip_taskbar_hint(!windows.is_empty());
        let area = gtk::DrawingArea::new();
        area.set_size_request(w, h);
        windows.push(win);
        views.push(area);
    }
    let app = Rc::new(App {
        controls,
        corner: Default::default(),
        group: Default::default(),
        now: Default::default(),
        hidden_pos: Default::default(),
        mini_click: Cell::new(0),
        comments_feed: Default::default(),
        duck_check: Cell::new(false),
        mix: Default::default(),
        mix_waits: Default::default(),
        sign_in: Default::default(),
        jingle: Default::default(),
        blinks: Default::default(),
        live_from: Default::default(),
        fresh: Default::default(),
        air_at: Default::default(),
        counted: Default::default(),
        desktop: integration::Desktop::new(),
        mini: Default::default(),
        rpc: Arc::new(soranix_core::discord_rpc::DiscordRpcClient::new()),
        pulled: Default::default(),
        watch: Default::default(),
        shown: Default::default(),
        fm_retry: Default::default(),
        fm_busy: Default::default(),
        fm_start: Default::default(),
        fm_warned: Default::default(),
        fm: RefCell::new(vault::load(&social::fm_file()).unwrap_or(Value::Null)),
        fm_heard: Cell::new(0),
        fm_left: RefCell::new(social::fm_waiting()),
        fm_now: Cell::new(false),
        fm_sent: Cell::new(false),
        catalog: Default::default(),
        drag: Default::default(),
        rolls: Default::default(),
        panels: Default::default(),
        library_width,
        playlist_height,
        visual: Cell::new(cfg.visual % visual::NAMES.len()),
        fx: Default::default(),
        song: gtk::Label::new(Some("Now Playing")),
        artist: gtk::Label::new(None),
        timing: Default::default(),
        lyrics_text: gtk::Label::new(None),
        cover: gtk::DrawingArea::new(),
        services: Services::new(root(), cover_dir())?,
        cfg: RefCell::new(cfg),
        p: RefCell::new(p),
        css,
        windows,
        views,
        lib: library::Library::new(),
        playlist: Table::new(false),
        next: Table::new(false),
        media_serial: Cell::new(0),
        play_id: Cell::new(0),
        play_retry: Cell::new(0),
        failures: Cell::new(0),
        resume_at: Cell::new(resume_at),
        saved: Cell::new((0, list_version)),
        progress: RefCell::new(None),
    });
    for w in &app.windows {
        w.set_keep_above(app.cfg.borrow().on_top);
    }
    app.setup();
    app.theme();
    app.layout(true);
    if app.cfg.borrow().mini {
        app.mini_mode()
    }
    app.sync_now();
    app.refresh_queue();
    #[cfg(windows)]
    app.desktop.inbox.replace(Some(inbox));
    app.catalog.load_matches();
    app.connect_desktop();
    if waits {
        // Started with the computer: out of the way until it's called.
        if app.cfg.borrow().tray {
            app.background()
        } else {
            app.minimize_group()
        }
    }
    // A crash or a power cut costs at most this much.
    let weak = Rc::downgrade(&app);
    glib::timeout_add_local(Duration::from_secs(20), move || match weak.upgrade() {
        Some(a) => {
            a.save();
            a.fm_flush();
            glib::ControlFlow::Continue
        }
        None => glib::ControlFlow::Break,
    });
    let a = app.clone();
    let _watch = bus.add_watch_local(move |_, msg| {
        match msg.view() {
            gst::MessageView::Tag(tags) => {
                let list = tags.tags();
                if let Some(rate) = list
                    .get::<gst::tags::Bitrate>()
                    .map(|v| v.get())
                    .or_else(|| list.get::<gst::tags::NominalBitrate>().map(|v| v.get()))
                {
                    a.p.borrow_mut().kbps = rate / 1000;
                }
            }
            gst::MessageView::Eos(_) if a.station_again() => {}
            gst::MessageView::Eos(_) => a.advance(false, true),
            gst::MessageView::Error(err) => {
                eprintln!("GStreamer playback error: {}", err.error());
                if a.station_again() {
                    return glib::ControlFlow::Continue;
                }
                let retry_track = {
                    let p = a.p.borrow();
                    p.queue
                        .current()
                        .filter(|_| a.play_retry.get() < 2)
                        .and_then(|t| {
                            if t.service == YT {
                                Some((t.clone(), t.id.clone()))
                            } else if t.service == SP {
                                a.catalog.ytm_id(&t.id).map(|vid| (t.clone(), vid))
                            } else {
                                None
                            }
                        })
                };
                if let Some((mut track, vid)) = retry_track {
                    let attempt = a.play_retry.get() + 1;
                    a.play_retry.set(attempt);
                    let _ = a.p.borrow_mut().a.set(State::Null);
                    a.status("Retrying stream…");
                    let id = a.play_id.get();
                    let app = a.clone();
                    a.services.task(
                        async move { ytm::stream_fallback(&vid, attempt).await },
                        move |uri| {
                            if app.play_id.get() != id {
                                return;
                            }
                            if let Some(url) = uri {
                                track.uri = url;
                                app.start(track);
                            } else {
                                app.song_failed("Playback failed.");
                            }
                        },
                    );
                } else {
                    a.song_failed("Playback failed.")
                }
            }
            gst::MessageView::Element(_) => {
                if let Some(s) = msg.structure().filter(|s| s.name() == "spectrum") {
                    if let Ok(m) = s.get::<gst::List>("magnitude") {
                        let mut p = a.p.borrow_mut();
                        let mut db = [-100.; 256];
                        for (v, b) in db.iter_mut().zip(m.iter()) {
                            *v = b.get::<f32>().unwrap_or(-100.)
                        }
                        p.meter.update(&db);
                        for (i, v) in p.spectrum.iter_mut().enumerate() {
                            let max = db[i * 256 / 36..(i + 1) * 256 / 36]
                                .iter()
                                .copied()
                                .fold(-100., f32::max);
                            *v = (max / 60. + 1.).clamp(0., 1.);
                        }
                        if let Some(caps) =
                            // The song's own sound: the sound card may get another rate.
                            msg
                                .src()
                                .and_then(|s| s.downcast_ref::<gst::Element>())
                                .and_then(|s| s.static_pad("sink"))
                                .and_then(|pad| pad.current_caps())
                        {
                            if let Some(s) = caps.structure(0) {
                                if let Ok(rate) = s.get::<i32>("rate") {
                                    p.khz = (rate as u32 + 500) / 1000;
                                }
                                p.mono = s.get::<i32>("channels").ok() == Some(1);
                            }
                        }
                        drop(p);
                        a.draw_bars()
                    }
                }
            }
            _ => {}
        }
        glib::ControlFlow::Continue
    })?;
    let svc = app.p.borrow().service;
    app.service(svc);
    if !app.open_args(&args) && app.cfg.borrow().allowed.is_empty() {
        let a = app.clone();
        glib::idle_add_local_once(move || a.choose(true));
    }
    // The start-up sound, unless the program was opened with a song to play.
    if !app.cfg.borrow().startup_off && app.p.borrow().a.state == State::Null {
        app.play_jingle()
    }
    app.first_minutes(waits);
    gtk::main();
    app.services.clear_session_files();
    if app.desktop.restart.get() {
        let exe = std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .map_or_else(std::env::current_exe, Ok)?;
        std::process::Command::new(exe)
            .arg(format!("--after={}", std::process::id()))
            .spawn()?;
    }
    Ok(())
}
