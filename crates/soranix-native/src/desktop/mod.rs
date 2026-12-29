mod about;
mod artist;
mod artwork;
mod audio;
mod bars;
mod cache;
mod catalog;
mod choose;
mod classic;
mod comments;
mod controls;
mod crash;
mod cursors;
mod dock;
mod download;
mod drag;
mod equalizer;
mod extras;
mod font;
mod group;
mod guide;
mod import;
mod integration;
mod items;
mod jingle;
mod kept;
mod library;
mod limit;
mod librespot_player;
#[cfg(windows)]
mod soloist;
#[cfg(windows)]
mod soloist_login;
mod song_info;
mod songs;
#[cfg(windows)]
mod tap;
mod links;
mod lists;
mod make_list;
mod logo;
mod local;
mod lyrics;
mod media;
mod milk;
mod mixes;
mod modern;
mod now;
mod now_button;
mod osd;
mod outputs;
mod package;
mod popup;
mod queue;
mod reorder;
mod resize;
mod saved;
mod sc_login;
mod scope;
mod searchcmd;
mod services;
mod settings;
mod similar;
mod skin;
mod skin_browser;
mod social;
mod sp_browser;
mod spotify;
mod spotify_auth;
mod ui;
mod update;
mod vault;
mod visual;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod win;
mod ym_login;
mod ym_wave;
mod yt_login;
mod yt_thumbs;
mod ytm;
use catalog::{Flow, SP, YT};
use gstreamer::{self as gst, prelude::*, State};
use gtk::{glib, prelude::*};
use queue::{Queue, Track};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use services::{Services, COLORS, JF, NAMES, ORDER, SHORT_NAMES, YM};
use skin::SKINS;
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artists: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exact_video: bool,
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
            artists: t.artists.clone(),
            exact_video: t.exact_video,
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
            artists: self.artists.clone(),
            exact_video: self.exact_video,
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
    /// The active Library list. It can be empty after Clear playlist.
    #[serde(skip_serializing_if = "Option::is_none")]
    apart: Option<Vec<SavedTrack>>,
}

impl SavedQueue {
    fn from_queues(queue: &Queue, own: Option<&Queue>) -> Self {
        let kept = |q: &Queue| q.tracks.iter().map(SavedTrack::from_track).collect();
        Self {
            tracks: kept(own.unwrap_or(queue)),
            apart: own.map(|_| kept(queue)),
        }
    }

