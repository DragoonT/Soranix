//! A skin that is worn: its windows on the screen, the mouse on them, its timers and what glides.
//! What it wants from Soranix goes into `acts`; the desktop carries that out afterwards.
use super::{
    draw::{across, on_surface, window_of, Look, Now, State, STEP, WINDOWS},
    low,
    maki::{self, Machine, Prog, Val},
    model::{find, Layout, Script, Wal},
    num_or,
};
use crate::desktop::skin::{js, picture::round};
use gtk::{cairo, prelude::*};
use std::{
    collections::{hash_map::DefaultHasher, HashMap},
    hash::{Hash, Hasher},
    rc::Rc,
};

/// A row of a script's menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Line,
    Say { label: String, id: f64, check: bool, off: bool },
    More { label: String, rows: Vec<Item> },
}
/// What the skin wants Soranix to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// "prev", "play", "pause", "stop", "next" or "eject".
    Press(&'static str),
    Close(Place),
    Minimize,
    /// One of `WINDOWS`, by its short name.
    Open(&'static str),
    /// The skin's small window opens or closes.
    Small,
    EqOn,
    EqAuto,
    EqPresets,
    MainMenu,
    SongInfo,
    SongMenu,
    Shuffle,
    Repeat,
    Volume(f64),
    Balance(f64),
    /// 0 the preamp, 1 to 10 the bands; -12 to 12.
    Band(usize, f64),
    /// 0 to 1; let go?
    Seek(f64, bool),
    /// Jump by this many five-second steps.
    SeekBy(f64),
    /// 0 bars, 1 the line, 2 nothing.
    VisMode(u8),
    /// The visualizer was clicked, or clicked twice.
    VisNext,
    VisOpen,
    /// The time was clicked.
    TimeNext,
    Say(&'static str),
    Menu(Vec<Item>),
    Mute,
    /// Another look of the Visualizer, by its number; its menu.
    Look(usize),
    LookMenu,
    /// A song of the playlist: picked, played; the menu of those that are picked.
    Pick(usize),
    Play(usize),
    RowMenu,
    /// The skin closes the player; back again, it starts afresh.
    Leave,
    /// The second window opens or closes.
    Show(bool),
    /// The window grows to the left or up by so much of its own size.
    Moved(Place, f64, f64),
    /// The window is dragged; or rolled up.
    Drag(Place),
    Shade(Place),
    /// Another layout: the window has another size.
    Resized(Place),
}
/// Which of Soranix's windows it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Main,
    Eq,
    Small,
}
const PLACES: [(&str, Place); 3] = [("main", Place::Main), ("eq", Place::Eq), ("thinger", Place::Small)];

/// A piece of a window: x, y, width, height.
pub type Rect = [i32; 4];
pub struct Win {
    pub cont: String,
    pub place: Place,
    /// The outermost thing.
    pub o: usize,
    pub w: f64,
    pub h: f64,
    /// A window bigger than a player ever was is shown smaller.
    pub k: f64,
    layouts: Vec<String>,
    sig: u64,
    shape: u64,
    shaped: f64,
    /// The pieces that are there; `None` for a plain rectangle.
    pub rects: Option<Vec<Rect>>,
    hot: Option<usize>,
    held: Option<usize>,
    grab: f64,
    pressed: Option<(f64, f64)>,
}
/// What has to be drawn again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Again {
    pub all: bool,
    pub shape: bool,
    /// Only the visualizer, which is here.
    pub vis: Option<Rect>,
}
#[derive(Default)]
pub struct Live {
    pub on: bool,
    pub now: Rc<Now>,
    pub progs: Vec<Prog>,
    pub nest: usize,
    pub timers: Vec<usize>,
    pub waits: Option<Machine>,
    pub wins: Vec<Win>,
    /// The windows that are there, each a thing of its own, by name.
    pub boxes: indexmap::IndexMap<String, usize>,
    pub sys: usize,
    pub bucket: Option<usize>,
    /// The skin's small window is open.
    pub small: bool,
    pub screen: (f64, f64),
    pub mouse: (f64, f64),
    /// When you last did something on the skin yourself.
    hand: Option<f64>,
    was: Option<(State, String, f64)>,
    pub acts: Vec<Act>,
    /// What the skin wants to be remembered.
    pub kept: HashMap<String, Val>,
    pub changed: bool,
    seed: u64,
    #[cfg(test)]
    pub said: Vec<String>,
}
impl Live {
    pub fn keep(&mut self, k: &str, v: Val) {
        if self.kept.len() < 200 || self.kept.contains_key(k) {
            self.kept.insert(k.into(), v);
            self.changed = true
        }
    }
    pub fn kept_num(&self, k: &str) -> f64 {
        self.kept.get(k).map_or(0., Val::n)
    }
    /// 0 to 1.
    pub fn random(&mut self) -> f64 {
        if self.seed == 0 {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            self.seed = now.map_or(7, |t| t.as_nanos() as u64) | 1
        }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn win(&self, place: Place) -> Option<&Win> {
        self.wins.iter().rev().find(|w| w.place == place)
    }
}
fn button(tag: &str) -> bool {
    matches!(tag, "button" | "togglebutton" | "nstatesbutton" | "slider" | "componentbucket")
}
const HOLD: f64 = 700.;
impl Wal {
    /// Only while a button of the mouse is down on the skin, or just was: a script can't press play
    /// or change the volume by itself.
    pub fn hand(&self) -> bool {
        self.live.hand.is_some_and(|t| self.live.now.clock - t < HOLD)
    }
    pub fn touch(&mut self) {
        self.live.hand = Some(self.live.now.clock)
    }
    /// What the clock says, before the mouse does something.
    pub fn time_is(&mut self, clock: f64) {
        self.now().clock = clock
    }
    fn now(&mut self) -> &mut Now {
        Rc::make_mut(&mut self.live.now)
    }
    /// It is put on. `kept`: what it wanted to be remembered.
    pub fn wear(&mut self, now: Now, kept: HashMap<String, Val>, screen: (f64, f64)) {
        self.live = Live { on: true, now: Rc::new(now), kept, screen, ..Default::default() };
        self.live.sys = self.made("system");
        let theme = self.live.kept.get("theme").map(Val::say);
        self.themed(self.sets.iter().position(|s| Some(&s.name) == theme.as_ref()).unwrap_or(0));
        let mut list = vec![];
        for (cont, place) in PLACES {
            if let Some(mut l) = self.layout(cont, None) {
                list.append(&mut l.scripts);
                self.put(l, place)
            }
        }
        let main = self.live.boxes.get("main").and_then(|b| self.objs[*b].win).map(|w| self.live.wins[w].o);
        list.extend(self.scripts.iter().map(|s| (s.0.clone(), main)));
        self.live.small = self.live.boxes.contains_key("thinger");
        self.scripts_of(list)
    }
    fn put(&mut self, l: Layout, place: Place) {
        let win = self.live.wins.len();
        self.objs[l.o].win = Some(win);
        let b = self.made("container");
        let me = &mut self.objs[b];
        me.id = l.cont.clone();
        me.kids = vec![l.o];
        me.win = Some(win);
        self.live.boxes.insert(l.cont.clone(), b);
        if let Some(b) = self.each(l.o).into_iter().rfind(|o| self.objs[*o].tag == "componentbucket") {
            self.live.bucket = Some(b)
        }
        self.live.wins.push(Win {
            k: (480. / l.w).min(400. / l.h).min(1.),
            cont: l.cont,
            place,
            o: l.o,
            w: l.w,
            h: l.h,
            layouts: l.layouts,
            sig: 0,
            shape: 0,
            shaped: f64::MIN,
            rects: None,
            hot: None,
            held: None,
            grab: 0.,
            pressed: None,
        })
    }
    fn scripts_of(&mut self, list: Vec<Script>) {
        let first = self.live.progs.len();
        for (node, group) in list {
            let f = find(&self.files, node.get("file").unwrap_or(""), &node.dir);
            let Some(mut p) = self.files.get(&f).and_then(|b| maki::read(b)) else { continue };
            if self.live.progs.iter().filter(|p| !p.gone).count() > 40 {
                continue;
            }
            p.group = group;
            p.param = node.get("param").unwrap_or("").into();
            let system = p.types.iter().position(|t| t == "640ff5d6");
            for i in 0..p.vars.len() {
                if p.vars[i].sys {
                    let o = if p.vars[i].k == system { self.live.sys } else { self.made("part") };
                    p.vars[i].v = Val::Obj(o)
                }
            }
            self.live.progs.push(p)
        }
        let all = first..self.live.progs.len();
        for p in all.clone() {
            for (_, at) in self.live.progs[p].on.get("onscriptloaded").cloned().unwrap_or_default() {
                self.run(p, at, &[]);
            }
        }
        // (as Winamp does: everything gets its size once)
        for p in all {
            for (v, at) in self.live.progs[p].on.get("onresize").cloned().unwrap_or_default() {
                if let Some(o) = self.live.progs[p].vars[v].v.obj().filter(|o| self.objs[*o].tag != "system") {
                    let b = self.place(o).map(Val::Num);
                    self.run(p, at, &b);
                }
            }
        }
    }
    /// Another layout of the same window (its small bar, and back).
    pub fn switch(&mut self, cont: &str, which: &str) -> bool {
        let Some(old) = self.live.boxes.get(cont).and_then(|b| self.objs[*b].win) else {
            return false;
        };
        let Some(mut l) = self.layout(cont, Some(which)) else { return false };
        let (was, place) = (self.each(self.live.wins[old].o), self.live.wins[old].place);
        for p in self.live.progs.iter_mut().filter(|p| p.group.is_some_and(|g| was.contains(&g))) {
            p.gone = true
        }
        self.live.timers.retain(|t| self.objs[*t].due.is_some());
        let scripts = std::mem::take(&mut l.scripts);
        self.put(l, place);
        self.scripts_of(scripts);
        self.live.acts.push(Act::Resized(place));
        true
    }
    /// Winamp's double-click on the title: the skin's own small bar, if it has one.
    pub fn shade(&mut self, place: Place) -> bool {
        let Some(w) = self.live.win(place) else { return false };
        let small = self.objs[w.o].id == "shade";
        let to = w.layouts.iter().find(|l| small != (*l == "shade")).cloned();
        let (has, cont) = (w.layouts.iter().any(|l| l == "shade"), w.cont.clone());
        to.is_some_and(|to| has && self.switch(&cont, &to))
    }
    /// It is taken off: its scripts hear that, and nothing of it goes on.
    pub fn stop(&mut self) {
        if !self.live.on {
            return;
        }
        for p in 0..self.live.progs.len() {
            if !self.live.progs[p].gone {
                for (_, at) in self.live.progs[p].on.get("onscriptunloading").cloned().unwrap_or_default() {
                    self.run(p, at, &[]);
                }
            }
        }
        self.live.on = false;
        self.live.timers.clear();
        self.live.waits = None;
        self.live.acts.clear()
    }

