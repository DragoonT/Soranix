//! The small programs inside a MilkDrop preset: what they are made of once they were read
//! (`Ex`), and the plain list of steps they are turned into (`Program`).
//!
//! Presets come from strangers. A program can only reach the numbers in its own `Memory`: no
//! files, no network, nothing of Soranix. Its memory and its steps are counted, so that an
//! endless loop ends.
use std::collections::HashMap;

/// Numbers closer than this count as equal.
const NEAR: f64 = 0.00001;
/// What a loop may go round at most, as in MilkDrop.
const ROUNDS: f64 = 1_048_576.;
/// The numbers of one `megabuf`, and how they are split up.
const CELLS: usize = 1 << 20;
const PAGE: usize = 1 << 12;
/// All the pages of a preset together: 64 MB.
const PAGES: usize = 64 * 1024 * 1024 / 8 / PAGE;
/// Names and numbers in the programs of one preset.
const MOST_SLOTS: usize = 40_000;
/// Parts inside parts inside parts, as a tree.
const DEEPEST: usize = 500;
/// The programs of a preset are read and compiled on a thread with this much room, which is
/// plenty for the deepest tree.
pub const STACK: usize = 32 << 20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    // Two numbers in, one out
    Add,
    Sub,
    Mul,
    /// The plain division, as JavaScript does it.
    Over,
    /// 0 where the plain one has no answer.
    Div,
    Rest,
    Mod,
    Pow,
    Atan2,
    Min,
    Max,
    Above,
    Below,
    AtLeast,
    AtMost,
    /// Equal to the last digit, and nearly equal.
    Same,
    Other,
    Equal,
    Both,
    Either,
    BitAnd,
    BitOr,
    Sigmoid,
    // One number in
    Neg,
    Not,
    /// 1 for what is nearly nothing.
    Nought,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sqrt,
    Sqr,
    InvSqrt,
    Exp,
    Ln,
    Log10,
    Abs,
    Sign,
    Floor,
    Ceil,
    Rand,
    RandInt,
    Copy,
    // Memory: `a` is the place
    Read,
    ReadShared,
    /// `b` goes to place `a`.
    Write,
    WriteShared,
    /// `a`, `b` and the number after `b`: to, from, how many.
    CopyCells,
    FillCells,
    // Jumps to step `d`
    Jump,
    JumpIf,
    JumpUnless,
    /// Back to the beginning of a loop.
    Again,
}
use Op::*;
impl Op {
    fn two(self) -> bool {
        (self as u8) < Neg as u8
    }
    fn one(self) -> bool {
        !self.two() && (self as u8) <= Copy as u8
    }
}
fn yes(b: bool) -> f64 {
    b as u8 as f64
}
/// A whole number as JavaScript's bit operators see it.
fn bits(v: f64) -> i32 {
    if v.is_finite() { v.floor() as i64 as i32 } else { 0 }
}
/// What JavaScript takes for true.
fn truth(v: f64) -> bool {
    v != 0. && !v.is_nan()
}
#[inline(always)]
fn work(op: Op, a: f64, b: f64) -> f64 {
    match op {
        Add => a + b,
        Sub => a - b,
        Mul => a * b,
        Over => a / b,
        Div => {
            if b == 0. { 0. } else { a / b }
        }
        Rest => a % b,
        Mod => {
            let b = b.floor();
            if b == 0. { 0. } else { a.floor() % b }
        }
        Pow => {
            let v = a.powf(b);
            if v.is_finite() { v } else { 0. }
        }
        Atan2 => a.atan2(b),
        // (NaN goes on, as it does in JavaScript)
        Min => {
            if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
        }
        Max => {
            if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
        }
        Above => yes(a > b),
        Below => yes(a < b),
        AtLeast => yes(a >= b),
        AtMost => yes(a <= b),
        Same => yes(a == b),
        Other => yes(a != b),
        Equal => yes((a - b).abs() < NEAR),
        Both => yes(a.abs() > NEAR && b.abs() > NEAR),
        Either => yes(a.abs() > NEAR || b.abs() > NEAR),
        BitAnd => (bits(a) & bits(b)) as f64,
        BitOr => (bits(a) | bits(b)) as f64,
        Sigmoid => {
            let t = 1. + (-a * b).exp();
            if t.abs() > NEAR { 1. / t } else { 0. }
        }
        Neg => -a,
        Not => yes(!truth(a)),
        Nought => yes(a.abs() < NEAR),
        Sin => a.sin(),
        Cos => a.cos(),
        Tan => a.tan(),
        Asin => a.asin(),
        Acos => a.acos(),
        Atan => a.atan(),
        Sqrt => a.abs().sqrt(),
        Sqr => a * a,
        InvSqrt => {
            if a == 0. { 0. } else { 1. / a.abs().sqrt() }
        }
        Exp => a.exp(),
        Ln => a.ln(),
        Log10 => a.log10(),
        Abs => a.abs(),
        Sign => yes(a > 0.) - yes(a < 0.),
        Floor => a.floor(),
        Ceil => a.ceil(),
        _ => a,
    }
}

