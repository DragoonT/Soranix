//! "About Soranix", the news of a version, and what is told by itself in the first minutes.
use super::*;

/// Who asked whether there is a new version.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    ByHand,
    AtStart,
    ByClock,
}
const VERSION: &str = env!("CARGO_PKG_VERSION");
const NEWS: &str = include_str!("../../assets/whats-new.txt");
const HISTORY: &str = include_str!("../../assets/version-history.txt");
const ABOUT: &str = "\
A classic-style desktop music player for Spotify, YouTube Music, SoundCloud, Yandex Music, \
Pandora, internet radio, TuneIn, your Plex, Navidrome or Jellyfin server and your own files.

THIS IS THE RUST VERSION, A BETA
There are two Soranix: this one, written new in Rust, and Soranix (Electron), the stable one. This one is \
smaller, but younger: expect bugs, and please report them on GitHub. Both can be installed next to each \
other. Each has its own settings, logins and updates.

UNOFFICIAL SOFTWARE
Soranix is an unofficial, fan-made project for personal use. It is not made, endorsed or supported \
by the services it plays. Their names are trademarks of their owners.

TIPS
• F1 opens the guide: every feature, with a search box
• Drag a window next to another to dock it; dragging the main player's title bar moves everything \
docked to it
• The logo button (bottom right) switches between the services
• Right-click songs and playlists for more options
• Click the time display to switch elapsed / remaining; click the visualizer to change its style
• Double-click the visualizer in the player to open or close MilkDrop
• Main menu > MilkDrop window: Space brings the next picture, a double click fills the screen, a \
right click shows the rest
• Main menu > Skin browser: Winamp skins, classic (.wsz) and modern (.wal), and Windows Media \
Player skins (.wmz)
• Menu > Settings resets window positions, sizes and column widths

GOOD TO KNOW
• Playing something from the library shows its songs in the playlist window; LIST OPTS > Back \
to my playlist brings yours back
• Your logins and settings are stored only on this computer
• Soranix asks GitHub at the start and every six hours whether there is a new version, and installs it \
when you say yes";
const CREDITS: &str = "\
SORANIX
mixooo: made Soranix, and brought its features to Rust
Alanquintana0 and HurryChocolate: started the app in Rust from scratch, together
vzpr: made Soranix faster, fixed its settings; the first Mac and Linux builds in Rust
jasonkemm: Soranix for Android, Pandora, TuneIn, Favorites and Recent, startup sound, skinned window frames, and many fixes
brandonpierce: Mac fixes, the Windows build on GitHub, FLAC and download fixes, skin colours
zubir2k: Plex, Radio, portable mode, Bahasa Melayu, Local API additions
seegerd89: Navidrome, Linux window fixes, skin colours in Now Playing
guiserrao85: Brazilian Portuguese, sorting your music, windows that snap while you resize them
ChrisNourse: Go to album, a resizable Up Next window, YouTube Music fixes
GhettoBarbieHoodRat: windows that keep their place, skin fixes
yeager: Swedish, and the translation system
csekri: Jellyfin
Breakerz: the Local API, and MCP for AI agents
Yodalus: Yandex Music, Russian
SDNick484: support for Linux distribution packages
ktxed: sharp sizes on Retina screens
nowimhere3: MilkDrop fullscreen across two screens

MUSIC
Spotify: librespot, or the matching song on YouTube Music without Premium
Radio stations: Radio Browser (radio-browser.info)

LYRICS
LRCLIB (lrclib.net)
With Smart lyrics also NetEase Cloud Music and Limusic (lyrics.limusic.app)

MILKDROP
Follows Butterchurn by Jordan Berg (github.com/jberg/butterchurn, MIT license), after MilkDrop by \
Ryan Geiss
Presets: Butterchurn's collection (MIT license), made by the people named in each preset

MORE
Similar music: Deezer (related artists)
Skins: classic Winamp (.wsz), modern Winamp (.wal) and Windows Media Player (.wmz) skins; many at \
the Winamp Skin Museum (skins.webamp.org)
Text fonts: Audiowide, Orbitron, Fredoka, Comic Neue, VT323, Exo 2, Righteous and Varela Round \
(SIL Open Font License)
Desktop app: Rust, GTK, Cairo and GStreamer

