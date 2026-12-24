//! Windows Media Player skins (.wmz), as Soranix on Electron reads them (wmz.js). Such a skin is a
//! ZIP with a .wms file, which says what windows there are and what lies where in them, with
//! pictures and scripts.
//!
//! The scripts come from strangers: `run` steps through them, and they see only the skin and what
//! `world` hands them. Nothing there gives them files, the network or other programs, and play,
//! stop, volume... listen to a script only while you are clicking on the skin yourself.
mod draw;
#[cfg(test)]
pub mod export;
mod live;
mod run;
mod script;
#[cfg(test)]
mod tests;
mod view;
mod world;
pub use live::Win;
use super::{
    gif::Film,
    js,
    picture::{Pic, Rgb},
    wal::{
        draw::State,
        live::{Act, Place},
        model::{find, Files},
        xml::{self, Node},
    },
    Sheet,
};
use gtk::{cairo, gdk};
use indexmap::IndexMap;
use run::{Host, Val};
use std::{
    cell::OnceCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};
pub use view::View;

/// What a skin may use.
mod most {
    pub const THINGS: usize = 4000;
    pub const NEST: usize = 60;
    pub const SIDE: i32 = 4096;
    pub const W: f64 = 1600.;
    pub const H: f64 = 1200.;
    pub const TIMER: f64 = 40.;
    /// Pixels, all pictures together.
    pub const PIXELS: i64 = 90_000_000;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub name: String,
    pub artist: String,
    pub album: String,
    /// In seconds.
    pub len: f64,
}
/// A song of the playlist window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    pub artist: String,
    pub len: f64,
    pub on: bool,
}
/// What the player shows right now.
#[derive(Clone, Default)]
pub struct Now {
    pub song: Option<Song>,
    /// In seconds.
    pub at: f64,
    pub rows: Rc<Vec<Row>>,
    pub row: Option<usize>,
    pub picked: Rc<Vec<usize>>,
    /// What an empty playlist says.
    pub empty: &'static str,
    /// 0 to 100, and -100 to 100.
    pub vol: f64,
    pub pan: f64,
    pub shuffle: bool,
    pub repeat: bool,
    pub state: State,
    /// -12 to 12.
    pub eq: [f64; 10],
    pub eq_on: bool,
    pub presets: Rc<Vec<(String, [f64; 10])>>,
    /// The Visualizer's looks, and which one is on.
    pub looks: Rc<Vec<String>>,
    pub look: usize,
    /// Its picture changes.
    pub moves: bool,
    /// How long Soranix runs, in milliseconds.
    pub clock: f64,
}
impl Now {
    /// The picture in the skin browser: always the same songs.
    pub fn sample() -> Self {
        let rows = [("First song", 225.), ("Second song", 252.), ("Third song", 178.), ("Last one", 320.)];
        let row = |(i, (n, len)): (usize, &(&str, f64))| Row { name: (*n).into(), artist: "Some Artist".into(), len: *len, on: i == 0 };
        Self {
            song: Some(Song { name: "First song".into(), artist: "Some Artist".into(), album: "An Album".into(), len: 225. }),
            at: 83.,
            rows: Rc::new(rows.iter().enumerate().map(row).collect()),
            row: Some(0),
            vol: 75.,
            state: State::Playing,
            eq_on: true,
            looks: Rc::new(vec!["Bars".into()]),
            ..Default::default()
        }
    }
}

