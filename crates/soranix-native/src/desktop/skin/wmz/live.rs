//! A skin that is worn: its windows on the screen, the mouse on them, and what goes by itself.
//! What it wants from Soranix goes into `acts`; the desktop carries that out afterwards.
use super::{draw::Look, *};
use crate::desktop::skin::{picture::round, wal::live::Again};
use std::hash::{DefaultHasher, Hash, Hasher};

/// Where a window of the skin is on the screen. Only what is painted counts, not the empty room
/// some skins keep around it for a drawer.
pub struct Win {
    pub place: Place,
    x: f64,
    y: f64,
    pub w: f64,
    pub h: f64,
    /// A window bigger than a player ever was is shown smaller.
    pub k: f64,
    /// The pieces that are there; `None` for a plain rectangle.
    pub rects: Option<Vec<[i32; 4]>>,
    sig: u64,
    pub(super) shape: Option<u64>,
    shaped: f64,
    hot: Option<usize>,
    held: Option<usize>,
    /// The handle of a list's scrollbar is held: which list, from where, its first row then.
    roll: Option<(usize, f64, usize)>,
    tap: Option<(usize, f64, f64)>,
    /// The visual was clicked: that counts when no second click comes.
    tapped: Option<(usize, f64)>,
}
fn presses(tag: &str) -> bool {
    matches!(tag, "button" | "buttonelement")
}
fn slides(tag: &str) -> bool {
    matches!(tag, "slider" | "customslider")
}
fn screen(tag: &str) -> bool {
    matches!(tag, "effects" | "video")
}
impl Wmz {
    pub fn win(&self, place: Place) -> Option<&Win> {
        self.views.iter().flatten().filter_map(|v| v.win.as_ref()).find(|w| w.place == place)
    }
    fn view_in(&self, place: Place) -> Option<usize> {
        self.views.iter().position(|v| v.as_ref().and_then(|v| v.win.as_ref()).is_some_and(|w| w.place == place))
    }
    fn window(&mut self, v: usize) -> &mut Win {
        self.view(v).win.as_mut().expect("a window with a place")
    }
    pub(super) fn put_in(&mut self, v: usize, place: Place) {
        for v in self.views.iter_mut().flatten().filter(|v| v.win.as_ref().is_some_and(|w| w.place == place)) {
            v.win = None
        }
        let win = Win {
            place,
            x: 0.,
            y: 0.,
            w: 1.,
            h: 1.,
            k: 1.,
            rects: None,
            sig: 0,
            shape: None,
            shaped: f64::MIN,
            hot: None,
            held: None,
            roll: None,
            tap: None,
            tapped: None,
        };
        self.view(v).win = Some(win);
        let around = self.see(v).around;
        self.fit(v, around, true);
        self.view(v).dirty = true
    }
    /// A drawer that opens makes the window bigger, and what was there already stays where it is.
    fn fit(&mut self, v: usize, around: Option<[i32; 4]>, first: bool) {
        let Some([mut x, mut y, mut w, mut h]) = around.map(|b| b.map(f64::from)) else { return };
        let (vw, vh) = (self.view(v).w, self.view(v).h);
        let win = self.window(v);
        if !first {
            let x1 = vw.min((x + w).max(win.x + win.w));
            let y1 = vh.min((y + h).max(win.y + win.h));
            (x, y) = (x.min(win.x), y.min(win.y));
            (w, h) = (x1 - x, y1 - y);
            if [x, y, w, h] == [win.x, win.y, win.w, win.h] {
                return;
            }
        }
        let (dx, dy, place) = (x - win.x, y - win.y, win.place);
        (win.x, win.y, win.w, win.h) = (x, y, w, h);
        win.k = if first { (520. / w).min(430. / h).min(1.) } else { win.k.min(1100. / w).min(760. / h) };
        let k = win.k;
        self.view(v).dirty = true;
        if !first {
            self.acts.push(Act::Moved(place, dx * k, dy * k));
            self.acts.push(Act::Resized(place))
        }
    }
    /// You close its second window.
    pub fn close_small(&mut self) {
        if let Some(v) = self.view_in(Place::Small) {
            let id = self.view(v).id.clone();
            self.later("close", &id)
        }
    }
    pub fn touch(&mut self) {
        self.hand = Some(self.now.clock)
    }

