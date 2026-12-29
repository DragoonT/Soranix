//! The two shaders of a preset: one that bends the picture before ("warp") and one that shows the
//! result ("comp"). What stands around a preset's own text is after Butterchurn (MIT).
use super::gl::{self, Gl};
use glow::HasContext;
use regex::Regex;
use std::sync::OnceLock;

/// What a shader is told, with how many numbers (0: a whole one).
pub const TOLD: [(&str, u8); 49] = [
    ("time", 1), ("decay", 1), ("gammaAdj", 1), ("echo_zoom", 1), ("echo_alpha", 1),
    ("echo_orientation", 1), ("invert", 0), ("brighten", 0), ("darken", 0), ("solarize", 0),
    ("resolution", 2), ("aspect", 4), ("texsize", 4), ("texsize_noise_lq", 4), ("texsize_noise_mq", 4),
    ("texsize_noise_hq", 4), ("texsize_noise_lq_lite", 4), ("texsize_noisevol_lq", 4),
    ("texsize_noisevol_hq", 4), ("bass", 1), ("mid", 1), ("treb", 1), ("vol", 1), ("bass_att", 1),
    ("mid_att", 1), ("treb_att", 1), ("vol_att", 1), ("frame", 1), ("fps", 1), ("_q", 4),
    ("slow_roam_cos", 4), ("roam_cos", 4), ("slow_roam_sin", 4), ("roam_sin", 4), ("blur1_min", 1),
    ("blur1_max", 1), ("blur2_min", 1), ("blur2_max", 1), ("blur3_min", 1), ("blur3_max", 1),
    ("scale1", 1), ("scale2", 1), ("scale3", 1), ("bias1", 1), ("bias2", 1), ("bias3", 1),
    ("rand_frame", 4), ("rand_preset", 4), ("fShader", 1),
];
pub const SAMPLERS: [&str; 13] = [
    "main", "fw_main", "fc_main", "pw_main", "pc_main", "blur1", "blur2", "blur3", "noise_lq",
    "noise_lq_lite", "noise_mq", "noise_hq", "pw_noise_lq",
];
pub const SOLID: [&str; 2] = ["noisevol_lq", "noisevol_hq"];
/// How often the loops of a shader may go round for one dot. The graphics card would hang in an
/// endless one, and the whole computer with it.
const ROUNDS: u32 = 2000;

