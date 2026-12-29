//! A modern skin (.wal or .wmz) that is worn: its windows stand in for the player and the equalizer,
//! and there may be a small one more. Soranix's own windows stay below them, so rolling up, docking and
//! everything else goes on as with a classic skin.
use super::skin::wal::{
    draw::{Look, Now, State as Plays, WINDOWS},
    live::{Act, Again, Item, Place},
    maki::Val,
};
use super::skin::{wmz, Modern as Skin};
use super::*;
use gtk::{cairo, gdk};
use std::collections::{BTreeMap, HashMap};

/// The skin's own small window, when windows are counted (`dock.rs`).
pub(super) const SMALL: usize = 102;
/// So many skins keep what they wanted to be remembered.
const SKINS: usize = 20;

pub(super) struct Modern {
    skin: RefCell<Option<Skin>>,
    /// How wide the player is when it wears no modern skin: that is its size.
    pub base: Cell<i32>,
    /// What the windows look like, in the skin's own pixels.
    pics: RefCell<HashMap<Place, cairo::ImageSurface>>,
    small: std::cell::OnceCell<(gtk::Window, gtk::DrawingArea)>,
    clock: std::time::Instant,
    /// Counts the clocks: only the last one goes on.
    turn: Cell<u32>,
    running: Cell<bool>,
    waking: Cell<bool>,
    pub(super) click: Cell<u32>,
    /// The visualizer's place in the player.
    vis: Cell<Option<(Place, [i32; 4])>>,
    /// The Visualizer's picture in a .wmz, and the playlist as such a skin shows it.
    fx: RefCell<visual::Visual>,
    rows: RefCell<((u64, Option<usize>, usize), Rc<Vec<wmz::Row>>)>,
}
impl Default for Modern {
    fn default() -> Self {
        Self {
            skin: RefCell::default(),
            base: Cell::new(550),
            pics: RefCell::default(),
            small: Default::default(),
            clock: std::time::Instant::now(),
            turn: Cell::new(0),
            running: Cell::new(false),
            waking: Cell::new(false),
            click: Cell::new(0),
            vis: Cell::new(None),
            fx: RefCell::default(),
            rows: RefCell::default(),
        }
    }
}
fn scaled_size(w: f64, h: f64, z: f64) -> (i32, i32) {
    let dim = |v: f64| {
        let px = v * z;
        if px.is_finite() {
            px.round().clamp(1., 16_384.) as i32
        } else {
            1
        }
    };
    (dim(w), dim(h))
}
fn modern_wait_ms(busy: bool, rolls: bool, due: f64) -> u64 {
    let due = if due.is_finite() { due } else { 200. };
    let wait = if busy {
        33.
    } else if rolls {
        due.min(70.)
    } else {
        due.min(200.)
    };
    wait.clamp(15., 200.) as u64
}
fn window_of(name: &str) -> Option<usize> {
    Some(match name {
        "eq" => 1,
        "pl" => 2,
        "lib" => 3,
        "eqz" => 4,
        "vz" => 5,
        "lyr" => 6,
        _ => return None,
    })
}
fn to_json(v: &Val) -> Option<Value> {
    match v {
        Val::Num(n) => Some(json!(n)),
        Val::Str(s) => Some(json!(&**s)),
        _ => None,
    }
}
fn from_json(v: &Value) -> Val {
    match v {
        Value::Number(n) => Val::Num(n.as_f64().unwrap_or(0.)),
        Value::String(s) => s.as_str().into(),
        _ => Val::Null,
    }
}

