//! Draws a preset. Each picture is made out of the one before: bent by the mesh and the warp
//! shader, with waves, shapes and borders on top. The comp shader then shows it in its own way.
//! The order of everything is Butterchurn's (MIT).
use super::{
    blend::{mix, Pattern},
    code,
    gl::{bytes, program, Canvas, Gl},
    names::{Main::*, QS, TS},
    noise::Noise,
    preset::Preset,
    run::{Form, Line, Now, Running, Size, ACROSS, DOWN},
    shader::{Kind, Shader, TOLD},
    sound::Sound,
    wave,
};
use glow::HasContext;
use rand::{rngs::StdRng, Rng, SeedableRng};
use std::time::Duration;

/// Plain lines and faces: a colour for each corner, or a picture.
const FLAT_CORNER: &str = "#version 150
uniform vec2 shift; uniform float dot_size;
in vec2 at; in vec4 color; in vec2 place;
out vec4 vColor; out vec2 vUv;
void main() { gl_Position = vec4(at + shift, 0., 1.); gl_PointSize = dot_size; vColor = color; vUv = place; }";
const FLAT: &str = "#version 150
uniform sampler2D before; uniform float textured;
in vec4 vColor; in vec2 vUv;
out vec4 fragColor;
void main() { fragColor = textured != 0. ? texture(before, vUv) * vColor : vColor; }";
const WHOLE_CORNER: &str = "#version 150
in vec2 at; out vec2 uv;
void main() { gl_Position = vec4(at, 0., 1.); uv = at * 0.5 + 0.5; }";
const BLUR_ACROSS: &str = "#version 150
uniform sampler2D before; uniform vec2 dot_; uniform vec2 scale;
in vec2 uv; out vec4 fragColor;
vec3 two(float d) {
  return texture(before, uv + vec2(d * dot_.x, 0.)).rgb + texture(before, uv - vec2(d * dot_.x, 0.)).rgb;
}
void main() {
  vec4 w = vec4(7.8, 6.4, 3.1, 1.0);
  vec4 d = vec4(0., 2., 4., 6.) + 2. * vec4(3.8, 2.9, 1.2, 0.3) / w;
  vec3 v = two(d.x) * w.x + two(d.y) * w.y + two(d.z) * w.z + two(d.w) * w.w;
  fragColor = vec4(v * 0.5 / 18.3 * scale.x + scale.y, 1.);
}";
const BLUR_DOWN: &str = "#version 150
uniform sampler2D before; uniform vec2 dot_; uniform float edge;
in vec2 uv; out vec4 fragColor;
vec3 two(float d) {
  return texture(before, uv + vec2(0., d * dot_.y)).rgb + texture(before, uv - vec2(0., d * dot_.y)).rgb;
}
void main() {
  vec3 v = two(12.8 / 14.2) * 14.2 + two(2. + 2. / 4.1) * 4.1;
  float t = sqrt(min(min(uv.x, uv.y), 1. - max(uv.x, uv.y)));
  t = 1. - edge + edge * clamp(t * 5., 0., 1.);
  fragColor = vec4(v / 36.6 * t, 1.);
}";
const COPY: &str = "#version 150
uniform sampler2D before; in vec2 uv; out vec4 fragColor;
void main() { fragColor = vec4(texture(before, uv).rgb, 1.); }";
/// Letters over the picture: they come from cairo, from the top down and mixed with their share.
const OVER: &str = "#version 150
uniform sampler2D before; in vec2 uv; out vec4 fragColor;
void main() { fragColor = texture(before, vec2(uv.x, 1. - uv.y)); }";
/// The mesh that shows the result.
const COMP: (usize, usize) = (32, 24);

/// Goes over the whole picture.
struct Pass {
    program: glow::Program,
    names: Vec<Option<glow::UniformLocation>>,
}
impl Pass {
    fn new(gl: &Gl, corner: &str, text: &str, names: &[&str]) -> Result<Self, String> {
        let program = program(gl, corner, text, &["at", "color", "place"])?;
        let names = names.iter().map(|n| unsafe { gl.get_uniform_location(program, n) }).collect();
        Ok(Self { program, names })
    }
}
/// A preset that is ready to be shown but has nothing of the graphics card yet. It can be made on
/// another thread.
pub struct Ready {
    pub run: Running,
    pub warp: String,
    pub comp: String,
}
impl Ready {
    pub fn new(p: Preset, now: Now, seed: u64) -> Result<Self, String> {
        let deep = std::thread::Builder::new().stack_size(code::STACK);
        let made = deep.spawn(move || {
            let run = Running::new(&p, &now, seed)?;
            Ok(Self { run, warp: p.warp, comp: p.comp })
        });
        made.map_err(|e| e.to_string())?.join().map_err(|_| "it can't be read".to_string())?
    }
}
struct Shown {
    run: Running,
    warp: Shader,
    comp: Shader,
}
impl Shown {
    fn free(&self, gl: &Gl) {
        self.warp.free(gl);
        self.comp.free(gl)
    }
    fn blurs(&self) -> u8 {
        self.warp.blurs.max(self.comp.blurs)
    }
}
struct Change {
    from: Shown,
    began: f64,
    long: f64,
    pattern: Pattern,
}
/// The range that the soft copies cover: (from, to) for each.
type Ranges = [(f64, f64); 3];
fn ranges(v: &[f64]) -> Ranges {
    let mut out = [(v[b1n], v[b1x]), (v[b2n], v[b2x]), (v[b3n], v[b3x])];
    for i in 0..3 {
        if i > 0 {
            let before = out[i - 1];
            out[i] = (out[i].0.max(before.0), out[i].1.min(before.1))
        }
        let (from, to) = out[i];
        if to - from < 0.1 || (to - from).is_nan() {
            let middle = if (from + to).is_finite() { (from + to) / 2. } else { 0.5 };
            out[i] = (middle - 0.05, middle + 0.05)
        }
    }
    out
}