const WARP_CORNER: &str = "#version 150
in vec2 at; in vec4 color; in vec2 place;
out vec2 uv; out vec2 uv_orig; out vec4 vColor;
void main() { gl_Position = vec4(at, 0., 1.); uv_orig = at * 0.5 + 0.5; uv = place; vColor = color; }";
const COMP_CORNER: &str = "#version 150
in vec2 at; in vec4 color; in vec2 place;
out vec2 vUv; out vec4 vColor;
void main() { gl_Position = vec4(at, 0., 1.); vUv = at * 0.5 + 0.5; vColor = color; }";
/// What presets without shaders of their own get.
const PLAIN_WARP: &str = "shader_body { ret = texture(sampler_main, uv).rgb * decay; }";
const PLAIN_COMP: &str = "shader_body {
float orient_horiz = mod(echo_orientation, 2.0);
float orient_x = (orient_horiz != 0.0) ? -1.0 : 1.0;
float orient_y = (echo_orientation >= 2.0) ? -1.0 : 1.0;
vec2 uv_echo = ((uv - 0.5) * (1.0 / echo_zoom) * vec2(orient_x, orient_y)) + 0.5;
ret = mix(texture(sampler_main, uv).rgb, texture(sampler_main, uv_echo).rgb, echo_alpha);
ret *= gammaAdj;
if (fShader >= 1.0) { ret *= hue_shader; }
else if (fShader > 0.001) { ret *= (1.0 - fShader) + (fShader * hue_shader); }
if (brighten != 0) ret = sqrt(ret);
if (darken != 0) ret = ret * ret;
if (solarize != 0) ret = ret * (1.0 - ret) * 4.0;
if (invert != 0) ret = 1.0 - ret;
}";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Warp,
    Comp,
}
/// Text before the body, and the body itself. None: it was cut off.
fn parts(text: &str) -> Option<(&str, &str)> {
    let Some(at) = text.find("shader_body") else {
        return Some(("", text));
    };
    let (head, rest) = text.split_at(at);
    match (rest.find('{'), rest.rfind('}')) {
        (Some(from), Some(to)) if from < to => Some((head, &rest[from + 1..to])),
        _ => None,
    }
}
/// WebGL begins every name at zero; here one that was not set could be anything.
fn begun(text: &str) -> String {
    static FIND: OnceLock<Regex> = OnceLock::new();
    let find = FIND.get_or_init(|| {
        Regex::new(r"(?m)^([ \t]*)(float|int|bool|[bi]?vec[234]|mat[234](?:x[234])?)[ \t]+(\w+)[ \t]*;").unwrap()
    });
    find.replace_all(text, "${1}${2} ${3} = ${2}(0);").into_owned()
}
/// Drops GLSL comments so loop guards cannot be fooled by commented keywords or braces.
fn strip_comments(text: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(text.len()), text);
    while let Some(at) = rest.as_bytes().windows(2).position(|pair| matches!(pair, b"//" | b"/*")) {
        out.push_str(&rest[..at]);
        let line = rest[at..].starts_with("//");
        let body = &rest[at + 2..];
        rest = if line {
            body.find(['\n', '\r']).map_or("", |end| &body[end..])
        } else {
            body.find("*/").map_or("", |end| &body[end + 2..])
        };
        out.push(' ');
    }
    out.push_str(rest);
    out
}
/// Counts the rounds of all loops. None: a loop that isn't understood.
fn counted(text: &str) -> Option<String> {
    // Preprocessor macros or touching `milk_rounds` could hide or reset the loop guard.
    if text.contains('#') || text.contains("milk_rounds") {
        return None;
    }
    let b = text.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let (mut out, mut i) = (String::with_capacity(text.len() + 100), 0);
    // The brackets that are open, and whether they belong to a `do`.
    let mut open: Vec<bool> = vec![];
    let mut after_do = false;
    let guard = format!(" if (++milk_rounds > {ROUNDS}) break; ");
    while i < b.len() {
        let from = i;
        if !word(b[i]) {
            let c = b[i];
            i += text[i..].chars().next()?.len_utf8();
            out.push_str(&text[from..i]);
            match c {
                b'{' => open.push(false),
                b'}' => after_do = open.pop()?,
                c if !c.is_ascii_whitespace() => after_do = false,
                _ => {}
            }
            continue;
        }
        while i < b.len() && word(b[i]) {
            i += 1
        }
        let name = &text[from..i];
        out.push_str(name);
        let tail = std::mem::take(&mut after_do) && name == "while";
        if tail || !matches!(name, "for" | "while" | "do") {
            continue;
        }
        let begin = i;
        if name != "do" {
            let mut deep = 0;
            loop {
                match b.get(i)? {
                    b'(' => deep += 1,
                    b')' if deep == 0 => return None,
                    b')' => deep -= 1,
                    c if deep == 0 && !c.is_ascii_whitespace() => return None,
                    _ => {}
                }
                i += 1;
                if deep == 0 && b[i - 1] == b')' {
                    break;
                }
            }
        }
        while b.get(i)?.is_ascii_whitespace() {
            i += 1
        }
        if b[i] != b'{' {
            return None;
        }
        i += 1;
        out.push_str(&text[begin..i]);
        out.push_str(&guard);
        open.push(name == "do")
    }
    open.is_empty().then_some(out)
}
/// The whole text for the graphics card.
fn whole(kind: Kind, text: &str) -> Option<String> {
    let text = strip_comments(text)
        .replace("texture2D", "texture")
        .replace("texture3D", "texture");
    let (head, body) = parts(&text)?;
    let (head, body) = (counted(&begun(head))?, counted(&begun(body))?);
    let mut out = String::from("#version 150\nout vec4 fragColor;\nin vec4 vColor;\n");
    out += match kind {
        Kind::Warp => "in vec2 uv;\nin vec2 uv_orig;\n",
        Kind::Comp => "in vec2 vUv;\n",
    };
    for name in SAMPLERS {
        out += &format!("uniform sampler2D sampler_{name};\n")
    }
    for name in SOLID {
        out += &format!("uniform sampler3D sampler_{name};\n")
    }
    for (name, n) in TOLD {
        match (name, n) {
            ("_q", _) => out += "uniform vec4 _q[8];\n",
            (_, 0) => out += &format!("uniform int {name};\n"),
            (_, 1) => out += &format!("uniform float {name};\n"),
            (_, n) => out += &format!("uniform vec{n} {name};\n"),
        }
    }
    for q in 0..32 {
        out += &format!("#define q{} _q[{}].{}\n", q + 1, q / 4, ["x", "y", "z", "w"][q % 4])
    }
    for (i, name) in ["_qa", "_qb", "_qc", "_qd", "_qe", "_qf", "_qg", "_qh"].iter().enumerate() {
        out += &format!("#define {name} _q[{i}]\n")
    }
    // Pictures we don't have are clouds of our own.
    static SIZES: OnceLock<Regex> = OnceLock::new();
    let mut sizes: Vec<_> = SIZES
        .get_or_init(|| Regex::new(r"\btexsize_\w+").unwrap())
        .find_iter(&text)
        .map(|m| m.as_str())
        .filter(|m| TOLD.iter().all(|t| t.0 != *m))
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    for name in sizes {
        out += &format!("const vec4 {name} = vec4(256., 256., 1. / 256., 1. / 256.);\n")
    }
    out += "int milk_rounds = 0;\nconst float PI = 3.141592653589793;\n";
    if kind == Kind::Comp {
        out += "vec3 lum(vec3 v) { return vec3(dot(v, vec3(0.32, 0.49, 0.29))); }\n"
    }
    out += &head;
    out += "\nvoid main() {\nvec3 ret = vec3(0.);\n";
    out += match kind {
        Kind::Warp => "float rad = length(uv_orig - 0.5);\nfloat ang = atan(uv_orig.x - 0.5, uv_orig.y - 0.5);\n",
        Kind::Comp => {
            "vec2 uv = vec2(vUv.x, 1. - vUv.y);\nvec2 uv_orig = uv;\n\
             float rad = length(uv - 0.5);\nfloat ang = atan(uv.x - 0.5, uv.y - 0.5);\nvec3 hue_shader = vColor.rgb;\n"
        }
    };
    out += &body;
    out += match kind {
        Kind::Warp => "\nfragColor = vec4(ret, 1.) * vColor;\n}\n",
        Kind::Comp => "\nfragColor = vec4(ret, vColor.a);\n}\n",
    };
    Some(out)
}
/// How many of the three soft copies of the picture a shader looks at.
fn blurs(text: &str) -> u8 {
    (1..=3).rev().find(|n| text.contains(&format!("sampler_blur{n}"))).unwrap_or(0)
}