enum Fresh {
    Wal(Now),
    Wmz(wmz::Now),
}
/// The same thing asked of either kind of skin.
macro_rules! either {
    ($s:expr, $w:ident => $do:expr) => {
        match $s {
            Skin::Wal($w) => $do,
            Skin::Wmz($w) => $do,
        }
    };
}
impl Skin {
    /// How big its window is in its own pixels, and how much smaller it is shown.
    fn win(&self, place: Place) -> Option<(f64, f64, f64)> {
        match self {
            Skin::Wal(s) => s.live.win(place).map(|w| (w.w, w.h, w.k)),
            Skin::Wmz(s) => s.win(place).map(|w| (w.w, w.h, w.k)),
        }
    }
    fn rects(&self, place: Place) -> Option<&Vec<[i32; 4]>> {
        match self {
            Skin::Wal(s) => s.live.win(place)?.rects.as_ref(),
            Skin::Wmz(s) => s.win(place)?.rects.as_ref(),
        }
    }
    fn time_is(&mut self, clock: f64) {
        match self {
            Skin::Wal(s) => s.time_is(clock),
            Skin::Wmz(s) => s.now.clock = clock,
        }
    }
    fn acts(&mut self) -> Vec<Act> {
        match self {
            Skin::Wal(s) => std::mem::take(&mut s.live.acts),
            Skin::Wmz(s) => std::mem::take(&mut s.acts),
        }
    }
    fn wal(&mut self) -> Option<&mut skin::wal::Wal> {
        if let Skin::Wal(s) = self { Some(s) } else { None }
    }
}
impl App {
    /// Which of the skin's windows stands in for window `i`.
    pub(super) fn modern_place(&self, i: usize) -> Option<Place> {
        let place = match i {
            0 if !self.rolls.borrow().contains_key(&0) => Place::Main,
            4 if !self.rolls.borrow().contains_key(&4) => Place::Eq,
            SMALL => Place::Small,
            _ => return None,
        };
        let skin = self.modern.skin.try_borrow().ok()?;
        skin.as_ref()?.win(place).map(|_| place)
    }
    pub(super) fn is_modern(&self) -> bool {
        self.modern.skin.try_borrow().map_or(true, |s| s.is_some())
    }
    /// How wide the player is without a skin of its own: 275 is its normal size.
    pub(super) fn player_width(&self) -> i32 {
        if self.is_modern() {
            self.modern.base.get()
        } else {
            self.views[0].width_request()
        }
    }
    pub(super) fn small_window(&self) -> Option<&gtk::Window> {
        self.modern.small.get().map(|s| &s.0)
    }
    fn modern_view(&self, place: Place) -> Option<&gtk::DrawingArea> {
        match place {
            Place::Main => Some(&self.views[0]),
            Place::Eq => Some(&self.views[4]),
            Place::Small => self.modern.small.get().map(|s| &s.1),
        }
    }
    /// What the skin's windows show right now.
    fn modern_now(&self) -> Now {
        let p = self.p.borrow();
        let (pos, dur) = p.shown_time();
        let song = p.shown();
        let state = match p.state() {
            _ if song.is_none() => Plays::Stopped,
            State::Playing => Plays::Playing,
            State::Paused => Plays::Paused,
            _ => Plays::Stopped,
        };
        let words = |f: fn(&Track) -> &String| song.map_or(String::new(), |t| f(t).clone());
        let digits = |n: u32| if n > 0 { n.to_string() } else { String::new() };
        let message = p.message.borrow();
        let said = message.as_ref().filter(|m| m.1 > std::time::Instant::now());
        let mut eq = [0.; 11];
        eq.copy_from_slice(&p.gains);
        let moves = p.mini_vis != 2 && !p.meter.still();
        let rows = &p.queue.tracks;
        Now {
            state,
            pos: pos as f64 / 1e6,
            dur: if dur > 1 { dur as f64 / 1e6 } else { 0. },
            remaining: p.remaining,
            title: p.song_words(),
            name: words(|t| &t.title),
            artist: words(|t| &t.artist),
            album: words(|t| &t.album),
            msg: said.map_or(String::new(), |m| m.0.clone()),
            kbps: digits(p.kbps),
            khz: digits(p.khz),
            vol: p.vol * 100.,
            bal: p.balance as f64 * 100.,
            eq,
            eq_on: p.enabled,
            eq_auto: p.auto,
            shuffle: p.queue.shuffle,
            repeat: if p.queue.one { 2 } else { u8::from(p.queue.repeat) },
            shown: WINDOWS.map(|w| match window_of(w.1) {
                Some(i) => self.windows[i].is_visible(),
                None => w.1 == "md" && self.milk_seen(),
            }),
            cover: self.now.picture.borrow().clone().filter(|_| state != Plays::Stopped),
            vis_mode: p.mini_vis,
            vis_moves: moves,
            loud: p.meter.bars.iter().copied().fold(0f32, f32::max) as f64,
            clock: self.modern_clock(),
            list: (rows.len(), p.queue.index().unwrap_or(0)),
            sample: false,
        }
    }
    /// The same for a .wmz.
    fn wmz_now(&self) -> wmz::Now {
        let moves = self.visual_plays() || !self.modern.fx.borrow().still();
        let p = self.p.borrow();
        let (pos, dur) = p.shown_time();
        let song = p.shown();
        let state = match p.state() {
            _ if song.is_none() => Plays::Stopped,
            State::Playing => Plays::Playing,
            State::Paused => Plays::Paused,
            _ => Plays::Stopped,
        };
        let row = p.queue.index();
        let tracks = &p.queue.tracks;
        let key = (p.queue.version, row, tracks.len());
        let mut rows = self.modern.rows.borrow_mut();
        if rows.0 != key {
            let one = |(i, t): (usize, &Track)| wmz::Row {
                name: t.title.clone(),
                artist: t.artist.clone(),
                len: t.dur as f64 / 1000.,
                on: Some(i) == row,
            };
            *rows = (key, Rc::new(tracks.iter().enumerate().map(one).collect()))
        }
        let mut eq = [0.; 10];
        eq.copy_from_slice(&p.gains[1..]);
        thread_local! {
            static NAMES: (Rc<Vec<(String, [f64; 10])>>, Rc<Vec<String>>) = (
                Rc::new(equalizer::PRESETS.iter().map(|(n, b)| (n.to_string(), *b)).collect()),
                Rc::new(visual::NAMES.iter().map(|n| n.to_string()).collect()),
            );
        }
        let (presets, looks) = NAMES.with(Clone::clone);
        let len = if dur > 1 { dur as f64 / 1e9 } else { 0. };
        wmz::Now {
            song: song.map(|t| wmz::Song { name: t.title.clone(), artist: t.artist.clone(), album: t.album.clone(), len }),
            at: pos as f64 / 1e9,
            rows: rows.1.clone(),
            row,
            picked: Rc::new(self.playlist.selected()),
            empty: "Playlist is empty",
            vol: p.vol * 100.,
            pan: p.balance as f64 * 100.,
            shuffle: p.queue.shuffle,
            repeat: p.queue.repeat || p.queue.one,
            state,
            eq,
            eq_on: p.enabled,
            presets,
            looks,
            look: self.visual.get(),
            moves,
            clock: self.modern_clock(),
        }
    }
    fn modern_clock(&self) -> f64 {
        self.modern.clock.elapsed().as_secs_f64() * 1000.
    }
    /// The skin that was just put on has windows of its own; or it hasn't, and the old one goes.
    pub(super) fn wear_modern(self: &Rc<Self>) {
        let new = self.p.borrow().art.modern.take();
        let old = self.modern.skin.take();
        let (had, has) = (old.is_some(), new.is_some());
        if let Some(mut old) = old {
            either!(&mut old, s => s.stop());
            self.keep_modern(&mut old, true)
        } else {
            self.modern.base.set(self.views[0].width_request())
        }
        self.modern.turn.set(self.modern.turn.get().wrapping_add(1));
        self.modern.running.set(false);
        self.modern.waking.set(false);
        self.modern.pics.borrow_mut().clear();
        self.modern.vis.set(None);
        if let Some(mut new) = new {
            let name = self.cfg.borrow().skin.clone();
            let kept = self.cfg.borrow().modern_kept.iter().find(|k| k.0 == name).map(|k| k.1.clone());
            let kept = kept.into_iter().flatten();
            let area = workarea();
            let screen = (area.width() as f64, area.height() as f64);
            match &mut new {
                Skin::Wal(s) => {
                    s.name = name;
                    s.wear(self.modern_now(), kept.map(|(k, v)| (k, from_json(&v))).collect(), screen);
                }
                Skin::Wmz(s) => {
                    s.name = name;
                    let text = |(k, v): (String, Value)| Some((k, v.as_str()?.to_owned()));
                    s.wear(self.wmz_now(), kept.filter_map(text).collect(), screen);
                }
            }
            let small = new.win(Place::Small).is_some();
            self.modern.skin.replace(Some(new));
            self.fit_modern();
            if small && self.small_wanted() {
                self.show_small(true)
            }
            self.modern_acts(None);
            self.wake_modern()
        } else if had {
            self.fit_modern()
        }
        if had || has {
            self.on_screen(Place::Main)
        }
        if had && !has || self.modern_place(SMALL).is_none() {
            if let Some(w) = self.small_window() {
                w.hide()
            }
        }
    }
    /// What the skin wants to be remembered goes into the settings.
    fn keep_modern(&self, skin: &mut Skin, last: bool) {
        let changed = match skin {
            Skin::Wal(s) => std::mem::take(&mut s.live.changed),
            Skin::Wmz(s) => std::mem::take(&mut s.changed),
        };
        if !changed && !last {
            return;
        }
        let kept: BTreeMap<String, Value> = match skin {
            Skin::Wal(s) => s.live.kept.iter().filter_map(|(k, v)| Some((k.clone(), to_json(v)?))).collect(),
            Skin::Wmz(s) => s.kept.iter().map(|(k, v)| (k.clone(), json!(v))).collect(),
        };
        if kept.is_empty() {
            return;
        }
        let name = either!(skin, s => s.name.clone());
        let mut cfg = self.cfg.borrow_mut();
        cfg.modern_kept.retain(|k| k.0 != name);
        cfg.modern_kept.push((name, kept));
        let more = cfg.modern_kept.len().saturating_sub(SKINS);
        cfg.modern_kept.drain(..more);
    }
    /// The windows get the skin's sizes, or their own again.
    pub(super) fn fit_modern(&self) {
        let base = self.modern.base.get();
        for (i, place) in [(0, Place::Main), (4, Place::Eq)] {
            let size = self.modern_place(i).and_then(|_| self.modern_size(place));
            let rolled = self.rolls.borrow().contains_key(&i);
            let (w, h) = match size {
                Some(size) => size,
                None if i == 0 && rolled => (base, self.strip_height(base)),
                None if i == 0 => (base, base * 116 / 275),
                None if rolled => (550, self.views[4].height_request()),
                None => (550, 232),
            };
            let (view, win) = (&self.views[i], &self.windows[i]);
            let was = (view.width_request(), view.height_request());
            if was != (w, h) {
                let docked = self.docked(i);
                view.set_size_request(w, h);
                win.resize(w, h);
                self.follow(&docked, w - was.0, h - was.1);
            }
            view.queue_draw()
        }
        if let (Some((w, view)), Some((wide, high))) = (self.modern.small.get(), self.modern_size(Place::Small)) {
            view.set_size_request(wide, high);
            w.resize(wide, high);
            view.queue_draw()
        }
        if let Some(panel) = self.panels.borrow().get(&0) {
            // (its size is chosen in the menu: a corner of the skin's picture is no handle)
            panel.grip.set_visible(self.modern_place(0).is_none() && !self.rolls.borrow().contains_key(&0));
            panel.corner(base, base * 116 / 275)
        }
        self.apply_window_shapes()
    }
    /// A big skin, or a drawer that slides out, may not hang over the edge of the screen.
    fn on_screen(&self, place: Place) {
        let window = match place {
            Place::Main => Some(&self.windows[0]),
            Place::Eq => Some(&self.windows[4]),
            Place::Small => self.small_window(),
        };
        let (Some(window), Some(view)) = (window, self.modern_view(place)) else { return };
        if !window.is_mapped() {
            return;
        }
        fit_window(window, window.position(), (view.width_request(), view.height_request()));
    }
    fn modern_size(&self, place: Place) -> Option<(i32, i32)> {
        let skin = self.modern.skin.try_borrow().ok()?;
        let (w, h, k) = skin.as_ref()?.win(place)?;
        let z = k * self.modern.base.get() as f64 / 275.;
        Some(scaled_size(w, h, z))
    }
    /// The shape of the skin's own window in place of window `i`. `None`: it isn't the skin's.
    pub(super) fn modern_shape(&self, i: usize) -> Option<Option<cairo::Region>> {
        let place = self.modern_place(i)?;
        let size = self.modern_size(place)?;
        let skin = self.modern.skin.try_borrow().ok()?;
        let skin = skin.as_ref()?;
        let (w, h, _) = skin.win(place)?;
        Some(skin::shape(skin.rects(place), (w as i32, h as i32), size))
    }
    fn small_shape(&self) {
        if let (Some((w, _)), Some(shape)) = (self.modern.small.get(), self.modern_shape(SMALL)) {
            w.shape_combine_region(shape.as_ref());
            w.input_shape_combine_region(shape.as_ref())
        }
    }

