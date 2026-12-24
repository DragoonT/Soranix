//! The names MilkDrop gives its values, and where they stand in the memory.
//!
//! Every part of a preset (the picture, each wave, each shape) has a stretch of the memory that
//! begins alike: what the music does, q1 to q32, t1 to t8. Then come the part's own values and
//! then the names that its programs made up.
use super::code::Memory;
use std::collections::HashMap;

/// reg00 to reg99 stand at the very beginning, for all parts together.
pub const REGS: usize = 100;
/// What the music and the window are like, for every part.
pub const NOW: [&str; 15] = [
    "frame", "time", "fps", "bass", "bass_att", "mid", "mid_att", "treb", "treb_att", "meshx",
    "meshy", "aspectx", "aspecty", "pixelsx", "pixelsy",
];
pub const QS: usize = NOW.len();
pub const TS: usize = QS + 32;
pub const OWN: usize = TS + 8;

macro_rules! values {
    ($(#[$about:meta])* $list:ident at $from:expr => $($name:ident $start:expr),* $(,)?) => {
        $(#[$about])*
        #[allow(non_camel_case_types, dead_code)]
        #[derive(Clone, Copy, Debug)]
        pub enum $list { $($name),* }
        impl $list {
            /// The names with what they are if a preset doesn't say.
            pub const ALL: &'static [(&'static str, f64)] = &[$((stringify!($name), $start)),*];
            /// Where it stands in its part.
            pub const fn at(self) -> usize {
                $from + self as usize
            }
        }
        impl std::ops::Index<$list> for [f64] {
            type Output = f64;
            fn index(&self, at: $list) -> &f64 {
                &self[at.at()]
            }
        }
        impl std::ops::IndexMut<$list> for [f64] {
            fn index_mut(&mut self, at: $list) -> &mut f64 {
                &mut self[at.at()]
            }
        }
    };
}
values!(
    /// The picture as a whole.
    Main at OWN =>
    decay 0.98, gammaadj 2., echo_zoom 2., echo_alpha 0., echo_orient 0., red_blue 0., brighten 0.,
    darken 0., wrap 1., darken_center 0., solarize 0., invert 0., fshader 0., b1n 0., b2n 0.,
    b3n 0., b1x 1., b2x 1., b3x 1., b1ed 0.25, wave_mode 0., additivewave 0., wave_dots 0.,
    wave_thick 0., wave_a 0.8, wave_scale 1., wave_smoothing 0.75, wave_mystery 0.,
    modwavealphabyvolume 0., modwavealphastart 0.75, modwavealphaend 0.95, wave_r 1., wave_g 1.,
    wave_b 1., wave_x 0.5, wave_y 0.5, wave_brighten 1., mv_x 12., mv_y 9., mv_dx 0., mv_dy 0.,
    mv_l 0.9, mv_r 1., mv_g 1., mv_b 1., mv_a 1., warpanimspeed 1., warpscale 1., zoomexp 1.,
    zoom 1., rot 0., cx 0.5, cy 0.5, dx 0., dy 0., warp 1., sx 1., sy 1., ob_size 0.01, ob_r 0.,
    ob_g 0., ob_b 0., ob_a 0., ib_size 0.01, ib_r 0.25, ib_g 0.25, ib_b 0.25, ib_a 0.,
);
values!(
    /// More of the picture's, for each point of the mesh.
    Point at OWN + Main::ALL.len() =>
    x 0., y 0., rad 0., ang 0.,
);
values!(
    Shape at OWN =>
    enabled 0., sides 4., additive 0., thickoutline 0., textured 0., num_inst 1., tex_zoom 1.,
    tex_ang 0., x 0.5, y 0.5, rad 0.1, ang 0., r 1., g 0., b 0., a 1., r2 0., g2 1., b2 0., a2 0.,
    border_r 1., border_g 1., border_b 1., border_a 0.1, instance 0.,
);
values!(
    Wave at OWN =>
    enabled 0., samples 512., sep 0., scaling 1., smoothing 0.5, r 1., g 1., b 1., a 1.,
    spectrum 0., usedots 0., thick 0., additive 0., sample 0., value1 0., value2 0., x 0., y 0.,
);

/// The names of one part while its programs are read.
pub struct Scope<'a> {
    pub memory: &'a mut Memory,
    pub start: usize,
    names: HashMap<String, u32>,
}
impl<'a> Scope<'a> {
    /// A new part with these values of its own, at the end of the memory.
    pub fn new(memory: &'a mut Memory, own: &[&[(&'static str, f64)]]) -> Result<Self, String> {
        while memory.slots.len() < REGS {
            memory.slot(0.)?;
        }
        let start = memory.slots.len();
        let mut names = HashMap::new();
        let mut add = |name: String| -> Result<(), String> {
            names.insert(name, memory.slot(0.)?);
            Ok(())
        };
        for name in NOW {
            add(name.into())?
        }
        for i in 1..=32 {
            add(format!("q{i}"))?
        }
        for i in 1..=8 {
            add(format!("t{i}"))?
        }
        for (name, _) in own.iter().copied().flatten() {
            add((*name).into())?
        }
        Ok(Self { memory, start, names })
    }
    pub fn has(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }
    pub fn name(&mut self, name: &str) -> Result<u32, String> {
        if let Some(at) = self.names.get(name) {
            return Ok(*at);
        }
        if let Some(n) = name.strip_prefix("reg").filter(|n| n.len() == 2) {
            if let Ok(n) = n.parse::<u32>() {
                return Ok(n);
            }
        }
        if name.len() > 100 {
            return Err("a name is too long".into());
        }
        let at = self.memory.slot(0.)?;
        self.names.insert(name.into(), at);
        Ok(at)
    }
    /// A helper that the converter made up. Nothing else can have such a name.
    pub fn inner(&mut self, name: &str) -> Result<u32, String> {
        self.name(&format!("~{name}"))
    }
}
