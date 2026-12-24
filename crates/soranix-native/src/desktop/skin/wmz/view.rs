//! The windows of the skin: made from their `<view>`, what they follow, and which one is where. A
//! skin can have several open at once, also ones that are only there to look after the others and
//! have nothing to see: the first with something to see is the player, the next stands beside it.
use super::{run::Engine, *};

/// What the player last told a window.
#[derive(Clone, Default, PartialEq)]
struct News {
    song: String,
    state: State,
    n: usize,
}
pub struct View {
    pub(super) id: String,
    pub(super) o: usize,
    pub(super) ids: HashMap<String, usize>,
    /// Every thing in it, from the outside in.
    pub(super) all: Rc<Vec<usize>>,
    pub(super) n: usize,
    pub(super) engine: Rc<Engine>,
    pub(super) w: f64,
    pub(super) h: f64,
    pub(super) dirty: bool,
    /// Its scripts hear nothing (yet, or any more).
    pub(super) off: bool,
    /// So many scripts of it used too much.
    pub(super) stops: u32,
    /// When its timer is due, and how long that takes.
    pub(super) due: Option<f64>,
    ms: f64,
    /// The things that hear the player's news.
    calls: Vec<usize>,
    was: News,
    pub(super) films: Vec<usize>,
    pub(super) gliding: bool,
    pub(super) loose: bool,
    asked: f64,
    seen: (i32, i32),
    plays: Option<bool>,
    pub(super) mouse: (f64, f64),
    pub(super) inner: (f64, f64),
    pub(super) src: Option<usize>,
    /// Its place on the screen.
    pub(super) win: Option<Win>,
}
/// What can be seen of a window: the rows of its shape, and the box around them.
pub(super) struct Shape {
    pub rows: Vec<[i32; 4]>,
    pub full: bool,
    pub around: Option<[i32; 4]>,
}
impl Wmz {
    fn news_now(&self) -> News {
        let song = self.now.song.as_ref().map_or(String::new(), |s| format!("{}\x01{}", s.name, s.artist));
        News { song, state: self.now.state, n: self.now.rows.len() }
    }
    pub(super) fn find_node(&self, id: &str) -> Option<Rc<Node>> {
        self.nodes.iter().find(|n| n.get("id").unwrap_or("").to_lowercase() == id).cloned()
    }
    /// A window, made from its `<view>`: its scripts read, its values worked out.
    pub(super) fn make_view(&mut self, id: Option<&str>) -> Option<usize> {
        let want = id.unwrap_or("").to_lowercase();
        let node = self.find_node(&want).or_else(|| self.nodes.first().cloned().filter(|_| id.is_none()))?;
        let id = node.get("id").filter(|i| !i.is_empty()).unwrap_or("view").to_owned();
        let v = self.views.iter().position(Option::is_none).unwrap_or(self.views.len());
        if v == self.views.len() {
            self.views.push(None)
        }
        self.views[v] = Some(View {
            id,
            o: 0,
            ids: HashMap::new(),
            all: Rc::default(),
            n: 0,
            engine: Rc::default(),
            w: 0.,
            h: 0.,
            dirty: true,
            off: true,
            stops: 0,
            due: None,
            ms: 0.,
            calls: vec![],
            was: News::default(),
            films: vec![],
            gliding: false,
            loose: false,
            asked: f64::MIN,
            seen: (0, 0),
            plays: None,
            mouse: (0., 0.),
            inner: (0., 0.),
            src: None,
            win: None,
        });
        let Some(o) = self.make(v, &node, None, 0) else {
            self.views[v] = None;
            return None;
        };
        // (the player's news can also be asked for outside of the windows)
        let mut kids = self.things[o].kids.to_vec();
        for n in self.theme.clone().k.iter().filter(|n| n.t == "player") {
            kids.extend(self.make(v, n, Some(o), 1))
        }
        self.things[o].kids = Rc::new(kids);
        let (mut all, mut todo) = (vec![], vec![o]);
        while let Some(o) = todo.pop() {
            all.push(o);
            todo.extend(self.things[o].kids.iter().rev())
        }
        let calls = |o: &usize| matches!(self.things[*o].tag.as_str(), "player" | "controls" | "settings" | "network");
        let (calls, id) = (all.iter().copied().filter(calls).collect(), self.things[o].id.to_lowercase());
        let view = self.view(v);
        view.o = o;
        view.calls = calls;
        view.all = Rc::new(all);
        if !id.is_empty() {
            view.ids.insert(id, o);
        }
        for f in node.get("scriptfile").filter(|f| !f.is_empty()).unwrap_or(&self.own.clone()).split(';') {
            let f = f.trim();
            let res = f.get(..4).is_some_and(|r| r.eq_ignore_ascii_case("res:"));
            let k = if res { String::new() } else { find(&self.files, f, &self.dir) };
            let Some(b) = self.files.get(&k).filter(|_| !k.is_empty()) else { continue };
            let src = js::file(b);
            let e = self.view(v).engine.clone();
            let r = e.start(&mut world::See { w: self, v }, src.trim_start_matches('\u{feff}'), None, &[]);
            if let Some(e) = r.error {
                self.say(v, &k, &e)
            }
        }
        for (k, most) in [("width", most::W), ("height", most::H)] {
            let n = crate::desktop::skin::picture::round(self.size(o, k)).clamp(1., most);
            let view = self.view(v);
            if k == "width" { view.w = n } else { view.h = n }
            self.things[o].v.insert(k.into(), Val::Num(n));
        }
        for o in self.view(v).all.clone().iter() {
            for k in self.things[*o].a.clone().keys() {
                self.val(*o, k);
            }
        }
        let was = self.news_now();
        let view = self.view(v);
        view.off = false;
        view.was = was;
        self.open.push(v);
        self.timer(v);
        self.tell(o, "onload", &[]);
        self.no_film(v);
        self.follow(v);
        Some(v)
    }
    /// Many skins leave their visual off until a film has ended. There is never a film here, so they
    /// hear that at once.
    fn no_film(&mut self, v: usize) {
        let (mut film, mut off, mut on) = (None, false, false);
        for o in self.view(v).all.clone().iter().copied() {
            match self.things[o].tag.clone().as_str() {
                "effects" if self.off(o, "visible") => off = true,
                "effects" => on = true,
                "video" if film.is_none() => {
                    let s = self.things[o].a.get("onvideoend").map_or(String::new(), |s| s.to_lowercase());
                    let tight: String = s.split_whitespace().collect();
                    let ends = ["endvideo", "videoend", "showvis"].iter().any(|w| s.contains(w)) || tight.contains(".visible=true");
                    if ends && !["close", "openview", "currentview"].iter().any(|w| s.contains(w)) {
                        film = Some(o)
                    }
                }
                _ => {}
            }
        }
        if let Some(o) = film.filter(|_| off && !on) {
            self.tell(o, "onvideoend", &[]);
        }
    }
    pub(super) fn view_set(&mut self, o: usize, k: &str, to: &Val) -> bool {
        let v = self.things[o].view;
        match k {
            "width" | "height" => {
                let wide = k == "width";
                let n = crate::desktop::skin::picture::round(num_or(to, 1.)).clamp(1., if wide { most::W } else { most::H });
                let view = self.view(v);
                let side = if wide { &mut view.w } else { &mut view.h };
                let d = n - *side;
                if d == 0. {
                    return true;
                }
                *side = n;
                view.dirty = true;
                let off = view.off;
                self.things[o].v.insert(k.into(), Val::Num(n));
                self.grow(o, k, d);
                if !off {
                    self.tell(o, "onresize", &[]);
                }
                if let Some(w) = self.view(v).win.as_mut() {
                    w.shape = None
                }
                true
            }
            "timerinterval" => {
                self.things[o].v.insert(k.into(), Val::Num(num(to)));
                self.timer(v);
                true
            }
            _ => false,
        }
    }
    fn timer(&mut self, v: usize) {
        let o = self.view(v).o;
        let ms = self.n(o, "timerinterval");
        let on = self.live && ms > 0. && self.things[o].a.contains_key("ontimer");
        let clock = self.now.clock;
        let view = self.view(v);
        view.ms = ms.max(most::TIMER);
        view.due = on.then_some(clock + view.ms)
    }
    pub(super) fn timers(&mut self, v: usize) {
        let clock = self.now.clock;
        let view = self.view(v);
        if view.due.is_some_and(|d| d <= clock) {
            view.due = (view.stops <= 8).then_some(clock + view.ms);
            let o = view.o;
            self.tell(o, "ontimer", &[]);
        }
    }
    /// What the skin follows: values bound with "wmpprop:".
    pub(super) fn follow(&mut self, v: usize) {
        self.view(v).asked = self.now.clock;
        for o in self.view(v).all.clone().iter().copied() {
            for i in 0..self.things[o].bind.len() {
                let me = &self.things[o];
                let Some(b) = me.bind.get(i) else { break };
                if me.hold && b.k == "value" {
                    continue;
                }
                let (k, how, src) = (b.k.clone(), b.how, b.src.clone());
                let new = self.bound(o, how, &src);
                let new = typed(&self.things[o].tag, &k, new);
                let was = self.things[o].v.get(&k).cloned().unwrap_or(Val::Undef);
                if new.is(&was) || matches!(new, Val::Undef) {
                    continue;
                }
                self.things[o].v.insert(k.clone(), new.clone());
                self.dirty(o);
                if k == "width" || k == "height" {
                    self.grow(o, &k, num(&new) - num(&was))
                }
                let on = format!("{k}_onchange");
                if k != "value" && self.things[o].a.contains_key(&on) {
                    self.tell(o, &on, &[]);
                }
            }
        }
    }
    pub(super) fn follows(&mut self, v: usize) {
        if self.now.clock - self.view(v).asked > 90. {
            self.follow(v)
        }
    }
    /// The player's news: another song, play and pause.
    pub(super) fn news(&mut self, v: usize) {
        let n = self.news_now();
        if n == self.view(v).was {
            return;
        }
        let was = std::mem::replace(&mut self.view(v).was, n.clone());
        let calls = self.view(v).calls.clone();
        let mut all = |names: &[&str], state: Option<f64>| {
            let given: Vec<(&str, Val)> = state.map(|s| ("NewState", Val::Num(s))).into_iter().collect();
            for (o, k) in calls.iter().flat_map(|o| names.iter().map(move |k| (*o, k))) {
                if self.things[o].a.contains_key(*k) {
                    self.tell(o, k, &given);
                }
            }
        };
        if n.song != was.song {
            all(&["openstatechange", "openstate_onchange"], Some(if n.song.is_empty() { 0. } else { 13. }));
            all(&["currentmedia_onchange", "mediachange", "currentitemchange", "url_onchange", "currentitem_onchange"], None)
        }
        if n.n != was.n {
            all(&["currentplaylist_onchange", "currentplaylistchange"], None)
        }
        if n.state != was.state {
            let state = match n.state {
                State::Stopped if n.song.is_empty() => 10.,
                State::Stopped => 1.,
                State::Paused => 2.,
                State::Playing => 3.,
            };
            all(&["playstatechange", "playstate_onchange"], Some(state))
        }
        all(&["status_onchange"], None);
        self.view(v).dirty = true
    }

