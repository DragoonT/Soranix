//! The MilkDrop window. It is made when it is opened first, and nothing runs while it is closed,
//! minimized, or while there is no music.
use super::{
    super::{bars, lyrics::window, popup, skin::Words, workarea, *},
    draw::{Ready, SOFTLY},
    list::{self, Past},
    more,
    run::Size,
    screen::{Picture, Screen},
};
use glib::{ControlFlow, Propagation};
use gtk::gdk::{self, keys::constants as key, EventMask, WindowState};
use std::{
    cell::OnceCell,
    sync::mpsc::{Receiver, TryRecvError},
    time::Instant,
};

#[cfg(windows)]
use super::{
    apart::{Apart, Says},
    straight::{ready_for_panes, unlayered},
};
#[cfg(not(windows))]
use here::*;
#[cfg(not(windows))]
mod here {
    //! Only Windows draws in a program apart.
    pub enum Says {
        Open,
        Unable(String),
        Came(u32, Result<(), String>),
        Done { slow: bool, changing: bool },
        Gone,
    }
    pub struct Apart {
        pub drawn: bool,
    }
    type Place = (i32, i32, i32, i32);
    impl Apart {
        pub fn start(_: isize) -> std::io::Result<Self> {
            Err(std::io::ErrorKind::Unsupported.into())
        }
        pub fn show(&mut self, _: &str) {}
        pub fn try_preset(&mut self, _: &str, _: Vec<u8>) {}
        pub fn says(&mut self) -> Option<Says> {
            None
        }
        pub fn free(&self) -> bool {
            true
        }
        pub fn next(&mut self, _: &[f32], _: u32, _: f64, _: Place) {}
        pub fn again(&self, _: Place) {}
        pub fn letters(&mut self, _: &str, _: Place, _: impl FnOnce() -> Option<gtk::cairo::ImageSurface>) {}
    }
    pub fn ready_for_panes(_: &gtk::gdk::Window) -> Option<isize> {
        None
    }
    pub fn unlayered<T>(job: impl FnOnce() -> T) -> T {
        job()
    }
}

const SIZE: (i32, i32) = (652, 428);
const LEAST: (i32, i32) = (200, 120);
/// A new preset comes after so many seconds of music.
const STAYS: f64 = 20.;
/// How long a name or an answer to a key stays over the picture.
const SAYS: Duration = Duration::from_secs(4);
/// Without music a new preset moves for so long, so that it can be seen.
const SHOWS: Duration = Duration::from_secs(4);
/// Screens with more pictures a second than 60 would only cost power.
const PACE: f64 = 1. / 75.;
const NO_OPENGL: &str = "MilkDrop needs OpenGL 3. This computer's graphics driver does not offer it.";

type Bounds = (i32, i32, i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    bounds: Bounds,
    panes: [Bounds; 2],
}

/// Combine two displays that share an edge. The panes are relative to the combined window.
fn span_bounds(a: Bounds, b: Bounds) -> Option<Span> {
    let (ax, ay, aw, ah) = a;
    let (bx, by, bw, bh) = b;
    if aw <= 0 || ah <= 0 || bw <= 0 || bh <= 0 {
        return None;
    }
    let (ar, ab, br, bb) = (ax + aw, ay + ah, bx + bw, by + bh);
    let side_by_side = (ar == bx || br == ax) && ay.max(by) < ab.min(bb);
    let stacked = (ab == by || bb == ay) && ax.max(bx) < ar.min(br);
    if !side_by_side && !stacked {
        return None;
    }
    let (x, y) = (ax.min(bx), ay.min(by));
    let (w, h) = (ar.max(br) - x, ab.max(bb) - y);
    Some(Span {
        bounds: (x, y, w, h),
        panes: [(ax - x, ay - y, aw, ah), (bx - x, by - y, bw, bh)],
    })
}

#[derive(Clone, Copy)]
struct DisplayPlace {
    bounds: Bounds,
    scale: i32,
}

impl DisplayPlace {
    fn of(monitor: &gdk::Monitor) -> Self {
        let r = monitor.geometry();
        Self { bounds: (r.x(), r.y(), r.width(), r.height()), scale: monitor.scale_factor() }
    }

    fn span(self, other: Self) -> Option<Span> {
        if self.scale != other.scale {
            return None;
        }
        span_bounds(self.bounds, other.bounds)
    }
}

fn display_pairs(places: &[DisplayPlace]) -> Vec<[usize; 2]> {
    let mut pairs = vec![];
    for (i, a) in places.iter().enumerate() {
        for (j, b) in places.iter().enumerate().skip(i + 1) {
            if a.span(*b).is_some() {
                pairs.push([i, j]);
            }
        }
    }
    pairs
}

fn span_display(w: &gtk::Window) -> Option<gdk::Display> {
    let display = w.display();
    (cfg!(windows) || display.type_().name() == "GdkX11Display").then_some(display)
}

fn monitors(display: &gdk::Display) -> impl Iterator<Item = gdk::Monitor> + '_ {
    (0..display.n_monitors()).filter_map(|i| display.monitor(i))
}

fn neighboring_span(display: &gdk::Display, window: &gdk::Window) -> Option<Span> {
    let here = display.monitor_at_window(window)?;
    let a = DisplayPlace::of(&here);
    monitors(display)
        .filter(|other| *other != here)
        .filter_map(|other| a.span(DisplayPlace::of(&other)))
        .max_by_key(|span| {
            let [(ax, ay, aw, ah), (bx, by, bw, bh)] = span.panes;
            // Prefer the display that shares the longest edge.
            (ax + aw).min(bx + bw) - ax.max(bx) + (ay + ah).min(by + bh) - ay.max(by)
        })
}

fn chosen_span(display: &gdk::Display, window: &gdk::Window, pair: &[gdk::Monitor; 2]) -> Option<Span> {
    let [a, b] = pair;
    // A display can be disconnected or moved while the menu is open.
    let connected: Vec<_> = monitors(display).collect();
    if !connected.contains(a) || !connected.contains(b) {
        return None;
    }
    let here = display.monitor_at_window(window);
    // Prefer the window's display for overlays when either pane could hold them.
    let (a, b) = if here.as_ref() == Some(b) || (here.as_ref() != Some(a) && b.is_primary()) {
        (b, a)
    } else {
        (a, b)
    };
    DisplayPlace::of(a).span(DisplayPlace::of(b))
}