/// A colour in a .wms. `Button`: a button that names none (see `button`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    No,
    Auto,
    Button,
    Is(Rgb),
}
const PINK: Color = Color::Is([255, 0, 255]);
const BLACK: Rgb = [0; 3];
const WHITE: Rgb = [255; 3];
impl Color {
    pub fn read(v: &Val) -> Self {
        let s = v.plain().filter(|_| !v.none()).unwrap_or_default();
        let s = s.trim().to_lowercase();
        let hex = |s: &str| {
            let n = u32::from_str_radix(s, 16).ok().filter(|_| s.bytes().all(|b| b.is_ascii_hexdigit()))?;
            Some(Color::Is([(n >> 16) as u8, (n >> 8) as u8, n as u8]))
        };
        match s.as_str() {
            "" | "none" | "transparent" => return Color::No,
            "auto" => return Color::Auto,
            // (these are other ones on the web than elsewhere)
            "green" => return Color::Is([0, 128, 0]),
            "gray" | "grey" => return Color::Is([128; 3]),
            "maroon" => return Color::Is([128, 0, 0]),
            "purple" => return Color::Is([128, 0, 128]),
            _ => {}
        }
        if let Some(h) = s.strip_prefix('#') {
            return if (1..=6).contains(&h.len()) { hex(h).unwrap_or(Color::No) } else { Color::No };
        }
        if s.len() == 6 {
            if let Some(c) = hex(&s) {
                return c;
            }
        }
        if !(3..=24).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_lowercase()) {
            return Color::No;
        }
        let named = gdk::RGBA::parse(&s).ok();
        named.map_or(Color::No, |c| Color::Is([c.red(), c.green(), c.blue()].map(|v| (v * 255.).round() as u8)))
    }
    pub fn rgb(self) -> Option<Rgb> {
        if let Color::Is(c) = self { Some(c) } else { None }
    }
}
fn near(p: &[u8], c: [u8; 3], by: i32) -> bool {
    (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= by)
}
/// A button that doesn't name its see-through colour: the usual pink, or else a loud colour in its
/// corner.
fn button(p: &mut Pic) {
    let Some(d) = p.px.get(..4) else { return };
    let c = [d[0], d[1], d[2]];
    let loud = d[3] > 0 && c.iter().max().unwrap() - c.iter().min().unwrap() > 120;
    let n = if loud { p.px.chunks_exact(4).filter(|p| near(p, c, 3)).count() } else { 0 };
    let corner = n > 0 && ((n * 4) as f64) < p.px.len() as f64 * 0.95;
    for p in p.px.chunks_exact_mut(4) {
        if near(p, [255, 0, 255], 3) || (corner && near(p, c, 3)) {
            p.fill(0)
        }
    }
}
/// A picture with these colours of it see-through.
fn cleared(mut p: Pic, a: Color, b: Color) -> Pic {
    for (i, k) in [a, b].into_iter().enumerate() {
        let c = match k {
            Color::Button => {
                button(&mut p);
                continue;
            }
            Color::Is(c) => c,
            Color::Auto if p.px.len() >= 4 => [p.px[0], p.px[1], p.px[2]],
            _ => continue,
        };
        if i == 1 && a == b {
            continue;
        }
        for p in p.px.chunks_exact_mut(4).filter(|p| near(p, c, 3)) {
            p.fill(0)
        }
    }
    p
}
/// Does a GIF have more than one picture?
fn moves(b: &[u8]) -> bool {
    let end = b.len().saturating_sub(7);
    let one = |i: &usize| b[*i] == 0x21 && b[i + 1] == 0xf9 && b[i + 2] == 4 && b[i + 7] == 0;
    (13..end).filter(one).nth(1).is_some()
}