    fn restore(self, queue: &mut Queue) -> Option<Queue> {
        let songs = |list: &[SavedTrack]| list.iter().filter_map(SavedTrack::to_track).collect();
        queue.replace(songs(&self.tracks));
        let apart = Queue::beside(queue, songs(&self.apart?));
        Some(std::mem::replace(queue, apart))
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// Where the playlist was: the row and, with "resume" on, the position in milliseconds.
    place: Option<(usize, u64)>,
    playlist_up_next: bool,
    repeat_one: bool,
    /// The version whose news were shown.
    seen_version: String,
    /// "Not now" to a new version: which one, and when (Unix time in seconds).
    update_later: Option<(String, u64)>,
    comments_geometry: Option<(i32, i32, i32, i32)>,
    comments_theme: String,
    /// Leaves spam out of the comments.
    comments_filter: bool,
    milk: milk::Kept,
    /// Songs of YouTube Music and SoundCloud are kept once they were played.
    keep_songs: bool,
    mini_vis: u8,
    hide_art: bool,
    hide_lyrics: bool,
    /// Now Playing has the lyrics below the cover, or beside it. Not chosen: as the window is shaped.
    lyrics_below: Option<bool>,
    lyrics_theme: String,
    /// How a line comes in when it is sung.
    lyrics_motion: String,
    text_font: String,
    /// Lyrics are looked up in more places, and lined up with the version that plays.
    smart_lyrics: bool,
    covers: bool,
    /// Soranix's logo, the switch between the services, on skins too: off unless asked for.
    /// (`hide_logo` before, which was on by itself)
    skin_logo: bool,
    plain_frames: bool,
    language: usize,
    /// The group that was open in the Settings window.
    settings_group: usize,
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
    /// Soranix asks for the music service every time it starts.
    ask_service: bool,
    /// YouTube Music goes on with its own picks after the user's own songs.
    yt_goes_on: bool,
    overlay_lyrics: bool,
    overlay_comments: bool,
    duck: u8,
    #[serde(rename = "close_to_tray")]
    tray: bool,
    hotkeys: bool,
    visual: usize,
    visual_auto: bool,
    visual_skin: bool,
    allowed: Vec<usize>,
    base_eq: [f64; 11],
    base_on: Option<bool>,
    song_eq: std::collections::HashMap<String, equalizer::SongEq>,
    /// The equalizer of each kind of service (`equalizer::home`).
    service_eq: std::collections::BTreeMap<String, equalizer::SongEq>,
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
    #[cfg(windows)]
    spotify_setup: Option<soloist::SetupProgress>,
    spotify_refused_builtin: String,
    spotify_free: bool,
    /// Where downloads go, as MP3 or as they come, and whether a playlist file is made.
    download_folder: Option<PathBuf>,
    download_mp3: bool,
    download_m3u: bool,
    folders: Vec<PathBuf>,
    files: Vec<PathBuf>,
    /// Songs in `folders` that the user took out of My music.
    left_out: Vec<PathBuf>,
    /// The skin's own mouse cursors.
    skin_cursors: bool,
    /// Playlists that stand first in the side bar: the service and the id.
    pins: Vec<(usize, String)>,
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
    /// What modern skins wanted to be remembered, each by its name; the newest last.
    modern_kept: Vec<(String, std::collections::BTreeMap<String, Value>)>,
    /// The small window that some of them have.
    small_hidden: bool,
    small_place: Option<(i32, i32)>,
    sizes: Vec<(i32, i32)>,
    positions: Vec<(i32, i32)>,
    visible: Vec<bool>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            modern_kept: vec![],
            download_folder: None,
            download_mp3: false,
            download_m3u: true,
            small_hidden: false,
            small_place: None,
            place: None,
            playlist_up_next: false,
            repeat_one: false,
            seen_version: String::new(),
            update_later: None,
            // (macOS can ask each time a program looks at what was copied)
            link_copy: !cfg!(target_os = "macos"),
            spotify_links: false,
            sp_picks: Default::default(),
            covers: true,
            skin_logo: false,
            plain_frames: false,
            language: popup::system_language(),
            settings_group: 0,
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
            ask_service: false,
            yt_goes_on: true,
            comments_geometry: None,
            comments_theme: "Player".into(),
            comments_filter: true,
            milk: Default::default(),
            keep_songs: true,
            mini_vis: 0,
            hide_art: false,
            hide_lyrics: false,
            lyrics_below: None,
            lyrics_theme: "Default".into(),
            lyrics_motion: "Smooth".into(),
            text_font: "Classic".into(),
            smart_lyrics: false,
            overlay_lyrics: false,
            overlay_comments: false,
            duck: 0,
            tray: true,
            hotkeys: false,
            visual: 0,
            visual_auto: false,
            visual_skin: true,
            allowed: vec![],
            base_eq: [0.; 11],
            base_on: None,
            song_eq: Default::default(),
            service_eq: Default::default(),
            my_eq: Default::default(),
            mini: false,
            skin: "Soranix".into(),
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
            #[cfg(windows)]
            spotify_setup: None,
            spotify_refused_builtin: String::new(),
            spotify_free: true,
            folders: vec![],
            files: vec![],
            left_out: vec![],
            skin_cursors: false,
            pins: vec![],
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
/// Keeps a line about playback that went wrong, to find out why. Never what was playing.
fn diary(line: &str) {
    if cfg!(test) {
        return;
    }
    let path = root().join("playback.log");
    let now = glib::DateTime::now_local().and_then(|t| t.format("%F %T"));
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    let line = format!("{} {line}", now.unwrap_or_default());
    let mut lines: Vec<_> = kept.lines().rev().take(199).collect();
    lines.reverse();
    lines.push(&line);
    let _ = std::fs::write(path, lines.join("\n") + "\n");
}
/// Covers that were already fetched. Safe to delete at any time.
fn cover_dir() -> PathBuf {
    cache_place("covers")
}
fn cache_place(name: &str) -> PathBuf {
    match portable() {
        Some(dir) => dir.join(name),
        None => glib::user_cache_dir().join("soranix-native").join(name),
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
    /// The button and the slider that are held down right now.
    pressed: controls::Button,
    held: controls::Grab,
    mini_vis: u8,
    mono: bool,
    scroll_start: std::time::Instant,
    /// The song a radio station has on air, in place of the station.
    on_air: Option<Track>,
    logo: bool,
    /// The mouse is over the logo.
    lit: bool,
    external: Option<media::External>,
    librespot_clock: Option<Arc<std::sync::Mutex<librespot_player::LibrespotClock>>>,
    classic: bool,
    art: skin::Sheets,
    /// Changes with the skin.
    look: i32,
    /// The other title bar that some skins have (Alt+click on the title).
    egg: bool,
    /// The button that is held down in another window's bar.
    bar: Option<(usize, controls::Button)>,
    a: audio::Audio,
    /// What plays, and what the playlist window shows.
    queue: Queue,
    /// The user's own playlist, put aside while something from the library plays.
    own: Option<Queue>,
    vol: f64,
    attenuation: f64,
    balance: f32,
    /// The service that the library shows.
    service: usize,
    /// The service whose colour the player has: the song's (`Player::home`).
    color: usize,
    /// When a song was asked for that is not heard yet.
    starting: Option<std::time::Instant>,
    remaining: bool,
    shaded: bool,
    /// Mini mode: Soranix's own look is a slim bar then, not only a title.
    small: bool,
    eq_visible: bool,
    list_visible: bool,
    enabled: bool,
    auto: bool,
    gains: [f64; 11],
    /// Whose equalizer is set now (`equalizer::home`).
    eq_of: &'static str,
    meter: audio::MiniMeter,
    kbps: u32,
    khz: u32,
}
impl Player {
    /// The service the player's song comes from; without one, the service that the library shows.
    /// Only for Soranix's own look: other skins have colours of their own.
    fn home(&self) -> usize {
        if !self.classic {
            return self.service;
        }
        // (a song that never came doesn't keep its colour for good)
        let starts = self.starting.is_some_and(|t| t.elapsed().as_secs() < 20);
        let song = self.queue.current();
        song.filter(|_| starts || self.state() != State::Null)
            .map_or(self.service, |t| t.service)
    }
    #[cfg(test)]
    fn for_tests() -> Self {
        Self {
            message: Default::default(),
            seek: None,
            pressed: Default::default(),
            held: Default::default(),
            mini_vis: 0,
            mono: false,
            scroll_start: std::time::Instant::now(),
            on_air: None,
            own: None,
            external: None,
            librespot_clock: None,
            logo: false,
            lit: false,
            classic: true,
            art: skin::wear("Classic", true).unwrap(),
            look: 0,
            egg: false,
            bar: None,
            a: audio::Audio::new(false).unwrap(),
            queue: Default::default(),
            attenuation: 1.,
            vol: 1.,
            balance: 0.,
            eq_visible: false,
            list_visible: true,
            service: YT,
            color: YT,
            starting: None,
            remaining: false,
            shaded: false,
            small: false,
            enabled: false,
            eq_of: "",
            auto: false,
            gains: [0.; 11],
            meter: Default::default(),
            kbps: 0,
            khz: 0,
        }
    }
    /// The user's own playlist takes its place again. A song that plays goes on to its end.
    fn back_to_own(&mut self) {
        let Some(mut own) = self.own.take() else {
            return;
        };
        own.like(&self.queue);
        if let Some(now) = self.queue.current().filter(|_| self.state() != State::Null) {
            own.hold(now.clone());
        } else {
            own.settle();
        }
        self.queue = own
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
        let (pos, len) = match (self.state(), self.queue.current()) {
            // Stopped: the song is known already.
            (State::Null, Some(t)) => (0, t.dur.saturating_mul(1_000_000).max(1)),
            _ => self.time(),
        };
        match self.seek {
            Some(f) => ((len as f64 * f) as u64, len),
            None => (pos, len),
        }
    }
}
/// Where a song broke off, in milliseconds, when its end came more than ten seconds too soon.
/// `heard`: the last place and the length, in nanoseconds. `known`: the length the service told,
/// in milliseconds. When both are known, the shorter one counts.
fn ended_early(heard: (u64, u64), known: u64) -> Option<u64> {
    let (at, len) = (heard.0 / 1_000_000, heard.1 / 1_000_000);
    let len = match (len, known) {
        (0, known) => known,
        (len, 0) => len,
        (len, known) => len.min(known),
    };
    (at > 0 && len > 20_000 && at + 10_000 < len).then_some(at)
}

/// Whether an EOS arrived before a pending YouTube seek reached the end of the song.
fn seek_cut_short(to: u64, len: u64, known: u64, position: Option<u64>) -> bool {
    // An end near the requested time only counts if playback was also near the end.
    let at = position.map_or(to, |pos| pos.min(to)) / 1_000_000;
    let len = len / 1_000_000;
    let len = match (len, known) {
        (0, known) => known,
        (len, 0) => len,
        (len, known) => len.min(known),
    };
    len > 20_000 && at + 10_000 < len
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RecoveryPhase {
    Resolving,
    Preroll,
    Seeking,
}

#[derive(Clone, Copy)]
struct Recovery {
    to: u64,
    len: u64,
    phase: RecoveryPhase,
}

fn reached_seek(pos: Option<u64>, to: u64) -> bool {
    pos.is_some_and(|pos| pos.abs_diff(to) <= 250_000_000)
}
#[test]
fn an_end_in_the_middle_is_none() {
    let s = |at: u64, len: u64| (at * 1_000_000_000, len * 1_000_000_000);
    assert_eq!(ended_early(s(60, 200), 200_000), Some(60_000));
    assert_eq!(ended_early(s(60, 200), 0), Some(60_000));
    assert_eq!(ended_early(s(60, 0), 200_000), Some(60_000));
    assert_eq!(ended_early(s(60, 0), 0), None);
    // The usual end, and one a little early.
    assert_eq!(ended_early(s(200, 200), 200_000), None);
    assert_eq!(ended_early(s(191, 200), 200_000), None);
    // The service says that it is shorter than the file claims.
    assert_eq!(ended_early(s(60, 200), 61_000), None);
    // Jingles, and what never played.
    assert_eq!(ended_early(s(2, 15), 15_000), None);
    assert_eq!(ended_early((0, 0), 200_000), None);
}
#[test]
fn the_stopped_player_can_show_an_extreme_track_duration() {
    let mut player = Player::for_tests();
    player.queue.replace(vec![
        Track { dur: u64::MAX, ..Track::empty() },
        Track { dur: 1_000, ..Track::empty() },
    ]);
    assert_eq!(player.shown_time(), (0, u64::MAX));
    assert_eq!(player.queue.duration(), u64::MAX);
}

#[test]
fn a_youtube_seek_cut_short_by_eos_still_recovers() {
    let ns = |secs: u64| secs * 1_000_000_000;
    assert!(seek_cut_short(0, ns(200), 200_000, None));
    assert!(seek_cut_short(ns(60), ns(200), 200_000, None));
    assert!(seek_cut_short(ns(60), 0, 200_000, None));
    assert!(!seek_cut_short(ns(195), ns(200), 200_000, None));
    assert!(!seek_cut_short(ns(195), ns(200), 200_000, Some(ns(200))));
    assert!(!seek_cut_short(ns(5), ns(15), 15_000, Some(ns(1))));
    assert!(!seek_cut_short(ns(60), 0, 0, None));
    assert!(seek_cut_short(ns(195), ns(200), 200_000, Some(ns(60))));
}
struct App {
    crash_session: Option<Rc<crash::Session>>,
    exiting: Cell<bool>,
    controls: controls::Controls,
    corner: osd::Corner,
    group: group::WindowGroup,
    now: now::Now,
    modern: modern::Modern,
    /// Requested `(x, y)` of window 0 when using the default layout, so if the WM shifts it away
    /// from a panel/bar (e.g. under XWayland), the sibling windows shift together without overlapping.
    default_origin: Cell<Option<(i32, i32)>>,
    hidden_pos: RefCell<std::collections::HashMap<usize, (i32, i32)>>,
    /// When the small visualizer was clicked.
    /// When a click changed the small visualizer, and what it was before.
    mini_click: Cell<Option<(std::time::Instant, u8)>>,
    comments_feed: RefCell<Vec<String>>,
    milk: milk::Milk,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    duck_check: Cell<bool>,
    /// Similar music after a searched song, and that the player waits for more of it.
    mix: RefCell<Option<similar::Mix>>,
    thumbs: yt_thumbs::Thumbs,
    cursors: cursors::Cursors,
    mix_waits: Cell<bool>,
    /// Whether the current queue is playing Yandex Music's My Wave.
    ym_wave_playing: Cell<bool>,
    ym_wave_refill: ym_wave::Refill,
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
    /// Where the player was when mini mode began, and the windows that stuck to it.
    mini_from: RefCell<((i32, i32), Vec<usize>)>,
    rpc: Arc<soranix_core::discord_rpc::DiscordRpcClient>,
    pulled: RefCell<Option<drag::Drag>>,
    pulled_label: drag::Label,
    moves: reorder::Moves,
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
    logo: logo::Logo,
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
    /// When the visualizer last got sound, and whether its pictures are running.
    visual_fed: Cell<Option<std::time::Instant>>,
    /// The small visualizer in the player moves.
    mini_runs: Cell<bool>,
    now_bars: now_button::NowButton,
    visual_runs: Cell<bool>,
    p: RefCell<Player>,
    cfg: RefCell<Settings>,
    services: Arc<Services>,
    windows: Vec<gtk::Window>,
    views: Vec<gtk::DrawingArea>,
    css: gtk::CssProvider,
    lib: library::Library,
    playlist: Table,
    playlist_view: gtk::Stack,
    up_next: std::cell::OnceCell<lists::Upcoming>,
    media_serial: Cell<u64>,
    media_asked: Cell<Option<media::Asked>>,
    limit_says: RefCell<Option<String>>,
    limit_saved: Cell<bool>,
    play_id: Cell<u64>,
    play_retry: Cell<u8>,
    yt_recovery: Cell<Option<Recovery>>,
    yt_seek: Cell<Option<(u64, u64, std::time::Instant)>>,
    yt_resolve: RefCell<Option<tokio::task::AbortHandle>>,
    /// The last place of the song that was heard, and the song's length, in nanoseconds.
    heard: Cell<(u64, u64)>,
    /// What plays is a song that was kept.
    from_disk: Cell<bool>,
    /// Songs in a row that would not play: after a few the player stops instead of running
    /// through the whole list.
    failures: Cell<u32>,
    /// Where the next song has to start, in milliseconds.
    resume_at: Cell<Option<u64>>,
    saved: RefCell<saved::Writer>,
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
    }
    /// A status that also shows on the player itself: the answer to one of its buttons.
    fn say(&self, text: &str, ms: u64) {
        self.status(text);
        self.flash(text, ms)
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
        self.playlist.fill(&p.queue.tracks);
        let now = p.queue.index();
        self.playlist.set_current(now);
        if let Some(i) = now.filter(|_| follow && now != before) {
            self.playlist.select(i)
        }
        self.refresh_up_next(&p.queue);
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
    /// Play a list from the library (or a link, a mix...). The playlist window shows it, and
    /// the user's own playlist waits for "Back to my playlist".
    fn play_apart(self: &Rc<Self>, tracks: Vec<Track>, index: Option<usize>) {
        if tracks.is_empty() {
            return;
        }
        {
            let mut p = self.p.borrow_mut();
            let next = Queue::beside(&p.queue, vec![]);
            let was = std::mem::replace(&mut p.queue, next);
            if p.own.is_none() {
                let own = p.own.insert(was);
                // Keep the next slot while the Library list can still play over it.
                if own.place().is_none() {
                    own.settle();
                }
            }
        }
        self.play_list(tracks, index)
    }
    /// Play these songs as the new playlist.
    fn replace(self: &Rc<Self>, tracks: Vec<Track>, index: Option<usize>) {
        if tracks.is_empty() {
            return;
        }
        self.p.borrow_mut().own = None;
        self.play_list(tracks, index)
    }
    pub(super) fn back_to_playlist(self: &Rc<Self>) {
        self.mix.take();
        self.mix_waits.set(false);
        self.ym_wave_playing.set(false);
        self.ym_wave_refill.clear();
        self.p.borrow_mut().back_to_own();
        self.playlist.tree.selection().unselect_all();
        self.refresh_queue();
        self.prepare_next()
    }
    fn play_list(self: &Rc<Self>, tracks: Vec<Track>, index: Option<usize>) {
        let mut p = self.p.borrow_mut();
        self.mix.take();
        self.ym_wave_playing.set(false);
        self.ym_wave_refill.clear();
        self.failures.set(0);
        self.resume_at.set(None);
        p.queue.replace(tracks);
        if let Some(i) = index {
            p.queue.select(i)
        }
        drop(p);
        // (what was picked in the list before says nothing about this one)
        self.playlist.tree.selection().unselect_all();
        self.play();
        self.learn_files()
    }
    fn advance(self: &Rc<Self>, back: bool, automatic: bool) {
        // Where the song from last time was left says nothing about the next one.
        self.resume_at.set(None);
        if automatic && self.sleep_now() {
            self.catalog.sp_flow.take();
            self.p.borrow_mut().queue.advance(false, true);
            self.stop();
            self.refresh_queue();
            self.flash("SLEEP TIMER: GOOD NIGHT", 4000);
            return;
        }
        if !back {
            self.ym_wave_left(automatic);
        }
        if !back && !automatic {
            self.mix_skipped()
        }
        let more = self.p.borrow_mut().queue.advance(back, automatic);
        if more {
            self.play()
        } else {
            self.catalog.sp_flow.take();
            self.stop();
            if automatic && self.mix.borrow().is_some() {
                self.mix_waits.set(true);
                self.mix_more()
            }
        }
    }
    /// The player gets the colour of the service its song comes from. A moment later, so that
    /// nothing flickers between two songs.
    fn recolor(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            let Some(a) = weak.upgrade() else { return };
            let stale = {
                let p = a.p.borrow();
                p.home() != p.color
            };
            if stale {
                a.theme()
            }
        });
    }
    fn stop(self: &Rc<Self>) {
        self.yt_recovery.take();
        self.yt_seek.take();
        if let Some(job) = self.yt_resolve.take() {
            job.abort();
        }
        let flow = self.catalog.sp_flow.get();
        if flow != Flow::Song {
            self.stop_librespot();
        }
        self.now.stop_video();
        self.now.movie.take();
        self.fm_now.set(false);
        self.fm_sent.set(false);
        self.fm_heard.set(0);
        self.mix_waits.set(false);
        self.air_at.take();
        self.counted.set(0);
        self.live_from.set(None);
        self.heard.set((0, 0));
        self.play_id.set(self.play_id.get() + 1);
        self.catalog.clear_connect_device();
        let mut p = self.p.borrow_mut();
        p.external = None;
        p.on_air = None;
        p.librespot_clock = None;
        if flow == Flow::None || !p.a.is_live() {
            let _ = p.a.set(State::Null);
        }
        p.a.forget_sound();
        p.scroll_start = std::time::Instant::now();
        p.starting = None;
        p.mono = false;
        p.kbps = 0;
        p.khz = 0;
        drop(p);
        self.discord_update();
        self.update_title();
        if let Some(timer) = self.progress.borrow_mut().take() {
            timer.remove()
        }
        self.redraw();
        self.recolor();
        self.forget_goal();
        self.run_lyrics();
        self.run_now_button()
    }
    /// Once a song really plays: go to where it was left, and forget earlier failures.
    fn settle(self: &Rc<Self>) {
        if self.yt_recovery.get().is_some() {
            return;
        }
        #[cfg(windows)]
        self.soloist_line_up();
        let (pos, len) = self.p.borrow().time();
        if self.youtube_active() {
            let (actual, duration, ready) = {
                let p = self.p.borrow();
                let (actual, duration) = p.a.confirmed_time();
                (actual, duration, self.yt_seek.get().is_none() || p.a.prerolled())
            };
            if let Some(actual) = actual.filter(|_| {
                ready && self.yt_seek.get().is_none_or(|(to, _, _)| reached_seek(actual, to))
            }) {
                self.yt_seek.take();
                if actual > 0 {
                    self.heard.set((actual, duration.unwrap_or(len)));
                }
            }
        } else if pos > 0 {
            self.heard.set((pos, len));
        }
        if pos > 1_000_000_000 && self.live_from.get().is_none() {
            self.live_from.set(Some(std::time::Instant::now()));
            self.failures.set(0)
        }
        // (Spotify's song has its length before it has begun)
        let waits = self.p.borrow().librespot_clock.as_ref().is_some_and(|c| {
            let c = c.lock().unwrap();
            c.active && !c.playing
        });
        if len <= 1 || waits {
            return;
        }
        if let Some(ms) = self.resume_at.take() {
            let at = ms as f64 * 1e6;
            if at < len as f64 {
                if self.play_retry.get() > 0 && !self.p.borrow().a.can_jump() {
                    // (nobody wants to hear the beginning again)
                    return self.advance(false, true);
                }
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
        let more = self.p.borrow().queue.goes_on();
        self.stop();
        let text = popup::tr(self.language(), why);
        // (after YouTube's check every other song would fail as well)
        if !more || n >= 5 || why == ytm::ROBOT {
            self.failures.set(0);
            self.status(&text);
            return;
        }
        self.p.borrow_mut().starting = Some(std::time::Instant::now());
        let next = popup::tr(self.language(), "Going on with the next song…");
        self.status(&format!("{text} {next}"));
        let id = self.play_id.get();
        let a = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            if a.play_id.get() == id {
                // (not `advance`: the user didn't skip it)
                a.resume_at.set(None);
                if a.p.borrow_mut().queue.skip_broken() {
                    a.play()
                } else {
                    a.failures.set(0);
                    a.p.borrow_mut().starting = None;
                    a.recolor();
                }
            }
        });
    }
    /// The kept file of this song is broken: from the network then, from the same place on.
    fn not_from_disk(self: &Rc<Self>, at: u64) -> bool {
        let now = self.p.borrow().queue.current().cloned();
        let Some(t) = now.filter(|t| t.service != 0) else {
            return false;
        };
        let _ = self.p.borrow_mut().a.set(State::Null);
        self.services.songs.forget(t.service, &t.id, t.exact_video);
        if at > 2000 && self.resume_at.get().is_none() {
            self.resume_at.set(Some(at))
        }
        self.play();
        true
    }
    /// The sound ended. When that was in the middle of the song, the connection was cut: it goes
    /// on from there. (A server that doesn't tell the size of a song gives a plain end then.)
    fn broke_off(self: &Rc<Self>) -> bool {
        if let Some(recovery) = self.yt_recovery.get() {
            if recovery.phase != RecoveryPhase::Resolving {
                self.recover_youtube(recovery.to, recovery.len);
            }
            return true;
        }
        if let Some((to, len, _)) = self.yt_seek.get() {
            let playback = {
                let p = self.p.borrow();
                (p.external.is_none() && p.librespot_clock.is_none() && !p.a.is_live())
                    .then(|| p.queue.current().filter(|t| t.service == YT && !t.live()).map(|t| t.dur))
                    .flatten()
                    .map(|known| (known, p.a.confirmed_time().0))
            };
            if let Some((known, position)) = playback {
                if seek_cut_short(to, len, known, position) {
                    self.recover_youtube(to, len);
                    return true;
                }
                return false;
            }
        }
        let (service, at, len) = {
            let p = self.p.borrow();
            if p.external.is_some() || p.librespot_clock.is_some() || p.a.is_live() {
                return false;
            }
            // (the length that a file on this computer tells is often wrong)
            let song = p.queue.current().filter(|t| t.service != 0 && !t.live());
            let time = if song.is_some_and(|t| t.service == YT) {
                let (pos, len) = p.a.confirmed_time();
                (pos.filter(|&pos| pos > 0).unwrap_or(self.heard.get().0), len.unwrap_or(self.heard.get().1))
            } else {
                self.heard.get()
            };
            let Some(at) = song.and_then(|t| ended_early(time, t.dur)) else {
                return false;
            };
            (song.map_or(0, |t| t.service), at, time.1)
        };
        if service == YT {
            let (to, len) = self.yt_seek.get().map_or((at * 1_000_000, len), |(to, len, _)| (to, len));
            self.recover_youtube(to, len);
            return true;
        }
        let again = if self.from_disk.take() {
            self.not_from_disk(at)
        } else {
            self.get_again(at)
        };
        let then = if again { "it goes on" } else { "the next one plays" };
        let len = self.heard.get().1 / 1_000_000_000;
        diary(&format!("a song of service {service} was over after {} of {len} s: {then}", at / 1000));
        again
    }
    fn youtube_active(&self) -> bool {
        let p = self.p.borrow();
        p.a.state != State::Null && p.queue.current().is_some_and(|t| t.service == YT)
    }
    fn seek_youtube(self: &Rc<Self>, f: f64) {
        let len = self.yt_recovery.get().map_or_else(
            || self.p.borrow().time().1,
            |r| r.len,
        );
        if len <= 1 {
            return;
        }
        let to = (len as f64 * f) as u64;
        if let Some(mut r) = self.yt_recovery.get() {
            r.to = to;
            if r.phase == RecoveryPhase::Seeking {
                r.phase = RecoveryPhase::Preroll;
            }
            self.yt_recovery.set(Some(r));
            self.p.borrow().a.show_jump(to, len);
            return;
        }
        let since = std::time::Instant::now();
        self.yt_seek.set(Some((to, len, since)));
        if !self.p.borrow().a.seek(f) {
            self.recover_youtube(to, len);
            return;
        }
        let (a, id) = (Rc::downgrade(self), self.play_id.get());
        glib::timeout_add_local(Duration::from_millis(200), move || {
            if let Some(a) = a.upgrade().filter(|a| a.play_id.get() == id
                && a.yt_seek.get().is_some_and(|(_, _, asked)| asked == since))
            {
                let arrived = {
                    let p = a.p.borrow();
                    p.a.prerolled() && reached_seek(p.a.confirmed_time().0, to)
                };
                if arrived {
                    a.yt_seek.take();
                    let actual = a.p.borrow().a.confirmed_time().0.unwrap_or(to);
                    a.heard.set((actual, len));
                } else if since.elapsed() >= Duration::from_secs(12) {
                    a.recover_youtube(to, len);
                } else {
                    return glib::ControlFlow::Continue;
                }
            }
            glib::ControlFlow::Break
        });
    }
    fn recover_youtube(self: &Rc<Self>, to: u64, len: u64) {
        if self.yt_recovery.get().is_some_and(|r| r.phase == RecoveryPhase::Resolving) {
            return;
        }
        let Some(track) = self.p.borrow().queue.current().cloned().filter(|t| t.service == YT) else {
            return;
        };
        let len = if len > 1 { len } else { track.dur.saturating_mul(1_000_000) };
        let attempt = self.play_retry.get() + 1;
        if attempt > 2 {
            self.song_failed("Playback failed.");
            return;
        }
        self.play_retry.set(attempt);
        self.yt_seek.take();
        self.now.cancel_swap();
        let video = self.now.movie.borrow().clone().unwrap_or_else(|| track.id.clone());
        if self.from_disk.take() {
            self.services.songs.forget(track.service, &track.id, track.exact_video);
        }
        self.yt_recovery.set(Some(Recovery { to, len, phase: RecoveryPhase::Resolving }));
        self.p.borrow_mut().a.wait_for_stream(to, len);
        self.status(&popup::tr(self.language(), "Retrying stream…"));
        let (a, id) = (Rc::downgrade(self), self.play_id.get());
        let job = self.services.rt.spawn(async move { ytm::stream_fallback(&video, attempt).await });
        self.yt_resolve.replace(Some(job.abort_handle()));
        glib::MainContext::default().spawn_local(async move {
            let Ok(uri) = job.await else { return };
            let Some(a) = a.upgrade().filter(|a| a.play_id.get() == id) else { return };
            a.yt_resolve.take();
            let Some(mut r) = a.yt_recovery.get() else {
                return;
            };
            r.phase = RecoveryPhase::Preroll;
            a.yt_recovery.set(Some(r));
            let loaded = uri.is_some_and(|uri| a.p.borrow_mut().a.load_at(uri.as_str(), r.to, r.len).is_ok());
            if !loaded {
                a.recover_youtube(r.to, r.len);
                return;
            }
            a.await_recovery(id, attempt);
        });
    }
    fn await_recovery(self: &Rc<Self>, id: u64, attempt: u8) {
        let a = Rc::downgrade(self);
        let since = std::time::Instant::now();
        glib::timeout_add_local(Duration::from_millis(40), move || {
            let Some(a) = a.upgrade().filter(|a| a.play_id.get() == id && a.play_retry.get() == attempt) else {
                return glib::ControlFlow::Break;
            };
            let Some(mut r) = a.yt_recovery.get() else {
                return glib::ControlFlow::Break;
            };
            if since.elapsed() >= Duration::from_secs(15) {
                a.recover_youtube(r.to, r.len);
                return glib::ControlFlow::Break;
            }
            if !a.p.borrow().a.prerolled() {
                return glib::ControlFlow::Continue;
            }
            if r.phase == RecoveryPhase::Preroll {
                if a.p.borrow().a.seek_replacement(r.to) {
                    r.phase = RecoveryPhase::Seeking;
                    a.yt_recovery.set(Some(r));
                    return glib::ControlFlow::Continue;
                }
            } else {
                let (pos, len) = a.p.borrow().a.confirmed_time();
                if !reached_seek(pos, r.to) {
                    return glib::ControlFlow::Continue;
                }
                let resumed = {
                    let mut p = a.p.borrow_mut();
                    let want = p.a.state;
                    p.a.set(want).is_ok()
                };
                if resumed {
                    a.yt_recovery.take();
                    a.heard.set((pos.unwrap_or(r.to), len.unwrap_or(r.len)));
                    a.update_timer();
                    return glib::ControlFlow::Break;
                }
            }
            a.recover_youtube(r.to, r.len);
            glib::ControlFlow::Break
        });
    }
    /// Gets the sound of this song anew and goes on at `at` (milliseconds). At most twice for a
    /// song; false when there is no use in it.
    fn get_again(self: &Rc<Self>, at: u64) -> bool {
        let attempt = self.play_retry.get() + 1;
        let found = {
            let p = self.p.borrow();
            // (one that never made a sound isn't there: asking again only takes time)
            let played = at > 2000 || p.a.player.current_state() >= State::Paused;
            p.queue.current().filter(|_| attempt <= 2).and_then(|t| match t.service {
                SP => self.catalog.ytm_id(&t.id).map(|vid| (t.clone(), Some(vid))),
                1 | 2 | 4 | 5 | JF | YM if played && !t.live() => Some((t.clone(), None)),
                _ => None,
            })
        };
        let Some((mut track, video)) = found else {
            return false;
        };
        self.play_retry.set(attempt);
        if at > 2000 && self.resume_at.get().is_none() {
            self.resume_at.set(Some(at))
        }
        let _ = self.p.borrow_mut().a.set(State::Null);
        self.status("Retrying stream…");
        let id = self.play_id.get();
        let (app, s) = (self.clone(), self.services.clone());
        self.services.task(
            async move {
                let uri = match video {
                    Some(video) => ytm::stream_fallback(&video, attempt).await,
                    None => s.resolve(&mut track).await.ok(),
                };
                (track, uri)
            },
            move |(mut track, uri)| {
                if app.play_id.get() != id {
                    return;
                }
                if let Some(url) = uri {
                    track.uri = url;
                    app.start(track);
                } else if app.now.movie.borrow().is_some() {
                    app.video_error()
                } else {
                    app.song_failed("Playback failed.");
                }
            },
        );
        true
    }
    fn update_timer(self: &Rc<Self>) {
        if let Some(timer) = self.progress.borrow_mut().take() {
            timer.remove()
        }
        self.discord_update();
        self.recolor();
        self.run_now_button();
        self.run_video();
        self.run_lyrics();
        if self.p.borrow().state() == State::Paused {
            self.blink()
        }
        if self.p.borrow().a.state == State::Playing {
            let weak = Rc::downgrade(self);
            let shown = Cell::new(u64::MAX);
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
                    app.comments_tick();
                    if app.lyrics_on_top() {
                        app.tick_lyrics();
                    }
                    if app.on_show(0) {
                        app.views[0].queue_draw()
                    }
                    // (all that goes on in the playlist is the time)
                    let second = app.p.borrow().time().0 / 1_000_000_000;
                    if second != shown.replace(second) && app.on_show(2) {
                        app.views[2].queue_draw()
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
        if !self.on_show(0) || self.p.borrow().state() != State::Paused || self.blinks.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(500), move || {
            let Some(a) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if a.on_show(0) {
                a.views[0].queue_draw();
            } else {
                a.blinks.set(false);
                return glib::ControlFlow::Break;
            }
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
        if self.yt_recovery.get().is_some() {
            p.a.state = next;
            drop(p);
            self.update_timer();
            return;
        }
        if p.a.play_state(next).is_err() {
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
        #[cfg(windows)]
        self.keep_flowing();
        self.stop();
        self.refresh_queue();
        let Some(t) = self.p.borrow().queue.current().cloned() else {
            self.song_comments(false);
            return;
        };
        self.p.borrow_mut().starting = Some(std::time::Instant::now());
        self.recolor();
        self.comments_feed.borrow_mut().clear();
        self.mix_step();
        self.sync_now();
        self.song_comments(false);
        // These servers send the song's tags and cover along with the stream.
        if !matches!(t.service, 1 | JF)
            && (self.windows[6].is_visible() || self.lyrics_on_top())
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
        self.resolve_playback(t);
    }
    fn resolve_playback(self: &Rc<Self>, t: Track) {
        let id = self.play_id.get();
        let app = self.clone();
        let s = self.services.clone();
        let video = t.service == YT && self.wants_video();
        let other_version = (t.service == YT && !t.exact_video).then(|| t.clone());
        let asked = t.id.clone();
        let kept = self.kept_song(&t);
        self.services.task(
            async move {
                if video && !t.exact_video {
                    if let Some((movie, url)) = ytm::movie_sound(&t).await {
                        return (t, Ok(url), Some(movie));
                    }
                }
                if let Some((t, file)) = kept {
                    return (t, Ok(file), None);
                }
                let mut t = t;
                let uri = s.resolve(&mut t).await;
                (t, uri, None)
            },
            move |(mut t, uri, movie)| {
                if app.play_id.get() != id {
                    return;
                }
                if let Some(original) = other_version.filter(|_| app.wants_video() != video) {
                    // The picture setting changed while the URI was being fetched. Choose it
                    // before the sink gets any audio from the earlier choice.
                    app.resolve_playback(original);
                    return;
                }
                let show_movie = movie.is_some() || t.exact_video;
                app.now.movie.replace(movie);
                if matches!(t.service, 1 | JF) || t.service == YT && t.id != asked {
                    if let Some(now) = app.p.borrow_mut().queue.current_mut() {
                        *now = t.clone();
                    }
                    app.refresh_queue();
                    if app.windows[6].is_visible() || app.lyrics_on_top() {
                        app.update_song(&t);
                    }
                }
                match uri {
                    Ok(url) => {
                        t.uri = url;
                        let yt = t.service == YT;
                        app.start(t);
                        if yt && show_movie {
                            app.right_version()
                        } else if yt && video {
                            app.flash("NO MUSIC VIDEO FOUND FOR THIS SONG", 2500);
                        }
                    }
                    Err(why) if why == services::EXPIRED => app.pandora_fresh(&t),
                    Err(why) => app.song_failed(&why),
                }
            },
        )
    }
    fn remember_eq(&self, p: &Player) {
        if !p.auto {
            // Without AUTO each service has its own.
            let of = p.queue.current().map_or(p.service, |t| t.service);
            self.cfg.borrow_mut().service_eq.insert(
                equalizer::home(of).0.into(),
                equalizer::SongEq::new(p.enabled, p.gains),
            );
            return;
        }
        if let Some(key) = p.queue.current().and_then(Track::key) {
            let own = equalizer::SongEq::new(p.enabled, p.gains);
            equalizer::remember(&mut self.cfg.borrow_mut().song_eq, key, own)
        }
    }
    /// Every service has its own equalizer. With AUTO on, a song gets the settings that were
    /// made for it.
    pub(super) fn recall_eq(&self, t: &Track) {
        let mut p = self.p.borrow_mut();
        let (home, name) = equalizer::home(t.service);
        let moved = std::mem::replace(&mut p.eq_of, home) != home;
        let known = self.cfg.borrow().service_eq.get(home).copied();
        if !p.auto {
            let Some((on, gains)) = known.map(|e| e.parts()) else {
                // The first time it begins with what is set, and goes its own way from there.
                self.cfg
                    .borrow_mut()
                    .service_eq
                    .insert(home.into(), equalizer::SongEq::new(p.enabled, p.gains));
                return;
            };
            let gains = gains.map(|v| v.clamp(-12., 12.));
            let on = on.unwrap_or(p.enabled);
            if on == p.enabled && gains == p.gains {
                return;
            }
            (p.enabled, p.gains) = (on, gains);
            p.apply();
            drop(p);
            if moved {
                self.flash(&format!("EQ: {name}"), 1500)
            }
            self.redraw();
            return;
        }
        let cfg = self.cfg.borrow();
        let own = t.key().and_then(|k| cfg.song_eq.get(&k).copied());
        let (on, gains) = own
            .or(known)
            .map_or((None, cfg.base_eq), |e| e.parts());
        p.enabled = on.or(cfg.base_on).unwrap_or(p.enabled);
        p.gains = gains.map(|v| v.clamp(-12., 12.));
        p.apply();
        drop((p, cfg));
        if own.is_some() {
            self.flash("EQ: THIS SONG'S SETTINGS", 1500)
        }
    }
    /// The sound of the Spotify app doesn't pass through Soranix: say so instead of nothing.
    pub(super) fn eq_note(&self) {
        if cfg!(windows) && self.p.borrow().external.is_some() {
            self.say(
                "The equalizer can't reach the Spotify app. Set it up in Settings > Sound and playback.",
                6000,
            )
        }
    }
    fn start(self: &Rc<Self>, t: Track) {
        self.recall_eq(&t);
        if let Some(sink) = self.desktop.sink.take() {
            let mut p = self.p.borrow_mut();
            let _ = p.a.set(State::Null);
            p.a.choose_sink(sink)
        }
        if self.p.borrow_mut().a.load(&t).is_err() {
            self.song_failed("Cannot start playback.");
            return;
        }
        self.pandora_refill(&t);
        self.ym_wave_refill(&t);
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
                .cloned()
        };
        if let Some(next) = next_yt.clone().filter(|_| self.wants_video()) {
            self.services.rt.spawn(async move {
                if let Some((id, _)) = ytm::movie_sound(&next).await {
                    ytm::video(&id).await;
                }
            });
        } else if let Some(next) = next_yt.filter(|n| self.kept_song(n).is_none()) {
            self.services.rt.spawn(ytm::prefetch(next));
        }
        self.prepare_next();
        self.keep_songs(&t);
        self.from_disk.set(t.service != 0 && t.uri.scheme() == "file");
        if let Some(path) = t.uri.to_file_path().ok().filter(|_| t.service == 0) {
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
    fn save(&self) {
        self.save_state(false);
    }

    fn save_state(&self, exiting: bool) {
        let mut saved = self.saved.borrow_mut();
        if !saved.collect(exiting) {
            return;
        }
        let list = {
            let p = self.p.borrow();
            let version = p.lists_version();
            (saved.list_version() != version)
                .then(|| (SavedQueue::from_queues(&p.queue, p.own.as_ref()), version))
        };
        saved.save(&self.services.rt, self.settings_to_save(), list, exiting);
    }

    fn settings_to_save(&self) -> Settings {
        let mut cfg = self.cfg.borrow_mut();
        let p = self.p.borrow();
        cfg.mini_vis = p.mini_vis;
        cfg.hide_art = !self.now.media();
        cfg.hide_lyrics = !self.now.lyrics.get();
        cfg.lyrics_below = self.now.below.get();
        cfg.comments_geometry = self.now.geometry.get();
        cfg.visual = self.visual.get();
        cfg.skin_logo = p.logo;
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
        if self.is_modern() {
            // (a modern skin's windows have sizes of their own; these are the player's)
            let base = self.modern.base.get();
            cfg.sizes[0] = (base, base * 116 / 275);
            cfg.sizes[4] = (550, 232)
        }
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
            // (the hidden windows that stick to the player come along)
            let (by, stuck) = self.mini_moved();
            for i in stuck {
                if let Some(at) = cfg.positions.get_mut(i) {
                    *at = (at.0 + by.0, at.1 + by.1)
                }
            }
        }
        cfg.clone()
    }
    fn exit(self: &Rc<Self>) {
        if self.exiting.replace(true) {
            return;
        }
        self.desktop.api.stop_server();
        self.save_state(true);
        self.stop();
        if let Some(session) = &self.crash_session {
            session.finish();
        }
        if gtk::main_level() > 0 {
            gtk::main_quit();
        }
    }
}
/// Names the copy of Soranix with these settings.
#[cfg(any(windows, target_os = "linux"))]
fn copy_id() -> String {
    use sha2::Digest;
    let id = sha2::Sha256::digest(root().to_string_lossy().to_lowercase().as_bytes());
    id[..8].iter().map(|b| format!("{b:02x}")).collect()
}
/// Calls `then` on the GTK thread when the system asks Soranix to end: SIGHUP (1) or SIGTERM (15).
/// (GLib's own function; the glib crate we use has no name for it.)
#[cfg(unix)]
fn when_told_to_end(then: impl Fn() + 'static) {
    use std::ffi::{c_int, c_uint, c_void};
    unsafe extern "C" {
        fn g_unix_signal_add(
            signal: c_int,
            call: unsafe extern "C" fn(*mut c_void) -> c_int,
            data: *mut c_void,
        ) -> c_uint;
    }
    unsafe extern "C" fn call(data: *mut c_void) -> c_int {
        // SAFETY: `data` is the box below, which is never freed.
        unsafe { (*data.cast::<Box<dyn Fn()>>())() };
        0 // (once: a second signal ends Soranix right away)
    }
    let then: *mut Box<dyn Fn()> = Box::into_raw(Box::new(Box::new(then)));
    for signal in [1, 15] {
        // SAFETY: GLib calls it from the main loop of the GTK thread, the one that is here now.
        unsafe { g_unix_signal_add(signal, call, then.cast()) };
    }
}
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(unix)]
    package::prepare();
    // An AppImage starts it as "AppRun". By this name the desktop knows whose icon to show.
    #[cfg(target_os = "linux")]
    glib::set_prgname(Some("soranix-native"));
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none() && std::env::var_os("DISPLAY").is_some() {
        std::env::set_var("GDK_BACKEND", "x11,wayland");
    }
    let mut args: Vec<String> = std::env::args_os()
        .skip(1)
        .filter_map(|a| a.into_string().ok())
        .collect();
    #[cfg(windows)]
    if let Some(id) = args.iter().find_map(|a| a.strip_prefix(win::FOR_COPY)) {
        // The browser opened a link for the copy that waits for it.
        if let Some(link) = args.iter().find(|a| a.starts_with(sc_login::LINKS)) {
            win::hand_over(id, link)
        }
        return Ok(());
    }
    #[cfg(windows)]
    if milk::run_apart(&args).is_some() {
        return Ok(());
    }
    #[cfg(windows)]
    if update::finish(&args) {
        return Ok(());
    }
    let checks = args.iter().any(|a| a == "--check-package");
    let (mut waits, mut bare) = (false, false);
    args.retain(|a| match a.strip_prefix("--after=") {
        Some(pid) => {
            #[cfg(windows)]
            if let Ok(pid) = pid.parse() {
                win::wait_for(pid)
            }
            #[cfg(target_os = "linux")]
            if let Ok(pid) = pid.parse() {
                linux::wait_for(pid)
            }
            let _ = pid;
            false
        }
        None if a == "--tray" => {
            waits = true;
            false
        }
        None if a == "--no-skin" => {
            bare = true;
            false
        }
        None => true,
    });
    // Another copy may run in another folder.
    for a in &mut args {
        if let Some(path) = std::path::absolute(&*a).ok().filter(|p| p.is_file() || p.is_dir()) {
            if let Some(path) = path.to_str() {
                *a = path.into()
            }
        }
    }
    #[cfg(windows)]
    let inbox = match win::first_copy(&copy_id(), &args) {
        Some(inbox) => inbox,
        None => return Ok(()), // the copy that runs already does the rest
    };
    #[cfg(target_os = "linux")]
    let linux_inbox = if checks {
        None
    } else {
        match linux::first_copy(&copy_id(), &args) {
            linux::CopyRole::Primary(inbox) => inbox,
            linux::CopyRole::HandedOff => return Ok(()), // the copy that runs already does the rest
        }
    };
    let crash_session = (!checks).then(|| crash::watch(&root())).flatten().map(Rc::new);
    // GTK takes a while to begin and asks for no text yet: Windows gets the fonts meanwhile.
    // (fontconfig, on the other systems, wants one thing at a time)
    if cfg!(windows) {
        std::thread::scope(|s| {
            s.spawn(|| font::install(&root()));
            gtk::init()
        })?
    } else {
        font::install(&root());
        gtk::init()?
    }
    // Keep WM_CLASS's class name identical to `StartupWMClass=soranix-native` on X11/XWayland
    // (otherwise GTK capitalizes it to `Soranix-native`, breaking panel/dock icon matching).
    #[cfg(target_os = "linux")]
    {
        extern "C" {
            fn gdk_set_program_class(program_class: *const std::ffi::c_char);
        }
        unsafe { gdk_set_program_class(c"soranix-native".as_ptr()) };
    }
    gst::init()?;
    #[cfg(unix)]
    package::trust();
    if checks {
        return package::check(args.iter().any(|a| a == "--offline"));
    }
    // The services get ready while the windows are made.
    let services = std::thread::spawn(|| Services::new(root(), cover_dir()).map_err(|e| e.to_string()));
    let (mut cfg, hurt) = saved::read::<Settings>(&config());
    if bare || skin_browser::fell(&root(), &cfg.skin) {
        // (a way out of a skin that can't be used)
        cfg.skin = "Soranix".into()
    }
    cfg.allowed.retain(|i| *i < NAMES.len());
    font::choose_text_font(&cfg.text_font);
    // Earlier versions kept cover addresses with the server login in them.
    for t in cfg.mixed_playlists.iter_mut().flat_map(|m| &mut m.tracks) {
        t.cover = cache::public_cover(t.service, &t.cover);
    }
    let art = skin::wear(&cfg.skin, !cfg.plain_frames).or_else(|_| skin::wear("Classic", true))?;
    let mut queue = Queue::default();
    queue.shuffle = cfg.shuffle;
    queue.repeat = cfg.repeat;
    queue.one = cfg.repeat_one;
    let (kept, list_hurt) = saved::read::<SavedQueue>(&queue_file());
    let own = kept.restore(&mut queue);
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
        pressed: Default::default(),
        held: Default::default(),
        mini_vis: cfg.mini_vis % 3,
        mono: false,
        scroll_start: std::time::Instant::now(),
        on_air: None,
        own,
        external: None,
        librespot_clock: None,
        logo: cfg.skin_logo,
        lit: false,
        classic: cfg.skin == "Soranix",
        art,
        look: 0,
        egg: false,
        bar: None,
        a: audio::Audio::new(false)?,
        queue,
        attenuation: 1.,
        vol: cfg.volume.clamp(0., 1.),
        balance: cfg.balance.clamp(-1., 1.),
        eq_visible: false,
        list_visible: true,
        color: 0,
        starting: None,
        service: if cfg.service < NAMES.len() {
            cfg.service
        } else {
            0
        },
        remaining: cfg.remaining,
        shaded: false,
        small: false,
        enabled: cfg.enabled,
        eq_of: "",
        auto: cfg.auto,
        gains,
        meter: Default::default(),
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
    #[cfg(windows)]
    win::name_owners();
    let mut windows = vec![];
    let mut views = vec![];
    let screen = workarea();
    let library_width = (screen.width() - 582).clamp(720, 1030);
    let playlist_height = ((screen.height() - 496).clamp(260, 408) / 2) * 2;
    for (title, w, h) in [
        ("Soranix", 550, 232),
        // (nothing since the playlist shows what comes next: its place keeps the numbers of
        // the others, also in the settings people have)
        ("Soranix", 550, 232),
        ("Soranix Playlist", 550, playlist_height),
        ("Soranix Library", library_width, 470),
        ("Soranix Equalizer", 550, 232),
        ("Soranix Visualizer", 550, 308),
        ("Soranix Now Playing", 480, 500),
    ] {
        let win = gtk::Window::new(gtk::WindowType::Toplevel);
        win.set_title(title);
        if let Some(icon) = skin::icon() {
            win.set_icon(Some(&icon));
        }
        win.set_decorated(false);
        win.set_resizable(false);
        win.set_widget_name("native");
        if windows.len() == 3 {
            // The library has the colour of what it shows, whatever plays.
            win.style_context().add_class("library")
        }
        win.set_skip_taskbar_hint(!windows.is_empty());
        let area = gtk::DrawingArea::new();
        area.set_size_request(w, h);
        windows.push(win);
        views.push(area);
    }
    yt_login::restore();
    ym_login::restore();
    let app = Rc::new(App {
        crash_session: crash_session.clone(),
        exiting: Cell::new(false),
        controls,
        corner: Default::default(),
        group: Default::default(),
        now: Default::default(),
        modern: Default::default(),
        default_origin: Cell::new(None),
        hidden_pos: Default::default(),
        mini_click: Cell::new(None),
        comments_feed: Default::default(),
        milk: Default::default(),
        duck_check: Cell::new(false),
        thumbs: Default::default(),
        cursors: Default::default(),
        mix: Default::default(),
        mix_waits: Default::default(),
        ym_wave_playing: Cell::new(false),
        ym_wave_refill: Default::default(),
        sign_in: Default::default(),
        jingle: Default::default(),
        blinks: Default::default(),
        live_from: Default::default(),
        fresh: Default::default(),
        air_at: Default::default(),
        counted: Default::default(),
        desktop: integration::Desktop::new(),
        mini: Default::default(),
        mini_from: Default::default(),
        rpc: Arc::new(soranix_core::discord_rpc::DiscordRpcClient::new()),
        pulled: Default::default(),
        pulled_label: Default::default(),
        moves: Default::default(),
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
        logo: Default::default(),
        rolls: Default::default(),
        panels: Default::default(),
        library_width,
        playlist_height,
        visual: Cell::new(cfg.visual % visual::NAMES.len()),
        fx: Default::default(),
        visual_fed: Default::default(),
        mini_runs: Default::default(),
        now_bars: Default::default(),
        visual_runs: Default::default(),
        song: gtk::Label::new(Some("Now Playing")),
        artist: gtk::Label::new(None),
        timing: Default::default(),
        lyrics_text: gtk::Label::new(None),
        cover: gtk::DrawingArea::new(),
        services: services.join().map_err(|_| "The services could not start")??,
        cfg: RefCell::new(cfg),
        p: RefCell::new(p),
        css,
        windows,
        views,
        lib: library::Library::new(),
        playlist: Table::new(false),
        playlist_view: gtk::Stack::new(),
        up_next: Default::default(),
        media_serial: Cell::new(0),
        media_asked: Cell::new(None),
        limit_says: RefCell::new(None),
        limit_saved: Cell::new(false),
        play_id: Cell::new(0),
        play_retry: Cell::new(0),
        yt_recovery: Cell::new(None),
        yt_seek: Cell::new(None),
        yt_resolve: Default::default(),
        heard: Default::default(),
        from_disk: Default::default(),
        failures: Cell::new(0),
        resume_at: Cell::new(resume_at),
        saved: RefCell::new(saved::Writer::new(list_version)),
        progress: RefCell::new(None),
    });
    bars::known(&app);
    for w in &app.windows {
        w.set_keep_above(app.cfg.borrow().on_top);
    }
    app.setup();
    app.theme();
    app.layout(true);
    app.wear_modern();
    if app.cfg.borrow().skin_cursors {
        app.wear_cursors()
    }
    skin_browser::stands();
    if app.cfg.borrow().mini {
        app.mini_mode()
    }
    app.sync_now();
    app.refresh_queue();
    #[cfg(windows)]
    app.desktop.inbox.replace(Some(inbox));
    #[cfg(target_os = "linux")]
    app.desktop.linux_inbox.replace(linux_inbox);
    app.catalog.load_matches();
    #[cfg(windows)]
    app.wake_soloist();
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
    app.watch_spotify_wait();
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
            gst::MessageView::Eos(_) if a.p.borrow().a.state == State::Null => {}
            gst::MessageView::Eos(_) if a.station_again() => {}
            gst::MessageView::Eos(_) if a.broke_off() => {}
            gst::MessageView::Eos(_) => a.advance(false, true),
            gst::MessageView::Error(err) => {
                if a.p.borrow().a.state == State::Null {
                    return glib::ControlFlow::Continue;
                }
                if a.station_again() {
                    return glib::ControlFlow::Continue;
                }
                if a.youtube_active() {
                    let (to, len) = if let Some(r) = a.yt_recovery.get() {
                        (r.to, r.len)
                    } else if let Some((to, len, _)) = a.yt_seek.get() {
                        (to, len)
                    } else {
                        let (pos, len) = a.p.borrow().a.confirmed_time();
                        let (last, last_len) = a.heard.get();
                        (pos.filter(|&pos| pos > 0).unwrap_or(last), len.unwrap_or(last_len))
                    };
                    a.recover_youtube(to, len);
                    return glib::ControlFlow::Continue;
                }
                eprintln!("GStreamer playback error: {}", err.error());
                let clock = a.p.borrow().time().0;
                // An error can make the pipeline drop its position before the bus reports it.
                let at = (if clock > 0 { clock } else { a.heard.get().0 }) / 1_000_000;
                if a.from_disk.take() && a.not_from_disk(at) {
                    return glib::ControlFlow::Continue;
                }
                if a.get_again(at) {
                } else if a.now.movie.borrow().is_some() {
                    a.video_error()
                } else {
                    a.song_failed("Playback failed.")
                }
            }
            gst::MessageView::Element(_) => {
                if let Some(s) = msg.structure().filter(|s| s.name() == "spectrum") {
                    if s.has_field("magnitude") {
                        let mut p = a.p.borrow_mut();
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
                        if p.kbps == 0 && p.external.is_none() {
                            p.kbps = p.a.rate_by_size(p.time().1)
                        }
                        drop(p);
                        a.visual_fed.set(Some(std::time::Instant::now()));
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
    app.after_update(&mut args);
    let (first, ask) = (app.cfg.borrow().allowed.is_empty(), app.cfg.borrow().ask_service);
    // (with only one service there is nothing to choose)
    if !app.open_args(&args) && (first || ask && app.cfg.borrow().allowed.len() > 1) {
        let a = app.clone();
        glib::idle_add_local_once(move || a.choose(first));
    }
    // The start-up sound, unless the program was opened with a song to play.
    if !app.cfg.borrow().startup_off && app.p.borrow().a.state == State::Null {
        app.play_jingle()
    }
    app.first_minutes(waits);
    if crash::take_notice(&root()) {
        let weak = Rc::downgrade(&app);
        glib::idle_add_local_once(move || {
            if let Some(app) = weak.upgrade() {
                app.crash_notice();
            }
        });
    }
    if let Some(text) = hurt.max(list_hurt).says() {
        // (after what the service has to say)
        let weak = Rc::downgrade(&app);
        glib::timeout_add_local_once(Duration::from_secs(2), move || {
            if let Some(a) = weak.upgrade() {
                a.say(&popup::tr(a.language(), text), 12_000)
            }
        });
    }
    #[cfg(unix)]
    {
        let weak = Rc::downgrade(&app);
        when_told_to_end(move || {
            if let Some(app) = weak.upgrade() {
                app.exit();
            }
        });
    }
    gtk::main();
    skin_browser::ended();
    app.services.clear_session_files();
    if let Some(session) = crash_session {
        session.finish();
    }
    update::hand_over();
    if app.desktop.restart.get() {
        let exe = std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .map_or_else(std::env::current_exe, Ok)?;
        let mut cmd = std::process::Command::new(exe);
        cmd.arg(format!("--after={}", std::process::id()));
        package::clean_env(&mut cmd);
        cmd.spawn()?;
    }
    Ok(())
}
