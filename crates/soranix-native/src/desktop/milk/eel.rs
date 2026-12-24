//! Reads the programs in `.milk` files. They are written in MilkDrop's own small language, EEL:
//! `zoom = 1 + 0.1*sin(time); megabuf(3) = if(above(bass,1), q1, q2);`
use super::{
    code::{Ex, Op, Part},
    milk::also,
    names::Scope,
};

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(f64),
    Name(String),
    Sign(&'static str),
    End,
}
/// The longest come first.
const SIGNS: [&str; 32] = [
    "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "^=", "|=", "&=", "+", "-", "*",
    "/", "%", "^", "|", "&", "<", ">", "=", "!", "?", ":", ",", ";", "(", ")",
];
fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let b = text.as_bytes();
    let (mut i, mut out) = (0, vec![]);
    'next: while i < b.len() {
        let from = i;
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b[i..].starts_with(b"//") {
            i += b[i..].iter().position(|c| *c == b'\n').unwrap_or(b.len() - i);
            continue;
        }
        if b[i..].starts_with(b"/*") {
            let end = b[i + 2..].windows(2).position(|w| w == b"*/");
            i = end.map_or(b.len(), |n| i + n + 4);
            continue;
        }
        let word = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_';
        if b[i] == b'$' {
            i += 1;
            while b.get(i).is_some_and(word) {
                i += 1
            }
            let name = text[from + 1..i].to_lowercase();
            out.push(Token::Num(match &*name {
                "pi" => std::f64::consts::PI,
                "e" => std::f64::consts::E,
                "phi" => 1.618_033_988_749_895,
                _ => match name.strip_prefix('x').map(|n| u32::from_str_radix(n, 16)) {
                    Some(Ok(v)) => v as f64,
                    _ => return Err(format!("${name} is not known")),
                },
            }));
            continue;
        }
        if b[i].is_ascii_digit() || b[i] == b'.' {
            while b.get(i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                i += 1
            }
            // (like MilkDrop, which stops at a second point: "1.2.3" is 1.2)
            let own = &text[from..i];
            let end = own.match_indices('.').nth(1).map_or(own.len(), |m| m.0);
            out.push(Token::Num(if own == "." { 0. } else { own[..end].parse().unwrap_or(0.) }));
            continue;
        }
        if word(&b[i]) {
            while b.get(i).is_some_and(word) {
                i += 1
            }
            out.push(Token::Name(text[from..i].to_lowercase()));
            continue;
        }
        for sign in SIGNS {
            if b[i..].starts_with(sign.as_bytes()) {
                out.push(Token::Sign(sign));
                i += sign.len();
                continue 'next;
            }
        }
        return Err(format!("unknown sign at {i}"));
    }
    out.push(Token::End);
    Ok(out)
}
const NESTED: usize = 200;

