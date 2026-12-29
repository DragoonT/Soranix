//! The frame of the small windows ("About", "Queue", questions, choosing a file): drawn like the
//! player's own windows, in place of the bar the system puts on top.
use super::*;
use gtk::gdk::{Cursor, EventMask, WindowEdge};
use gtk::glib::Propagation;

/// The bar on top, and the frame around everything else.
const BAR: i32 = 28;
const EDGE: i32 = 14;
/// This near to the end of a window it is taken by its edge.
const GRAB: i32 = 7;
/// The name of the empty room under the bar.
pub(super) const ROOM: &str = "bar";

thread_local! {
    static APP: RefCell<std::rc::Weak<App>> = Default::default();
    static CLOSING: Cell<bool> = const { Cell::new(false) };
}
/// The player whose skin the frames wear.
pub(super) fn known(app: &Rc<App>) {
    APP.with(|a| a.replace(Rc::downgrade(app)));
}
/// Something of the player, for what is drawn outside its own windows.
pub(super) fn with<R>(f: impl FnOnce(&Player) -> R) -> Option<R> {
    let app = APP.with(|a| a.borrow().upgrade())?;
    let p = app.p.try_borrow().ok()?;
    Some(f(&p))
}
/// The edge or corner at a place in a window, with how its cursor is called.
fn edge((x, y): (i32, i32), (w, h): (i32, i32)) -> Option<(WindowEdge, &'static str)> {
    // (corners are easier to hit than one pixel)
    let near = |at: i32, by: i32| at < by;
    let side = near(x, GRAB) || near(y, GRAB) || near(w - x, GRAB + 1) || near(h - y, GRAB + 1);
    if !side {
        return None;
    }
    let (left, right) = (near(x, 2 * GRAB), near(w - x, 2 * GRAB));
    let (top, bottom) = (near(y, 2 * GRAB), near(h - y, 2 * GRAB));
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => (WindowEdge::NorthWest, "nw-resize"),
        (_, true, true, _) => (WindowEdge::NorthEast, "ne-resize"),
        (true, _, _, true) => (WindowEdge::SouthWest, "sw-resize"),
        (_, true, _, true) => (WindowEdge::SouthEast, "se-resize"),
        (true, ..) => (WindowEdge::West, "w-resize"),
        (_, true, ..) => (WindowEdge::East, "e-resize"),
        (_, _, true, _) => (WindowEdge::North, "n-resize"),
        _ => (WindowEdge::South, "s-resize"),
    })
}
/// The empty room under the bar: the first thing in a window with our frame.
pub(super) fn room(area: &gtk::Box) {
    area.set_border_width(EDGE as u32);
    let room = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    room.set_widget_name(ROOM);
    // (`ui::frame` draws up to 275 pixels like the player itself)
    room.set_size_request(280, BAR - EDGE + 4);
    room.show();
    area.pack_start(&room, false, false, 0);
    area.reorder_child(&room, 0);
}
/// The right and the lower side, of an edge that is made of them only.
fn own_sides(edge: gtk::gdk::WindowEdge) -> Option<(bool, bool)> {
    use gtk::gdk::WindowEdge::*;
    match edge {
        East => Some((true, false)),
        South => Some((false, true)),
        SouthEast => Some((true, true)),
        _ => None,
    }
}
/// The buttons of a question stand clear of the frame and its corner, and of what is above them.
fn answers(d: &gtk::Dialog) {
    use gtk::ResponseType::*;
    let row = [Accept, Cancel, Close, No].into_iter().find_map(|r| d.widget_for_response(r)?.parent());
    if let Some(row) = row.and_downcast::<gtk::ButtonBox>() {
        row.set_border_width(0);
        row.set_margin_top(10);
        row.set_margin_bottom(8);
        row.set_margin_end(4);
        row.set_spacing(8)
    }
}
/// Takes the system's bar off a window that isn't shown yet, and puts ours on.
pub(super) fn wear(d: &impl IsA<gtk::Dialog>) {
    let d = d.upcast_ref::<gtk::Dialog>();
    room(&d.content_area());
    answers(d);
    frame(d.upcast_ref());
}
pub(super) fn frame(d: &gtk::Window) {
    framed(d, None)
}
/// Draws a frame: its title, its size, and whether it is in front and about to be closed.
type Frame = fn(&gtk::cairo::Context, &str, (i32, i32), [bool; 2]);
/// The same, but without a skin the window has a frame of its own.
pub(super) fn slim(d: &gtk::Window, own: Frame) {
    framed(d, Some(own))
}
fn framed(d: &gtk::Window, own: Option<Frame>) {
    d.set_decorated(false);
    d.set_widget_name("native");
    d.connect_map(|w| {
        let size = (w.allocated_width().max(w.size().0), w.allocated_height().max(w.size().1));
        fit_window(w, w.position(), size);
    });
    d.connect_draw(move |d, c| {
        let (w, h) = (d.allocated_width(), d.allocated_height());
        gtk::render_background(&d.style_context(), c, 0., 0., w as f64, h as f64);
        if let Some(app) = APP.with(|a| a.borrow().upgrade()) {
            let title = d.title().unwrap_or_default().to_uppercase();
            let title = short(c, &title, w as f64 - 80.);
            if let Ok(p) = app.p.try_borrow() {
                let _ = c.save();
                let state = [d.is_active(), CLOSING.with(Cell::get)];
                match own.filter(|_| p.classic) {
                    Some(own) => own(c, &title, (w, h), state),
                    None => ui::frame(&p, c, &title, (w, h), state),
                }
                let _ = c.restore();
            }
        }
        if let Some(child) = d.child() {
            d.propagate_draw(&child, c)
        }
        Propagation::Stop
    });
    d.connect_key_press_event(|d, e| {
        // (a question is answered first)
        let app = APP.with(|a| a.borrow().upgrade()).filter(|_| !d.is_modal());
        match app {
            Some(a) if e.keyval() == gtk::gdk::keys::constants::F1 => {
                a.guide(None);
                Propagation::Stop
            }
            _ => Propagation::Proceed,
        }
    });
    d.add_events(
        EventMask::BUTTON_RELEASE_MASK | EventMask::BUTTON_PRESS_MASK | EventMask::POINTER_MOTION_MASK | EventMask::LEAVE_NOTIFY_MASK,
    );
    let place = |d: &gtk::Window, (x, y): (f64, f64)| {
        let size = (d.allocated_width(), d.allocated_height());
        let close = x as i32 >= size.0 - 26 && (y as i32) < BAR - 4;
        let edge = edge((x as i32, y as i32), size).filter(|_| d.is_resizable() && !close);
        (close, edge)
    };
    // Which sides are being pulled, from where, and the size before.
    type Pull = ((bool, bool), (i32, i32), (i32, i32));
    let pulled: Rc<Cell<Option<Pull>>> = Default::default();
    let pull = pulled.clone();
    d.connect_button_press_event(move |d, e| {
        // (buttons, lists and boxes have windows of their own)
        if e.button() != 1 || e.window() != d.window() {
            return Propagation::Proceed;
        }
        let (x, y) = e.root();
        match place(d, e.position()) {
            (true, _) => {
                // (closed when it is let go, as in the player)
                CLOSING.with(|c| c.set(true));
                d.queue_draw()
            }
            (_, Some((edge, _))) => match own_sides(edge) {
                // (these two sides stick to other windows, as the player's corner does)
                Some(sides) => {
                    let (w, h) = d.size();
                    pull.set(Some((sides, (w - x as i32, h - y as i32), (w, h))))
                }
                None => d.begin_resize_drag(edge, 1, x as i32, y as i32, e.time()),
            },
            _ if (e.position().1 as i32) < BAR => {
                match APP.with(|a| a.borrow().upgrade()) {
                    Some(app) => app.begin_drag_of(d, e),
                    None => d.begin_move_drag(1, x as i32, y as i32, e.time()),
                }
            }
            _ => return Propagation::Proceed,
        }
        Propagation::Stop
    });
    let pull = pulled.clone();
    d.connect_button_release_event(move |d, e| {
        pull.take();
        if let Some(app) = APP.with(|a| a.borrow().upgrade()) {
            app.end_drag()
        }
        if CLOSING.with(|c| c.replace(false)) {
            d.queue_draw();
            if e.window() == d.window() && place(d, e.position()).0 {
                d.close()
            }
        }
        Propagation::Proceed
    });
    d.connect_is_active_notify(|d| d.queue_draw());
    let point = |d: &gtk::Window, name: Option<&str>| {
        if let Some(w) = d.window() {
            let cursor = name.and_then(|n| Cursor::from_name(&w.display(), n));
            w.set_cursor(cursor.as_ref())
        }
    };
    d.connect_motion_notify_event(move |d, e| {
        if e.state().contains(gtk::gdk::ModifierType::BUTTON1_MASK) && e.window() == d.window() {
            if let Some(app) = APP.with(|a| a.borrow().upgrade()) {
                if let Some(((wide, high), from, (w, h))) = pulled.get() {
                    let (x, y) = e.root();
                    let to = (
                        if wide { x as i32 + from.0 } else { w },
                        if high { y as i32 + from.1 } else { h },
                    );
                    let (w, h) = app.snap_size_of(d, to.0, to.1);
                    // (a side that isn't pulled stays)
                    d.resize(
                        if wide { w } else { to.0 }.max(1),
                        if high { h } else { to.1 }.max(1),
                    );
                    return Propagation::Stop;
                }
                if app.move_drag(e.root()) {
                    return Propagation::Stop;
                }
            }
        }
        let edge = place(d, e.position()).1.filter(|_| e.window() == d.window());
        point(d, edge.map(|e| e.1));
        Propagation::Proceed
    });
    d.connect_leave_notify_event(move |d, _| {
        point(d, None);
        Propagation::Proceed
    });
}
/// A title that fits between the ends of the bar.
fn short(c: &gtk::cairo::Context, title: &str, room: f64) -> String {
    let fits = |t: &str| skin::Words::new(c, t, 14., true).width <= room;
    if fits(title) {
        return title.to_owned();
    }
    let mut letters: Vec<char> = title.chars().collect();
    while letters.pop().is_some() {
        let less = letters.iter().collect::<String>();
        let less = format!("{}…", less.trim_end());
        if fits(&less) {
            return less;
        }
    }
    String::new()
}
#[test]
fn windows_are_taken_by_their_edges() {
    let at = |x, y| edge((x, y), (400, 300)).map(|e| e.1);
    assert_eq!(at(200, 150), None);
    assert_eq!(at(200, 15), None, "the bar moves the window");
    assert_eq!(at(2, 150), Some("w-resize"));
    assert_eq!(at(398, 150), Some("e-resize"));
    assert_eq!(at(200, 1), Some("n-resize"));
    assert_eq!(at(200, 299), Some("s-resize"));
    assert_eq!(at(10, 2), Some("nw-resize"));
    assert_eq!(at(399, 290), Some("se-resize"));
}