    // ---- the skin's small window

    fn show_small(self: &Rc<Self>, on: bool) {
        if !on || self.modern_place(SMALL).is_none() {
            if let Some(w) = self.small_window() {
                w.hide()
            }
            return;
        }
        if self.group.visible.borrow().is_some() {
            return;
        }
        let (w, _) = self.modern.small.get_or_init(|| {
            let w = gtk::Window::new(gtk::WindowType::Toplevel);
            w.set_title("Soranix Skin");
            w.set_decorated(false);
            w.set_resizable(false);
            w.set_widget_name("native");
            w.set_skip_taskbar_hint(true);
            w.set_accept_focus(false);
            if cfg!(windows) {
                w.set_transient_for(Some(&self.windows[0]));
            }
            let view = gtk::DrawingArea::new();
            view.add_events(gdk::EventMask::BUTTON_PRESS_MASK | gdk::EventMask::BUTTON_RELEASE_MASK);
            let a = self.clone();
            view.connect_draw(move |_, c| {
                a.draw_modern(SMALL, c);
                glib::Propagation::Stop
            });
            let a = self.clone();
            view.connect_button_press_event(move |_, e| {
                a.modern_press(SMALL, e);
                glib::Propagation::Stop
            });
            let a = self.clone();
            view.connect_button_release_event(move |_, e| {
                a.end_drag();
                a.modern_release(SMALL, e.position());
                glib::Propagation::Stop
            });
            let a = self.clone();
            view.connect_motion_notify_event(move |_, e| {
                if !a.move_drag(e.root()) {
                    a.modern_move(SMALL, e.position());
                }
                glib::Propagation::Stop
            });
            self.modern_listen(SMALL, &view);
            w.add(&view);
            view.show();
            let a = self.clone();
            w.connect_configure_event(move |w, _| {
                if w.is_mapped() {
                    a.cfg.borrow_mut().small_place = Some(w.position())
                }
                false
            });
            let a = self.clone();
            w.connect_delete_event(move |_, _| {
                a.close_small();
                glib::Propagation::Stop
            });
            (w, view)
        });
        w.set_keep_above(self.cfg.borrow().on_top);
        let (wide, high) = self.modern_size(Place::Small).unwrap_or((10, 10));
        // First it is under the lowest of the two others, as the skin has it.
        let (x, y) = self.cfg.borrow().small_place.unwrap_or_else(|| {
            let i = if self.windows[4].is_visible() { 4 } else { 0 };
            let (x, y) = self.windows[i].position();
            (x, y + self.views[i].height_request())
        });
        w.show();
        fit_window(w, (x, y), (wide, high));
        self.fit_modern();
        self.small_shape()
    }
    /// (a .wmz opens and closes that window itself)
    fn small_wanted(&self) -> bool {
        self.is_wmz() || !self.cfg.borrow().small_hidden
    }
    fn close_small(self: &Rc<Self>) {
        match self.modern.skin.borrow_mut().as_mut() {
            Some(Skin::Wmz(s)) => return s.close_small(),
            Some(Skin::Wal(s)) => s.live.small = false,
            None => {}
        }
        self.cfg.borrow_mut().small_hidden = true;
        self.show_small(false)
    }
    /// The player goes to the taskbar or comes back, and this window with it.
    pub(super) fn park_small(&self, away: bool) {
        let on = !away && self.small_wanted() && self.modern_place(SMALL).is_some();
        if let Some(w) = self.small_window() {
            w.set_visible(on)
        }
    }

