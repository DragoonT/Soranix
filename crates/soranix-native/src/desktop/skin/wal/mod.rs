//! Modern Winamp skins (.wal), as Soranix on Electron reads them (wal.js). Nothing in such a skin
//! has a fixed place: skin.xml says which windows there are, what lies where and which pictures it
//! is made of, and small scripts (.maki) say what happens on a click.
//!
//! The scripts come from strangers, so they are boxed in: `maki` steps through their instructions
//! one by one and knows only the calls in `api`: no files, no network, no other programs. Each run
//! has a number of steps, there are only so many timers, and a script may only press play, stop,
//! volume... while you are clicking on the skin yourself.
mod api;
pub mod classic;
pub mod draw;
#[cfg(test)]
pub mod export;
pub mod live;
pub mod maki;
pub mod model;
#[cfg(test)]
mod tests;
pub mod xml;
pub use model::Wal;

/// What a skin may use.
pub mod most {
    pub const DEPTH: usize = 24;
    pub const THINGS: usize = 3000;
    pub const STEPS: usize = 150_000;
    pub const CALLS: usize = 200;
    pub const NEST: usize = 12;
    pub const TIMERS: usize = 40;
    pub const SIDE: i32 = 4096;
    pub const TEXT: usize = 4000;
    pub const INCLUDES: usize = 80;
}
use super::js;
/// A number in a skin's words; `or` when there is none.
pub fn num_or(v: Option<&str>, or: f64) -> f64 {
    match v.map(js::parse_float) {
        Some(n) if n.is_finite() => n.clamp(-32768., 32768.),
        _ => or,
    }
}
pub fn num(v: Option<&str>) -> f64 {
    num_or(v, 0.)
}
pub fn is(v: Option<&str>) -> bool {
    v.is_some_and(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"))
}
pub fn low(v: &str) -> String {
    v.trim().to_lowercase()
}
