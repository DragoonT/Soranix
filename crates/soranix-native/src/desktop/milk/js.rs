//! Reads the programs of converted presets. They were MilkDrop's own language once and were
//! turned into JavaScript for Butterchurn; only the small part of JavaScript that this gave is
//! understood. Anything else makes the preset one that can't be read. Nothing runs JavaScript.
use super::{
    code::{Ex, Op, Part},
    names::Scope,
};

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(f64),
    Name(String),
    Text(String),
    Sign(&'static str),
    End,
}
/// The longest come first.
const SIGNS: [&str; 41] = [
    "===", "!==", "**=", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "++", "--",
    "+", "-", "*", "/", "%", "<", ">", "=", "!", "?", ":", ",", ";", ".", "(", ")", "[", "]", "{", "}",
    "&", "|", "^", "~", "@",
];
fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let b = text.as_bytes();
    let (mut i, mut out) = (0, vec![]);
    'next: while i < b.len() {
        let from = i;
        match b[i] {
            c if c.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            c if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) => {
                while b.get(i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                    i += 1
                }
                if matches!(b.get(i), Some(b'e' | b'E')) {
                    let sign = matches!(b.get(i + 1), Some(b'+' | b'-')) as usize;
                    if b.get(i + 1 + sign).is_some_and(u8::is_ascii_digit) {
                        i += 1 + sign;
                        while b.get(i).is_some_and(u8::is_ascii_digit) {
                            i += 1
                        }
                    }
                }
                let v = text[from..i].parse().map_err(|_| format!("number {}", &text[from..i]))?;
                out.push(Token::Num(v));
                continue;
            }
            c if c.is_ascii_alphabetic() || c == b'_' || c == b'$' => {
                while b.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$')) {
                    i += 1
                }
                out.push(Token::Name(text[from..i].to_owned()));
                continue;
            }
            c @ (b'"' | b'\'') => {
                let len = b[i + 1..].iter().position(|x| *x == c).ok_or("text without an end")?;
                out.push(Token::Text(text.get(i + 1..i + 1 + len).ok_or("text")?.to_owned()));
                i += len + 2;
                continue;
            }
            _ => {}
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
/// Brackets in brackets.
const NESTED: usize = 200;