    // ---- drawing

    /// Window `i` as the skin has it. False: the skin has none in its place.
    pub(super) fn draw_modern(self: &Rc<Self>, i: usize, c: &cairo::Context) -> bool {
        let Some(place) = self.modern_place(i) else { return false };
        if !self.modern.pics.borrow().contains_key(&place) {
            self.paint_modern(place, None)
        }
        let (pics, Some((w, h))) = (self.modern.pics.borrow(), self.modern_size(place)) else {
            return false;
        };
        let Some(pic) = pics.get(&place) else { return false };
        // (soft edges of a window with a shape of its own go into black, not into the window's colour)
        c.set_source_rgb(0., 0., 0.);
        let _ = c.paint();
        let _ = c.save();
        let (x, y) = (
            w as f64 / pic.width().max(1) as f64,
            h as f64 / pic.height().max(1) as f64,
        );
        c.scale(x, y);
        let _ = c.set_source_surface(pic, 0., 0.);
        // (a picture made smaller, or not quite twice as big, is smoothed)
        let even = x >= 1. && x.fract() < 0.01;
        c.source().set_filter(if even { cairo::Filter::Nearest } else { cairo::Filter::Good });
        let _ = c.paint();
        let _ = c.restore();
        self.schedule_modern_wake();
        true
    }
    /// Paint the window, or only a piece of it, again.
    fn paint_modern(&self, place: Place, piece: Option<[i32; 4]>) {
        let mut skin = self.modern.skin.borrow_mut();
        let Some(skin) = skin.as_mut() else { return };
        let Some((w, h, k)) = skin.win(place) else { return };
        // (a .wmz has real letters: they are drawn as big as they are shown)
        let z = match skin {
            Skin::Wal(_) => 1.,
            Skin::Wmz(_) => {
                let z = k * self.modern.base.get() as f64 / 275. * self.views[0].scale_factor() as f64;
                (z - 0.05).ceil().clamp(1., 3.)
            }
        };
        let (w, h) = scaled_size(w, h, z);
        let mut pics = self.modern.pics.borrow_mut();
        let old = pics.remove(&place).filter(|p| (p.width(), p.height()) == (w, h));
        let Some(pic) = old.or_else(|| cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()) else { return };
        if let Ok(c) = cairo::Context::new(&pic) {
            c.scale(z, z);
            if let Some([x, y, w, h]) = piece {
                c.rectangle(x as f64, y as f64, w as f64, h as f64);
                c.clip()
            }
            c.set_operator(cairo::Operator::Clear);
            let _ = c.paint();
            c.set_operator(cairo::Operator::Over);
            let p = self.p.borrow();
            match skin {
                Skin::Wal(s) => {
                    let Some(o) = s.live.win(place).map(|w| w.o) else { return };
                    let vis = |c: &cairo::Context| p.modern_spectrum(c);
                    let now = s.live.now.clone();
                    s.paint(&c, o, &Look { now: &now, plain: false, vis: Some(&vis) }, true, 1.)
                }
                Skin::Wmz(s) => {
                    let look = |c: &cairo::Context, w: f64, h: f64| self.visual_in(&p, &self.modern.fx, c, (w, h), z);
                    s.paint_in(place, &c, Some(&look))
                }
            }
        }
        pics.insert(place, pic);
    }
    /// The small visualizer moved: only its place is drawn again.
    pub(super) fn modern_dance(&self) -> bool {
        if self.modern_place(0).is_none() {
            return false;
        }
        if let Some((place, piece)) = self.modern.vis.get() {
            self.paint_modern(place, Some(piece));
            self.show_piece(place, piece)
        }
        true
    }
    fn show_piece(&self, place: Place, [x, y, w, h]: [i32; 4]) {
        let (Some(view), Some(size)) = (self.modern_view(place), self.modern_size(place)) else { return };
        let Some(all) = self.modern.skin.borrow().as_ref().and_then(|s| s.win(place)) else { return };
        let (kx, ky) = (size.0 as f64 / all.0, size.1 as f64 / all.1);
        let (left, top) = ((x as f64 * kx).floor() as i32, (y as f64 * ky).floor() as i32);
        let (wide, high) = ((w as f64 * kx).ceil() as i32 + 1, (h as f64 * ky).ceil() as i32 + 1);
        view.queue_draw_area(left, top, wide, high)
    }