pub struct Stage {
    gl: Gl,
    size: Size,
    /// The picture before and the one that is made.
    before: Canvas,
    made: Canvas,
    /// What was shown last.
    result: Canvas,
    /// For each soft copy: halfway and done.
    soft: Vec<[Canvas; 2]>,
    now: Shown,
    change: Option<Change>,
    noise: Noise,
    flat: Pass,
    across: Pass,
    down: Pass,
    copy: Pass,
    over: Pass,
    corners: glow::VertexArray,
    /// Places, colours, places in a picture, and which corners make a triangle.
    buffers: [glow::Buffer; 4],
    /// (soft or sharp) × (goes on at the edge or stops)
    samplers: [[glow::Sampler; 2]; 2],
    dice: StdRng,
    pub sound: Sound,
    pub frame: u64,
    pub time: f64,
    clock: f64,
    pub fps: f64,
    /// How long the last pictures took, in seconds.
    past: std::collections::VecDeque<f64>,
    mesh: Vec<[f32; 2]>,
    mesh_before: Vec<[f32; 2]>,
}
fn soft_copies(gl: &Gl, size: Size) -> Result<Vec<[Canvas; 2]>, String> {
    let sized = |part: f64| {
        let side = |n: i32, step: i32| ((n as f64 * part).max(16.) as i32 + 3) / step * step;
        Canvas::new(gl, side(size.w, 16), side(size.h, 4))
    };
    [(0.5, 0.25), (0.125, 0.125), (0.0625, 0.0625)]
        .into_iter()
        .map(|(half, done)| Ok([sized(half)?, sized(done)?]))
        .collect()
}
impl Stage {
    /// Everything that all presets need, with a black picture. The context has to be current,
    /// here and in all that follows.
    pub fn new(gl: Gl, size: Size, seed: u64) -> Result<Self, String> {
        let g = &gl;
        let most = unsafe { gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) }.max(1024);
        let size = Size { w: size.w.clamp(1, most), h: size.h.clamp(1, most) };
        let canvas = || Canvas::new(g, size.w, size.h);
        let blank = Preset { warp: String::new(), ..Default::default() };
        let now = Now { frame: 0, time: 0., fps: 45., loud: [1.; 3], soft: [1.; 3], size };
        let run = Ready::new(blank, now, seed)?.run;
        unsafe {
            let corners = gl.create_vertex_array()?;
            let mut buffers = vec![];
            for _ in 0..4 {
                buffers.push(gl.create_buffer()?)
            }
            let sampler = |soft: bool, on: bool| -> Result<glow::Sampler, String> {
                let s = gl.create_sampler()?;
                let edge = if on { glow::REPEAT } else { glow::CLAMP_TO_EDGE };
                let (small, large) = match soft {
                    true => (glow::LINEAR_MIPMAP_LINEAR, glow::LINEAR),
                    false => (glow::NEAREST_MIPMAP_NEAREST, glow::NEAREST),
                };
                for (what, how) in [
                    (glow::TEXTURE_MIN_FILTER, small),
                    (glow::TEXTURE_MAG_FILTER, large),
                    (glow::TEXTURE_WRAP_S, edge),
                    (glow::TEXTURE_WRAP_T, edge),
                    (glow::TEXTURE_WRAP_R, edge),
                ] {
                    gl.sampler_parameter_i32(s, what, how as i32)
                }
                Ok(s)
            };
            Ok(Self {
                size,
                before: canvas()?,
                made: canvas()?,
                result: Canvas::plain(g, size.w, size.h)?,
                soft: soft_copies(g, size)?,
                now: Shown {
                    run,
                    warp: Shader::new(g, Kind::Warp, "")?,
                    comp: Shader::new(g, Kind::Comp, "")?,
                },
                change: None,
                noise: Noise::new(g)?,
                flat: Pass::new(g, FLAT_CORNER, FLAT, &["shift", "dot_size", "textured"])?,
                across: Pass::new(g, WHOLE_CORNER, BLUR_ACROSS, &["dot_", "scale"])?,
                down: Pass::new(g, WHOLE_CORNER, BLUR_DOWN, &["dot_", "edge"])?,
                copy: Pass::new(g, WHOLE_CORNER, COPY, &[])?,
                over: Pass::new(g, WHOLE_CORNER, OVER, &[])?,
                corners,
                buffers: buffers.try_into().unwrap(),
                samplers: [
                    [sampler(true, true)?, sampler(true, false)?],
                    [sampler(false, true)?, sampler(false, false)?],
                ],
                dice: StdRng::seed_from_u64(seed),
                sound: Sound::default(),
                frame: 0,
                time: 0.,
                clock: 0.,
                fps: 30.,
                past: Default::default(),
                mesh: vec![],
                mesh_before: vec![],
                gl,
            })
        }
    }
    #[cfg(test)]
    pub fn size(&self) -> Size {
        self.size
    }
    /// What a preset is told that begins now.
    pub fn moment(&self) -> Now {
        let (loud, soft) = (self.sound.now, self.sound.soft);
        Now { frame: self.frame, time: self.time, fps: self.fps, loud, soft, size: self.size }
    }
    /// Shows another preset, over `long` seconds. The answer tells what was wrong with its
    /// shaders; it is shown with the standard ones then.
    pub fn show(&mut self, ready: Ready, long: f64) -> Vec<String> {
        let mut wrong = vec![];
        let mut shader = |kind, text: &str| {
            Shader::new(&self.gl, kind, text).or_else(|e| {
                wrong.push(format!("{kind:?}: {e}"));
                Shader::new(&self.gl, kind, "")
            })
        };
        let both = (shader(Kind::Warp, &ready.warp), shader(Kind::Comp, &ready.comp));
        let (Ok(warper), Ok(comper)) = both else {
            return wrong; // (the standard ones worked before: the graphics card is gone)
        };
        let from = std::mem::replace(&mut self.now, Shown { run: ready.run, warp: warper, comp: comper });
        self.end_change();
        if long > 0. {
            let pattern = Pattern::new(&mut self.dice, self.size.aspect());
            self.change = Some(Change { from, began: self.clock, long, pattern })
        } else {
            from.free(&self.gl)
        }
        wrong
    }
    fn end_change(&mut self) {
        if let Some(old) = self.change.take() {
            old.from.free(&self.gl)
        }
    }
    pub fn changing(&self) -> bool {
        self.change.is_some()
    }
    /// Its programs took far too long, many pictures in a row.
    pub fn too_slow(&self) -> bool {
        self.now.run.late > 20
    }
    pub fn resize(&mut self, size: Size) -> Result<(), String> {
        let most = unsafe { self.gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) }.max(1024);
        let size = Size { w: size.w.clamp(1, most), h: size.h.clamp(1, most) };
        if size == self.size {
            return Ok(());
        }
        let gl = self.gl.clone();
        // Two sets of large pictures at once would take a lot of room: what is made anew for
        // every picture goes first. What was there goes on, larger or smaller.
        let nothing = || Canvas { texture: self.made.texture, frame: self.made.frame, w: 0, h: 0 };
        std::mem::replace(&mut self.before, nothing()).free(&gl);
        for one in std::mem::take(&mut self.soft).iter().flatten() {
            one.free(&gl)
        }
        let made = Canvas::new(&gl, size.w, size.h);
        if let Ok(made) = &made {
            made.on(&gl);
            self.whole(&self.copy, self.made.texture)
        }
        // (from here on nothing may be left half done: without room MilkDrop closes)
        let old = std::mem::replace(&mut self.made, made?);
        old.free(&gl);
        let result = Canvas::plain(&gl, size.w, size.h)?;
        result.on(&gl);
        self.whole(&self.copy, self.result.texture);
        std::mem::replace(&mut self.result, result).free(&gl);
        self.before = Canvas::new(&gl, size.w, size.h)?;
        self.soft = soft_copies(&gl, size)?;
        self.size = size;
        Ok(())
    }
    fn tick(&mut self, passed: f64) {
        let passed = if (0. ..=1.).contains(&passed) { passed } else { 1. / 30. };
        // (the presets' time runs evenly; changes go by the real one)
        self.time += 1. / self.fps;
        self.clock += passed;
        self.past.push_back(passed);
        if self.past.len() > 120 {
            self.past.pop_front();
        }
        let fps = self.past.len() as f64 / self.past.iter().sum::<f64>().max(1e-3);
        let far = (fps - self.fps).abs() > 3. && self.past.len() == 120;
        self.fps = if far { fps } else { self.fps * 0.93 + fps * 0.07 };
        self.frame += 1
    }
    /// Makes the next picture, `passed` seconds after the last one.
    pub fn step(&mut self, sound: &[f32], rate: u32, passed: f64) {
        self.tick(passed);
        self.sound.hear(sound, rate, self.fps, self.frame);
        let now = self.moment();
        let over = self.change.as_ref().is_some_and(|c| self.clock - c.began >= c.long);
        if over {
            self.end_change()
        }
        let progress = self.change.as_ref().map_or(1., |c| (self.clock - c.began) / c.long);
        self.now.run.frame(&now);
        let mut mesh = std::mem::take(&mut self.mesh);
        self.now.run.mesh(&now, &mut mesh);
        // How much each corner is of the new one, and the values in between.
        let mut share = vec![1f32; mesh.len()];
        let mut mixed = self.now.run.seen.to_vec();
        if let Some(change) = &mut self.change {
            change.from.run.frame(&now);
            change.from.run.mesh(&now, &mut self.mesh_before);
            for (i, share) in share.iter_mut().enumerate() {
                *share = change.pattern.at(i, progress);
                for k in 0..2 {
                    mesh[i][k] = mesh[i][k] * *share + self.mesh_before[i][k] * (1. - *share)
                }
            }
            mixed = mix(progress, &self.now.run.seen, &change.from.run.seen)
        }
        self.mesh = mesh;
        std::mem::swap(&mut self.before, &mut self.made);
        let gl = self.gl.clone();
        unsafe {
            gl.bind_vertex_array(Some(self.corners));
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::STENCIL_TEST);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::SCISSOR_TEST);
            gl.enable(glow::PROGRAM_POINT_SIZE);
            gl.color_mask(true, true, true, true);
            gl.blend_equation(glow::FUNC_ADD);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.before.texture));
            gl.generate_mipmap(glow::TEXTURE_2D)
        }
        self.made.on(&gl);
        let ranges = ranges(&mixed);
        self.warp(&share, &mixed, &ranges, &now);
        self.blur(&ranges);
        self.made.on(&gl);
        self.things(&mixed, &now, progress);
        self.result.on(&gl);
        self.comp(&share, &mixed, &ranges, &now)
    }
    /// Copies the last picture, upside down and as large as `to`.
    pub fn turn_to(&self, to: &Canvas) {
        let Size { w, h } = self.size;
        let gl = &self.gl;
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.result.frame));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(to.frame));
            gl.blit_framebuffer(0, 0, w, h, 0, to.h, to.w, 0, glow::COLOR_BUFFER_BIT, glow::LINEAR)
        }
    }
    /// Puts the last picture on a window (or on `to`), so large and so far up from its lower edge,
    /// with letters along the picture's lower edge: a texture, and how high it is.
    pub fn onto(&self, to: Option<glow::Framebuffer>, up: i32, (w, h): (i32, i32), letters: Option<(glow::Texture, i32)>) {
        let Size { w: own_w, h: own_h } = self.size;
        let gl = &self.gl;
        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.result.frame));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, to);
            gl.blit_framebuffer(0, 0, own_w, own_h, 0, up, w, up + h, glow::COLOR_BUFFER_BIT, glow::LINEAR);
            gl.bind_framebuffer(glow::FRAMEBUFFER, to);
            // (nothing behind the window shines through)
            gl.color_mask(false, false, false, true);
            gl.clear_color(0., 0., 0., 1.);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.color_mask(true, true, true, true);
            let Some((texture, high)) = letters else { return };
            gl.viewport(0, up, w, high);
            gl.use_program(Some(self.over.program));
            gl.bind_vertex_array(Some(self.corners));
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            self.picture(0, texture, false, self.samplers[1][1]);
            self.corners(&[[-1., -1.], [1., -1.], [-1., 1.], [1., 1.]], None, [1.; 4], None);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4)
        }
    }
    fn send(&self, to: usize, data: &[u8]) {
        let kind = if to == 3 { glow::ELEMENT_ARRAY_BUFFER } else { glow::ARRAY_BUFFER };
        unsafe {
            self.gl.bind_buffer(kind, Some(self.buffers[to]));
            self.gl.buffer_data_u8_slice(kind, data, glow::STREAM_DRAW);
            if to < 3 {
                self.gl.enable_vertex_attrib_array(to as u32);
                self.gl.vertex_attrib_pointer_f32(to as u32, [2, 4, 2][to], glow::FLOAT, false, 0, 0)
            }
        }
    }
    /// Sends corners. Without colours all have `one`.
    fn corners(&self, at: &[[f32; 2]], colors: Option<&[[f32; 4]]>, one: [f32; 4], uv: Option<&[[f32; 2]]>) {
        self.send(0, bytes(at));
        unsafe {
            match colors {
                Some(c) => self.send(1, bytes(c)),
                None => {
                    self.gl.disable_vertex_attrib_array(1);
                    self.gl.vertex_attrib_4_f32(1, one[0], one[1], one[2], one[3])
                }
            }
            match uv {
                Some(uv) => self.send(2, bytes(uv)),
                None => self.gl.disable_vertex_attrib_array(2),
            }
        }
    }
    fn mixes(&self, additive: bool) {
        let how = if additive { glow::ONE } else { glow::ONE_MINUS_SRC_ALPHA };
        unsafe {
            self.gl.enable(glow::BLEND);
            self.gl.blend_func(glow::SRC_ALPHA, how)
        }
    }
    fn picture(&self, unit: u32, texture: glow::Texture, solid: bool, sampler: glow::Sampler) {
        unsafe {
            self.gl.active_texture(glow::TEXTURE0 + unit);
            let kind = if solid { glow::TEXTURE_3D } else { glow::TEXTURE_2D };
            self.gl.bind_texture(kind, Some(texture));
            self.gl.bind_sampler(unit, Some(sampler))
        }
    }
    /// Runs a pass over everything, with this picture.
    fn whole(&self, pass: &Pass, picture: glow::Texture) {
        unsafe {
            self.gl.use_program(Some(pass.program));
            self.gl.bind_vertex_array(Some(self.corners));
            self.gl.disable(glow::BLEND);
            self.picture(0, picture, false, self.samplers[0][1]);
            self.corners(&[[-1., -1.], [1., -1.], [-1., 1.], [1., 1.]], None, [1.; 4], None);
            self.gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4)
        }
    }
    /// A mesh of this many squares, from the top left to the bottom right.
    fn grid(&self, (across, down): (usize, usize), colors: &[[f32; 4]], uv: Option<&[[f32; 2]]>) {
        let mut at = Vec::with_capacity((across + 1) * (down + 1));
        for y in 0..=down {
            for x in 0..=across {
                at.push([x as f32 / across as f32 * 2. - 1., 1. - y as f32 / down as f32 * 2.])
            }
        }
        let mut order: Vec<u16> = Vec::with_capacity(across * down * 6);
        for y in 0..down {
            for x in 0..across {
                let a = (y * (across + 1) + x) as u16;
                let b = a + across as u16 + 1;
                order.extend([a, b, a + 1, b, b + 1, a + 1])
            }
        }
        self.corners(&at, Some(colors), [1.; 4], uv);
        self.send(3, bytes(&order));
        unsafe { self.gl.draw_elements(glow::TRIANGLES, order.len() as i32, glow::UNSIGNED_SHORT, 0) }
    }
    /// Gives a preset's shader its pictures and values.
    fn prepare(&self, shader: &Shader, v: &[f64], random: [f32; 4], ranges: &Ranges, now: &Now, main: glow::Texture) {
        let edge = (v[wrap] == 0.) as usize;
        for (unit, (name, solid)) in shader.samplers.iter().enumerate() {
            // "fw_main": soft and going on at the edge; "pc_main": sharp, and it stops there.
            let (own, plain) = match name.split_at_checked(3) {
                Some((how @ ("fw_" | "fc_" | "pw_" | "pc_"), rest)) => {
                    (Some((how.starts_with('p') as usize, how.ends_with("c_") as usize)), rest)
                }
                _ => (None, &name[..]),
            };
            let n = &self.noise;
            let (texture, usual) = match plain {
                "main" => (main, (0, edge)),
                "blur1" => (self.soft[0][1].texture, (0, 1)),
                "blur2" => (self.soft[1][1].texture, (0, 1)),
                "blur3" => (self.soft[2][1].texture, (0, 1)),
                "noise_lq" => (n.lq, (0, 0)),
                "noise_lq_lite" => (n.lite, (0, 0)),
                "noise_mq" => (n.mq, (0, 0)),
                "noise_hq" => (n.hq, (0, 0)),
                "noisevol_lq" => (n.vol_lq, (0, 0)),
                "noisevol_hq" => (n.vol_hq, (0, 0)),
                _ => (n.clouds, (0, 0)),
            };
            let (sharp, stops) = own.unwrap_or(usual);
            self.picture(unit as u32, texture, *solid, self.samplers[sharp][stops])
        }
        let [bass, mid, treb] = now.loud;
        let [bass_a, mid_a, treb_a] = now.soft;
        let (ax, ay) = now.size.aspect();
        let (w, h) = (now.size.w as f64, now.size.h as f64);
        let roam = |f: fn(f64) -> f64, by: [f64; 4]| by.map(|k| 0.5 + 0.5 * f(now.time * k));
        const SLOW: [f64; 4] = [0.005, 0.008, 0.013, 0.022];
        const FAST: [f64; 4] = [0.3, 1.3, 5., 20.];
        let square = |n: f64| [n, n, 1. / n, 1. / n];
        let dice = &mut StdRng::seed_from_u64(now.frame);
        let one = |v: f64| [v, 0., 0., 0.];
        let values: [[f64; 4]; TOLD.len()] = TOLD.map(|(name, _)| match name {
            "time" => one(now.time),
            "decay" => one(v[decay]),
            "gammaAdj" => one(v[gammaadj]),
            "echo_zoom" => one(v[echo_zoom]),
            "echo_alpha" => one(v[echo_alpha]),
            "echo_orientation" => one(v[echo_orient]),
            "invert" => one(v[invert]),
            "brighten" => one(v[brighten]),
            "darken" => one(v[darken]),
            "solarize" => one(v[solarize]),
            "resolution" => [w, h, 0., 0.],
            "aspect" => [ax, ay, 1. / ax, 1. / ay],
            "texsize" => [w, h, 1. / w, 1. / h],
            "texsize_noise_lq" | "texsize_noise_mq" | "texsize_noise_hq" => square(256.),
            "texsize_noise_lq_lite" | "texsize_noisevol_lq" | "texsize_noisevol_hq" => square(32.),
            "bass" => one(bass),
            "mid" => one(mid),
            "treb" => one(treb),
            "vol" => one((bass + mid + treb) / 3.),
            "bass_att" => one(bass_a),
            "mid_att" => one(mid_a),
            "treb_att" => one(treb_a),
            "vol_att" => one((bass_a + mid_a + treb_a) / 3.),
            "frame" => one(now.frame as f64),
            "fps" => one(now.fps),
            "slow_roam_cos" => roam(f64::cos, SLOW),
            "roam_cos" => roam(f64::cos, FAST),
            "slow_roam_sin" => roam(f64::sin, SLOW),
            "roam_sin" => roam(f64::sin, FAST),
            "blur1_min" | "bias1" => one(ranges[0].0),
            "blur2_min" | "bias2" => one(ranges[1].0),
            "blur3_min" | "bias3" => one(ranges[2].0),
            "blur1_max" => one(ranges[0].1),
            "blur2_max" => one(ranges[1].1),
            "blur3_max" => one(ranges[2].1),
            "scale1" => one(ranges[0].1 - ranges[0].0),
            "scale2" => one(ranges[1].1 - ranges[1].0),
            "scale3" => one(ranges[2].1 - ranges[2].0),
            "rand_frame" => std::array::from_fn(|_| dice.gen()),
            "rand_preset" => random.map(|v| v as f64),
            "fShader" => one(v[fshader]),
            _ => one(0.),
        });
        let mut qs = [0f32; 32];
        for (to, q) in qs.iter_mut().zip(&v[QS..TS]) {
            *to = if q.is_nan() { 0. } else { *q as f32 }
        }
        shader.tell(&self.gl, &values.map(|v| v.map(|v| v as f32)), &qs)
    }
    fn warp(&self, share: &[f32], mixed: &[f64], ranges: &Ranges, now: &Now) {
        let mesh = Some(&self.mesh[..]);
        let main = self.before.texture;
        let one = |shown: &Shown, v: &[f64], colors: &[[f32; 4]]| {
            self.prepare(&shown.warp, v, shown.run.random, ranges, now, main);
            self.grid((ACROSS, DOWN), colors, mesh)
        };
        unsafe { self.gl.disable(glow::BLEND) }
        let colors: Vec<_> = share.iter().map(|s| [1., 1., 1., *s]).collect();
        match &self.change {
            None => one(&self.now, &self.now.run.seen, &colors),
            Some(change) => {
                one(&change.from, &change.from.run.seen, &vec![[1.; 4]; share.len()]);
                self.mixes(false);
                one(&self.now, mixed, &colors)
            }
        }
    }
    fn comp(&self, share: &[f32], mixed: &[f64], ranges: &Ranges, now: &Now) {
        let main = self.made.texture;
        unsafe {
            self.gl.active_texture(glow::TEXTURE0);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(main));
            self.gl.generate_mipmap(glow::TEXTURE_2D)
        }
        let one = |shown: &Shown, v: &[f64], share: Option<&[f32]>| {
            self.prepare(&shown.comp, v, shown.run.random, ranges, now, main);
            self.grid(COMP, &hues(now.time, shown.run.random_start, share), None)
        };
        unsafe { self.gl.disable(glow::BLEND) }
        match &self.change {
            None => one(&self.now, &self.now.run.seen, None),
            Some(change) => {
                one(&change.from, &change.from.run.seen, None);
                self.mixes(false);
                one(&self.now, mixed, Some(share))
            }
        }
    }
    /// Makes the soft copies that the shaders look at.
    fn blur(&self, ranges: &Ranges) {
        let count = self.now.blurs().max(self.change.as_ref().map_or(0, |c| c.from.blurs()));
        let gl = &self.gl;
        let mut from = (self.made.texture, self.size.w, self.size.h);
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            if count > 0 {
                gl.bind_texture(glow::TEXTURE_2D, Some(from.0));
                gl.generate_mipmap(glow::TEXTURE_2D)
            }
        }
        for i in 0..count as usize {
            let [half, done] = &self.soft[i];
            // Each copy is stretched to its range, as seen from the one before.
            let (low, high) = ranges[i];
            let (low, high) = match i {
                0 => (low, high),
                _ => {
                    let (from, to) = ranges[i - 1];
                    ((low - from) / (to - from), (high - from) / (to - from))
                }
            };
            let scale = 1. / (high - low);
            let edge = if i == 0 { self.now.run.seen[b1ed] } else { 0. };
            unsafe {
                half.on(gl);
                gl.use_program(Some(self.across.program));
                let at = |pass: &Pass, i: usize| pass.names[i];
                gl.uniform_2_f32(at(&self.across, 0).as_ref(), 1. / from.1 as f32, 1. / from.2 as f32);
                gl.uniform_2_f32(at(&self.across, 1).as_ref(), scale as f32, (-low * scale) as f32);
                self.whole(&self.across, from.0);
                gl.bind_texture(glow::TEXTURE_2D, Some(half.texture));
                gl.generate_mipmap(glow::TEXTURE_2D);
                done.on(gl);
                gl.use_program(Some(self.down.program));
                gl.uniform_2_f32(at(&self.down, 0).as_ref(), 1. / half.w as f32, 1. / half.h as f32);
                gl.uniform_1_f32(at(&self.down, 1).as_ref(), edge as f32);
                self.whole(&self.down, half.texture);
                gl.bind_texture(glow::TEXTURE_2D, Some(done.texture));
                gl.generate_mipmap(glow::TEXTURE_2D)
            }
            from = (done.texture, done.w, done.h)
        }
    }
    /// Draws plain corners, once or four times next to each other to look thick.
    fn plain(&self, mode: u32, count: usize, thick: bool, dot: f32) {
        let gl = &self.gl;
        let (x, y) = (2. / self.size.w as f32, 2. / self.size.h as f32);
        let places = [[0., 0.], [x, 0.], [0., y], [x, y]];
        unsafe {
            gl.use_program(Some(self.flat.program));
            gl.uniform_1_f32(self.flat.names[1].as_ref(), dot);
            gl.uniform_1_f32(self.flat.names[2].as_ref(), 0.);
            for [x, y] in &places[..if thick { 4 } else { 1 }] {
                gl.uniform_2_f32(self.flat.names[0].as_ref(), *x, *y);
                gl.draw_arrays(mode, 0, count as i32)
            }
        }
    }
    /// Everything that is drawn on top of the bent picture.
    fn things(&mut self, v: &[f64], now: &Now, progress: f64) {
        self.mixes(false);
        let motion = wave::motion(v, &self.mesh, self.size.w);
        if !motion.is_empty() {
            let color = [mv_r, mv_g, mv_b, mv_a].map(|c| v[c] as f32);
            self.corners(&motion, None, color, None);
            self.plain(glow::LINES, motion.len(), false, 1.)
        }
        self.own(false, now, progress);
        let mut old = None;
        if self.change.is_some() {
            self.own(true, now, 1. - progress);
            old = self.change.as_ref().map(|c| (c.from.run.seen[wave_mode], progress))
        }
        if let Some(drawn) = wave::wave(v, &self.sound.wave, now, old) {
            self.mixes(v[additivewave] != 0.);
            let dots = v[wave_dots] != 0.;
            let mode = if dots { glow::POINTS } else { glow::LINE_STRIP };
            for line in &drawn.lines {
                self.corners(line, None, drawn.color, None);
                self.plain(mode, line.len(), dots || v[wave_thick] != 0., 1.)
            }
        }
        self.mixes(false);
        if v[darken_center] != 0. {
            let (x, y) = (0.05 * self.size.aspect().1 as f32, 0.05);
            let at = [[0., 0.], [-x, 0.], [0., -y], [x, 0.], [0., y], [-x, 0.]];
            let mut colors = [[0f32; 4]; 6];
            colors[0][3] = 3. / 32.;
            self.corners(&at, Some(&colors), [0.; 4], None);
            self.plain(glow::TRIANGLE_FAN, 6, false, 1.)
        }
        let outer = [ob_r, ob_g, ob_b, ob_a].map(|c| v[c] as f32);
        let inner = [ib_r, ib_g, ib_b, ib_a].map(|c| v[c] as f32);
        self.border(outer, v[ob_size] as f32, 0.);
        self.border(inner, v[ib_size] as f32, v[ob_size] as f32)
    }
    /// A frame along the edge, inside of one that is `before` wide.
    fn border(&self, color: [f32; 4], size: f32, before: f32) {
        if !(size > 0. && color[3] > 0.) {
            return;
        }
        let (out, inn) = (1. - before, 1. - before - size);
        let around = |r: f32| [[-r, -r], [r, -r], [r, r], [-r, r], [-r, -r]];
        let at: Vec<_> = around(out).into_iter().zip(around(inn)).flat_map(|(a, b)| [a, b]).collect();
        self.corners(&at, None, color, None);
        self.plain(glow::TRIANGLE_STRIP, at.len(), false, 1.)
    }
    /// The shapes and waves of a preset's own.
    fn own(&mut self, old: bool, now: &Now, shown: f64) {
        // (the preset is taken out while it draws)
        let mut change = self.change.take();
        let run = match &mut change {
            Some(c) if old => &mut c.from.run,
            _ => &mut self.now.run,
        };
        let edge = (run.seen[wrap] == 0.) as usize;
        let mut forms = vec![];
        run.shapes(now, shown, |form| forms.push(form));
        let lines = run.waves(now, &self.sound, shown);
        self.change = change;
        self.forms(&forms, edge);
        for line in &lines {
            self.line(line)
        }
    }
    fn line(&self, line: &Line) {
        self.mixes(line.additive);
        self.corners(&line.at, Some(&line.color), [1.; 4], None);
        let fine = (self.size.w >= 1024) as i32;
        let dot = if line.dots { 1 + fine + line.thick as i32 } else { 1 };
        let mode = if line.dots { glow::POINTS } else { glow::LINE_STRIP };
        self.plain(mode, line.at.len(), line.thick && !line.dots, dot as f32)
    }
    /// Shapes that are alike and have no border go to the graphics card together: there can be
    /// a thousand of them.
    fn forms(&self, forms: &[Form], edge: usize) {
        let alike = |a: &Form, b: &Form| {
            a.border.is_none() && a.additive == b.additive && a.uv.is_some() == b.uv.is_some()
        };
        let (mut at, mut colors, mut uv) = (vec![], vec![], vec![]);
        for group in forms.chunk_by(alike) {
            (at.clear(), colors.clear(), uv.clear());
            for f in group {
                for (i, two) in f.corners.windows(2).enumerate() {
                    at.extend([f.middle, two[0], two[1]]);
                    colors.extend([f.inner, f.outer, f.outer]);
                    if let Some(place) = &f.uv {
                        uv.extend([[0.5, 0.5], place[i], place[i + 1]])
                    }
                }
            }
            let last = &group[group.len() - 1];
            let textured = last.uv.is_some();
            self.mixes(last.additive);
            self.corners(&at, Some(&colors), [1.; 4], textured.then_some(&uv));
            self.picture(0, self.before.texture, false, self.samplers[0][edge]);
            let gl = &self.gl;
            unsafe {
                gl.use_program(Some(self.flat.program));
                gl.uniform_2_f32(self.flat.names[0].as_ref(), 0., 0.);
                gl.uniform_1_f32(self.flat.names[2].as_ref(), textured as u8 as f32);
                gl.draw_arrays(glow::TRIANGLES, 0, at.len() as i32)
            }
            if let Some(color) = last.border {
                self.corners(&last.corners, None, color, None);
                self.plain(glow::LINE_STRIP, last.corners.len(), last.thick, 1.)
            }
        }
    }
    /// Gives everything back to the graphics card.
    pub fn free(mut self) {
        self.end_change();
        let gl = &self.gl;
        self.now.free(gl);
        self.noise.free(gl);
        for c in [&self.before, &self.made, &self.result].into_iter().chain(self.soft.iter().flatten()) {
            c.free(gl)
        }
        unsafe {
            for p in [&self.flat, &self.across, &self.down, &self.copy, &self.over] {
                gl.delete_program(p.program)
            }
            for b in self.buffers {
                gl.delete_buffer(b)
            }
            for s in self.samplers.into_iter().flatten() {
                gl.delete_sampler(s)
            }
            gl.delete_vertex_array(self.corners)
        }
    }
    /// The last picture, from the top left, as red, green, blue and full.
    #[cfg(test)]
    pub fn picture_now(&self) -> Vec<u8> {
        let row = self.size.w as usize * 4;
        let mut out = vec![0u8; row * self.size.h as usize];
        let to = glow::PixelPackData::Slice(Some(&mut out));
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.result.frame));
            self.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            self.gl.read_pixels(0, 0, self.size.w, self.size.h, glow::RGBA, glow::UNSIGNED_BYTE, to)
        }
        out.chunks(row).rev().flatten().copied().collect()
    }
    /// Black again, for the next test.
    #[cfg(test)]
    pub fn wipe(&mut self) {
        self.end_change();
        for c in [&self.before, &self.made, &self.result] {
            c.on(&self.gl);
            unsafe {
                self.gl.clear_color(0., 0., 0., 1.);
                self.gl.clear(glow::COLOR_BUFFER_BIT)
            }
        }
        (self.frame, self.time, self.fps) = (0, 0., 30.);
        self.past.clear();
        self.sound = Sound::default()
    }
    #[cfg(test)]
    pub fn finish(&self) {
        unsafe { self.gl.finish() }
    }
    #[cfg(test)]
    pub fn error(&self) -> u32 {
        unsafe { self.gl.get_error() }
    }
    #[cfg(test)]
    pub fn cells_size(&self) -> usize {
        self.now.run.cells_size()
    }
}
/// The colours that wander over the picture in many presets, for each corner of its mesh, and
/// how much of a new preset is seen there.
fn hues(time: f64, random: [f32; 4], share: Option<&[f32]>) -> Vec<[f32; 4]> {
    let base: [[f64; 3]; 4] = std::array::from_fn(|i| {
        let i = i as f64;
        let wave = |speed: f64, shift: f64, of: f32| 0.6 + 0.3 * (time * 30. * speed + shift + of as f64).sin();
        let c = [
            wave(0.0143, 3. + i * 21., random[3]),
            wave(0.0107, 1. + i * 13., random[1]),
            wave(0.0129, 6. + i * 9., random[2]),
        ];
        let most = c.into_iter().fold(0., f64::max);
        c.map(|c| 0.5 + 0.5 * c / most)
    });
    let mut out = Vec::with_capacity((COMP.0 + 1) * (COMP.1 + 1));
    for row in 0..=COMP.1 {
        for col in 0..=COMP.0 {
            let (x, y) = (col as f64 / COMP.0 as f64, row as f64 / COMP.1 as f64);
            let [r, g, b] = [0, 1, 2].map(|c| {
                let v = base[0][c] * x * y + base[1][c] * (1. - x) * y;
                (v + base[2][c] * x * (1. - y) + base[3][c] * (1. - x) * (1. - y)) as f32
            });
            let a = share.map_or(1., |share| {
                let (gx, gy) = (x * ACROSS as f64, y * DOWN as f64);
                let (kx, ky) = ((gx as usize).min(ACROSS - 1), (gy as usize).min(DOWN - 1));
                let (tx, ty) = ((gx - kx as f64) as f32, (gy - ky as f64) as f32);
                let at = |x: usize, y: usize| share[y * (ACROSS + 1) + x];
                (at(kx, ky) * (1. - tx) + at(kx + 1, ky) * tx) * (1. - ty)
                    + (at(kx, ky + 1) * (1. - tx) + at(kx + 1, ky + 1) * tx) * ty
            });
            out.push([r, g, b, a])
        }
    }
    out
}
/// For how long one preset turns into the next.
pub const SOFTLY: Duration = Duration::from_millis(2700);
