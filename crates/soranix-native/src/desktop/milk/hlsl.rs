//! MilkDrop 2 presets bring shaders in Direct3D's language, HLSL. This writes them again in
//! OpenGL's, GLSL. HLSL turns numbers silently into what is needed (`float3 a = b.x * c4;`) and
//! GLSL never does, so the type of every part is worked out on the way.
//!
//! All names of the preset's own get "m_" in front, so that they can't be anything of GLSL's.
use super::shader::{Kind, SAMPLERS, SOLID, TOLD};
use std::{
    collections::{HashMap, VecDeque},
    fmt::Write,
    rc::Rc,
};

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num { text: String, whole: bool },
    Name(String),
    Sign(&'static str),
    End,
}
use Token::*;
/// The longest come first.
const SIGNS: [&str; 47] = [
    "<<=", ">>=", "##", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "^=", "|=",
    "&=", "++", "--", "<<", ">>", "+", "-", "*", "/", "%", "^", "|", "&", "<", ">", "=", "!", "?", ":",
    ",", ";", "(", ")", "{", "}", "[", "]", ".", "~", "#", "\"",
];
/// Parts inside parts, macros, and how long it all may become.
const NESTED: usize = 150;
const MOST_MACROS: usize = 2000;
const MOST_TOKENS: usize = 300_000;
const LONGEST: usize = 1 << 20;

fn without_comments(text: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(text.len()), text);
    while let Some(at) = rest.find("//").into_iter().chain(rest.find("/*")).min() {
        out += &rest[..at];
        let line = rest[at..].starts_with("//");
        let body = &rest[at + 2..];
        rest = match body.find(if line { "\n" } else { "*/" }) {
            Some(end) if line => &body[end..],
            Some(end) => &body[end + 2..],
            None => "",
        };
        out.push(' ')
    }
    out + rest
}
fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let b = text.as_bytes();
    let word = |c: Option<&u8>| c.is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
    let digit = |c: Option<&u8>| c.is_some_and(u8::is_ascii_digit);
    let (mut i, mut out) = (0, vec![]);
    'next: while i < b.len() {
        let from = i;
        if b[i].is_ascii_whitespace() {
            i += 1;
        } else if digit(b.get(i)) || (b[i] == b'.' && digit(b.get(i + 1))) {
            if b[i] == b'0' && matches!(b.get(i + 1), Some(b'x' | b'X')) {
                i += 2;
                while word(b.get(i)) {
                    i += 1
                }
                let v = i64::from_str_radix(&text[from + 2..i], 16).map_err(|e| e.to_string())?;
                out.push(Num { text: v.to_string(), whole: true });
                continue;
            }
            while digit(b.get(i)) {
                i += 1
            }
            let mut whole = true;
            // ("1.xxx" is a one, three times)
            let ends = |i: usize| {
                let end = matches!(b.get(i), Some(b'f' | b'F' | b'h' | b'H')) as usize;
                !word(b.get(i + end)) || matches!(b.get(i), Some(b'e' | b'E'))
            };
            if b.get(i) == Some(&b'.') && (digit(b.get(i + 1)) || ends(i + 1)) {
                whole = false;
                i += 1;
                while digit(b.get(i)) {
                    i += 1
                }
            }
            if matches!(b.get(i), Some(b'e' | b'E')) {
                let sign = matches!(b.get(i + 1), Some(b'+' | b'-')) as usize;
                if digit(b.get(i + 1 + sign)) {
                    whole = false;
                    i += 1 + sign;
                    while digit(b.get(i)) {
                        i += 1
                    }
                }
            }
            let mut text = text[from..i].to_owned();
            match b.get(i) {
                Some(b'f' | b'F' | b'h' | b'H') => (whole, i) = (false, i + 1),
                Some(b'u' | b'U' | b'l' | b'L') => i += 1,
                _ => {}
            }
            if whole {
                text = text.parse::<i64>().unwrap_or(i32::MAX as i64).min(i32::MAX as i64).to_string()
            } else if !text.contains(['.', 'e', 'E']) {
                text += ".0"
            }
            out.push(Num { text, whole })
        } else if word(b.get(i)) {
            while word(b.get(i)) {
                i += 1
            }
            out.push(Name(text[from..i].to_owned()))
        } else {
            for sign in SIGNS {
                if b[i..].starts_with(sign.as_bytes()) {
                    out.push(Sign(sign));
                    i += sign.len();
                    continue 'next;
                }
            }
            return Err(format!("a sign that isn't known: {:?}", text[i..].chars().next()));
        }
    }
    Ok(out)
}

// ---- #define and the like -------------------------------------------------------------------