    // ---- time goes on

    fn modern_shown(&self) -> bool {
        let small = self.modern_place(SMALL).is_some()
            && self.small_window().is_some_and(|w| {
                w.is_mapped()
                    && w.window()
                        .is_none_or(|win| !win.state().contains(gdk::WindowState::ICONIFIED))
            });
        (self.modern_place(0).is_some() && self.on_show(0))
            || (self.modern_place(4).is_some() && self.on_show(4))
            || small
    }
    pub(super) fn wake_modern(self: &Rc<Self>) {
        self.modern.waking.set(false);
        if !self.is_modern() || !self.modern_shown() || self.modern.running.get() {
            return;
        }
        self.modern.running.set(true);
        self.modern_run(self.modern.turn.get());
    }
    fn schedule_modern_wake(self: &Rc<Self>) {
        if !self.is_modern() || self.modern.running.get() || self.modern.waking.replace(true) {
            return;
        }
        let a = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(a) = a.upgrade() {
                a.wake_modern();
            }
        });
    }
    fn modern_run(self: &Rc<Self>, turn: u32) {
        if self.modern.turn.get() != turn {
            return;
        }
        if !self.modern_shown() {
            self.modern.running.set(false);
            return;
        }
        let busy = self.modern_tick();
        let wait = {
            let skin = self.modern.skin.borrow();
            let Some(skin) = skin.as_ref() else {
                self.modern.running.set(false);
                return;
            };
            let (due, rolls) = either!(skin, s => s.next());
            let due = due.map_or(200., |d| d - self.modern_clock());
            modern_wait_ms(busy, rolls, due)
        };
        let a = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(wait), move || {
            if let Some(a) = a.upgrade() {
                a.modern_run(turn)
            }
        });
    }
    /// Look once: timers, what is playing, and what has to be drawn again.
    pub(super) fn modern_tick(self: &Rc<Self>) -> bool {
        if !self.is_modern() {
            return false;
        }
        let now = if self.is_wmz() { Fresh::Wmz(self.wmz_now()) } else { Fresh::Wal(self.modern_now()) };
        let mut fresh: Vec<(Place, Again)> = vec![];
        let busy = {
            let mut skin = self.modern.skin.borrow_mut();
            let Some(skin) = skin.as_mut() else { return false };
            let busy = match (&mut *skin, now) {
                (Skin::Wal(s), Fresh::Wal(now)) => s.tick(now),
                (Skin::Wmz(s), Fresh::Wmz(now)) => s.tick(now),
                _ => return false,
            };
            for place in [Place::Main, Place::Eq, Place::Small] {
                fresh.push((place, either!(&mut *skin, s => s.again(place, busy))))
            }
            self.keep_modern(skin, false);
            busy
        };
        let mut shapes = false;
        for (place, what) in fresh {
            if place == Place::Main || what.vis.is_some() {
                self.modern.vis.set(what.vis.map(|v| (place, v)).or(self.modern.vis.get().filter(|v| v.0 != place)))
            }
            if what.all {
                self.paint_modern(place, None);
                if let Some(v) = self.modern_view(place) {
                    v.queue_draw()
                }
            }
            shapes |= what.shape
        }
        if shapes {
            self.apply_window_shapes();
            self.small_shape()
        }
        self.modern_acts(None);
        busy
    }

    // ---- the mouse

    /// A place in window `i` in the skin's own pixels.
    fn modern_at(&self, place: Place, (x, y): (f64, f64)) -> (f64, f64) {
        let size = self.modern_size(place).unwrap_or((1, 1));
        let skin = self.modern.skin.borrow();
        let Some((w, h, _)) = skin.as_ref().and_then(|s| s.win(place)) else { return (x, y) };
        (x * w / size.0.max(1) as f64, y * h / size.1.max(1) as f64)
    }
    fn with_modern<T>(&self, f: impl FnOnce(&mut Skin) -> T) -> Option<T> {
        let mut skin = self.modern.skin.try_borrow_mut().ok()?;
        let skin = skin.as_mut()?;
        skin.time_is(self.modern_clock());
        Some(f(skin))
    }
    /// A button of the mouse goes down. False: this window isn't the skin's.
    pub(super) fn modern_press(self: &Rc<Self>, i: usize, e: &gdk::EventButton) -> bool {
        let Some(place) = self.modern_place(i) else { return false };
        let (x, y) = self.modern_at(place, e.position());
        let kind = e.event_type();
        match e.button() {
            1 if kind == gdk::EventType::ButtonPress => {
                self.with_modern(|s| either!(s, s => { s.mouse_down(place, x, y); }));
            }
            1 if kind == gdk::EventType::DoubleButtonPress => {
                self.end_drag();
                self.with_modern(|s| either!(s, s => s.mouse_double(place, x, y)));
            }
            3 if kind == gdk::EventType::ButtonPress => {
                self.with_modern(|s| either!(s, s => s.mouse_right(place, x, y)));
            }
            _ => return true,
        }
        self.modern_acts(Some(e));
        self.modern_tick();
        true
    }
    pub(super) fn modern_release(self: &Rc<Self>, i: usize, at: (f64, f64)) -> bool {
        let Some(place) = self.modern_place(i) else { return false };
        let (x, y) = self.modern_at(place, at);
        self.with_modern(|s| either!(s, s => s.mouse_up(place, x, y)));
        self.modern_acts(None);
        self.modern_tick();
        true
    }
    pub(super) fn modern_move(self: &Rc<Self>, i: usize, at: (f64, f64)) -> bool {
        let Some(place) = self.modern_place(i) else { return false };
        let (x, y) = self.modern_at(place, at);
        let click = self.with_modern(|s| {
            either!(s, s => {
                s.mouse_move(place, x, y);
                s.tip(place).0
            })
        });
        if let Some(w) = self.modern_view(place).and_then(|v| v.window()) {
            let hand = gdk::Cursor::from_name(&w.display(), "pointer");
            w.set_cursor(hand.as_ref().filter(|_| click == Some(true)))
        }
        self.modern_acts(None);
        self.modern_tick();
        true
    }
    /// The wheel; the pointer goes; the tip of what is under it.
    pub(super) fn modern_wheel(self: &Rc<Self>, i: usize, e: &gdk::EventScroll) -> bool {
        let Some(place) = self.modern_place(i) else { return false };
        let up = match e.direction() {
            gdk::ScrollDirection::Up => true,
            gdk::ScrollDirection::Down => false,
            _ => return false,
        };
        let (x, y) = self.modern_at(place, e.position());
        if self.with_modern(|s| either!(s, s => s.wheel(place, x, y, up))) == Some(false) {
            let step = if up { 1. } else { -1. };
            if place != Place::Eq && e.state().contains(gdk::ModifierType::SHIFT_MASK) {
                self.seek_by(step)
            } else {
                self.volume_by(step)
            }
        }
        self.modern_acts(None);
        self.modern_tick();
        true
    }
    pub(super) fn modern_listen(self: &Rc<Self>, i: usize, v: &gtk::DrawingArea) {
        let a = Rc::downgrade(self);
        v.connect_map(move |_| {
            if let Some(a) = a.upgrade() {
                a.wake_modern();
            }
        });
        v.add_events(
            gdk::EventMask::POINTER_MOTION_MASK | gdk::EventMask::LEAVE_NOTIFY_MASK | gdk::EventMask::SCROLL_MASK,
        );
        let a = Rc::downgrade(self);
        v.connect_leave_notify_event(move |v, _| {
            let Some((a, place)) = a.upgrade().and_then(|a| Some((a.clone(), a.modern_place(i)?))) else {
                return glib::Propagation::Proceed;
            };
            if let Some(w) = v.window() {
                w.set_cursor(None)
            }
            a.with_modern(|s| either!(s, s => s.mouse_leave(place)));
            a.modern_acts(None);
            a.modern_tick();
            glib::Propagation::Proceed
        });
        v.set_has_tooltip(true);
        let a = Rc::downgrade(self);
        v.connect_query_tooltip(move |_, _, _, _, tip| {
            let Some(a) = a.upgrade() else { return false };
            let Some(place) = a.modern_place(i) else { return false };
            let text = a.with_modern(|s| either!(s, s => s.tip(place).1)).unwrap_or_default();
            tip.set_text(Some(&popup::tr(a.language(), &text)));
            !text.is_empty()
        });
        if i == SMALL {
            let a = Rc::downgrade(self);
            v.connect_scroll_event(move |_, e| {
                if a.upgrade().is_some_and(|a| a.modern_wheel(SMALL, e)) {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            });
        }
    }

    // ---- what the skin wants

    fn modern_acts(self: &Rc<Self>, e: Option<&gdk::EventButton>) {
        let acts = self.with_modern(Skin::acts).unwrap_or_default();
        for act in acts {
            self.modern_act(act, e)
        }
    }
    fn modern_act(self: &Rc<Self>, act: Act, e: Option<&gdk::EventButton>) {
        let i = |place| match place {
            Place::Main => 0,
            Place::Eq => 4,
            Place::Small => SMALL,
        };
        match act {
            Act::Press(what) => {
                let row = ["prev", "play", "pause", "stop", "next", "eject"];
                self.transport(row.iter().position(|n| *n == what).unwrap_or(5) as i32)
            }
            Act::Close(Place::Main) => self.close_player(),
            Act::Close(Place::Eq) => self.toggle(4),
            Act::Close(Place::Small) => self.close_small(),
            Act::Minimize => self.minimize_group(),
            Act::Open("set") => self.settings(None),
            Act::Open("sk") => self.skin_browser(None),
            Act::Open("lyr") if !self.windows[6].is_visible() => self.lyrics(),
            Act::Open("md") => self.milkdrop(),
            Act::Open(name) => {
                if let Some(i) = window_of(name) {
                    self.toggle(i)
                }
            }
            Act::Small => {
                let on = !self.small_window().is_some_and(|w| w.is_visible());
                self.cfg.borrow_mut().small_hidden = !on;
                self.show_small(on)
            }
            Act::EqOn => self.press(4, 20, 20),
            Act::EqAuto => self.press(4, 50, 20),
            Act::EqPresets => self.presets(),
            Act::MainMenu => self.menu(),
            Act::SongInfo => self.player_option(2),
            Act::SongMenu => {
                let row = self.p.borrow().queue.index();
                match row {
                    Some(row) => self.song_menu(vec![row], true),
                    None => self.menu(),
                }
            }
            Act::Shuffle => {
                let on = self.p.borrow().queue.shuffle;
                self.set_shuffle(!on)
            }
            Act::Repeat => self.cycle_repeat(),
            Act::Volume(v) => self.set_volume(v / 100.),
            Act::Balance(v) => self.set_balance(v as f32 / 100.),
            Act::Band(n, v) => self.set_band(n, v),
            Act::SeekBy(steps) => self.seek_by(steps),
            Act::Seek(f, end) => {
                let len = self.p.borrow().shown_time().1;
                if len > 1 && self.p.borrow().queue.current().is_some() {
                    self.p.borrow_mut().seek = Some(f);
                    self.seek_says(f, len)
                }
                if end {
                    self.slide_end()
                }
            }
            Act::VisMode(n) => self.p.borrow_mut().mini_vis = n % 3,
            Act::VisNext => self.visual_click(),
            Act::VisOpen => self.visual_twice(),
            Act::TimeNext => {
                let on = self.p.borrow().remaining;
                self.set_time_mode(!on)
            }
            Act::Say(text) => self.flash(text, 1500),
            Act::Menu(rows) => self.script_menu(rows),
            Act::Drag(place) => {
                if let Some(e) = e {
                    match place {
                        Place::Small => self.drag_small(e),
                        _ => self.begin_drag(i(place), e),
                    }
                }
            }
            Act::Shade(place) => {
                self.end_drag();
                let own = self.with_modern(|s| s.wal().is_some_and(|s| s.shade(place))) == Some(true);
                if own {
                    self.modern_acts(None)
                } else if place != Place::Small {
                    self.shade(i(place))
                }
            }
            Act::Mute => self.toggle_mute(),
            Act::Look(k) => {
                self.set_visual(k);
                self.flash(visual::NAMES[k % visual::NAMES.len()], 1500)
            }
            Act::LookMenu => self.visual_menu(),
            Act::Pick(row) => self.playlist.select(row),
            Act::Play(row) => self.play_row(row, false),
            Act::RowMenu => self.song_menu(self.playlist.selected(), false),
            Act::Leave => {
                self.close_player();
                let (a, turn) = (Rc::downgrade(self), self.modern.turn.get());
                glib::timeout_add_local_once(Duration::from_millis(700), move || {
                    if let Some(a) = a.upgrade().filter(|a| a.modern.turn.get() == turn) {
                        a.wear_again()
                    }
                });
            }
            Act::Show(on) => self.show_small(on),
            Act::Moved(place, dx, dy) => {
                let z = self.modern.base.get() as f64 / 275.;
                let w = if place == Place::Small { self.small_window() } else { Some(&self.windows[i(place)]) };
                if let Some(w) = w {
                    let (x, y) = w.position();
                    w.move_(x + (dx * z).round() as i32, y + (dy * z).round() as i32)
                }
            }
            Act::Resized(place) => {
                self.modern.pics.borrow_mut().remove(&place);
                self.fit_modern();
                self.on_screen(place)
            }
        }
    }
    /// A .wmz that closed the player starts afresh, or it would close it again at the next click.
    fn wear_again(self: &Rc<Self>) {
        let now = self.wmz_now();
        self.with_modern(|s| {
            if let Skin::Wmz(s) = s {
                let (kept, screen) = (s.kept.clone(), s.screen);
                s.wear(now, kept, screen);
            }
        });
        self.modern.pics.borrow_mut().clear();
        self.fit_modern();
        self.modern_acts(None)
    }
    pub(super) fn is_wmz(&self) -> bool {
        self.modern.skin.try_borrow().is_ok_and(|s| matches!(&*s, Some(Skin::Wmz(_))))
    }
    /// Does the skin show the Visualizer's picture itself?
    pub(super) fn modern_visual(&self) -> bool {
        self.modern.vis.get().is_some() && self.is_wmz()
    }
    /// A menu that one of the skin's scripts shows; the script waits for the answer.
    fn script_menu(self: &Rc<Self>, rows: Vec<Item>) {
        fn fill(m: &gtk::Menu, rows: &[Item], said: &Rc<dyn Fn(f64)>, deep: usize) {
            for row in rows.iter().take(200) {
                match row {
                    Item::Line => popup::sep(m),
                    Item::More { label, rows } => {
                        let other = popup::popup();
                        if deep < 7 {
                            fill(&other, rows, said, deep + 1)
                        }
                        popup::sub(m, label, other)
                    }
                    Item::Say { label, off: true, .. } => popup::unavailable(m, label),
                    Item::Say { label, id, check, .. } => {
                        let (said, id) = (said.clone(), *id);
                        popup::check(m, label, *check, move || said(id))
                    }
                }
            }
        }
        let done = Rc::new(Cell::new(false));
        let (a, end) = (self.clone(), done.clone());
        let said: Rc<dyn Fn(f64)> = Rc::new(move |id| {
            if !end.replace(true) {
                a.with_modern(|s| {
                    if let Some(s) = s.wal() {
                        s.touch();
                        s.choose(id)
                    }
                });
                a.modern_acts(None);
                a.modern_tick();
            }
        });
        let m = popup::popup();
        fill(&m, &rows, &said, 0);
        m.connect_hide(move |_| {
            // (the row that was chosen is told just after the menu is gone)
            let said = said.clone();
            glib::timeout_add_local_once(Duration::from_millis(50), move || said(-1.));
        });
        popup::show(m)
    }
    /// The skin's colour themes, when it has several.
    pub(super) fn modern_themes(self: &Rc<Self>) -> Option<gtk::Menu> {
        let skin = self.modern.skin.borrow();
        let Some(Skin::Wal(skin)) = &*skin else { return None };
        if skin.sets.len() < 2 {
            return None;
        }
        let m = popup::popup();
        for (i, set) in skin.sets.iter().take(200).enumerate() {
            let (a, name) = (self.clone(), set.name.clone());
            let label = if name.is_empty() { "-".to_owned() } else { name.clone() };
            popup::check(&m, &label, i == skin.set, move || {
                a.with_modern(|s| s.wal().map(|s| s.live.keep("theme", name.as_str().into())));
                let skin = a.cfg.borrow().skin.clone();
                a.change_skin(&skin)
            })
        }
        Some(m)
    }
}

#[test]
fn modern_dimensions_and_timer_intervals_stay_bounded() {
    assert_eq!(scaled_size(275., 116., 2.), (550, 232));
    assert_eq!(scaled_size(0., -5., 1.), (1, 1));
    assert_eq!(scaled_size(f64::NAN, f64::INFINITY, 2.), (1, 1));
    assert_eq!(scaled_size(1e9, 1e9, 2.), (16_384, 16_384));
    assert_eq!(modern_wait_ms(true, false, 500.), 33);
    assert_eq!(modern_wait_ms(false, true, 500.), 70);
    assert_eq!(modern_wait_ms(false, false, 500.), 200);
    assert_eq!(modern_wait_ms(false, false, -50.), 15);
    assert_eq!(modern_wait_ms(false, false, f64::NAN), 200);
    assert_eq!(modern_wait_ms(false, true, f64::INFINITY), 70);
}