Soranix: github.com/mixooo/Soranix · MIT license
Based on: github.com/Alanquintana0/SonarixRust";
/// Keys and what they do; without keys it is a heading.
const KEYS: &[(&str, &str)] = &[
    ("", "Playing"),
    ("Space", "Play / pause"),
    (
        "Z  X  C  V  B",
        "Previous, play, pause, stop, next (the classic keys)",
    ),
    ("Ctrl+Right / Ctrl+Left", "Next / previous song"),
    ("Right / Left", "Seek 5 seconds forward / back"),
    ("Shift+Right / Shift+Left", "Seek 5 seconds while a list has focus"),
    ("Mouse wheel on the seek bar", "Seek 5 seconds forward / back"),
    (
        "Up / Down",
        "Volume up / down (or the mouse wheel over the player)",
    ),
    ("Ctrl+Up / Ctrl+Down", "Volume up / down"),
    ("Ctrl+Shift+Down", "Mute"),
    ("S or Ctrl+S", "Shuffle"),
    ("R or Ctrl+R", "Repeat"),
    ("Ctrl+T", "Time: elapsed / remaining"),
    ("L", "Eject: open your library"),
    (
        "Ctrl+V",
        "Play a copied music link or radio address",
    ),
    ("", "Windows and search"),
    ("Ctrl+K or Ctrl+L", "Search the music service"),
    ("Ctrl+F", "Search inside the open playlist or list"),
    ("Alt+Left / Alt+Right", "Library: back / forward"),
    ("Ctrl+N", "New playlist"),
    ("Ctrl+P", "Settings"),
    ("Ctrl+M", "Mini mode (and back to the full player)"),
    ("Ctrl+D", "Double size"),
    ("Alt+G", "Equalizer window"),
    ("Alt+S", "Skin browser"),
    ("F1", "The guide: every feature and how to use it"),
    ("Esc", "Close a menu or window"),
    (
        "Double-click a title bar",
        "Roll the window up into its title bar (shade) and back",
    ),
    ("", "Playlist window"),
    ("Enter", "Play the selected song"),
    ("Del", "Remove the selected songs"),
    ("Ctrl+A", "Select all"),
    (
        "",
        "Global hotkeys (Settings > Global hotkeys, also work in games)",
    ),
    ("Ctrl+Alt+Space", "Play / pause"),
    ("Ctrl+Alt+Right / Ctrl+Alt+Left", "Next / previous song"),
    ("Ctrl+Alt+Up / Ctrl+Alt+Down", "Volume up / down"),
    (
        "",
        "While you type in a box, keys go to the box (Ctrl+K / L / F just jump to search)",
    ),
];
pub(super) fn line(text: &str, heading: bool) -> gtk::Label {
    let l = gtk::Label::new(None);
    if heading {
        l.set_markup(&format!("<b>{}</b>", glib::markup_escape_text(text)));
        l.set_margin_top(8)
    } else {
        l.set_text(text)
    }
    l.set_xalign(0.);
    l.set_line_wrap(true);
    l.set_max_width_chars(60);
    l
}
/// A text whose lines in capitals are headings.
fn text_page(text: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 3);
    for l in text.lines().filter(|l| !l.is_empty()) {
        let heading = !l.chars().any(char::is_lowercase);
        b.pack_start(&line(l, heading), false, false, 0)
    }
    b
}
fn version_line() -> gtk::Label {
    let head = line(&format!("SORANIX (RUST) {VERSION} BETA"), true);
    head.set_margin(6);
    head
}
/// A text in a box of its own that scrolls.
fn boxed(page: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    page.set_margin(8);
    let view = ui::scroller();
    view.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    view.add(page);
    view
}
fn key_page(language: usize) -> gtk::Grid {
    let g = gtk::Grid::new();
    g.set_column_spacing(16);
    g.set_row_spacing(3);
    for (row, (keys, what)) in KEYS.iter().enumerate() {
        let row = row as i32;
        let what = popup::tr(language, what);
        if keys.is_empty() {
            g.attach(&line(&what, true), 0, row, 2, 1)
        } else {
            g.attach(&line(&popup::tr(language, keys), false), 0, row, 1, 1);
            g.attach(&line(&what, false), 1, row, 1, 1)
        }
    }
    g
}
impl App {
    /// The news of this version, in the same box as the texts of "About Soranix".
    pub(super) fn whats_new(self: &Rc<Self>) {
        const NAME: &str = "WHAT'S NEW IN SORANIX";
        if let Some(d) = lists::shown(NAME) {
            return d.present();
        }
        let w = lists::Rows::new(self, NAME, 560, 420);
        let area = w.d.content_area();
        area.pack_start(&version_line(), false, false, 0);
        area.pack_start(&boxed(&text_page(NEWS)), true, true, 0);
        self.last_buttons(&w);
        w.d.show_all()
    }
    /// The way to GitHub and out, under a text.
    fn last_buttons(&self, w: &lists::Rows) {
        w.button("SORANIX ON GITHUB", "github.com/mixooo/Soranix", || {
            catalog::open("https://github.com/mixooo/Soranix");
        });
        let d = w.d.clone();
        w.button("CLOSE", "Close   (Esc)", move || d.close());
        w.d.content_area().pack_start(&w.buttons, false, false, 0);
    }
    pub(super) fn about(self: &Rc<Self>) {
        const NAME: &str = "ABOUT SORANIX";
        if let Some(d) = lists::shown(NAME) {
            return d.present();
        }
        let w = lists::Rows::new(self, NAME, 560, 420);
        let pages = gtk::Stack::new();
        let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        tabs.set_margin(6);
        let history = HISTORY.lines()
            .map(|line| popup::tr(self.language(), line))
            .collect::<Vec<_>>()
            .join("\n");
        let all: [(&str, gtk::Widget); 5] = [
            ("SORANIX", text_page(ABOUT).upcast()),
            ("CREDITS", text_page(CREDITS).upcast()),
            ("KEYBOARD SHORTCUTS", key_page(self.language()).upcast()),
            ("WHAT'S NEW", text_page(NEWS).upcast()),
            ("Version history", text_page(&history).upcast()),
        ];
        for (name, page) in all {
            pages.add_named(&boxed(&page), name);
            let shown = pages.clone();
            let b = button(&popup::tr(self.language(), name), move || shown.set_visible_child_name(name));
            tabs.pack_start(&b, false, false, 0);
        }
        let area = w.d.content_area();
        area.pack_start(&version_line(), false, false, 0);
        area.pack_start(&tabs, false, false, 0);
        area.pack_start(&pages, true, true, 0);
        self.last_buttons(&w);
        w.d.show_all()
    }
    /// What a start brings by itself: the hint about the song from last time, once the news of a
    /// new version, and the question for a newer one.
    pub(super) fn first_minutes(self: &Rc<Self>, waits: bool) {
        let after = |seconds: f64, f: fn(&Rc<App>)| {
            let a = Rc::downgrade(self);
            glib::timeout_add_local_once(Duration::from_secs_f64(seconds), move || {
                if let Some(a) = a.upgrade() {
                    f(&a)
                }
            });
        };
        after(4., |a| {
            let idle = a.p.borrow().state() == State::Null;
            let song = a.p.borrow().queue.current().map(|t| t.title.clone());
            if let (true, Some(ms), Some(title)) = (idle, a.resume_at.get(), song) {
                let at = controls::clock(ms * 1_000_000);
                a.flash(&format!("PRESS PLAY TO PICK UP {title} AT {at}"), 6000)
            }
        });
        if !waits && self.cfg.borrow().seen_version != VERSION {
            let mut c = self.cfg.borrow_mut();
            // (somebody who starts it for the first time has no use for the news)
            let updated = !c.seen_version.is_empty() || !c.allowed.is_empty();
            c.seen_version = VERSION.into();
            drop(c);
            if updated {
                after(2.5, |a| a.whats_new())
            }
        }
        if !cfg!(debug_assertions) {
            after(8., |a| a.updates(Asked::AtStart));
            let a = Rc::downgrade(self);
            glib::timeout_add_local(Duration::from_secs(6 * 3600), move || match a.upgrade() {
                Some(a) => {
                    a.updates(Asked::ByClock);
                    glib::ControlFlow::Continue
                }
                None => glib::ControlFlow::Break,
            });
        }
    }
}
#[test]
fn headings_and_keys() {
    for text in [ABOUT, CREDITS] {
        let heads = text
            .lines()
            .filter(|l| !l.is_empty() && !l.chars().any(char::is_lowercase));
        assert!(heads.count() >= 3)
    }
    assert!(KEYS.iter().all(|(_, what)| !what.is_empty()));
    assert!(HISTORY.contains(env!("CARGO_PKG_VERSION")) && HISTORY.contains("1.0.350") && HISTORY.contains("1.0.349"));
}
