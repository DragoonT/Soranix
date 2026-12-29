//! Steps through a script of a Windows Media Player skin. It sees only plain values, its own
//! objects, and the few things of the player that `World` hands it: no files, no network, no other
//! programs. Steps, call depth, text and list sizes are limited; no script can catch that.
use super::script::{most, parse, Body, Ex, Fun, Op, St, Word};
use crate::desktop::skin::js;
use gtk::glib;
use indexmap::IndexMap;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
};

/// One of the things a script is given; `World` knows what they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Host {
    Thing(usize),
    Event,
    Player,
    Controls,
    Settings,
    Network,
    Theme,
    Center,
    /// The song that plays, and one of the list.
    Now,
    Row(i32),
    List,
    Empty,
    Drive,
    Drives,
    Library,
    Captions,
    Dvd,
    Error,
}
#[derive(Clone, Debug)]
pub enum Val {
    Undef,
    Null,
    Bool(bool),
    Num(f64),
    Str(Word),
    Obj(Rc<Obj>),
    Host(Host),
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
impl From<f64> for Val {
    fn from(n: f64) -> Self {
        Val::Num(n)
    }
}
impl From<bool> for Val {
    fn from(b: bool) -> Self {
        Val::Bool(b)
    }
}
impl Val {
    pub fn truth(&self) -> bool {
        match self {
            Val::Undef | Val::Null => false,
            Val::Bool(b) => *b,
            Val::Num(n) => *n != 0. && !n.is_nan(),
            Val::Str(s) => !s.is_empty(),
            _ => true,
        }
    }
    pub fn none(&self) -> bool {
        matches!(self, Val::Undef | Val::Null)
    }
    /// The same thing: `===`.
    pub fn is(&self, o: &Val) -> bool {
        match (self, o) {
            (Val::Undef, Val::Undef) | (Val::Null, Val::Null) => true,
            (Val::Bool(a), Val::Bool(b)) => a == b,
            (Val::Num(a), Val::Num(b)) => a == b,
            (Val::Str(a), Val::Str(b)) => a == b,
            (Val::Obj(a), Val::Obj(b)) => Rc::ptr_eq(a, b),
            (Val::Host(a), Val::Host(b)) => a == b,
            _ => false,
        }
    }
    fn fun(&self) -> Option<&Rc<Obj>> {
        match self {
            Val::Obj(o) if matches!(o.is, Is::Fun(..) | Is::Native(_)) => Some(o),
            _ => None,
        }
    }
    /// A value that isn't an object, as a text.
    pub fn plain(&self) -> Option<Word> {
        Some(match self {
            Val::Undef => "undefined".into(),
            Val::Null => "null".into(),
            Val::Bool(b) => if *b { "true" } else { "false" }.into(),
            Val::Num(n) => js::text(*n).into(),
            Val::Str(s) => s.clone(),
            _ => return None,
        })
    }
    fn number(&self) -> f64 {
        match self {
            Val::Null => 0.,
            Val::Bool(b) => f64::from(u8::from(*b)),
            Val::Num(n) => *n,
            Val::Str(s) => js::number(s),
            _ => f64::NAN,
        }
    }
}
/// What is built in.
#[derive(Clone, Debug)]
pub enum Native {
    Base(&'static str),
    /// Something that a text, a list, a date... can do.
    Of(Val, Word),
    Host(Host, Word),
}
#[derive(Debug)]
pub enum Is {
    Plain,
    List(RefCell<Vec<Val>>),
    Date(Cell<f64>),
    Pattern(Pattern),
    Fun(Rc<Fun>, Rc<Scope>),
    Native(Native),
}
#[derive(Debug)]
pub struct Pattern {
    re: regex::Regex,
    source: String,
    flags: String,
    all: bool,
    last: Cell<usize>,
}
#[derive(Debug)]
pub struct Obj {
    p: RefCell<IndexMap<Word, Val>>,
    proto: Option<Rc<Obj>>,
    pub is: Is,
}
#[derive(Debug)]
pub struct Scope {
    up: Option<Rc<Scope>>,
    me: Val,
    v: RefCell<HashMap<Word, Val>>,
    /// `with (this)`, or the thing a script stands on.
    o: RefCell<Val>,
}
/// Something that one of the player's things can do, as a value.
pub fn method(h: Host, k: &str) -> Val {
    Val::Obj(Rc::new(Obj { p: Default::default(), proto: None, is: Is::Native(Native::Host(h, k.into())) }))
}
/// Why a script goes no further.
#[derive(Clone, Debug)]
pub enum Stop {
    /// It threw something; a script can catch that.
    Throw(Val),
    /// It used too much; it can't catch that.
    Limit(&'static str),
    /// It lies too deep in itself for this computer.
    Deep,
}
impl Stop {
    pub fn error(m: &str, name: &str) -> Self {
        let p = [("message", m), ("description", m), ("name", name)].map(|(k, v)| (Word::from(k), Val::from(v)));
        let mut p: IndexMap<_, _> = p.into_iter().collect();
        p.insert("number".into(), Val::Num(-1.));
        Stop::Throw(Val::Obj(Rc::new(Obj { p: RefCell::new(p), proto: None, is: Is::Plain })))
    }
    fn wrong(m: &str) -> Self {
        Self::error(m, "TypeError")
    }
}
pub type R<T> = Result<T, Stop>;

/// What a script is given.
pub trait World {
    /// Something by its name, asked again each time.
    fn name(&mut self, id: &str) -> Val;
    /// `k` in small letters.
    fn get(&mut self, h: Host, k: &str) -> Val;
    fn set(&mut self, h: Host, k: &str, v: Val);
    fn call(&mut self, h: Host, k: &str, a: &[Val]) -> Val;
    fn title(&self, h: Host) -> String;
    fn random(&mut self) -> f64;
}

/// What stays between the scripts of one window: its own names, and what was read already.
pub struct Engine {
    left: Cell<i64>,
    deep: Cell<u32>,
    busy: Cell<u32>,
    /// A script inside another one used too much: that one stops as well.
    over: Cell<Option<&'static str>>,
    last: RefCell<Val>,
    kept: RefCell<HashMap<Word, Result<Rc<Body>, Stop>>>,
    top: Rc<Scope>,
    base: HashMap<&'static str, Val>,
    /// Everything that was made: things that hold each other are let go together, at the end.
    made: RefCell<Made>,
}
#[derive(Default)]
struct Made {
    objs: Vec<Weak<Obj>>,
    scopes: Vec<Weak<Scope>>,
    next: usize,
}
impl Drop for Engine {
    fn drop(&mut self) {
        let made = std::mem::take(self.made.get_mut());
        // (first everything is held, then let go of piece by piece: no long chains)
        let objs: Vec<_> = made.objs.iter().filter_map(Weak::upgrade).collect();
        let scopes: Vec<_> = made.scopes.iter().filter_map(Weak::upgrade).collect();
        for o in &objs {
            o.p.borrow_mut().clear();
            if let Is::List(l) = &o.is {
                l.borrow_mut().clear()
            }
        }
        for s in scopes.iter().chain([&self.top]) {
            s.v.borrow_mut().clear();
            s.o.replace(Val::Undef);
        }
    }
}
const BASE: [&str; 17] = [
    "eval", "parseInt", "parseFloat", "isNaN", "isFinite", "escape", "unescape", "encodeURIComponent", "decodeURIComponent", "String",
    "Number", "Boolean", "Array", "Object", "Date", "RegExp", "Error", ];
const MATH: [&str; 18] = [
    "abs", "acos", "asin", "atan", "atan2", "ceil", "cos", "exp", "floor", "log", "max", "min", "pow", "random", "round", "sin", "sqrt", "tan",
];
/// What came out of a piece of script.
#[derive(Debug)]
pub struct Said {
    pub v: Val,
    pub error: Option<String>,
    pub stopped: bool,
}
impl Default for Engine {
    fn default() -> Self {
        let native = |n| Rc::new(Obj { p: Default::default(), proto: None, is: Is::Native(Native::Base(n)) });
        let mut base = HashMap::new();
        for n in BASE {
            base.insert(n, Val::Obj(native(n)));
        }
        let Val::Obj(string) = &base["String"] else { unreachable!() };
        string.p.borrow_mut().insert("fromCharCode".into(), Val::Obj(native("fromCharCode")));
        use std::f64::consts as c;
        let numbers = [
            ("E", c::E),
            ("LN10", c::LN_10),
            ("LN2", c::LN_2),
            ("LOG10E", c::LOG10_E),
            ("LOG2E", c::LOG2_E),
            ("PI", c::PI),
            ("SQRT1_2", c::FRAC_1_SQRT_2),
            ("SQRT2", c::SQRT_2),
        ];
        let mut math: IndexMap<Word, Val> = numbers.into_iter().map(|(k, v)| (k.into(), Val::Num(v))).collect();
        math.extend(MATH.map(|k| (k.into(), Val::Obj(native(k)))));
        base.insert("Math", Val::Obj(Rc::new(Obj { p: RefCell::new(math), proto: None, is: Is::Plain })));
        base.insert("NaN", Val::Num(f64::NAN));
        base.insert("Infinity", Val::Num(f64::INFINITY));
        base.insert("undefined", Val::Undef);
        Self {
            left: Cell::new(0),
            deep: Cell::new(0),
            busy: Cell::new(0),
            over: Cell::new(None),
            last: RefCell::new(Val::Undef),
            kept: Default::default(),
            top: Rc::new(Scope { up: None, me: Val::Undef, v: Default::default(), o: RefCell::new(Val::Undef) }),
            base,
            made: Default::default(),
        }
    }
}
/// How much of the thread's stack is still free.
pub fn stack() -> usize {
    let mark = std::hint::black_box(0u8);
    let here = std::hint::black_box(&mark) as *const u8 as usize;
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
        }
        let (mut low, mut high) = (0, 0);
        // SAFETY: it only writes the two numbers.
        unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
        here.saturating_sub(low)
    }
    #[cfg(not(windows))]
    {
        thread_local!(static FIRST: Cell<usize> = const { Cell::new(0) });
        // (threads have 2 MB at least; the first script starts near their beginning)
        if FIRST.get() == 0 {
            FIRST.set(here)
        }
        1_600_000usize.saturating_sub(FIRST.get().abs_diff(here))
    }
}
/// With less of it a script goes no further.
pub const LOW: usize = 250_000;
impl Engine {
    /// Run one piece of script. `on`: the thing it stands on (its own values are found by name);
    /// `given`: the names that an event brings.
    pub fn start(self: &Rc<Self>, w: &mut dyn World, src: &str, on: Option<Host>, given: &[(&str, Val)]) -> Said {
        let outer = self.busy.get() > 0;
        self.busy.set(self.busy.get() + 1);
        if !outer {
            self.left.set(most::STEPS);
            self.deep.set(0);
            self.over.set(None)
        }
        let deep = self.deep.get();
        let mut r = Run { e: self.clone(), w };
        let done = r.piece(src, on, given);
        let mut said = Said { v: Val::Undef, error: None, stopped: false };
        match done {
            Ok(v) => said.v = v,
            Err(Stop::Throw(v)) => {
                let t = r.text(&v).unwrap_or_else(|_| "error".into());
                said.error = Some(js::slice(&t, 0, 300))
            }
            Err(Stop::Limit(m)) if outer => self.over.set(Some(m)),
            Err(Stop::Limit(m)) => (said.error, said.stopped) = (Some(m.into()), true),
            Err(Stop::Deep) => (said.error, said.stopped) = (Some("Out of stack".into()), true),
        }
        self.busy.set(self.busy.get() - 1);
        self.deep.set(deep);
        said
    }
    #[cfg(test)]
    pub fn has(&self, id: &str) -> bool {
        self.top.v.borrow().get(id).is_some_and(|v| v.fun().is_some())
    }
    fn keep_obj(&self, o: &Rc<Obj>) {
        let mut m = self.made.borrow_mut();
        m.objs.push(Rc::downgrade(o));
        self.sweep(&mut m)
    }
    fn sweep(&self, m: &mut Made) {
        if m.objs.len() + m.scopes.len() > m.next.max(4096) {
            m.objs.retain(|o| o.strong_count() > 0);
            m.scopes.retain(|o| o.strong_count() > 0);
            m.next = (m.objs.len() + m.scopes.len()) * 2
        }
    }
}
enum End {
    Break(Option<Word>),
    Go(Option<Word>),
    Return(Val),
}
struct Run<'a> {
    e: Rc<Engine>,
    w: &'a mut dyn World,
}
type Flow = R<Option<End>>;
/// What to do after one turn of a loop.
enum Turn {
    On,
    Out,
    Up(End),
}
fn turn(r: Option<End>, ls: &[Word]) -> Turn {
    let mine = |l: &Option<Word>| l.as_ref().is_none_or(|l| ls.contains(l));
    match r {
        None => Turn::On,
        Some(End::Break(l)) if mine(&l) => Turn::Out,
        Some(End::Go(l)) if mine(&l) => Turn::On,
        Some(e) => Turn::Up(e),
    }
}
/// A place in a list, when it is one.
fn index(k: &Val) -> Option<usize> {
    match k {
        Val::Num(n) if n.fract() == 0. && *n >= 0. && *n < 9e15 => Some(*n as usize),
        Val::Str(s) => {
            let good = (1..=9).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()) && (s.len() == 1 || !s.starts_with('0'));
            good.then(|| s.parse().ok()).flatten()
        }
        _ => None,
    }
}
fn loose(a: &Val, b: &Val) -> bool {
    match (a, b) {
        _ if a.none() || b.none() => a.none() && b.none(),
        (Val::Str(a), Val::Str(b)) => a == b,
        _ => a.number() == b.number(),
    }
}
fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
/// `(a+)+` and the like can take forever; what is refused here is refused in Electron, too.
fn pattern(src: &str, flags: &str) -> R<Pattern> {
    use std::sync::OnceLock;
    static BAD: OnceLock<[regex::Regex; 3]> = OnceLock::new();
    let [nested, back, many] = BAD.get_or_init(|| {
        [r"\([^()]*(?:[*+]|\{[0-9]*,|\|)[^()]*\)(?:[*+]|\{[0-9]*,)", r"\\[1-9]", r"[*+]|\{[0-9]*,"].map(|r| regex::Regex::new(r).unwrap())
    });
    if js::len(src) > 300 || nested.is_match(src) || back.is_match(src) || many.find_iter(src).count() > 8 {
        return Err(Stop::error("Pattern not supported", "RegExpError"));
    }
    let (mut out, mut set, mut all) = (String::new(), false, src.chars());
    while let Some(c) = all.next() {
        match c {
            '\\' => match all.next() {
                Some('d') => out.push_str(if set { "0-9" } else { "[0-9]" }),
                Some('w') => out.push_str(if set { "A-Za-z0-9_" } else { "[A-Za-z0-9_]" }),
                Some('D') if !set => out.push_str("[^0-9]"),
                Some('W') if !set => out.push_str("[^A-Za-z0-9_]"),
                Some('b') if !set => out.push_str(r"(?-u:\b)"),
                Some(c) if c.is_ascii_alphanumeric() => out.extend(['\\', c]),
                Some(c) => out.push_str(&regex::escape(&c.to_string())),
                None => out.push('\\'),
            },
            '[' if set => out.push_str(r"\["),
            '[' => {
                set = true;
                out.push(c)
            }
            ']' => {
                set = false;
                out.push(c)
            }
            '&' | '~' if set => out.extend(['\\', c]),
            c => out.push(c),
        }
    }
    let re = regex::RegexBuilder::new(&out)
        .case_insensitive(flags.contains('i'))
        .multi_line(flags.contains('m'))
        .size_limit(1 << 20)
        .build()
        .map_err(|_| Stop::error("Bad pattern", "RegExpError"))?;
    let flags: String = flags.chars().filter(|c| "gim".contains(*c)).collect();
    Ok(Pattern { re, source: src.into(), all: flags.contains('g'), flags, last: Cell::new(0) })
}
/// The first so many letters of a text, for patterns.
fn short(s: &str) -> &str {
    s.char_indices().nth(4000).map_or(s, |(i, _)| &s[..i])
}
impl Run<'_> {
    fn piece(&mut self, src: &str, on: Option<Host>, given: &[(&str, Val)]) -> R<Val> {
        let mut s = self.e.top.clone();
        let me = on.map_or(Val::Undef, Val::Host);
        if on.is_some() {
            s = self.scope(&s, me.clone());
            s.o.replace(me.clone());
        }
        if !given.is_empty() {
            s = self.scope(&s, me);
            s.v.borrow_mut().extend(given.iter().map(|(k, v)| ((*k).into(), v.clone())))
        }
        let src = src.trim_start();
        let head = src.get(..8).is_some_and(|h| h.eq_ignore_ascii_case("jscript:"));
        self.run(if head { &src[8..] } else { src }, &s)
    }
    fn step(&self) -> R<()> {
        if let Some(m) = self.e.over.get() {
            return Err(Stop::Limit(m));
        }
        self.e.left.set(self.e.left.get() - 1);
        if self.e.left.get() < 0 { Err(Stop::Limit("script took too long")) } else { Ok(()) }
    }
    fn costs(&self, n: usize) {
        self.e.left.set(self.e.left.get() - n as i64)
    }
    fn room(&self, n: usize) -> R<()> {
        if n > most::LIST { Err(Stop::Limit("list too long")) } else { Ok(()) }
    }
    fn str(&self, s: String) -> R<Val> {
        // (first by its bytes, which are quickly counted)
        if s.len() > most::TEXT && js::len(&s) > most::TEXT {
            return Err(Stop::Limit("text too long"));
        }
        self.costs(s.len() >> 8);
        Ok(s.into())
    }
    fn dig<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        if self.e.deep.get() >= most::DEPTH {
            return Err(Stop::Limit("script calls itself too often"));
        }
        if stack() < 500_000 {
            return Err(Stop::Deep);
        }
        self.e.deep.set(self.e.deep.get() + 1);
        let r = f(self);
        self.e.deep.set(self.e.deep.get() - 1);
        r
    }
    fn make_obj(&self, is: Is, proto: Option<Rc<Obj>>) -> Rc<Obj> {
        let o = Rc::new(Obj { p: Default::default(), proto, is });
        self.e.keep_obj(&o);
        o
    }
    fn object(&self, is: Is) -> Val {
        Val::Obj(self.make_obj(is, None))
    }
    fn native(&self, of: &Val, k: &str) -> Val {
        self.object(Is::Native(Native::Of(of.clone(), k.into())))
    }
    fn list(&self, a: Vec<Val>) -> R<Val> {
        self.room(a.len())?;
        self.costs(a.len() >> 3);
        Ok(self.object(Is::List(RefCell::new(a))))
    }
    fn scope(&self, up: &Rc<Scope>, me: Val) -> Rc<Scope> {
        let s = Rc::new(Scope { up: Some(up.clone()), me, v: Default::default(), o: RefCell::new(Val::Undef) });
        let mut m = self.e.made.borrow_mut();
        m.scopes.push(Rc::downgrade(&s));
        self.e.sweep(&mut m);
        s
    }

    // ---- values

    fn find(o: &Rc<Obj>, k: &str) -> Option<Val> {
        let mut o = Some(o);
        for _ in 0..50 {
            let now = o?;
            if let Some(v) = now.p.borrow().get(k) {
                return Some(v.clone());
            }
            o = now.proto.as_ref()
        }
        None
    }
    fn text(&mut self, v: &Val) -> R<Word> {
        if let Some(s) = v.plain() {
            return Ok(s);
        }
        let o = match v {
            Val::Host(h) => return Ok(self.w.title(*h).into()),
            Val::Obj(o) => o,
            _ => return Ok("".into()),
        };
        match &o.is {
            Is::List(a) => {
                let a = a.borrow().clone();
                return Ok(js::slice(&self.joined(&a, ",")?, 0, most::TEXT).into());
            }
            Is::Date(t) => return Ok(date::text(t.get(), "toString").into()),
            Is::Pattern(p) => return Ok(format!("/{}/{}", p.source, p.flags).into()),
            Is::Fun(f, _) => return Ok(format!("function {}() {{}}", f.id).into()),
            Is::Native(Native::Base(n)) => return Ok(format!("function {n}() {{}}").into()),
            Is::Native(Native::Of(_, n) | Native::Host(_, n)) => return Ok(format!("function {n}() {{}}").into()),
            Is::Plain => {}
        }
        if let Some(f) = Self::find(o, "toString").filter(|f| f.fun().is_some()) {
            if let Some(s) = self.call(&f, v.clone(), vec![])?.plain() {
                return Ok(s);
            }
        }
        let own = |k: &str| o.p.borrow().get(k).cloned();
        let Some(m) = own("message") else { return Ok("[object Object]".into()) };
        let name = own("name").filter(Val::truth).and_then(|n| n.plain()).unwrap_or_else(|| "Error".into());
        Ok(format!("{name}: {}", m.plain().unwrap_or_default()).into())
    }
    fn joined(&mut self, a: &[Val], by: &str) -> R<String> {
        let mut out = String::new();
        for (i, v) in a.iter().enumerate() {
            if i > 0 {
                out.push_str(by)
            }
            if !v.none() {
                let t = self.dig(|r| r.text(v))?;
                out.push_str(&t)
            }
            if out.len() > most::TEXT * 4 {
                return Err(Stop::Limit("text too long"));
            }
        }
        Ok(out)
    }
    fn simple(&mut self, v: &Val) -> R<Val> {
        if v.plain().is_some() {
            return Ok(v.clone());
        }
        if let Val::Obj(o) = v {
            if let Is::Date(t) = &o.is {
                return Ok(Val::Num(t.get()));
            }
            if !matches!(o.is, Is::List(_)) {
                if let Some(f) = Self::find(o, "valueOf").filter(|f| f.fun().is_some()) {
                    let r = self.call(&f, v.clone(), vec![])?;
                    if r.plain().is_some() {
                        return Ok(r);
                    }
                }
            }
        }
        self.text(v).map(Val::Str)
    }
    fn num(&mut self, v: &Val) -> R<f64> {
        if let Val::Num(n) = v {
            return Ok(*n);
        }
        Ok(self.simple(v)?.number())
    }
    /// A whole number; `or` when nothing was said.
    fn int(&mut self, v: Option<&Val>, or: f64) -> R<f64> {
        match v {
            None | Some(Val::Undef) => Ok(or),
            Some(v) => {
                let n = self.num(v)?.trunc();
                Ok(if n.is_nan() { 0. } else { n })
            }
        }
    }
    fn same(&mut self, a: &Val, b: &Val) -> R<bool> {
        if a.none() || b.none() {
            return Ok(a.none() && b.none());
        }
        let big = |v: &Val| matches!(v, Val::Obj(_) | Val::Host(_));
        if big(a) && big(b) {
            return Ok(a.is(b));
        }
        let (a, b) = (self.simple(a)?, self.simple(b)?);
        Ok(loose(&a, &b))
    }
    fn key(&mut self, k: &Val) -> R<Val> {
        if k.plain().is_some() { Ok(k.clone()) } else { self.text(k).map(Val::Str) }
    }
    fn get(&mut self, o: &Val, k: &Val) -> R<Val> {
        if o.none() {
            return Err(Stop::wrong(&format!("'{}' of nothing", k.plain().unwrap_or_default())));
        }
        let k = &self.key(k)?;
        let name = k.plain().unwrap_or_default();
        let own = |list: &[&str]| list.contains(&&*name);
        Ok(match o {
            Val::Host(h) => self.w.get(*h, &name.to_lowercase()),
            Val::Str(s) => match index(k) {
                _ if &*name == "length" => Val::Num(js::len(s) as f64),
                Some(i) if i < js::len(s) => js::slice(s, i, i + 1).into(),
                Some(_) => Val::Undef,
                None if own(&STRING) => self.native(o, &name),
                None => Val::Undef,
            },
            Val::Num(_) if own(&["toString", "toFixed", "valueOf"]) => self.native(o, &name),
            Val::Bool(_) if own(&["toString", "valueOf"]) => self.native(o, &name),
            Val::Obj(me) => {
                if let Is::List(a) = &me.is {
                    if &*name == "length" {
                        return Ok(Val::Num(a.borrow().len() as f64));
                    }
                    if let Some(i) = index(k) {
                        return Ok(a.borrow().get(i).cloned().unwrap_or(Val::Undef));
                    }
                }
                if let Some(v) = Self::find(me, &name) {
                    return Ok(v);
                }
                match &me.is {
                    Is::List(_) => return Ok(if own(&LIST) { self.native(o, &name) } else { Val::Undef }),
                    Is::Date(_) => return Ok(if date::knows(&name) { self.native(o, &name) } else { Val::Undef }),
                    Is::Pattern(p) => {
                        return Ok(match &*name {
                            "source" => p.source.as_str().into(),
                            "global" => p.all.into(),
                            "lastIndex" => Val::Num(p.last.get() as f64),
                            "test" | "exec" => self.native(o, &name),
                            _ => Val::Undef,
                        })
                    }
                    Is::Fun(..) | Is::Native(_) => match &*name {
                        "length" => return Ok(Val::Num(if let Is::Fun(f, _) = &me.is { f.args.len() as f64 } else { 0. })),
                        "prototype" => {
                            let p = self.object(Is::Plain);
                            if let Val::Obj(p) = &p {
                                p.p.borrow_mut().insert("constructor".into(), o.clone());
                            }
                            me.p.borrow_mut().insert(name, p.clone());
                            return Ok(p);
                        }
                        "call" | "apply" => return Ok(self.native(o, &name)),
                        _ => {}
                    },
                    Is::Plain => {}
                }
                if own(&["toString", "hasOwnProperty"]) { self.native(o, &name) } else { Val::Undef }
            }
            _ => Val::Undef,
        })
    }
    fn set(&mut self, o: &Val, k: &Val, v: Val) -> R<()> {
        if o.none() {
            return Err(Stop::wrong(&format!("'{}' of nothing", k.plain().unwrap_or_default())));
        }
        let k = &self.key(k)?;
        let me = match o {
            Val::Host(h) => {
                let texted = matches!(&v, Val::Obj(o) if matches!(o.is, Is::Date(_) | Is::List(_)));
                let v = if texted { Val::Str(self.text(&v)?) } else { v };
                self.w.set(*h, &k.plain().unwrap_or_default().to_lowercase(), v);
                return Ok(());
            }
            Val::Obj(me) => me,
            _ => return Ok(()),
        };
        let name = k.plain().unwrap_or_default();
        match &me.is {
            Is::List(a) => {
                if let Some(i) = index(k) {
                    self.room(i.saturating_add(1))?;
                    let mut a = a.borrow_mut();
                    if i >= a.len() {
                        a.resize(i + 1, Val::Undef)
                    }
                    a[i] = v;
                    return Ok(());
                }
                if &*name == "length" {
                    let n = self.int(Some(&v), 0.)?.max(0.) as usize;
                    self.room(n)?;
                    a.borrow_mut().resize(n, Val::Undef);
                    return Ok(());
                }
            }
            Is::Pattern(p) => {
                if &*name == "lastIndex" {
                    p.last.set(self.int(Some(&v), 0.)?.max(0.) as usize)
                }
                return Ok(());
            }
            _ => {}
        }
        let mut p = me.p.borrow_mut();
        if !p.contains_key(&name) {
            self.room(p.len() + 1)?
        }
        p.insert(name, v);
        Ok(())
    }

    // ---- names

    /// What a `with` says about a name.
    fn inside(&mut self, s: &Scope, id: &str) -> R<Val> {
        let o = s.o.borrow().clone();
        match o {
            Val::Host(h) => Ok(self.w.get(h, &id.to_lowercase())),
            o if o.truth() => self.get(&o, &id.into()),
            _ => Ok(Val::Undef),
        }
    }
    fn look(&mut self, s: &Rc<Scope>, id: &Word) -> R<Option<Val>> {
        let mut at = Some(s.clone());
        while let Some(s) = at {
            if let Some(v) = s.v.borrow().get(id) {
                return Ok(Some(v.clone()));
            }
            let v = self.inside(&s, id)?;
            if !matches!(v, Val::Undef) {
                return Ok(Some(v));
            }
            at = s.up.clone()
        }
        let v = self.w.name(id);
        if !matches!(v, Val::Undef) {
            return Ok(Some(v));
        }
        Ok(self.e.base.get(&**id).cloned())
    }
    fn known(&mut self, s: &Rc<Scope>, id: &Word) -> R<Val> {
        self.look(s, id)?.ok_or_else(|| Stop::error(&format!("'{id}' is undefined"), "ReferenceError"))
    }
    fn store(&mut self, s: &Rc<Scope>, id: &Word, v: Val) -> R<()> {
        let mut at = s.clone();
        loop {
            if let Some(old) = at.v.borrow_mut().get_mut(id) {
                *old = v;
                return Ok(());
            }
            if !matches!(self.inside(&at, id)?, Val::Undef) {
                let o = at.o.borrow().clone();
                return self.set(&o, &Val::Str(id.clone()), v);
            }
            match at.up.clone() {
                Some(up) => at = up,
                None => break,
            }
        }
        self.room(at.v.borrow().len() + 1)?;
        at.v.borrow_mut().insert(id.clone(), v);
        Ok(())
    }
    fn born(&self, s: &Rc<Scope>, f: &Rc<Fun>) -> Val {
        self.object(Is::Fun(f.clone(), s.clone()))
    }
    fn enter(&self, s: &Rc<Scope>, b: &Body) {
        for n in &b.vars {
            s.v.borrow_mut().entry(n.clone()).or_insert(Val::Undef);
        }
        for f in &b.funs {
            let v = self.born(s, f);
            s.v.borrow_mut().insert(f.id.clone(), v);
        }
    }
    fn call(&mut self, f: &Val, me: Val, a: Vec<Val>) -> R<Val> {
        let Some(o) = f.fun().cloned() else { return Err(Stop::wrong("Not a function")) };
        self.step()?;
        match &o.is {
            Is::Native(n) => self.built_in(n, a),
            Is::Fun(f, up) => self.dig(|r| {
                let s = r.scope(up, me);
                let all = r.list(a.clone())?;
                {
                    let mut v = s.v.borrow_mut();
                    v.insert("arguments".into(), all);
                    let mut a = a.into_iter();
                    for n in &f.args {
                        v.insert(n.clone(), a.next().unwrap_or(Val::Undef));
                    }
                }
                r.enter(&s, &f.body);
                Ok(match r.many(&f.body.todo, &s)? {
                    Some(End::Return(v)) => v,
                    _ => Val::Undef,
                })
            }),
            _ => Err(Stop::wrong("Not a function")),
        }
    }
    fn make(&mut self, f: &Val, a: Vec<Val>) -> R<Val> {
        let Some(o) = f.fun().cloned() else { return Err(Stop::wrong("Object does not support this")) };
        let one = a.first().cloned().unwrap_or(Val::Undef);
        if let Is::Native(Native::Base(n)) = &o.is {
            match *n {
                "String" => return Ok(if a.is_empty() { "".into() } else { Val::Str(self.text(&one)?) }),
                "Number" => return Ok(Val::Num(if a.is_empty() { 0. } else { self.num(&one)? })),
                "Boolean" => return Ok(one.truth().into()),
                "Array" => {
                    let Val::Num(n) = one else { return self.list(a) };
                    if a.len() != 1 {
                        return self.list(a);
                    }
                    let n = if n.is_nan() { 0. } else { n.trunc().max(0.) };
                    self.room(n.min(1e9) as usize)?;
                    return self.list(vec![Val::Undef; n as usize]);
                }
                "Object" => return Ok(if matches!(one, Val::Obj(_)) { one } else { self.object(Is::Plain) }),
                "Date" => {
                    let t = match (a.len(), &one) {
                        (0, _) => date::now(),
                        (1, Val::Str(s)) => date::read(s),
                        (1, v) => date::clip(self.num(v)?),
                        _ => {
                            let mut n = [f64::NAN, 0., 1., 0., 0., 0., 0.];
                            for (n, v) in n.iter_mut().zip(&a) {
                                *n = self.num(v)?
                            }
                            if (0. ..100.).contains(&n[0]) {
                                n[0] += 1900.
                            }
                            date::local(n)
                        }
                    };
                    return Ok(self.object(Is::Date(Cell::new(t))));
                }
                "RegExp" => {
                    let src = match &one {
                        Val::Obj(o) if matches!(o.is, Is::Pattern(_)) => {
                            if let Is::Pattern(p) = &o.is { p.source.as_str().into() } else { "".into() }
                        }
                        v => self.text(v)?,
                    };
                    let flags = match a.get(1) {
                        None | Some(Val::Undef) => "".into(),
                        Some(f) => self.text(f)?,
                    };
                    return Ok(self.object(Is::Pattern(pattern(&src, &flags)?)));
                }
                "Error" => {
                    let m = match a.get(usize::from(a.len() > 1)) {
                        None => "".into(),
                        Some(v) if v.none() => "".into(),
                        Some(v) => self.text(v)?,
                    };
                    return self.an_error(&m);
                }
                _ => {}
            }
        }
        let proto = match self.get(f, &"prototype".into())? {
            Val::Obj(p) => Some(p),
            _ => None,
        };
        let me = Val::Obj(self.make_obj(Is::Plain, proto));
        let r = self.call(f, me.clone(), a)?;
        Ok(if matches!(r, Val::Obj(_)) { r } else { me })
    }
    fn an_error(&self, m: &str) -> R<Val> {
        match Stop::error(m, "Error") {
            Stop::Throw(v) => Ok(v),
            s => Err(s),
        }
    }
    fn run(&mut self, src: &str, s: &Rc<Scope>) -> R<Val> {
        let old = self.e.kept.borrow().get(src).cloned();
        let body = match old {
            Some(b) => b,
            None => {
                let b = parse(src).map(Rc::new);
                let mut kept = self.e.kept.borrow_mut();
                if kept.len() > 600 {
                    kept.clear()
                }
                kept.insert(src.into(), b.clone());
                b
            }
        }?;
        self.enter(s, &body);
        self.e.last.replace(Val::Undef);
        Ok(match self.many(&body.todo, s)? {
            Some(End::Return(v)) => v,
            Some(_) => Val::Undef,
            None => self.e.last.borrow().clone(),
        })
    }

    // ---- sentences

    fn many(&mut self, l: &[St], s: &Rc<Scope>) -> Flow {
        for st in l {
            let r = self.one(st, s)?;
            if r.is_some() {
                return Ok(r);
            }
        }
        Ok(None)
    }
    fn one(&mut self, st: &St, s: &Rc<Scope>) -> Flow {
        if stack() < LOW {
            return Err(Stop::Deep);
        }
        match st {
            St::Many(l) => return self.many(l, s),
            St::Nothing => {}
            St::Named(id, st) => {
                return Ok(match self.one(st, s)? {
                    Some(End::Break(Some(l))) if l == *id => None,
                    r => r,
                })
            }
            St::Vars(l) => {
                for (id, e) in l {
                    let v = self.ex(e, s)?;
                    self.store(s, id, v)?
                }
            }
            St::If(c, a, b) => {
                if self.ex(c, s)?.truth() {
                    return self.one(a, s);
                } else if let Some(b) = b {
                    return self.one(b, s);
                }
            }
            St::While(c, b, ls) => loop {
                self.step()?;
                if !self.ex(c, s)?.truth() {
                    break;
                }
                match turn(self.one(b, s)?, ls) {
                    Turn::On => {}
                    Turn::Out => break,
                    Turn::Up(e) => return Ok(Some(e)),
                }
            },
            St::Do(b, c, ls) => loop {
                self.step()?;
                match turn(self.one(b, s)?, ls) {
                    Turn::On => {}
                    Turn::Out => break,
                    Turn::Up(e) => return Ok(Some(e)),
                }
                if !self.ex(c, s)?.truth() {
                    break;
                }
            },
            St::For(a, c, n, b, ls) => {
                if let Some(a) = a {
                    self.one(a, s)?;
                }
                loop {
                    self.step()?;
                    if let Some(c) = c {
                        if !self.ex(c, s)?.truth() {
                            break;
                        }
                    }
                    match turn(self.one(b, s)?, ls) {
                        Turn::On => {}
                        Turn::Out => break,
                        Turn::Up(e) => return Ok(Some(e)),
                    }
                    if let Some(n) = n {
                        self.ex(n, s)?;
                    }
                }
            }
            St::Each(id, o, b, ls) => {
                let keys: Vec<Word> = match self.ex(o, s)? {
                    Val::Obj(o) => match &o.is {
                        Is::List(a) => (0..a.borrow().len()).map(|i| i.to_string().into()).collect(),
                        _ => o.p.borrow().keys().cloned().collect(),
                    },
                    _ => vec![],
                };
                for k in keys {
                    self.step()?;
                    self.put(id, s, |_| Ok(Val::Str(k)))?;
                    match turn(self.one(b, s)?, ls) {
                        Turn::On => {}
                        Turn::Out => break,
                        Turn::Up(e) => return Ok(Some(e)),
                    }
                }
            }
            St::Break(l) => return Ok(Some(End::Break(l.clone()))),
            St::Go(l) => return Ok(Some(End::Go(l.clone()))),
            St::Return(e) => {
                let v = match e {
                    Some(e) => self.ex(e, s)?,
                    None => Val::Undef,
                };
                return Ok(Some(End::Return(v)));
            }
            St::Throw(e) => return Err(Stop::Throw(self.ex(e, s)?)),
            St::With(o, b) => {
                let inner = self.scope(s, s.me.clone());
                let o = self.ex(o, s)?;
                inner.o.replace(o);
                return self.one(b, &inner);
            }
            St::Try(b, c, f) => {
                let mut r = self.one(b, s);
                if let Some((id, c)) = c {
                    let caught = match &r {
                        Err(Stop::Throw(v)) => Some(v.clone()),
                        Err(Stop::Deep) => match Stop::error("Out of stack", "TypeError") {
                            Stop::Throw(v) => Some(v),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some(v) = caught {
                        let inner = self.scope(s, s.me.clone());
                        inner.v.borrow_mut().insert(id.clone(), v);
                        r = self.one(c, &inner)
                    }
                }
                if let Some(f) = f {
                    let q = self.one(f, s)?;
                    if q.is_some() && r.is_ok() {
                        r = Ok(q)
                    }
                }
                return r;
            }
            St::Switch(e, cs) => {
                let v = self.ex(e, s)?;
                let mut at = None;
                for (i, (c, _)) in cs.iter().enumerate() {
                    if let Some(c) = c {
                        if self.ex(c, s)?.is(&v) {
                            at = Some(i);
                            break;
                        }
                    }
                }
                let at = at.or_else(|| cs.iter().position(|c| c.0.is_none()));
                for (_, l) in cs.iter().skip(at.unwrap_or(cs.len())) {
                    match self.many(l, s)? {
                        None => {}
                        Some(End::Break(None)) => break,
                        r => return Ok(r),
                    }
                }
            }
            St::Do1(e) => {
                let v = self.ex(e, s)?;
                self.e.last.replace(v);
            }
        }
        Ok(None)
    }

    // ---- sums

    fn ex(&mut self, e: &Ex, s: &Rc<Scope>) -> R<Val> {
        if stack() < LOW {
            return Err(Stop::Deep);
        }
        Ok(match e {
            Ex::Const(v) => v.clone(),
            Ex::This => s.me.clone(),
            Ex::Pattern(a, b) => self.object(Is::Pattern(pattern(a, b)?)),
            Ex::Var(id) => {
                self.step()?;
                self.known(s, id)?
            }
            Ex::Fun(f) if f.id.is_empty() => self.born(s, f),
            Ex::Fun(f) => {
                let inner = self.scope(s, s.me.clone());
                let v = self.born(&inner, f);
                inner.v.borrow_mut().insert(f.id.clone(), v.clone());
                v
            }
            Ex::New(f, a) => {
                let f = self.ex(f, s)?;
                let a = self.all(a, s)?;
                self.make(&f, a)?
            }
            Ex::List(l) => {
                let l = self.all(l, s)?;
                self.list(l)?
            }
            Ex::Object(l) => {
                let o = self.make_obj(Is::Plain, None);
                for (k, v) in l {
                    let v = self.ex(v, s)?;
                    o.p.borrow_mut().insert(k.clone(), v);
                }
                Val::Obj(o)
            }
            Ex::Part(o, k) => {
                self.step()?;
                let o = self.ex(o, s)?;
                let k = self.ex(k, s)?;
                self.get(&o, &k)?
            }
            Ex::Call(f, a) => self.called(f, a, s)?,
            Ex::Step(e, d, old) => {
                let (was, new) = self.change(e, s, |r, v| {
                    let n = r.num(v)?;
                    Ok(Val::Num(n + d))
                })?;
                if *old { Val::Num(self.num(&was)?) } else { new }
            }
            Ex::Not(e) => (!self.ex(e, s)?.truth()).into(),
            Ex::Minus(e) => {
                let v = self.ex(e, s)?;
                Val::Num(-self.num(&v)?)
            }
            Ex::Plus(e) => {
                let v = self.ex(e, s)?;
                Val::Num(self.num(&v)?)
            }
            Ex::Flip(e) => {
                let v = self.ex(e, s)?;
                Val::Num(!js::int(self.num(&v)?) as f64)
            }
            Ex::Kind(e) => {
                let v = match &**e {
                    Ex::Var(id) => self.look(s, id)?.unwrap_or(Val::Undef),
                    e => self.ex(e, s)?,
                };
                match &v {
                    Val::Undef => "undefined",
                    Val::Bool(_) => "boolean",
                    Val::Num(_) => "number",
                    Val::Str(_) => "string",
                    v if v.fun().is_some() => "function",
                    _ => "object",
                }
                .into()
            }
            Ex::Void(e) => {
                self.ex(e, s)?;
                Val::Undef
            }
            Ex::Delete(e) => match &**e {
                Ex::Part(o, k) => {
                    let o = self.ex(o, s)?;
                    let k = self.ex(k, s)?;
                    let Val::Obj(o) = &o else { return Ok(false.into()) };
                    if let (Is::List(a), Some(i)) = (&o.is, index(&k)) {
                        if let Some(v) = a.borrow_mut().get_mut(i) {
                            *v = Val::Undef
                        }
                    }
                    let k = self.text(&k)?;
                    let gone = o.p.borrow_mut().shift_remove(&k).is_some();
                    gone.into()
                }
                Ex::Var(_) => false.into(),
                _ => true.into(),
            },
            Ex::Two(Op::And, a, b) => {
                let a = self.ex(a, s)?;
                if a.truth() { self.ex(b, s)? } else { a }
            }
            Ex::Two(Op::Or, a, b) => {
                let a = self.ex(a, s)?;
                if a.truth() { a } else { self.ex(b, s)? }
            }
            Ex::Two(op, a, b) => {
                self.step()?;
                let a = self.ex(a, s)?;
                let b = self.ex(b, s)?;
                self.two(*op, &a, &b)?
            }
            Ex::Choose(c, a, b) => {
                let c = self.ex(c, s)?.truth();
                self.ex(if c { a } else { b }, s)?
            }
            Ex::Put(to, v) => self.put(to, s, |r| r.ex(v, s))?,
            Ex::Change(op, to, v) => {
                self.change(to, s, |r, was| {
                    let v = r.ex(v, s)?;
                    r.two(*op, was, &v)
                })?
                .1
            }
            Ex::Then(a, b) => {
                self.ex(a, s)?;
                self.ex(b, s)?
            }
        })
    }
    fn all(&mut self, l: &[Ex], s: &Rc<Scope>) -> R<Vec<Val>> {
        l.iter().map(|e| self.ex(e, s)).collect()
    }
    fn put(&mut self, to: &Ex, s: &Rc<Scope>, v: impl FnOnce(&mut Self) -> R<Val>) -> R<Val> {
        match to {
            Ex::Var(id) => {
                let v = v(self)?;
                self.step()?;
                self.store(s, id, v.clone())?;
                Ok(v)
            }
            Ex::Part(o, k) => {
                let o = self.ex(o, s)?;
                let k = self.ex(k, s)?;
                let v = v(self)?;
                self.step()?;
                self.set(&o, &k, v.clone())?;
                Ok(v)
            }
            e => {
                self.ex(e, s)?;
                Err(Stop::error("Cannot assign to a function result", "ReferenceError"))
            }
        }
    }
    /// What it was, and what it is now.
    fn change(&mut self, to: &Ex, s: &Rc<Scope>, f: impl FnOnce(&mut Self, &Val) -> R<Val>) -> R<(Val, Val)> {
        match to {
            Ex::Var(id) => {
                let was = self.known(s, id)?;
                let v = f(self, &was)?;
                self.store(s, id, v.clone())?;
                Ok((was, v))
            }
            Ex::Part(o, k) => {
                let o = self.ex(o, s)?;
                let k = self.ex(k, s)?;
                let was = self.get(&o, &k)?;
                let v = f(self, &was)?;
                self.step()?;
                self.set(&o, &k, v.clone())?;
                Ok((was, v))
            }
            _ => Err(Stop::wrong("Not a place")),
        }
    }
    fn called(&mut self, f: &Ex, a: &[Ex], s: &Rc<Scope>) -> R<Val> {
        let (f, me, id) = match f {
            Ex::Var(id) => (self.known(s, id)?, Val::Undef, Val::Str(id.clone())),
            Ex::Part(o, k) => {
                let o = self.ex(o, s)?;
                let k = self.ex(k, s)?;
                (self.get(&o, &k)?, o, k)
            }
            f => (self.ex(f, s)?, Val::Undef, "".into()),
        };
        let a = self.all(a, s)?;
        let Some(o) = f.fun() else {
            // (`x.value()` of a plain value of the player simply is that value)
            if a.is_empty() && matches!(me, Val::Host(_)) && !matches!(f, Val::Undef) {
                return Ok(f);
            }
            return Err(Stop::wrong(&format!("'{}' is not a function", id.plain().unwrap_or_default())));
        };
        if matches!((&o.is, &me), (Is::Native(Native::Base("eval")), Val::Undef)) {
            let src = self.text(a.first().unwrap_or(&Val::Undef))?;
            return self.dig(|r| r.run(&src, s));
        }
        self.call(&f, me, a)
    }
    fn two(&mut self, op: Op, a: &Val, b: &Val) -> R<Val> {
        Ok(match op {
            Op::Add => {
                let (a, b) = (self.simple(a)?, self.simple(b)?);
                if matches!(a, Val::Str(_)) || matches!(b, Val::Str(_)) {
                    let (a, b) = (a.plain().unwrap_or_default(), b.plain().unwrap_or_default());
                    return self.str([&*a, &*b].concat());
                }
                Val::Num(a.number() + b.number())
            }
            Op::Same => self.same(a, b)?.into(),
            Op::Other => (!self.same(a, b)?).into(),
            Op::Exact => a.is(b).into(),
            Op::NotExact => (!a.is(b)).into(),
            Op::Less | Op::More | Op::UpTo | Op::AtLeast => {
                let (a, b) = (self.simple(a)?, self.simple(b)?);
                let order = match (&a, &b) {
                    (Val::Str(a), Val::Str(b)) => Some(a.encode_utf16().cmp(b.encode_utf16())),
                    _ => a.number().partial_cmp(&b.number()),
                };
                order
                    .is_some_and(|o| match op {
                        Op::Less => o.is_lt(),
                        Op::More => o.is_gt(),
                        Op::UpTo => o.is_le(),
                        _ => o.is_ge(),
                    })
                    .into()
            }
            Op::In => {
                let k = Val::Str(self.text(a)?);
                let Val::Obj(o) = b else { return Ok(false.into()) };
                match (&o.is, index(&k)) {
                    (Is::List(a), Some(i)) => i < a.borrow().len(),
                    _ => Self::find(o, &k.plain().unwrap_or_default()).is_some_and(|v| !matches!(v, Val::Undef)),
                }
                .into()
            }
            Op::Is => {
                let (Val::Obj(a), Some(b)) = (a, b.fun()) else { return Ok(false.into()) };
                if let Is::Native(Native::Base(n @ ("Array" | "Date"))) = &b.is {
                    let on = if *n == "Array" { matches!(a.is, Is::List(_)) } else { matches!(a.is, Is::Date(_)) };
                    return Ok(on.into());
                }
                let p = b.p.borrow().get("prototype").cloned();
                let Some(Val::Obj(p)) = p else { return Ok(false.into()) };
                let mut o = a.proto.clone();
                for _ in 0..50 {
                    match o {
                        Some(x) if Rc::ptr_eq(&x, &p) => return Ok(true.into()),
                        Some(x) => o = x.proto.clone(),
                        None => break,
                    }
                }
                false.into()
            }
            op => {
                let (a, b) = (self.num(a)?, self.num(b)?);
                let (x, y) = (js::int(a), js::int(b));
                Val::Num(match op {
                    Op::Sub => a - b,
                    Op::Mul => a * b,
                    Op::Div => a / b,
                    Op::Rest => a % b,
                    Op::BitOr => (x | y) as f64,
                    Op::BitAnd => (x & y) as f64,
                    Op::BitXor => (x ^ y) as f64,
                    Op::Left => x.wrapping_shl(y as u32 & 31) as f64,
                    Op::Right => (x >> (y & 31)) as f64,
                    _ => ((x as u32) >> (y & 31)) as f64,
                })
            }
        })
    }

    // ---- what is built in

    fn built_in(&mut self, f: &Native, a: Vec<Val>) -> R<Val> {
        match f {
            Native::Host(h, k) => Ok(self.w.call(*h, k, &a)),
            Native::Base(n) => self.base(n, a),
            Native::Of(me, k) => self.method(me, k, a),
        }
    }
    fn base(&mut self, n: &str, a: Vec<Val>) -> R<Val> {
        let one = a.first().cloned().unwrap_or(Val::Undef);
        let said = !matches!(one, Val::Undef);
        Ok(match n {
            "eval" => Val::Undef,
            "String" => if said { Val::Str(self.text(&one)?) } else { "".into() },
            "Number" => Val::Num(if said { self.num(&one)? } else { 0. }),
            "Boolean" => one.truth().into(),
            "Array" => self.list(a)?,
            "Object" => if matches!(one, Val::Obj(_)) { one } else { self.object(Is::Plain) },
            "Date" => date::text(date::now(), "toString").into(),
            "RegExp" => {
                let src = self.text(&one)?;
                let flags = match a.get(1) {
                    None | Some(Val::Undef) => "".into(),
                    Some(f) => self.text(f)?,
                };
                self.object(Is::Pattern(pattern(&src, &flags)?))
            }
            "Error" => {
                let m = if said { self.text(&one)? } else { "".into() };
                self.an_error(&m)?
            }
            "parseInt" => {
                let s = self.text(&one)?;
                let by = match a.get(1) {
                    None | Some(Val::Undef) => 0.,
                    Some(r) => self.num(r)?,
                };
                Val::Num(whole(&s, by))
            }
            "parseFloat" => Val::Num(js::parse_float(&self.text(&one)?)),
            "isNaN" => self.num(&one)?.is_nan().into(),
            "isFinite" => self.num(&one)?.is_finite().into(),
            "escape" => {
                let s = self.text(&one)?;
                let mut out = String::new();
                for c in utf16(&s) {
                    match u8::try_from(c) {
                        Ok(b) if b.is_ascii_alphanumeric() || b"@*_+-./".contains(&b) => out.push(b as char),
                        Ok(b) => out.push_str(&format!("%{b:02X}")),
                        Err(_) => out.push_str(&format!("%u{c:04X}")),
                    }
                }
                self.str(out)?
            }
            "unescape" => {
                let s = utf16(&*self.text(&one)?);
                let (mut out, mut i) = (vec![], 0);
                let hex = |from: usize, n: usize| {
                    let p = s.get(from..from + n)?;
                    p.iter().try_fold(0u16, |v, c| Some(v << 4 | char::from_u32(*c as u32)?.to_digit(16)? as u16))
                };
                while i < s.len() {
                    let (v, n) = match s[i] {
                        37 if s.get(i + 1) == Some(&117) && hex(i + 2, 4).is_some() => (hex(i + 2, 4).unwrap_or(0), 6),
                        37 if hex(i + 1, 2).is_some() => (hex(i + 1, 2).unwrap_or(0), 3),
                        c => (c, 1),
                    };
                    out.push(v);
                    i += n
                }
                String::from_utf16_lossy(&out).into()
            }
            "encodeURIComponent" => {
                let s = self.text(&one)?;
                let mut out = String::new();
                for b in s.bytes() {
                    if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
                        out.push(b as char)
                    } else {
                        out.push_str(&format!("%{b:02X}"))
                    }
                }
                self.str(out)?
            }
            "decodeURIComponent" => {
                let s = self.text(&one)?;
                urlencoding::decode(&s).map_or("".into(), |s| s.into_owned().into())
            }
            "fromCharCode" => {
                let mut out = vec![];
                for v in a.iter().take(1000) {
                    out.push(js::int(self.num(v)?) as u16)
                }
                String::from_utf16_lossy(&out).into()
            }
            "random" => Val::Num(self.w.random()),
            n => {
                let mut v = vec![];
                for a in &a {
                    v.push(self.num(a)?)
                }
                let x = v.first().copied().unwrap_or(f64::NAN);
                let y = v.get(1).copied().unwrap_or(f64::NAN);
                let far = |v: &[f64], up: bool| {
                    let start = if up { f64::NEG_INFINITY } else { f64::INFINITY };
                    v.iter().fold(start, |a, b| match () {
                        _ if a.is_nan() || b.is_nan() => f64::NAN,
                        _ if up => a.max(*b),
                        _ => a.min(*b),
                    })
                };
                Val::Num(match n {
                    "abs" => x.abs(),
                    "acos" => x.acos(),
                    "asin" => x.asin(),
                    "atan" => x.atan(),
                    "atan2" => x.atan2(y),
                    "ceil" => x.ceil(),
                    "cos" => x.cos(),
                    "exp" => x.exp(),
                    "floor" => x.floor(),
                    "log" => x.ln(),
                    "max" => far(&v, true),
                    "min" => far(&v, false),
                    "pow" => x.powf(y),
                    "round" => (x + 0.5).floor(),
                    "sin" => x.sin(),
                    "sqrt" => x.sqrt(),
                    _ => x.tan(),
                })
            }
        })
    }
    fn method(&mut self, me: &Val, k: &str, a: Vec<Val>) -> R<Val> {
        match me {
            Val::Str(s) => return self.of_text(s, k, &a),
            Val::Num(n) => {
                return Ok(match k {
                    "toFixed" => js::fixed(*n, self.int(a.first(), 0.)?.clamp(0., 20.) as usize).into(),
                    "toString" if !matches!(a.first(), None | Some(Val::Undef)) => {
                        based(*n, self.int(a.first(), 10.)?.clamp(2., 36.) as u32).into()
                    }
                    "toString" => js::text(*n).into(),
                    _ => me.clone(),
                })
            }
            _ => {}
        }
        let Val::Obj(o) = me else {
            return Ok(if k == "toString" { me.plain().unwrap_or_default().to_string().into() } else { me.clone() });
        };
        let one = a.first().cloned().unwrap_or(Val::Undef);
        Ok(match (&o.is, k) {
            (Is::Fun(..) | Is::Native(_), "call") => return self.call(me, one, a.into_iter().skip(1).collect()),
            (Is::Fun(..) | Is::Native(_), "apply") => {
                let all = match a.get(1) {
                    Some(Val::Obj(l)) => match &l.is {
                        Is::List(l) => l.borrow().clone(),
                        _ => vec![],
                    },
                    _ => vec![],
                };
                return self.call(me, one, all);
            }
            (Is::List(l), k) if LIST.contains(&k) => return self.of_list(me, l, k, a),
            (Is::Date(t), k) if date::knows(k) => {
                let mut n = vec![];
                for v in a.iter().take(7) {
                    n.push(self.num(v)?)
                }
                date::method(t, k, &n)
            }
            (Is::Pattern(p), "test" | "exec") => {
                let s = self.text(&one)?;
                let s = short(&s);
                let from = if p.all { p.last.get() } else { 0 };
                let found = if from <= s.len() && s.is_char_boundary(from) { p.re.captures_at(s, from) } else { None };
                let end = found.as_ref().and_then(|m| m.get(0)).map_or((0, 0), |m| (m.start(), m.end()));
                if p.all {
                    p.last.set(end.1)
                }
                if k == "test" {
                    return Ok(found.is_some().into());
                }
                let Some(m) = found else { return Ok(Val::Null) };
                let l = self.list(m.iter().map(|g| g.map_or(Val::Undef, |g| g.as_str().into())).collect())?;
                if let Val::Obj(l) = &l {
                    l.p.borrow_mut().insert("index".into(), Val::Num(js::len(&s[..end.0]) as f64));
                }
                l
            }
            (_, "hasOwnProperty") => {
                let k = self.text(&one)?;
                let has = o.p.borrow().contains_key(&k);
                has.into()
            }
            _ => Val::Str(self.text(me)?),
        })
    }
    fn of_text(&mut self, s: &Word, k: &str, a: &[Val]) -> R<Val> {
        let n = js::len(s) as f64;
        let cut = |from: f64, to: f64| -> Val { js::slice(s, from.clamp(0., n) as usize, to.clamp(0., n) as usize).into() };
        // (for slice: places before the start are counted from the end)
        let back = |v: f64| if v < 0. { (n + v).max(0.) } else { v };
        let re = |v: Option<&Val>| match v {
            Some(Val::Obj(o)) if matches!(o.is, Is::Pattern(_)) => Some(o.clone()),
            _ => None,
        };
        Ok(match k {
            "charAt" => {
                let i = self.int(a.first(), 0.)?;
                if i < 0. { "".into() } else { cut(i, i + 1.) }
            }
            "charCodeAt" => {
                let i = self.int(a.first(), 0.)?;
                let c = if (0. ..n).contains(&i) { s.encode_utf16().nth(i as usize) } else { None };
                Val::Num(c.map_or(f64::NAN, f64::from))
            }
            "indexOf" => {
                let what = self.text(a.first().unwrap_or(&Val::Undef))?;
                let from = self.int(a.get(1), 0.)?.clamp(0., n) as usize;
                Val::Num(js::find(s, &what, from) as f64)
            }
            "lastIndexOf" => {
                let what = utf16(&*self.text(a.first().unwrap_or(&Val::Undef))?);
                let from = self.int(a.get(1), n)?.clamp(0., n) as usize;
                let s = utf16(s);
                let at = (0..=from.min(s.len().saturating_sub(what.len()))).rev().find(|i| s[*i..].starts_with(&what));
                Val::Num(at.map_or(-1., |i| i as f64))
            }
            "substring" => {
                let x = self.int(a.first(), 0.)?.clamp(0., n);
                let y = self.int(a.get(1), n)?.clamp(0., n);
                cut(x.min(y), x.max(y))
            }
            "substr" => {
                let from = back(self.int(a.first(), 0.)?);
                let many = self.int(a.get(1), n)?.max(0.);
                cut(from, from + many)
            }
            "slice" => {
                let x = back(self.int(a.first(), 0.)?);
                let y = back(self.int(a.get(1), n)?);
                cut(x, y)
            }
            "toUpperCase" => s.to_uppercase().into(),
            "toLowerCase" => s.to_lowercase().into(),
            "concat" => {
                let mut out = s.to_string();
                for v in a {
                    out.push_str(&*self.text(v)?);
                    if out.len() > most::TEXT * 4 {
                        return Err(Stop::Limit("text too long"));
                    }
                }
                self.str(out)?
            }
            "split" => {
                let l: Vec<Val> = match (a.first(), re(a.first())) {
                    (None | Some(Val::Undef), _) => vec![Val::Str(s.clone())],
                    (_, Some(o)) => {
                        let Is::Pattern(p) = &o.is else { return Ok(Val::Undef) };
                        let (s, mut out, mut from) = (short(s), vec![], 0);
                        for m in p.re.captures_iter(s) {
                            let Some(all) = m.get(0) else { continue };
                            if all.is_empty() && (all.start() == 0 || all.start() == s.len()) {
                                continue;
                            }
                            out.push(s[from..all.start()].into());
                            out.extend(m.iter().skip(1).map(|g| g.map_or("", |g| g.as_str()).into()));
                            from = all.end()
                        }
                        out.push(s[from..].into());
                        out
                    }
                    (Some(by), None) => {
                        let by = self.text(by)?;
                        if by.is_empty() {
                            s.chars().map(|c| c.to_string().into()).collect()
                        } else {
                            s.split(&*by).map(Val::from).collect()
                        }
                    }
                };
                let l = l.into_iter().take(most::LIST).collect();
                self.list(l)?
            }
            "search" | "match" => {
                let made;
                let own = re(a.first());
                let p = match &own {
                    Some(o) => match &o.is {
                        Is::Pattern(p) => p,
                        _ => return Ok(Val::Undef),
                    },
                    None => {
                        made = pattern(&*self.text(a.first().unwrap_or(&Val::Undef))?, "")?;
                        &made
                    }
                };
                let s = short(s);
                if k == "search" {
                    return Ok(Val::Num(p.re.find(s).map_or(-1., |m| js::len(&s[..m.start()]) as f64)));
                }
                let l: Vec<Val> = if p.all {
                    p.re.find_iter(s).map(|m| m.as_str().into()).collect()
                } else {
                    let m = p.re.captures(s);
                    m.iter().flat_map(|m| m.iter()).map(|g| g.map_or(Val::Undef, |g| g.as_str().into())).collect()
                };
                if l.is_empty() { Val::Null } else { self.list(l)? }
            }
            "replace" => {
                let own = re(a.first());
                let to = a.get(1).cloned().unwrap_or(Val::Undef);
                let words = if to.fun().is_some() { "".into() } else { self.text(&to)? };
                let (made, all, text) = match &own {
                    Some(o) => match &o.is {
                        Is::Pattern(p) => (p.re.clone(), p.all, short(s)),
                        _ => return Ok(Val::Undef),
                    },
                    None => {
                        let by = self.text(a.first().unwrap_or(&Val::Undef))?;
                        let Ok(re) = regex::Regex::new(&regex::escape(&by)) else { return Ok(Val::Str(s.clone())) };
                        (re, false, &**s)
                    }
                };
                let (mut out, mut from) = (String::new(), 0);
                for m in made.captures_iter(text).take(if all { usize::MAX } else { 1 }) {
                    let Some(whole) = m.get(0) else { continue };
                    out.push_str(&text[from..whole.start()]);
                    from = whole.end();
                    if to.fun().is_some() {
                        let mut a: Vec<Val> = m.iter().map(|g| g.map_or(Val::Undef, |g| g.as_str().into())).collect();
                        a.push(Val::Num(js::len(&text[..whole.start()]) as f64));
                        a.push(text.into());
                        let v = self.call(&to, Val::Undef, a)?;
                        out.push_str(&*self.text(&v)?)
                    } else {
                        filled(&words, &m, &mut out)
                    }
                    if out.len() > most::TEXT * 4 {
                        return Err(Stop::Limit("text too long"));
                    }
                }
                out.push_str(&text[from..]);
                self.str(out)?
            }
            _ => Val::Str(s.clone()),
        })
    }
    fn of_list(&mut self, me: &Val, l: &RefCell<Vec<Val>>, k: &str, a: Vec<Val>) -> R<Val> {
        let n = l.borrow().len() as f64;
        let back = |v: f64| if v < 0. { (n + v).max(0.) } else { v.min(n) } as usize;
        Ok(match k {
            "push" | "unshift" => {
                self.room(l.borrow().len() + a.len())?;
                let mut l = l.borrow_mut();
                let at = if k == "push" { l.len() } else { 0 };
                l.splice(at..at, a);
                Val::Num(l.len() as f64)
            }
            "pop" => l.borrow_mut().pop().unwrap_or(Val::Undef),
            "shift" => if n > 0. { l.borrow_mut().remove(0) } else { Val::Undef },
            "join" => {
                let by = match a.first() {
                    None | Some(Val::Undef) => ",".into(),
                    Some(v) => self.text(v)?,
                };
                let all = l.borrow().clone();
                let s = self.joined(&all, &by)?;
                self.str(s)?
            }
            "reverse" => {
                l.borrow_mut().reverse();
                me.clone()
            }
            "slice" => {
                let (x, y) = (back(self.int(a.first(), 0.)?), back(self.int(a.get(1), n)?));
                let part = l.borrow().get(x..y).unwrap_or(&[]).to_vec();
                self.list(part)?
            }
            "concat" => {
                let mut all = l.borrow().clone();
                for v in a {
                    match &v {
                        Val::Obj(o) if matches!(o.is, Is::List(_)) => {
                            if let Is::List(l) = &o.is {
                                all.extend(l.borrow().iter().cloned())
                            }
                        }
                        _ => all.push(v),
                    }
                    self.room(all.len())?
                }
                self.list(all)?
            }
            "splice" => {
                let x = back(self.int(a.first(), 0.)?);
                let many = self.int(a.get(1), n)?.clamp(0., n - x as f64) as usize;
                let mut list = l.borrow_mut();
                // Converting either argument may have changed the list.
                let x = x.min(list.len());
                let many = many.min(list.len() - x);
                let insert = a.into_iter().skip(2);
                self.room(list.len() - many + insert.len())?;
                let gone = list.splice(x..x + many, insert).collect();
                drop(list);
                self.list(gone)?
            }
            "sort" => {
                // (merged by hand: a script says which comes first, and it may stop in the middle)
                let mut all = l.borrow().clone();
                let f = a.into_iter().next().filter(|f| f.fun().is_some());
                let mut wide = 1;
                while wide < all.len() {
                    let mut out = Vec::with_capacity(all.len());
                    for part in all.chunks(wide * 2) {
                        let (x, y) = part.split_at(wide.min(part.len()));
                        let (mut i, mut j) = (0, 0);
                        while i < x.len() && j < y.len() {
                            let swap = match (&x[i], &y[j]) {
                                (a, Val::Undef) if !matches!(a, Val::Undef) => false,
                                (Val::Undef, b) => !matches!(b, Val::Undef),
                                (a, b) => match &f {
                                    Some(f) => {
                                        let v = self.call(f, Val::Undef, vec![a.clone(), b.clone()])?;
                                        self.num(&v)? > 0.
                                    }
                                    None => {
                                        self.step()?;
                                        let (a, b) = (self.text(a)?, self.text(b)?);
                                        a.encode_utf16().gt(b.encode_utf16())
                                    }
                                },
                            };
                            if swap {
                                out.push(y[j].clone());
                                j += 1
                            } else {
                                out.push(x[i].clone());
                                i += 1
                            }
                        }
                        out.extend_from_slice(&x[i..]);
                        out.extend_from_slice(&y[j..])
                    }
                    all = out;
                    wide *= 2
                }
                *l.borrow_mut() = all;
                me.clone()
            }
            _ => Val::Str(self.text(me)?),
        })
    }
}
const STRING: [&str; 16] = [
    "charAt", "charCodeAt", "indexOf", "lastIndexOf", "substring", "substr", "slice", "toUpperCase", "toLowerCase", "toString", "valueOf",
    "concat", "split", "search", "match", "replace",
];
const LIST: [&str; 11] = ["push", "pop", "shift", "unshift", "join", "reverse", "toString", "slice", "concat", "splice", "sort"];

