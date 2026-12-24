//! MilkDrop: pictures that dance to the music, from the presets people made for Winamp.
//!
//! A preset is read (`preset`, `js`, `eel`), its programs become short steps (`code`), these are
//! worked out for every picture (`run`), and the graphics card draws it (`draw`, `shader`).
#[cfg(windows)]
mod apart;
mod blend;
mod code;
mod draw;
mod eel;
mod gl;
mod hlsl;
mod js;
mod list;
mod milk;
mod more;
mod names;
mod noise;
mod preset;
mod run;
mod screen;
mod shader;
mod sound;
#[cfg(windows)]
mod straight;
#[cfg(test)]
mod tests;
mod wave;
mod window;
#[cfg(windows)]
pub(super) use apart::run as run_apart;
pub(super) use window::{Kept, Milk};