/// What is kept in the settings.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(in super::super) struct Kept {
    place: Option<(i32, i32, i32, i32)>,
    /// A new preset comes by itself.
    auto: bool,
    favorites: Vec<String>,
    /// Only those come.
    only_favorites: bool,
    /// The line that is sung now stands over the picture.
    lyrics: bool,
    /// The comments on the song, too.
    pub(in super::super) comments: bool,
    /// What was shown last.
    last: String,
    /// The user's own presets.
    files: Vec<String>,
}
impl Default for Kept {
    fn default() -> Self {
        Self {
            place: None,
            auto: true,
            favorites: vec![],
            only_favorites: false,
            lyrics: false,
            comments: false,
            last: String::new(),
            files: vec![],
        }
    }
}
#[derive(Default)]
pub(in super::super) struct Milk {
    parts: OnceCell<Parts>,
    /// The program that draws, while the window is open.
    apart: RefCell<Option<Apart>>,
    /// That does not work on this computer: Soranix draws by itself.
    alone: Cell<bool>,
    /// How long the picture it draws now is seen, in seconds.
    passed: Cell<f64>,
    /// How often it ended by itself since the window was opened.
    falls: Cell<u8>,
    /// The way to the graphics card, or why there is none. Only without that program.
    screen: OnceCell<Result<Screen, String>>,
    picture: RefCell<Option<Picture>>,
    runs: Cell<bool>,
    /// When the last picture was made, on the window's clock.
    last: Cell<i64>,
    small: Cell<bool>,
    pub(in super::super) full: Cell<bool>,
    span: Cell<Option<(Span, Bounds)>>,
    /// It moves until then, with or without music.
    until: Cell<Option<Instant>>,
    /// A preset that is being read.
    coming: RefCell<Option<Coming>>,
    says: RefCell<Option<(String, Instant)>>,
    past: RefCell<Past>,
    /// Those that could not be read.
    bad: RefCell<Vec<String>>,
    /// This one stays: none comes by itself.
    held: Cell<bool>,
    /// For how many seconds of music it is there.
    there: Cell<f64>,
    /// Goes up with every move of the pointer.
    pointer: Cell<u32>,
}
struct Parts {
    window: gtk::Window,
    outer: gtk::Box,
    area: gtk::DrawingArea,
    /// The list at the side, which can be hidden.
    side: gtk::Box,
    search: gtk::Entry,
    list: gtk::TreeView,
    /// The list is being filled: nobody has picked anything.
    fills: Cell<bool>,
}
struct Coming {
    id: String,
    /// Nobody asked for it.
    by_itself: bool,
    /// Tried from "Get MilkDrop presets": never saved as last or kept in history.
    trying: bool,
    /// None: the program that draws reads it.
    made: Option<Receiver<Result<Ready, String>>>,
}

