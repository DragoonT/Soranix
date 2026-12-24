//! Works a preset's programs out, picture by picture, up to the points that have to be drawn.
//! The order and the rules of who keeps which value are Butterchurn's (MIT).
use super::{
    code::{self, Memory, Program},
    eel, js,
    names::{Main, Point, Scope, Shape, Wave, NOW, OWN, QS, TS},
    preset::{Piece, Preset, Tongue},
    sound::{Sound, POINTS},
};
use std::f64::consts::PI;

/// The mesh that bends the picture.
pub const ACROSS: usize = 48;
pub const DOWN: usize = 36;
pub const CORNERS: usize = (ACROSS + 1) * (DOWN + 1);
/// Steps for the beginning of a preset, and for one picture: far more than any known one needs.
const START_STEPS: i64 = 400_000_000;
const STEPS: i64 = 30_000_000;

/// How large the picture is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}
impl Size {
    /// The shorter side against the longer one, for each direction.
    pub fn aspect(self) -> (f64, f64) {
        let (w, h) = (self.w as f64, self.h as f64);
        ((w / h).min(1.), (h / w).min(1.))
    }
}
/// What all programs are told about this picture.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub frame: u64,
    pub time: f64,
    pub fps: f64,
    /// Deep, middle and high tones, each right now and softer.
    pub loud: [f64; 3],
    pub soft: [f64; 3],
    pub size: Size,
}
impl Now {
    fn values(&self) -> [f64; NOW.len()] {
        let (ax, ay) = self.size.aspect();
        let ([bass, mid, treb], [bass_att, mid_att, treb_att]) = (self.loud, self.soft);
        let (w, h) = (self.size.w as f64, self.size.h as f64);
        [
            self.frame as f64, self.time, self.fps, bass, bass_att, mid, mid_att, treb, treb_att,
            ACROSS as f64, DOWN as f64, 1. / ax, 1. / ay, w, h,
        ]
    }
}
/// A stretch of the memory that belongs to one part of the preset.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    start: usize,
    end: usize,
}
struct Drawn {
    /// Which of the four it is, for its `megabuf`.
    cells: usize,
    stretch: Stretch,
    values: Vec<f64>,
    ts: [f64; 8],
    frame: Program,
    point: Program,
}
/// Points of a wave: place and colour.
pub struct Line {
    pub at: Vec<[f32; 2]>,
    pub color: Vec<[f32; 4]>,
    pub dots: bool,
    pub thick: bool,
    pub additive: bool,
}
/// One shape: its middle, its corners and the colours of both.
pub struct Form {
    pub middle: [f32; 2],
    pub corners: Vec<[f32; 2]>,
    /// The places in the picture before that it shows, if it does.
    pub uv: Option<Vec<[f32; 2]>>,
    pub inner: [f32; 4],
    pub outer: [f32; 4],
    pub border: Option<[f32; 4]>,
    pub thick: bool,
    pub additive: bool,
}
pub struct Running {
    memory: Memory,
    values: Vec<f64>,
    main: Stretch,
    qs: [f64; 32],
    frame: Program,
    pixel: Program,
    waves: Vec<Drawn>,
    shapes: Vec<Drawn>,
    /// The values after the frame's program, also for the shaders.
    pub seen: Box<[f64]>,
    /// How often in a row its programs took too long.
    pub late: u32,
    pub random: [f32; 4],
    pub random_start: [f32; 4],
}
fn program(tongue: Tongue, text: &str, scope: &mut Scope) -> Result<Program, String> {
    if text.is_empty() {
        return Ok(Program::default());
    }
    let part = match tongue {
        Tongue::Js => js::read(text, scope)?,
        // One broken program is no reason to show nothing: MilkDrop leaves it out too.
        Tongue::Eel => match eel::read(text, scope).and_then(|p| code::compile(&p.ex, scope.memory)) {
            Ok(made) => return Ok(made),
            Err(e) => {
                eprintln!("MilkDrop: a program is left out: {e}");
                return Ok(Program::default());
            }
        },
    };
    code::compile(&part.ex, scope.memory)
}
impl Running {
    /// Reads the programs and runs those for the beginning. To be called with much room on the
    /// stack (`code::STACK`).
    pub fn new(p: &Preset, now: &Now, seed: u64) -> Result<Self, String> {
        let mut memory = Memory::new(seed);
        memory.own_cells(8);
        let mut scope = Scope::new(&mut memory, &[Main::ALL, Point::ALL])?;
        let init = program(p.tongue, &p.init, &mut scope)?;
        let frame = program(p.tongue, &p.frame, &mut scope)?;
        let pixel = program(p.tongue, &p.pixel, &mut scope)?;
        let start = scope.start;
        let main = Stretch { start, end: memory.slots.len() };
        let mut run = Self {
            values: p.values.clone(),
            main,
            qs: [0.; 32],
            frame,
            pixel,
            waves: vec![],
            shapes: vec![],
            seen: Default::default(),
            late: 0,
            random: std::array::from_fn(|_| memory.dice() as f32),
            random_start: std::array::from_fn(|_| memory.dice() as f32),
            memory,
        };
        run.memory.steps = START_STEPS;
        run.fill(main, &p.values, now);
        let in_time = run.memory.run(&init, 0);
        run.qs = run.part(main)[QS..TS].try_into().unwrap();
        run.set_frame(now);
        run.memory.run(&run.frame, 0);
        run.seen = run.part(main).into();
        for (n, piece) in p.waves.iter().enumerate() {
            if piece.values[Wave::enabled as usize] != 0. {
                let one = run.piece(p.tongue, piece, Wave::ALL, 1 + n, now)?;
                run.waves.push(one)
            }
        }
        for (n, piece) in p.shapes.iter().enumerate() {
            if piece.values[Shape::enabled as usize] != 0. {
                let one = run.piece(p.tongue, piece, Shape::ALL, 5 + n, now)?;
                run.shapes.push(one)
            }
        }
        if !in_time || run.memory.steps < 0 {
            return Err("it takes too long to begin".into());
        }
        Ok(run)
    }
    fn piece(
        &mut self,
        tongue: Tongue,
        piece: &Piece,
        all: &[(&'static str, f64)],
        cells: usize,
        now: &Now,
    ) -> Result<Drawn, String> {
        let mut scope = Scope::new(&mut self.memory, &[all])?;
        let init = program(tongue, &piece.init, &mut scope)?;
        let frame = program(tongue, &piece.frame, &mut scope)?;
        let point = program(tongue, &piece.point, &mut scope)?;
        let start = scope.start;
        let stretch = Stretch { start, end: self.memory.slots.len() };
        self.fill(stretch, &piece.values, now);
        let qs: [f64; 32] = self.seen[QS..TS].try_into().unwrap();
        self.memory.slots[start + QS..start + TS].copy_from_slice(&qs);
        self.memory.run(&init, cells);
        let ts = self.part(stretch)[TS..OWN].try_into().unwrap();
        Ok(Drawn { cells, stretch, values: piece.values.clone(), ts, frame, point })
    }
    fn part(&self, s: Stretch) -> &[f64] {
        &self.memory.slots[s.start..s.end]
    }
    /// What the music does and a part's own values, as they are at the beginning of a picture.
    fn fill(&mut self, s: Stretch, values: &[f64], now: &Now) {
        let part = &mut self.memory.slots[s.start..s.end];
        part[..QS].copy_from_slice(&now.values());
        part[OWN..OWN + values.len()].copy_from_slice(values)
    }
    fn set_frame(&mut self, now: &Now) {
        let start = self.main.start;
        let values = std::mem::take(&mut self.values);
        self.fill(self.main, &values, now);
        self.values = values;
        self.memory.slots[start + QS..start + TS].copy_from_slice(&self.qs)
    }
    /// The program of the whole picture.
    pub fn frame(&mut self, now: &Now) {
        // (`late` looks at the picture before as a whole)
        self.late = if self.memory.steps < 0 { self.late + 1 } else { 0 };
        self.memory.steps = STEPS;
        self.set_frame(now);
        self.memory.run(&self.frame, 0);
        let part = &self.memory.slots[self.main.start..self.main.end];
        self.seen.copy_from_slice(part)
    }
    /// Where each corner of the mesh takes its colour from.
    pub fn mesh(&mut self, now: &Now, out: &mut Vec<[f32; 2]>) {
        let (ax, ay) = now.size.aspect();
        let time = now.time * self.seen[Main::warpanimspeed];
        let fine = 1. / self.seen[Main::warpscale];
        let waves = [
            11.68 + 4. * (time * 1.413 + 10.).cos(),
            8.77 + 3. * (time * 1.113 + 7.).cos(),
            10.54 + 3. * (time * 1.233 + 3.).cos(),
            11.49 + 4. * (time * 0.933 + 5.).cos(),
        ];
        // What the program for each point may bend.
        use Main::*;
        const BENT: [Main; 10] = [zoom, zoomexp, rot, warp, cx, cy, dx, dy, sx, sy];
        let whole: [f64; 10] = BENT.map(|v| self.seen[v]);
        let start = self.main.start;
        let runs = !self.pixel.is_empty();
        out.clear();
        for row in 0..=DOWN {
            for col in 0..=ACROSS {
                let px = col as f64 / ACROSS as f64 * 2. - 1.;
                let py = row as f64 / DOWN as f64 * 2. - 1.;
                let r = (px * ax).hypot(py * ay);
                let mut bent = whole;
                if runs {
                    let part = &mut self.memory.slots[start..self.main.end];
                    let angle = match (py * ay).atan2(px * ax) {
                        _ if row * 2 == DOWN && col * 2 == ACROSS => 0.,
                        a if a < 0. => a + 2. * PI,
                        a => a,
                    };
                    part[Point::x] = px * 0.5 * ax + 0.5;
                    part[Point::y] = py * -0.5 * ay + 0.5;
                    part[Point::rad] = r;
                    part[Point::ang] = angle;
                    for (at, v) in BENT.iter().zip(whole) {
                        part[*at] = v
                    }
                    self.memory.run(&self.pixel, 0);
                    let part = &self.memory.slots[start..self.main.end];
                    bent = BENT.map(|v| part[v])
                }
                let [zoom_, exp, turn, warp_, mx, my, right, down, wide, high] = bent;
                let zoomed = 1. / zoom_.powf(exp.powf(r * 2. - 1.));
                let mut u = px * 0.5 * ax * zoomed + 0.5;
                let mut v = -py * 0.5 * ay * zoomed + 0.5;
                u = (u - mx) / wide + mx;
                v = (v - my) / high + my;
                if warp_ != 0. {
                    let k = warp_ * 0.0035;
                    let [a, b, c, d] = waves;
                    u += k * (time * 0.333 + fine * (px * a - py * d)).sin();
                    v += k * (time * 0.375 - fine * (px * c + py * b)).cos();
                    u += k * (time * 0.753 - fine * (px * b - py * c)).cos();
                    v += k * (time * 0.825 + fine * (px * a + py * d)).sin();
                }
                let (s, c) = turn.sin_cos();
                let (u2, v2) = (u - mx, v - my);
                u = u2 * c - v2 * s + mx - right;
                v = u2 * s + v2 * c + my - down;
                out.push([((u - 0.5) / ax + 0.5) as f32, ((v - 0.5) / ay + 0.5) as f32])
            }
        }
        // The names of the points' program are its own: the picture's keep what they were.
        let n = self.seen.len();
        self.memory.slots[start..start + n].copy_from_slice(&self.seen)
    }
    /// Sets a wave or a shape up for this picture.
    fn ready(&mut self, stretch: Stretch, values: &[f64], ts: &[f64; 8], now: &Now) {
        self.fill(stretch, values, now);
        let part = &mut self.memory.slots[stretch.start..stretch.end];
        part[QS..TS].copy_from_slice(&self.seen[QS..TS]);
        part[TS..OWN].copy_from_slice(ts)
    }
    /// The preset's own waves. `shown`: how much of them is seen while presets change.
    pub fn waves(&mut self, now: &Now, sound: &Sound, shown: f64) -> Vec<Line> {
        let waves = std::mem::take(&mut self.waves);
        let lines = waves.iter().filter_map(|w| self.wave(w, now, sound, shown)).collect();
        self.waves = waves;
        lines
    }
    fn wave(&mut self, w: &Drawn, now: &Now, sound: &Sound, shown: f64) -> Option<Line> {
        self.ready(w.stretch, &w.values, &w.ts, now);
        self.memory.run(&w.frame, w.cells);
        let Stretch { start, end } = w.stretch;
        let part = &self.memory.slots[start..end];
        let whole = |v: f64| if v.is_finite() { v.floor().clamp(-1e6, 1e6) } else { 0. };
        let apart = whole(part[Wave::sep]);
        let n = whole(part[Wave::samples]).min(POINTS as f64) - apart;
        let dots = part[Wave::usedots] != 0.;
        // (a negative distance could ask for more points than there are)
        if n < if dots { 1. } else { 2. } || n > POINTS as f64 {
            return None;
        }
        let count = n as usize;
        let tones = part[Wave::spectrum] != 0.;
        let scale = if tones { 0.15 } else { 0.004 } * part[Wave::scaling] * self.values[Main::wave_scale as usize];
        let from = if tones { &sound.tones } else { &sound.wave };
        let first = (POINTS as f64 - n) / 2.;
        let (left, right) = if tones { (0., 0.) } else { ((first - apart / 2.).floor(), (first + apart / 2.).floor()) };
        let wide = if tones { (POINTS as f64 - apart) / n } else { 1. };
        let keep = (part[Wave::smoothing] * 0.98).sqrt();
        let take = |j: usize, side: f64| -> f64 {
            let at = (j as f64 * wide + side).floor();
            if at < 0. { 0. } else { from.get(at as usize).map_or(0., |v| *v as f64) }
        };
        // MilkDrop makes a wave soft forwards, then backwards.
        let smooth = |side: f64| {
            let mut v: Vec<f64> = (0..count).map(|j| take(j, side)).collect();
            for j in 1..count {
                v[j] = v[j] * (1. - keep) + v[j - 1] * keep
            }
            for j in (0..count - 1).rev() {
                v[j] = v[j] * (1. - keep) + v[j + 1] * keep
            }
            v
        };
        let sides = (smooth(left), smooth(right));
        let color = [Wave::r, Wave::g, Wave::b, Wave::a];
        let own = color.map(|c| part[c]);
        let (ax, ay) = now.size.aspect();
        let (mut at, mut colors) = (Vec::with_capacity(count), Vec::with_capacity(count));
        for j in 0..count {
            let (v1, v2) = (sides.0[j] * scale, sides.1[j] * scale);
            let part = &mut self.memory.slots[start..end];
            part[Wave::sample] = if count > 1 { j as f64 / (n - 1.) } else { 0. };
            part[Wave::value1] = v1;
            part[Wave::value2] = v2;
            part[Wave::x] = 0.5 + v1;
            part[Wave::y] = 0.5 + v2;
            for (c, v) in color.iter().zip(own) {
                part[*c] = v
            }
            if !w.point.is_empty() {
                self.memory.run(&w.point, w.cells);
            }
            let part = &self.memory.slots[start..end];
            at.push([
                ((part[Wave::x] * 2. - 1.) / ax) as f32,
                ((part[Wave::y] * -2. + 1.) / ay) as f32,
            ]);
            let [r, g, b, a] = color.map(|c| part[c]);
            colors.push([r as f32, g as f32, b as f32, (a * shown) as f32])
        }
        let part = &self.memory.slots[start..end];
        let (thick, additive) = (part[Wave::thick] != 0., part[Wave::additive] != 0.);
        if !dots {
            (at, colors) = (soften(&at), soften_colors(&colors))
        }
        Some(Line { at, color: colors, dots, thick, additive })
    }
    /// The preset's own shapes, each as often as it wants to be seen.
    pub fn shapes(&mut self, now: &Now, shown: f64, mut draw: impl FnMut(Form)) {
        let shapes = std::mem::take(&mut self.shapes);
        for s in &shapes {
            self.ready(s.stretch, &s.values, &s.ts, now);
            let Stretch { start, end } = s.stretch;
            let times = s.values[Shape::num_inst as usize].clamp(1., 1024.);
            let keep = s.values[Shape::sides as usize];
            for i in 0..times.ceil() as usize {
                let part = &mut self.memory.slots[start..end];
                // (all but the number of sides begins anew)
                let sides = if i == 0 { keep } else { part[Shape::sides] };
                part[OWN..OWN + s.values.len()].copy_from_slice(&s.values);
                part[Shape::sides] = sides;
                part[Shape::instance] = i as f64;
                self.memory.run(&s.frame, s.cells);
                draw(form(&self.memory.slots[start..end], now, shown))
            }
        }
        self.shapes = shapes
    }
    #[cfg(test)]
    pub fn cells_size(&self) -> usize {
        self.memory.cells_size()
    }
}
fn form(v: &[f64], now: &Now, shown: f64) -> Form {
    use Shape::*;
    let ay = now.size.aspect().1;
    let count = if v[sides].is_nan() { 3. } else { v[sides].clamp(3., 100.).floor() };
    let (mx, my) = (v[x] * 2. - 1., v[y] * -2. + 1.);
    let color = |c: [Shape; 4]| {
        let [red, green, blue, alpha] = c.map(|c| v[c]);
        [red as f32, green as f32, blue as f32, (alpha * shown) as f32]
    };
    let on = |s: Shape| v[s].abs() >= 1.;
    // (one more than there are sides: the last corner is the first again)
    let around = |turn: f64| (0..=count as usize).map(move |k| (k as f64 / count * 2. * PI + turn + PI / 4.).sin_cos());
    let corners = around(v[ang]).map(|(s, c)| [(mx + v[rad] * c * ay) as f32, (my + v[rad] * s) as f32]);
    let uv = around(v[tex_ang]).map(|(s, c)| {
        [(0.5 + 0.5 * c / v[tex_zoom] * ay) as f32, (0.5 + 0.5 * s / v[tex_zoom]) as f32]
    });
    let border = color([border_r, border_g, border_b, border_a]);
    Form {
        middle: [mx as f32, my as f32],
        corners: corners.collect(),
        uv: on(textured).then(|| uv.collect()),
        inner: color([r, g, b, a]),
        outer: color([r2, g2, b2, a2]),
        border: (border[3] > 0.).then_some(border),
        thick: on(thickoutline),
        additive: on(additive),
    }
}
/// Puts a point between each two, on a soft curve.
pub fn soften(at: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let last = at.len().saturating_sub(1);
    let mut out = Vec::with_capacity(at.len() * 2);
    for i in 0..last {
        let (before, next, after) = (at[i.saturating_sub(1)], at[i + 1], at[(i + 2).min(last)]);
        out.push(at[i]);
        out.push(std::array::from_fn(|k| {
            (-0.15 * before[k] + 1.15 * at[i][k] + 1.15 * next[k] - 0.15 * after[k]) * 0.5
        }))
    }
    out.extend(at.last());
    out
}
fn soften_colors(c: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let mut out: Vec<[f32; 4]> = c.iter().flat_map(|c| [*c, *c]).collect();
    out.pop();
    out
}
