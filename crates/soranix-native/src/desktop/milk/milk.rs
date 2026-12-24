//! Reads `.milk` files: lines like `zoom=1.01`, and programs and shaders in numbered lines.
use super::{
    hlsl,
    names::{Main, Shape, Wave},
    preset::{Piece, Preset, Tongue},
    shader::Kind,
};
use std::collections::{BTreeMap, HashMap};

/// No preset comes near this.
pub const LARGEST: usize = 1 << 20;

/// The files call many values by other names than the programs do.
const MAIN: [(&str, &str); 36] = [
    ("fdecay", "decay"), ("fgammaadj", "gammaadj"), ("fvideoechozoom", "echo_zoom"),
    ("fvideoechoalpha", "echo_alpha"), ("nvideoechoorientation", "echo_orient"),
    ("nwavemode", "wave_mode"), ("badditivewaves", "additivewave"), ("bwavedots", "wave_dots"),
    ("bwavethick", "wave_thick"), ("bmodwavealphabyvolume", "modwavealphabyvolume"),
    ("bmaximizewavecolor", "wave_brighten"), ("btexwrap", "wrap"), ("bdarkencenter", "darken_center"),
    ("bredbluestereo", "red_blue"), ("bbrighten", "brighten"), ("bdarken", "darken"),
    ("bsolarize", "solarize"), ("binvert", "invert"), ("fwavealpha", "wave_a"),
    ("fwavescale", "wave_scale"), ("fwavesmoothing", "wave_smoothing"), ("fwaveparam", "wave_mystery"),
    ("fmodwavealphastart", "modwavealphastart"), ("fmodwavealphaend", "modwavealphaend"),
    ("fwarpanimspeed", "warpanimspeed"), ("fwarpscale", "warpscale"), ("fzoomexponent", "zoomexp"),
    ("fshader", "fshader"), ("nmotionvectorsx", "mv_x"), ("nmotionvectorsy", "mv_y"),
    // (the programs' own names, see `also`)
    ("gamma", "gammaadj"), ("wave_usedots", "wave_dots"), ("wave_additive", "additivewave"),
    ("blur1_min", "b1n"), ("blur1_max", "b1x"), ("blur1_edge_darken", "b1ed"),
];
const MORE: [(&str, &str); 4] =
    [("blur2_min", "b2n"), ("blur2_max", "b2x"), ("blur3_min", "b3n"), ("blur3_max", "b3x")];
const PIECES: [(&str, &str); 8] = [
    ("thick", "thickoutline"), ("instances", "num_inst"), ("num_instances", "num_inst"),
    ("badditive", "additive"), ("busedots", "usedots"), ("bspectrum", "spectrum"),
    ("bdrawthick", "thick"), ("nsamples", "samples"),
];
/// What a name in a program may also be called here.
pub fn also(name: &str) -> impl Iterator<Item = &'static str> + '_ {
    MAIN.iter().chain(&MORE).chain(&PIECES).filter(move |n| n.0 == name).map(|n| n.1)
}