    // ---- what its buttons do

    pub fn volume(&mut self, v: f64) {
        let v = v.clamp(0., 100.);
        self.now().vol = v;
        self.live.acts.push(Act::Volume(v))
    }
    pub fn vis_mode(&mut self, mode: u8) {
        self.now().vis_mode = mode;
        self.live.acts.push(Act::VisMode(mode))
    }
    /// A button's action. `param`: another one than the button's own.
    pub fn act_with(&mut self, act: &str, o: Option<usize>, param: Option<&str>) {
        let place = self.objs[o.map_or(self.live.sys, |o| self.top(o))].win.map_or(Place::Main, |w| self.live.wins[w].place);
        let own = o.and_then(|o| self.objs[o].get("param")).unwrap_or("");
        let p = param.unwrap_or(own).to_owned();
        let act = low(act);
        let act = match act.as_str() {
            "prev" | "previous" => Act::Press("prev"),
            "play" => Act::Press("play"),
            "pause" => Act::Press("pause"),
            "stop" => Act::Press("stop"),
            "next" => Act::Press("next"),
            "eject" => Act::Press("eject"),
            "close" => Act::Close(place),
            "minimize" => Act::Minimize,
            "toggle" => {
                let of = super::model::Obj { a: HashMap::from([("param".into(), p.as_str().into())]), ..Default::default() };
                match window_of(&of) {
                    Some("wx") if self.live.boxes.contains_key("thinger") => {
                        self.live.small = !self.live.small;
                        Act::Small
                    }
                    Some("wx") | None => return,
                    Some(k) => {
                        if let Some(i) = WINDOWS.iter().position(|w| w.1 == k) {
                            let shown = &mut self.now().shown[i];
                            *shown = !*shown
                        }
                        Act::Open(k)
                    }
                }
            }
            "eq_toggle" => {
                let now = self.now();
                now.eq_on = !now.eq_on;
                Act::EqOn
            }
            "eq_auto" => {
                let now = self.now();
                now.eq_auto = !now.eq_auto;
                Act::EqAuto
            }
            "menu" if p.to_lowercase().starts_with("preset") => Act::EqPresets,
            "menu" | "sysmenu" | "controlmenu" => Act::MainMenu,
            "cb_prev" | "cb_next" => {
                if let Some(b) = self.live.bucket {
                    let b = &mut self.objs[b];
                    let last = WINDOWS.len().saturating_sub(b.show.max(1));
                    b.first = if act == "cb_next" { b.first + 1 } else { b.first.saturating_sub(1) }.min(last)
                }
                return;
            }
            "switch" => {
                let cont = o.and_then(|o| self.objs[self.top(o)].win).map(|w| self.live.wins[w].cont.clone());
                if let Some(cont) = cont {
                    self.switch(&cont, &p);
                }
                return;
            }
            "trackinfo" => Act::SongInfo,
            "trackmenu" => Act::SongMenu,
            "vis_toggle" | "vis_cfg" | "vis_menu" => Act::Open("vz"),
            _ => return,
        };
        self.live.acts.push(act)
    }
    /// A button was clicked (or a script clicks it).
    pub fn press(&mut self, o: usize) {
        let cfg = self.objs[o].low("cfgattrib");
        let now = self.live.now.clone();
        if cfg.ends_with(";shuffle") {
            self.now().shuffle = !now.shuffle;
            self.live.acts.push(Act::Shuffle)
        } else if cfg.ends_with(";repeat") {
            self.now().repeat = (now.repeat + 1) % 3;
            self.live.acts.push(Act::Repeat)
        } else if !cfg.is_empty() {
            let mut to = f64::from(u8::from(self.state(o, &now) == 0));
            if cfg.ends_with("crossfading") {
                to = 0.;
                self.live.acts.push(Act::Say("CROSSFADE: NOT IN SORANIX"))
            }
            self.live.keep(&format!("cfg/{cfg}"), Val::Num(to))
        } else {
            let me = &mut self.objs[o];
            if me.tag == "togglebutton" && window_of(me).is_none() {
                me.on = i32::from(me.on == 0)
            } else if me.tag == "nstatesbutton" && me.full("action").is_none() {
                me.on = (me.on + 1) % num_or(me.get("nstates"), 2.).max(2.) as i32
            }
        }
        if let Some(act) = self.objs[o].full("action").map(String::from).filter(|_| self.hand()) {
            self.act_with(&act, Some(o), None)
        }
        if self.objs[o].tag != "button" {
            let on = f64::from(u8::from(self.state(o, &self.live.now.clone()) != 0));
            self.tell(o, "ontoggle", &[Val::Num(on)]);
        }
        self.tell(o, "onleftclick", &[]);
    }
    fn slide(&mut self, o: usize, f: f64, end: bool) {
        let (f, action) = (if f.is_nan() { 0. } else { f.clamp(0., 1.) }, self.objs[o].low("action"));
        self.objs[o].hold = Some(f);
        match action.as_str() {
            "volume" => self.volume(f * 100.),
            "pan" => {
                let b = Some(round(f * 200. - 100.)).filter(|b| b.abs() >= 10.).unwrap_or(0.);
                self.now().bal = b;
                self.live.acts.push(Act::Balance(b))
            }
            "eq_preamp" | "eq_band" => {
                let v = round((f * 24. - 12.) * 10.) / 10.;
                let i = if action == "eq_preamp" { 0. } else { num_or(self.objs[o].get("param"), 1.) };
                if i.fract() == 0. && (0. ..=10.).contains(&i) && (i > 0. || action == "eq_preamp") {
                    self.now().eq[i as usize] = v;
                    self.live.acts.push(Act::Band(i as usize, v))
                }
            }
            "seek" if self.live.now.has() => {
                if end {
                    let now = self.now();
                    now.pos = f * now.dur
                }
                self.live.acts.push(Act::Seek(f, end))
            }
            _ => self.objs[o].val = Some(f),
        }
        self.tell(o, if end { "onsetfinalposition" } else { "onsetposition" }, &[Val::Num(round(f * 255.))]);
        if end {
            self.objs[o].hold = None
        }
    }