pub fn read(text: &str, scope: &mut Scope) -> Result<Part, String> {
    let mut r = Reader { tokens: tokens(text)?, at: 0, scope, nested: 0 };
    let all = r.list()?;
    match r.peek() {
        Token::End => Ok(all),
        t => Err(format!("{t:?} here")),
    }
}
struct Reader<'a, 'b> {
    tokens: Vec<Token>,
    at: usize,
    scope: &'a mut Scope<'b>,
    nested: usize,
}
type Read = Result<Part, String>;
fn above(v: Part, than: f64) -> Read {
    Part::two(Op::Above, v, Part::num(than))
}
/// MilkDrop takes only what is nearly nothing for false.
fn truth(v: Part) -> Read {
    above(Part::one(Op::Abs, v)?, 0.00001)
}
fn not(v: Part) -> Read {
    Part::one(Op::Nought, v)
}
impl Reader<'_, '_> {
    fn peek(&self) -> &Token {
        &self.tokens[self.at]
    }
    fn next(&mut self) -> Token {
        let t = self.tokens[self.at].clone();
        self.at = (self.at + 1).min(self.tokens.len() - 1);
        t
    }
    fn is(&mut self, sign: &str) -> bool {
        let yes = matches!(self.peek(), Token::Sign(s) if *s == sign);
        self.at += yes as usize;
        yes
    }
    fn need(&mut self, sign: &str) -> Result<(), String> {
        if self.is(sign) { Ok(()) } else { Err(format!("{sign} expected, not {:?}", self.peek())) }
    }
    /// Parts with semicolons between them, up to a bracket, a comma or the end.
    fn list(&mut self) -> Read {
        let mut parts = vec![];
        loop {
            while self.is(";") {}
            if matches!(self.peek(), Token::End | Token::Sign(")" | ",")) {
                break;
            }
            parts.push(self.expression()?);
            if !matches!(self.peek(), Token::End | Token::Sign(")" | "," | ";")) {
                return Err(format!("{:?} here", self.peek()));
            }
        }
        if parts.is_empty() { Ok(Part::num(0.)) } else { Part::all(parts) }
    }
    fn expression(&mut self) -> Read {
        self.nested += 1;
        if self.nested > NESTED {
            return Err("too deep".into());
        }
        let out = self.expression_in();
        self.nested -= 1;
        out
    }
    fn expression_in(&mut self) -> Read {
        let left = self.unary()?;
        let op = match self.peek() {
            Token::Sign("=") => Some(None),
            Token::Sign("+=") => Some(Some(Op::Add)),
            Token::Sign("-=") => Some(Some(Op::Sub)),
            Token::Sign("*=") => Some(Some(Op::Mul)),
            Token::Sign("/=") => Some(Some(Op::Div)),
            Token::Sign("%=") => Some(Some(Op::Mod)),
            Token::Sign("^=") => Some(Some(Op::Pow)),
            Token::Sign("|=") => Some(Some(Op::BitOr)),
            Token::Sign("&=") => Some(Some(Op::BitAnd)),
            _ => None,
        };
        if let Some(op) = op {
            self.next();
            let v = self.expression()?;
            return set(left, op, v);
        }
        let test = self.chain(left, 0)?;
        if !self.is("?") {
            return Ok(test);
        }
        let yes = self.expression()?;
        let no = if self.is(":") { self.expression()? } else { Part::num(0.) };
        Part::of([truth(test)?, yes, no], |[t, y, n]| Ex::If(t.into(), y.into(), n.into()))
    }
    fn chain(&mut self, mut left: Part, level: u8) -> Read {
        loop {
            let (op, own) = match self.peek() {
                Token::Sign(s @ ("||" | "&&")) => (*s, 1),
                Token::Sign(s @ ("==" | "!=" | "<" | ">" | "<=" | ">=")) => (*s, 2),
                Token::Sign(s @ ("|" | "&")) => (*s, 3),
                Token::Sign(s @ ("+" | "-")) => (*s, 4),
                Token::Sign(s @ ("*" | "/" | "%")) => (*s, 5),
                Token::Sign(s @ "^") => (*s, 6),
                _ => return Ok(left),
            };
            if own <= level {
                return Ok(left);
            }
            self.next();
            let right = self.unary()?;
            let right = self.chain(right, own)?;
            let simple = match op {
                "<" => Op::Below,
                ">" => Op::Above,
                "<=" => Op::AtMost,
                ">=" => Op::AtLeast,
                "|" => Op::BitOr,
                "&" => Op::BitAnd,
                "+" => Op::Add,
                "-" => Op::Sub,
                "*" => Op::Mul,
                "/" => Op::Div,
                "%" => Op::Mod,
                "^" => Op::Pow,
                _ => Op::Equal,
            };
            left = match op {
                "||" => Part::of([truth(left)?, truth(right)?], |[a, b]| Ex::Or(a.into(), b.into()))?,
                "&&" => Part::of([truth(left)?, truth(right)?], |[a, b]| Ex::And(a.into(), b.into()))?,
                "!=" => not(Part::two(Op::Equal, left, right)?)?,
                _ => Part::two(simple, left, right)?,
            }
        }
    }
    fn unary(&mut self) -> Read {
        let mut signs = vec![];
        loop {
            if self.is("-") {
                signs.push(true)
            } else if self.is("!") {
                signs.push(false)
            } else if !self.is("+") {
                break;
            }
        }
        let mut v = self.atom()?;
        for minus in signs.into_iter().rev() {
            v = if minus { Part::one(Op::Neg, v)? } else { not(v)? }
        }
        Ok(v)
    }
    fn variable(&mut self, name: &str) -> Result<u32, String> {
        let other = if self.scope.has(name) { None } else { also(name).find(|n| self.scope.has(n)) };
        self.scope.name(other.unwrap_or(name))
    }
    fn atom(&mut self) -> Read {
        match self.next() {
            Token::Num(v) => Ok(Part::num(v)),
            Token::Sign("(") => {
                let v = self.list()?;
                self.need(")")?;
                Ok(v)
            }
            Token::Name(name) => {
                if !self.is("(") {
                    return Ok(Part::leaf(Ex::Var(self.variable(&name)?)));
                }
                let mut args = vec![self.list()?];
                while self.is(",") {
                    args.push(self.list()?)
                }
                self.need(")")?;
                call(&name, args)
            }
            t => Err(format!("{t:?} here")),
        }
    }
}
fn set(to: Part, op: Option<Op>, v: Part) -> Read {
    match (to.ex.clone(), op) {
        (Ex::Var(to), None) => Part::of([v], |[v]| Ex::Set(to, v.into())),
        (Ex::Var(to), Some(op)) => Part::of([v], |[v]| Ex::Change(op, to, v.into())),
        (Ex::Cell(shared, _), op) => Part::of([to, v], |[to, v]| {
            let Ex::Cell(_, at) = to else { unreachable!() };
            Ex::SetCell(shared, at, op, v.into())
        }),
        _ => Err("nothing that can be set".into()),
    }
}
fn call(name: &str, args: Vec<Part>) -> Read {
    let two = match name {
        "div" => Op::Div,
        "mod" => Op::Mod,
        "pow" => Op::Pow,
        "above" => Op::Above,
        "below" => Op::Below,
        "equal" => Op::Equal,
        "band" => Op::Both,
        "bor" => Op::Either,
        "sigmoid" => Op::Sigmoid,
        "min" => Op::Min,
        "max" => Op::Max,
        "atan2" => Op::Atan2,
        _ => Op::Copy,
    };
    let one = match name {
        "sqr" => Op::Sqr,
        "sqrt" => Op::Sqrt,
        "invsqrt" => Op::InvSqrt,
        "sign" => Op::Sign,
        "bnot" => Op::Nought,
        "rand" => Op::RandInt,
        "log10" => Op::Log10,
        "log" => Op::Ln,
        "sin" => Op::Sin,
        "cos" => Op::Cos,
        "tan" => Op::Tan,
        "asin" => Op::Asin,
        "acos" => Op::Acos,
        "atan" => Op::Atan,
        "exp" => Op::Exp,
        "abs" => Op::Abs,
        "floor" | "int" => Op::Floor,
        "ceil" => Op::Ceil,
        _ => Op::Copy,
    };
    let count = args.len();
    let mut args = args.into_iter();
    let (a, b, c) = (args.next(), args.next(), args.next());
    let wrong = || Err(format!("{name}() with {count}"));
    match (a, b, c) {
        _ if count > 3 => wrong(),
        (Some(a), None, None) if one != Op::Copy => Part::one(one, a),
        (Some(a), Some(b), None) if two != Op::Copy => Part::two(two, a, b),
        (Some(at), None, None) if matches!(name, "megabuf" | "gmegabuf" | "gmem") => {
            Part::of([at], |[at]| Ex::Cell(name != "megabuf", at.into()))
        }
        (Some(test), Some(yes), no) if name == "if" => {
            let no = no.unwrap_or(Part::num(0.));
            Part::of([truth(test)?, yes, no], |[t, y, n]| Ex::If(t.into(), y.into(), n.into()))
        }
        (Some(n), Some(body), None) if name == "loop" => {
            Part::of([n, body], |[n, b]| Ex::Times(n.into(), b.into()))
        }
        (Some(body), None, None) if name == "while" => {
            Part::of([Part::num(0.), truth(body)?], |[n, b]| Ex::Until(n.into(), b.into()))
        }
        (Some(to), Some(v), None) if name == "assign" => set(to, None, v),
        (Some(a), Some(b), None) if name == "exec2" => Part::all(vec![a, b]),
        (Some(a), Some(b), Some(c)) if name == "exec3" => Part::all(vec![a, b, c]),
        (Some(to), Some(from), Some(n)) if matches!(name, "memcpy" | "memset") => {
            let op = if name == "memcpy" { Op::CopyCells } else { Op::FillCells };
            Part::of([to, from, n], |parts| Ex::Cells(op, parts.into()))
        }
        // (there is nothing to give back)
        (Some(a), None, None) if name == "freembuf" => Ok(a),
        _ => wrong(),
    }
}
