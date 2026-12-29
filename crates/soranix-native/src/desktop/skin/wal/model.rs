//! What skin.xml says, the pictures it names, and a window of it as a tree of things.
use super::{is, low, most, num, num_or, xml, xml::Node};
use crate::desktop::{
    font,
    skin::{
        js,
        picture::{round, Pic, Rgb},
        Sheet,
    },
};
use indexmap::IndexMap;
use std::{collections::HashMap, rc::Rc};

pub type Files = IndexMap<String, Vec<u8>>;

/// A name in small letters with / between its folders, never outside the skin.
pub fn path(p: &str) -> String {
    let mut out: Vec<&str> = vec![];
    let p = p.replace('\\', "/").to_lowercase();
    for s in p.split('/') {
        match s {
            ".." => {
                out.pop();
            }
            "" | "." => {}
            s => out.push(s),
        }
    }
    out.join("/")
}
fn last(n: &str) -> &str {
    n.rsplit('/').next().unwrap_or("")
}
/// Without its ending.
fn stem(n: &str) -> Option<(&str, &str)> {
    let (stem, end) = n.rsplit_once('.')?;
    let good = !end.is_empty() && end.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    good.then_some((stem, end))
}
/// A file by the name another one gives it: from that one's folder, from the skin's own, or by its
/// last part alone (some skins were made on systems that don't mind).
pub fn find(files: &Files, name: &str, from: &str) -> String {
    let mut name = name;
    if let Some(rest) = name.strip_prefix('@') {
        if let Some((_, after)) = rest.split_once('@') {
            name = after
        }
    }
    let n = path(name);
    if n.is_empty() {
        return String::new();
    }
    for p in [path(&format!("{from}/{n}")), n.clone()] {
        if files.get(&p).is_some() {
            return p;
        }
    }
    let end = last(&n);
    if let Some(f) = files.keys().find(|f| last(f) == end) {
        return f.clone();
    }
    if stem(end).is_some() {
        return String::new();
    }
    let picture = |f: &&String| {
        stem(f).is_some_and(|(s, e)| matches!(e, "png" | "bmp" | "jpg" | "jpeg" | "gif") && last(s) == end)
    };
    files.keys().find(picture).cloned().unwrap_or_default()
}

/// A picture cut out of a file, ready to draw.
pub type Cut = Rc<Sheet>;
pub struct Font {
    pub node: Rc<Node>,
    /// Its letters are a picture.
    pub bmp: bool,
    pub key: String,
    pub from: (f64, f64),
    /// What a font of letters calls itself.
    pub family: Option<String>,
    pub ink: Option<Rgb>,
}
/// A colour theme: for each group of pictures how much red, green and blue is added.
pub struct Set {
    pub name: String,
    pub of: HashMap<String, Rc<Node>>,
}
/// What each picture is called: its file, once it was found.
pub struct Bitmap {
    pub node: Rc<Node>,
    pub key: String,
}
/// A script and the group it is for.
pub type Script = (Rc<Node>, Option<usize>);