pub fn read(text: &str, scope: &mut Scope) -> Result<Part, String> {
    let mut r = Reader { tokens: tokens(text)?, at: 0, scope, nested: 0 };
    let mut parts = vec![];
    while *r.peek() != Token::End {
        parts.push(r.statement()?)
    }
    Part::all(parts)
}
struct Reader<'a, 'b> {
    tokens: Vec<Token>,
    at: usize,
    scope: &'a mut Scope<'b>,
    nested: usize,
}
/// What can stand left of a `=`.
enum Place {
    Name(u32),
    Cell(bool, Part),
}
type Read = Result<Part, String>;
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
    fn word(&mut self, word: &str) -> bool {
        let yes = matches!(self.peek(), Token::Name(s) if s == word);
        self.at += yes as usize;
        yes
    }
    fn need(&mut self, sign: &str) -> Result<(), String> {
        if self.is(sign) { Ok(()) } else { Err(format!("{sign} expected, not {:?}", self.peek())) }
    }
    fn deeper<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T, String>) -> Result<T, String> {
        self.nested += 1;
        if self.nested > NESTED {
            return Err("too deep".into());
        }
        let out = f(self);
        self.nested -= 1;
        out
    }
    fn statement(&mut self) -> Read {
        self.deeper(Self::statement_in)
    }
    fn statement_in(&mut self) -> Read {
        let none = || Part::num(0.);
        if self.is(";") {
            return Ok(none());
        }
        if self.is("{") {
            let mut parts = vec![];
            while !self.is("}") {
                parts.push(self.statement()?)
            }
            return Part::all(parts);
        }
        if self.word("if") {
            self.need("(")?;
            let test = self.comma()?;
            self.need(")")?;
            let yes = self.statement()?;
            let no = if self.word("else") { self.statement()? } else { none() };
            return Part::of([test, yes, no], |[t, y, n]| Ex::If(t.into(), y.into(), n.into()));
        }
        if self.word("while") {
            self.need("(")?;
            let test = self.comma()?;
            self.need(")")?;
            let body = self.statement()?;
            return Part::of([test, body], |[t, b]| Ex::While(t.into(), b.into(), Ex::Num(0.).into()));
        }
        if self.word("do") {
            let body = self.statement()?;
            if !self.word("while") {
                return Err("do without while".into());
            }
            self.need("(")?;
            let test = self.comma()?;
            self.need(")")?;
            self.is(";");
            return Part::of([body, test], |[b, t]| Ex::Until(b.into(), t.into()));
        }
        if self.word("for") {
            self.need("(")?;
            let first = if self.is(";") { none() } else { self.plain()? };
            let test = if self.is(";") { Part::num(1.) } else { self.comma()? };
            self.need(";")?;
            let step = if matches!(self.peek(), Token::Sign(")")) { none() } else { self.comma()? };
            self.need(")")?;
            let body = self.statement()?;
            let round = Part::of([test, body, step], |[t, b, s]| Ex::While(t.into(), b.into(), s.into()))?;
            return Part::all(vec![first, round]);
        }
        self.plain()
    }
    /// A list of names or an expression, up to its semicolon.
    fn plain(&mut self) -> Read {
        let out = if self.word("var") || self.word("let") || self.word("const") {
            let mut parts = vec![];
            loop {
                let Token::Name(name) = self.next() else {
                    return Err("a name expected".into());
                };
                let to = self.scope.inner(&name)?;
                if self.is("=") {
                    let v = self.expression()?;
                    parts.push(Part::of([v], |[v]| Ex::Set(to, v.into()))?)
                }
                if !self.is(",") {
                    break;
                }
            }
            Part::all(parts)?
        } else {
            self.comma()?
        };
        // (the last one may end with the text or its block)
        if !self.is(";") && !matches!(self.peek(), Token::End | Token::Sign("}")) {
            return Err(format!("; expected, not {:?}", self.peek()));
        }
        Ok(out)
    }
    fn comma(&mut self) -> Read {
        let mut parts = vec![self.expression()?];
        while self.is(",") {
            parts.push(self.expression()?)
        }
        Part::all(parts)
    }
    fn expression(&mut self) -> Read {
        self.deeper(Self::expression_in)
    }
    fn expression_in(&mut self) -> Read {
        // Is it "place = ..."?
        let left = if let Some(place) = self.place()? {
            let op = match self.peek() {
                Token::Sign("=") => Some(None),
                Token::Sign("+=") => Some(Some(Op::Add)),
                Token::Sign("-=") => Some(Some(Op::Sub)),
                Token::Sign("*=") => Some(Some(Op::Mul)),
                Token::Sign("/=") => Some(Some(Op::Over)),
                Token::Sign("%=") => Some(Some(Op::Rest)),
                _ => None,
            };
            if let Some(op) = op {
                self.next();
                let v = self.expression()?;
                return match (place, op) {
                    (Place::Name(to), None) => Part::of([v], |[v]| Ex::Set(to, v.into())),
                    (Place::Name(to), Some(op)) => Part::of([v], |[v]| Ex::Change(op, to, v.into())),
                    (Place::Cell(shared, at), op) => {
                        Part::of([at, v], |[at, v]| Ex::SetCell(shared, at.into(), op, v.into()))
                    }
                };
            }
            self.value(place)?
        } else {
            self.unary()?
        };
        let test = self.chain(left, 0)?;
        if !self.is("?") {
            return Ok(test);
        }
        let yes = self.expression()?;
        self.need(":")?;
        let no = self.expression()?;
        Part::of([test, yes, no], |[t, y, n]| Ex::If(t.into(), y.into(), n.into()))
    }
    /// A name or a cell, if one stands here.
    fn place(&mut self) -> Result<Option<Place>, String> {
        let Token::Name(name) = self.peek().clone() else {
            return Ok(None);
        };
        if name == "true" || name == "false" {
            return Ok(None);
        }
        if name != "a" {
            // One of the converter's own helpers, or a function.
            if matches!(self.tokens[self.at + 1], Token::Sign("(" | ".")) || name == "Math" {
                return Ok(None);
            }
            self.next();
            return Ok(Some(Place::Name(self.scope.inner(&name)?)));
        }
        self.next();
        let field = if self.is(".") {
            match self.next() {
                Token::Name(name) => name,
                t => return Err(format!("a name expected, not {t:?}")),
            }
        } else {
            self.need("[")?;
            let Token::Text(name) = self.next() else {
                return Err("a name expected".into());
            };
            self.need("]")?;
            name
        };
        if matches!(&*field, "megabuf" | "gmegabuf") {
            self.need("[")?;
            let at = self.comma()?;
            self.need("]")?;
            return Ok(Some(Place::Cell(field == "gmegabuf", at)));
        }
        Ok(Some(Place::Name(self.scope.name(&field)?)))
    }
    /// What is in a place.
    fn value(&mut self, place: Place) -> Read {
        let at = match place {
            Place::Name(at) => at,
            Place::Cell(shared, at) => return Part::of([at], |[at]| Ex::Cell(shared, at.into())),
        };
        for (sign, op) in [("++", Op::Add), ("--", Op::Sub)] {
            if self.is(sign) {
                return Part::of([Part::num(1.)], |[v]| Ex::After(op, at, v.into()));
            }
        }
        Ok(Part::leaf(Ex::Var(at)))
    }
    /// Goes on behind `left` for as long as the signs bind closer than `level`.
    fn chain(&mut self, mut left: Part, level: u8) -> Read {
        loop {
            let (op, own) = match self.peek() {
                Token::Sign("||") => (None, 1),
                Token::Sign("&&") => (None, 2),
                Token::Sign("|") => (Some(Op::BitOr), 3),
                Token::Sign("&") => (Some(Op::BitAnd), 5),
                Token::Sign("==" | "===") => (Some(Op::Same), 6),
                Token::Sign("!=" | "!==") => (Some(Op::Other), 6),
                Token::Sign("<") => (Some(Op::Below), 7),
                Token::Sign(">") => (Some(Op::Above), 7),
                Token::Sign("<=") => (Some(Op::AtMost), 7),
                Token::Sign(">=") => (Some(Op::AtLeast), 7),
                Token::Sign("+") => (Some(Op::Add), 8),
                Token::Sign("-") => (Some(Op::Sub), 8),
                Token::Sign("*") => (Some(Op::Mul), 9),
                Token::Sign("/") => (Some(Op::Over), 9),
                Token::Sign("%") => (Some(Op::Rest), 9),
                _ => return Ok(left),
            };
            if own <= level {
                return Ok(left);
            }
            self.next();
            let right = self.unary()?;
            let right = self.chain(right, own)?;
            left = match op {
                Some(op) => Part::two(op, left, right)?,
                None if own == 1 => Part::of([left, right], |[a, b]| Ex::Or(a.into(), b.into()))?,
                None => Part::of([left, right], |[a, b]| Ex::And(a.into(), b.into()))?,
            }
        }
    }
    fn unary(&mut self) -> Read {
        if self.is("-") {
            let a = self.deeper(Self::unary)?;
            return Part::one(Op::Neg, a);
        }
        if self.is("+") {
            return self.deeper(Self::unary);
        }
        if self.is("!") {
            let a = self.deeper(Self::unary)?;
            return Part::one(Op::Not, a);
        }
        for (sign, op) in [("++", Op::Add), ("--", Op::Sub)] {
            if self.is(sign) {
                let Some(Place::Name(to)) = self.place()? else {
                    return Err("a name expected".into());
                };
                return Part::of([Part::num(1.)], |[v]| Ex::Change(op, to, v.into()));
            }
        }
        self.atom()
    }
    fn atom(&mut self) -> Read {
        if self.is("(") {
            let v = self.deeper(Self::comma)?;
            self.need(")")?;
            return Ok(v);
        }
        // Lists of names, which say something to Butterchurn only.
        if self.is("[") {
            while !self.is("]") {
                if self.next() == Token::End {
                    return Err("] expected".into());
                }
            }
            return Ok(Part::num(0.));
        }
        match self.peek().clone() {
            Token::Num(v) => {
                self.next();
                Ok(Part::num(v))
            }
            Token::Text(_) => {
                self.next();
                if self.is(".") {
                    if !(self.word("split") && self.is("(") && matches!(self.next(), Token::Text(_))) {
                        return Err("text".into());
                    }
                    self.need(")")?
                }
                Ok(Part::num(0.))
            }
            Token::Name(v) if v == "true" || v == "false" => {
                self.next();
                Ok(Part::num((v == "true") as u8 as f64))
            }
            Token::Name(_) => match self.place()? {
                Some(place) => self.value(place),
                None => self.call(),
            },
            t => Err(format!("{t:?} here")),
        }
    }
    fn call(&mut self) -> Read {
        let Token::Name(mut name) = self.next() else {
            return Err("a name expected".into());
        };
        if name == "Math" {
            self.need(".")?;
            let Token::Name(own) = self.next() else {
                return Err("a name expected".into());
            };
            name = match &*own {
                "PI" => return Ok(Part::num(std::f64::consts::PI)),
                "E" => return Ok(Part::num(std::f64::consts::E)),
                "sqrt" | "pow" | "sign" => own,
                "random" => "rand".into(),
                _ => format!("Math.{own}"),
            }
        }
        self.need("(")?;
        let mut args = vec![];
        if !self.is(")") {
            loop {
                args.push(self.expression()?);
                if !self.is(",") {
                    break;
                }
            }
            self.need(")")?
        }
        let two = match &*name {
            "div" => Op::Div,
            "mod" => Op::Mod,
            "pow" => Op::Pow,
            "above" => Op::Above,
            "below" => Op::Below,
            "equal" => Op::Equal,
            "band" => Op::Both,
            "bor" => Op::Either,
            "bitand" => Op::BitAnd,
            "bitor" => Op::BitOr,
            "sigmoid" => Op::Sigmoid,
            "Math.min" => Op::Min,
            "Math.max" => Op::Max,
            "Math.atan2" => Op::Atan2,
            _ => Op::Copy,
        };
        let one = match &*name {
            "sqr" => Op::Sqr,
            "sqrt" => Op::Sqrt,
            "sign" => Op::Sign,
            "bnot" => Op::Nought,
            "rand" => Op::Rand,
            "randint" => Op::RandInt,
            "log10" => Op::Log10,
            "Math.sin" => Op::Sin,
            "Math.cos" => Op::Cos,
            "Math.tan" => Op::Tan,
            "Math.asin" => Op::Asin,
            "Math.acos" => Op::Acos,
            "Math.atan" => Op::Atan,
            "Math.exp" => Op::Exp,
            "Math.log" => Op::Ln,
            "Math.abs" => Op::Abs,
            "Math.floor" => Op::Floor,
            "Math.ceil" => Op::Ceil,
            _ => Op::Copy,
        };
        let mut args = args.into_iter();
        let out = match (args.next(), args.next(), args.next()) {
            (Some(a), Some(b), None) if two != Op::Copy => Part::two(two, a, b),
            (Some(a), None, None) if one != Op::Copy => Part::one(one, a),
            (None, None, None) if name == "rand" => Part::one(Op::Rand, Part::num(1.)),
            (Some(test), Some(yes), Some(no)) if name == "ifcond" => {
                let test = Part::two(Op::Above, Part::one(Op::Abs, test)?, Part::num(0.00001))?;
                Part::of([test, yes, no], |[t, y, n]| Ex::If(t.into(), y.into(), n.into()))
            }
            _ => return Err(format!("{name}() is not known")),
        };
        if args.next().is_some() {
            return Err(format!("too much in {name}()"));
        }
        out
    }
}