/// A picture that is ready to be drawn.
pub struct Cut {
    pic: Sheet,
    /// It is from this moving picture.
    film: Option<usize>,
    hole: OnceCell<Option<Sheet>>,
    blank: OnceCell<bool>,
}
type Ready = Option<Rc<Cut>>;
impl std::ops::Deref for Cut {
    type Target = Sheet;
    fn deref(&self) -> &Sheet {
        &self.pic
    }
}
impl Cut {
    fn new(p: Pic, film: Option<usize>) -> Rc<Self> {
        Rc::new(Self { pic: Sheet::new(p), film, hole: OnceCell::new(), blank: OnceCell::new() })
    }
    /// (a button that is all see-through lies over a drawn one: all of it can be pressed)
    fn blank(&self) -> bool {
        *self.blank.get_or_init(|| {
            let n = self.px.chunks_exact(4).filter(|p| p[3] > 20).count();
            n * 50 < (self.w * self.h) as usize
        })
    }
    /// The picture's shape, with the holes that are in it; `None` when it has none.
    fn hole(&self) -> Option<&Sheet> {
        if self.film.is_some() {
            return None;
        }
        let make = || {
            let (w, h) = (self.w, self.h);
            let mut out = vec![false; (w * h) as usize];
            let mut todo = vec![];
            let mut go = |x: i32, y: i32, todo: &mut Vec<(i32, i32)>| {
                if x >= 0 && y >= 0 && x < w && y < h && !out[(y * w + x) as usize] && self.solid(x, y) < 20 {
                    out[(y * w + x) as usize] = true;
                    todo.push((x, y))
                }
            };
            (0..w).for_each(|x| {
                go(x, 0, &mut todo);
                go(x, h - 1, &mut todo)
            });
            (0..h).for_each(|y| {
                go(0, y, &mut todo);
                go(w - 1, y, &mut todo)
            });
            while let Some((x, y)) = todo.pop() {
                for (x, y) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                    go(x, y, &mut todo)
                }
            }
            let around = out.iter().any(|o| *o);
            let holes = out.iter().zip(self.px.chunks_exact(4)).any(|(o, p)| !*o && p[3] < 20);
            if !around || !holes {
                return None;
            }
            let mut p = Pic::new(w, h);
            for (p, _) in p.px.chunks_exact_mut(4).zip(&out).filter(|o| !*o.1) {
                p[3] = 255
            }
            Some(Sheet::new(p))
        };
        self.hole.get_or_init(make).as_ref()
    }
}
struct Moving {
    film: Film,
    i: usize,
    turn: u32,
    due: Option<f64>,
    done: bool,
    /// The cuts made of the picture as it is now.
    keys: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    Script,
    Follow,
    Can,
    Cannot,
}
struct Bind {
    k: String,
    how: How,
    src: Rc<str>,
}
#[derive(Clone)]
struct Glide {
    end: &'static str,
    to: Vec<(&'static str, f64, f64)>,
    ms: f64,
    start: f64,
}
/// A thing in a window: `a` is what the .wms says, `v` what it is now.
#[derive(Default)]
struct Thing {
    tag: String,
    does: &'static str,
    id: String,
    a: Rc<IndexMap<String, String>>,
    v: HashMap<String, Val>,
    p: Option<usize>,
    kids: Rc<Vec<usize>>,
    view: usize,
    z: usize,
    bind: Vec<Bind>,
    busy: Vec<String>,
    set: HashSet<String>,
    told: Vec<String>,
    glide: Vec<Glide>,
    items: Vec<String>,
    hover: bool,
    down: bool,
    over: bool,
    /// Its handle is held.
    hold: bool,
    /// A list: its first row, the song it went to by itself, its scrollbar (rows that fit, how long
    /// the handle is, how far it goes).
    first: usize,
    follow: Option<String>,
    bar: Option<(f64, f64)>,
    /// A text that is too long: how far it rolls, how far it is, when it last moved.
    roll: f64,
    off: f64,
    rolled: i64,
}
#[rustfmt::skip]
const KINDS: &[(&str, &str, &str)] = &[
    ("playbutton", "button", "play"), ("pausebutton", "button", "pause"), ("stopbutton", "button", "stop"),
    ("nextbutton", "button", "next"), ("prevbutton", "button", "previous"), ("ffwdbutton", "button", "fastforward"),
    ("rewbutton", "button", "fastreverse"), ("mutebutton", "button", "mute"), ("returnbutton", "button", "return"),
    ("shufflebutton", "button", "shuffle"), ("repeatbutton", "button", "loop"), ("imagebutton", "button", ""),
    ("ejectbutton", "button", "eject"), ("minimizebutton", "button", "minimize"), ("closebutton", "button", "close"),
    ("itemsplaylist", "playlist", ""), ("minimizeelement", "buttonelement", "minimize"), ("closeelement", "buttonelement", "close"),
    ("playelement", "buttonelement", "play"), ("pauseelement", "buttonelement", "pause"), ("stopelement", "buttonelement", "stop"),
    ("nextelement", "buttonelement", "next"), ("prevelement", "buttonelement", "previous"), ("ffwdelement", "buttonelement", "fastforward"),
    ("rewelement", "buttonelement", "fastreverse"), ("muteelement", "buttonelement", "mute"), ("returnelement", "buttonelement", "return"),
    ("shuffleelement", "buttonelement", "shuffle"), ("repeatelement", "buttonelement", "loop"), ("volumeslider", "slider", "volume"),
    ("seekslider", "slider", "seek"), ("balanceslider", "slider", "balance"), ("progressbar", "slider", "progress"),
    ("currentpositiontext", "text", "position"), ("statustext", "text", "status"), ("tracknametext", "text", "name"),
    ("wmpvideo", "video", ""), ("wmpeffects", "effects", ""), ("dropdownplaylist", "text", "name"),
];
fn yes_no(k: &str) -> bool {
    matches!(
        k,
        "visible" | "enabled" | "down" | "sticky" | "passthrough" | "backgroundtiled" | "tiled" | "slide" | "useforegroundprogress" | "scrolling"
            | "wordwrap" | "showbackground" | "windowless" | "windowed" | "resizable" | "titlebar" | "radio" | "fullscreen" | "bypass"
            | "enhancedaudio" | "enable" | "enablesplinetension" | "columnsvisible" | "maintainaspectratio" | "stretchtofit" | "shrinktofit"
            | "tabstop" | "dropdownvisible"
    )
}
fn a_number(k: &str) -> bool {
    matches!(
        k,
        "left" | "top" | "width" | "height" | "zindex" | "min" | "max" | "value" | "alphablend" | "bordersize" | "fontsize" | "scrollingamount"
            | "scrollingdelay" | "minwidth" | "minheight" | "maxwidth" | "maxheight" | "timerinterval" | "foregroundprogress"
    )
}
/// What something is before anyone says so.
fn start(k: &str) -> Val {
    match k {
        "visible" | "enabled" | "tabstop" | "slide" => true.into(),
        "down" | "sticky" | "passthrough" | "showbackground" => false.into(),
        "left" | "top" | "zindex" | "min" | "bordersize" | "foregroundprogress" | "textwidth" => Val::Num(0.),
        "alphablend" => Val::Num(255.),
        "max" => Val::Num(100.),
        "fontsize" => Val::Num(10.),
        "scrollingamount" => Val::Num(6.),
        "scrollingdelay" => Val::Num(85.),
        "direction" => "horizontal".into(),
        "horizontalalignment" => "left".into(),
        "verticalalignment" => "top".into(),
        "uptooltip" | "downtooltip" | "tooltip" => "".into(),
        _ => Val::Undef,
    }
}
fn num_or(v: &Val, or: f64) -> f64 {
    let n = match v {
        Val::Num(n) => *n,
        Val::Str(s) => js::parse_float(s),
        _ => return or,
    };
    if n.is_finite() { n.clamp(-32768., 32768.) } else { or }
}
fn num(v: &Val) -> f64 {
    num_or(v, 0.)
}
fn is(v: &Val) -> bool {
    match v {
        Val::Bool(b) => *b,
        Val::Num(n) => *n != 0.,
        Val::Str(s) => matches!(s.trim().to_lowercase().as_str(), "true" | "yes" | "1" | "-1"),
        _ => false,
    }
}
/// What a script gave, as a text.
fn said(v: &Val) -> String {
    v.plain().map_or("[object Object]".into(), |s| s.to_string())
}
/// As a text; nothing is "".
fn text(v: &Val) -> String {
    if v.none() { String::new() } else { said(v) }
}
fn typed(tag: &str, k: &str, v: Val) -> Val {
    if k == "value" && matches!(tag, "text" | "editbox" | "listbox" | "popup") {
        return if matches!(v, Val::Str(_)) { v } else { text(&v).into() };
    }
    if yes_no(k) {
        return is(&v).into();
    }
    if a_number(k) {
        return Val::Num(num_or(&v, if k == "alphablend" { 255. } else { 0. }));
    }
    if matches!(v, Val::Obj(_) | Val::Host(_)) { "".into() } else { v }
}
/// "jscript:..." and its friends.
fn bound(s: &str) -> Option<(How, &str)> {
    let (how, rest) = s.split_once(':')?;
    let how = match how.trim().to_lowercase().as_str() {
        "jscript" | "javascript" => How::Script,
        "wmpprop" => How::Follow,
        "wmpenabled" => How::Can,
        "wmpdisabled" => How::Cannot,
        _ => return None,
    };
    Some((how, rest.trim()))
}
/// An on/off value nobody can read, as `visible="wmppprop:..."` with a letter too many: Media Player
/// leaves such a one as it was.
fn odd(k: &str, s: &str) -> bool {
    let t = s.trim().to_lowercase();
    let number = |t: &str| t.strip_prefix('-').unwrap_or(t).bytes().all(|b| b.is_ascii_digit() || b == b'.');
    yes_no(k) && matches!(start(k), Val::Bool(_)) && !matches!(t.as_str(), "true" | "false" | "yes" | "no") && !number(&t) && bound(s).is_none()
}
/// A text with words but no place, size, colour or anything else is no label: skins keep sentences
/// for their scripts like that ("Insert an audio CD..."). Media Player never showed them.
fn spare(n: &Node) -> bool {
    let words = n.get("value").is_some_and(|v| {
        let v = v.to_lowercase();
        !["wmpprop:", "wmpenabled:", "wmpdisabled:", "jscript:"].iter().any(|p| v.starts_with(p))
    });
    let plain = |k: &str| matches!(k, "id" | "value" | "tooltip" | "uptooltip" | "downtooltip" | "enabled" | "tabstop");
    words && n.a.iter().all(|a| plain(&a.0))
}
fn handler(k: &str) -> bool {
    k.starts_with("on") || k.ends_with("_onchange")
}
fn seen(tag: &str) -> bool {
    matches!(
        tag,
        "subview" | "button" | "buttongroup" | "slider" | "customslider" | "text" | "editbox" | "playlist" | "video" | "effects" | "listbox" | "popup"
    )
}
pub fn clock(s: f64) -> String {
    let s = s.floor().max(0.) as u64;
    let hours = if s >= 3600 { format!("{:02}:", s / 3600) } else { String::new() };
    format!("{hours}{:02}:{:02}", s / 60 % 60, s % 60)
}

pub struct Wmz {
    pub name: String,
    files: Files,
    dir: String,
    /// The .wms file's own script.
    own: String,
    theme: Rc<Node>,
    nodes: Vec<Rc<Node>>,
    pics: HashMap<String, Pic>,
    films: Vec<Moving>,
    moving: HashMap<String, usize>,
    /// Which file a name means.
    names: HashMap<String, String>,
    cuts: HashMap<String, Ready>,
    things: Vec<Thing>,
    free: Vec<usize>,
    views: Vec<Option<View>>,
    /// The windows that are open, in that order.
    open: Vec<usize>,
    /// Its first window, and the one that is the player.
    base: Option<usize>,
    player: Option<usize>,
    todo: Vec<(&'static str, String)>,
    pub now: Now,
    pub live: bool,
    hand: Option<f64>,
    left: bool,
    preset: Option<usize>,
    /// What scripts keep with the player for a while.
    center: IndexMap<String, Val>,
    /// What the skin wants to be remembered; `told` instead while its picture is made.
    pub kept: IndexMap<String, String>,
    pub changed: bool,
    told: IndexMap<String, String>,
    pub screen: (f64, f64),
    pub acts: Vec<Act>,
    pub note: Vec<String>,
    /// The window that is painted: it remembers which moving pictures it shows.
    painting: Option<usize>,
    films_now: Vec<usize>,
    /// Only its shape is asked: a visual is a plain box then.
    outline: bool,
    /// Without words and lists: what never looks different.
    plain: bool,
    shot: Option<usize>,
    ruler: Option<cairo::Context>,
    asked: f64,
    seed: u64,
}
impl Wmz {
    /// A skin, read, with its pictures.
    pub fn open(files: Files, name: &str) -> Result<Self, String> {
        let read = |f: &str| xml::read(&js::file(&files[f])).k.iter().find(|n| n.t == "theme").cloned();
        let folder = |f: &str| f[..f.rfind('/').map_or(0, |i| i + 1)].to_owned();
        fn known(files: &Files, n: &Node, dir: &str) -> usize {
            let own = n.a.iter().filter(|(k, v)| k.ends_with("image") && !find(files, v, dir).is_empty()).count();
            own + n.k.iter().map(|k| known(files, k, dir)).sum::<usize>()
        }
        // (more than one .wms: the one whose pictures are there)
        let mut best: Option<(usize, String, Rc<Node>)> = None;
        let mut any = false;
        for f in files.keys().filter(|f| f.ends_with(".wms")) {
            any = true;
            let Some(t) = read(f) else { continue };
            let n = known(&files, &t, &folder(f));
            if best.as_ref().is_none_or(|b| n > b.0) {
                best = Some((n, f.clone(), t))
            }
        }
        if !any {
            return Err("There is no .wms in it".into());
        }
        let views = |t: &Rc<Node>| t.k.iter().filter(|n| n.t == "view").cloned().collect::<Vec<_>>();
        let Some((at, theme, nodes)) = best.map(|(_, at, t)| (at, t.clone(), views(&t))).filter(|b| !b.2.is_empty()) else {
            return Err("There is no window in it".into());
        };
        let picture = |f: &&String| [".png", ".bmp", ".jpg", ".jpeg", ".gif"].iter().any(|e| f.ends_with(e));
        let keys: Vec<&String> = files.keys().filter(picture).collect();
        let mut read = Pic::read_all(keys.iter().map(|k| (k.as_str(), files[*k].as_slice())).collect());
        let order: HashMap<&str, usize> = keys.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
        read.sort_by_key(|p| order.get(p.0.as_str()).copied());
        let (mut room, mut pics, mut films, mut moving) = (most::PIXELS, HashMap::new(), vec![], HashMap::new());
        for (k, p) in read {
            if p.w > most::SIDE || p.h > most::SIDE {
                continue;
            }
            room -= p.w as i64 * p.h as i64;
            if room < 0 {
                continue;
            }
            if k.ends_with(".gif") && moves(&files[&k]) {
                if let Some(film) = Film::open(files[&k].clone()) {
                    moving.insert(k.clone(), films.len());
                    films.push(Moving { film, i: 0, turn: 0, due: None, done: false, keys: vec![] })
                }
            }
            pics.insert(k, p);
        }
        let own = at.rsplit('/').next().unwrap_or("");
        Ok(Self {
            name: name.into(),
            dir: folder(&at),
            own: format!("{}js", own.strip_suffix("wms").unwrap_or(own)),
            files,
            theme,
            nodes,
            pics,
            films,
            moving,
            names: HashMap::new(),
            cuts: HashMap::new(),
            things: vec![],
            free: vec![],
            views: vec![],
            open: vec![],
            base: None,
            player: None,
            todo: vec![],
            now: Now::sample(),
            live: false,
            hand: None,
            left: false,
            preset: None,
            center: Self::center(),
            kept: IndexMap::new(),
            changed: false,
            told: IndexMap::new(),
            screen: (1920., 1080.),
            acts: vec![],
            note: vec![],
            painting: None,
            films_now: vec![],
            outline: false,
            plain: false,
            shot: None,
            ruler: super::wal::draw::scratch(),
            asked: f64::MIN,
            seed: 0,
        })
    }