/// `$1`, `$&` and `$$` in what is put in a text.
fn filled(words: &str, m: &regex::Captures, out: &mut String) {
    let mut all = words.chars().peekable();
    while let Some(c) = all.next() {
        match all.peek().copied() {
            Some('$') if c == '$' => {
                out.push('$');
                all.next();
            }
            Some('&') if c == '$' => {
                out.push_str(m.get(0).map_or("", |g| g.as_str()));
                all.next();
            }
            Some(d @ '1'..='9') if c == '$' && (d as usize - '0' as usize) < m.len() => {
                out.push_str(m.get(d as usize - '0' as usize).map_or("", |g| g.as_str()));
                all.next();
            }
            _ => out.push(c),
        }
    }
}
/// `parseInt(s, by)`; 0: ten, or sixteen after 0x.
fn whole(s: &str, by: f64) -> f64 {
    let s = s.trim_start();
    let (minus, s) = (s.starts_with('-'), s.strip_prefix(['+', '-']).unwrap_or(s));
    let hex = s.strip_prefix("0x").or(s.strip_prefix("0X"));
    let (by, s) = match (js::int(by), hex) {
        (0 | 16, Some(rest)) => (16, rest),
        (0, None) => (10, s),
        (by, _) => (by, s),
    };
    if !(2..=36).contains(&by) {
        return f64::NAN;
    }
    let mut n = None;
    for d in s.chars().map_while(|c| c.to_digit(by as u32)) {
        n = Some(n.unwrap_or(0.) * by as f64 + d as f64)
    }
    n.map_or(f64::NAN, |n: f64| if minus { -n } else { n })
}
/// `n.toString(by)`.
fn based(n: f64, by: u32) -> String {
    if by == 10 || !n.is_finite() {
        return js::text(n);
    }
    let digit = |d: f64| char::from_digit(d as u32, by).unwrap_or('0');
    let (mut whole, mut part, mut out) = (n.abs().trunc(), n.abs().fract(), vec![]);
    while whole >= 1. {
        out.push(digit(whole % by as f64));
        whole = (whole / by as f64).trunc()
    }
    if out.is_empty() {
        out.push('0')
    }
    if n < 0. {
        out.push('-')
    }
    let mut out: String = out.into_iter().rev().collect();
    if part > 0. {
        out.push('.');
        for _ in 0..52 {
            part *= by as f64;
            out.push(digit(part.trunc()));
            part = part.fract();
            if part == 0. {
                break;
            }
        }
    }
    out
}