    // ---- which windows there are

    /// Opening and closing waits, it is never done in the middle of a script.
    pub(super) fn later(&mut self, what: &'static str, id: &str) {
        if self.todo.len() <= 20 {
            self.todo.push((what, id.to_lowercase()))
        }
    }
    pub(super) fn queue(&mut self) {
        for _ in 0..24 {
            if self.todo.is_empty() {
                break;
            }
            let (what, id) = self.todo.remove(0);
            let v = self.open.iter().copied().find(|v| self.views[*v].as_ref().is_some_and(|v| v.id.to_lowercase() == id));
            match (what, v) {
                ("open", None) => {
                    self.make_view(Some(&id));
                }
                ("open", _) => {}
                ("close", Some(v)) if Some(v) != self.base => self.gone(v),
                ("close", _) => {}
                _ if v.is_some() && v == self.base => {}
                _ if v.is_none() && self.find_node(&id).is_none() => {}
                _ => {
                    if let Some(old) = self.base.take() {
                        self.gone(old)
                    }
                    self.base = v.or_else(|| self.make_view(Some(&id)))
                }
            }
        }
        if self.live {
            self.arrange()
        }
    }
    pub(super) fn gone(&mut self, v: usize) {
        let o = self.view(v).o;
        self.tell(o, "onclose", &[]);
        self.open.retain(|k| *k != v);
        let Some(old) = self.views[v].take() else { return };
        if old.win.is_some_and(|w| w.place == Place::Small) {
            self.acts.push(Act::Show(false))
        }
        if self.player == Some(v) {
            self.player = None
        }
        for o in old.all.iter() {
            self.things[*o] = Thing::default();
            self.free.push(*o)
        }
    }
    pub(super) fn full(&mut self, v: usize) -> bool {
        let view = self.view(v);
        view.w > 8. && view.h > 8. && self.see(v).around.is_some()
    }
    /// The window with play or pause is the player; the others (playlist, pictures...) open next
    /// to it.
    fn plays(&mut self, v: usize) -> bool {
        if let Some(p) = self.view(v).plays {
            return p;
        }
        let all = self.view(v).all.clone();
        let one = |o: &usize| {
            let o = &self.things[*o];
            let click = o.a.get("onclick").map_or(String::new(), |s| s.to_lowercase().split_whitespace().collect());
            let word = |w: &str| click.match_indices(w).any(|(i, _)| !click[i + w.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
            matches!(o.does, "play" | "pause" | "stop")
                || (o.tag.starts_with("button") && ["controls.play", "controls.pause", "controls.stop"].iter().any(|w| word(w)))
        };
        let p = all.iter().any(one);
        self.view(v).plays = Some(p);
        p
    }
    pub(super) fn arrange(&mut self) {
        self.asked = self.now.clock;
        let mut face = vec![];
        for v in self.open.clone() {
            let view = self.view(v);
            let size = (view.w as i32, view.h as i32);
            if view.win.is_some() || !(view.dirty || view.seen != size) {
                continue;
            }
            view.seen = size;
            view.dirty = false;
            if self.full(v) {
                face.push((!self.plays(v), v))
            }
        }
        face.sort_by_key(|f| f.0);
        for (_, v) in face {
            let old = self.player;
            if old.is_none_or(|old| self.plays(v) && !self.plays(old)) {
                if let Some(old) = old {
                    let old = self.view(old);
                    old.win = None;
                    old.dirty = true
                }
                self.put_in(v, Place::Main);
                self.player = Some(v);
                self.acts.push(Act::Resized(Place::Main))
            } else {
                for v in self.open.clone() {
                    if self.view(v).win.as_ref().is_some_and(|w| w.place == Place::Small) {
                        self.gone(v)
                    }
                }
                self.put_in(v, Place::Small);
                self.acts.push(Act::Show(true))
            }
        }
    }
    /// Its first window. (the theme may say which one that is)
    fn first(&mut self) -> Option<usize> {
        let id = self.theme.get("currentviewid").filter(|i| !i.is_empty() && !i.contains(':')).map(String::from);
        id.and_then(|id| self.make_view(Some(&id))).or_else(|| self.make_view(None))
    }
    fn empty(&mut self) {
        self.open.clear();
        self.views.clear();
        self.things.clear();
        self.free.clear();
        self.todo.clear();
        self.acts.clear();
        (self.base, self.player, self.shot) = (None, None, None);
        self.center = Self::center()
    }
    /// It is put on.
    pub fn wear(&mut self, now: Now, kept: IndexMap<String, String>, screen: (f64, f64)) -> bool {
        self.empty();
        (self.now, self.kept, self.screen) = (now, kept, screen);
        (self.live, self.left, self.hand) = (true, false, None);
        self.base = self.first();
        self.live = self.base.is_some();
        self.queue();
        self.live
    }
    /// It is taken off: its scripts hear that.
    pub fn stop(&mut self) {
        if !self.live {
            return;
        }
        for v in self.open.clone() {
            let o = self.view(v).o;
            self.tell(o, "onclose", &[]);
        }
        self.live = false;
        self.empty()
    }

    // ---- its picture for the skin browser

    /// Its first window with something to see, once its opening film is over.
    pub fn still(&mut self) -> Option<usize> {
        if self.shot.is_some() {
            return self.shot;
        }
        self.now = Now::sample();
        self.base = self.first();
        self.queue();
        for _ in 0..6 {
            for v in self.open.clone() {
                for _ in 0..12 {
                    let mut on = false;
                    for o in self.view(v).all.clone().iter().copied() {
                        for g in self.things[o].glide.clone() {
                            on = true;
                            for (k, _, to) in &g.to {
                                self.put(o, k, Val::Num(*to))
                            }
                            self.things[o].glide.retain(|h| h.end != g.end);
                            self.tell(o, g.end, &[]);
                        }
                    }
                    if !on {
                        break;
                    }
                }
                let o = self.view(v).o;
                if self.n(o, "timerinterval") > 0. {
                    self.tell(o, "ontimer", &[]);
                }
            }
            self.queue()
        }
        for _ in 0..2 {
            for v in self.open.clone() {
                let (w, h) = (self.view(v).w, self.view(v).h);
                if w <= 8. {
                    continue;
                }
                crate::desktop::skin::wal::draw::on_surface(w as i32, h as i32, |c| self.draw(c, v, None));
                // (what a film that plays once ends with)
                for a in self.view(v).films.clone() {
                    let n = self.films[a].film.len();
                    if self.films[a].film.again.is_some() && n > 1 {
                        self.frame(a, n - 1);
                        self.films[a].done = true
                    }
                }
            }
        }
        self.shot = self.open.clone().into_iter().find(|v| self.full(*v));
        self.shot
    }
}
