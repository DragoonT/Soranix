//! The scripts of Windows Media Player skins (JScript, old JavaScript), read into a tree. `run`
//! steps through it. Nothing here is ever given to a real JavaScript engine.
use super::run::{stack, Stop, Val, LOW};
use crate::desktop::skin::js;
use std::rc::Rc;

/// What a script may use.
pub mod most {
    pub const STEPS: i64 = 400_000;
    pub const DEPTH: u32 = 90;
    pub const TEXT: usize = 200_000;
    pub const LIST: usize = 20_000;
    pub const SOURCE: usize = 1_500_000;
    pub const NEST: u32 = 160;
}
pub type Word = Rc<str>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    BitOr,
    BitXor,
    BitAnd,
    Same,
    Other,
    Exact,
    NotExact,
    Less,
    More,
    UpTo,
    AtLeast,
    Is,
    In,
    Left,
    Right,
    RightPlain,
    Add,
    Sub,
    Mul,
    Div,
    Rest,
    And,
    Or,
}
#[derive(Debug)]
pub enum Ex {
    Const(Val),
    This,
    Pattern(String, String),
    Var(Word),
    Fun(Rc<Fun>),
    New(Box<Ex>, Vec<Ex>),
    List(Vec<Ex>),
    Object(Vec<(Word, Ex)>),
    Part(Box<Ex>, Box<Ex>),
    Call(Box<Ex>, Vec<Ex>),
    /// `a++` and `++a`: by how much, and whether the old value counts.
    Step(Box<Ex>, f64, bool),
    Not(Box<Ex>),
    Minus(Box<Ex>),
    Plus(Box<Ex>),
    Flip(Box<Ex>),
    Kind(Box<Ex>),
    Void(Box<Ex>),
    Delete(Box<Ex>),
    Two(Op, Box<Ex>, Box<Ex>),
    Choose(Box<Ex>, Box<Ex>, Box<Ex>),
    Put(Box<Ex>, Box<Ex>),
    Change(Op, Box<Ex>, Box<Ex>),
    Then(Box<Ex>, Box<Ex>),
}
impl Ex {
    fn place(&self) -> bool {
        matches!(self, Ex::Var(_) | Ex::Part(..))
    }
}
#[derive(Debug)]
pub enum St {
    Many(Vec<St>),
    Nothing,
    Named(Word, Box<St>),
    Vars(Vec<(Word, Ex)>),
    If(Ex, Box<St>, Option<Box<St>>),
    While(Ex, Box<St>, Vec<Word>),
    Do(Box<St>, Ex, Vec<Word>),
    For(Option<Box<St>>, Option<Ex>, Option<Ex>, Box<St>, Vec<Word>),
    Each(Ex, Ex, Box<St>, Vec<Word>),
    Break(Option<Word>),
    Go(Option<Word>),
    Return(Option<Ex>),
    Throw(Ex),
    With(Ex, Box<St>),
    Try(Box<St>, Option<(Word, Box<St>)>, Option<Box<St>>),
    Switch(Ex, Vec<(Option<Ex>, Vec<St>)>),
    Do1(Ex),
}
#[derive(Debug)]
pub struct Fun {
    pub id: Word,
    pub args: Vec<Word>,
    pub body: Body,
}
#[derive(Debug, Default)]
pub struct Body {
    pub todo: Vec<St>,
    pub vars: Vec<Word>,
    pub funs: Vec<Rc<Fun>>,
}

// ---- words