/// What MilkDrop puts in front of every shader.
const BEFORE: &str = "
#define M_PI 3.14159265359
#define M_PI_2 6.28318530718
#define M_INV_PI_2 0.159154943091895
#define GetMain(uv) (tex2D(sampler_main,uv).xyz)
#define GetPixel(uv) (tex2D(sampler_main,uv).xyz)
#define GetBlur1(uv) (tex2D(sampler_blur1,uv).xyz*scale1+bias1)
#define GetBlur2(uv) (tex2D(sampler_blur2,uv).xyz*scale2+bias2)
#define GetBlur3(uv) (tex2D(sampler_blur3,uv).xyz*scale3+bias3)
#define lum(x) (dot(x,float3(0.32,0.49,0.29)))
#define tex2d tex2D
#define tex3d tex3D
#define sat saturate
#define mip_x (log2(texsize.x))
#define mip_y (log2(texsize.y))
#define mip_xy (0.5*(log2(texsize.x)+log2(texsize.y)))
#define mip_avg mip_xy
";
struct Macro {
    args: Option<Vec<String>>,
    body: Vec<Token>,
}
/// The macros a token comes from: they are not used on it again.
type Hidden = Option<Rc<(String, Link)>>;
#[derive(Clone, Default)]
struct Link(Hidden);
impl Link {
    fn has(&self, name: &str) -> bool {
        let mut at = &self.0;
        while let Some(one) = at {
            if one.0 == name {
                return true;
            }
            at = &one.1 .0
        }
        false
    }
    fn and(&self, name: &str) -> Link {
        Link(Some(Rc::new((name.to_owned(), self.clone()))))
    }
}
#[derive(Default)]
struct Macros {
    known: HashMap<String, Macro>,
    /// How many tokens were looked at.
    work: usize,
}
impl Macros {
    fn expand(&mut self, all: Vec<Token>) -> Result<Vec<Token>, String> {
        let mut todo: VecDeque<(Token, Link)> = all.into_iter().map(|t| (t, Link::default())).collect();
        let mut out = vec![];
        while let Some((token, hidden)) = todo.pop_front() {
            self.work += 1;
            if self.work > MOST_TOKENS {
                return Err("too long".into());
            }
            let Name(name) = &token else {
                out.push(token);
                continue;
            };
            let known = self.known.get(name).filter(|_| !hidden.has(name));
            let call = matches!(todo.front(), Some((Sign("("), _)));
            let Some(m) = known.filter(|m| m.args.is_none() || call) else {
                out.push(token);
                continue;
            };
            let hidden = hidden.and(name);
            let mut new: Vec<(Token, Link)> = vec![];
            if let Some(names) = &m.args {
                let mut given: Vec<Vec<(Token, Link)>> = vec![vec![]];
                let mut deep = 0;
                loop {
                    let one = todo.pop_front().ok_or("a macro without an end")?;
                    match &one.0 {
                        Sign("(" | "[" | "{") => deep += 1,
                        Sign(")" | "]" | "}") => deep -= 1,
                        Sign(",") if deep == 1 => {
                            given.push(vec![]);
                            continue;
                        }
                        _ => {}
                    }
                    if deep == 0 {
                        break;
                    }
                    if deep > 1 || !matches!(one.0, Sign("(")) {
                        given.last_mut().unwrap().push(one)
                    }
                }
                if given.len() != names.len() && !(names.is_empty() && given[0].is_empty()) {
                    return Err(format!("{name} with {} values", given.len()));
                }
                for t in &m.body {
                    let arg = names.iter().position(|n| matches!(t, Name(t) if t == n));
                    match arg {
                        Some(i) => new.extend(given[i].iter().cloned()),
                        None => new.push((t.clone(), hidden.clone())),
                    }
                    if new.len() > MOST_TOKENS {
                        return Err("too long".into());
                    }
                }
            } else {
                new.extend(m.body.iter().map(|t| (t.clone(), hidden.clone())))
            }
            for one in new.into_iter().rev() {
                todo.push_front(one)
            }
        }
        Ok(out)
    }
    fn define(&mut self, line: &str) -> Result<(), String> {
        let line = line.trim();
        let end = line.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(line.len());
        let (name, rest) = line.split_at(end);
        let (args, body) = match rest.strip_prefix('(') {
            Some(rest) => {
                let (args, body) = rest.split_once(')').ok_or("a macro without an end")?;
                let args = args.split(',').map(|a| a.trim().to_owned()).filter(|a| !a.is_empty());
                (Some(args.collect()), body)
            }
            None => (None, rest),
        };
        if name.is_empty() || self.known.len() > MOST_MACROS {
            return Err("a macro that isn't understood".into());
        }
        self.known.insert(name.to_owned(), Macro { args, body: tokens(body)? });
        Ok(())
    }
    /// The whole text, with all of this done.
    fn work(&mut self, text: &str) -> Result<Vec<Token>, String> {
        let text = text.replace("\r\n", "\n").replace("\\\n", " ");
        let (mut out, mut plain) = (vec![], String::new());
        // For each #if: whether its lines count now, and whether one of its parts did.
        let mut ifs: Vec<(bool, bool)> = vec![];
        for line in text.lines() {
            let on = ifs.iter().all(|i| i.0);
            let Some(line) = line.trim_start().strip_prefix('#') else {
                if on {
                    plain += line;
                    plain.push('\n')
                }
                continue;
            };
            out.extend(self.expand(tokens(&std::mem::take(&mut plain))?)?);
            let line = line.trim_start();
            let (what, rest) = line.split_at(line.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(line.len()));
            let rest = rest.trim();
            match what {
                "ifdef" | "ifndef" => {
                    let yes = self.known.contains_key(rest) == (what == "ifdef");
                    ifs.push((yes, yes))
                }
                "if" => {
                    let yes = on && self.holds(rest)?;
                    ifs.push((yes, yes))
                }
                "elif" => {
                    let (_, before) = ifs.pop().ok_or("#elif alone")?;
                    let yes = !before && ifs.iter().all(|i| i.0) && self.holds(rest)?;
                    ifs.push((yes, before || yes))
                }
                "else" => {
                    let last = ifs.last_mut().ok_or("#else alone")?;
                    *last = (!last.1, true)
                }
                "endif" => drop(ifs.pop().ok_or("#endif alone")?),
                "define" if on => self.define(rest)?,
                "undef" if on => drop(self.known.remove(rest)),
                _ => {}
            }
        }
        out.extend(self.expand(tokens(&plain)?)?);
        Ok(out)
    }
    /// The simple ones: a number, or `defined(name)`.
    fn holds(&mut self, text: &str) -> Result<bool, String> {
        let (not, text) = match text.strip_prefix('!') {
            Some(rest) => (true, rest.trim()),
            None => (false, text),
        };
        let yes = if let Some(name) = text.strip_prefix("defined") {
            self.known.contains_key(name.trim_matches(|c: char| "() \t".contains(c)))
        } else {
            match &self.expand(tokens(text)?)?[..] {
                [Num { text, .. }] => text.parse::<f64>().unwrap_or(0.) != 0.,
                [Name(_)] => false,
                _ => return Err("an #if that isn't understood".into()),
            }
        };
        Ok(yes != not)
    }
}