impl App {
    pub(in super::super) fn milk_window(&self) -> Option<&gtk::Window> {
        self.milk.parts.get().map(|p| &p.window)
    }
    pub(in super::super) fn milk_seen(&self) -> bool {
        self.milk_window().is_some_and(|w| w.is_visible())
    }
    /// Whether the visualizer or MilkDrop shows the line that is sung now.
    pub(in super::super) fn lyrics_on_top(&self) -> bool {
        let cfg = self.cfg.borrow();
        cfg.overlay_lyrics || cfg.milk.lyrics && self.milk_seen()
    }
    /// Gets the lyrics for this window, unless they are there for another one.
    fn milk_lyrics(self: &Rc<Self>) {
        let there = self.windows[6].is_visible() || self.cfg.borrow().overlay_lyrics;
        let track = self.p.borrow().queue.current().cloned();
        if let Some(t) = track.filter(|_| !there && self.cfg.borrow().milk.lyrics) {
            self.update_song(&t)
        }
    }
    /// Gets the comments for this window. (They are only asked for once for each song.)
    pub(in super::super) fn milk_comments(self: &Rc<Self>) {
        if self.cfg.borrow().milk.comments && self.milk_seen() {
            self.comments(true)
        }
    }
    /// Opens or closes it.
    pub(in super::super) fn milkdrop(self: &Rc<Self>) {
        let w = unlayered(|| self.milk_parts().window.clone());
        if w.is_visible() {
            return w.hide();
        }
        let screen = workarea();
        let middle = |from: i32, room: i32, size: i32| from + (room - size) / 2;
        let (x, y, width, height) = self.cfg.borrow().milk.place.unwrap_or((
            middle(screen.x(), screen.width(), SIZE.0),
            middle(screen.y(), screen.height(), SIZE.1),
            SIZE.0,
            SIZE.1,
        ));
        let screen = area_at(x, y, width, height);
        let (width, height) = (width.min(screen.width()), height.min(screen.height()));
        w.resize(width.max(1), height.max(1));
        w.move_(
            x.clamp(screen.x(), screen.x() + screen.width() - width),
            y.clamp(screen.y(), screen.y() + screen.height() - height),
        );
        self.milk_frame();
        unlayered(|| w.show());
        self.milk_begin();
        self.views[0].queue_draw() // (a skin's button for it is lit)
    }
    fn milk_parts(self: &Rc<Self>) -> &Parts {
        self.milk.parts.get_or_init(|| {
            let w = gtk::Window::new(gtk::WindowType::Toplevel);
            w.set_title("Soranix MilkDrop");
            bars::slim(&w, window::frame);
            w.set_keep_above(self.cfg.borrow().on_top);
            w.set_skip_taskbar_hint(true);
            if cfg!(windows) {
                w.set_transient_for(Some(&self.windows[0]));
            }
            let outer = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let area = gtk::DrawingArea::new();
            area.set_size_request(LEAST.0, LEAST.1);
            area.set_can_focus(true);
            area.add_events(EventMask::BUTTON_PRESS_MASK | EventMask::POINTER_MOTION_MASK);
            outer.pack_start(&area, true, true, 0);
            w.add(&outer);
            let (side, search, list) = self.milk_side();
            outer.pack_start(&side, false, false, 0);
            outer.show_all();
            side.hide();
            self.milk_events(&w, &area);
            Parts { window: w, outer, area, side, search, list, fills: Cell::new(false) }
        })
    }
    fn milk_events(self: &Rc<Self>, w: &gtk::Window, area: &gtk::DrawingArea) {
        let weak = Rc::downgrade(self);
        area.connect_draw(move |area, c| {
            if let Some(a) = weak.upgrade() {
                a.milk_paint(area, c)
            }
            Propagation::Stop
        });
        let weak = Rc::downgrade(self);
        area.connect_button_press_event(move |area, e| {
            let Some(a) = weak.upgrade() else { return Propagation::Proceed };
            area.grab_focus();
            match (e.button(), e.event_type()) {
                (3, gdk::EventType::ButtonPress) => a.milk_menu(),
                (1, gdk::EventType::DoubleButtonPress) => a.milk_full(!a.milk.full.get()),
                _ => return Propagation::Proceed,
            }
            Propagation::Stop
        });
        let weak = Rc::downgrade(self);
        area.connect_motion_notify_event(move |_, _| {
            if let Some(a) = weak.upgrade() {
                a.milk_pointer()
            }
            Propagation::Proceed
        });
        let weak = Rc::downgrade(self);
        w.connect_key_press_event(move |_, e| match weak.upgrade() {
            Some(a) if a.milk_key(e) => Propagation::Stop,
            _ => Propagation::Proceed,
        });
        area.drag_dest_set(
            gtk::DestDefaults::ALL,
            &[gtk::TargetEntry::new("text/uri-list", gtk::TargetFlags::OTHER_APP, 0)],
            gdk::DragAction::COPY,
        );
        let weak = Rc::downgrade(self);
        area.connect_drag_data_received(move |_, _, _, _, data, _, _| {
            let path = |uri: &glib::GString| url::Url::parse(uri).ok()?.to_file_path().ok();
            if let Some(a) = weak.upgrade() {
                a.milk_open(data.uris().iter().filter_map(path).collect())
            }
        });
        w.connect_delete_event(|w, _| {
            w.hide();
            Propagation::Stop
        });
        let weak = Rc::downgrade(self);
        w.connect_hide(move |_| {
            if let Some(a) = weak.upgrade() {
                a.milk_unspan();
                a.milk_end();
                a.views[0].queue_draw()
            }
        });
        let weak = Rc::downgrade(self);
        w.connect_window_state_event(move |_, e| {
            if let Some(a) = weak.upgrade() {
                let state = e.new_window_state();
                a.milk.small.set(state.contains(WindowState::ICONIFIED));
                a.milk.full.set(a.milk.span.get().is_some() || state.contains(WindowState::FULLSCREEN));
                a.milk_frame();
                a.milk_pointer();
                a.milk_run()
            }
            Propagation::Proceed
        });
        let weak = Rc::downgrade(self);
        w.display().connect_monitor_removed(move |_, _| {
            if let Some(a) = weak.upgrade() {
                a.milk_unspan();
            }
        });
        let weak = Rc::downgrade(self);
        w.connect_configure_event(move |w, _| {
            let Some(a) = weak.upgrade().filter(|a| !a.milk.full.get() && !a.milk.small.get()) else {
                return false;
            };
            let ((x, y), (width, height)) = (w.position(), w.size());
            if let Ok(mut cfg) = a.cfg.try_borrow_mut() {
                cfg.milk.place = Some((x, y, width, height))
            };
            false
        });
    }
    /// Room for the frame around it: the original's narrow one, a skin's, or none.
    pub(in super::super) fn milk_frame(&self) {
        let Some(parts) = self.milk.parts.get() else { return };
        let (side, top, bottom) = match (self.milk.full.get(), self.p.borrow().classic) {
            (true, _) => (0, 0, 0),
            (_, true) => (6, 22, 6),
            _ => (12, 30, 12),
        };
        parts.outer.set_margin_start(side);
        parts.outer.set_margin_end(side);
        parts.outer.set_margin_top(top);
        parts.outer.set_margin_bottom(bottom)
    }
    fn milk_full(&self, on: bool) {
        if self.milk.span.get().is_some() {
            self.milk_unspan();
            return;
        }
        if let Some(w) = self.milk_window() {
            unlayered(|| if on { w.fullscreen() } else { w.unfullscreen() })
        }
    }
    fn milk_span(self: &Rc<Self>, pair: Option<&[gdk::Monitor; 2]>) {
        let parts = self.milk_parts();
        let w = &parts.window;
        if self.milk.full.get() || !w.is_visible() {
            return;
        }
        let Some(display) = span_display(w) else { return };
        let Some(window) = w.window() else { return };
        let span = match pair {
            Some(pair) => chosen_span(&display, &window, pair),
            None => neighboring_span(&display, &window),
        };
        let Some(span) = span else { return };
        let ((x, y), (width, height)) = (w.position(), w.size());
        self.milk.span.set(Some((span, (x, y, width, height))));
        self.milk.full.set(true);
        self.milk_list(false);
        self.milk_frame();
        let panes = span.panes.map(|(x, y, w, h)| gtk::cairo::RectangleInt::new(x, y, w, h));
        let shape = gtk::cairo::Region::create_rectangles(&panes);
        let (x, y, width, height) = span.bounds;
        unlayered(|| {
            w.set_keep_above(true);
            w.move_(x, y);
            w.resize(width, height);
            window.shape_combine_region(Some(&shape), 0, 0);
        });
        self.milk_pointer();
    }
    fn milk_unspan(&self) {
        let Some((_, (x, y, width, height))) = self.milk.span.take() else { return };
        let Some(w) = self.milk_window() else { return };
        self.milk.full.set(false);
        self.milk_frame();
        let screen = area_at(x, y, width, height);
        let (width, height) = (width.min(screen.width()).max(1), height.min(screen.height()).max(1));
        let x = x.clamp(screen.x(), (screen.x() + screen.width() - width).max(screen.x()));
        let y = y.clamp(screen.y(), (screen.y() + screen.height() - height).max(screen.y()));
        unlayered(|| {
            if let Some(window) = w.window() {
                window.shape_combine_region(None, 0, 0);
                window.set_cursor(None);
            }
            w.set_keep_above(self.cfg.borrow().on_top);
            w.resize(width, height);
            w.move_(x, y);
        });
        self.cfg.borrow_mut().milk.place = Some((x, y, width, height));
    }
    /// On a full screen the pointer goes away when it rests.
    fn milk_pointer(self: &Rc<Self>) {
        let show = |a: &App, name: Option<&str>| {
            if let Some(w) = a.milk.parts.get().and_then(|p| p.area.window()) {
                let cursor = name.and_then(|n| gdk::Cursor::from_name(&w.display(), n));
                w.set_cursor(cursor.as_ref())
            }
        };
        let turn = self.milk.pointer.get().wrapping_add(1);
        self.milk.pointer.set(turn);
        show(self, None);
        if !self.milk.full.get() {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_secs(2), move || {
            if let Some(a) = weak.upgrade() {
                if a.milk.pointer.get() == turn && a.milk.full.get() {
                    show(&a, Some("none"))
                }
            }
        });
    }
    /// Whether it was a key of this window.
    fn milk_key(self: &Rc<Self>, e: &gdk::EventKey) -> bool {
        let held = gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::MOD1_MASK;
        if e.state().intersects(held) {
            return false;
        }
        let parts = self.milk_parts();
        if parts.search.has_focus() {
            // (its letters are for it)
            match e.keyval() {
                key::Escape => self.milk_list(false),
                key::Down => parts.list.grab_focus(),
                _ => return false,
            }
            return true;
        }
        match e.keyval() {
            key::Escape if self.milk.full.get() => self.milk_full(false),
            key::Escape if parts.side.is_visible() => self.milk_list(false),
            key::Delete if parts.list.has_focus() => self.milk_remove_selected(),
            key::space | key::n | key::N => self.milk_next(),
            key::BackSpace | key::p | key::P => self.milk_back(),
            key::r | key::R => self.milk_random(false),
            key::l | key::L => self.milk_hold(),
            key::f | key::F => self.milk_favorite(),
            _ => return false,
        }
        true
    }
    fn milk_menu(self: &Rc<Self>) {
        let m = popup::popup();
        let kept = self.cfg.borrow().milk.clone();
        self.item(&m, "Next preset   (Space)", |a| a.milk_next());
        self.item(&m, "Previous preset   (Backspace)", |a| a.milk_back());
        self.item(&m, "Random preset   (R)", |a| a.milk_random(false));
        popup::sep(&m);
        self.tick(&m, "A new preset every 20 seconds", kept.auto, |a| {
            let mut cfg = a.cfg.borrow_mut();
            cfg.milk.auto = !cfg.milk.auto;
            a.milk.there.set(0.)
        });
        self.tick(&m, "Keep this preset   (L)", self.milk.held.get(), |a| a.milk_hold());
        let now = self.milk.past.borrow().now().cloned();
        let loved = now.is_some_and(|n| kept.favorites.contains(&n));
        self.tick(&m, "Favorite   (F)", loved, |a| a.milk_favorite());
        self.tick(&m, "Only favorites", kept.only_favorites, |a| {
            let mut cfg = a.cfg.borrow_mut();
            cfg.milk.only_favorites = !cfg.milk.only_favorites
        });
        popup::sep(&m);
        let listed = self.milk_parts().side.is_visible();
        self.tick(&m, "List of presets", listed, move |a| a.milk_list(!listed));
        self.item(&m, "Get more presets...", |a| a.milk_more());
        self.item(&m, "Open a preset file...", |a| a.milk_pick_file());
        let now = self.milk.past.borrow().now().cloned();
        if let Some(name) = now.clone().filter(|n| !list::is_own(n) && more::file(n).is_some()) {
            self.item(&m, "Remove this preset", move |a| {
                a.milk_remove(&name);
            })
        }
        if let Some(own) = now.filter(|n| kept.files.contains(n)) {
            self.item(&m, "Take this file off the list", move |a| {
                a.milk_remove_file(&own);
            })
        }
        popup::sep(&m);
        self.tick(&m, "Lyrics on the picture", kept.lyrics, |a| {
            let on = !a.cfg.borrow().milk.lyrics;
            a.cfg.borrow_mut().milk.lyrics = on;
            a.milk_lyrics();
            a.milk_parts().area.queue_draw()
        });
        self.tick(&m, "Comments on the picture", kept.comments, |a| {
            let on = !a.cfg.borrow().milk.comments;
            a.cfg.borrow_mut().milk.comments = on;
            a.milk_comments();
            a.milk_parts().area.queue_draw()
        });
        let full = self.milk.full.get();
        self.tick(&m, "Full screen   (double click)", full, move |a| a.milk_full(!full));
        self.milk_span_menu(&m);
        self.item(&m, "Close", |a| a.milkdrop());
        self.translate_menu(&m);
        popup::show(m)
    }