    // ---- the mouse. What is under it, from the top down: first by what is painted there, then a
    // button's whole box, so thin letters are easy to hit

    fn solid(&mut self, o: usize, x: f64, y: f64) -> bool {
        let me = &self.objs[o];
        let id = match me.tag.as_str() {
            "nstatesbutton" => Some(me.get("image").unwrap_or("undefined").to_owned() + "0"),
            _ => me.full("image").or(me.full("background")).map(String::from),
        };
        let none = me.full("image").or(me.full("background")).is_none();
        let Some(b) = id.and_then(|i| self.pic(&i)) else { return none };
        let [_, _, w, h] = self.place(o);
        let me = &self.objs[o];
        let (bw, bh) = (b.w as f64, b.h as f64);
        let (layer, film) = (me.tag == "layer", me.tag == "animatedlayer");
        let side = film && across(me, &b, w, h);
        let x = match () {
            _ if layer => x * bw / w.max(1.),
            _ if side => x + round(me.frame) * w,
            _ => x % bw,
        };
        let y = match () {
            _ if layer => y * bh / h.max(1.),
            _ if film && !side => y + round(me.frame) * h,
            _ => y % bh,
        };
        b.solid(x.floor() as i32, y.floor() as i32) > 8
    }
    /// A script makes a plain picture a button.
    fn hands(&mut self, o: usize) -> bool {
        if !matches!(self.objs[o].tag.as_str(), "layer" | "animatedlayer") {
            return false;
        }
        let n = self.live.progs.len();
        if let Some((_, hands)) = self.objs[o].hands.filter(|h| h.0 == n) {
            return hands;
        }
        let hands = !self.objs[o].is("move") && self.wants(o, "onleftbuttondown");
        self.objs[o].hands = Some((n, hands));
        hands
    }
    fn seen(&self, mut o: usize) -> f64 {
        let mut a = self.objs[o].alpha;
        loop {
            let me = &self.objs[o];
            a = if me.vis { a.min(me.alpha) } else { 0. };
            match me.p {
                Some(p) => o = p,
                None => return a,
            }
        }
    }
    pub fn under(&mut self, top: usize, x: f64, y: f64) -> Option<usize> {
        if let Some(a) = self.hit(top, x, y, true, 1) {
            // (a slider you see wins from a click area you don't)
            let blank = self.objs[a].tag == "layer" && self.objs[a].full("image").is_none();
            return if blank { self.hit(top, x, y, true, 2).or(Some(a)) } else { Some(a) };
        }
        let (b, c) = (self.hit(top, x, y, false, 0), self.hit(top, x, y, true, 0));
        match (b, c) {
            (Some(b), Some(c)) => Some(if self.objs[b].z > self.objs[c].z { b } else { c }),
            _ => b.or(c),
        }
    }
    /// `press`: 1 only what can be clicked, 2 only sliders.
    fn hit(&mut self, o: usize, x: f64, y: f64, exact: bool, press: u8) -> Option<usize> {
        let me = &self.objs[o];
        if !me.vis || me.is("ghost") || (me.alpha < 1. && me.tag != "slider") {
            return None;
        }
        let [bx, by, w, h] = self.place(o);
        let (x, y) = (x - bx, y - by);
        let out = x < 0. || y < 0. || x >= w || y >= h;
        let me = &self.objs[o];
        if !me.kids.is_empty() {
            if out && !me.free {
                return None;
            }
            let kids = me.kids.clone();
            return kids.into_iter().rev().find_map(|k| self.hit(k, x, y, exact, press));
        }
        if out || matches!(me.tag.as_str(), "script" | "group" | "status" | "hideobject") {
            return None;
        }
        if press == 2 && (me.tag != "slider" || self.seen(o) < 1.) {
            return None;
        }
        let (rect, tag) = (me.is("rectrgn"), me.tag.clone());
        if button(&tag) || self.hands(o) {
            let yes = !exact || rect || matches!(tag.as_str(), "slider" | "componentbucket") || self.solid(o, x, y);
            return yes.then_some(o);
        }
        let plain = !matches!(tag.as_str(), "layer" | "animatedlayer");
        (exact && press == 0 && (plain || rect || self.solid(o, x, y))).then_some(o)
    }
    fn index(&self, place: Place) -> Option<usize> {
        self.live.wins.iter().rposition(|w| w.place == place)
    }
    fn xy(&self) -> [Val; 2] {
        [Val::Num(self.live.mouse.0), Val::Num(self.live.mouse.1)]
    }
    /// How far along a slider a place of the mouse is.
    fn along(&mut self, o: usize, x: f64, y: f64) -> f64 {
        let ((ox, oy), [_, _, w, h]) = (self.at(o), self.place(o));
        let (tw, th) = self.thumb(o).map_or((0., 0.), |t| (t.w as f64, t.h as f64));
        if self.objs[o].low("orientation").starts_with('v') {
            1. - (y - oy - th / 2.) / (h - th).max(1.)
        } else {
            (x - ox - tw / 2.) / (w - tw).max(1.)
        }
    }
    /// Which of the small windows' pictures is there.
    fn icon(&mut self, o: usize, x: f64) -> Option<usize> {
        let (left, [_, _, w, _]) = (self.at(o).0, self.place(o));
        let show = self.objs[o].show;
        let i = ((x - left - (w - show as f64 * STEP) / 2.) / STEP).floor();
        (i >= 0. && i < show as f64).then_some(i as usize)
    }
    fn enter(&mut self, win: usize, o: Option<usize>) {
        let was = std::mem::replace(&mut self.live.wins[win].hot, o);
        if was == o {
            return;
        }
        if let Some(was) = was {
            self.objs[was].hover = false;
            self.objs[was].over2 = None;
            self.tell(was, "onleavearea", &[]);
        }
        if let Some(o) = o {
            self.objs[o].hover = true;
            self.tell(o, "onenterarea", &[]);
        }
    }
    /// Is there something to click under the mouse, and what does it say about itself?
    pub fn tip(&mut self, place: Place) -> (bool, String) {
        let Some(o) = self.index(place).and_then(|w| self.live.wins[w].hot) else {
            return (false, String::new());
        };
        let click = button(&self.objs[o].tag) || self.hands(o);
        let me = &self.objs[o];
        if me.tag == "componentbucket" {
            let name = me.over2.and_then(|i| WINDOWS.get(me.first + i));
            return (click, name.map_or(String::new(), |w| w.0.into()));
        }
        let time = me.tag == "text" && me.low("display") == "time";
        let or = if me.low("action") == "minimize" {
            "Minimize"
        } else if time {
            "Click: elapsed / remaining"
        } else {
            ""
        };
        (click, me.full("tooltip").unwrap_or(or).into())
    }
    fn mouse_at(&mut self, x: f64, y: f64) {
        self.live.mouse = (round(x), round(y))
    }
    pub fn mouse_move(&mut self, place: Place, x: f64, y: f64) {
        let Some(win) = self.index(place) else { return };
        self.mouse_at(x, y);
        let held = self.live.wins[win].held;
        let o = held.or_else(|| self.under(self.live.wins[win].o, x, y));
        if let Some(o) = held {
            let ((ox, oy), [_, _, w, h]) = (self.at(o), self.place(o));
            self.objs[o].over = x >= ox && y >= oy && x < ox + w && y < oy + h;
            if self.objs[o].tag == "slider" {
                let f = self.along(o, x, y);
                self.slide(o, f, false)
            }
            self.touch()
        } else {
            self.enter(win, o)
        }
        if let Some(o) = o {
            if self.objs[o].tag == "componentbucket" {
                self.objs[o].over2 = self.icon(o, x)
            }
            let at = self.xy();
            self.tell(o, "onmousemove", &at);
        }
    }
    pub fn mouse_leave(&mut self, place: Place) {
        if let Some(win) = self.index(place).filter(|w| self.live.wins[*w].held.is_none()) {
            self.enter(win, None)
        }
    }
    /// The left button goes down. `false`: there is nothing to click, so the window is dragged.
    pub fn mouse_down(&mut self, place: Place, x: f64, y: f64) -> bool {
        let Some(win) = self.index(place) else { return false };
        self.mouse_at(x, y);
        self.touch();
        self.live.wins[win].pressed = Some((x, y));
        let o = self.under(self.live.wins[win].o, x, y);
        let Some(o) = o.filter(|o| button(&self.objs[*o].tag) || self.hands(*o)) else {
            self.live.acts.push(Act::Drag(place));
            return false;
        };
        self.live.wins[win].held = Some(o);
        self.objs[o].down = true;
        self.objs[o].over = true;
        let at = self.xy();
        self.tell(o, "onleftbuttondown", &at);
        if self.objs[o].tag == "slider" {
            let (f, thumb) = (self.along(o, x, y), self.thumb(o));
            let now = self.slid(o, &self.live.now.clone());
            self.live.wins[win].grab = if thumb.is_some() { 0. } else { now - f };
            let f = f + self.live.wins[win].grab;
            self.slide(o, f, false)
        }
        true
    }
    pub fn mouse_up(&mut self, place: Place, x: f64, y: f64) {
        let Some(win) = self.index(place) else { return };
        self.mouse_at(x, y);
        let pressed = self.live.wins[win].pressed.take();
        let Some(o) = self.live.wins[win].held.take() else {
            // (a click on the time or on the visualizer; a window that was dragged isn't clicked)
            let near = pressed.is_some_and(|p| (p.0 - x).abs() < 4. && (p.1 - y).abs() < 4.);
            if let Some(o) = self.under(self.live.wins[win].o, x, y).filter(|_| near) {
                let me = &self.objs[o];
                if me.tag == "text" && me.low("display") == "time" {
                    self.live.acts.push(Act::TimeNext)
                } else if me.tag == "vis" {
                    self.live.acts.push(Act::VisNext)
                }
            }
            return;
        };
        self.touch();
        self.objs[o].down = false;
        let at = self.xy();
        self.tell(o, "onleftbuttonup", &at);
        match self.objs[o].tag.as_str() {
            "slider" => {
                let f = self.along(o, x, y) + self.live.wins[win].grab;
                self.slide(o, f, true)
            }
            "componentbucket" if self.objs[o].over => {
                if let Some(w) = self.icon(o, x).and_then(|i| WINDOWS.get(self.objs[o].first + i)) {
                    self.live.acts.push(Act::Open(w.1))
                }
            }
            "button" | "togglebutton" | "nstatesbutton" if self.objs[o].over => self.press(o),
            _ => {}
        }
        // (the window may have another layout now)
        if let Some(win) = self.index(place) {
            let o = self.under(self.live.wins[win].o, x, y);
            self.enter(win, o)
        }
    }
    pub fn mouse_double(&mut self, place: Place, x: f64, y: f64) {
        let Some(win) = self.index(place) else { return };
        self.mouse_at(x, y);
        self.touch();
        self.live.wins[win].pressed = None;
        let Some(o) = self.under(self.live.wins[win].o, x, y) else {
            self.live.acts.push(Act::Shade(place));
            return;
        };
        if button(&self.objs[o].tag) {
            return;
        }
        let at = self.xy();
        if self.tell(o, "onleftbuttondblclk", &at).n > 0 {
            return;
        }
        if let Some(act) = self.objs[o].full("dblclickaction").map(String::from) {
            let (act, param) = act.split_once(';').map_or((act.as_str(), None), |a| (a.0, a.1.split(';').next()));
            return self.act_with(act, Some(o), param);
        }
        let me = &self.objs[o];
        let act = match me.tag.as_str() {
            "vis" => Act::VisOpen,
            "text" if me.low("display") == "songname" => Act::SongInfo,
            "text" => return,
            _ if place == Place::Small => return,
            _ => Act::Shade(place),
        };
        self.live.acts.push(act)
    }
    pub fn mouse_right(&mut self, place: Place, x: f64, y: f64) {
        let Some(win) = self.index(place) else { return };
        self.mouse_at(x, y);
        self.touch();
        let o = self.under(self.live.wins[win].o, x, y);
        if let Some(o) = o {
            let at = self.xy();
            self.tell(o, "onrightbuttondown", &at);
            if self.tell(o, "onrightbuttonup", &at).done {
                return;
            }
        }
        if self.live.acts.iter().any(|a| matches!(a, Act::Menu(_))) {
            return;
        }
        let song = o.is_some_and(|o| self.objs[o].tag == "text" && self.objs[o].low("display") == "songname");
        self.live.acts.push(if song && self.live.now.has() { Act::SongMenu } else { Act::MainMenu })
    }
    /// Handle a wheel over a seek or equalizer slider.
    pub fn wheel(&mut self, place: Place, x: f64, y: f64, up: bool) -> bool {
        let Some(win) = self.index(place) else { return false };
        let o = self.under(self.live.wins[win].o, x, y);
        let Some(o) = o.filter(|o| self.objs[*o].tag == "slider") else {
            return false;
        };
        let action = self.objs[o].low("action");
        if action == "seek" {
            self.live.acts.push(Act::SeekBy(if up { 1. } else { -1. }));
            return true;
        }
        if !action.starts_with("eq_") {
            return false;
        }
        let f = self.slid(o, &self.live.now.clone()) + if up { 1. } else { -1. } / 24.;
        self.slide(o, f, false);
        self.objs[o].hold = None;
        true
    }