// ---- types ------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
enum Base {
    Bool,
    Int,
    Float,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    One,
    Row(u8),
    /// Rows and columns. In GLSL it lies on its side: a row of HLSL's is a column there, which
    /// keeps `m[1]` and the order of the numbers as they were.
    Mat(u8, u8),
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Type {
    Is(Base, Shape),
    Sampler,
    Solid,
    Void,
}
use {Base::*, Shape::*, Type::*};
const FLOAT: Type = Is(Float, One);
const fn vec(n: u8) -> Type {
    Is(Float, Row(n))
}
impl Type {
    fn named(name: &str) -> Option<Type> {
        match name {
            "void" => return Some(Void),
            "sampler" | "sampler2D" | "sampler2d" => return Some(Sampler),
            "sampler3D" | "sampler3d" => return Some(Solid),
            _ => {}
        }
        let end = name.find(|c: char| c.is_ascii_digit()).unwrap_or(name.len());
        let (word, size) = name.split_at(end);
        let base = match word {
            "float" | "half" | "double" | "fixed" => Float,
            "int" | "uint" => Int,
            "bool" => Bool,
            _ => return None,
        };
        let n = |c: u8| (b'1'..=b'4').contains(&c).then(|| c - b'0');
        let shape = match *size.as_bytes() {
            [] | [b'1'] => One,
            [a] => Row(n(a)?),
            [r, b'x', c] => match (n(r)?, n(c)?) {
                (1, 1) => One,
                (1, n) | (n, 1) => Row(n),
                (r, c) => Mat(r, c),
            },
            _ => return None,
        };
        Some(Is(base, shape))
    }
    /// How GLSL calls it.
    fn name(self) -> String {
        match self {
            Sampler => "sampler2D".into(),
            Solid => "sampler3D".into(),
            Void => "void".into(),
            Is(Float, One) => "float".into(),
            Is(Int, One) => "int".into(),
            Is(Bool, One) => "bool".into(),
            Is(Float, Row(n)) => format!("vec{n}"),
            Is(Int, Row(n)) => format!("ivec{n}"),
            Is(Bool, Row(n)) => format!("bvec{n}"),
            Is(_, Mat(r, c)) => format!("mat{r}x{c}"),
        }
    }
    fn parts(self) -> Result<(Base, Shape), String> {
        match self {
            Is(b, s) => Ok((b, s)),
            _ => Err(format!("a number expected, not {}", self.name())),
        }
    }
}
impl Shape {
    fn count(self) -> usize {
        match self {
            One => 1,
            Row(n) => n as usize,
            Mat(r, c) => r as usize * c as usize,
        }
    }
    /// What two become together: a single number goes with all, else the smaller one counts.
    fn with(self, other: Shape) -> Result<Shape, String> {
        Ok(match (self, other) {
            (One, s) | (s, One) => s,
            (Row(a), Row(b)) => Row(a.min(b)),
            (Mat(a, b), Mat(c, d)) => Mat(a.min(c), b.min(d)),
            _ => return Err(format!("{self:?} with {other:?}")),
        })
    }
}
/// A part that is written already.
#[derive(Clone, Debug)]
struct Done {
    text: String,
    is: Type,
    /// How many there are, for a list.
    list: Option<usize>,
    /// Its value, if it is a plain whole number.
    whole: Option<i64>,
}
impl Done {
    fn new(text: impl Into<String>, is: Type) -> Self {
        Self { text: text.into(), is, list: None, whole: None }
    }
    /// The same as another type, silently as HLSL does it.
    fn to(self, want: Type) -> Result<Done, String> {
        self.turned(want, false)
    }
    fn turned(self, want: Type, asked: bool) -> Result<Done, String> {
        if self.list.is_some() {
            return Err("a list where a number should be".into());
        }
        if self.is == want {
            return Ok(self);
        }
        let ((_, have), (base, shape)) = (self.is.parts()?, want.parts()?);
        let text = self.text;
        let text = match (have, shape) {
            (One, Mat(r, c)) => {
                // (GLSL would only fill the diagonal)
                let row = format!("vec{c}({text})");
                format!("{}({})", want.name(), vec![row; r as usize].join(", "))
            }
            (Row(_), One) => format!("{}({text}.x)", want.name()),
            (Row(a), Row(b)) if a > b => format!("{}({text}.{})", want.name(), &"xyzw"[..b as usize]),
            (Mat(..), One) => format!("{}({text}[0].x)", want.name()),
            (Mat(a, b), Mat(c, d)) if a >= c && b >= d => format!("{}({text})", want.name()),
            (Row(4), Mat(2, 2)) | (Mat(2, 2), Row(4)) if asked => match shape {
                Mat(..) => format!("mat2x2({text})"),
                _ => format!("vec4({text}[0], {text}[1])"),
            },
            (a, b) if a == b || a == One => format!("{}({text})", want.name()),
            _ => return Err(format!("{have:?} can't be {shape:?}")),
        };
        if text.len() > LONGEST {
            return Err("too long".into());
        }
        Ok(Done::new(text, Is(base, shape)))
    }
}

// ---- the text ----------------------------------------------------------------------------------

#[derive(Clone)]
struct Var {
    /// Its name in GLSL.
    name: String,
    is: Type,
    list: Option<usize>,
    /// For the size of lists.
    whole: Option<i64>,
}
#[derive(Clone)]
struct Function {
    name: String,
    gives: Type,
    takes: Vec<(Type, bool)>,
}
struct Writer {
    kind: Kind,
    tokens: Vec<Token>,
    at: usize,
    nested: usize,
    scopes: Vec<HashMap<String, Var>>,
    functions: HashMap<String, Vec<Function>>,
    /// How many names were given out: each is used once only.
    names: usize,
    /// What the function gives that is being written. None: the shader itself.
    gives: Option<Type>,
    /// What stands before the shader, and what it does first.
    head: String,
    first: String,
    declared: Vec<String>,
}
type Read<T = Done> = Result<T, String>;

/// Things GLSL has no function for. (A program that divides by nothing should not go blind.)
const HELPERS: &str = "\
float milk_mod(float a, float b) { return a - b * trunc(a / b); }
vec2 milk_mod(vec2 a, vec2 b) { return a - b * trunc(a / b); }
vec3 milk_mod(vec3 a, vec3 b) { return a - b * trunc(a / b); }
vec4 milk_mod(vec4 a, vec4 b) { return a - b * trunc(a / b); }
mat4x3 milk_turn(vec4 a, vec4 b) {
vec3 s = sin(a.xyz * 6.2831853), c = cos(a.xyz * 6.2831853);
mat3 x = mat3(1., 0., 0., 0., c.x, s.x, 0., -s.x, c.x);
mat3 y = mat3(c.y, 0., -s.y, 0., 1., 0., s.y, 0., c.y);
mat3 z = mat3(c.z, s.z, 0., -s.z, c.z, 0., 0., 0., 1.);
mat3 all = x * y * z;
return mat4x3(all[0], all[1], all[2], b.xyz);
}
";

/// `warp` or `comp` of a `.milk` file, written for `Shader`.
pub fn translate(kind: Kind, text: &str) -> Result<String, String> {
    if text.len() > LONGEST {
        return Err("too long".into());
    }
    let mut macros = Macros::default();
    macros.work(BEFORE)?;
    let mut tokens = macros.work(&without_comments(text))?;
    tokens.push(End);
    let mut w = Writer {
        kind,
        tokens,
        at: 0,
        nested: 0,
        scopes: vec![HashMap::new()],
        functions: HashMap::new(),
        names: 0,
        gives: None,
        head: HELPERS.into(),
        first: String::new(),
        declared: vec![],
    };
    let body = w.shader()?;
    let out = format!("{}shader_body {{\n{}{body}}}\n", w.head, w.first);
    if out.len() > LONGEST { Err("too long".into()) } else { Ok(out) }
}

impl Writer {
    fn peek(&self) -> &Token {
        &self.tokens[self.at]
    }
    fn after(&self, n: usize) -> &Token {
        self.tokens.get(self.at + n).unwrap_or(&End)
    }
    fn next(&mut self) -> Token {
        let t = self.tokens[self.at].clone();
        self.at = (self.at + 1).min(self.tokens.len() - 1);
        t
    }
    fn is(&mut self, sign: &str) -> bool {
        let yes = matches!(self.peek(), Sign(s) if *s == sign);
        self.at += yes as usize;
        yes
    }
    fn word(&mut self, word: &str) -> bool {
        let yes = matches!(self.peek(), Name(n) if n == word);
        self.at += yes as usize;
        yes
    }
    fn need(&mut self, sign: &str) -> Read<()> {
        if self.is(sign) { Ok(()) } else { Err(format!("{sign} expected, not {:?}", self.peek())) }
    }
    fn name(&mut self) -> Read<String> {
        match self.next() {
            Name(n) => Ok(n),
            t => Err(format!("a name expected, not {t:?}")),
        }
    }
    fn deeper<T>(&mut self, job: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        self.nested += 1;
        if self.nested > NESTED {
            return Err("too deep".into());
        }
        let out = job(self);
        self.nested -= 1;
        out
    }
    /// A type, if one stands here.
    fn a_type(&mut self) -> Option<Type> {
        let Name(name) = self.peek() else { return None };
        let is = Type::named(name)?;
        self.at += 1;
        Some(is)
    }
    fn starts_declaration(&self) -> bool {
        match self.peek() {
            Name(n) if matches!(&**n, "const" | "static" | "uniform" | "extern" | "shared" | "volatile") => true,
            // (`float3(1, 2, 3).x;` is none)
            Name(n) => Type::named(n).is_some() && matches!(self.after(1), Name(_)),
            _ => false,
        }
    }
    fn new_name(&mut self, name: &str) -> String {
        self.names += 1;
        // (two "_" in a row belong to GLSL)
        let plain = name.replace("__", "_0").trim_matches('_').to_owned();
        format!("m_{plain}_{}", self.names).replace("__", "_")
    }

    // ---- outside of functions ----

