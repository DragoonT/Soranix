//! The skins' scripts. A .maki: the kinds of things it knows, the calls it makes, its variables,
//! its texts, what happens when, and the instructions themselves, carried out one by one.
use super::{
    model::{Obj, Wal},
    most,
};
use crate::desktop::skin::js;
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Val {
    #[default]
    Null,
    Num(f64),
    Str(Rc<str>),
    /// A thing, by its number.
    Obj(usize),
}
impl Val {
    pub fn num(&self) -> f64 {
        match self {
            Val::Null => 0.,
            Val::Num(n) => *n,
            Val::Str(s) => js::number(s),
            Val::Obj(_) => f64::NAN,
        }
    }
    /// `+v || 0`
    pub fn n(&self) -> f64 {
        Some(self.num()).filter(|n| !n.is_nan()).unwrap_or(0.)
    }
    pub fn yes(&self) -> bool {
        match self {
            Val::Null => false,
            Val::Num(n) => *n != 0. && !n.is_nan(),
            Val::Str(s) => !s.is_empty(),
            Val::Obj(_) => true,
        }
    }
    /// As a text, "" for nothing.
    pub fn say(&self) -> String {
        match self {
            Val::Null => String::new(),
            Val::Num(n) => js::text(*n),
            Val::Str(s) => s.to_string(),
            Val::Obj(_) => "[object Object]".into(),
        }
    }
    pub fn obj(&self) -> Option<usize> {
        if let Val::Obj(o) = self { Some(*o) } else { None }
    }
}
impl From<&str> for Val {
    fn from(s: &str) -> Self {
        Val::Str(s.into())
    }
}
impl From<String> for Val {
    fn from(s: String) -> Self {
        Val::Str(s.into())
    }
}
/// A value and its kind: 2 whole number, 3 and 4 number, 5 yes or no, 6 text, 7 a thing.
#[derive(Clone, Debug)]
pub struct Cell {
    pub t: u8,
    pub v: Val,
}
impl From<Val> for Cell {
    fn from(v: Val) -> Self {
        let t = match &v {
            Val::Str(_) => 6,
            Val::Num(n) if n.is_finite() && n.fract() == 0. => 2,
            Val::Num(_) => 4,
            _ => 7,
        };
        Cell { t, v }
    }
}
impl From<f64> for Cell {
    fn from(n: f64) -> Self {
        Val::Num(n).into()
    }
}
impl From<bool> for Cell {
    fn from(b: bool) -> Self {
        Cell { t: 5, v: Val::Num(f64::from(u8::from(b))) }
    }
}
fn cast(t: u8, v: &Val) -> Val {
    match t {
        2 => Val::Num(js::int(v.n()) as f64),
        3 | 4 => Val::Num(v.n()),
        5 => Val::Num(f64::from(u8::from(v.yes()))),
        6 => match v {
            Val::Str(s) if s.len() <= most::TEXT => v.clone(),
            v => js::slice(&v.say(), 0, most::TEXT).into(),
        },
        _ => v.obj().map_or(Val::Null, Val::Obj),
    }
}
fn same(a: &Val, b: &Val) -> bool {
    let or = |v: &Val| if *v == Val::Null { Val::Num(0.) } else { v.clone() };
    or(a) == or(b)
        || match (a, b) {
            (Val::Num(n), Val::Str(s)) | (Val::Str(s), Val::Num(n)) => *n == js::number(s),
            _ => false,
        }
}
pub struct Var {
    pub t: u8,
    pub v: Val,
    /// It stands for all things of a kind (`k`: the variable it is about).
    pub cls: bool,
    pub sys: bool,
    pub k: Option<usize>,
}
pub type Op = (u8, u32, i32);
/// A script, read.
#[derive(Default)]
pub struct Prog {
    pub types: Vec<String>,
    /// The names of its calls, in small letters.
    pub calls: Vec<Rc<str>>,
    pub vars: Vec<Var>,
    /// What happens when: for each event a variable and the instruction to begin at.
    pub on: HashMap<String, Vec<(usize, usize)>>,
    pub ops: Rc<Vec<Op>>,
    pub group: Option<usize>,
    pub param: String,
    /// It ran too long.
    pub dead: bool,
    /// Its window is gone.
    pub gone: bool,
}
fn with_place(op: u8) -> bool {
    matches!(op, 16 | 17 | 18 | 25)
}
/// `None` for a file that isn't one.
pub fn read(b: &[u8]) -> Option<Prog> {
    if b.len() < 24 || b[0] != 0x46 || b[1] != 0x47 {
        return None;
    }
    struct Bytes<'a>(&'a [u8], usize);
    impl Bytes<'_> {
        fn u32(&mut self) -> Option<u32> {
            self.1 += 4;
            Some(u32::from_le_bytes(self.0.get(self.1 - 4..self.1)?.try_into().ok()?))
        }
        fn u16(&mut self) -> Option<u16> {
            self.1 += 2;
            Some(u16::from_le_bytes(self.0.get(self.1 - 2..self.1)?.try_into().ok()?))
        }
        fn text(&mut self) -> Option<String> {
            let n = self.u16()? as usize;
            self.1 += n;
            Some(js::latin(self.0.get(self.1 - n..self.1)?))
        }
        fn count(&mut self, size: usize) -> Option<usize> {
            Some(self.u32()? as usize).filter(|n| n.saturating_mul(size) <= self.0.len())
        }
    }
    let (mut f, mut p) = (Bytes(b, 8), Prog::default());
    for _ in 0..f.count(16)? {
        let t = f.0.get(f.1..f.1 + 4)?;
        p.types.push(t.iter().map(|b| format!("{b:02x}")).collect());
        f.1 += 16
    }
    for _ in 0..f.count(6)? {
        f.1 += 4;
        p.calls.push(f.text()?.to_lowercase().into())
    }
    for _ in 0..f.count(14)? {
        let v = f.0.get(f.1..f.1 + 14)?;
        f.1 += 14;
        let (t, cls) = (v[0], v[2] != 0 || v[3] != 0);
        let four = [v[4], v[5], v[6], v[7]];
        p.vars.push(if v[1] != 0 || cls {
            Var { t: 7, v: Val::Null, cls, sys: v[13] != 0, k: Some(t as usize) }
        } else {
            let v = match t {
                6 => "".into(),
                3 | 4 => Val::Num(Some(f32::from_le_bytes(four) as f64).filter(|f| f.is_finite()).unwrap_or(0.)),
                5 => Val::Num(f64::from(u8::from(four != [0; 4]))),
                _ => Val::Num(i32::from_le_bytes(four) as f64),
            };
            Var { t, v, cls: false, sys: false, k: None }
        })
    }
    for _ in 0..f.count(6)? {
        let (i, s) = (f.u32()? as usize, f.text()?);
        if let Some(v) = p.vars.get_mut(i) {
            v.v = s.into();
            v.t = 6
        }
    }
    let mut on: Vec<(usize, usize, usize)> = vec![];
    for _ in 0..f.count(12)? {
        let (i, m, at) = (f.u32()? as usize, f.u32()? as usize, f.u32()? as usize);
        if m < p.calls.len() && i < p.vars.len() {
            on.push((m, i, at))
        }
    }
    let n = f.u32()? as usize;
    let code = &b[f.1..b.len().min(f.1.saturating_add(n))];
    let four = |i: usize| code.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (mut ops, mut place, mut i): (Vec<Op>, _, _) = (vec![], HashMap::new(), 0);
    while i < code.len() {
        let (op, at) = (code[i], i);
        i += 1;
        let (mut a, mut k) = (0, -1);
        if matches!(op, 1 | 3 | 16 | 17 | 18 | 24 | 25 | 96 | 112) {
            let Some(v) = four(i) else { break };
            a = v;
            i += 4;
            if op == 112 {
                k = code.get(i).map_or(-1, |b| *b as i32);
                i += 1
            }
            if with_place(op) {
                a = a.wrapping_add(i as u32)
            }
        }
        if op == 24 && four(i).is_some_and(|v| v >> 4 == 0xffff000) {
            i += 4
        }
        place.insert(at, ops.len());
        ops.push((op, a, k))
    }
    let at = |x: usize| place.get(&x).copied().unwrap_or(ops.len());
    for (m, i, x) in on {
        p.on.entry(p.calls[m].to_string()).or_default().push((i, at(x)))
    }
    let moved = ops.iter().map(|o| if with_place(o.0) { (o.0, at(o.1 as usize) as u32, o.2) } else { *o });
    p.ops = Rc::new(moved.collect());
    Some(p)
}
/// How many values each call takes (older scripts don't say it themselves).
pub fn takes(call: &str) -> usize {
    match call {
        "integertostring" | "findobject" | "enumchildren" | "getobject" | "setactivated" | "getitem" | "setdata"
        | "getplayitemmetadatastring" | "getcontainer" | "setalpha" | "stringtointeger" | "setdelay" | "settargeta" | "settargetspeed"
        | "settargety" | "settargetx" | "newdynamiccontainer" | "getlayout" | "settargetw" | "settargeth" | "translate" | "settext"
        | "integertotime" | "strlen" | "strlower" | "getitembyguid" | "getattribute" | "stringtofloat" | "iskeydown" | "getxmlparam"
        | "setmode" | "frac" | "cos" | "sin" | "additem" | "enumitem" | "removeitem" | "finditem" | "setposition" | "urlencode"
        | "urldecode" | "strupper" | "init" | "loadmap" | "random" | "getpath" | "gotoframe" | "getgroup" | "getint" | "getbool"
        | "setalternatetext" | "setautoreplay" | "setenabled" | "setendframe" | "setspeed" | "setstartframe" | "setvolume"
        | "switchtolayout" | "newgroup" | "setscroll" | "navigateurl" | "navigateurlbrowser" | "onsetposition" | "onsetfinalposition"
        | "ontoggle" | "ontextchanged" | "clienttoscreenx" | "clienttoscreeny" | "screentoclientx" | "clienttoscreenh" | "callme"
        | "reversetarget" | "seteqpreamp" | "geteqband" => 1,
        "setxmlparam" | "strleft" | "strright" | "strsearch" | "newitem" | "newattribute" | "floattostring" | "addsubmenu" | "popatxy"
        | "getvalue" | "inregion" | "seteqband" | "getstring" | "setpublicstring" | "getviewportleftfrompoint"
        | "getviewporttopfrompoint" | "getviewportwidthfrompoint" | "getviewportheightfrompoint" | "onsetxuiparam" | "moveto" => 2,
        "getprivateint" | "setprivateint" | "gettoken" | "getprivatestring" | "setprivatestring" | "strmid" => 3,
        "messagebox" | "resize" | "addcommand" | "onnotify" | "onresize" | "snapadjust" => 4,
        "sendaction" => 6,
        "onaction" => 7,
        _ => 0,
    }
}
/// What lies on the pile: a variable itself, or a value.
#[derive(Clone)]
enum Item {
    Var(usize),
    Own(Cell),
}
/// One run of a script. A menu stops it, and it goes on with the choice.
pub struct Machine {
    prog: usize,
    ip: usize,
    pile: Vec<Item>,
    back: Vec<usize>,
    steps: usize,
    done: bool,
    v: Val,
}
/// What a script answered: its value, whether it asks us to leave it, and how many heard it.
#[derive(Default)]
pub struct Told {
    pub v: Val,
    pub done: bool,
    pub n: usize,
}
impl Machine {
    fn pop(&mut self) -> Item {
        self.pile.pop().unwrap_or(Item::Own(0f64.into()))
    }
}
impl Wal {
    fn cell(&self, p: usize, i: &Item) -> Cell {
        match i {
            Item::Var(x) => {
                let v = &self.live.progs[p].vars[*x];
                Cell { t: v.t, v: v.v.clone() }
            }
            Item::Own(c) => c.clone(),
        }
    }
    /// Another value for what was on the pile.
    fn give(&mut self, p: usize, i: Item, v: &Val) -> Item {
        match i {
            Item::Var(x) => {
                let var = &mut self.live.progs[p].vars[x];
                var.v = cast(var.t, v);
                Item::Var(x)
            }
            Item::Own(c) => Item::Own(Cell { t: c.t, v: cast(c.t, v) }),
        }
    }
    pub fn run(&mut self, prog: usize, at: usize, args: &[Val]) -> Told {
        let pile = args.iter().rev().map(|v| Item::Own(v.clone().into())).collect();
        self.step(Machine { prog, ip: at, pile, back: vec![], steps: 0, done: false, v: Val::Num(0.) })
    }
    /// The menu a script waited for was answered.
    pub fn choose(&mut self, id: f64) {
        if let Some(mut m) = self.live.waits.take() {
            if !self.live.progs[m.prog].gone {
                m.pile.push(Item::Own(id.into()));
                self.step(m);
            }
        }
    }
    fn step(&mut self, mut m: Machine) -> Told {
        let p = m.prog;
        let ops = self.live.progs[p].ops.clone();
        while let Some(&(op, x, k)) = ops.get(m.ip) {
            m.steps += 1;
            if m.steps > most::STEPS || m.pile.len() > 4000 {
                self.live.progs[p].dead = true;
                break;
            }
            m.ip += 1;
            let x = x as usize;
            macro_rules! pop {
                () => {{
                    let i = m.pop();
                    self.cell(p, &i)
                }};
            }
            macro_rules! push {
                ($t:expr, $v:expr) => {
                    m.pile.push(Item::Own(Cell { t: $t, v: Val::Num($v) }))
                };
            }
            // (a number stays what it is, NaN too)
            let num = |c: &Cell| if let Val::Num(n) = c.v { n } else { c.v.n() };
            let bit = |b: bool| f64::from(u8::from(b));
            match op {
                1 => {
                    let known = x < self.live.progs[p].vars.len();
                    m.pile.push(if known { Item::Var(x) } else { Item::Own(0f64.into()) })
                }
                2 => {
                    m.pop();
                }
                3 => {
                    let c = pop!();
                    if let Some(v) = self.live.progs[p].vars.get_mut(x) {
                        v.v = cast(v.t, &c.v)
                    }
                }
                8 | 9 => {
                    let (b, a) = (pop!(), pop!());
                    push!(5, bit(same(&a.v, &b.v) == (op == 8)))
                }
                10..=13 => {
                    let (b, a) = (num(&pop!()), num(&pop!()));
                    push!(5, bit([a > b, a >= b, a < b, a <= b][op as usize - 10]))
                }
                16 => {
                    if !pop!().v.yes() {
                        m.ip = x
                    }
                }
                17 => {
                    if pop!().v.yes() {
                        m.ip = x
                    }
                }
                18 => m.ip = x,
                24 | 112 => {
                    let name = self.live.progs[p].calls.get(x).cloned().unwrap_or("".into());
                    let n = if k >= 0 { k as usize } else { takes(&name) };
                    let a: Vec<Val> = (0..n).map(|_| pop!().v).collect();
                    let o = pop!().v;
                    match self.call(p, &o, &name, &a) {
                        Some(c) => m.pile.push(Item::Own(c)),
                        None => {
                            self.live.waits = Some(m);
                            return Told { v: Val::Num(0.), done: false, n: 1 };
                        }
                    }
                }
                25 => {
                    if m.back.len() >= most::CALLS {
                        self.live.progs[p].dead = true;
                        break;
                    }
                    m.back.push(m.ip);
                    m.ip = x
                }
                33 => match m.back.pop() {
                    Some(ip) => m.ip = ip,
                    None => {
                        m.v = pop!().v;
                        m.ip = ops.len()
                    }
                },
                40 => m.done = true,
                48 => {
                    let (a, b) = (pop!(), m.pop());
                    let b = self.give(p, b, &a.v);
                    m.pile.push(b)
                }
                56..=59 => {
                    let i = m.pop();
                    let was = self.cell(p, &i);
                    let by = if op % 2 == 0 { 1. } else { -1. };
                    let i = self.give(p, i, &Val::Num(num(&was) + by));
                    m.pile.push(if op < 58 { Item::Own(was) } else { i })
                }
                64 => {
                    let (b, a) = (pop!(), pop!());
                    if a.t == 6 || b.t == 6 {
                        let v = js::slice(&(a.v.say() + &b.v.say()), 0, most::TEXT);
                        m.pile.push(Item::Own(Cell { t: 6, v: v.into() }))
                    } else {
                        push!(if a.t == 2 && b.t == 2 { 2 } else { 4 }, num(&a) + num(&b))
                    }
                }
                65 | 66 => {
                    let (b, a) = (pop!(), pop!());
                    let v = if op == 65 { num(&a) - num(&b) } else { num(&a) * num(&b) };
                    push!(if a.t == 2 && b.t == 2 { 2 } else { 4 }, v)
                }
                67 => {
                    let (b, a) = (num(&pop!()), num(&pop!()));
                    push!(4, if b != 0. && !b.is_nan() { a / b } else { 0. })
                }
                68 => {
                    let (b, a) = (num(&pop!()).trunc(), num(&pop!()).trunc());
                    push!(2, if b != 0. && !b.is_nan() { a % b } else { 0. })
                }
                72 | 73 | 88 | 89 => {
                    let (b, a) = (js::int(num(&pop!())), js::int(num(&pop!())));
                    let v = match op {
                        72 => a & b,
                        73 => a | b,
                        88 => a.wrapping_shl(b as u32 & 31),
                        _ => a >> (b & 31),
                    };
                    push!(2, v as f64)
                }
                74 => {
                    let a = pop!();
                    push!(5, bit(!a.v.yes()))
                }
                76 => {
                    let a = pop!();
                    push!(if a.t == 2 { 2 } else { 4 }, -num(&a))
                }
                80 | 81 => {
                    let (b, a) = (pop!().v.yes(), pop!().v.yes());
                    push!(5, bit(if op == 80 { a && b } else { a || b }))
                }
                96 => {
                    let t = self.live.progs[p].types.get(x).cloned().unwrap_or_default();
                    let v = self.new_thing(&t).map_or(Val::Null, Val::Obj);
                    m.pile.push(Item::Own(Cell { t: 7, v }))
                }
                97 => {
                    if let Some(o) = pop!().v.obj() {
                        self.timer(o, false)
                    }
                    push!(2, 0.)
                }
                _ => {}
            }
        }
        Told { v: m.v, done: m.done, n: 1 }
    }
    fn new_thing(&mut self, t: &str) -> Option<usize> {
        let tag = match t {
            "b65b0c5d" => "timer",
            "f47a78f4" => "popup",
            "b53a02b2" => "list",
            "65366038" => "map",
            _ => return None,
        };
        (self.count() && self.has_room()).then(|| self.made(tag))
    }
    /// Is there still room for things that scripts make?
    pub fn has_room(&self) -> bool {
        self.objs.len() < most::THINGS * 4
    }
    /// A timer starts or stops: never too many, none too fast.
    pub fn timer(&mut self, o: usize, on: bool) {
        self.objs[o].due = None;
        let going = self.live.timers.iter().position(|t| *t == o);
        if let Some(i) = going {
            self.live.timers.remove(i);
        }
        if on && self.live.on && self.live.timers.len() < most::TIMERS {
            self.objs[o].due = Some(self.live.now.clock + self.objs[o].ms.max(20.));
            self.live.timers.push(o)
        }
    }
    /// Something happened to `o`: every script that wants to know is told. A variable can stand for
    /// one thing, or for all things of a kind: that one is set to the thing it happened to.
    pub fn tell(&mut self, o: usize, what: &str, args: &[Val]) -> Told {
        self.tell_val(&Val::Obj(o), what, args)
    }
    pub fn tell_val(&mut self, o: &Val, what: &str, args: &[Val]) -> Told {
        let mut out = Told::default();
        if !self.live.on || self.live.nest >= most::NEST {
            return out;
        }
        self.live.nest += 1;
        let all: Vec<usize> = (0..self.live.progs.len()).filter(|p| !self.live.progs[*p].gone).collect();
        for p in all {
            let Some(list) = self.live.progs[p].on.get(what).cloned().filter(|_| !self.live.progs[p].dead) else {
                continue;
            };
            for (v, at) in list {
                let vars = &mut self.live.progs[p].vars;
                let mut hit = vars[v].v == *o && *o != Val::Null;
                if !hit && vars.iter().any(|x| x.cls && x.k == Some(v) && x.v == *o) {
                    vars[v].v = o.clone();
                    hit = true
                }
                if hit {
                    let told = self.run(p, at, args);
                    out.n += 1;
                    out.v = told.v;
                    out.done |= told.done
                }
            }
        }
        self.live.nest -= 1;
        out
    }
    /// Does any script want to know when this happens to `o`?
    pub fn wants(&self, o: usize, what: &str) -> bool {
        let o = Val::Obj(o);
        self.live.progs.iter().filter(|p| !p.dead && !p.gone).any(|p| {
            let one = |b: &(usize, usize)| p.vars[b.0].v == o || p.vars.iter().any(|x| x.cls && x.k == Some(b.0) && x.v == o);
            p.on.get(what).is_some_and(|l| l.iter().any(one))
        })
    }
}
/// (a thing scripts can put rows in)
pub fn holds(o: &Obj) -> bool {
    matches!(o.tag.as_str(), "popup" | "list" | "timer" | "map")
}