    fn milk_span_menu(self: &Rc<Self>, m: &gtk::Menu) {
        if self.milk.span.get().is_some() {
            self.tick(m, "Full screen across two displays", true, |a| a.milk_unspan());
            return;
        }
        if self.milk.full.get() {
            return;
        }
        let w = &self.milk_parts().window;
        let Some(display) = span_display(w) else { return };
        let Some(window) = w.window() else { return };
        let nearby = neighboring_span(&display, &window).is_some();
        if nearby {
            self.tick(m, "Full screen across two displays", false, |a| a.milk_span(None));
        }
        let mut screens: Vec<_> = monitors(&display).collect();
        screens.sort_by_key(|m| {
            let r = m.geometry();
            (r.x(), r.y())
        });
        let places: Vec<_> = screens.iter().map(DisplayPlace::of).collect();
        let pairs = display_pairs(&places);
        if pairs.is_empty() || (nearby && pairs.len() == 1) {
            return;
        }
        let menu = popup::popup();
        let name = popup::tr(self.language(), "Display {number}");
        let label = |i: usize| {
            let number = name.replace("{number}", &(i + 1).to_string());
            match screens[i].model().filter(|model| !model.trim().is_empty()) {
                Some(model) => format!("{number} ({model})"),
                None => number,
            }
        };
        for [i, j] in pairs {
            let pair = [screens[i].clone(), screens[j].clone()];
            self.item(&menu, &format!("{} + {}", label(i), label(j)), move |a| a.milk_span(Some(&pair)));
        }
        popup::sub(m, "Choose two displays", menu);
    }

    // ---- which preset -------------------------------------------------------------------------

