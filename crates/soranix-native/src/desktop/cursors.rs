//! The skin's own mouse cursors on the windows (Settings > Look, off at first). A part the skin has
//! none for keeps the usual one, and so do the corners and boxes that have a cursor of their own.
use super::controls::{Button, Grab};
use super::*;
use gtk::gdk;
use skin::cursor::Film;
use std::collections::HashMap;

/// The pictures of a cursor as the system takes them, with their times.
type Shown = Rc<Vec<(gdk::Cursor, u64)>>;
#[derive(Default)]
pub(super) struct Cursors {
    /// Those of the skin that is worn, made when they are needed.
    made: RefCell<HashMap<&'static str, Option<Shown>>>,
    /// The window and the names whose cursor shows now.
    now: Cell<Option<(usize, &'static [&'static str])>>,
    /// Counts the changes: a moving cursor stops when another one comes.
    turn: Cell<u64>,
}
/// The names for a place, the best one first. `bar`: in the title bar; `song`: on the moving
/// title of the song; `small`: the player is rolled up or in mini mode.
fn names(window: usize, small: bool, button: Button, grab: Grab, bar: bool, song: bool) -> &'static [&'static str] {
    match (window, button) {
        (0, _) if small => match (button, grab) {
            (Button::Minimize, _) => &["wsmin", "min", "wsnormal", "titlebar", "normal"],
            (Button::Shade | Button::Mini, _) => &["wswinbut", "winbut", "wsnormal", "titlebar", "normal"],
            (Button::Close, _) => &["wsclose", "close", "wsnormal", "titlebar", "normal"],
            (_, Grab::Seek) => &["wsposbar", "wsnormal", "titlebar", "normal"],
            _ => &["wsnormal", "titlebar", "normal"],
        },
        (0, Button::Menu) => &["mainmenu", "titlebar", "normal"],
        (0, Button::Minimize | Button::Mini) => &["min", "titlebar", "normal"],
        (0, Button::Shade) => &["winbut", "titlebar", "normal"],
        (0, Button::Close) => &["close", "titlebar", "normal"],
        (0, _) if bar => &["titlebar", "normal"],
        (0, _) => match grab {
            Grab::Seek => &["posbar", "normal"],
            Grab::Volume | Grab::Balance => &["volbal", "volbar", "normal"],
            _ if song => &["songname", "normal"],
            _ => &["normal"],
        },
        (4, Button::Close) => &["eqclose", "close", "eqtitle", "titlebar", "eqnormal", "normal"],
        (4, _) if bar => &["eqtitle", "titlebar", "eqnormal", "normal"],
        (4, _) if matches!(grab, Grab::Band(_)) => &["eqslid", "eqnormal", "normal"],
        (4, _) => &["eqnormal", "normal"],
        (_, Button::Close) => &["pclose", "close", "ptbar", "titlebar", "pnormal", "normal"],
        (_, Button::Shade) => &["pwinbut", "winbut", "ptbar", "titlebar", "pnormal", "normal"],
        _ if bar => &["ptbar", "titlebar", "pnormal", "normal"],
        _ => &["pnormal", "normal"],
    }
}
fn made(film: Film, display: &gdk::Display) -> Shown {
    let one = |(shape, ms): (skin::cursor::Shape, u64)| {
        let (w, h) = (shape.pic.w, shape.pic.h);
        let bytes = glib::Bytes::from_owned(shape.pic.px);
        let rgb = gtk::gdk_pixbuf::Colorspace::Rgb;
        let pic = gtk::gdk_pixbuf::Pixbuf::from_bytes(&bytes, rgb, true, 8, w, h, w * 4);
        (gdk::Cursor::from_pixbuf(display, &pic, shape.hot.0, shape.hot.1), ms)
    };
    Rc::new(film.into_iter().map(one).collect())
}
impl App {
    /// The first of these cursors that the skin has.
    fn skin_cursor(&self, names: &[&'static str], display: &gdk::Display) -> Option<Shown> {
        names.iter().find_map(|name| {
            let mut all = self.cursors.made.borrow_mut();
            let film = || self.p.borrow().art.cursors.get(*name).and_then(|b| skin::cursor::read(b));
            all.entry(*name)
                .or_insert_with(|| film().map(|f| made(f, display)))
                .clone()
        })
    }
    /// A window's own picture area, before anything else listens to its mouse.
    pub(super) fn cursors_listen(self: &Rc<Self>, i: usize, v: &gtk::DrawingArea) {
        let a = Rc::downgrade(self);
        v.connect_motion_notify_event(move |_, e| {
            if let Some(a) = a.upgrade().filter(|a| a.cfg.borrow().skin_cursors) {
                if !e.state().contains(gdk::ModifierType::BUTTON1_MASK) {
                    a.cursor_moves(i, e.position())
                }
            }
            glib::Propagation::Proceed
        });
        let a = Rc::downgrade(self);
        v.connect_leave_notify_event(move |_, _| {
            if let Some(a) = a.upgrade() {
                a.cursors.now.set(None);
                a.cursors.turn.set(a.cursors.turn.get() + 1)
            }
            glib::Propagation::Proceed
        });
        let a = Rc::downgrade(self);
        self.windows[i].connect_map(move |_| {
            if let Some(a) = a.upgrade().filter(|a| a.cfg.borrow().skin_cursors) {
                a.wear_cursor(i)
            }
        });
    }
    fn cursor_moves(self: &Rc<Self>, i: usize, at: (f64, f64)) {
        if self.modern_place(i).is_some() {
            return;
        }
        let (x, y) = match i {
            0 => self.on_player(at),
            _ => ((at.0 / 2.).floor() as i32, (at.1 / 2.).floor() as i32),
        };
        let button = if i == 0 { self.button_here(0, x, y) } else { self.bar_at(i, x, y) };
        let small = i == 0 && (self.p.borrow().shaded || self.p.borrow().mini_bar());
        let song = i == 0 && (111..=265).contains(&x) && (24..=36).contains(&y);
        let names = names(i, small, button, self.grab_at(i, x, y), y < ui::BARS[i] / 2, song);
        if self.cursors.now.replace(Some((i, names))) == Some((i, names)) {
            return;
        }
        let turn = self.cursors.turn.get() + 1;
        self.cursors.turn.set(turn);
        let Some(w) = self.views[i].window() else { return };
        let film = self.skin_cursor(names, &w.display());
        w.set_cursor(film.as_ref().and_then(|f| f.first()).map(|f| &f.0));
        if let Some(film) = film.filter(|f| f.len() > 1) {
            self.cursor_goes_on(w, film, 0, turn)
        }
    }
    /// The next picture of a moving cursor, as long as the mouse is there.
    fn cursor_goes_on(self: &Rc<Self>, w: gdk::Window, film: Shown, step: usize, turn: u64) {
        let a = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(film[step].1), move || {
            if let Some(a) = a.upgrade().filter(|a| a.cursors.turn.get() == turn) {
                let next = (step + 1) % film.len();
                w.set_cursor(Some(&film[next].0));
                a.cursor_goes_on(w, film, next, turn)
            }
        });
    }
    /// The corner to resize a window with.
    pub(super) fn grip_cursor(&self, w: &gdk::Window) {
        let film = self.cfg.borrow().skin_cursors.then(|| self.skin_cursor(&["psize", "pwsize"], &w.display()));
        match film.flatten() {
            Some(film) => w.set_cursor(film.first().map(|f| &f.0)),
            None => w.set_cursor(gdk::Cursor::from_name(&w.display(), "se-resize").as_ref()),
        }
    }
    /// The cursor of a whole window: its lists and buttons take it over.
    fn wear_cursor(&self, i: usize) {
        let Some(w) = self.windows[i].window() else { return };
        let on = self.cfg.borrow().skin_cursors && self.modern_place(i).is_none();
        let names = names(i, false, Button::None, Grab::None, false, false);
        let film = on.then(|| self.skin_cursor(names, &w.display())).flatten();
        w.set_cursor(film.as_ref().and_then(|f| f.first()).map(|f| &f.0));
        if let Some(v) = self.views[i].window() {
            v.set_cursor(None)
        }
    }
    /// Another skin, or the setting was changed.
    pub(super) fn wear_cursors(&self) {
        self.cursors.made.borrow_mut().clear();
        self.cursors.now.set(None);
        self.cursors.turn.set(self.cursors.turn.get() + 1);
        for i in 0..self.views.len() {
            if self.cfg.borrow().skin_cursors {
                self.views[i].add_events(gdk::EventMask::POINTER_MOTION_MASK | gdk::EventMask::LEAVE_NOTIFY_MASK)
            }
            self.wear_cursor(i)
        }
    }
    pub(super) fn turn_cursors(&self) {
        let on = !self.cfg.borrow().skin_cursors;
        self.cfg.borrow_mut().skin_cursors = on;
        self.wear_cursors();
        let none = self.p.borrow().art.cursors.is_empty();
        self.flash(
            match (on, none) {
                (false, _) => "CURSORS: THE USUAL ONES",
                (true, true) => "THIS SKIN HAS NO CURSORS OF ITS OWN",
                (true, false) => "CURSORS: THE SKIN'S OWN",
            },
            2500,
        )
    }
}
#[test]
fn every_part_has_its_cursor() {
    let at = |w, small, b, g, bar| names(w, small, b, g, bar, false)[0];
    assert_eq!(at(0, false, Button::None, Grab::None, false), "normal");
    assert_eq!(at(0, false, Button::Close, Grab::None, true), "close");
    assert_eq!(at(0, true, Button::Close, Grab::None, true), "wsclose");
    assert_eq!(at(0, false, Button::None, Grab::Seek, false), "posbar");
    assert_eq!(at(4, false, Button::None, Grab::Band(3), false), "eqslid");
    assert_eq!(at(2, false, Button::None, Grab::None, true), "ptbar");
    assert_eq!(at(6, false, Button::None, Grab::None, false), "pnormal");
    assert_eq!(names(0, false, Button::None, Grab::None, false, true)[0], "songname");
    // Every name that is asked for is also taken out of a skin's file.
    for w in 0..7 {
        for b in [Button::None, Button::Menu, Button::Minimize, Button::Shade, Button::Close] {
            for g in [Grab::None, Grab::Seek, Grab::Volume, Grab::Band(0)] {
                for bits in 0..8 {
                    let all = names(w, bits & 1 > 0, b, g, bits & 2 > 0, bits & 4 > 0);
                    assert!(all.iter().all(|n| skin::cursor::NAMES.contains(n)), "{all:?}")
                }
            }
        }
    }
}
/// The skins that come with Soranix: every cursor in them can be read.
#[test]
fn the_cursors_of_our_own_skins() {
    for (name, wanted) in [("Classic", 8), ("Nucleo NLog", 20)] {
        let art = skin::wear(name, true).unwrap();
        assert!(art.cursors.len() >= wanted, "{name}: {}", art.cursors.len());
        for (n, b) in &art.cursors {
            let film = skin::cursor::read(b).unwrap_or_else(|| panic!("{name}: {n}"));
            assert!(film.iter().all(|(s, _)| s.pic.px.chunks(4).any(|p| p[3] > 0)), "{name}: {n} can't be seen");
            if let Ok(dir) = std::env::var("SORANIX_CURSORS_TO") {
                let s = &film[0].0;
                let at = format!("{dir}/{name}-{n}.png");
                image::save_buffer(at, &s.pic.px, s.pic.w as u32, s.pic.h as u32, image::ColorType::Rgba8).unwrap()
            }
        }
    }
}