/// Dates, in milliseconds since 1970.
mod date {
    use super::*;
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    pub fn now() -> f64 {
        (glib::real_time() / 1000) as f64
    }
    /// How many minutes the clock here is ahead at that time.
    fn ahead(t: f64) -> f64 {
        let there = glib::DateTime::from_unix_local((t / 1000.).floor() as i64);
        there.map_or(0., |d| d.utc_offset().as_minutes() as f64)
    }
    /// Year, month (0 to 11), day, hour, minute, second, millisecond.
    fn parts(t: f64) -> [f64; 7] {
        let (days, ms) = ((t / 864e5).floor(), t.rem_euclid(864e5));
        let z = days as i64 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 2 } else { mp - 10 });
        let y = yoe + era * 400 + i64::from(m < 2);
        [y as f64, m as f64, d as f64, (ms / 36e5).floor(), (ms / 6e4).floor() % 60., (ms / 1e3).floor() % 60., ms % 1000.]
    }
    /// ECMA-262 TimeClip: keep finite timestamps within ±100,000,000 days of 1970 so calendar math never overflows.
    pub fn clip(t: f64) -> f64 {
        if t.is_finite() && t.abs() <= 8.64e15 {
            t.trunc()
        } else {
            f64::NAN
        }
    }
    fn whole([y, m, d, h, min, s, ms]: [f64; 7]) -> f64 {
        if [y, m, d, h, min, s, ms].iter().any(|v| !v.is_finite() || v.abs() > 1e9) {
            return f64::NAN;
        }
        let (y, m) = ((y.trunc() + (m.trunc() / 12.).floor()) as i64, m.trunc().rem_euclid(12.) as i64);
        let y = if m < 2 { y - 1 } else { y };
        let mp = (m + 10) % 12;
        let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + (153 * mp + 2) / 5;
        let days = (era * 146_097 + doe - 719_468) as f64 + d.trunc() - 1.;
        clip(days * 864e5 + h.trunc() * 36e5 + min.trunc() * 6e4 + s.trunc() * 1e3 + ms.trunc())
    }
    /// The time of a date as the clock here has it.
    pub fn local(p: [f64; 7]) -> f64 {
        let t = whole(p);
        if t.is_nan() {
            return t;
        }
        let first = t - ahead(t) * 6e4;
        clip(t - ahead(first) * 6e4)
    }
    /// "2004-01-31", with a time or without.
    pub fn read(s: &str) -> f64 {
        let n: Vec<f64> = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(js::number).collect();
        let iso = s.trim().get(4..5) == Some("-") && s.trim().get(7..8) == Some("-");
        if !iso || n.len() < 3 {
            return f64::NAN;
        }
        let at = |i: usize| n.get(i).copied().unwrap_or(0.);
        let p = [n[0], n[1] - 1., n[2], at(3), at(4), at(5), 0.];
        if n.len() == 3 || s.trim().ends_with('Z') { whole(p) } else { local(p) }
    }
    pub fn text(t: f64, how: &str) -> String {
        if !t.is_finite() || t.abs() > 8.64e15 {
            return "Invalid Date".into();
        }
        let away = ahead(t);
        let utc = matches!(how, "toUTCString" | "toGMTString");
        let here = if utc { t } else { t + away * 6e4 };
        let [y, m, d, h, min, s, _] = parts(here);
        let (day, month) = (DAYS[((here / 864e5).floor() + 4.).rem_euclid(7.) as usize], MONTHS[m as usize]);
        if utc {
            return format!("{day}, {d:02} {month} {y:04} {h:02}:{min:02}:{s:02} GMT");
        }
        let sign = if away < 0. { '-' } else { '+' };
        let zone = format!("GMT{sign}{:02}{:02}", (away.abs() / 60.).floor(), away.abs() % 60.);
        let (date, time) = (format!("{day} {month} {d:02} {y:04}"), format!("{h:02}:{min:02}:{s:02} {zone}"));
        let short = format!("{}/{d}/{y}", m + 1.);
        let twelve = if h % 12. == 0. { 12. } else { h % 12. };
        let clock = format!("{twelve}:{min:02}:{s:02} {}", if h < 12. { "AM" } else { "PM" });
        match how {
            "toLocaleString" => format!("{short}, {clock}"),
            "toLocaleDateString" => short,
            "toLocaleTimeString" => clock,
            "toDateString" => date,
            "toTimeString" => time,
            _ => format!("{date} {time}"),
        }
    }
    const PARTS: [&str; 7] = ["FullYear", "Month", "Date", "Hours", "Minutes", "Seconds", "Milliseconds"];
    pub fn knows(k: &str) -> bool {
        const MORE: [&str; 14] = [
            "getDay", "getTime", "getTimezoneOffset", "getYear", "getUTCDay", "setTime", "valueOf", "toLocaleString", "toLocaleDateString",
            "toLocaleTimeString", "toString", "toUTCString", "toGMTString", "toDateString",
        ];
        let part = |k: &str| PARTS.contains(&k);
        MORE.contains(&k)
            || k == "toTimeString"
            || k.strip_prefix("getUTC").is_some_and(part)
            || k.strip_prefix("get").is_some_and(part)
            || k.strip_prefix("set").is_some_and(part)
    }
    pub fn method(at: &Cell<f64>, k: &str, a: &[f64]) -> Val {
        let t = at.get();
        if k.starts_with("to") {
            return text(t, k).into();
        }
        if k == "setTime" {
            at.set(clip(a.first().copied().unwrap_or(f64::NAN)))
        } else if let Some(first) = k.strip_prefix("set").and_then(|k| PARTS.iter().position(|p| *p == k)) {
            if !t.is_finite() || t.abs() > 8.64e15 || a.is_empty() {
                at.set(f64::NAN);
            } else {
                let mut p = parts(t + ahead(t) * 6e4);
                // (the day is the last of a date, the milliseconds the last of a time)
                let last = if first < 3 { 3 } else { 7 };
                for (p, a) in p[first..last].iter_mut().zip(a) {
                    *p = *a
                }
                at.set(local(p))
            }
        }
        if !k.starts_with("get") || k == "getTime" {
            return Val::Num(at.get());
        }
        if !t.is_finite() || t.abs() > 8.64e15 {
            return Val::Num(f64::NAN);
        }
        let (k, there) = match k.strip_prefix("getUTC") {
            Some(k) => (k, t),
            None => (&k[3..], t + ahead(t) * 6e4),
        };
        let p = parts(there);
        Val::Num(match k {
            "Day" => ((there / 864e5).floor() + 4.).rem_euclid(7.),
            "TimezoneOffset" => -ahead(t),
            "Year" => p[0] - 1900.,
            k => PARTS.iter().position(|n| *n == k).map_or(f64::NAN, |i| p[i]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Small {
        seen: HashMap<String, Val>,
        el: HashMap<String, Val>,
    }
    impl World for Small {
        fn name(&mut self, id: &str) -> Val {
            if id.eq_ignore_ascii_case("player") { Val::Host(Host::Player) } else { Val::Undef }
        }
        fn get(&mut self, h: Host, k: &str) -> Val {
            match h {
                Host::Player if k == "volume" => Val::Num(40.),
                Host::Player => Val::Undef,
                _ => self.el.get(k).cloned().unwrap_or(Val::Undef),
            }
        }
        fn set(&mut self, h: Host, k: &str, v: Val) {
            if h == Host::Player { &mut self.seen } else { &mut self.el }.insert(k.into(), v);
        }
        fn call(&mut self, _: Host, _: &str, _: &[Val]) -> Val {
            Val::Undef
        }
        fn title(&self, _: Host) -> String {
            String::new()
        }
        fn random(&mut self) -> f64 {
            0.5
        }
    }
    fn run(src: &str) -> Said {
        Rc::new(Engine::default()).start(&mut Small::default(), src, None, &[])
    }
    fn same(src: &str, want: impl Into<Val>) {
        let (r, want) = (run(src), want.into());
        assert!(r.error.is_none() && r.v.is(&want), "{src} -> {r:?}, not {want:?}")
    }
    #[test]
    fn invalid_and_extreme_dates_never_panic() {
        for s in [
            "new Date(Infinity).toString()",
            "new Date(-Infinity).toUTCString()",
            "new Date(1e30).toString()",
            "var d=new Date(0); d.setFullYear(1e9); d.toString()",
        ] {
            same(s, "Invalid Date");
        }
        for s in [
            "isNaN(new Date(1e30).getFullYear())",
            "var d=new Date(0); d.setTime(Infinity); isNaN(d.getDay())",
            "var d=new Date(NaN); d.setHours(1,2,3,4); isNaN(d.getTime())",
        ] {
            same(s, true);
        }
    }

    #[test]
    fn splice_can_replace_a_value_in_a_full_list_without_growing_it() {
        let mut world = Small::default();
        let mut run = Run { e: Rc::new(Engine::default()), w: &mut world };
        let list = RefCell::new(vec![Val::Undef; most::LIST]);
        let args = |remove| vec![Val::Num(0.), Val::Num(remove), Val::Num(1.)];

        assert!(run.of_list(&Val::Undef, &list, "splice", args(1.)).is_ok());
        assert!(matches!(
            run.of_list(&Val::Undef, &list, "splice", args(0.)),
            Err(Stop::Limit("list too long"))
        ));
        assert_eq!(list.borrow().len(), most::LIST);
    }

    #[test]
    fn sums_texts_lists_and_the_old_habits_of_jscript() {
        for (s, v) in [
            ("1+2*3", 7.), ("var a=5; a++ + ++a", 12.), ("010", 8.), ("0x1F", 31.), ("7%4", 3.), ("-7>>>28", 15.), ("\"5\"*\"2\"", 10.),
            ("var a=new Array(3); a[5]=1; a.length", 6.), ("parseInt(\"12px\")+parseFloat(\"1.5\")", 13.5), ("Math.max(1,9,3)", 9.),
            ("new Date(2001,1,3).getMonth()", 1.), ("new Date(2001,1,3).getDay()", 6.), ("new Date(2004,1,29,5).getHours()", 5.),
            ("var d=new Date(2004,0,31); d.setMonth(1); d.getDate()", 2.),
        ] {
            same(s, v)
        }
        for (s, v) in [
            ("\"a\"+1+2", "a12"), ("1+2+\"a\"", "3a"), ("1<2 ? \"y\":\"n\"", "y"), ("var a=[3,1,2]; a.sort(); a.join(\"-\")", "1-2-3"),
            ("var s=\"Hello\"; s.length+s.charAt(1)+s.substr(-3,2)+s.toUpperCase()", "5ellHELLO"), ("\"a,b,c\".split(\",\")[1]", "b"),
            ("\"a1b22\".replace(/[0-9]+/g,\"#\")", "a#b#"), ("(5.678).toFixed(1)", "5.7"), ("typeof nothing", "undefined"),
            ("(255).toString(16)", "ff"), ("\"x-y\".replace(\"-\",\"$&$&\")", "x--y"), ("unescape(escape(\"a b\u{e9}\"))", "a b\u{e9}"),
            ("[5,1,4].sort(function(a,b){return b-a})+\"\"", "5,4,1"),
        ] {
            same(s, v)
        }
        for (s, v) in [("null==undefined", true), ("\"1\"==1", true), ("\"1\"===1", false), ("/^a.c$/i.test(\"ABC\")", true)] {
            same(s, v)
        }
    }
    #[test]
    fn sentences() {
        for (s, v) in [
            ("var n=0; for(var i=0;i<10;i++){ if(i==3) continue; if(i==6) break; n+=i } n", 12.),
            ("var n=0; a: for(var i=0;i<3;i++) for(var j=0;j<3;j++){ if(j==1) continue a; if(i==2) break a; n++ } n", 2.),
            ("var o={x:1}; with(o){ x=5 } o.x", 5.), ("function mk(){ var n=0; return function(){ return ++n } } var a=mk(); a(); a()", 2.),
            ("function P(x){this.x=x} P.prototype.dbl=function(){return this.x*2}; new P(4).dbl()", 8.),
            ("var i=0; do { i++ } while(i<5); i", 5.), ("var a = 1\nvar b = 2\na\n+b", 3.), ("f(); function f(){ g=7 } g", 7.),
            ("<!-- hidden\nvar q=4; // x\n/* y */ q", 4.), ("eval(\"1+\"+2)", 3.), ("function t(){ return arguments.length } t(1,2,3)", 3.),
            ("var x = { \"a\": [1,2,{b:3}] }; x.a[2].b", 3.),
        ] {
            same(s, v)
        }
        for (s, v) in [
            ("function f(x){ switch(x){ case 1: return \"one\"; case 2: case 3: x=\"few\"; break; default: x=\"many\" } return x } f(1)+f(3)+f(9)", "onefewmany"),
            ("var r=\"\"; try { r+=\"a\"; throw \"b\" } catch(e) { r+=e } finally { r+=\"c\" } r", "abc"),
            ("var s=\"\"; var o={b:1,a:2}; for(var k in o) s+=k; s", "ba"), ("var e1=\"hi\"; eval(\"e\"+1)", "hi"),
        ] {
            same(s, v)
        }
    }
    #[test]
    fn the_players_things_in_any_capitals_and_a_things_own_values_first() {
        let (e, mut w) = (Rc::new(Engine::default()), Small::default());
        let el = Some(Host::Thing(0));
        w.el = [("left", 10.), ("width", 5.)].map(|(k, v)| (k.to_owned(), Val::Num(v))).into();
        let num = |v: Val| v.number();
        assert_eq!(num(e.start(&mut w, "Player.Volume + 1", None, &[]).v), 41.);
        e.start(&mut w, "player.Mute = !false", None, &[]);
        assert!(w.seen["mute"].truth());
        assert_eq!(num(e.start(&mut w, "jscript:width*2", el, &[]).v), 10.);
        e.start(&mut w, "left = NewState + 1; mine = 3", el, &[("NewState", Val::Num(7.))]);
        assert_eq!((w.el["left"].number(), w.el.contains_key("mine")), (8., false));
        assert_eq!(num(e.start(&mut w, "mine", None, &[]).v), 3.);
        e.start(&mut w, "function go(a){ return a+1 }", None, &[]);
        assert!(e.has("go"));
        assert_eq!(num(e.start(&mut w, "go(1)", None, &[]).v), 2.);
        assert_eq!(num(e.start(&mut w, "player.volume()", None, &[]).v), 40.);
    }
    #[test]
    fn a_script_cannot_get_out() {
        for s in "window document globalThis process require fetch localStorage Function XMLHttpRequest setTimeout self".split(' ') {
            assert!(run(s).error.is_some_and(|e| e.contains("undefined")), "{s}")
        }
        assert!(run("new ActiveXObject(\"Scripting.FileSystemObject\")").error.is_some());
        for s in [
            "\"\".constructor", "(5).constructor", "[].constructor", "({}).constructor", "({}).__proto__", "[].map", "Math.constructor",
            "new Date().constructor", "/a/.constructor", "eval.constructor", "this",
        ] {
            assert!(matches!(run(s).v, Val::Undef), "{s}")
        }
    }
    #[test]
    fn a_script_that_never_ends_or_fills_the_memory_is_stopped_and_cannot_catch_that() {
        let many = "(".repeat(5000);
        let long = format!("var s=\"{}\"; while(1) s.split(\"\")", "a".repeat(9000));
        for s in [
            "while(true);", "for(;;){}", "function f(){ f() } f()", "try { while(1); } catch(e) { \"caught\" }", "while(1) try { throw 1 } catch(e) {}",
            "var s=\"x\"; while(1) s+=s", "var a=[]; while(1) a.push(1)", "new Array(1e9)", "var a=[]; a[1e8]=1", "var a=[]; a[0]=a; a.join()",
            "eval(\"while(1);\")", "var s=\"while(1);\"; for(;;) eval(s)", "var o={toString:function(){ return o+\"\" }}; o+\"\"", &many,
            "var a=[1,2,3]; a.sort(function(){ while(1); })", &long, "function f(){ eval(\"f()\") } f()",
        ] {
            let t = std::time::Instant::now();
            let (r, s) = (run(s), &s[..s.len().min(50)]);
            assert!(r.error.is_some() && !r.v.is(&"caught".into()), "{s}: {r:?}");
            assert!(t.elapsed().as_secs() < 6, "{s} took {:?}", t.elapsed())
        }
        for s in ["/(a+)+$/.test(\"a\")", "/(a|a)*b/.test(\"a\")"] {
            assert!(run(s).error.is_some_and(|e| e.contains("Pattern")), "{s}")
        }
    }
    #[test]
    fn broken_scripts_give_an_error() {
        for s in [
            "var", "if(", "a b c", "\"open", "function(){", "}", "x.", "1=2", "null.x", "undefined()", "#", "for(var i=0;i<", "switch(1){ foo }",
            "/[/", "nothing.at.all", "new 5", "\"a\".foo()",
        ] {
            assert!(run(s).error.is_some(), "{s}")
        }
    }
    #[test]
    fn what_holds_each_other_is_let_go_with_the_skin() {
        let e = Rc::new(Engine::default());
        e.start(&mut Small::default(), "var a={}; a.me=a; function f(){ var g=function(){ return g }; return g } a.g=f();", None, &[]);
        let one = match e.top.v.borrow().get("a") {
            Some(Val::Obj(o)) => Rc::downgrade(o),
            _ => panic!(),
        };
        drop(e);
        assert!(one.upgrade().is_none())
    }
}