    // ---- each look: the scripts hear about songs, volume, play and stop, and what changed is
    // drawn again

    fn news(&mut self) {
        let now = self.live.now.clone();
        let is = (now.state, now.title.clone(), now.vol);
        let was = self.live.was.replace(is.clone()).unwrap_or(is);
        let sys = self.live.sys;
        if now.state != was.0 {
            let what = match (now.state, was.0) {
                (State::Playing, State::Paused) => "onresume",
                (State::Playing, _) => "onplay",
                (State::Paused, _) => "onpause",
                _ => "onstop",
            };
            self.tell(sys, what, &[]);
        }
        if now.title != was.1 {
            self.tell(sys, "ontitlechange", &[now.song(false).into()]);
        }
        if now.vol != was.2 {
            self.tell(sys, "onvolumechanged", &[Val::Num(round(now.vol * 2.55))]);
        }
    }
    fn glide(&mut self, o: usize) -> bool {
        let (now, mut on) = (self.live.now.clock, false);
        if let Some(g) = self.objs[o].go.clone() {
            let f = if g.ms > 0. { ((now - g.start) / g.ms).min(1.) } else { 1. };
            for (k, to) in g.to {
                let v = g.from[k] + (to - g.from[k]) * f;
                if k == 4 {
                    self.objs[o].alpha = v.clamp(0., 255.)
                } else {
                    let k = ["x", "y", "w", "h"][k];
                    self.objs[o].a.insert(format!("relat{k}"), "0".into());
                    self.set(o, k, &js::text(round(v)));
                    self.moved(o)
                }
            }
            on = true;
            if f >= 1. {
                self.objs[o].go = None;
                self.tell(o, "ontargetreached", &[]);
            }
        }
        if self.objs[o].tag == "animatedlayer" && self.objs[o].run {
            let n = self.frames(o) - 1.;
            let me = &mut self.objs[o];
            let (a, b) = (me.f0.unwrap_or(0.), me.f1.unwrap_or(n));
            let (d, ms) = (if b < a { -1. } else { 1. }, me.speed.max(20.));
            on = n > 0.;
            let since = *me.since.get_or_insert(now);
            if now - since >= ms {
                let k = ((now - since) / ms).floor();
                me.since = Some(since + k * ms);
                me.frame += d * k;
                if (me.frame - b) * d > 0. {
                    me.frame = if me.again { a } else { b };
                    me.run = me.again
                }
            }
        }
        let me = &mut self.objs[o];
        if me.roll > 0. {
            let m = (now / 70.).floor() as i64;
            if me.rolled != m {
                me.off = (me.off + 1.) % me.roll;
                me.rolled = m
            }
        }
        on
    }
    /// Everything that goes by itself: timers, news, what glides. Returns whether something still
    /// moves; then it wants to be called again in a 30th of a second.
    pub fn tick(&mut self, now: Now) -> bool {
        if !self.live.on {
            return false;
        }
        let clock = now.clock;
        self.live.now = Rc::new(now);
        self.news();
        for t in self.live.timers.clone() {
            if self.objs[t].due.is_some_and(|due| due <= clock) {
                self.objs[t].due = Some(clock + self.objs[t].ms.max(20.));
                self.tell(t, "ontimer", &[]);
            }
        }
        let mut busy = false;
        for (_, place) in PLACES {
            if let Some(win) = self.index(place) {
                for o in self.each(self.live.wins[win].o) {
                    busy |= self.glide(o)
                }
            }
        }
        busy
    }
    /// When the next timer is due, and whether a text rolls.
    pub fn next(&self) -> (Option<f64>, bool) {
        let due = self.live.timers.iter().filter_map(|t| self.objs[*t].due).min_by(f64::total_cmp);
        let rolls = PLACES.iter().filter_map(|p| self.live.win(p.1)).any(|w| self.each(w.o).iter().any(|o| self.objs[*o].roll > 0.));
        (due, rolls)
    }
    /// What of a window looks different from last time.
    pub fn again(&mut self, place: Place, busy: bool) -> Again {
        let Some(win) = self.index(place) else { return Default::default() };
        let now = self.live.now.clone();
        let (mut sig, mut shape) = (DefaultHasher::new(), DefaultHasher::new());
        let mut vis = None;
        self.set.hash(&mut sig);
        let mut todo = vec![self.live.wins[win].o];
        while let Some(o) = todo.pop() {
            let me = &self.objs[o];
            if !me.vis || me.alpha < 2. {
                0u8.hash(&mut sig);
                0u8.hash(&mut shape);
                continue;
            }
            (me.alpha as i32).hash(&mut sig);
            if me.p.is_some() {
                let b = self.place(o).map(|v| v as i32);
                b.hash(&mut sig);
                let me = &self.objs[o];
                if !matches!(me.tag.as_str(), "text" | "slider") {
                    (b, me.alpha > 100.).hash(&mut shape)
                }
            }
            let many = |v: f64| round(v * 400.) as i64;
            match self.objs[o].tag.as_str() {
                "text" | "songticker" => {
                    self.value(o, &now).hash(&mut sig);
                    (self.objs[o].off as i64).hash(&mut sig)
                }
                "slider" => {
                    let me = &self.objs[o];
                    (many(self.slid(o, &now)), me.down, me.hover, now.has()).hash(&mut sig)
                }
                "progressgrid" => (many(now.along()), now.has()).hash(&mut sig),
                "button" | "togglebutton" | "nstatesbutton" => {
                    let me = &self.objs[o];
                    (self.state(o, &now), me.down && me.over, me.hover).hash(&mut sig)
                }
                "status" => (now.state as u8).hash(&mut sig),
                "animatedlayer" => (round(self.objs[o].frame) as i64, self.objs[o].get("image")).hash(&mut sig),
                "layer" => self.objs[o].get("image").hash(&mut sig),
                "vis" => {
                    now.vis_mode.hash(&mut sig);
                    if now.vis_mode != 2 && now.vis_moves {
                        let ((x, y), [_, _, w, h]) = (self.at(o), self.place(o));
                        vis = Some([x as i32, y as i32, w as i32, h as i32])
                    }
                }
                "eqvis" => now.eq.map(|v| (v * 100.) as i64).hash(&mut sig),
                "componentbucket" => (self.objs[o].first, self.objs[o].over2, now.shown).hash(&mut sig),
                "albumart" => now.cover.as_ref().map(|c| c.as_ptr() as usize).hash(&mut sig),
                _ => {}
            }
            todo.extend(self.objs[o].kids.iter().rev())
        }
        let (sig, shape) = (sig.finish(), shape.finish());
        let w = &mut self.live.wins[win];
        let mut out = Again { all: sig != w.sig, vis, shape: false };
        w.sig = sig;
        if shape != w.shape && (!busy || now.clock - w.shaped > 400.) {
            w.shape = shape;
            w.shaped = now.clock;
            let (o, w, h) = (w.o, w.w as i32, w.h as i32);
            let rects = shape_of(w, h, false, |c| self.paint(c, o, &Look { now: &now, plain: false, vis: None }, true, 1.));
            let win = &mut self.live.wins[win];
            out.shape = win.rects != rects;
            win.rects = rects
        }
        out
    }
}
/// The shape of a window that isn't a rectangle: rows of what is painted, or `None`.
/// `all`: the rows of a rectangle, too.
pub fn shape_of(w: i32, h: i32, all: bool, paint: impl FnOnce(&cairo::Context)) -> Option<Vec<Rect>> {
    let p = on_surface(w, h, paint);
    let (mut out, mut last, mut area): (Vec<Rect>, Vec<(i32, i32)>, i64) = (vec![], vec![], 0);
    for y in (0..h).step_by(2) {
        let on = |x: i32| p.solid(x, y) > 16 || (y + 1 < h && p.solid(x, y + 1) > 16);
        let (mut runs, high, mut x) = (vec![], 2.min(h - y), 0);
        while x < w {
            if on(x) {
                let (from, mut gap) = (x, 0);
                while x < w && gap < 4 {
                    gap = if on(x) { 0 } else { gap + 1 };
                    x += 1
                }
                runs.push((from, x - from - gap));
                area += (x - from - gap) as i64 * high as i64
            }
            x += 1
        }
        if !runs.is_empty() && runs == last {
            let n = out.len();
            out[n - runs.len()..].iter_mut().for_each(|r| r[3] += high)
        } else {
            out.extend(runs.iter().map(|(x, w)| [*x, y, *w, high]))
        }
        last = runs
    }
    if all {
        return Some(out);
    }
    (area > 0 && area as f64 <= w as f64 * h as f64 * 0.985).then_some(out)
}