/// Something glides to another place.
#[derive(Clone, Debug)]
pub struct Go {
    pub start: f64,
    pub ms: f64,
    pub from: [f64; 5],
    pub to: Vec<(usize, f64)>,
}
#[derive(Clone, Debug)]
pub enum Row {
    Line,
    Say { label: String, id: f64, check: bool, off: bool },
    More { label: String, of: usize },
    Thing(super::maki::Val),
}
/// A thing in a window, or one that a script made.
#[derive(Clone, Default)]
pub struct Obj {
    pub tag: String,
    pub id: String,
    /// What the skin says about it.
    pub a: HashMap<String, Rc<str>>,
    /// What it is in.
    pub p: Option<usize>,
    pub kids: Vec<usize>,
    pub vis: bool,
    /// 0 to 255.
    pub alpha: f64,
    /// Winamp's own window frame, which the skin only names.
    pub own: bool,
    pub z: usize,
    pub sends: Vec<Rc<Node>>,
    pub place: Option<[f64; 4]>,
    /// A group without a size holds whatever is in it.
    pub free: bool,
    pub size: (f64, f64),
    pub text: Option<String>,
    pub alt: Option<String>,
    /// How long a text is that rolls, and how far it is.
    pub roll: f64,
    pub off: f64,
    pub rolled: i64,
    pub on: i32,
    pub val: Option<f64>,
    pub hold: Option<f64>,
    pub down: bool,
    pub over: bool,
    pub hover: bool,
    /// Which of the small windows' pictures is under the mouse, the first one, and how many show.
    pub over2: Option<usize>,
    pub first: usize,
    pub show: usize,
    /// Pictures that move.
    pub frame: f64,
    pub speed: f64,
    pub again: bool,
    pub run: bool,
    pub f0: Option<f64>,
    pub f1: Option<f64>,
    pub since: Option<f64>,
    pub took: Option<f64>,
    pub aim: Vec<(usize, f64)>,
    pub go: Option<Go>,
    /// What a script made: a menu's or a list's rows, a timer's time, a map.
    pub items: Vec<Row>,
    pub ms: f64,
    pub due: Option<f64>,
    pub map: Option<Cut>,
    pub was: String,
    /// The window it is the outermost thing of.
    pub win: Option<usize>,
    pub hands: Option<(usize, bool)>,
    pub vis_colors: Option<Rc<[Rgb; 24]>>,
}
impl Obj {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.a.get(k).map(|v| &**v)
    }
    pub fn num(&self, k: &str) -> f64 {
        num(self.get(k))
    }
    pub fn is(&self, k: &str) -> bool {
        is(self.get(k))
    }
    /// Yes, unless the skin says no.
    pub fn unless(&self, k: &str) -> bool {
        self.get(k).is_none_or(|v| is(Some(v)))
    }
    pub fn low(&self, k: &str) -> String {
        low(self.get(k).unwrap_or(""))
    }
    /// `None`, too, when it is there but empty.
    pub fn full(&self, k: &str) -> Option<&str> {
        self.get(k).filter(|v| !v.is_empty())
    }
}
/// A window: which one, its outermost thing, and how big it is.
#[derive(Clone)]
pub struct Layout {
    pub cont: String,
    pub o: usize,
    pub w: f64,
    pub h: f64,
    pub scripts: Vec<Script>,
    pub layouts: Vec<String>,
}
#[derive(Default)]
pub struct Wal {
    pub files: Files,
    pub name: String,
    pub bitmaps: HashMap<String, Bitmap>,
    pub fonts: IndexMap<String, Font>,
    colors: HashMap<String, String>,
    pub n_colors: usize,
    groups: HashMap<String, (usize, Rc<Node>)>,
    xui: HashMap<String, (usize, Rc<Node>)>,
    pub conts: IndexMap<String, Rc<Node>>,
    pub sets: Vec<Set>,
    pub set: usize,
    alias: HashMap<String, String>,
    pub pics: HashMap<String, Pic>,
    cuts: HashMap<String, Option<Cut>>,
    pub lines: HashMap<String, Option<(Cut, f64)>>,
    pub scripts: Vec<Script>,
    /// Everything there is, in any window.
    pub objs: Vec<Obj>,
    n: usize,
    includes: usize,
    serial: usize,
    pub live: super::live::Live,
}
const PARTS: [&str; 4] = ["elements", "groupdef", "container", "gammaset"];
/// The frames of Winamp's own windows, by the names skins use.
const FRAMES: [(&str, &str); 4] = [
    ("wasabi:standardframe:status", "wasabi.standardframe.statusbar"),
    ("wasabi:standardframe:nostatus", "wasabi.standardframe.nostatusbar"),
    ("wasabi:standardframe:modal", "wasabi.standardframe.modal"),
    ("wasabi:standardframe:static", "wasabi.standardframe.static"),
];
impl Wal {
    /// Everything skin.xml, and what it includes, has.
    pub fn parse(files: Files) -> Self {
        let mut w = Self { files, ..Default::default() };
        let root = xml::read(&js::file(w.files.get("skin.xml").map_or(&[], |f| f)));
        w.walk(&root.k, "", 0, None);
        w
    }
    fn walk(&mut self, nodes: &[Rc<Node>], dir: &str, depth: usize, mut into: Option<&mut Node>) {
        if depth > most::DEPTH {
            return;
        }
        let dir_rc: Rc<str> = dir.into();
        for n in nodes {
            let id = n.low("id");
            if n.t == "include" {
                let f = find(&self.files, n.get("file").unwrap_or(""), dir);
                if f.is_empty() {
                    continue;
                }
                self.includes += 1;
                if self.includes > most::INCLUDES {
                    continue;
                }
                let sub = xml::read(&js::file(&self.files[&f]));
                let dir = &f[..f.rfind('/').map_or(0, |i| i + 1)];
                self.walk(&sub.k, dir, depth + 1, into.as_deref_mut());
                continue;
            }
            let here = Rc::new(Node { t: n.t.clone(), a: n.a.clone(), k: vec![], dir: dir_rc.clone() });
            let mut own = Node::clone(&here);
            let kept = into.is_some() && !PARTS.contains(&n.t.as_str());
            let named = !id.is_empty();
            match n.t.as_str() {
                "bitmap" if named => {
                    self.bitmaps.insert(id, Bitmap { node: here, key: String::new() });
                }
                "bitmapfont" | "truetypefont" if named => {
                    let bmp = n.t == "bitmapfont";
                    let font = Font { node: here, bmp, key: String::new(), from: (0., 0.), family: None, ink: None };
                    self.fonts.insert(id, font);
                }
                "color" if named => {
                    let value = n.get("value").filter(|v| !v.is_empty()).or(n.get("color")).unwrap_or("");
                    self.colors.insert(id, value.into());
                }
                "elementalias" if named => {
                    self.alias.insert(id, n.low("target"));
                }
                "bitmap" | "bitmapfont" | "truetypefont" | "color" | "elementalias" | "skininfo" => {}
                "gammaset" => {
                    let groups = n.k.iter().filter(|g| g.t == "gammagroup");
                    self.sets.push(Set {
                        name: n.get("id").unwrap_or("").into(),
                        of: groups.map(|g| (g.low("id"), g.clone())).collect(),
                    })
                }
                "script" => {
                    // (one for the whole skin)
                    if into.is_none() {
                        self.scripts.push((here, None))
                    }
                }
                "groupdef" => {
                    self.serial += 1;
                    let serial = self.serial;
                    self.walk(&n.k, dir, depth + 1, Some(&mut own));
                    let (g, tag) = (Rc::new(own), n.low("xuitag"));
                    let newer = |old: Option<&(usize, Rc<Node>)>| old.is_none_or(|o| o.0 < serial);
                    if named && newer(self.groups.get(&id)) {
                        self.groups.insert(id, (serial, g.clone()));
                    }
                    if n.get("xuitag").is_some_and(|t| !t.is_empty()) && newer(self.xui.get(&tag)) {
                        self.xui.insert(tag, (serial, g));
                    }
                    continue;
                }
                "container" => {
                    let new = named && !self.conts.contains_key(&id);
                    if new {
                        self.conts.insert(id.clone(), here);
                    }
                    self.walk(&n.k, dir, depth + 1, Some(&mut own));
                    if new {
                        self.conts.insert(id, Rc::new(own));
                    }
                    continue;
                }
                "elements" => {
                    self.walk(&n.k, dir, depth + 1, into.as_deref_mut());
                    continue;
                }
                _ => {
                    self.walk(&n.k, dir, depth + 1, if kept { Some(&mut own) } else { None });
                }
            }
            if let Some(into) = into.as_deref_mut().filter(|_| kept) {
                into.k.push(Rc::new(own))
            }
        }
    }
    /// A skin, read, with its pictures. (one that is damaged, or far too big, is just not there)
    pub fn open(files: Files, name: &str) -> Result<Self, String> {
        if !files.contains_key("skin.xml") {
            return Err("There is no skin.xml in it".into());
        }
        let mut w = Self::parse(files);
        w.name = name.into();
        w.n_colors = w.colors.len();
        if w.conts.is_empty() {
            return Err("There is no window in it".into());
        }
        for b in w.bitmaps.values_mut() {
            b.key = find(&w.files, b.node.get("file").unwrap_or(""), &b.node.dir);
        }
        let mut want: Vec<String> = w.bitmaps.values().map(|b| b.key.clone()).collect();
        for f in w.fonts.values_mut() {
            let file = f.node.get("file").unwrap_or("");
            match w.bitmaps.get(&low(file)).filter(|_| f.bmp) {
                Some(b) => {
                    f.key = b.key.clone();
                    f.from = (num(b.node.get("x")), num(b.node.get("y")))
                }
                None => f.key = find(&w.files, file, &f.node.dir),
            }
            if f.bmp {
                want.push(f.key.clone())
            }
        }
        for f in w.fonts.values_mut().filter(|f| !f.bmp && !f.key.is_empty()).take(12) {
            f.family = font::borrow(&w.files[&f.key]);
        }
        want.retain(|k| !k.is_empty());
        want.sort();
        want.dedup();
        for (k, p) in Pic::read_all(want.iter().map(|k| (k.as_str(), w.files[k].as_slice())).collect()) {
            if p.w <= most::SIDE && p.h <= most::SIDE {
                w.pics.insert(k, p);
            }
        }
        Ok(w)
    }
    pub fn font(&self, id: &str) -> Option<&str> {
        let id = low(id);
        let real = if self.fonts.contains_key(&id) { &id } else { self.alias.get(&id)? };
        self.fonts.get_key_value(real).map(|f| f.0.as_str())
    }
    /// Another colour theme.
    pub fn themed(&mut self, set: usize) {
        self.set = set;
        self.cuts.clear();
        self.lines.clear();
    }
    /// A picture by its name, cut out of its file, in the colours of the theme.
    pub fn pic(&mut self, id: &str) -> Option<Cut> {
        let id = low(id);
        if id.is_empty() {
            return None;
        }
        if let Some(c) = self.cuts.get(&id) {
            return c.clone();
        }
        let cut = match super::draw::own_button(&id) {
            Some(p) if !self.bitmaps.contains_key(&id) => Some(p),
            _ => self.cut(&id),
        };
        let cut = cut.map(|p| Rc::new(Sheet::new(p)));
        self.cuts.insert(id, cut.clone());
        cut
    }
    fn cut(&self, id: &str) -> Option<Pic> {
        let b = self.bitmaps.get(id).or_else(|| self.bitmaps.get(self.alias.get(id)?))?;
        let (n, p) = (|k: &str| num(b.node.get(k)), self.pics.get(&b.key)?);
        let (x, y) = (n("x"), n("y"));
        let side = |v: f64, whole: f64| if v != 0. { v.min(whole) } else { whole };
        let (w, h) = (side(n("w"), p.w as f64 - x), side(n("h"), p.h as f64 - y));
        if !(w >= 1. && h >= 1. && x >= 0. && y >= 0.) {
            return None;
        }
        let mut out = p.part(x as i32, y as i32, w as i32, h as i32);
        if let Some(group) = b.node.get("gammagroup") {
            self.gamma(group, &mut out)
        }
        Some(out)
    }
    /// A picture, as big as it is asked for: each pixel the nearest one.
    pub fn sized(&mut self, id: &str, b: &Cut, w: i32, h: i32) -> Option<Cut> {
        if w <= 0 || h <= 0 || w > most::SIDE || h > most::SIDE {
            return None;
        }
        if (b.w, b.h) == (w, h) {
            return Some(b.clone());
        }
        let key = format!("{}\n{w}\n{h}", low(id));
        if let Some(c) = self.cuts.get(&key) {
            return c.clone();
        }
        // (a thing that glides has a new size each time: they aren't all kept)
        if self.cuts.len() > 1500 {
            self.cuts.retain(|k, _| !k.contains('\n'))
        }
        let cut = Some(Rc::new(Sheet::new(b.stretched(w, h))));
        self.cuts.insert(key, cut.clone());
        cut
    }
    /// A colour in the theme's shade.
    pub fn shift(&self, group: Option<&str>, rgb: Rgb) -> Rgb {
        let Some(s) = self.sets.get(self.set).and_then(|s| s.of.get(&low(group.unwrap_or("")))) else {
            return rgb;
        };
        Shade::of(s).on(rgb)
    }
    pub fn gamma(&self, group: &str, p: &mut Pic) {
        let Some(s) = self.sets.get(self.set).and_then(|s| s.of.get(&low(group))) else {
            return;
        };
        let value = s.get("value").unwrap_or("");
        if group.is_empty() || (!is(s.get("gray")) && !is(s.get("boost")) && !value.contains(|c| matches!(c, '1'..='9'))) {
            return;
        }
        let (shade, mut last) = (Shade::of(s), None);
        for px in p.px.chunks_exact_mut(4).filter(|p| p[3] > 0) {
            let c = [px[0], px[1], px[2]];
            let new = match last {
                Some((was, new)) if was == c => new,
                _ => shade.on(c),
            };
            last = Some((c, new));
            px[..3].copy_from_slice(&new)
        }
        p.settle()
    }
    /// A colour: "r,g,b", #rrggbb, or the name of one the skin has.
    pub fn color(&self, v: Option<&str>) -> Option<Rgb> {
        let mut v = v?.to_owned();
        for _ in 0..4 {
            let t = v.trim_start();
            let digits = t.bytes().take_while(u8::is_ascii_digit).count();
            if v.is_empty() || t.starts_with('#') || (digits > 0 && t[digits..].trim_start().starts_with(',')) {
                break;
            }
            let id = low(&v);
            let other = || self.alias.get(&id).and_then(|a| self.colors.get(a));
            v = self.colors.get(&id).filter(|c| !c.is_empty()).or_else(other)?.clone();
        }
        let t = v.trim();
        if let Some(hex) = t.strip_prefix('#').and_then(|h| h.get(..6)) {
            if hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                let c = u32::from_str_radix(hex, 16).ok()?;
                return Some([(c >> 16) as u8, (c >> 8) as u8, c as u8]);
            }
        }
        let n: Vec<u8> = v.split(',').map(|c| round(num(Some(c))).clamp(0., 255.) as u8).collect();
        Some([*n.first()?, *n.get(1)?, *n.get(2)?])
    }

    // ---- the things in a window

    pub fn has_group(&self, id: &str) -> bool {
        self.groups.contains_key(id)
    }
    pub fn made(&mut self, tag: &str) -> usize {
        self.objs.push(Obj { tag: tag.into(), vis: true, alpha: 255., ms: 1000., ..Default::default() });
        self.objs.len() - 1
    }
    /// One more, if there is room for it.
    pub fn count(&mut self) -> bool {
        self.n += 1;
        self.n <= most::THINGS
    }
    pub fn make(&mut self, node: &Rc<Node>, p: Option<usize>, scripts: &mut Vec<Script>, depth: usize) -> Option<usize> {
        if depth > most::DEPTH || !self.count() {
            return None;
        }
        let z = self.n;
        let frame = FRAMES.iter().find(|f| f.0 == node.t);
        let named = |w: &Self, id: &str| w.groups.get(id).map(|g| g.1.clone());
        let xui = self.xui.get(&node.t).map(|g| g.1.clone()).or_else(|| named(self, frame?.1));
        let mut node = node.clone();
        let own = xui.is_none() && frame.is_some();
        if own {
            // (Winamp's own frame: its title, its x, and what is inside)
            let content = node.get("content").unwrap_or("").to_owned();
            let mut k = vec![
                Node::new("layer", &[("id", "mousetrap"), ("x", "0"), ("y", "0"), ("w", "0"), ("h", "15"), ("relatw", "1"), ("rectrgn", "1")], vec![]),
                Node::new(
                    "text",
                    &[("id", "window.titlebar.title"), ("x", "0"), ("y", "0"), ("w", "0"), ("h", "0"), ("ghost", "1"), ("alpha", "0")],
                    vec![],
                ),
            ];
            if !content.is_empty() {
                let a = [("id", content.as_str()), ("x", "5"), ("y", "15"), ("w", "-10"), ("h", "-20"), ("relatw", "1"), ("relath", "1")];
                k.push(Node::new("group", &a, vec![]))
            }
            let a = [
                ("id", "close"),
                ("action", "CLOSE"),
                ("x", "-16"),
                ("relatx", "1"),
                ("y", "3"),
                ("image", "wasabi.button.close"),
                ("downimage", "wasabi.button.close.pressed"),
            ];
            k.push(Node::new("button", &a, vec![]));
            let mut a: Vec<_> = node.a.iter().filter(|a| a.0 != "id" && a.0 != "content").cloned().collect();
            a.extend([("id".into(), String::new()), ("content".into(), String::new())]);
            node = Rc::new(Node { t: "group".into(), a, k: k.into_iter().map(Rc::new).collect(), dir: node.dir.clone() });
        }
        let def = xui.clone().or_else(|| {
            let group = node.t == "group" || node.t == "cfggroup";
            named(self, &node.low("id")).filter(|_| group)
        });
        let mut a: HashMap<String, Rc<str>> = HashMap::new();
        for (k, v) in def.iter().flat_map(|d| &d.a).chain(&node.a) {
            a.insert(k.clone(), v.as_str().into());
        }
        let mut id = node.low("id");
        if let Some(x) = xui.as_ref().filter(|_| id.is_empty()) {
            id = x.low("id")
        }
        let tag = if def.is_some() && node.t != "layout" { "group".into() } else { node.t.clone() };
        let mut o = Obj { tag, id, a, p, own, z, ms: 1000., ..Default::default() };
        o.vis = o.unless("visible");
        o.alpha = num_or(Some(o.get("alpha").unwrap_or("255")), 0.).clamp(0., 255.);
        if let Some(v) = o.get("activealpha") {
            // (the look of a window in front)
            o.alpha = num(Some(v)).clamp(0., 255.)
        }
        if o.tag == "animatedlayer" {
            o.speed = num_or(o.get("speed"), 200.);
            o.again = o.unless("autoreplay");
            o.run = o.is("autoplay")
        }
        self.objs.push(o);
        let me = self.objs.len() - 1;
        if let Some(def) = &def {
            self.fill(me, def, scripts, depth, &mut vec![])
        }
        self.fill(me, &node, scripts, depth, &mut vec![]);
        // (what the frame holds, by name)
        let content = self.objs[me].full("content").map(String::from).filter(|_| xui.is_some());
        if let Some(content) = content.filter(|c| self.groups.contains_key(&low(c))) {
            let group = Rc::new(Node::new("group", &[("id", &content), ("fitparent", "1")], vec![]));
            if let Some(kid) = self.make(&group, Some(me), scripts, depth + 1) {
                self.objs[me].kids.push(kid)
            }
        }
        for n in std::mem::take(&mut self.objs[me].sends) {
            for id in n.low("target").split(';') {
                let Some(t) = self.get(me, id) else { continue };
                if n.t == "hideobject" {
                    self.objs[t].vis = false;
                    continue;
                }
                for (k, v) in n.a.iter().filter(|a| a.0 != "target") {
                    self.set(t, k, v)
                }
            }
        }
        Some(me)
    }
    fn fill(&mut self, me: usize, from: &Rc<Node>, scripts: &mut Vec<Script>, depth: usize, seen: &mut Vec<*const Node>) {
        if seen.contains(&Rc::as_ptr(from)) {
            return;
        }
        seen.push(Rc::as_ptr(from));
        if let Some(up) = from.get("inherit_group").and_then(|g| self.groups.get(&low(g))).map(|g| g.1.clone()) {
            for (k, v) in &up.a {
                self.objs[me].a.entry(k.clone()).or_insert_with(|| v.as_str().into());
            }
            self.fill(me, &up, scripts, depth, seen)
        }
        for n in &from.k {
            match n.t.as_str() {
                "script" => scripts.push((n.clone(), Some(me))),
                "hideobject" | "sendparams" => self.objs[me].sends.push(n.clone()),
                _ => {
                    if let Some(kid) = self.make(n, Some(me), scripts, depth + 1) {
                        self.objs[me].kids.push(kid)
                    }
                }
            }
        }
    }
    /// Something inside `o`, by its name.
    pub fn get(&self, o: usize, id: &str) -> Option<usize> {
        fn inside(w: &Wal, o: usize, id: &str) -> Option<usize> {
            w.objs[o].kids.iter().find_map(|k| if w.objs[*k].id == id { Some(*k) } else { inside(w, *k, id) })
        }
        inside(self, o, &low(id))
    }
    /// `o` and everything in it.
    pub fn each(&self, o: usize) -> Vec<usize> {
        let (mut out, mut todo) = (vec![], vec![o]);
        while let Some(o) = todo.pop() {
            out.push(o);
            todo.extend(self.objs[o].kids.iter().rev())
        }
        out
    }
    pub fn set(&mut self, o: usize, k: &str, v: &str) {
        let (k, v) = (low(k), js::slice(v, 0, most::TEXT));
        let o = &mut self.objs[o];
        match k.as_str() {
            "visible" => o.vis = is(Some(&v)),
            "alpha" => o.alpha = num(Some(&v)).clamp(0., 255.),
            "text" | "default" => o.text = Some(v.clone()),
            _ => {}
        }
        o.a.insert(k, v.into());
    }
    pub fn layout(&mut self, cont: &str, which: Option<&str>) -> Option<Layout> {
        let c = self.conts.get(cont)?.clone();
        let all: Vec<_> = c.k.iter().filter(|n| n.t == "layout").collect();
        let node = match which.filter(|w| !w.is_empty()) {
            Some(w) => *all.iter().find(|l| l.low("id") == low(w))?,
            None => *all.iter().find(|l| l.low("id") == "normal").or(all.first())?,
        };
        let mut scripts: Vec<Script> = c.k.iter().filter(|n| n.t == "script").map(|n| (n.clone(), None)).collect();
        let o = self.make(node, None, &mut scripts, 0)?;
        for s in &mut scripts {
            s.1.get_or_insert(o);
        }
        let bg = self.objs[o].get("background").map(String::from).and_then(|b| self.pic(&b));
        let size = |k: &str, own: Option<i32>, or: f64| {
            let n = |k: &str| Some(self.objs[o].num(k)).filter(|n| *n > 0.);
            let own = own.filter(|n| *n > 0).map(f64::from);
            n(k).or(own).or_else(|| n(&format!("default_{k}"))).or_else(|| n(&format!("minimum_{k}"))).unwrap_or(or)
        };
        let w = size("w", bg.as_ref().map(|b| b.w), 275.).clamp(1., 1600.);
        let h = size("h", bg.as_ref().map(|b| b.h), 116.).clamp(1., 1200.);
        self.objs[o].size = (w, h);
        Some(Layout { cont: cont.into(), o, w, h, scripts, layouts: all.iter().map(|l| l.low("id")).collect() })
    }

    // ---- where a thing is

    /// x, y, width and height inside its parent. `relatx = 1`: counted from the parent's right
    /// edge; `relatw = 1`: as wide as the parent, and w more; `%`: hundredths of it.
    pub fn place(&mut self, o: usize) -> [f64; 4] {
        let Some(p) = self.objs[o].p else {
            let (w, h) = self.objs[o].size;
            return [0., 0., w, h];
        };
        if let Some(b) = self.objs[o].place {
            return b;
        }
        let [_, _, pw, ph] = self.place(p);
        if self.objs[o].is("fitparent") {
            self.objs[o].place = Some([0., 0., pw, ph]);
            return [0., 0., pw, ph];
        }
        let rel = |v: f64, r: Option<&str>, whole: f64| match r {
            Some("%") => whole * v / 100.,
            r if is(r) => whole + v,
            _ => v,
        };
        let me = &self.objs[o];
        let x = rel(me.num("x"), me.get("relatx"), pw);
        let y = rel(me.num("y"), me.get("relaty"), ph);
        let own = |k: &str, r: &str| me.get(k).is_none() || (me.num(k) == 0. && !me.is(r));
        let mut w = (!own("w", "relatw")).then(|| rel(me.num("w"), me.get("relatw"), pw));
        let mut h = (!own("h", "relath")).then(|| rel(me.num("h"), me.get("relath"), ph));
        if w.is_none() || h.is_none() {
            let (nw, nh) = self.natural(o);
            w = w.or(Some(nw));
            h = h.or(Some(nh))
        }
        let (mut w, mut h) = (w.unwrap_or(0.), h.unwrap_or(0.));
        let me = &mut self.objs[o];
        me.free = me.tag == "group" && (w == 0. || h == 0.);
        if me.tag == "group" {
            if w == 0. {
                w = pw - x
            }
            if h == 0. {
                h = ph - y
            }
        } else if me.tag == "text" && h == 0. {
            h = num_or(me.get("fontsize"), 11.) + 2.
        }
        let b = [round(x), round(y), round(w).max(0.), round(h).max(0.)];
        me.place = Some(b);
        b
    }
    /// As big as its picture.
    fn natural(&mut self, o: usize) -> (f64, f64) {
        let me = &self.objs[o];
        let of = |k: &str| me.full(k).map(String::from);
        let image = of("image");
        let first = if me.tag == "nstatesbutton" {
            Some(me.get("image").unwrap_or("undefined").to_owned() + "0")
        } else {
            image.clone().or(of("background")).or(of("stopbitmap")).or(of("playbitmap")).or(of("thumb"))
        };
        let film = (me.tag == "animatedlayer").then(|| (me.num("framewidth"), me.num("frameheight"), me.num("h"), me.get("framewidth").is_some_and(|f| !f.is_empty())));
        let b = first.and_then(|n| self.pic(&n)).or_else(|| self.pic(&image?));
        let Some((w, h)) = b.map(|b| (b.w as f64, b.h as f64)) else {
            return (0., 0.);
        };
        let or = |n: f64, or: f64| if n != 0. { n } else { or };
        match film {
            Some((fw, fh, own, across)) => (or(fw, w), or(fh, if across { h } else { or(own, h) })),
            None => (w, h),
        }
    }
    /// It isn't where it was.
    pub fn moved(&mut self, o: usize) {
        for k in self.each(o) {
            self.objs[k].place = None
        }
    }
    /// Its place in the window.
    pub fn at(&mut self, o: usize) -> (f64, f64) {
        let (mut x, mut y, mut k) = (0., 0., o);
        while let Some(p) = self.objs[k].p {
            let b = self.place(k);
            x += b[0];
            y += b[1];
            k = p
        }
        (x, y)
    }
    pub fn top(&self, mut o: usize) -> usize {
        while let Some(p) = self.objs[o].p {
            o = p
        }
        o
    }
}
struct Shade {
    gray: bool,
    boost: bool,
    by: [f64; 3],
}
impl Shade {
    fn of(s: &Node) -> Self {
        let mut v = s.get("value").unwrap_or("").split(',').map(|n| num(Some(n)) / 4096.);
        let mut next = || v.next().unwrap_or(0.);
        Self { gray: is(s.get("gray")), boost: is(s.get("boost")), by: [next(), next(), next()] }
    }
    fn on(&self, rgb: Rgb) -> Rgb {
        let mut c = rgb.map(f64::from);
        if self.gray {
            let (low, high) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
            c = [(low + high) / 2.; 3]
        }
        std::array::from_fn(|i| {
            let b = if self.boost { 128. + c[i] / 2. } else { c[i] };
            round(b * (1. + self.by[i])).clamp(0., 255.) as u8
        })
    }
}