    // ---- the mouse

    fn mouse_at(&mut self, v: usize, x: f64, y: f64) {
        let win = self.window(v);
        let at = (round(win.x + x), round(win.y + y));
        self.view(v).mouse = at
    }
    fn below(&mut self, v: usize) -> Option<usize> {
        let ((x, y), o) = (self.view(v).mouse, self.view(v).o);
        self.hit(o, x, y)
    }
    /// Where the mouse is on a thing.
    fn on_it(&mut self, o: usize) -> (f64, f64) {
        let ((x, y), v) = (self.at(o), self.things[o].view);
        let m = self.view(v).mouse;
        (m.0 - x, m.1 - y)
    }
    fn hears(&mut self, o: usize, what: &str) -> bool {
        let (at, v) = (self.on_it(o), self.things[o].view);
        let view = self.view(v);
        (view.src, view.inner) = (Some(o), at);
        self.tell(o, what, &[])
    }
    fn wants(&self, o: usize, what: &str) -> bool {
        self.things[o].a.get(what).is_some_and(|s| !s.is_empty())
    }
    /// Can it be clicked?
    fn alive(&self, o: usize) -> bool {
        match self.things[o].tag.as_str() {
            "text" => self.wants(o, "onclick") || self.wants(o, "onmousedown"),
            "view" | "subview" => self.wants(o, "onclick"),
            t => presses(t) || slides(t),
        }
    }
    fn enter(&mut self, v: usize, o: Option<usize>) {
        let was = std::mem::replace(&mut self.window(v).hot, o);
        if was == o {
            return;
        }
        if let Some(was) = was {
            self.things[was].hover = false;
            self.hears(was, "onmouseout");
        }
        if let Some(o) = o {
            self.things[o].hover = true;
            self.hears(o, "onmouseover");
        }
        self.view(v).dirty = true
    }
    /// Can what is under the mouse be clicked, and what does it say about itself?
    pub fn tip(&mut self, place: Place) -> (bool, String) {
        let Some(o) = self.view_in(place).and_then(|v| self.window(v).hot) else {
            return (false, String::new());
        };
        let mut say = if self.on(o, "down") { text(&self.val(o, "downtooltip")) } else { String::new() };
        for k in ["uptooltip", "tooltip"] {
            if say.is_empty() {
                say = text(&self.val(o, k))
            }
        }
        (self.alive(o) && self.can_press(o), say)
    }
    fn drag_to(&mut self, o: usize, end: bool) {
        let (a, b) = self.ends(o);
        let (x, y) = self.on_it(o);
        let f = if self.things[o].tag == "customslider" {
            match self.film_at(o, x, y) {
                Some(f) => f,
                None if end => self.part(o),
                None => return,
            }
        } else {
            self.slide_at(o, x, y)
        };
        let v = Val::Num(a + (b - a) * f);
        self.things[o].hold = true;
        let was = self.things[o].v.insert("value".into(), v.clone());
        self.dirty(o);
        if !was.is_some_and(|w| w.is(&v)) {
            self.hears(o, "value_onchange");
            self.hears(o, "onpositionchange");
        }
        let v = num(&v);
        match self.things[o].does {
            "volume" => self.volume(v),
            "balance" => self.balance(v),
            "seek" if end => self.seek(v),
            "seek" => {}
            // (one that only shows the time: then it is that what it is for)
            _ if end => {
                let a = self.things[o].a.clone();
                let is = |k: &str| a.get(k).map_or(String::new(), |s| s.to_lowercase());
                let own = ["value_onchange", "onmouseup", "ondragend"].iter().any(|k| self.wants(o, k));
                let set = ["onpositionchange", "onclick"].iter().any(|k| {
                    let s: String = is(k).split_whitespace().collect();
                    s.contains("currentposition=")
                });
                if is("value").contains("currentposition") && !own && !set {
                    self.seek(v)
                }
            }
            _ => {}
        }
        if end {
            let me = &mut self.things[o];
            me.hold = false;
            if !me.does.is_empty() {
                me.v.remove("value");
            }
        }
    }
    fn row(&mut self, o: usize) -> Option<usize> {
        let (y, h) = (self.on_it(o).1, self.row_height(o));
        let i = self.things[o].first + (y / h).floor().max(0.) as usize;
        (i < self.now.rows.len()).then_some(i)
    }
    fn on_bar(&mut self, o: usize) -> bool {
        let (x, w) = (self.on_it(o).0, self.place(o)[2]);
        self.things[o].bar.is_some() && x >= w - 12.
    }
    fn pick(&mut self, i: usize, v: usize) {
        self.now.picked = Rc::new(vec![i]);
        self.acts.push(Act::Pick(i));
        self.view(v).dirty = true
    }
    pub fn mouse_move(&mut self, place: Place, x: f64, y: f64) {
        let Some(v) = self.view_in(place) else { return };
        self.mouse_at(v, x, y);
        if let Some((o, from, first)) = self.window(v).roll {
            let (h, at) = (self.place(o)[3], self.view(v).mouse.1);
            if let Some((handle, last)) = self.things[o].bar {
                let to = first as f64 + (at - from) * last / (h - handle).max(1.);
                self.things[o].first = round(to.clamp(0., last)) as usize;
                self.view(v).dirty = true
            }
            return;
        }
        if let Some(o) = self.window(v).held {
            self.touch();
            let ((x, y), [_, _, w, h]) = (self.on_it(o), self.place(o));
            let over = if self.things[o].tag == "buttonelement" { self.below(v) == Some(o) } else { x >= 0. && y >= 0. && x < w && y < h };
            self.things[o].over = over;
            if slides(&self.things[o].tag) {
                self.drag_to(o, false)
            }
            self.view(v).dirty = true
        } else {
            let o = self.below(v);
            self.enter(v, o)
        }
        if let Some(o) = self.window(v).hot {
            self.hears(o, "onmousemove");
        }
    }
    pub fn mouse_leave(&mut self, place: Place) {
        if let Some(v) = self.view_in(place).filter(|v| self.views[*v].as_ref().and_then(|v| v.win.as_ref()).is_some_and(|w| w.held.is_none())) {
            self.enter(v, None)
        }
    }
    pub fn mouse_down(&mut self, place: Place, x: f64, y: f64) {
        let Some(v) = self.view_in(place) else { return };
        self.mouse_at(v, x, y);
        self.touch();
        let o = self.below(v);
        self.enter(v, o);
        if o.is_some_and(|o| !self.can_press(o)) {
            return;
        }
        if let Some(o) = o.filter(|o| self.alive(*o)) {
            self.window(v).held = Some(o);
            let me = &mut self.things[o];
            (me.down, me.over) = (true, true);
            self.view(v).dirty = true;
            self.hears(o, "onmousedown");
            if slides(&self.things[o].tag) {
                self.hears(o, "ondragbegin");
                self.drag_to(o, false)
            }
            return;
        }
        if let Some(o) = o.filter(|o| self.things[*o].tag == "playlist") {
            if !self.on_bar(o) {
                if let Some(i) = self.row(o) {
                    self.pick(i, v)
                }
                return;
            }
            let (y, h) = (self.on_it(o).1, self.place(o)[3]);
            let (handle, last) = self.things[o].bar.unwrap_or_default();
            let top = (h - handle) * self.things[o].first as f64 / last.max(1.);
            if y < top || y > top + handle {
                let to = (y - handle / 2.) * last / (h - handle).max(1.);
                self.things[o].first = round(to.clamp(0., last)) as usize
            }
            let from = self.view(v).mouse.1;
            self.window(v).roll = Some((o, from, self.things[o].first));
            self.view(v).dirty = true;
            return;
        }
        self.window(v).tap = o.filter(|o| screen(&self.things[*o].tag)).map(|o| (o, x, y));
        if let Some(o) = o {
            self.hears(o, "onmousedown");
        }
        self.acts.push(Act::Drag(place))
    }
    pub fn mouse_up(&mut self, place: Place, x: f64, y: f64) {
        let Some(v) = self.view_in(place) else { return };
        if self.window(v).roll.take().is_some() {
            return;
        }
        let clock = self.now.clock;
        let win = self.window(v);
        let (tap, held) = (win.tap.take(), win.held.take());
        // a click on the visual: what the skin says it does, or else the next look (a drag moves the
        // player, a double-click is something else)
        if let Some((o, _, _)) = tap.filter(|t| held.is_none() && (t.1 - x).abs() + (t.2 - y).abs() < 5.) {
            self.window(v).tapped = Some((o, clock + 260.))
        }
        let Some(o) = held else { return };
        self.mouse_at(v, x, y);
        self.touch();
        self.things[o].down = false;
        self.view(v).dirty = true;
        if slides(&self.things[o].tag) {
            self.drag_to(o, true);
            self.hears(o, "ondragend");
            self.hears(o, "onmouseup");
        } else {
            self.hears(o, "onmouseup");
            if self.things[o].over {
                self.click(o)
            }
        }
        if self.views[v].as_ref().is_some_and(|v| v.win.is_some()) {
            let o = self.below(v);
            self.enter(v, o)
        }
    }
    fn click(&mut self, o: usize) {
        let p = self.things[o].p;
        if self.on(o, "sticky") {
            let down = self.on(o, "down");
            let radio = p.is_some_and(|p| self.on(p, "radio"));
            if !(radio && down) {
                self.put(o, "down", (!down).into())
            }
        }
        let does = self.things[o].does;
        let own = self.things[o].a.get("onclick").map_or(String::new(), |s| s.to_lowercase());
        if !does.is_empty() && !["controls.", "settings.", "returnto"].iter().any(|w| own.contains(w)) {
            self.act(does)
        }
        if !self.hears(o, "onclick") && self.things[o].tag == "buttonelement" {
            if let Some(p) = p {
                self.hears(p, "onclick");
            }
        }
    }
    pub fn mouse_double(&mut self, place: Place, x: f64, y: f64) {
        let Some(v) = self.view_in(place) else { return };
        self.mouse_at(v, x, y);
        self.touch();
        let Some(o) = self.below(v) else { return };
        let tag = self.things[o].tag.clone();
        if tag == "playlist" {
            if let Some(i) = self.row(o).filter(|_| !self.on_bar(o)) {
                self.acts.push(Act::Play(i))
            }
        } else if screen(&tag) {
            let win = self.window(v);
            (win.tap, win.tapped) = (None, None);
            if !self.hears(o, "ondblclick") {
                self.acts.push(Act::VisOpen)
            }
        } else if self.alive(o) && !self.wants(o, "ondblclick") {
            // (a button that is clicked fast is clicked again)
            self.mouse_down(place, x, y)
        } else {
            self.hears(o, "ondblclick");
        }
    }
    pub fn mouse_right(&mut self, place: Place, x: f64, y: f64) {
        let Some(v) = self.view_in(place) else { return };
        self.mouse_at(v, x, y);
        let o = self.below(v);
        let tag = o.map_or(String::new(), |o| self.things[o].tag.clone());
        let row = o.filter(|_| tag == "playlist").and_then(|o| self.row(o));
        if let Some(i) = row {
            if !self.now.picked.contains(&i) {
                self.pick(i, v)
            }
            self.acts.push(Act::RowMenu)
        } else {
            self.acts.push(if screen(&tag) { Act::LookMenu } else { Act::MainMenu })
        }
    }
    /// Handle a wheel over a playlist or a seek slider.
    pub fn wheel(&mut self, place: Place, x: f64, y: f64, up: bool) -> bool {
        let Some(v) = self.view_in(place) else { return false };
        self.mouse_at(v, x, y);
        let Some(o) = self.below(v) else { return false };
        let thing = &self.things[o];
        let position = || thing.a.get("value").is_some_and(|s| s.to_ascii_lowercase().contains("currentposition"));
        if slides(&thing.tag) && (thing.does == "seek" || position()) {
            self.acts.push(Act::SeekBy(if up { 1. } else { -1. }));
            return true;
        }
        if thing.tag != "playlist" {
            return false;
        }
        let me = &mut self.things[o];
        me.first = if up { me.first.saturating_sub(3) } else { me.first + 3 };
        self.view(v).dirty = true;
        true
    }