    // ---- pictures

    fn film_used(&mut self, a: usize) {
        let Some(v) = self.painting else { return };
        let was = self.views[v].as_ref().is_some_and(|v| v.films.contains(&a));
        if !self.films_now.contains(&a) {
            if !was {
                self.rewind(a)
            }
            self.films_now.push(a)
        }
    }
    /// A moving picture that comes back starts again.
    fn rewind(&mut self, a: usize) {
        if self.films[a].i > 0 {
            self.frame(a, 0)
        }
        let a = &mut self.films[a];
        (a.turn, a.due, a.done) = (0, None, false)
    }
    fn frame(&mut self, a: usize, i: usize) {
        self.films[a].i = i;
        for k in std::mem::take(&mut self.films[a].keys) {
            self.cuts.remove(&k);
        }
    }
    fn keep(&mut self, k: String, c: Ready) -> Ready {
        if let Some(a) = c.as_ref().and_then(|c| c.film) {
            self.films[a].keys.push(k.clone())
        }
        self.cuts.insert(k, c.clone());
        c
    }
    /// The file a name in the .wms means.
    fn file(&mut self, name: &Val) -> Option<(Rc<str>, String)> {
        let Val::Str(name) = name else { return None };
        if name.is_empty() {
            return None;
        }
        if let Some(f) = self.names.get(&**name) {
            return Some((name.clone(), f.clone()));
        }
        let res = name.get(..4).is_some_and(|r| r.eq_ignore_ascii_case("res:"));
        let f = if res { String::new() } else { find(&self.files, name, &self.dir) };
        self.names.insert(name.to_string(), f.clone());
        Some((name.clone(), f))
    }
    /// A picture with one colour of it see-through.
    fn pic(&mut self, name: &Val, a: Color, b: Color) -> Ready {
        let (name, at) = self.file(name)?;
        let film = self.moving.get(&at).copied();
        if let Some(a) = film {
            self.film_used(a)
        }
        let id = format!("{name}\x01{a:?}\x01{b:?}");
        if let Some(c) = self.cuts.get(&id) {
            return c.clone();
        }
        let p = match film {
            Some(a) => {
                let a = &mut self.films[a];
                Some(a.film.show(a.i).clone())
            }
            None => self.pics.get(&at).cloned(),
        };
        self.keep(id, p.map(|p| Cut::new(cleared(p, a, b), film)))
    }
    /// The picture of a thing; `k`: which one, or "" for its first.
    fn pic_of(&mut self, o: usize, k: &str) -> Ready {
        let tag = self.things[o].tag.clone();
        let own = match tag.as_str() {
            "subview" | "view" | "playlist" => "backgroundimage",
            _ => "image",
        };
        let file = self.val(o, if k.is_empty() { own } else { k });
        if file.none() {
            return None;
        }
        let clear = match self.val(o, "transparencycolor") {
            Val::Undef if tag == "button" => Color::Button,
            Val::Undef => PINK,
            c => Color::read(&c),
        };
        let clip = self.color(o, "clippingcolor");
        let mask = if clip != Color::No && tag != "subview" && tag != "view" { self.val(o, "clippingimage") } else { Val::Undef };
        if !mask.truth() {
            return self.pic(&file, clear, clip);
        }
        // (cut to the shape of another picture)
        let b = self.pic(&file, clear, Color::No);
        let id = format!("mask\x01{}\x01{}\x01{clear:?}\x01{clip:?}", text(&file), text(&mask));
        if let Some(c) = self.cuts.get(&id) {
            return c.clone();
        }
        let m = if b.is_some() { self.pic(&mask, clip, Color::No) } else { None };
        let out = match (&b, m) {
            (Some(b), Some(m)) => Some(Cut::new(inside(b, &m), b.film)),
            _ => b,
        };
        self.keep(id, out)
    }