/// The text, in whatever letters it was written.
fn letters(bytes: &[u8]) -> String {
    let wide = |of: fn([u8; 2]) -> u16| {
        let all: Vec<u16> = bytes[2..].chunks_exact(2).map(|b| of([b[0], b[1]])).collect();
        String::from_utf16_lossy(&all)
    };
    match bytes {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        // Only words in remarks can have strange letters; which ones doesn't matter.
        _ => String::from_utf8(bytes.to_vec()).unwrap_or_else(|_| bytes.iter().map(|b| *b as char).collect()),
    }
}
/// "0.5abc" is 0.5, as in MilkDrop.
fn number(text: &str) -> f64 {
    let text = text.trim();
    let end = text.find(|c: char| !(c.is_ascii_digit() || "+-.eE".contains(c))).unwrap_or(text.len());
    let v = (0..=end).rev().find_map(|n| text[..n].parse::<f64>().ok()).unwrap_or(0.);
    if v.is_finite() { v } else { 0. }
}
struct File {
    values: HashMap<String, String>,
    /// "per_frame_" with its lines in the order of their numbers.
    lines: HashMap<String, BTreeMap<u32, String>>,
}
impl File {
    fn new(text: &str) -> Self {
        let (mut values, mut lines) = (HashMap::new(), HashMap::<String, BTreeMap<u32, String>>::new());
        for line in text.split(['\n', '\r']) {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().to_lowercase();
            let name = key.trim_end_matches(|c: char| c.is_ascii_digit());
            // (the first one counts, as in all files of this kind)
            if let Ok(n) = key[name.len()..].parse() {
                lines.entry(name.to_owned()).or_default().entry(n).or_insert_with(|| value.to_owned());
            }
            values.entry(key).or_insert_with(|| value.to_owned());
        }
        Self { values, lines }
    }
    fn code(&self, name: &str) -> String {
        let Some(lines) = self.lines.get(name) else {
            return String::new();
        };
        // (shaders have a ` before each line)
        let lines = lines.values().map(|l| l.trim_start().strip_prefix('`').unwrap_or(l));
        lines.collect::<Vec<_>>().join("\n").trim().to_owned()
    }
    /// The values of the picture or of one wave or shape.
    fn numbers(&self, front: &str, all: &[(&str, f64)], other: &[(&str, &str)]) -> Vec<f64> {
        let one = |name: &str| self.values.get(&format!("{front}{name}")).map(|v| number(v));
        let value = |(name, start): &(&str, f64)| {
            let called = other.iter().filter(|o| o.1 == *name).find_map(|o| one(o.0));
            called.or_else(|| one(name)).unwrap_or(*start)
        };
        all.iter().map(value).collect()
    }
}
/// The preset, and what of it could not be understood and is left out.
pub fn read(bytes: &[u8]) -> Result<(Preset, Vec<String>), String> {
    if bytes.len() > LARGEST {
        return Err("too large".into());
    }
    let file = File::new(&letters(bytes));
    let signs = ["fdecay", "fgammaadj", "nwavemode", "zoom", "per_frame_", "warp_", "comp_"];
    let known = |n: &str| file.values.contains_key(n) || file.lines.contains_key(n);
    if signs.into_iter().filter(|n| known(n)).count() < 2 {
        return Err("not a preset".into());
    }
    let mut values = file.numbers("", Main::ALL, &MAIN[..30]);
    // Those from before there was `mv_a` could only turn the little lines on and off.
    if !file.values.contains_key("mv_a") {
        let on = file.values.get("bmotionvectorson").is_some_and(|v| number(v) != 0.);
        values[Main::mv_a as usize] = on as u8 as f64
    }
    let pieces = |code: &str, name: &str, all: &[(&str, f64)], other: &[(&str, &str)]| -> Vec<Piece> {
        let one = |n: usize| Piece {
            values: file.numbers(&format!("{code}_{n}_"), all, other),
            init: file.code(&format!("{name}_{n}_init")),
            frame: file.code(&format!("{name}_{n}_per_frame")),
            point: file.code(&format!("{name}_{n}_per_point")),
        };
        (0..4).map(one).collect()
    };
    let mut left_out = vec![];
    let mut shader = |name: &str, kind: Kind| {
        let off = file.values.get(&format!("psversion_{name}")).is_some_and(|v| number(v) == 0.);
        let text = file.code(&format!("{name}_"));
        if off || text.is_empty() {
            return String::new();
        }
        hlsl::translate(kind, &text).unwrap_or_else(|e| {
            left_out.push(format!("its {name} shader: {e}"));
            String::new()
        })
    };
    let (warp, comp) = (shader("warp", Kind::Warp), shader("comp", Kind::Comp));
    let preset = Preset {
        tongue: Tongue::Eel,
        values,
        init: file.code("per_frame_init_"),
        frame: file.code("per_frame_"),
        pixel: file.code("per_pixel_"),
        waves: pieces("wavecode", "wave", Wave::ALL, &PIECES[3..]),
        shapes: pieces("shapecode", "shape", Shape::ALL, &PIECES[..3]),
        warp,
        comp,
    };
    Ok((preset, left_out))
}