    fn shader(&mut self) -> Read<String> {
        loop {
            if self.is(";") {
                continue;
            }
            if matches!(self.peek(), End) {
                return Err("no shader_body".into());
            }
            if self.word("shader_body") {
                break;
            }
            let before = self.at;
            self.qualifiers();
            let is = self.a_type().ok_or_else(|| format!("{:?} is not understood", self.peek()))?;
            if matches!((self.peek(), self.after(1)), (Name(_), Sign("("))) {
                self.function(is)?;
                continue;
            }
            self.at = before;
            let mut first = String::new();
            self.declaration(&mut first, true)?;
            self.first += &first
        }
        // The shader's own copies of what it may change.
        self.scopes.push(HashMap::new());
        let light = if self.kind == Kind::Comp { "hue_shader" } else { "vec3(1.0)" };
        for (name, is, from) in [
            ("uv", vec(2), "uv"),
            ("uv_orig", vec(2), "uv_orig"),
            ("rad", FLOAT, "rad"),
            ("ang", FLOAT, "ang"),
            ("hue_shader", vec(3), light),
        ] {
            let own = format!("m_{name}");
            writeln!(self.first, "{} {own} = {from};", is.name()).unwrap();
            self.put(name, Var { name: own, is, list: None, whole: None })
        }
        self.put("ret", Var { name: "ret".into(), is: vec(3), list: None, whole: None });
        self.need("{")?;
        let mut out = String::new();
        while !self.is("}") {
            if matches!(self.peek(), End) {
                return Err("no end".into());
            }
            self.statement(&mut out)?
        }
        Ok(out)
    }
    fn put(&mut self, name: &str, var: Var) {
        self.scopes.last_mut().unwrap().insert(name.to_owned(), var);
    }
    fn qualifiers(&mut self) {
        while matches!(self.peek(), Name(n) if matches!(&**n,
            "const" | "static" | "uniform" | "extern" | "shared" | "volatile" | "inline" | "row_major"))
        {
            self.at += 1
        }
    }
    /// `: COLOR0`
    fn meaning(&mut self) -> Read<()> {
        if self.is(":") {
            self.name()?;
        }
        Ok(())
    }
    fn function(&mut self, gives: Type) -> Read<()> {
        let name = self.name()?;
        let own = self.new_name(&name);
        self.need("(")?;
        self.scopes.push(HashMap::new());
        let (mut takes, mut text) = (vec![], vec![]);
        while !self.is(")") {
            if !takes.is_empty() {
                self.need(",")?
            }
            let mut way = "";
            while let Name(n) = self.peek() {
                match &**n {
                    "in" | "uniform" | "const" => {}
                    "out" => way = "out ",
                    "inout" => way = "inout ",
                    _ => break,
                }
                self.at += 1
            }
            let is = self.a_type().ok_or("a type expected")?;
            if is == Void && takes.is_empty() {
                continue;
            }
            let arg = self.name()?;
            self.meaning()?;
            let own = self.new_name(&arg);
            text.push(format!("{way}{} {own}", is.name()));
            takes.push((is, !way.is_empty()));
            self.put(&arg, Var { name: own, is, list: None, whole: None })
        }
        self.meaning()?;
        let head = format!("{} {own}({})", gives.name(), text.join(", "));
        if self.is(";") {
            // Only announced; it comes later.
            self.scopes.pop();
            return Ok(());
        }
        self.need("{")?;
        // (it can't call itself, but it can be there twice for different types)
        let mut body = String::new();
        self.gives = Some(gives);
        while !self.is("}") {
            if matches!(self.peek(), End) {
                return Err("no end".into());
            }
            self.statement(&mut body)?
        }
        self.gives = None;
        self.scopes.pop();
        self.functions.entry(name).or_default().push(Function { name: own, gives, takes });
        writeln!(self.head, "{head} {{\n{body}}}").unwrap();
        Ok(())
    }

    // ---- statements ----

    /// `float a = 1, b[3];` What is outside of functions is only named there and gets its value
    /// when the shader begins.
    fn declaration(&mut self, out: &mut String, outside: bool) -> Read<()> {
        let mut fixed = false;
        while let Name(n) = self.peek() {
            match &**n {
                "const" => fixed = true,
                "static" | "uniform" | "extern" | "shared" | "volatile" | "row_major" => {}
                _ => break,
            }
            self.at += 1
        }
        let is = self.a_type().ok_or("a type expected")?;
        if is == Void {
            return Err("nothing can be void".into());
        }
        loop {
            let name = self.name()?;
            if matches!(is, Sampler | Solid) {
                // It is known by its name. What stands behind it doesn't matter to us.
                self.sampler(&name, is == Solid)?;
                let mut deep = 0;
                loop {
                    match self.peek() {
                        Sign("{") => deep += 1,
                        Sign("}") => deep -= 1,
                        Sign("," | ";") if deep == 0 => break,
                        End => return Err("no end".into()),
                        _ => {}
                    }
                    self.at += 1
                }
            } else {
                let mut list = None;
                if self.is("[") {
                    let n = self.expression()?.whole.filter(|n| (1..=1024).contains(n));
                    list = Some(n.ok_or("a list whose size isn't known")? as usize);
                    self.need("]")?;
                    if self.is("[") {
                        return Err("a list of lists".into());
                    }
                }
                self.meaning()?;
                let start = if self.is("=") { Some(self.start(is, list)?) } else { None };
                let told = outside && TOLD.iter().any(|t| t.0 == name) || name.starts_with("texsize_");
                // (MilkDrop says those itself; some presets say them again)
                if !told {
                    let whole = start.as_ref().and_then(|s| s.whole).filter(|_| fixed);
                    let own = self.new_name(&name);
                    let zero = match list {
                        None => format!("{}(0)", is.name()),
                        Some(n) => list_of(is, &vec![format!("{}(0)", is.name()); n]),
                    };
                    let text = start.map(|s| s.text).unwrap_or(zero);
                    let size = list.map(|n| format!("[{n}]")).unwrap_or_default();
                    if outside {
                        writeln!(self.head, "{} {own}{size};", is.name()).unwrap();
                        writeln!(out, "{own} = {text};").unwrap()
                    } else {
                        writeln!(out, "{} {own}{size} = {text};", is.name()).unwrap()
                    }
                    self.put(&name, Var { name: own, is, list, whole })
                }
            }
            if self.is(",") {
                continue;
            }
            return self.need(";");
        }
    }
    /// What a new one begins with.
    fn start(&mut self, is: Type, list: Option<usize>) -> Read {
        if !matches!(self.peek(), Sign("{")) {
            let v = self.assignment()?;
            let whole = v.whole;
            if list.is_some() {
                return if v.list == list && v.is == is { Ok(v) } else { Err("a list expected".into()) };
            }
            return Ok(Done { whole: whole.filter(|_| is == Is(Int, One)), ..v.to(is)? });
        }
        let mut all = vec![];
        self.numbers(&mut all)?;
        let (base, shape) = is.parts()?;
        let one = Is(base, One);
        // Every number on its own, however they were grouped.
        let mut single = vec![];
        for v in all {
            match v.is.parts()?.1 {
                One => single.push(v.to(one)?.text),
                Row(n) => {
                    for c in "xyzw"[..n as usize].chars() {
                        single.push(format!("{}({}.{c})", one.name(), v.text))
                    }
                }
                Mat(..) => return Err("a matrix in a list".into()),
            }
        }
        if single.len() != shape.count() * list.unwrap_or(1) {
            return Err(format!("{} numbers for {is:?}", single.len()));
        }
        let made: Vec<String> =
            single.chunks(shape.count()).map(|c| format!("{}({})", is.name(), c.join(", "))).collect();
        Ok(match list {
            Some(_) => Done { list, ..Done::new(list_of(is, &made), is) },
            None => Done::new(made.into_iter().next().unwrap(), is),
        })
    }
    fn numbers(&mut self, all: &mut Vec<Done>) -> Read<()> {
        self.need("{")?;
        while !self.is("}") {
            if matches!(self.peek(), Sign("{")) {
                self.deeper(|w| w.numbers(all))?
            } else {
                all.push(self.assignment()?)
            }
            if !self.is(",") {
                self.need("}")?;
                break;
            }
        }
        Ok(())
    }
    /// The body of a loop or an if: always with its own brackets.
    fn block(&mut self, out: &mut String) -> Read<()> {
        *out += "{\n";
        self.scopes.push(HashMap::new());
        if self.is("{") {
            while !self.is("}") {
                if matches!(self.peek(), End) {
                    return Err("no end".into());
                }
                self.statement(out)?
            }
        } else {
            self.statement(out)?
        }
        self.scopes.pop();
        *out += "}\n";
        Ok(())
    }
    fn test(&mut self) -> Read<String> {
        Ok(self.expression()?.to(Is(Bool, One))?.text)
    }
    fn statement(&mut self, out: &mut String) -> Read<()> {
        if out.len() > LONGEST {
            return Err("too long".into());
        }
        self.deeper(|w| w.statement_in(out))
    }
    fn statement_in(&mut self, out: &mut String) -> Read<()> {
        // `[unroll]`
        while matches!((self.peek(), self.after(1)), (Sign("["), Name(_))) {
            while !self.is("]") {
                if self.next() == End {
                    return Err("no end".into());
                }
            }
        }
        if self.is(";") {
            return Ok(());
        }
        if matches!(self.peek(), Sign("{")) {
            return self.block(out);
        }
        if self.starts_declaration() {
            return self.declaration(out, false);
        }
        if self.word("if") {
            self.need("(")?;
            let test = self.test()?;
            self.need(")")?;
            write!(out, "if ({test}) ").unwrap();
            self.block(out)?;
            if self.word("else") {
                *out += "else ";
                self.block(out)?
            }
            return Ok(());
        }
        if self.word("for") {
            self.need("(")?;
            // In HLSL `i` is still there after the loop.
            if self.starts_declaration() {
                self.declaration(out, false)?
            } else if !self.is(";") {
                let v = self.expression()?;
                writeln!(out, "{};", v.text).unwrap();
                self.need(";")?
            }
            let test = if matches!(self.peek(), Sign(";")) { "true".into() } else { self.test()? };
            self.need(";")?;
            let step = if matches!(self.peek(), Sign(")")) { String::new() } else { self.expression()?.text };
            self.need(")")?;
            write!(out, "for (; {test}; {step}) ").unwrap();
            return self.block(out);
        }
        if self.word("while") {
            self.need("(")?;
            let test = self.test()?;
            self.need(")")?;
            write!(out, "while ({test}) ").unwrap();
            return self.block(out);
        }
        if self.word("do") {
            *out += "do ";
            self.block(out)?;
            if !self.word("while") {
                return Err("while expected".into());
            }
            self.need("(")?;
            let test = self.test()?;
            self.need(")")?;
            writeln!(out, "while ({test});").unwrap();
            return self.need(";");
        }
        if self.word("return") {
            let gives = self.gives.ok_or("return in the shader itself")?;
            if self.is(";") {
                *out += "return;\n";
                return Ok(());
            }
            let v = self.expression()?.to(gives)?;
            writeln!(out, "return {};", v.text).unwrap();
            return self.need(";");
        }
        for word in ["break", "continue", "discard"] {
            if self.word(word) {
                writeln!(out, "{word};").unwrap();
                return self.need(";");
            }
        }
        if matches!((self.peek(), self.after(1)), (Name(n), Sign("(")) if n == "clip") {
            self.at += 1;
            let mut args = self.args()?;
            let v = args.pop().filter(|_| args.is_empty()).ok_or("clip() with more")?;
            let (_, shape) = v.is.parts()?;
            let v = v.to(Is(Float, shape))?.text;
            let low = if shape == One { format!("{v} < 0.0") } else { format!("any(lessThan({v}, {}(0)))", Is(Float, shape).name()) };
            writeln!(out, "if ({low}) {{ discard; }}").unwrap();
            return self.need(";");
        }
        let v = self.expression()?;
        writeln!(out, "{};", v.text).unwrap();
        self.need(";")
    }