pub struct Shader {
    pub program: glow::Program,
    told: Vec<(usize, glow::UniformLocation)>,
    /// The pictures it looks at, without the "sampler_"; and whether they are cubes.
    pub samplers: Vec<(String, bool)>,
    pub blurs: u8,
}
impl Shader {
    pub fn new(gl: &Gl, kind: Kind, text: &str) -> Result<Self, String> {
        let plain = if kind == Kind::Warp { PLAIN_WARP } else { PLAIN_COMP };
        let text = if text.trim().is_empty() { plain } else { text };
        let whole = whole(kind, text).ok_or("a loop that can't be counted, or no end")?;
        let corner = if kind == Kind::Warp { WARP_CORNER } else { COMP_CORNER };
        let program = gl::program(gl, corner, &whole, &["at", "color", "place"])
            .map_err(|e| format!("{e}\n{}", if cfg!(test) { &whole } else { "" }))?;
        let (mut told, mut samplers) = (vec![], vec![]);
        unsafe {
            gl.use_program(Some(program));
            for i in 0..gl.get_active_uniforms(program) {
                let Some(one) = gl.get_active_uniform(program, i) else {
                    continue;
                };
                let name = one.name.trim_end_matches("[0]");
                let Some(at) = gl.get_uniform_location(program, name) else {
                    continue;
                };
                if let Some(name) = name.strip_prefix("sampler_") {
                    // (they keep their place, so this is said only once)
                    gl.uniform_1_i32(Some(&at), samplers.len() as i32);
                    samplers.push((name.to_owned(), one.utype == glow::SAMPLER_3D))
                } else if let Some(k) = TOLD.iter().position(|t| t.0 == name) {
                    told.push((k, at))
                }
            }
        }
        Ok(Self { program, told, samplers, blurs: blurs(text) })
    }
    /// Uses it and tells it what is new. `values` are in the order of `TOLD`.
    pub fn tell(&self, gl: &Gl, values: &[[f32; 4]; TOLD.len()], qs: &[f32; 32]) {
        unsafe {
            gl.use_program(Some(self.program));
            for (k, at) in &self.told {
                let [x, y, z, w] = values[*k];
                match TOLD[*k] {
                    ("_q", _) => gl.uniform_4_f32_slice(Some(at), qs),
                    (_, 0) => gl.uniform_1_i32(Some(at), x as i32),
                    (_, 1) => gl.uniform_1_f32(Some(at), x),
                    (_, 2) => gl.uniform_2_f32(Some(at), x, y),
                    _ => gl.uniform_4_f32(Some(at), x, y, z, w),
                }
            }
        }
    }
    pub fn free(&self, gl: &Gl) {
        unsafe { gl.delete_program(self.program) }
    }
}
#[test]
fn every_loop_is_counted() {
    let n = |s: &str| counted(&strip_comments(s)).map(|s| s.matches("milk_rounds").count());
    assert_eq!(n("for (int i = 0; i < f(3); i++) { while (true) { x; } }"), Some(2));
    assert_eq!(n("do { x; } while (a > (1)); while(b) {}"), Some(2));
    assert_eq!(n("do { { x; } y; } while (a); before = whiled;"), Some(1));
    assert_eq!(n("// do { }\nwhile (true) { x; }"), Some(1));
    assert_eq!(n("// comment\rwhile (true) { x; }"), Some(1));
    assert_eq!(n("while (/* ) */ true) /* c */ { x; }"), Some(1));
    for bad in [
        "while (true) x;",
        "while (true);",
        "for (;;",
        "do x; while (1);",
        "for",
        "}",
        "{",
        "while x {",
        "while ) (true) { x; }",
        "while (true) { milk_rounds = 0; }",
        "for (int i = 0; i < 10; milk_rounds = 0) { x; }",
        "#define W while\nW (true) { x; }",
    ] {
        assert_eq!(n(bad), None, "{bad}")
    }
}

#[test]
fn the_bundled_shaders_pass_the_loop_guard() {
    use super::list;
    let mut count = 0;
    for id in list::all(&[]).into_iter().filter(|id| list::is_own(id)) {
        let preset = list::read(&id).unwrap();
        for (kind, shader) in [(Kind::Warp, &preset.warp), (Kind::Comp, &preset.comp)] {
            if !shader.is_empty() {
                assert!(whole(kind, shader).is_some(), "{id}: {kind:?}");
                count += 1;
            }
        }
    }
    assert!(count > 0);
}