#[derive(Clone, Debug, PartialEq)]
enum T {
    Num(f64),
    Str(String),
    Pattern(String, String),
    Id(String),
    Key(&'static str),
    Op(&'static str),
    End,
}
struct Token {
    t: T,
    /// It is the first of its line.
    nl: bool,
}
const KEYS: [&str; 28] = [
    "break", "case", "catch", "continue", "default", "delete", "do", "else", "finally", "for", "function", "if", "in", "instanceof", "new",
    "return", "switch", "this", "throw", "try", "typeof", "var", "void", "while", "with", "null", "true", "false",
];
/// The long ones first.
const OPS: [&str; 48] = [
    ">>>=", "===", "!==", ">>>", "<<=", ">>=", "==", "!=", "<=", ">=", "&&", "||", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=",
    "<<", ">>", "{", "}", "(", ")", "[", "]", ";", ",", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^", "!", "~", "?", ":", "=", ".",
];
fn syntax(m: &str) -> Stop {
    Stop::error(m, "SyntaxError")
}
fn lex(src: &str) -> Result<Vec<Token>, Stop> {
    if js::len(src) > most::SOURCE {
        return Err(Stop::Limit("script too long"));
    }
    let s: Vec<char> = src.chars().collect();
    let n = s.len();
    let at = |i: usize| s.get(i).copied().unwrap_or('\0');
    let starts = |i: usize, w: &str| w.chars().enumerate().all(|(k, c)| s.get(i + k) == Some(&c));
    let line = |c: char| matches!(c, '\n' | '\r');
    let (mut out, mut nl, mut i): (Vec<Token>, bool, usize) = (vec![], false, 0);
    let first = |c: char| c.is_ascii_alphabetic() || c == '_' || c == '$' || (c >= '\u{aa}' && c <= '\u{ffff}' && c != '\u{feff}');
    while i < n {
        let c = s[i];
        if line(c) || matches!(c, '\u{2028}' | '\u{2029}') {
            nl = true;
            i += 1;
            continue;
        }
        if c <= ' ' || matches!(c, '\u{a0}' | '\u{feff}') {
            i += 1;
            continue;
        }
        if starts(i, "//") || starts(i, "<!--") || (nl && starts(i, "-->")) {
            while i < n && !line(s[i]) {
                i += 1
            }
            continue;
        }
        if starts(i, "/*") {
            let end = (i + 2..n).find(|e| starts(*e, "*/")).unwrap_or(n);
            nl |= s[i..end].iter().any(|c| line(*c));
            i = end + 2;
            continue;
        }
        let from = i;
        let t = if first(c) {
            while i < n && (first(s[i]) || s[i].is_ascii_digit()) {
                i += 1
            }
            let w: String = s[from..i].iter().collect();
            match KEYS.iter().find(|k| **k == w) {
                Some(k) => T::Key(k),
                None => T::Id(w),
            }
        } else if c.is_ascii_digit() || (c == '.' && at(i + 1).is_ascii_digit()) {
            if c == '0' && matches!(at(i + 1), 'x' | 'X') && at(i + 2).is_ascii_hexdigit() {
                i += 2;
                while at(i).is_ascii_hexdigit() {
                    i += 1
                }
            } else {
                while at(i).is_ascii_digit() {
                    i += 1
                }
                if at(i) == '.' {
                    i += 1;
                    while at(i).is_ascii_digit() {
                        i += 1
                    }
                }
                let sign = usize::from(matches!(at(i + 1), '+' | '-'));
                if matches!(at(i), 'e' | 'E') && at(i + 1 + sign).is_ascii_digit() {
                    i += 1 + sign;
                    while at(i).is_ascii_digit() {
                        i += 1
                    }
                }
            }
            let w: String = s[from..i].iter().collect();
            let old = w.len() > 1 && w.starts_with('0') && w.bytes().all(|b| (b'0'..b'8').contains(&b));
            T::Num(if old { w.bytes().fold(0., |n, b| n * 8. + f64::from(b - b'0')) } else { js::number(&w) })
        } else if c == '"' || c == '\'' {
            let mut w = String::new();
            i += 1;
            loop {
                if i >= n || line(s[i]) {
                    return Err(syntax("Unterminated string"));
                }
                if s[i] == c {
                    i += 1;
                    break;
                }
                if s[i] != '\\' {
                    w.push(s[i]);
                    i += 1;
                    continue;
                }
                let e = s.get(i + 1).copied();
                i += 2;
                match e {
                    Some(e @ ('x' | 'u')) => {
                        let k = if e == 'x' { 2 } else { 4 };
                        let hex: String = s[i.min(n)..(i + k).min(n)].iter().collect();
                        match u32::from_str_radix(&hex, 16).ok().filter(|_| hex.len() == k && !hex.starts_with('+')) {
                            Some(v) => {
                                w.push(char::from_u32(v).unwrap_or('\u{fffd}'));
                                i += k
                            }
                            None => w.push(e),
                        }
                    }
                    Some('\r') => i += usize::from(at(i) == '\n'),
                    Some('\n') | None => {}
                    Some(e) => w.push(match e {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        'v' => '\u{b}',
                        '0' => '\0',
                        e => e,
                    }),
                }
            }
            T::Str(w)
        } else {
            let value = out.last().is_some_and(|p| match &p.t {
                T::Key(k) => matches!(*k, "this" | "null" | "true" | "false"),
                T::Op(o) => matches!(*o, ")" | "]" | "}" | "++" | "--"),
                _ => true,
            });
            if c == '/' && !value {
                let (mut j, mut set) = (i + 1, false);
                while j < n && s[j] != '\n' {
                    match s[j] {
                        '\\' => j += 1,
                        '[' => set = true,
                        ']' => set = false,
                        '/' if !set => break,
                        _ => {}
                    }
                    j += 1
                }
                let body = s[i + 1..j.min(n)].iter().collect();
                i = j + 1;
                let from = i.min(n);
                while at(i).is_ascii_alphabetic() {
                    i += 1
                }
                T::Pattern(body, s[from..i.max(from).min(n)].iter().collect())
            } else {
                let Some(op) = OPS.iter().find(|o| starts(i, o)) else { return Err(syntax("Invalid character")) };
                i += op.len();
                T::Op(op)
            }
        };
        out.push(Token { t, nl });
        nl = false
    }
    out.push(Token { t: T::End, nl: true });
    Ok(out)
}

// ---- sentences

fn strength(t: &T) -> Option<(u8, Op)> {
    let (T::Op(o) | T::Key(o)) = t else { return None };
    Some(match *o {
        "||" => (1, Op::Or),
        "&&" => (2, Op::And),
        "|" => (3, Op::BitOr),
        "^" => (4, Op::BitXor),
        "&" => (5, Op::BitAnd),
        "==" => (6, Op::Same),
        "!=" => (6, Op::Other),
        "===" => (6, Op::Exact),
        "!==" => (6, Op::NotExact),
        "<" => (7, Op::Less),
        ">" => (7, Op::More),
        "<=" => (7, Op::UpTo),
        ">=" => (7, Op::AtLeast),
        "instanceof" => (7, Op::Is),
        "in" => (7, Op::In),
        "<<" => (8, Op::Left),
        ">>" => (8, Op::Right),
        ">>>" => (8, Op::RightPlain),
        "+" => (9, Op::Add),
        "-" => (9, Op::Sub),
        "*" => (10, Op::Mul),
        "/" => (10, Op::Div),
        "%" => (10, Op::Rest),
        _ => return None,
    })
}
struct Parser {
    t: Vec<Token>,
    i: usize,
    deep: u32,
    no_in: bool,
    vars: Vec<Word>,
    funs: Vec<Rc<Fun>>,
}
type P<T> = Result<T, Stop>;
pub fn parse(src: &str) -> P<Body> {
    let mut p = Parser { t: lex(src)?, i: 0, deep: 0, no_in: false, vars: vec![], funs: vec![] };
    let mut todo = vec![];
    while p.t[p.i].t != T::End {
        todo.push(p.statement(vec![])?)
    }
    Ok(Body { todo, vars: p.vars, funs: p.funs })
}
impl Parser {
    fn now(&self) -> &T {
        &self.t[self.i].t
    }
    fn bad(&self, i: usize) -> Stop {
        let w = match &self.t[i.min(self.t.len() - 1)].t {
            T::Num(n) => js::text(*n),
            T::Str(s) | T::Id(s) => s.clone(),
            T::Pattern(a, b) => format!("{a},{b}"),
            T::Key(k) | T::Op(k) => k.to_string(),
            T::End => String::new(),
        };
        syntax(&format!("Syntax error near \"{}\"", js::slice(&w, 0, 20)))
    }
    fn is(&self, v: &str) -> bool {
        matches!(self.now(), T::Op(o) | T::Key(o) if *o == v)
    }
    fn eat(&mut self, v: &str) -> bool {
        let on = self.is(v);
        self.i += usize::from(on);
        on
    }
    fn need(&mut self, v: &str) -> P<()> {
        if self.eat(v) { Ok(()) } else { Err(self.bad(self.i)) }
    }
    /// One word further, never past the end.
    fn next(&mut self) -> T {
        let t = self.now().clone();
        self.i = (self.i + 1).min(self.t.len() - 1);
        t
    }
    fn name(&mut self) -> P<Word> {
        match self.now() {
            T::Id(s) => {
                let s = s.as_str().into();
                self.i += 1;
                Ok(s)
            }
            _ => Err(self.bad(self.i)),
        }
    }
    fn semi(&mut self) -> P<()> {
        if !self.eat(";") && !self.is("}") && *self.now() != T::End && !self.t[self.i].nl {
            return Err(self.bad(self.i));
        }
        Ok(())
    }
    fn nest<R>(&mut self, f: impl FnOnce(&mut Self) -> P<R>) -> P<R> {
        self.deep += 1;
        if self.deep > most::NEST {
            return Err(Stop::Limit("script nested too deep"));
        }
        if stack() < LOW {
            return Err(Stop::Deep);
        }
        let r = f(self);
        self.deep -= 1;
        r
    }
    fn fun(&mut self) -> P<Rc<Fun>> {
        let id = if matches!(self.now(), T::Id(_)) { self.name()? } else { "".into() };
        self.need("(")?;
        let mut args = vec![];
        while !self.is(")") {
            args.push(self.name()?);
            if !self.eat(",") {
                break;
            }
        }
        self.need(")")?;
        let up = (std::mem::take(&mut self.vars), std::mem::take(&mut self.funs));
        self.need("{")?;
        let todo = self.until_brace()?;
        let vars = std::mem::replace(&mut self.vars, up.0);
        let funs = std::mem::replace(&mut self.funs, up.1);
        Ok(Rc::new(Fun { id, args, body: Body { todo, vars, funs } }))
    }
    fn until_brace(&mut self) -> P<Vec<St>> {
        let mut l = vec![];
        while !self.is("}") {
            if *self.now() == T::End {
                return Err(self.bad(self.i));
            }
            l.push(self.statement(vec![])?)
        }
        self.i += 1;
        Ok(l)
    }
    fn primary(&mut self) -> P<Ex> {
        let at = self.i;
        Ok(match self.next() {
            T::Num(n) => Ex::Const(Val::Num(n)),
            T::Str(s) => Ex::Const(Val::Str(s.into())),
            T::Pattern(a, b) => Ex::Pattern(a, b),
            T::Id(s) => Ex::Var(s.into()),
            T::Key("this") => Ex::This,
            T::Key("null") => Ex::Const(Val::Null),
            T::Key("true") => Ex::Const(Val::Bool(true)),
            T::Key("false") => Ex::Const(Val::Bool(false)),
            T::Key("function") => Ex::Fun(self.fun()?),
            T::Key("new") => self.creation()?,
            T::Op("(") => {
                let e = self.nest(Self::expression)?;
                self.need(")")?;
                e
            }
            T::Op("[") => {
                let mut l = vec![];
                while !self.is("]") {
                    if self.eat(",") {
                        l.push(Ex::Const(Val::Undef));
                        continue;
                    }
                    l.push(self.assign()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.need("]")?;
                Ex::List(l)
            }
            T::Op("{") => {
                let mut l = vec![];
                while !self.is("}") {
                    let at = self.i;
                    let k: Word = match self.next() {
                        T::Id(s) | T::Str(s) => s.into(),
                        T::Key(k) => k.into(),
                        T::Num(n) => js::text(n).into(),
                        _ => return Err(self.bad(at)),
                    };
                    self.need(":")?;
                    l.push((k, self.assign()?));
                    if !self.eat(",") {
                        break;
                    }
                }
                self.need("}")?;
                Ex::Object(l)
            }
            _ => return Err(self.bad(at)),
        })
    }
    fn args(&mut self) -> P<Vec<Ex>> {
        let mut l = vec![];
        self.need("(")?;
        while !self.is(")") {
            l.push(self.assign()?);
            if !self.eat(",") {
                break;
            }
        }
        self.need(")")?;
        Ok(l)
    }
    /// The name after a dot.
    fn dotted(&mut self, any: bool) -> P<Box<Ex>> {
        let at = self.i;
        let k: Word = match self.next() {
            T::Id(s) => s.into(),
            T::Key(k) => k.into(),
            T::Num(n) if any => js::text(n).into(),
            T::Str(s) if any => s.into(),
            T::Op(o) if any => o.into(),
            _ => return Err(self.bad(at)),
        };
        Ok(Box::new(Ex::Const(Val::Str(k))))
    }
    fn creation(&mut self) -> P<Ex> {
        self.nest(|p| {
            let mut e = if p.eat("new") { p.creation()? } else { p.primary()? };
            loop {
                if p.eat(".") {
                    e = Ex::Part(Box::new(e), p.dotted(true)?)
                } else if p.eat("[") {
                    let k = p.expression()?;
                    p.need("]")?;
                    e = Ex::Part(Box::new(e), Box::new(k))
                } else {
                    break;
                }
            }
            let a = if p.is("(") { p.args()? } else { vec![] };
            Ok(Ex::New(Box::new(e), a))
        })
    }
    fn call(&mut self) -> P<Ex> {
        let mut e = self.primary()?;
        loop {
            if self.eat(".") {
                e = Ex::Part(Box::new(e), self.dotted(false)?)
            } else if self.eat("[") {
                let k = self.nest(Self::expression)?;
                self.need("]")?;
                e = Ex::Part(Box::new(e), Box::new(k))
            } else if self.is("(") {
                let a = self.nest(Self::args)?;
                e = Ex::Call(Box::new(e), a)
            } else {
                return Ok(e);
            }
        }
    }
    fn postfix(&mut self) -> P<Ex> {
        let e = self.call()?;
        if !self.t[self.i].nl && e.place() {
            for (op, d) in [("++", 1.), ("--", -1.)] {
                if self.eat(op) {
                    return Ok(Ex::Step(Box::new(e), d, true));
                }
            }
        }
        Ok(e)
    }
    fn unary(&mut self) -> P<Ex> {
        self.nest(|p| {
            let at = p.i;
            let (T::Op(o) | T::Key(o)) = *p.now() else { return p.postfix() };
            if !matches!(o, "!" | "-" | "+" | "~" | "++" | "--" | "typeof" | "void" | "delete") {
                return p.postfix();
            }
            p.i += 1;
            let e = Box::new(p.unary()?);
            Ok(match o {
                "++" | "--" if !e.place() => return Err(p.bad(at)),
                "++" => Ex::Step(e, 1., false),
                "--" => Ex::Step(e, -1., false),
                "!" => Ex::Not(e),
                "-" => Ex::Minus(e),
                "+" => Ex::Plus(e),
                "~" => Ex::Flip(e),
                "typeof" => Ex::Kind(e),
                "void" => Ex::Void(e),
                _ => Ex::Delete(e),
            })
        })
    }
    fn binary(&mut self, min: u8) -> P<Ex> {
        let mut l = self.unary()?;
        while let Some((s, op)) = strength(self.now()).filter(|s| s.0 >= min && !(self.no_in && s.1 == Op::In)) {
            self.i += 1;
            l = Ex::Two(op, Box::new(l), Box::new(self.binary(s + 1)?))
        }
        Ok(l)
    }
    fn assign(&mut self) -> P<Ex> {
        self.nest(|p| {
            let e = p.binary(1)?;
            if p.eat("?") {
                let was = std::mem::replace(&mut p.no_in, false);
                let a = p.assign()?;
                p.no_in = was;
                p.need(":")?;
                let b = p.assign()?;
                return Ok(Ex::Choose(Box::new(e), Box::new(a), Box::new(b)));
            }
            let at = p.i;
            let op = match p.now() {
                T::Op("=") => None,
                T::Op("+=") => Some(Op::Add),
                T::Op("-=") => Some(Op::Sub),
                T::Op("*=") => Some(Op::Mul),
                T::Op("/=") => Some(Op::Div),
                T::Op("%=") => Some(Op::Rest),
                T::Op("&=") => Some(Op::BitAnd),
                T::Op("|=") => Some(Op::BitOr),
                T::Op("^=") => Some(Op::BitXor),
                T::Op("<<=") => Some(Op::Left),
                T::Op(">>=") => Some(Op::Right),
                T::Op(">>>=") => Some(Op::RightPlain),
                _ => return Ok(e),
            };
            if !e.place() && !matches!(e, Ex::Call(..)) {
                return Err(p.bad(at));
            }
            p.i += 1;
            let v = Box::new(p.assign()?);
            match op {
                None => Ok(Ex::Put(Box::new(e), v)),
                Some(_) if !e.place() => Err(p.bad(at)),
                Some(op) => Ok(Ex::Change(op, Box::new(e), v)),
            }
        })
    }
    fn expression(&mut self) -> P<Ex> {
        let mut e = self.assign()?;
        while self.eat(",") {
            e = Ex::Then(Box::new(e), Box::new(self.assign()?))
        }
        Ok(e)
    }
    fn variables(&mut self) -> P<St> {
        let mut l = vec![];
        loop {
            let id = self.name()?;
            self.vars.push(id.clone());
            if self.eat("=") {
                l.push((id, self.assign()?))
            }
            if !self.eat(",") {
                return Ok(St::Vars(l));
            }
        }
    }
    fn bracket(&mut self) -> P<Ex> {
        self.need("(")?;
        let e = self.expression()?;
        self.need(")")?;
        Ok(e)
    }
    fn inner(&mut self) -> P<Box<St>> {
        self.statement(vec![]).map(Box::new)
    }
    /// `ls`: the names just before it.
    fn statement(&mut self, ls: Vec<Word>) -> P<St> {
        self.nest(|p| p.one(ls))
    }
    fn one(&mut self, ls: Vec<Word>) -> P<St> {
        let at = self.i;
        if self.eat("{") {
            return Ok(St::Many(self.until_brace()?));
        }
        if self.eat(";") {
            return Ok(St::Nothing);
        }
        if let T::Id(id) = self.now() {
            if self.t[self.i + 1].t == T::Op(":") {
                let id: Word = id.as_str().into();
                self.i += 2;
                let mut all = ls;
                all.push(id.clone());
                return Ok(St::Named(id, Box::new(self.statement(all)?)));
            }
        }
        let T::Key(k) = *self.now() else {
            let e = self.expression()?;
            self.semi()?;
            return Ok(St::Do1(e));
        };
        self.i += 1;
        Ok(match k {
            "var" => {
                let s = self.variables()?;
                self.semi()?;
                s
            }
            "function" => {
                let f = self.fun()?;
                if f.id.is_empty() {
                    return Err(self.bad(at));
                }
                self.funs.push(f);
                St::Nothing
            }
            "if" => {
                let c = self.bracket()?;
                let a = self.inner()?;
                let b = if self.eat("else") { Some(self.inner()?) } else { None };
                St::If(c, a, b)
            }
            "while" => St::While(self.bracket()?, self.inner()?, ls),
            "do" => {
                let b = self.inner()?;
                self.need("while")?;
                let c = self.bracket()?;
                self.eat(";");
                St::Do(b, c, ls)
            }
            "for" => {
                self.need("(")?;
                self.no_in = true;
                let first = self.first();
                self.no_in = false;
                let (a, each) = first?;
                if let Some(id) = each {
                    self.need("in")?;
                    let o = self.expression()?;
                    self.need(")")?;
                    return Ok(St::Each(id, o, self.inner()?, ls));
                }
                self.need(";")?;
                let c = if self.is(";") { None } else { Some(self.expression()?) };
                self.need(";")?;
                let n = if self.is(")") { None } else { Some(self.expression()?) };
                self.need(")")?;
                St::For(a.map(Box::new), c, n, self.inner()?, ls)
            }
            "break" | "continue" => {
                let named = matches!(self.now(), T::Id(_)) && !self.t[self.i].nl;
                let l = if named { Some(self.name()?) } else { None };
                self.semi()?;
                if k == "break" { St::Break(l) } else { St::Go(l) }
            }
            "return" => {
                let none = self.is(";") || self.is("}") || *self.now() == T::End || self.t[self.i].nl;
                let e = if none { None } else { Some(self.expression()?) };
                self.semi()?;
                St::Return(e)
            }
            "throw" => {
                let e = self.expression()?;
                self.semi()?;
                St::Throw(e)
            }
            "with" => St::With(self.bracket()?, self.inner()?),
            "try" => {
                let b = self.inner()?;
                let c = if self.eat("catch") {
                    self.need("(")?;
                    let id = self.name()?;
                    self.need(")")?;
                    Some((id, self.inner()?))
                } else {
                    None
                };
                let f = if self.eat("finally") { Some(self.inner()?) } else { None };
                if c.is_none() && f.is_none() {
                    return Err(self.bad(self.i));
                }
                St::Try(b, c, f)
            }
            "switch" => {
                let e = self.bracket()?;
                self.need("{")?;
                let mut cs = vec![];
                while !self.eat("}") {
                    let c = if self.eat("default") {
                        None
                    } else {
                        self.need("case")?;
                        Some(self.expression()?)
                    };
                    self.need(":")?;
                    let mut l = vec![];
                    while !self.is("case") && !self.is("default") && !self.is("}") {
                        l.push(self.inner().map(|s| *s)?)
                    }
                    cs.push((c, l))
                }
                St::Switch(e, cs)
            }
            _ => {
                self.i = at;
                let e = self.expression()?;
                self.semi()?;
                St::Do1(e)
            }
        })
    }
    /// What `for (` starts with: a sentence, or what each name is put in.
    fn first(&mut self) -> P<(Option<St>, Option<Ex>)> {
        if self.eat("var") {
            if matches!(self.now(), T::Id(_)) && self.t[self.i + 1].t == T::Key("in") {
                let id = self.name()?;
                self.vars.push(id.clone());
                return Ok((None, Some(Ex::Var(id))));
            }
            return Ok((Some(self.variables()?), None));
        }
        if self.is(";") {
            return Ok((None, None));
        }
        let e = self.expression()?;
        Ok(if self.is("in") { (None, Some(e)) } else { (Some(St::Do1(e)), None) })
    }
}