    // ---- expressions ----

    fn expression(&mut self) -> Read {
        let mut v = self.assignment()?;
        while self.is(",") {
            let next = self.assignment()?;
            v = Done::new(format!("({}, {})", v.text, next.text), next.is)
        }
        Ok(v)
    }
    fn assignment(&mut self) -> Read {
        self.deeper(|w| w.assignment_in())
    }
    fn assignment_in(&mut self) -> Read {
        let to = self.choice()?;
        let op = match self.peek() {
            Sign(s @ ("=" | "+=" | "-=" | "*=" | "/=" | "%=" | "|=" | "&=" | "^=" | "<<=" | ">>=")) => *s,
            _ => return Ok(to),
        };
        self.at += 1;
        let v = self.assignment()?;
        if op == "=" {
            if to.list.is_some() {
                let same = v.list == to.list && v.is == to.is;
                return if same { Ok(Done::new(format!("{} = {}", to.text, v.text), Void)) } else { Err("a list expected".into()) };
            }
            let v = v.to(to.is)?;
            return Ok(Done::new(format!("({} = {})", to.text, v.text), to.is));
        }
        let v = self.two(&op[..op.len() - 1], to.clone(), v)?.to(to.is)?;
        Ok(Done::new(format!("({} = {})", to.text, v.text), to.is))
    }
    fn choice(&mut self) -> Read {
        let test = self.chain(0)?;
        if !self.is("?") {
            return Ok(test);
        }
        let yes = self.assignment()?;
        self.need(":")?;
        let no = self.assignment()?;
        let ((a, s), (b, t)) = (yes.is.parts()?, no.is.parts()?);
        let (base, mut shape) = (if a > b { a } else { b }, s.with(t)?);
        let (_, tests) = test.is.parts()?;
        if tests == One {
            let is = Is(base, shape);
            let (test, yes, no) = (test.to(Is(Bool, One))?, yes.to(is)?, no.to(is)?);
            return Ok(Done::new(format!("({} ? {} : {})", test.text, yes.text, no.text), is));
        }
        // One choice for each number.
        shape = shape.with(tests)?;
        let is = Is(Float, shape);
        let (test, yes, no) = (test.to(Is(Bool, shape))?, yes.to(is)?, no.to(is)?);
        Ok(Done::new(format!("mix({}, {}, {})", no.text, yes.text, test.text), is))
    }
    fn chain(&mut self, level: u8) -> Read {
        let mut left = self.unary()?;
        loop {
            let (op, own) = match self.peek() {
                Sign(s @ "||") => (*s, 1),
                Sign(s @ "&&") => (*s, 2),
                Sign(s @ "|") => (*s, 3),
                Sign(s @ "^") => (*s, 4),
                Sign(s @ "&") => (*s, 5),
                Sign(s @ ("==" | "!=")) => (*s, 6),
                Sign(s @ ("<" | ">" | "<=" | ">=")) => (*s, 7),
                Sign(s @ ("<<" | ">>")) => (*s, 8),
                Sign(s @ ("+" | "-")) => (*s, 9),
                Sign(s @ ("*" | "/" | "%")) => (*s, 10),
                _ => return Ok(left),
            };
            if own <= level {
                return Ok(left);
            }
            self.at += 1;
            let right = self.deeper(|w| w.chain(own))?;
            left = self.two(op, left, right)?
        }
    }
    fn two(&mut self, op: &str, a: Done, b: Done) -> Read {
        let ((x, s), (y, t)) = (a.is.parts()?, b.is.parts()?);
        let shape = s.with(t)?;
        let most = if x > y { x } else { y };
        let whole = a.whole.zip(b.whole);
        let out = |text: String, is: Type| {
            if text.len() > LONGEST { Err("too long".to_string()) } else { Ok(Done::new(text, is)) }
        };
        match op {
            "||" | "&&" => {
                if shape == One {
                    let is = Is(Bool, One);
                    return out(format!("({} {op} {})", a.to(is)?.text, b.to(is)?.text), is);
                }
                let is = Is(Bool, shape);
                let f = Is(Float, shape).name();
                let sign = if op == "||" { "+" } else { "*" };
                out(format!("{}({f}({}) {sign} {f}({}))", is.name(), a.to(is)?.text, b.to(is)?.text), is)
            }
            "==" | "!=" | "<" | ">" | "<=" | ">=" => {
                let base = if most == Bool && !matches!(op, "==" | "!=") { Int } else { most };
                let is = Is(base, shape);
                let (a, b) = (a.to(is)?.text, b.to(is)?.text);
                let name = match op {
                    _ if shape == One => return out(format!("({a} {op} {b})"), Is(Bool, One)),
                    "==" => "equal",
                    "!=" => "notEqual",
                    "<" => "lessThan",
                    ">" => "greaterThan",
                    "<=" => "lessThanEqual",
                    _ => "greaterThanEqual",
                };
                match shape {
                    Row(_) => out(format!("{name}({a}, {b})"), Is(Bool, shape)),
                    _ => Err("matrices can't be compared".into()),
                }
            }
            "|" | "&" | "^" | "<<" | ">>" => {
                let is = Is(Int, shape);
                out(format!("({} {op} {})", a.to(is)?.text, b.to(is)?.text), is)
            }
            _ => {
                let base = if most == Bool { Int } else { most };
                let is = Is(base, shape);
                // A single number goes with a vector as it is.
                let fit = |v: Done, own: Shape| v.to(if own == One { Is(base, One) } else { is });
                if op == "%" && base == Float {
                    return out(format!("milk_mod({}, {})", a.to(is)?.text, b.to(is)?.text), is);
                }
                let each = op == "*" && matches!((s, t), (Mat(..), Mat(..)));
                let (a, b) = (fit(a, s)?, fit(b, t)?);
                if each {
                    return out(format!("matrixCompMult({}, {})", a.text, b.text), is);
                }
                let mut v = out(format!("({} {op} {})", a.text, b.text), is)?;
                v.whole = whole.and_then(|(a, b)| match op {
                    "+" => a.checked_add(b),
                    "-" => a.checked_sub(b),
                    "*" => a.checked_mul(b),
                    "/" => a.checked_div(b),
                    _ => a.checked_rem(b),
                });
                Ok(v)
            }
        }
    }
    fn unary(&mut self) -> Read {
        self.deeper(|w| w.unary_in())
    }
    fn unary_in(&mut self) -> Read {
        for sign in ["++", "--"] {
            if self.is(sign) {
                let v = self.unary()?;
                return Ok(Done::new(format!("({sign}{})", v.text), v.is));
            }
        }
        if self.is("+") {
            return self.unary();
        }
        if self.is("-") {
            let v = self.unary()?;
            let (base, shape) = v.is.parts()?;
            let whole = v.whole.and_then(i64::checked_neg);
            let v = v.to(Is(if base == Bool { Int } else { base }, shape))?;
            return Ok(Done { whole, ..Done::new(format!("(-{})", v.text), v.is) });
        }
        if self.is("!") {
            let v = self.unary()?;
            let is = Is(Bool, v.is.parts()?.1);
            let v = v.to(is)?.text;
            let one = is == Is(Bool, One);
            return Ok(Done::new(if one { format!("(!{v})") } else { format!("not({v})") }, is));
        }
        if self.is("~") {
            let v = self.unary()?;
            let is = Is(Int, v.is.parts()?.1);
            return Ok(Done::new(format!("(~{})", v.to(is)?.text), is));
        }
        // `(float3)x`
        if let (Sign("("), Name(n), Sign(")")) = (self.peek(), self.after(1), self.after(2)) {
            if let Some(is) = Type::named(n) {
                self.at += 3;
                return self.unary()?.turned(is, true);
            }
        }
        let v = self.atom()?;
        self.behind(v)
    }
    /// `.xyz`, `[2]` and `++` behind something.
    fn behind(&mut self, mut v: Done) -> Read {
        loop {
            if self.is(".") {
                let name = self.name()?;
                v = swizzle(v, &name)?
            } else if self.is("[") {
                let at = self.expression()?.to(Is(Int, One))?.text;
                self.need("]")?;
                let is = match (v.list, v.is.parts()?) {
                    (Some(_), _) => v.is,
                    (None, (base, Row(_))) => Is(base, One),
                    (None, (base, Mat(_, c))) => Is(base, Row(c)),
                    _ => return Err("[ ] behind a single number".into()),
                };
                v = Done::new(format!("{}[{at}]", v.text), is)
            } else if self.is("++") {
                v = Done::new(format!("({}++)", v.text), v.is)
            } else if self.is("--") {
                v = Done::new(format!("({}--)", v.text), v.is)
            } else {
                return Ok(v);
            }
            if v.text.len() > LONGEST {
                return Err("too long".into());
            }
        }
    }
    fn args(&mut self) -> Read<Vec<Done>> {
        self.need("(")?;
        let mut all = vec![];
        while !self.is(")") {
            if !all.is_empty() {
                self.need(",")?
            }
            all.push(self.assignment()?)
        }
        Ok(all)
    }
    fn atom(&mut self) -> Read {
        match self.next() {
            Num { text, whole: true } => {
                let whole = text.parse().ok();
                Ok(Done { whole, ..Done::new(text, Is(Int, One)) })
            }
            Num { text, .. } => Ok(Done::new(text, FLOAT)),
            Sign("(") => {
                let v = self.expression()?;
                self.need(")")?;
                Ok(Done { text: format!("({})", v.text), ..v })
            }
            Name(name) => {
                if matches!(self.peek(), Sign("(")) {
                    if let Some(is) = Type::named(&name) {
                        let args = self.args()?;
                        return make(is, args);
                    }
                    let args = self.args()?;
                    return if self.functions.contains_key(&name) { self.own_call(&name, args) } else { call(&name, args) };
                }
                self.variable(&name)
            }
            t => Err(format!("{t:?} here")),
        }
    }
    fn variable(&mut self, name: &str) -> Read {
        if let Some(v) = self.scopes.iter().rev().find_map(|s| s.get(name)) {
            return Ok(Done { text: v.name.clone(), is: v.is, list: v.list, whole: v.whole });
        }
        if name.starts_with("sampler_") {
            return self.sampler(name, false);
        }
        if let Some((_, n)) = TOLD.iter().find(|t| t.0 == name && t.0 != "_q") {
            let is = match n {
                0 => Is(Int, One),
                1 => FLOAT,
                n => vec(*n),
            };
            return Ok(Done::new(name, is));
        }
        let number = name.strip_prefix('q').and_then(|n| n.parse::<u8>().ok());
        if number.is_some_and(|n| (1..=32).contains(&n) && name == format!("q{n}")) {
            return Ok(Done::new(name, FLOAT));
        }
        if name.len() == 3 && name.starts_with("_q") && (b'a'..=b'h').contains(&name.as_bytes()[2]) {
            return Ok(Done::new(name, vec(4)));
        }
        match name {
            "true" | "false" => return Ok(Done::new(name, Is(Bool, One))),
            // (how far a change of presets is)
            "progress" => return Ok(Done::new("0.0", FLOAT)),
            n if n.starts_with("texsize_") => return Ok(Done::new(n, vec(4))),
            n if n.starts_with("rot_") => return self.turning(n),
            _ => Err(format!("{name} is not known")),
        }
    }
    /// `sampler_fw_main`: a picture, known by its name.
    fn sampler(&mut self, name: &str, solid: bool) -> Read {
        // (large and small letters are all the same here)
        let low = name.to_lowercase();
        let short = low.strip_prefix("sampler_").ok_or_else(|| format!("{name} is no picture"))?;
        let bare = match short.split_at_checked(3) {
            Some(("fw_" | "fc_" | "pw_" | "pc_" | "wf_" | "cf_" | "wp_" | "cp_", rest)) => rest,
            _ => short,
        };
        let solid = solid || bare.starts_with("noisevol");
        let is = if solid { Solid } else { Sampler };
        let short = match short.split_at_checked(3) {
            Some((way @ ("wf_" | "cf_" | "wp_" | "cp_"), rest)) => {
                format!("{}{}_{rest}", &way[1..2], &way[..1])
            }
            _ => short.to_owned(),
        };
        let own = format!("sampler_{short}");
        let there = if solid { SOLID.contains(&&*short) } else { SAMPLERS.contains(&&*short) };
        if !there && !self.declared.contains(&own) {
            if self.declared.len() >= 8 {
                return Err("too many pictures".into());
            }
            writeln!(self.head, "uniform {} {own};", is.name()).unwrap();
            self.declared.push(own.clone())
        }
        self.scopes[0].insert(name.to_owned(), Var { name: own.clone(), is, list: None, whole: None });
        Ok(Done::new(own, is))
    }
    /// MilkDrop's 24 ways to turn: `rot_s1` stands still, `rot_d1` to `rot_uf4` turn faster and
    /// faster, `rot_rand1` jumps with every picture.
    fn turning(&mut self, name: &str) -> Read {
        let unknown = || format!("{name} is not known");
        let (kind, n) = name[4..].split_at_checked(name.len().saturating_sub(5)).ok_or_else(unknown)?;
        let n: usize = n.parse().ok().filter(|n| (1..=4).contains(n)).ok_or_else(unknown)?;
        let speed = match kind {
            "s" | "rand" => 0.,
            "d" => 0.01,
            "f" => 0.05,
            "vf" => 0.25,
            "uf" => 1.,
            _ => return Err(unknown()),
        };
        let from = if kind == "rand" { "rand_frame" } else { "rand_preset" };
        // Four different ones out of the same four numbers.
        let salt = n as f32 * 1.37 + kind.len() as f32 * 0.71 + kind.as_bytes()[0] as f32 * 0.13;
        let is = Is(Float, Mat(4, 3));
        let own = format!("m_{name}");
        writeln!(self.head, "mat4x3 {own};").unwrap();
        writeln!(
            self.first,
            "{own} = milk_turn(fract({from} * {:.2} + {salt:.3}) + time * {speed:.3} * (vec4(0.5) + fract({from}.wzyx * {:.2})), fract({from}.yzwx * {:.2}) - 0.5);",
            7.13 + n as f32, 3.7 + n as f32, 5.3 + n as f32,
        )
        .unwrap();
        self.scopes[0].insert(name.to_owned(), Var { name: own.clone(), is, list: None, whole: None });
        Ok(Done::new(own, is))
    }
    fn own_call(&mut self, name: &str, args: Vec<Done>) -> Read {
        // Of those with the same name the one that fits best.
        let all = &self.functions[name];
        let off = |f: &&Function| -> usize {
            f.takes.iter().zip(&args).map(|(t, a)| if t.0 == a.is { 0 } else { 1 + (shape_of(t.0) != shape_of(a.is)) as usize * 10 }).sum()
        };
        let f = all.iter().filter(|f| f.takes.len() == args.len()).min_by_key(off);
        let f = f.ok_or_else(|| format!("{name}() with {}", args.len()))?;
        let mut text = vec![];
        for ((is, back), a) in f.takes.iter().zip(args) {
            if *back && a.is != *is {
                return Err(format!("{name}() gives back another type"));
            }
            text.push(a.to(*is)?.text)
        }
        Ok(Done::new(format!("{}({})", f.name, text.join(", ")), f.gives))
    }
}
fn shape_of(is: Type) -> Option<Shape> {
    is.parts().ok().map(|p| p.1)
}
fn list_of(is: Type, all: &[String]) -> String {
    format!("{}[{}]({})", is.name(), all.len(), all.join(", "))
}
fn swizzle(v: Done, name: &str) -> Read {
    let (base, shape) = v.is.parts()?;
    if v.list.is_some() {
        return Err("a list has no parts".into());
    }
    let wrong = || format!(".{name} of {shape:?}");
    if let Mat(rows, columns) = shape {
        // `._m01` counts from 0, `._12` from 1.
        let mut all = vec![];
        for one in name.split('_').skip(1) {
            let (one, from) = match one.strip_prefix('m') {
                Some(one) => (one, 0),
                None => (one, 1),
            };
            let [r, c] = one.as_bytes() else { return Err(wrong()) };
            let (r, c) = (r.wrapping_sub(b'0' + from), c.wrapping_sub(b'0' + from));
            if r >= rows || c >= columns {
                return Err(wrong());
            }
            all.push(format!("{}[{r}][{c}]", v.text))
        }
        return match all.len() {
            1 => Ok(Done::new(all.remove(0), Is(base, One))),
            n @ 2..=4 => {
                let is = Is(base, Row(n as u8));
                Ok(Done::new(format!("{}({})", is.name(), all.join(", ")), is))
            }
            _ => Err(wrong()),
        };
    }
    let mut out = String::new();
    for c in name.chars() {
        let at = "xyzw".find(c).or("rgba".find(c)).ok_or_else(wrong)?;
        if at >= shape.count() {
            return Err(wrong());
        }
        out.push(b"xyzw"[at] as char)
    }
    let is = match out.len() {
        1 => Is(base, One),
        n @ 2..=4 => Is(base, Row(n as u8)),
        _ => return Err(wrong()),
    };
    if shape == One {
        // GLSL has none for a single number.
        return if is == v.is { Ok(v) } else { v.to(is) };
    }
    Ok(Done::new(format!("{}.{out}", v.text), is))
}
/// `float3(a.xy, 1)`
fn make(is: Type, args: Vec<Done>) -> Read {
    let (_, shape) = is.parts()?;
    if args.is_empty() {
        return Err("a value without numbers".into());
    }
    if args.len() == 1 {
        return args.into_iter().next().unwrap().turned(is, true);
    }
    let (mut count, mut text) = (0, vec![]);
    for a in args {
        let own = a.is.parts()?.1;
        if a.list.is_some() || count >= shape.count() {
            return Err(format!("too many numbers for {is:?}"));
        }
        count += own.count();
        match own {
            Mat(r, _) => text.extend((0..r).map(|r| format!("{}[{r}]", a.text))),
            _ => text.push(a.text),
        }
    }
    if count < shape.count() {
        return Err(format!("too few numbers for {is:?}"));
    }
    Ok(Done::new(format!("{}({})", is.name(), text.join(", ")), is))
}
/// HLSL's own functions.
fn call(name: &str, args: Vec<Done>) -> Read {
    let n = args.len();
    let wrong = || format!("{name}() with {n}");
    if name.starts_with("tex2D") || name.starts_with("tex3D") {
        return look(name, args);
    }
    if name == "mul" {
        let [a, b] = <[Done; 2]>::try_from(args).map_err(|_| wrong())?;
        let ((_, s), (_, t)) = (a.is.parts()?, b.is.parts()?);
        // Everything lies on its side, so the order turns around.
        let (a, b, shape) = match (s, t) {
            (One, s) | (s, One) => (a, b, s),
            (Row(x), Row(y)) => {
                let is = vec(x.min(y));
                return Ok(Done::new(format!("dot({}, {})", a.to(is)?.text, b.to(is)?.text), FLOAT));
            }
            (Row(_), Mat(r, c)) => (a.to(vec(r))?, b, Row(c)),
            (Mat(r, c), Row(_)) => (a, b.to(vec(c))?, Row(r)),
            (Mat(r, m), Mat(k, c)) if m == k => (a, b, Mat(r, c)),
            _ => return Err(format!("mul() of {s:?} and {t:?}")),
        };
        let float = |v: Done| match v.is.parts() {
            Ok((_, s)) => v.to(Is(Float, s)),
            Err(e) => Err(e),
        };
        return Ok(Done::new(format!("({} * {})", float(b)?.text, float(a)?.text), Is(Float, shape)));
    }
    if name == "transpose" {
        let [a] = <[Done; 1]>::try_from(args).map_err(|_| wrong())?;
        let Is(base, Mat(r, c)) = a.is else { return Err(wrong()) };
        return Ok(Done::new(format!("transpose({})", a.text), Is(base, Mat(c, r))));
    }
    if name == "determinant" {
        let [a] = <[Done; 1]>::try_from(args).map_err(|_| wrong())?;
        return Ok(Done::new(format!("determinant({})", a.text), FLOAT));
    }
    if name == "sincos" {
        let [a, s, c] = <[Done; 3]>::try_from(args).map_err(|_| wrong())?;
        let v = a.to(s.is)?.text;
        let cos = Done::new(format!("cos({v})"), s.is).to(c.is)?.text;
        return Ok(Done::new(format!("({} = sin({v}), {} = {cos})", s.text, c.text), s.is));
    }
    if args.is_empty() {
        return Err(wrong());
    }
    // All the others take numbers of one type, which is worked out from all of them.
    let (mut base, mut shape) = (Bool, One);
    for (i, a) in args.iter().enumerate() {
        let (b, s) = a.is.parts()?;
        base = if b > base { b } else { base };
        // (the last one of refract() is always single)
        if !(name == "refract" && i == 2) {
            shape = shape.with(s)?
        }
    }
    if matches!(shape, Mat(..)) {
        return Err(format!("{name}() of a matrix"));
    }
    let whole = matches!(name, "abs" | "min" | "max" | "clamp" | "sign") && base != Float;
    let is = match name {
        "any" | "all" => Is(Bool, shape),
        "cross" => vec(3),
        _ => Is(if whole { Int } else { Float }, shape),
    };
    let mut v = vec![];
    for (i, a) in args.into_iter().enumerate() {
        v.push(a.to(if name == "refract" && i == 2 { FLOAT } else { is })?.text)
    }
    let all = v.join(", ");
    let t = is.name();
    // Direct3D 9 takes roots, powers and logarithms of the number without its sign.
    let (text, gives) = match (name, n) {
        ("abs" | "acos" | "asin" | "atan" | "ceil" | "cos" | "cosh" | "degrees" | "exp" | "exp2" | "floor"
        | "fwidth" | "normalize" | "radians" | "round" | "sign" | "sin" | "sinh" | "tan" | "tanh" | "trunc", 1)
        | ("max" | "min" | "step" | "reflect", 2)
        | ("clamp" | "smoothstep" | "refract" | "faceforward", 3)
        | ("cross", 2) => (format!("{name}({all})"), is),
        ("sqrt" | "log" | "log2", 1) => (format!("{name}(abs({all}))"), is),
        ("log10", 1) => (format!("(log(abs({all})) * 0.4342944819)"), is),
        ("rsqrt", 1) => (format!("inversesqrt(abs({all}))"), is),
        ("rcp", 1) => (format!("(1.0 / {all})"), is),
        ("frac", 1) => (format!("fract({all})"), is),
        ("ddx", 1) => (format!("dFdx({all})"), is),
        ("ddy", 1) => (format!("dFdy({all})"), is),
        ("saturate", 1) => (format!("clamp({all}, 0.0, 1.0)"), is),
        ("atan2", 2) => (format!("atan({all})"), is),
        ("fmod", 2) => (format!("milk_mod({all})"), is),
        ("pow", 2) => (format!("pow(abs({}), {})", v[0], v[1]), is),
        ("ldexp", 2) => (format!("({} * exp2({}))", v[0], v[1]), is),
        ("lerp", 3) => (format!("mix({all})"), is),
        ("mad", 3) => (format!("({} * {} + {})", v[0], v[1], v[2]), is),
        ("dot" | "distance", 2) | ("length", 1) => (format!("{name}({all})"), FLOAT),
        ("any" | "all", 1) if shape == One => (all, is),
        ("any" | "all", 1) => (format!("{name}({all})"), Is(Bool, One)),
        ("isnan" | "isinf", 1) => (format!("{name}({all})"), Is(Bool, shape)),
        ("isfinite", 1) => (format!("lessThan(abs({all}), {t}(3e38))"), Is(Bool, shape)),
        _ => return Err(format!("{name}() with {n} is not known")),
    };
    if text.len() > LONGEST { Err("too long".into()) } else { Ok(Done::new(text, gives)) }
}
/// Looks at a picture: tex2D and its brothers.
fn look(name: &str, args: Vec<Done>) -> Read {
    let mut args = args.into_iter();
    let (Some(from), Some(at)) = (args.next(), args.next()) else {
        return Err(format!("{name}() with too little"));
    };
    // (a cloud in three dimensions asked for with tex2D gives its first layer)
    let n = match from.is {
        Sampler => 2,
        Solid => 3,
        _ => return Err(format!("{name}() of something that is no picture")),
    };
    let rest: Vec<Done> = args.collect();
    let place = |v: Done| -> Read<String> {
        Ok(match v.is.parts()?.1 {
            Row(2) if n == 3 => format!("vec3({}, 0.0)", v.to(vec(2))?.text),
            _ => v.to(vec(n))?.text,
        })
    };
    let s = &from.text;
    let text = match (&name[5..], rest.len()) {
        ("", 0) => format!("texture({s}, {})", place(at)?),
        ("" | "grad", 2) => {
            let mut rest = rest.into_iter();
            let (x, y) = (rest.next().unwrap(), rest.next().unwrap());
            format!("textureGrad({s}, {}, {}, {})", place(at)?, x.to(vec(n))?.text, y.to(vec(n))?.text)
        }
        (how @ ("lod" | "bias" | "proj"), 0) => {
            let at = at.to(vec(4))?.text;
            let own = &"xyz"[..n as usize];
            match how {
                "lod" => format!("textureLod({s}, {at}.{own}, {at}.w)"),
                "bias" => format!("texture({s}, {at}.{own}, {at}.w)"),
                _ => format!("texture({s}, {at}.{own} / {at}.w)"),
            }
        }
        _ => return Err(format!("{name}() is not known")),
    };
    if text.len() > LONGEST { Err("too long".into()) } else { Ok(Done::new(text, vec(4))) }
}
