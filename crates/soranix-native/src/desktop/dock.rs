// Window docking and title-bar dragging.
use super::*;
#[derive(Clone, Copy, Debug)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
impl Rect {
    fn touches(self, b: Self) -> bool {
        let a = self;
        let overlap = |a: i32, w: i32, b: i32, h: i32| (a + w).min(b + h) - a.max(b) > 2;
        let near =
            |a: i32, w: i32, b: i32, h: i32| (a + w - b).abs() <= 2 || (b + h - a).abs() <= 2;
        near(a.x, a.w, b.x, b.w) && overlap(a.y, a.h, b.y, b.h)
            || near(a.y, a.h, b.y, b.h) && overlap(a.x, a.w, b.x, b.w)
    }
}
fn group(i: usize, rects: &[(usize, Rect)]) -> Vec<usize> {
    let mut members = vec![i];
    if i == 0 {
        let mut n = 0;
        while n < members.len() {
            if let Some((_, r)) = rects.iter().find(|(j, _)| *j == members[n]) {
                for &(j, b) in rects {
                    if !members.contains(&j) && r.touches(b) {
                        members.push(j);
                    }
                }
            }
            n += 1;
        }
    }
    members
}
/// The windows that hang below window `i`, directly or in a chain, or stand to its right.
fn hanging(i: usize, rects: &[(usize, Rect)], below: bool) -> Vec<usize> {
    let mut found = vec![i];
    let mut n = 0;
    while n < found.len() {
        if let Some((_, r)) = rects.iter().find(|(j, _)| *j == found[n]) {
            for &(j, b) in rects {
                let next = if below {
                    (b.y - r.y - r.h).abs() <= 6 && (r.x + r.w).min(b.x + b.w) - r.x.max(b.x) > 2
                } else {
                    (b.x - r.x - r.w).abs() <= 12 && (r.y + r.h).min(b.y + b.h) - r.y.max(b.y) > 2
                };
                if next && !found.contains(&j) {
                    found.push(j)
                }
            }
        }
        n += 1;
    }
    found.remove(0);
    found
}
/// Windows that move along when one changes its size: where they are, below, to the right.
pub(super) struct Docked(Vec<(usize, i32, i32, bool, bool)>);
fn snap(v: i32, candidates: &[i32]) -> i32 {
    candidates
        .iter()
        .find(|&&c| (v - c).abs() < 10)
        .copied()
        .unwrap_or(v)
}
pub struct Drag {
    /// The one that was taken.
    window: gtk::Window,
    origin: (i32, i32),
    members: Vec<(usize, Rect)>,
    xs: Vec<i32>,
    ys: Vec<i32>,
    top: i32,
}
/// The comments window and MilkDrop, which dock like the player's own; and a window that only
/// sticks to them.
const COMMENTS: usize = 100;
const MILK: usize = 103;
const OTHER: usize = 101;
impl App {
    /// The window of a number in `rects`.
    fn docking(&self, i: usize) -> Option<&gtk::Window> {
        match i {
            COMMENTS => self.now.comments.get(),
            MILK => self.milk_window(),
            modern::SMALL => self.small_window(),
            _ => self.windows.get(i),
        }
    }
    fn rects(&self) -> Vec<(usize, Rect)> {
        (0..self.windows.len())
            .chain([COMMENTS, MILK, modern::SMALL])
            .filter_map(|i| Some((i, self.docking(i)?)))
            .filter(|(_, w)| w.is_visible())
            .map(|(i, win)| {
                let (x, y) = win.position();
                let (w, h) = win.size();
                (i, Rect { x, y, w, h })
            })
            .collect()
    }
    /// Call before window `i` changes its size, then `follow` with the difference.
    pub(super) fn docked(&self, i: usize) -> Docked {
        let rects = self.rects();
        let (below, right) = (hanging(i, &rects, true), hanging(i, &rects, false));
        Docked(
            rects
                .iter()
                .map(|(j, r)| (*j, r.x, r.y, below.contains(j), right.contains(j)))
                .filter(|v| v.3 || v.4)
                .collect(),
        )
    }
    pub(super) fn follow(&self, docked: &Docked, dw: i32, dh: i32) {
        for &(j, x, y, below, right) in &docked.0 {
            let to = (
                x + if right { dw } else { 0 },
                y + if below { dh } else { 0 },
            );
            if to != (x, y) {
                if let Some(w) = self.docking(j) {
                    w.move_(to.0, to.1)
                }
            }
        }
    }
    pub fn begin_drag(&self, i: usize, e: &gtk::gdk::EventButton) {
        self.take(i, &self.windows[i], e)
    }
    /// The same for a window with a frame of ours (bars.rs): it sticks to the others too.
    pub(super) fn begin_drag_of(&self, w: &gtk::Window, e: &gtk::gdk::EventButton) {
        let own = [COMMENTS, MILK].into_iter().find(|i| self.docking(*i) == Some(w));
        self.take(own.unwrap_or(OTHER), w, e)
    }
    pub(super) fn drag_small(&self, e: &gtk::gdk::EventButton) {
        if let Some(w) = self.small_window() {
            self.take(modern::SMALL, w, e)
        }
    }
    pub(super) fn end_drag(&self) {
        self.drag.take();
    }
    fn take(&self, i: usize, window: &gtk::Window, e: &gtk::gdk::EventButton) {
        let (rx, ry) = e.root();
        let d = window.display();
        if d.type_().name().contains("Wayland") {
            window.begin_move_drag(1, rx as i32, ry as i32, e.time());
            return;
        }
        let mut rects = self.rects();
        if i == OTHER {
            let ((x, y), (w, h)) = (window.position(), window.size());
            rects.push((i, Rect { x, y, w, h }))
        }
        // (a Windows Media Player skin has its own shape: that player moves alone)
        let alone = i == 0 && self.is_wmz();
        let ids = if alone { vec![0] } else { group(i, &rects) };
        let members: Vec<_> = rects
            .iter()
            .copied()
            .filter(|(j, _)| ids.contains(j))
            .collect();
        let Some(x) = members.iter().map(|(_, r)| r.x).min() else {
            return;
        };
        let y = members.iter().map(|(_, r)| r.y).min().unwrap();
        let w = members.iter().map(|(_, r)| r.x + r.w).max().unwrap() - x;
        let h = members.iter().map(|(_, r)| r.y + r.h).max().unwrap() - y;
        let (mut xs, mut ys, mut top) = (vec![], vec![], 0);
        for n in 0..d.n_monitors() {
            if let Some(m) = d.monitor(n) {
                let r = m.workarea();
                top = top.min(r.y());
                xs.extend([r.x(), r.x() + r.width() - w]);
                ys.extend([r.y(), r.y() + r.height() - h]);
            }
        }
        for (j, b) in rects {
            if !ids.contains(&j) {
                xs.extend([b.x, b.x + b.w, b.x - w, b.x + b.w - w]);
                ys.extend([b.y, b.y + b.h, b.y - h, b.y + b.h - h]);
            }
        }
        self.drag.replace(Some(Drag {
            window: window.clone(),
            origin: (rx as i32, ry as i32),
            members,
            xs: xs.iter().map(|v| v - x).collect(),
            ys: ys.iter().map(|v| v - y).collect(),
            top: top - y,
        }));
    }
    pub fn move_drag(&self, root: (f64, f64)) -> bool {
        let drag = self.drag.borrow();
        let Some(d) = drag.as_ref() else { return false };
        let dx = snap(root.0 as i32 - d.origin.0, &d.xs);
        let dy = snap(root.1 as i32 - d.origin.1, &d.ys).max(d.top);
        for (i, r) in &d.members {
            let own = Some(&d.window).filter(|_| *i == OTHER);
            if let Some(w) = own.or_else(|| self.docking(*i)) {
                w.move_(r.x + dx, r.y + dy)
            }
        }
        true
    }
    pub fn snap_size(&self, i: usize, w: i32, h: i32) -> (i32, i32) {
        self.snap_size_of(&self.windows[i], w, h)
    }
    pub(super) fn snap_size_of(&self, window: &gtk::Window, w: i32, h: i32) -> (i32, i32) {
        let (x, y) = window.position();
        let mut xs = vec![];
        let mut ys = vec![];
        for (j, r) in self.rects() {
            if self.docking(j) != Some(window) {
                xs.extend([r.x, r.x + r.w]);
                ys.extend([r.y, r.y + r.h]);
            }
        }
        let d = window.display();
        for n in 0..d.n_monitors() {
            if let Some(m) = d.monitor(n) {
                let r = m.workarea();
                xs.push(r.x() + r.width());
                ys.push(r.y() + r.height());
            }
        }
        (snap(x + w, &xs) - x, snap(y + h, &ys) - y)
    }
    pub fn shade(&self, i: usize) {
        let view = &self.views[i];
        let win = &self.windows[i];
        let width = view.width_request();
        let docked = self.docked(i);
        let before = view.height_request();
        let mut states = self.rolls.borrow_mut();
        let height = if let Some((height, widgets)) = states.remove(&i) {
            for w in widgets {
                w.show();
            }
            height
        } else {
            let fixed = if i == 6 {
                self.panels.borrow()[&6].fixed.clone()
            } else {
                win.child().unwrap().downcast::<gtk::Fixed>().unwrap()
            };
            let widgets: Vec<_> = fixed
                .children()
                .into_iter()
                .filter(|w| w != view && w.is_visible())
                .collect();
            for w in &widgets {
                w.hide();
            }
            states.insert(i, (view.height_request(), widgets));
            if i == 0 {
                self.strip_height(width)
            } else {
                self.bar_height(i)
            }
        };
        if i == 0 {
            self.p.borrow_mut().shaded = states.contains_key(&0);
        }
        drop(states);
        if matches!(i, 0 | 4) && self.is_modern() {
            // (rolled up it has the classic strip, open the skin's own size)
            return self.fit_modern();
        }
        view.set_size_request(width, height);
        win.resize(width, height);
        self.follow(&docked, 0, height - before);
        view.queue_draw();
        if matches!(i, 0 | 4) {
            self.apply_window_shapes();
        }
        if i == 2 && !self.rolls.borrow().contains_key(&2) {
            // (the skin may have changed in the meantime)
            self.resize_panel(2, width, height)
        }
    }
    /// The windows of the player that stick to it.
    pub(super) fn stuck_to_player(&self) -> Vec<usize> {
        let mut all = group(0, &self.rects());
        all.retain(|i| (1..self.windows.len()).contains(i));
        all
    }
    /// How high the rolled-up player is.
    pub(super) fn strip_height(&self, width: i32) -> i32 {
        let high = if self.p.borrow().small_look() { super::classic::MINI } else { 14 };
        width * high / 275
    }
    /// The rolled-up player got another look.
    pub(super) fn fit_strip(&self) {
        if self.is_modern() || !self.p.borrow().shaded {
            return;
        }
        let view = &self.views[0];
        let (w, h) = (view.width_request(), self.strip_height(view.width_request()));
        if view.height_request() != h {
            view.set_size_request(w, h);
            self.windows[0].resize(w, h)
        }
        view.queue_draw();
        self.apply_window_shapes()
    }
    /// How high a rolled-up window is. On a skin all have the player's height.
    fn bar_height(&self, i: usize) -> i32 {
        if self.p.borrow().classic {
            ui::BARS[i]
        } else {
            28
        }
    }
}
#[test]
fn only_player_moves_connected_chain() {
    let rects = [
        (
            0,
            Rect {
                x: 0,
                y: 0,
                w: 100,
                h: 50,
            },
        ),
        (
            1,
            Rect {
                x: 102,
                y: 0,
                w: 90,
                h: 50,
            },
        ),
        (
            2,
            Rect {
                x: 192,
                y: 0,
                w: 60,
                h: 50,
            },
        ),
        (
            3,
            Rect {
                x: 252,
                y: 50,
                w: 50,
                h: 50,
            },
        ),
    ];
    assert_eq!(group(0, &rects), [0, 1, 2]);
    assert_eq!(group(1, &rects), [1]);
    assert_eq!(snap(91, &[100]), 100);
    assert_eq!(snap(90, &[100]), 90);
}
#[test]
fn windows_below_and_beside_follow_a_size_change() {
    let at = |x, y, w, h| Rect { x, y, w, h };
    // The player, the equalizer under it, the playlist under that, the library beside them.
    let rects = [
        (0, at(0, 0, 550, 232)),
        (4, at(0, 238, 550, 232)),
        (2, at(0, 470, 550, 300)),
        (3, at(562, 0, 720, 470)),
        (5, at(2000, 232, 300, 300)),
    ];
    assert_eq!(hanging(0, &rects, true), [4, 2]);
    assert_eq!(hanging(4, &rects, true), [2]);
    assert_eq!(hanging(0, &rects, false), [3]);
    assert!(hanging(2, &rects, true).is_empty());
}