    // ---- each look: what moves goes on, what is followed is asked

    fn films_go(&mut self, v: usize) -> bool {
        let (now, mut on) = (self.now.clock, false);
        for a in self.view(v).films.clone() {
            let f = &mut self.films[a];
            if f.done {
                continue;
            }
            on = true;
            if f.due.is_some_and(|d| now < d) {
                continue;
            }
            let mut i = if f.due.is_some() { f.i + 1 } else { 0 };
            if i >= f.film.len() {
                if f.film.len() < 2 || f.film.again.is_some_and(|n| f.turn >= n) {
                    f.done = true;
                    continue;
                }
                f.turn += 1;
                i = 0
            }
            // (an opening film that names no speed: short)
            let ms = match f.film.delay(i) {
                0 if f.film.again.is_none() => 100,
                0 => 40,
                n => n.max(20),
            };
            f.due = Some(f.due.filter(|d| now - d < 400.).unwrap_or(now) + ms as f64);
            self.frame(a, i);
            self.view(v).dirty = true
        }
        on
    }
    fn glides(&mut self, v: usize) -> bool {
        if !std::mem::take(&mut self.view(v).gliding) {
            return false;
        }
        let (now, mut on) = (self.now.clock, false);
        for o in self.view(v).all.clone().iter().copied() {
            if self.things[o].glide.is_empty() {
                continue;
            }
            for g in self.things[o].glide.clone() {
                let f = if g.ms > 0. { ((now - g.start) / g.ms).clamp(0., 1.) } else { 1. };
                for (k, from, to) in &g.to {
                    self.put(o, k, Val::Num(from + (to - from) * f))
                }
                if f >= 1. {
                    self.things[o].glide.retain(|h| h.end != g.end || h.start != g.start);
                    self.tell(o, g.end, &[]);
                }
            }
            on |= !self.things[o].glide.is_empty()
        }
        on |= self.view(v).gliding;
        self.view(v).gliding = on;
        on
    }
    /// Everything that goes by itself. Returns whether something still moves; then it wants to be
    /// called again in a 30th of a second.
    pub fn tick(&mut self, now: Now) -> bool {
        if !self.live {
            return false;
        }
        self.now = now;
        let (clock, mut busy) = (self.now.clock, false);
        if !self.todo.is_empty() {
            self.queue()
        }
        for v in self.open.clone() {
            if self.view(v).win.is_some() {
                busy |= self.films_go(v)
            }
        }
        if clock - self.asked > 300. {
            self.arrange()
        }
        for v in self.open.clone() {
            self.timers(v);
            self.news(v);
            self.follows(v);
            busy |= self.glides(v);
            if let Some((o, at)) = self.view(v).win.as_ref().and_then(|w| w.tapped).filter(|t| t.1 <= clock) {
                let _ = at;
                self.window(v).tapped = None;
                self.touch();
                if !self.hears(o, "onclick") {
                    self.look_next(1)
                }
            }
        }
        if !self.todo.is_empty() {
            self.queue()
        }
        busy
    }
    /// When it wants to be called again at the latest, and whether a text rolls.
    pub fn next(&self) -> (Option<f64>, bool) {
        let views = || self.views.iter().flatten();
        let tapped = views().filter_map(|v| v.win.as_ref()?.tapped).map(|t| t.1);
        let due = views().filter_map(|v| v.due).chain(tapped).min_by(f64::total_cmp);
        let rolls = views().filter(|v| v.win.is_some()).any(|v| v.all.iter().any(|o| self.things[*o].roll > 0.));
        (if self.todo.is_empty() { due } else { Some(self.now.clock) }, rolls)
    }
    /// What of a window looks different from last time.
    pub fn again(&mut self, place: Place, busy: bool) -> Again {
        let Some(v) = self.view_in(place) else { return Default::default() };
        let clock = self.now.clock;
        let (mut sig, mut shape) = (DefaultHasher::new(), DefaultHasher::new());
        let mut vis: Option<[f64; 4]> = None;
        (self.view(v).w as i32, self.view(v).h as i32).hash(&mut shape);
        for o in self.view(v).all.clone().iter().copied() {
            let tag = self.things[o].tag.clone();
            match tag.as_str() {
                "view" => text(&self.val(o, "backgroundimage")).hash(&mut shape),
                "subview" if self.shown(o) => {
                    self.place(o).map(f64::to_bits).hash(&mut shape);
                    text(&self.val(o, "backgroundimage")).hash(&mut shape)
                }
                "effects" | "video" if self.shown(o) && !self.twice(o) => {
                    let ((x, y), [_, _, w, h]) = (self.at(o), self.place(o));
                    if w > 1. && h > 1. {
                        self.now.look.hash(&mut sig);
                        if self.now.moves {
                            let [a, b, c, d] = vis.unwrap_or([x, y, x + w, y + h]);
                            vis = Some([a.min(x), b.min(y), c.max(x + w), d.max(y + h)])
                        }
                    }
                }
                "playlist" if self.shown(o) => {
                    (Rc::as_ptr(&self.now.rows) as usize, self.now.rows.len(), self.things[o].first).hash(&mut sig);
                    (self.now.picked.as_slice(), self.now.row).hash(&mut sig)
                }
                _ => {}
            }
            if self.things[o].roll > 0. && self.shown(o) {
                let wait = num_or(&self.val(o, "scrollingdelay"), 85.).max(30.);
                let m = (clock / wait).floor() as i64;
                if self.things[o].rolled != m {
                    let by = num_or(&self.val(o, "scrollingamount"), 2.).clamp(1., 6.);
                    let me = &mut self.things[o];
                    me.rolled = m;
                    me.off = (me.off + by) % me.roll;
                    self.view(v).dirty = true
                }
            }
            if !self.things[o].does.is_empty() && self.shown(o) {
                match tag.as_str() {
                    "text" => self.words(o).hash(&mut sig),
                    "slider" => (round(self.part(o) * 500.) as i64).hash(&mut sig),
                    _ => {}
                }
            }
        }
        let (sig, shape) = (sig.finish(), shape.finish());
        let mut out = Again::default();
        let win = self.window(v);
        if win.shape != Some(shape) {
            if !busy || clock - win.shaped > 120. {
                (win.shape, win.shaped) = (Some(shape), clock);
                let mut got = self.see(v);
                if got.around.is_none() && !self.view(v).loose {
                    let hides = |w: &mut Self, o: usize| {
                        w.things[o].tag == "subview" && w.things[o].p.is_some() && w.off(o, "visible") && !w.loose(o).is_empty()
                    };
                    if self.view(v).all.clone().iter().any(|o| hides(self, *o)) {
                        self.view(v).loose = true;
                        got = self.see(v)
                    }
                }
                self.fit(v, got.around, false);
                let win = self.window(v);
                let (x, y) = (win.x as i32, win.y as i32);
                let rects = (!got.full).then(|| got.rows.iter().map(|[l, t, w, h]| [l - x, t - y, *w, *h]).collect());
                out.shape = win.rects != rects;
                win.rects = rects
            }
            self.view(v).dirty = true
        }
        let win = self.window(v);
        let new = win.sig != sig;
        win.sig = sig;
        let (x, y, w, h) = (win.x, win.y, win.w, win.h);
        out.all = std::mem::take(&mut self.view(v).dirty) || new;
        out.vis = vis.and_then(|[a, b, c, d]| {
            let (a, b) = ((a - x).floor().max(0.), (b - y).floor().max(0.));
            let (c, d) = ((c - x).ceil().min(w), (d - y).ceil().min(h));
            (c > a && d > b).then_some([a as i32, b as i32, (c - a) as i32, (d - b) as i32])
        });
        out
    }
    /// The window in this place, drawn. (moving pictures: only a whole one counts)
    pub fn paint_in(&mut self, place: Place, c: &cairo::Context, look: Look) {
        if let Some(v) = self.view_in(place) {
            let (x, y) = (self.window(v).x, self.window(v).y);
            c.translate(-x, -y);
            self.draw(c, v, look)
        }
    }
}