/// What a program says, however it was written.
#[derive(Clone, Debug)]
pub enum Ex {
    Num(f64),
    /// The number in a slot of the memory.
    Var(u32),
    Set(u32, Box<Ex>),
    /// `x += 1` and the like.
    Change(Op, u32, Box<Ex>),
    /// Changes a number, but answers with the old one: `x++`.
    After(Op, u32, Box<Ex>),
    /// (shared, place)
    Cell(bool, Box<Ex>),
    SetCell(bool, Box<Ex>, Option<Op>, Box<Ex>),
    One(Op, Box<Ex>),
    Two(Op, Box<Ex>, Box<Ex>),
    /// Copies or fills cells: (op, shared, to, from or value, how many)
    Cells(Op, Box<[Ex; 3]>),
    And(Box<Ex>, Box<Ex>),
    Or(Box<Ex>, Box<Ex>),
    If(Box<Ex>, Box<Ex>, Box<Ex>),
    All(Vec<Ex>),
    /// (the condition, what is done, what is done after each round)
    While(Box<Ex>, Box<Ex>, Box<Ex>),
    /// Done at least once.
    Until(Box<Ex>, Box<Ex>),
    /// (how often, what)
    Times(Box<Ex>, Box<Ex>),
}
/// A piece of a program while it is read, and how deep its tree is. The depth is watched from the
/// start: a tree that is too deep could not even be thrown away safely.
#[derive(Clone, Debug)]
pub struct Part {
    pub ex: Ex,
    deep: usize,
}
impl Part {
    pub fn leaf(ex: Ex) -> Part {
        Part { ex, deep: 1 }
    }
    pub fn num(v: f64) -> Part {
        Part::leaf(Ex::Num(v))
    }
    /// Puts parts together; `f` gets them in the same order.
    pub fn of<const N: usize>(parts: [Part; N], f: impl FnOnce([Ex; N]) -> Ex) -> Result<Part, String> {
        let deep = 1 + parts.iter().map(|p| p.deep).max().unwrap_or(0);
        if deep > DEEPEST {
            return Err("too deep".into());
        }
        Ok(Part { ex: f(parts.map(|p| p.ex)), deep })
    }
    pub fn all(mut parts: Vec<Part>) -> Result<Part, String> {
        if parts.len() == 1 {
            return Ok(parts.remove(0));
        }
        let deep = 1 + parts.iter().map(|p| p.deep).max().unwrap_or(0);
        if deep > DEEPEST {
            return Err("too deep".into());
        }
        Ok(Part { ex: Ex::All(parts.into_iter().map(|p| p.ex).collect()), deep })
    }
    /// (what is known already is worked out here)
    pub fn two(op: Op, a: Part, b: Part) -> Result<Part, String> {
        if let (Ex::Num(a), Ex::Num(b)) = (&a.ex, &b.ex) {
            return Ok(Part::num(work(op, *a, *b)));
        }
        Part::of([a, b], |[a, b]| Ex::Two(op, a.into(), b.into()))
    }
    pub fn one(op: Op, a: Part) -> Result<Part, String> {
        match a.ex {
            Ex::Num(v) if !matches!(op, Rand | RandInt) => Ok(Part::num(work(op, v, 0.))),
            _ => Part::of([a], |[a]| Ex::One(op, a.into())),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Step {
    op: Op,
    d: u32,
    a: u32,
    b: u32,
}
/// A program as a list of steps, each of which works on numbered slots of the memory.
#[derive(Default, Debug)]
pub struct Program {
    steps: Vec<Step>,
}
impl Program {
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

/// The cells of a `megabuf`. Most presets have none, so a page is made when it is written.
#[derive(Default)]
struct Cells(Vec<Option<Box<[f64]>>>);
impl Cells {
    /// (A little is added, as MilkDrop does: 2.99999 means 3.)
    fn place(at: f64) -> Option<usize> {
        let at = (at + NEAR).floor();
        (0. ..CELLS as f64).contains(&at).then_some(at as usize)
    }
    fn read(&self, at: usize) -> f64 {
        let page = self.0.get(at / PAGE).and_then(|p| p.as_ref());
        page.map_or(0., |p| p[at % PAGE])
    }
    fn write(&mut self, at: usize, v: f64, left: &mut usize) {
        let n = at / PAGE;
        if self.0.get(n).is_none_or(|p| p.is_none()) {
            // (nothing is there already, and there may be no more pages to give)
            if v == 0. || *left == 0 {
                return;
            }
            *left -= 1;
            if self.0.len() <= n {
                self.0.resize_with(n + 1, || None)
            }
            self.0[n] = Some(vec![0.; PAGE].into())
        }
        if let Some(Some(page)) = self.0.get_mut(n) {
            page[at % PAGE] = v
        }
    }
}

/// Everything a preset's programs can reach.
pub struct Memory {
    /// Names, numbers and what is in between, all in one row.
    pub slots: Vec<f64>,
    numbers: HashMap<u64, u32>,
    own: Vec<Cells>,
    shared: Cells,
    pages: usize,
    /// How many steps may still be done; it is filled up for every picture.
    pub steps: i64,
    dice: u64,
}
impl Memory {
    pub fn new(seed: u64) -> Self {
        Self {
            slots: vec![],
            numbers: HashMap::new(),
            own: vec![],
            shared: Cells::default(),
            pages: PAGES,
            steps: 0,
            dice: seed | 1,
        }
    }
    pub fn slot(&mut self, v: f64) -> Result<u32, String> {
        if self.slots.len() >= MOST_SLOTS {
            return Err("too many names".into());
        }
        self.slots.push(v);
        Ok(self.slots.len() as u32 - 1)
    }
    fn number(&mut self, v: f64) -> Result<u32, String> {
        if let Some(at) = self.numbers.get(&v.to_bits()) {
            return Ok(*at);
        }
        let at = self.slot(v)?;
        self.numbers.insert(v.to_bits(), at);
        Ok(at)
    }
    /// From 0 to 1.
    pub fn dice(&mut self) -> f64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        (self.dice.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Room for the `megabuf` number `n`.
    pub fn own_cells(&mut self, n: usize) {
        if self.own.len() <= n {
            self.own.resize_with(n + 1, Cells::default)
        }
    }
    /// How much the cells take, in bytes.
    #[cfg(test)]
    pub fn cells_size(&self) -> usize {
        (PAGES - self.pages) * PAGE * 8
    }
    /// Runs a program with the `megabuf` number `own`. False: it was stopped, as it took too long.
    pub fn run(&mut self, program: &Program, own: usize) -> bool {
        let steps = &program.steps[..];
        self.steps -= steps.len() as i64;
        if self.steps < 0 {
            return false;
        }
        let mut at = 0;
        while let Some(&Step { op, d, a, b }) = steps.get(at) {
            at += 1;
            let (x, y) = (self.slots[a as usize], self.slots[b as usize]);
            match op {
                Read | ReadShared => {
                    let from = if op == Read { &self.own[own] } else { &self.shared };
                    self.slots[d as usize] = Cells::place(x).map_or(0., |i| from.read(i))
                }
                Write | WriteShared => {
                    let to = if op == Write { &mut self.own[own] } else { &mut self.shared };
                    if let Some(i) = Cells::place(x) {
                        to.write(i, y, &mut self.pages)
                    }
                }
                CopyCells | FillCells => {
                    let n = self.slots[b as usize + 1];
                    self.many(op, own, x, y, n)
                }
                Rand | RandInt => {
                    let whole = x.floor();
                    let v = self.dice() * if whole >= 1. { whole } else { 1. };
                    self.slots[d as usize] = if op == Rand { v } else { v.floor() }
                }
                Jump => at = d as usize,
                JumpIf if truth(x) => at = d as usize,
                JumpUnless if !truth(x) => at = d as usize,
                JumpIf | JumpUnless => {}
                Again => {
                    self.steps -= (at - d as usize) as i64;
                    if self.steps < 0 {
                        return false;
                    }
                    at = d as usize
                }
                _ => self.slots[d as usize] = work(op, x, y),
            }
        }
        true
    }
    /// `memcpy` and `memset`.
    fn many(&mut self, op: Op, own: usize, to: f64, from: f64, n: f64) {
        let whole = |v: f64| if v.is_finite() { v.clamp(-1e9, 1e9).floor() as i64 } else { 0 };
        let (mut to, mut n) = (whole(to), whole(n));
        let mut start = if op == CopyCells { whole(from) } else { 0 };
        let cut = (-start).max(-to).max(0);
        (to, start, n) = (to + cut, start + cut, n - cut);
        let n = n.min(CELLS as i64 - to.max(start)).max(0) as usize;
        self.steps -= n as i64;
        if self.steps < 0 {
            return;
        }
        let cells = &mut self.own[own];
        let (to, start) = (to as usize, start as usize);
        let old: Vec<f64> = match op {
            CopyCells => (start..start + n).map(|i| cells.read(i)).collect(),
            _ => vec![from; n],
        };
        for (i, v) in old.into_iter().enumerate() {
            cells.write(to + i, v, &mut self.pages)
        }
    }
}

/// Turns what was read into steps.
pub fn compile(ex: &Ex, memory: &mut Memory) -> Result<Program, String> {
    let mut maker = Maker { steps: vec![], memory, spare: vec![] };
    maker.run(ex)?;
    Ok(Program { steps: maker.steps })
}
struct Maker<'a> {
    steps: Vec<Step>,
    memory: &'a mut Memory,
    /// Slots for numbers in between that are free again.
    spare: Vec<u32>,
}
/// Where the answer of a part is, and whether that slot is only borrowed.
#[derive(Clone, Copy)]
struct At(u32, bool);
type Made = Result<At, String>;
impl Maker<'_> {
    fn put(&mut self, op: Op, d: u32, a: u32, b: u32) -> usize {
        self.steps.push(Step { op, d, a, b });
        self.steps.len() - 1
    }
    fn land(&mut self, jump: usize) {
        self.steps[jump].d = self.steps.len() as u32
    }
    fn borrow(&mut self) -> Result<u32, String> {
        match self.spare.pop() {
            Some(at) => Ok(at),
            None => self.memory.slot(0.),
        }
    }
    fn free(&mut self, at: At) {
        if at.1 {
            self.spare.push(at.0)
        }
    }
    fn number(&mut self, v: f64) -> Made {
        Ok(At(self.memory.number(v)?, false))
    }
    /// Does it for its effects only.
    fn run(&mut self, ex: &Ex) -> Result<(), String> {
        let at = self.make(ex)?;
        self.free(at);
        Ok(())
    }
    /// The answer in a slot that nothing else changes until it was used: in `x+(x=1)` the first
    /// x is the old one.
    fn hold(&mut self, ex: &Ex, next: &[&Ex]) -> Made {
        let at = self.make(ex)?;
        if at.1 || matches!(ex, Ex::Num(_)) || !next.iter().any(|n| changes(n)) {
            return Ok(at);
        }
        let own = self.borrow()?;
        self.put(Copy, own, at.0, at.0);
        Ok(At(own, true))
    }
    fn make(&mut self, ex: &Ex) -> Made {
        match ex {
            Ex::Num(v) => self.number(*v),
            Ex::Var(at) => Ok(At(*at, false)),
            Ex::Set(to, v) => {
                self.into(*to, v)?;
                Ok(At(*to, false))
            }
            Ex::Change(op, to, v) | Ex::After(op, to, v) => {
                let old = matches!(ex, Ex::After(..)) || changes(v);
                let before = if old {
                    let own = self.borrow()?;
                    self.put(Copy, own, *to, *to);
                    At(own, true)
                } else {
                    At(*to, false)
                };
                let v = self.make(v)?;
                self.put(*op, *to, before.0, v.0);
                self.free(v);
                if matches!(ex, Ex::After(..)) {
                    return Ok(before);
                }
                self.free(before);
                Ok(At(*to, false))
            }
            Ex::Cell(shared, place) => {
                let place = self.make(place)?;
                self.free(place);
                let to = self.borrow()?;
                self.put(if *shared { ReadShared } else { Read }, to, place.0, place.0);
                Ok(At(to, true))
            }
            Ex::SetCell(shared, place, op, v) => {
                let (read, write) = if *shared { (ReadShared, WriteShared) } else { (Read, Write) };
                let place = self.hold(place, &[v])?;
                let mut value = self.make(v)?;
                if let Some(op) = op {
                    let to = self.borrow()?;
                    self.put(read, to, place.0, place.0);
                    self.put(*op, to, to, value.0);
                    self.free(value);
                    value = At(to, true)
                }
                self.put(write, 0, place.0, value.0);
                self.free(place);
                Ok(value)
            }
            Ex::One(op, a) => {
                debug_assert!(op.one());
                let a = self.make(a)?;
                self.free(a);
                let to = self.borrow()?;
                self.put(*op, to, a.0, a.0);
                Ok(At(to, true))
            }
            Ex::Two(op, x, y) => {
                debug_assert!(op.two());
                let a = self.hold(x, &[y])?;
                let b = self.make(y)?;
                self.free(a);
                self.free(b);
                let to = self.borrow()?;
                self.put(*op, to, a.0, b.0);
                Ok(At(to, true))
            }
            Ex::Cells(op, parts) => {
                let [to, from, n] = &**parts;
                let to = self.hold(to, &[from, n])?;
                let from = self.hold(from, &[n])?;
                let n = self.make(n)?;
                // (the last two have to be next to each other)
                let pair = self.memory.slot(0.)?;
                let last = self.memory.slot(0.)?;
                self.put(Copy, pair, from.0, from.0);
                self.put(Copy, last, n.0, n.0);
                self.put(*op, 0, to.0, pair);
                self.free(from);
                self.free(n);
                Ok(to)
            }
            Ex::And(x, y) | Ex::Or(x, y) => {
                let to = self.borrow()?;
                self.into(to, x)?;
                let op = if matches!(ex, Ex::And(..)) { JumpUnless } else { JumpIf };
                let skip = self.put(op, 0, to, to);
                self.into(to, y)?;
                self.land(skip);
                Ok(At(to, true))
            }
            Ex::If(test, x, y) => {
                let to = self.borrow()?;
                self.choose(to, test, x, y)?;
                Ok(At(to, true))
            }
            Ex::All(parts) => {
                let mut last = self.number(0.)?;
                for part in parts {
                    self.free(last);
                    last = self.make(part)?
                }
                Ok(last)
            }
            Ex::While(test, body, step) => {
                let rounds = self.rounds(ROUNDS)?;
                let start = self.steps.len();
                let t = self.make(test)?;
                let out = self.put(JumpUnless, 0, t.0, t.0);
                self.free(t);
                self.run(body)?;
                self.run(step)?;
                self.again(start, rounds)?;
                self.land(out);
                self.number(0.)
            }
            Ex::Until(body, test) => {
                let rounds = self.rounds(ROUNDS)?;
                let start = self.steps.len();
                self.run(body)?;
                let t = self.make(test)?;
                let out = self.put(JumpUnless, 0, t.0, t.0);
                self.free(t);
                self.again(start, rounds)?;
                self.land(out);
                self.number(0.)
            }
            Ex::Times(n, body) => {
                let n = self.make(n)?;
                let left = self.rounds(0.)?;
                self.put(Floor, left.0, n.0, n.0);
                self.free(n);
                let most = self.number(ROUNDS)?;
                self.put(Min, left.0, left.0, most.0);
                let nought = self.number(0.)?;
                let t = self.borrow()?;
                self.put(Above, t, left.0, nought.0);
                let out = self.put(JumpUnless, 0, t, t);
                self.free(At(t, true));
                let start = self.steps.len();
                self.run(body)?;
                self.again(start, left)?;
                self.land(out);
                self.number(0.)
            }
        }
    }
    /// A counter for a loop. (Its slot is never lent again: the loop's inside may need others.)
    fn rounds(&mut self, n: f64) -> Made {
        let n = self.number(n)?;
        let left = self.memory.slot(0.)?;
        self.put(Copy, left, n.0, n.0);
        Ok(At(left, false))
    }
    fn again(&mut self, start: usize, left: At) -> Result<(), String> {
        let (one, nought) = (self.number(1.)?, self.number(0.)?);
        self.put(Sub, left.0, left.0, one.0);
        let t = self.borrow()?;
        self.put(Above, t, left.0, nought.0);
        let out = self.put(JumpUnless, 0, t, t);
        self.free(At(t, true));
        self.put(Again, start as u32, 0, 0);
        self.land(out);
        Ok(())
    }
    fn choose(&mut self, to: u32, test: &Ex, x: &Ex, y: &Ex) -> Result<(), String> {
        let t = self.make(test)?;
        let no = self.put(JumpUnless, 0, t.0, t.0);
        self.free(t);
        self.into(to, x)?;
        let end = self.put(Jump, 0, 0, 0);
        self.land(no);
        self.into(to, y)?;
        self.land(end);
        Ok(())
    }
    /// Puts the answer in this slot, if possible without a detour.
    fn into(&mut self, to: u32, ex: &Ex) -> Result<(), String> {
        let from = self.steps.len();
        let at = self.make(ex)?;
        self.free(at);
        if at.0 == to {
            return Ok(());
        }
        // (a jump may lead to behind the last step: then it has to stay as it is)
        let plain = matches!(ex, Ex::One(..) | Ex::Two(..) | Ex::Cell(..)) && self.steps.len() > from;
        match self.steps.last_mut() {
            Some(last) if at.1 && plain && last.d == at.0 => last.d = to,
            _ => {
                self.put(Copy, to, at.0, at.0);
            }
        }
        Ok(())
    }
}
/// Whether it can change a name.
fn changes(ex: &Ex) -> bool {
    match ex {
        Ex::Num(_) | Ex::Var(_) => false,
        Ex::Cell(_, a) | Ex::One(_, a) => changes(a),
        Ex::Two(_, a, b) | Ex::And(a, b) | Ex::Or(a, b) => changes(a) || changes(b),
        Ex::If(a, b, c) => changes(a) || changes(b) || changes(c),
        _ => true,
    }
}