    // ---- values

    fn make(&mut self, v: usize, node: &Rc<Node>, p: Option<usize>, deep: usize) -> Option<usize> {
        let view = self.views[v].as_mut()?;
        if view.n >= most::THINGS || deep > most::NEST {
            return None;
        }
        view.n += 1;
        let z = view.n;
        let (tag, does) = KINDS.iter().find(|k| k.0 == node.t).map_or((node.t.as_str(), ""), |k| (k.1, k.2));
        let mut a: IndexMap<String, String> = node.a.iter().cloned().collect();
        if node.t == "text" && spare(node) {
            a.insert("visible".into(), "false".into());
        }
        let id = node.get("id").unwrap_or("").to_owned();
        let me = Thing { tag: tag.into(), does, id: id.clone(), a: Rc::new(a), p, view: v, z, ..Default::default() };
        let o = match self.free.pop() {
            Some(o) => {
                self.things[o] = me;
                o
            }
            None => {
                self.things.push(me);
                self.things.len() - 1
            }
        };
        if !id.is_empty() {
            self.view(v).ids.entry(id.to_lowercase()).or_insert(o);
        }
        let kids: Vec<usize> = node.k.iter().filter_map(|k| self.make(v, k, Some(o), deep + 1)).collect();
        self.things[o].kids = Rc::new(kids);
        Some(o)
    }
    fn view(&mut self, v: usize) -> &mut View {
        self.views[v].as_mut().expect("a view that is open")
    }
    /// The window it is in has to be drawn again.
    fn dirty(&mut self, o: usize) {
        let v = self.things[o].view;
        if let Some(Some(v)) = self.views.get_mut(v) {
            v.dirty = true
        }
    }
    /// A value: set already, or worked out now from the .wms ("jscript:..." once; "wmpprop:..." is
    /// followed all the time).
    fn val(&mut self, o: usize, k: &str) -> Val {
        let me = &self.things[o];
        if let Some(v) = me.v.get(k) {
            return v.clone();
        }
        let a = me.a.clone();
        let Some(s) = a.get(k).filter(|_| !handler(k)) else { return Val::Undef };
        if me.busy.iter().any(|b| b == k) {
            return start(k);
        }
        self.things[o].busy.push(k.into());
        let v = if odd(k, s) {
            start(k)
        } else {
            let v = self.raw(o, k, s);
            typed(&self.things[o].tag, k, v)
        };
        let me = &mut self.things[o];
        me.busy.retain(|b| b != k);
        me.v.insert(k.into(), v.clone());
        v
    }
    fn raw(&mut self, o: usize, k: &str, s: &str) -> Val {
        let Some((how, src)) = bound(s) else {
            let res = s.trim_start().get(..4).is_some_and(|r| r.eq_ignore_ascii_case("res:"));
            return if res { "" } else { s }.into();
        };
        let v = self.things[o].view;
        if how == How::Script {
            return self.run(v, src, Some(o), &[]);
        }
        let src: Rc<str> = src.split(';').next().unwrap_or("").trim().into();
        if !self.things[o].bind.iter().any(|b| b.k == k) {
            self.things[o].bind.push(Bind { k: k.into(), how, src: src.clone() })
        }
        self.bound(o, how, &src)
    }
    fn bound(&mut self, o: usize, how: How, src: &str) -> Val {
        if how == How::Follow {
            let v = self.things[o].view;
            return self.run(v, src, Some(o), &[]);
        }
        let on = self.can(&src.rsplit('.').next().unwrap_or("").to_lowercase());
        (on == (how == How::Can)).into()
    }
    fn n(&mut self, o: usize, k: &str) -> f64 {
        num(&self.val(o, k))
    }
    fn off(&mut self, o: usize, k: &str) -> bool {
        matches!(self.val(o, k), Val::Bool(false))
    }
    fn on(&mut self, o: usize, k: &str) -> bool {
        matches!(self.val(o, k), Val::Bool(true))
    }
    fn color(&mut self, o: usize, k: &str) -> Color {
        Color::read(&self.val(o, k))
    }
    fn low(&mut self, o: usize, k: &str) -> String {
        text(&self.val(o, k)).to_lowercase()
    }
    fn has(&self, o: usize, k: &str) -> bool {
        self.things[o].a.contains_key(k) || self.things[o].v.contains_key(k)
    }
    /// How wide (high) a thing is, also when it doesn't say.
    fn size(&mut self, o: usize, k: &str) -> f64 {
        let v = self.val(o, k);
        let me = &self.things[o];
        if !matches!(v, Val::Undef) && (num(&v) > 0. || (me.v.contains_key(k) && me.set.contains(k)) || me.a.contains_key(k)) {
            return num(&v);
        }
        let wide = k == "width";
        let side = |b: &Cut| if wide { b.w } else { b.h } as f64;
        let (tag, p) = (me.tag.clone(), me.p);
        match tag.as_str() {
            "customslider" => {
                let f = self.val(o, "positionimage");
                return self.pic(&f, Color::No, Color::No).map_or(0., |b| side(&b));
            }
            "buttonelement" => return p.map_or(0., |p| self.size(p, k)),
            _ => {}
        }
        let mut b = self.pic_of(o, "");
        if b.is_none() && tag == "buttongroup" {
            let f = self.val(o, "mappingimage");
            b = self.pic(&f, Color::No, Color::No)
        }
        if tag == "slider" {
            for k in ["backgroundimage", "foregroundimage", "thumbimage"] {
                b = b.or_else(|| self.pic_of(o, k))
            }
        }
        if let Some(b) = b {
            return side(&b);
        }
        match tag.as_str() {
            "text" if wide => self.text_width(o).ceil() + 2.,
            "text" => (self.font_size(o) * 1.35).ceil(),
            "button" => 20.,
            "subview" | "view" => {
                let mut most = 0f64;
                for c in self.things[o].kids.clone().iter().filter(|c| seen(&self.things[**c].tag)).copied().collect::<Vec<_>>() {
                    most = most.max(self.n(c, if wide { "left" } else { "top" }) + self.size(c, k))
                }
                most
            }
            _ => 0.,
        }
    }
    fn place(&mut self, o: usize) -> [f64; 4] {
        [self.n(o, "left"), self.n(o, "top"), self.size(o, "width").max(0.), self.size(o, "height").max(0.)]
    }
    /// Where it is in its window.
    fn at(&mut self, o: usize) -> (f64, f64) {
        let (mut x, mut y, mut k) = (0., 0., o);
        while let Some(p) = self.things[k].p {
            x += self.n(k, "left");
            y += self.n(k, "top");
            k = p
        }
        (x, y)
    }
    fn is_loose(&self, o: usize) -> bool {
        let v = self.things[o].view;
        self.things[o].tag == "subview" && self.views[v].as_ref().is_some_and(|v| v.loose)
    }
    /// Some skins hide a part and then show parts inside it: when nothing would be left to see,
    /// those are shown.
    fn loose(&mut self, o: usize) -> Vec<usize> {
        let kids = self.things[o].kids.clone();
        let own = |w: &Self, k: usize| w.things[k].tag == "subview" && w.things[k].v.contains_key("visible");
        kids.iter().copied().filter(|k| own(self, *k) && !self.off(*k, "visible")).collect()
    }
    fn shown(&mut self, o: usize) -> bool {
        let mut at = Some(o);
        while let Some(o) = at {
            at = self.things[o].p;
            if (at.is_some() && self.off(o, "visible") && !self.is_loose(o)) || matches!(self.val(o, "alphablend"), Val::Num(n) if n < 3.) {
                return false;
            }
        }
        true
    }
    fn can_press(&mut self, o: usize) -> bool {
        let up = self.things[o].p.filter(|_| self.things[o].tag == "buttonelement");
        !self.off(o, "enabled") && up.is_none_or(|p| !self.off(p, "enabled"))
    }
    /// A thing got another size: what stands at its right or bottom moves, what is stretched grows.
    fn grow(&mut self, o: usize, k: &str, d: f64) {
        if d == 0. {
            return;
        }
        let wide = k == "width";
        let (align, pos) = if wide { ("horizontalalignment", "left") } else { ("verticalalignment", "top") };
        for c in self.things[o].kids.clone().iter().copied() {
            match self.low(c, align).as_str() {
                "right" | "bottom" => {
                    let to = self.n(c, pos) + d;
                    self.put_calm(c, pos, Val::Num(to), true)
                }
                "center" => {
                    let to = self.n(c, pos) + d / 2.;
                    self.put_calm(c, pos, Val::Num(to), true)
                }
                "stretch" => {
                    let to = (self.size(c, k) + d).max(0.);
                    self.put_calm(c, k, Val::Num(to), true)
                }
                _ => {}
            }
        }
    }
    /// Another value for a thing. The skin hears about it (`value_onchange="..."`).
    fn put(&mut self, o: usize, k: &str, v: Val) {
        self.put_calm(o, k, v, false)
    }
    fn put_calm(&mut self, o: usize, k: &str, v: Val, calm: bool) {
        let tag = self.things[o].tag.clone();
        match tag.as_str() {
            "view" if self.view_set(o, k, &v) => return,
            "equalizersettings" if self.eq_set(k, &v) => return,
            "effects" if self.effects_get(k).is_some() => {
                if k == "currentpreset" {
                    self.look_set(&v)
                }
                return;
            }
            _ => {}
        }
        let mut v = typed(&tag, k, v);
        let size = matches!(k, "width" | "height");
        if size && num(&v) < 0. {
            v = Val::Num(0.)
        }
        let was = if size { Val::Num(self.size(o, k)) } else { self.val(o, k) };
        let me = &mut self.things[o];
        me.set.insert(k.into());
        me.bind.retain(|b| b.k != k);
        me.v.insert(k.into(), v.clone());
        if was.is(&v) {
            return;
        }
        if k == "down" && v.truth() {
            if let Some(p) = self.things[o].p.filter(|p| self.on(*p, "radio")) {
                for s in self.things[p].kids.clone().iter().copied().filter(|s| *s != o) {
                    if self.val(s, "down").truth() {
                        self.things[s].v.insert("down".into(), false.into());
                    }
                }
            }
        }
        self.dirty(o);
        if size {
            self.grow(o, k, num(&v) - num(&was));
            if tag == "subview" && !calm {
                self.tell(o, "onresize", &[]);
            }
        }
        let on = format!("{k}_onchange");
        if self.things[o].a.contains_key(&on) {
            self.tell(o, &on, &[]);
        }
    }
    fn run(&mut self, v: usize, src: &str, o: Option<usize>, given: &[(&str, Val)]) -> Val {
        let Some(Some(view)) = self.views.get(v) else { return Val::Undef };
        let e = view.engine.clone();
        let r = e.start(&mut world::See { w: self, v }, src, o.map(Host::Thing), given);
        if let Some(e) = r.error {
            self.say(v, &js::slice(src, 0, 60), &e)
        }
        if r.stopped {
            self.view(v).stops += 1
        }
        r.v
    }
    fn say(&mut self, v: usize, what: &str, e: &str) {
        if self.note.len() < 60 {
            let id = self.view(v).id.clone();
            self.note.push(format!("{id}: {what} -> {e}"))
        }
    }
    /// Something happened to a thing: what does the skin do then? False: it says nothing about it.
    fn tell(&mut self, o: usize, what: &str, given: &[(&str, Val)]) -> bool {
        let (a, v) = (self.things[o].a.clone(), self.things[o].view);
        let Some(s) = a.get(what).filter(|s| !s.is_empty()) else { return false };
        if self.views[v].as_ref().is_none_or(|v| v.off || v.stops > 8) {
            return false;
        }
        if !self.things[o].told.iter().any(|t| t == what) {
            self.things[o].told.push(what.into());
            self.run(v, s, Some(o), given);
            self.things[o].told.retain(|t| t != what)
        }
        true
    }
    fn glide(&mut self, o: usize, to: &[(&'static str, f64)], ms: f64, end: &'static str) {
        let mut all = vec![];
        for (k, to) in to {
            let from = match *k {
                "width" | "height" => self.size(o, k),
                k => num_or(&self.val(o, k), num(&start(k))),
            };
            all.push((*k, from, *to))
        }
        let g = Glide { end, to: all, ms: ms.clamp(0., 20_000.), start: self.now.clock };
        let me = &mut self.things[o];
        me.glide.retain(|g| g.end != end);
        me.glide.push(g);
        let v = me.view;
        self.view(v).gliding = true
    }
}
/// What of a picture is inside the shape of another one.
fn inside(b: &Pic, m: &Pic) -> Pic {
    let mut out = b.clone();
    for (y, x) in (0..b.h).flat_map(|y| (0..b.w).map(move |x| (y, x))) {
        let a = m.solid(x, y);
        if a == 0 {
            out.clear(x, y)
        } else if a < 255 {
            let i = ((y * b.w + x) * 4 + 3) as usize;
            out.px[i] = (out.px[i] as u32 * a as u32 / 255) as u8
        }
    }
    out
}