    fn milk_all(&self) -> Vec<String> {
        let mut all = list::all(&self.cfg.borrow().milk.files);
        let bad = self.milk.bad.borrow();
        all.retain(|id| !bad.contains(id));
        all
    }
    /// Those that come with the keys and by themselves.
    fn milk_pool(&self) -> Vec<String> {
        let all = self.milk_all();
        let cfg = self.cfg.borrow();
        let loved: Vec<String> = all.iter().filter(|id| cfg.milk.favorites.contains(id)).cloned().collect();
        if cfg.milk.only_favorites && !loved.is_empty() { loved } else { all }
    }
    fn milk_next(self: &Rc<Self>) {
        let id = self.milk.past.borrow_mut().next(&self.milk_pool());
        id.inspect(|id| self.milk_show(id, false));
    }
    fn milk_back(self: &Rc<Self>) {
        let id = self.milk.past.borrow_mut().back(&self.milk_all());
        id.inspect(|id| self.milk_show(id, false));
    }
    fn milk_random(self: &Rc<Self>, by_itself: bool) {
        let id = self.milk.past.borrow().random(&self.milk_pool(), &mut rand::thread_rng());
        id.inspect(|id| self.milk_show(id, by_itself));
    }
    /// It keeps the preset, until it is said again.
    fn milk_hold(self: &Rc<Self>) {
        let on = !self.milk.held.get();
        self.milk.held.set(on);
        self.milk.there.set(0.);
        self.milk_answer(if on { "This preset stays" } else { "The preset may change again" })
    }
    fn milk_favorite(self: &Rc<Self>) {
        let Some(id) = self.milk.past.borrow().now().cloned() else { return };
        let on = {
            let loved = &mut self.cfg.borrow_mut().milk.favorites;
            let at = loved.iter().position(|n| *n == id);
            match at {
                Some(at) => {
                    loved.remove(at);
                }
                None => loved.push(id),
            }
            at.is_none()
        };
        self.milk_answer(if on { "Added to your favorites" } else { "No longer a favorite" });
        self.milk_fill()
    }
    fn milk_answer(self: &Rc<Self>, text: &str) {
        self.milk_say(&popup::tr(self.language(), text))
    }
    /// This one is left out from now on, until Soranix starts again.
    fn milk_bad(self: &Rc<Self>, id: &str, why: &str) {
        self.milk.bad.borrow_mut().push(id.to_owned());
        self.milk.past.borrow_mut().forget(id);
        self.milk_answer(why);
        self.milk_fill()
    }
    /// One that was already kept, or built in: it is shown at once.
    pub(super) fn milk_put_on(self: &Rc<Self>, id: &str) {
        self.milk.bad.borrow_mut().retain(|b| b != id);
        if !self.milk_seen() {
            // (the window begins with the last one)
            self.cfg.borrow_mut().milk.last = id.to_owned();
            return self.milkdrop();
        }
        self.milk_fill();
        self.milk_show(id, false)
    }
    /// Refreshes MilkDrop's list after a preset is saved into the user's presets folder.
    pub(super) fn milk_kept(&self, saved_name: &str) {
        self.milk.bad.borrow_mut().retain(|b| b != saved_name);
        self.milk_fill()
    }
    /// Tries a preset from memory in MilkDrop without saving it or recording it in history.
    pub(super) fn milk_try(self: &Rc<Self>, name: &str, bytes: Vec<u8>) {
        if !self.milk_seen() {
            self.milkdrop();
        }
        let made = if let Some(apart) = &mut *self.milk.apart.borrow_mut() {
            apart.try_preset(name, bytes);
            None
        } else {
            let Some(now) = self.milk.picture.borrow().as_ref().map(Picture::moment) else {
                return;
            };
            let (to, made) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let made = if bytes.len() > more::MAX_PRESET_BYTES {
                    Err("preset is too big".into())
                } else {
                    more::parse_preset(&bytes).and_then(|p| Ready::new(p, now, rand::random()))
                };
                let _ = to.send(made);
            });
            Some(made)
        };
        self.milk.there.set(0.);
        self.milk.coming.replace(Some(Coming {
            id: name.to_owned(),
            by_itself: false,
            trying: true,
            made,
        }));
        self.milk.until.set(Some(Instant::now() + SHOWS));
        self.milk_run()
    }
    /// Removes an added preset from the presets folder and updates MilkDrop.
    pub(super) fn milk_remove(self: &Rc<Self>, name: &str) -> bool {
        let Some(stem) = more::remove(name) else {
            return false;
        };
        let was_playing = self.milk.past.borrow().now().is_some_and(|n| n == &stem);
        self.milk.past.borrow_mut().forget(&stem);
        self.milk.bad.borrow_mut().retain(|b| b != &stem);
        {
            let mut cfg = self.cfg.borrow_mut();
            cfg.milk.favorites.retain(|f| f != &stem);
            if cfg.milk.last == stem {
                cfg.milk.last.clear();
            }
        }
        self.milk_fill();
        if was_playing && self.milk_seen() {
            self.milk_random(false);
        }
        true
    }
    fn milk_remove_file(self: &Rc<Self>, own: &str) {
        let was_playing = self.milk.past.borrow().now().is_some_and(|n| n == own);
        self.milk.past.borrow_mut().forget(own);
        self.milk.bad.borrow_mut().retain(|b| b != own);
        {
            let mut cfg = self.cfg.borrow_mut();
            cfg.milk.files.retain(|f| f != own);
            cfg.milk.favorites.retain(|f| f != own);
            if cfg.milk.last == own {
                cfg.milk.last.clear();
            }
        }
        self.milk_fill();
        if was_playing && self.milk_seen() {
            self.milk_random(false);
        }
    }
    fn milk_remove_selected(self: &Rc<Self>) {
        let Some(parts) = self.milk.parts.get() else { return };
        let (paths, _) = parts.list.selection().selected_rows();
        let Some(row) = paths.first().and_then(|p| p.indices().first().copied()) else { return };
        let Some(id) = self.milk_found().get(row as usize).cloned() else { return };
        if !list::is_own(&id) && more::file(&id).is_some() {
            self.milk_remove(&id);
        } else if self.cfg.borrow().milk.files.contains(&id) {
            self.milk_remove_file(&id);
        }
    }
    fn milk_side_menu(self: &Rc<Self>, id: &str) {
        let added = !list::is_own(id) && more::file(id).is_some();
        let is_file = self.cfg.borrow().milk.files.contains(&id.to_owned());
        if !added && !is_file {
            return;
        }
        let m = popup::popup();
        let id = id.to_owned();
        if added {
            self.item(&m, "Remove this preset", move |a| {
                a.milk_remove(&id);
            });
        } else {
            self.item(&m, "Take this file off the list", move |a| {
                a.milk_remove_file(&id);
            });
        }
        self.translate_menu(&m);
        popup::show(m)
    }
    fn milk_pick_file(self: &Rc<Self>) {
        let title = popup::tr(self.language(), "Open a MilkDrop preset (.milk, .json)");
        if let Some(file) = extras::pick(&self.milk_parts().window, &title, None) {
            self.milk_open(vec![file])
        }
    }
    /// The user's own files: they stay in the list, and the first one is shown.
    fn milk_open(self: &Rc<Self>, files: Vec<PathBuf>) {
        let files = files.iter().map(|f| f.to_string_lossy().into_owned());
        let files: Vec<String> = files.filter(|f| list::can_be(f)).collect();
        let Some(first) = files.first().cloned() else {
            return self.milk_answer("Only .milk and .json presets can be opened here.");
        };
        // (it may have been put right since)
        self.milk.bad.borrow_mut().retain(|id| !files.contains(id));
        {
            let own = &mut self.cfg.borrow_mut().milk.files;
            for file in files {
                if !own.contains(&file) {
                    own.push(file)
                }
            }
        }
        self.milk_fill();
        self.milk_show(&first, false)
    }

    // ---- the list at the side -----------------------------------------------------------------

    fn milk_side(self: &Rc<Self>) -> (gtk::Box, gtk::Entry, gtk::TreeView) {
        let side = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let search = gtk::Entry::new();
        search.set_widget_name("lyr-box");
        search.set_width_chars(1);
        search.set_size_request(-1, 24);
        search.set_placeholder_text(Some(&popup::tr(self.language(), "Search presets...")));
        window::letters_as_drawn(&search, true);
        let list = gtk::TreeView::new();
        list.set_headers_visible(false);
        list.set_enable_search(false);
        list.set_activate_on_single_click(true);
        list.set_widget_name("skin-list");
        let (column, cell) = (gtk::TreeViewColumn::new(), gtk::CellRendererText::new());
        cell.set_ellipsize(gtk::pango::EllipsizeMode::End);
        gtk::prelude::TreeViewColumnExt::pack_start(&column, &cell, true);
        gtk::prelude::TreeViewColumnExt::add_attribute(&column, &cell, "text", 0);
        list.append_column(&column);
        list.set_tooltip_column(0);
        let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        scroll.set_widget_name("lyr-list");
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        window::silver_bar(&scroll);
        scroll.add(&list);
        side.pack_start(&search, false, false, 0);
        side.pack_start(&scroll, true, true, 0);
        let a = Rc::downgrade(self);
        let more = window::press(&popup::tr(self.language(), "Get more presets..."), window::Face::Silver, move || {
            if let Some(a) = a.upgrade() {
                a.milk_more()
            }
        });
        more.set_size_request(-1, 26);
        side.pack_start(&more, false, false, 0);
        side.set_size_request(230, -1);
        let weak = Rc::downgrade(self);
        search.connect_changed(move |_| {
            if let Some(a) = weak.upgrade() {
                a.milk_fill()
            }
        });
        let weak = Rc::downgrade(self);
        search.connect_activate(move |_| {
            // Enter takes the first one.
            if let Some(a) = weak.upgrade() {
                a.milk_pick(0)
            }
        });
        let weak = Rc::downgrade(self);
        list.connect_row_activated(move |_, path, _| {
            if let (Some(a), Some(row)) = (weak.upgrade(), path.indices().first()) {
                a.milk_pick(*row)
            }
        });
        let weak = Rc::downgrade(self);
        list.connect_button_press_event(move |tv, e| {
            if e.button() != 3 || e.event_type() != gdk::EventType::ButtonPress {
                return Propagation::Proceed;
            }
            let Some(a) = weak.upgrade() else { return Propagation::Proceed };
            let Some(row) = lists::row_under(tv, e.position()) else {
                return Propagation::Proceed;
            };
            if let Some(id) = a.milk_found().get(row).cloned() {
                a.milk_side_menu(&id);
            }
            Propagation::Stop
        });
        (side, search, list)
    }
    fn milk_list(self: &Rc<Self>, on: bool) {
        if on && self.milk.span.get().is_some() {
            return;
        }
        let parts = self.milk_parts();
        parts.side.set_visible(on);
        if on {
            self.milk_fill();
            parts.search.grab_focus()
        } else {
            parts.area.grab_focus()
        }
    }
    fn milk_found(&self) -> Vec<String> {
        let words = self.milk.parts.get().map(|p| p.search.text().to_string()).unwrap_or_default();
        list::find(&self.milk_all(), &words, &self.cfg.borrow().milk.favorites)
    }
    fn milk_pick(self: &Rc<Self>, row: i32) {
        let filling = self.milk.parts.get().is_none_or(|p| p.fills.get());
        let id = self.milk_found().get(row as usize).filter(|_| !filling).cloned();
        id.inspect(|id| self.milk_show(id, false));
    }
    pub(super) fn milk_fill(&self) {
        let Some(parts) = self.milk.parts.get().filter(|p| p.side.is_visible()) else {
            return;
        };
        parts.fills.set(true);
        let store = gtk::ListStore::new(&[glib::Type::STRING]);
        let cfg = self.cfg.borrow();
        for id in self.milk_found() {
            let star = if cfg.milk.favorites.contains(&id) { "★ " } else { "" };
            store.insert_with_values(None, &[(0, &format!("{star}{}", list::title(&id)))]);
        }
        drop(cfg);
        parts.list.set_model(Some(&store));
        parts.fills.set(false);
        self.milk_mark()
    }
    /// The one that is shown is lit in the list.
    fn milk_mark(&self) {
        let Some(parts) = self.milk.parts.get().filter(|p| p.side.is_visible()) else {
            return;
        };
        let row = self.milk.past.borrow().now().and_then(|n| self.milk_found().iter().position(|id| id == n));
        let picked = parts.list.selection();
        match row {
            Some(row) => {
                let path = gtk::TreePath::from_indicesv(&[row as i32]);
                picked.select_path(&path);
                // (once the list has its place)
                let list = parts.list.clone();
                glib::idle_add_local_once(move || {
                    list.scroll_to_cell(Some(&path), gtk::TreeViewColumn::NONE, false, 0., 0.)
                });
            }
            None => picked.unselect_all(),
        }
    }

    // ---- pictures -----------------------------------------------------------------------------

    /// The window was opened: everything is made anew.
    fn milk_begin(self: &Rc<Self>) {
        self.milk_lyrics();
        self.milk_comments();
        self.milk.falls.set(0);
        if !self.milk_apart() {
            self.milk_alone()
        }
        self.milk_first();
        self.milk.parts.get().inspect(|p| p.area.queue_draw());
    }
    /// Starts the program that draws. False: it can't be.
    fn milk_apart(&self) -> bool {
        if self.milk.alone.get() {
            return false;
        }
        let window = self.milk_window().and_then(|w| w.window());
        let there = window.and_then(|w| ready_for_panes(&w)).map(Apart::start);
        if let Some(Err(e)) = &there {
            eprintln!("MilkDrop is not drawn apart: {e}")
        }
        let there = there.and_then(Result::ok);
        self.milk.alone.set(there.is_none());
        self.milk.apart.replace(there);
        !self.milk.alone.get()
    }
    /// Something about its window was changed that may hide what is drawn into it.
    pub(in super::super) fn milk_seen_through(&self) {
        if self.milk.apart.borrow().is_some() {
            self.milk_window().and_then(|w| w.window()).and_then(|w| ready_for_panes(&w));
        }
    }
    /// The last one, when the window opens.
    fn milk_first(self: &Rc<Self>) {
        let last = Some(self.cfg.borrow().milk.last.clone());
        let pool = self.milk_all();
        match last.filter(|id| pool.contains(id)) {
            Some(id) => self.milk_show(&id, false),
            None => self.milk_random(false),
        }
    }
    /// Has Soranix draw by itself.
    fn milk_alone(self: &Rc<Self>) {
        let milk = &self.milk;
        let screen = milk.screen.get_or_init(|| {
            let screen = Screen::open();
            if let Err(e) = &screen {
                eprintln!("MilkDrop: {e}")
            }
            screen
        });
        if let Ok(screen) = screen {
            if let Some(w) = self.milk_window().and_then(|w| w.window()) {
                screen.over(&w)
            }
            let picture = screen.picture(self.milk_size(), rand::random());
            if let Err(e) = &picture {
                eprintln!("MilkDrop: {e}")
            }
            milk.picture.replace(picture.ok());
        }
    }
    /// It was closed: what the graphics card held for it goes.
    fn milk_end(&self) {
        let milk = &self.milk;
        milk.coming.take();
        milk.until.set(None);
        milk.apart.take();
        if let (Some(Ok(screen)), Some(picture)) = (milk.screen.get(), milk.picture.take()) {
            screen.away();
            screen.close(picture);
            now::memory_back()
        }
    }
    /// In dots of the screen.
    fn milk_size(&self) -> Size {
        let Some(area) = self.milk.parts.get().map(|p| &p.area) else {
            return Size { w: 1, h: 1 };
        };
        let dense = area.scale_factor();
        Size { w: (area.allocated_width() * dense).max(1), h: (area.allocated_height() * dense).max(1) }
    }
    /// Has a preset read, away from the player, and shows it when that is done.
    fn milk_show(self: &Rc<Self>, id: &str, by_itself: bool) {
        let made = if let Some(apart) = &mut *self.milk.apart.borrow_mut() {
            apart.show(id);
            None
        } else {
            let Some(now) = self.milk.picture.borrow().as_ref().map(Picture::moment) else {
                return;
            };
            let (to, made) = std::sync::mpsc::channel();
            let asked = id.to_owned();
            std::thread::spawn(move || {
                let made = list::read(&asked).and_then(|p| Ready::new(p, now, rand::random()));
                let _ = to.send(made);
            });
            Some(made)
        };
        self.milk.past.borrow_mut().show(id);
        self.milk.there.set(0.);
        self.milk.coming.replace(Some(Coming {
            id: id.to_owned(),
            by_itself,
            trying: false,
            made,
        }));
        self.milk.until.set(Some(Instant::now() + SHOWS));
        self.milk_run()
    }
    fn milk_say(self: &Rc<Self>, text: &str) {
        self.milk.says.replace(Some((text.to_owned(), Instant::now() + SAYS)));
        let Some(area) = self.milk.parts.get().map(|p| p.area.clone()) else { return };
        area.queue_draw();
        // (it has to go also when nothing moves)
        glib::timeout_add_local_once(SAYS + Duration::from_millis(50), move || area.queue_draw());
    }
    fn milk_moves(&self) -> bool {
        let milk = &self.milk;
        let wanted = || milk.until.get().is_some_and(|t| t > Instant::now()) || milk.coming.borrow().is_some();
        let there = || milk.picture.borrow().is_some() || milk.apart.borrow().is_some();
        self.milk_seen() && !milk.small.get() && there() && (self.visual_plays() || wanted())
    }
    /// Sound comes, or something is to be seen: the pictures go on, if they don't yet.
    pub(in super::super) fn milk_run(self: &Rc<Self>) {
        let Some(parts) = self.milk.parts.get() else { return };
        if self.milk.runs.get() || !self.milk_moves() {
            return;
        }
        self.milk.runs.set(true);
        self.milk.last.set(0);
        let weak = Rc::downgrade(self);
        parts.area.add_tick_callback(move |area, clock| {
            let Some(a) = weak.upgrade() else {
                return ControlFlow::Break;
            };
            if !a.milk_moves() {
                a.milk.runs.set(false);
                return ControlFlow::Break;
            }
            let now = clock.frame_time();
            let last = a.milk.last.get();
            let passed = if last == 0 { 1. / 60. } else { (now - last) as f64 / 1e6 };
            if passed < PACE || a.milk_waits() {
                return ControlFlow::Continue;
            }
            a.milk.last.set(now);
            a.milk_step(passed.min(0.5));
            if !a.milk_present() {
                area.queue_draw()
            }
            ControlFlow::Continue
        });
    }
    /// Listens to the program that draws. True: it is not ready for another picture.
    fn milk_waits(self: &Rc<Self>) -> bool {
        let milk = &self.milk;
        loop {
            let one = match milk.apart.borrow_mut().as_mut() {
                None => return false,
                Some(apart) => match apart.says() {
                    None => return !apart.free(),
                    Some(one) => one,
                },
            };
            match one {
                Says::Open => {}
                Says::Done { slow, changing } => self.milk_after(milk.passed.get(), slow, changing),
                Says::Came(_, got) => {
                    let Some(coming) = milk.coming.take() else { continue };
                    match got {
                        Ok(()) => self.milk_came(coming.id, coming.trying),
                        Err(e) => self.milk_refused(coming, &e),
                    }
                }
                Says::Unable(why) => {
                    eprintln!("MilkDrop is not drawn apart: {why}");
                    return self.milk_by_itself();
                }
                Says::Gone => return self.milk_fell(),
            }
        }
    }
    /// The program that draws can't: from now on Soranix does it.
    fn milk_by_itself(self: &Rc<Self>) -> bool {
        self.milk.apart.take();
        self.milk.alone.set(true);
        self.milk_alone();
        self.milk_first();
        true
    }
    /// The program that draws ended by itself, as a graphics driver can do to it. The music did
    /// not notice; another preset gets another program.
    fn milk_fell(self: &Rc<Self>) -> bool {
        let milk = &self.milk;
        let drew = milk.apart.take().is_some_and(|a| a.drawn);
        let falls = milk.falls.get() + 1;
        milk.falls.set(falls);
        eprintln!("MilkDrop's program ended");
        // It never showed anything: it can't run here at all, and no preset is to blame.
        if !drew && falls == 1 {
            return self.milk_by_itself();
        }
        milk.coming.take();
        if falls <= 3 && self.milk_apart() {
            let id = milk.past.borrow().now().cloned().unwrap_or_default();
            self.milk_bad(&id, "This preset can't be read.");
            self.milk_random(true)
        }
        milk.parts.get().inspect(|p| p.area.queue_draw());
        true
    }
    fn milk_step(self: &Rc<Self>, passed: f64) {
        let milk = &self.milk;
        if milk.apart.borrow().is_some() {
            milk.passed.set(passed);
            // (its window may have got another look in the meantime)
            self.milk_seen_through();
            let heard = if self.visual_plays() { self.p.borrow().a.sounding() } else { None };
            let (sound, rate) = heard.unwrap_or((vec![], 48000));
            let place = self.milk_place();
            if let (Some(apart), Some(place)) = (milk.apart.borrow_mut().as_mut(), place) {
                self.milk_write(place, |words, write| apart.letters(words, place, write));
                apart.next(&sound, rate, passed, place)
            }
            return;
        }
        let Some(Ok(screen)) = milk.screen.get() else { return };
        self.milk_arrives(screen);
        let heard = if self.visual_plays() { self.p.borrow().a.sounding() } else { None };
        let (sound, rate) = heard.unwrap_or((vec![], 48000));
        let size = self.milk_size();
        let mut picture = milk.picture.borrow_mut();
        let Some(p) = picture.as_mut() else { return };
        if let Err(e) = screen.draw(p, size, &sound, rate, passed) {
            eprintln!("MilkDrop: {e}");
            if let Some(p) = picture.take() {
                screen.away();
                screen.close(p)
            }
            return;
        }
        let (slow, changing) = (p.too_slow(), p.changing());
        drop(picture);
        self.milk_after(passed, slow, changing)
    }
    /// A picture is done.
    fn milk_after(self: &Rc<Self>, passed: f64, slow: bool, changing: bool) {
        let milk = &self.milk;
        if slow {
            let id = self.milk.past.borrow().now().cloned().unwrap_or_default();
            self.milk_bad(&id, "This preset is too slow for this computer.");
            return self.milk_random(true);
        }
        let plays = self.visual_plays() && !changing && milk.coming.borrow().is_none();
        if plays && !milk.held.get() && self.cfg.borrow().milk.auto {
            milk.there.set(milk.there.get() + passed);
            if milk.there.get() >= STAYS {
                self.milk_random(true)
            }
        }
    }
    /// The preset that was read, if it was.
    fn milk_arrives(self: &Rc<Self>, screen: &Screen) {
        let milk = &self.milk;
        let got = match milk.coming.borrow().as_ref().and_then(|c| Some(c.made.as_ref()?.try_recv())) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Err(_)) => Err("it can't be read".into()),
            Some(Ok(got)) => got,
        };
        let Some(coming) = milk.coming.take() else { return };
        match got {
            Ok(ready) => {
                let mut picture = milk.picture.borrow_mut();
                let Some(p) = picture.as_mut() else { return };
                let first = !p.drawn;
                let long = if first { 0. } else { SOFTLY.as_secs_f64() };
                for wrong in screen.show(p, ready, long) {
                    eprintln!("MilkDrop: {}: {wrong}", coming.id)
                }
                drop(picture);
                self.milk_came(coming.id, coming.trying)
            }
            Err(e) => self.milk_refused(coming, &e),
        }
    }
    /// This preset is shown now.
    fn milk_came(self: &Rc<Self>, id: String, trying: bool) {
        self.milk.until.set(Some(Instant::now() + SHOWS));
        self.milk_say(&list::title(&id));
        if !trying {
            if let Ok(mut cfg) = self.cfg.try_borrow_mut() {
                cfg.milk.last = id
            }
            self.milk_mark()
        }
    }
    fn milk_refused(self: &Rc<Self>, coming: Coming, why: &str) {
        eprintln!("MilkDrop: {}: {why}", coming.id);
        if coming.trying {
            self.milk_answer("This preset can't be read.");
            return;
        }
        self.milk_bad(&coming.id, "This preset can't be read.");
        if let Ok(mut cfg) = self.cfg.try_borrow_mut() {
            cfg.milk.files.retain(|f| *f != coming.id)
        }
        let empty = match (&*self.milk.apart.borrow(), &*self.milk.picture.borrow()) {
            (Some(a), _) => !a.drawn,
            (_, Some(p)) => !p.drawn,
            _ => false,
        };
        if coming.by_itself || empty {
            self.milk_random(true)
        }
    }
    /// What stands over the picture: each line with its size and its place.
    fn milk_lines(&self, h: f64) -> Vec<(String, f64, f64)> {
        let said = self.milk.says.borrow().as_ref().filter(|s| s.1 > Instant::now()).map(|s| s.0.clone());
        // (the lyrics stand above the name, when that is there)
        let low = if said.is_some() { 34. } else { 14. };
        let mut lines: Vec<_> = said.map(|text| (text, 13., h - 10.)).into_iter().collect();
        if self.cfg.borrow().milk.lyrics {
            if let Some(text) = self.timing.active_line().filter(|t| !t.trim().is_empty()) {
                lines.push((text, (h / 20.).clamp(14., 44.), h - low))
            }
        }
        if self.cfg.borrow().milk.comments {
            let time = self.p.try_borrow().map_or(0, |p| p.time().0);
            if let Some(text) = self.comment_at(time) {
                let size = (h / 28.).clamp(12., 28.);
                let y = lines.last().map_or(h - low, |l| line_above((l.1, l.2), size));
                lines.push((text, size, y))
            }
        }
        lines
    }
    /// Where the picture lies in the window, in dots of the screen.
    fn milk_place(&self) -> Option<(i32, i32, i32, i32)> {
        let parts = self.milk.parts.get()?;
        let area = &parts.area;
        let (x, y) = area.translate_coordinates(&parts.window, 0, 0)?;
        let (wide, high, dense) = (area.allocated_width(), area.allocated_height(), area.scale_factor());
        Some((x * dense, y * dense, (wide * dense).max(1), (high * dense).max(1)))
    }
    /// Gives `to` what stands over the picture: something that tells it from other words, and
    /// what draws it.
    fn milk_write(&self, place: (i32, i32, i32, i32), to: impl FnOnce(&str, &dyn Fn() -> Option<gtk::cairo::ImageSurface>)) {
        let dense = self.milk.parts.get().map_or(1, |p| p.area.scale_factor());
        let (w, h) = (place.2 as f64 / dense as f64, place.3 as f64 / dense as f64);
        let (x, y, panel_w, panel_h) = self.milk_overlay(w, h);
        let lines = self.milk_lines(panel_h);
        let mut words = String::new();
        if !lines.is_empty() {
            words = format!("{x}\0{y}\0{panel_w}\0");
            words.extend(lines.iter().map(|l| format!("{}\0{}\0", l.0, l.2)));
        }
        to(&words, &|| {
            let top = (y + lines.iter().map(|l| l.2 - l.1 - 3.).fold(panel_h, f64::min)).max(0.).floor();
            let size = (place.2, ((h - top) as i32 * dense).max(1));
            let paper = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, size.0, size.1).ok()?;
            paper.set_device_scale(dense as f64, dense as f64);
            let c = gtk::cairo::Context::new(&paper).ok()?;
            c.translate(x, y - top);
            for (text, size, y) in &lines {
                line(&c, text, *size, panel_w, *y)
            }
            drop(c);
            Some(paper)
        })
    }
    /// A band's text stays on one display, using a pane at the bottom of the canvas.
    /// The renderer only needs a small texture for the band there.
    fn milk_overlay(&self, w: f64, h: f64) -> (f64, f64, f64, f64) {
        let Some((span, _)) = self.milk.span.get() else { return (0., 0., w, h) };
        let [first, second] = span.panes;
        let (x, y, width, height) = if first.1 + first.3 == span.bounds.3 { first } else { second };
        if (x + width) as f64 > w || (y + height) as f64 > h {
            return (0., 0., w, h);
        }
        (x as f64, y as f64, width as f64, height as f64)
    }
    /// Has the graphics card show the picture, if it can do that by itself.
    fn milk_present(&self) -> bool {
        let Some(place) = self.milk_place() else { return false };
        if let Some(apart) = self.milk.apart.borrow_mut().as_mut() {
            // (while the pictures go on, the next one brings all that is new)
            if !self.milk.runs.get() || apart.free() {
                self.milk_write(place, |words, write| apart.letters(words, place, write));
                apart.again(place)
            }
            return apart.drawn;
        }
        let Some(Ok(screen)) = self.milk.screen.get() else { return false };
        let mut picture = self.milk.picture.borrow_mut();
        let Some(p) = picture.as_mut().filter(|p| p.drawn && screen.is_straight()) else {
            return false;
        };
        self.milk_write(place, |words, write| screen.present(p, place, words, write));
        true
    }
    fn milk_paint(&self, area: &gtk::DrawingArea, c: &gtk::cairo::Context) {
        if self.milk_present() {
            return;
        }
        let (w, h) = (area.allocated_width() as f64, area.allocated_height() as f64);
        c.set_source_rgb(0., 0., 0.);
        let _ = c.paint();
        let milk = &self.milk;
        if milk.apart.borrow().is_some() {
            return; // (its first picture comes)
        }
        let picture = milk.picture.borrow();
        let Some(picture) = picture.as_ref() else {
            let text = if matches!(milk.screen.get(), Some(Err(_))) {
                popup::tr(self.language(), NO_OPENGL)
            } else {
                popup::tr(self.language(), "MilkDrop can't draw right now. Close this window and open it again.")
            };
            return message(c, &text, w, h);
        };
        if let Some(s) = &picture.surface {
            let _ = c.save();
            // (while the window gets another size, the last picture is stretched)
            c.scale(w / s.width() as f64, h / s.height() as f64);
            if c.set_source_surface(s, 0., 0.).is_ok() {
                let whole = s.width() == (w * area.scale_factor() as f64) as i32;
                c.source().set_filter(if whole { gtk::cairo::Filter::Fast } else { gtk::cairo::Filter::Bilinear });
                let _ = c.paint();
            }
            let _ = c.restore();
        }
        let (x, y, panel_w, panel_h) = self.milk_overlay(w, h);
        let _ = c.save();
        c.translate(x, y);
        for (text, size, y) in self.milk_lines(panel_h) {
            line(c, &text, size, panel_w, y)
        }
        let _ = c.restore();
    }
}
/// A line of white letters on a dark band, as in the visualizer.
fn line(c: &gtk::cairo::Context, text: &str, size: f64, w: f64, y: f64) {
    let mut words = Words::new(c, text, size, true);
    let mut size = size;
    if words.width > w - 12. {
        // A long one gets smaller letters.
        size = (size * (w - 12.) / words.width).max(9.);
        words = Words::new(c, text, size, true)
    }
    let _ = c.save();
    c.rectangle(0., y - size - 3., w, size * 1.6);
    c.clip();
    c.set_source_rgba(0., 0., 0., 0.6);
    let _ = c.paint();
    c.set_source_rgb(1., 1., 1.);
    words.show(c, ((w - words.width) / 2.).max(6.), y);
    let _ = c.restore();
}
/// Where a line of this size stands right above another one (its size and place).
fn line_above((size, y): (f64, f64), mine: f64) -> f64 {
    // (the dark band of a line goes from `size + 3` over it, and is 1.6 times its size high)
    y - size - 3. - (mine * 0.6 - 3.).max(0.)
}
#[test]
fn a_comment_stands_above_the_lyrics() {
    for h in [120., 390., 1080., 2160.] {
        let (sung, mine) = ((h / 20f64).clamp(14., 44.), (h / 28f64).clamp(12., 28.));
        let y = line_above((sung, h - 34.), mine);
        let (end, begin) = (y - mine - 3. + mine * 1.6, h - 34. - sung - 3.);
        assert!(end <= begin + 0.01 && begin - end < 4., "{h}: {end} {begin}")
    }
}
#[test]
fn a_span_covers_only_two_joined_displays() {
    let left = (-1920, 120, 1920, 1080);
    let right = (0, 0, 2560, 1440);
    assert_eq!(span_bounds(left, right), Some(Span {
        bounds: (-1920, 0, 4480, 1440),
        panes: [(0, 120, 1920, 1080), (1920, 0, 2560, 1440)],
    }));
    let above = (400, -1080, 1920, 1080);
    assert_eq!(span_bounds(above, right).unwrap().bounds, (0, -1080, 2560, 2520));
    assert_eq!(span_bounds((2560, 1440, 100, 100), right), None);
    assert_eq!(span_bounds((3000, 0, 100, 100), right), None);
}
#[test]
fn the_picker_lists_each_compatible_pair_once() {
    let places = [
        DisplayPlace { bounds: (-1920, 120, 1920, 1080), scale: 1 },
        DisplayPlace { bounds: (0, 0, 2560, 1440), scale: 1 },
        DisplayPlace { bounds: (2560, 0, 1920, 1080), scale: 1 },
        DisplayPlace { bounds: (2560, 1080, 1920, 1080), scale: 2 },
        DisplayPlace { bounds: (5000, 0, 1920, 1080), scale: 1 },
    ];
    assert_eq!(display_pairs(&places), [[0, 1], [1, 2]]);
    assert!(display_pairs(&places[..1]).is_empty());
    let span = places[2].span(places[1]).unwrap();
    assert_eq!(span.bounds, (0, 0, 4480, 1440));
    assert_eq!(span.panes, [(2560, 0, 1920, 1080), (0, 0, 2560, 1440)]);
}
/// A text in the middle, in as many lines as it needs.
fn message(c: &gtk::cairo::Context, text: &str, w: f64, h: f64) {
    let words = Words::new(c, text, 14., true);
    let layout = &words.layout;
    layout.set_width(((w - 24.).max(40.) * gtk::pango::SCALE as f64) as i32);
    layout.set_wrap(gtk::pango::WrapMode::WordChar);
    layout.set_alignment(gtk::pango::Alignment::Center);
    let high = layout.pixel_size().1 as f64;
    let above = layout.baseline() as f64 / gtk::pango::SCALE as f64;
    c.set_source_rgb(0.75, 0.77, 0.85);
    words.show(c, 12., (h - high) / 2. + above)
}
#[test]
fn every_text_is_there_in_all_languages() {
    let own = include_str!("window.rs").split("#[test]").next().unwrap();
    let find = regex::Regex::new(r#"(?:tr\(self.language\(\), |item\(&m, |tick\(&m, |milk_answer\(|milk_bad\(.*?, |const NO_OPENGL: &str = |if on \{ |else \{ )"([^"]+)""#);
    let mut texts: Vec<&str> = find.unwrap().captures_iter(own).map(|c| c.get(1).unwrap().as_str()).collect();
    texts.extend(["MilkDrop window", "Full screen across two displays", "Choose two displays"]);
    assert!(texts.len() > 20, "{texts:?}");
    for text in texts {
        for language in 1..5 {
            assert_ne!(popup::tr(language, text), text, "{language}")
        }
    }
    for language in 1..5 {
        assert_eq!(popup::tr(language, "Display {number}").matches("{number}").count(), 1);
    }
}
