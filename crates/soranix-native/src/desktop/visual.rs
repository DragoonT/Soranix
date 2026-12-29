// Cairo renderers for the classic spectrum and waveform effects; 25 more are in more.rs.
use super::*;
mod more;
mod tint;
use gtk::cairo::{Context, Format, ImageSurface, LinearGradient};
use std::f64::consts::{PI, TAU};
const CLASSIC: [&str; 17] = [
    "Fire bars",
    "Silver bars",
    "Mirror glow",
    "Scope",
    "Waterfall",
    "Circle",
    "Classic bars",
    "Rainbow bars",
    "Neon mirror",
    "LED dots",
    "Spectrum line",
    "Starfield",
    "Tunnel",
    "Ring wave",
    "Phase scope",
    "Fountain",
    "Plasma",
];
/// The classic ones, and the 25 after them.
pub const NAMES: [&str; CLASSIC.len() + more::NAMES.len()] = {
    let mut all = [""; CLASSIC.len() + more::NAMES.len()];
    let mut i = 0;
    while i < all.len() {
        all[i] = if i < CLASSIC.len() {
            CLASSIC[i]
        } else {
            more::NAMES[i - CLASSIC.len()]
        };
        i += 1
    }
    all
};
/// The picture is this high for the effects, whatever its size in pixels. The width follows.
const H: f64 = 232.;
fn rnd() -> f64 {
    rand::random()
}
fn color(c: &Context, n: u32) {
    c.set_source_rgb(
        (n >> 16) as f64 / 255.,
        (n >> 8 & 255) as f64 / 255.,
        (n & 255) as f64 / 255.,
    )
}
fn gradient(c: &Context, colors: &[(f64, u32)]) {
    shade(c, colors, 1.)
}
fn shade(c: &Context, colors: &[(f64, u32)], a: f64) {
    let g = LinearGradient::new(0., H, 0., 0.);
    for &(f, n) in colors {
        g.add_color_stop_rgba(
            f,
            (n >> 16) as f64 / 255.,
            (n >> 8 & 255) as f64 / 255.,
            (n & 255) as f64 / 255.,
            a,
        )
    }
    let _ = c.set_source(g);
}
fn hue(c: &Context, h: f64, a: f64) {
    let ch = |n: f64| (((h / 60. + n).rem_euclid(6.) - 3.).abs() - 1.).clamp(0., 1.) * 0.88 + 0.1;
    c.set_source_rgba(ch(0.), ch(4.), ch(2.), a);
}
/// A box with sharp edges: they lie on whole pixels.
fn rect(c: &Context, x: f64, y: f64, w: f64, h: f64) {
    let whole = |x: f64, y: f64| {
        let (x, y) = c.user_to_device(x, y);
        c.device_to_user(x.round(), y.round()).unwrap_or((x, y))
    };
    let ((x0, y0), (x1, y1)) = (whole(x, y), whole(x + w, y + h));
    soft(c, x0, y0, x1 - x0, y1 - y0)
}
/// A box that may lie between the pixels, for what flies about.
fn soft(c: &Context, x: f64, y: f64, w: f64, h: f64) {
    c.rectangle(x, y, w, h);
    let _ = c.fill();
}
#[derive(Default)]
pub struct Visual {
    frame: Option<ImageSurface>,
    bars: Vec<f64>,
    peaks: Vec<f64>,
    velocity: Vec<f64>,
    phase: f64,
    /// The highest bar of the last while, and the loudest sound.
    top: f64,
    loud: f64,
    /// Seconds since the music stopped.
    quiet: f64,
    /// The part of a pixel the waterfall still has to move.
    left: f64,
    at: Option<std::time::Instant>,
    stars: Vec<[f64; 3]>,
    particles: Vec<[f64; 6]>,
    more: more::More,
    /// The skin's own analyser colours, for "Classic bars".
    pub skin: Option<skin::VisColors>,
    tint: tint::Tint,
}
impl Visual {
    /// `k` is the time since the last picture, in thirtieths of a second.
    fn step(&mut self, new: &[f64], fall: f64, k: f64) {
        let n = new.len();
        if self.bars.len() != n {
            self.bars = vec![0.; n];
            self.peaks = vec![0.; n];
            self.velocity = vec![0.; n];
        }
        // Quiet songs fill the picture too.
        let top = new.iter().copied().fold(0., f64::max);
        self.top = top.max(self.top - 0.003 * k).clamp(0.5, 1.);
        let up = 1. - (-1.6 * k).exp();
        for i in 0..n {
            // (the difference between loud and soft is what makes them dance)
            let v = (new[i] * 0.97 / self.top).min(1.).powf(1.7);
            let bar = self.bars[i];
            self.bars[i] = if v > bar { bar + (v - bar) * up } else { v.max(bar - fall * k) };
            if self.bars[i] >= self.peaks[i] {
                self.peaks[i] = self.bars[i];
                self.velocity[i] = -0.012;
            } else {
                self.velocity[i] += 0.0016 * k;
                self.peaks[i] = (self.peaks[i] - self.velocity[i].max(0.) * k).max(self.bars[i]);
            }
        }
    }
    /// The wave itself: `n` points of it and the one that closes the ring. It starts where the
    /// wave goes up, so that a tone stands still.
    fn trace(&mut self, sound: &[f32], n: usize, more: usize, soft: usize, k: f64) -> Vec<f64> {
        const LONG: usize = 1100;
        let before = LONG / 5;
        if sound.len() < scope::SPAN {
            return vec![0.; n + more + 1];
        }
        let calm = |i: usize| sound[i - 12..i + 12].iter().sum::<f32>();
        let start = (before + 12..scope::SPAN - LONG * 5 / 4)
            .find(|i| calm(*i) <= 0. && calm(*i + 1) > 0.)
            .unwrap_or(before + 12);
        // (as loud as it is once it is smoothed)
        let top = sound.chunks_exact(soft).map(|c| c.iter().sum::<f32>().abs()).fold(0., f32::max);
        let top = top as f64 / soft as f64;
        self.loud = top.max(self.loud - 0.01 * k).clamp(0.06, 1.);
        let step = LONG as f64 / n as f64;
        let wide = soft.max(step as usize + 1);
        let at = |p: f64| {
            let i = ((start as f64 + p) as usize).min(scope::SPAN - wide);
            sound[i..i + wide].iter().sum::<f32>() as f64 / wide as f64
        };
        (0..=n + more)
            .map(|i| {
                let mut v = at(i as f64 * step);
                // The end of a ring goes over into its start.
                let late = (i as f64 / n as f64 - 0.8) / 0.2;
                if more == 0 && late > 0. {
                    v += (at((i as f64 - n as f64) * step) - v) * late
                }
                (v * 0.9 / self.loud).clamp(-1., 1.)
            })
            .collect()
    }
    /// Nothing moves any more.
    pub(super) fn still(&self) -> bool {
        self.quiet > 2.5
    }
    /// Draw the next picture, `size` pixels large, `past` seconds after the last one.
    fn render(
        &mut self,
        style: usize,
        (sound, rate): (&[f32], u32),
        playing: bool,
        past: f64,
        size: (i32, i32),
    ) -> Result<(), gtk::cairo::Error> {
        let (wide, high) = (size.0.max(8), size.1.max(8));
        #[allow(non_snake_case)]
        let W = H * wide as f64 / high as f64;
        let k = (past * 30.).clamp(0.02, 3.);
        self.quiet = if playing { 0. } else { self.quiet + past.min(0.1) };
        let extra = style.checked_sub(CLASSIC.len());
        let n = [
            52, 87, 87, 32, 58, 64, 32, 65, 65, 43, 64, 32, 32, 32, 32, 32, 32,
        ]
        .get(style)
        .copied()
        .unwrap_or(32);
        // Wider pictures get more bars, not fatter ones.
        let n = match style {
            0..=2 | 6..=10 => ((n as f64 * W / 526.).round() as usize).max(8),
            _ => n,
        };
        let (n, own_fall) = extra.map_or((n, 0.), |i| more::bands(i, W));
        let new = if playing {
            scope::bars(&scope::tones(sound), rate, n)
        } else {
            vec![0.; n]
        };
        self.step(
            &new,
            match style {
                1 | 2 | 5 | 8 => 0.03,
                10 => 0.025,
                _ if extra.is_some() => own_fall,
                11.. => 0.04,
                _ => 0.035,
            },
            k,
        );
        let wave = match style {
            3 | 13 | 14 if !playing => vec![0.; 600],
            3 => self.trace(sound, 263, 1, 8, k),
            13 => self.trace(sound, 240, 0, 14, k),
            14 => self.trace(sound, 480, 36, 40, k),
            _ => vec![],
        };
        let mut b = self.bars.clone();
        if matches!(style, 2 | 10) {
            // One soft line instead of teeth.
            for _ in 0..2 {
                let old = b.clone();
                for i in 0..n {
                    let (l, r) = (old[i.saturating_sub(1)], old[(i + 1).min(n - 1)]);
                    b[i] = (l + 2. * old[i] + r) / 4.
                }
            }
        }
        let b = &b;
        let level = b.iter().sum::<f64>() / n as f64;
        let bass = b.iter().take(4).sum::<f64>() / 4.;
        if playing {
            self.phase += k * match style {
                11 => 0.006 + bass * 0.045 + level * 0.01,
                12 => 0.012 + level * 0.05,
                16 => 0.02 + level * 0.09,
                _ => 0.08,
            };
        }
        let t = self.phase;
        let fits = |f: &ImageSurface| (f.width(), f.height()) == (wide, high);
        let old = self.frame.take().filter(fits);
        let frame = if style == 4 || old.is_none() {
            ImageSurface::create(Format::Rgb24, wide, high)?
        } else {
            old.as_ref().unwrap().clone()
        };
        let c = &Context::new(&frame)?;
        let zoom = high as f64 / H;
        let mut shift = 0.;
        if style == 4 {
            self.left += 4. * zoom * if playing || !self.still() { k } else { 0. };
            shift = self.left.floor();
            self.left -= shift;
            if let Some(prev) = old {
                c.set_source_surface(prev, -shift, 0.)?;
                c.paint()?;
            }
        } else if (11..=15).contains(&style) {
            // (as much in a second, however many pictures that are)
            let rest: f64 = 1. - [0.35, 0.3, 0.28, 0.25, 0.22][style - 11];
            c.set_source_rgba(0., 0., 0., 1. - rest.powf(k));
            c.paint()?;
        } else if extra.is_none() {
            color(
                c,
                match style {
                    0 => 0x050302,
                    1 => 0x121212,
                    3 => 0x020a04,
                    6 if self.skin.is_some() => {
                        let [r, g, b] = self.skin.unwrap()[0].map(u32::from);
                        r << 16 | g << 8 | b
                    }
                    _ => 0x04040a,
                },
            );
            c.paint()?;
        }
        c.scale(zoom, zoom);
        c.set_line_join(gtk::cairo::LineJoin::Round);
        c.set_line_cap(gtk::cairo::LineCap::Round);
        if let Some(i) = extra {
            let now = more::Now {
                w: W,
                bars: b,
                playing,
                k,
                past,
            };
            self.more.draw(i, c, &now)?;
            self.frame = Some(frame);
            return Ok(());
        }
        match style {
            0 | 1 | 7 | 8 => {
                let bw = W / n as f64;
                if style == 0 {
                    gradient(
                        c,
                        &[
                            (0., 0x7a0000),
                            (0.35, 0xe03000),
                            (0.7, 0xff9a00),
                            (1., 0xffe85a),
                        ],
                    )
                }
                if style == 1 {
                    gradient(c, &[(0., 0x3a3a3a), (0.6, 0xb8b8b8), (1., 0xffffff)])
                }
                if style == 8 {
                    gradient(c, &[(0., 0x9024ff), (0.5, 0x21fbff), (1., 0xff169a)])
                }
                for (i, v) in b.iter().enumerate() {
                    let x = i as f64 * bw;
                    if style == 7 {
                        hue(c, i as f64 * 300. / n as f64 + t * 25., 1.);
                    }
                    if style == 8 {
                        let h = (v * 112.).max(2.);
                        rect(c, x, 116. - h, bw - 2., 2. * h)
                    } else {
                        let h = v * 230.;
                        rect(c, x, H - h, bw - if style == 1 { 1. } else { 2. }, h)
                    }
                }
                if style != 8 {
                    color(c, if style == 0 { 0xfff6c8 } else { 0xffffff });
                    for (i, v) in self.peaks.iter().enumerate() {
                        if *v > 0.02 {
                            rect(c, i as f64 * bw, 230. - v * 228., bw - 2., 2.)
                        }
                    }
                }
            }
            2 => {
                for factor in [1., -0.5] {
                    let base = H * 0.66;
                    c.move_to(0., base);
                    for (i, v) in b.iter().enumerate() {
                        c.line_to(i as f64 * W / (n - 1) as f64, base - factor * v * base);
                    }
                    c.line_to(W, base);
                    gradient(
                        c,
                        &[
                            (0., 0x021b23),
                            (0.34, 0x20c0a0),
                            (0.66, 0x60ffe0),
                            (1., 0xffffff),
                        ],
                    );
                    c.fill()?;
                }
                color(c, 0xc8fff0);
                rect(c, 0., H * 0.66, W, 2.);
            }
            3 => {
                color(c, 0x0a2a12);
                for x in (0..W as i32).step_by(32) {
                    rect(c, x as f64, 0., 1., H)
                }
                for y in (20..232).step_by(32) {
                    rect(c, 0., y as f64, W, 1.)
                }
                color(c, 0x63ff91);
                for (i, v) in wave.iter().take(264).enumerate() {
                    c.line_to(i as f64 * W / 263., 116. - v * 110.)
                }
                c.stroke()?;
            }
            4 => {
                let (new, row) = (shift / zoom, H / n as f64);
                for (i, v) in b.iter().enumerate().filter(|_| shift > 0.) {
                    color(c, 0);
                    rect(c, W - new, H - (i + 1) as f64 * row, new, row);
                    hue(c, 255. - v * 255., *v);
                    rect(c, W - new, H - (i + 1) as f64 * row, new, row);
                }
            }
            5 => {
                c.set_line_width(4.);
                for i in 0..64 {
                    let a = t / 9. + i as f64 * TAU / 64.;
                    let v = b[i.min(63 - i) * 2];
                    hue(c, i as f64 * 360. / 64., 1.);
                    for r in [H * 0.2, H * (0.2 + 0.28 * v)] {
                        c.line_to(W / 2. + r * a.cos(), H / 2. + r * a.sin())
                    }
                    c.stroke()?;
                }
            }
            6 | 9 => {
                let led = style == 9;
                let rows = if led { 19 } else { 58 };
                let bw = W / n as f64;
                for (i, v) in b.iter().enumerate() {
                    for j in 0..rows {
                        let f = j as f64 / rows as f64;
                        let lit = f < *v;
                        let peak = j + 1 == (self.peaks[i] * rows as f64).round() as usize;
                        if led {
                            color(
                                c,
                                if !lit && !peak {
                                    0x18201a
                                } else if f > 0.78 {
                                    0xff3a2a
                                } else if f > 0.5 {
                                    0xffd02a
                                } else {
                                    0x3aff5a
                                },
                            );
                            c.arc((i as f64 + 0.5) * W / n as f64, 224. - 12. * j as f64, 4.32, 0., TAU);
                            c.fill()?;
                        } else if lit || peak {
                            let own = |i: usize| {
                                let v = self.skin.as_ref()?.get(i)?;
                                Some((v[0] as u32) << 16 | (v[1] as u32) << 8 | v[2] as u32)
                            };
                            let row = ((1. - f) * 16.) as usize;
                            let own = own(if peak { 23 } else { 2 + row.min(15) });
                            color(
                                c,
                                if let Some(own) = own {
                                    own
                                } else if peak {
                                    0xffffff
                                } else if f > 0.8 {
                                    0xe02000
                                } else if f > 0.55 {
                                    0xe0c000
                                } else {
                                    0x00c000
                                },
                            );
                            rect(c, (i as f64 + 0.12) * bw, 228. - 4. * j as f64, bw * 0.76, 3.)
                        }
                    }
                }
            }
            10 => {
                let colors = [
                    (0., 0xff3a2a),
                    (0.25, 0xffd23a),
                    (0.5, 0x3aff8a),
                    (0.75, 0x20a4ff),
                    (1., 0xc43aff),
                ];
                let step = W / (n - 1) as f64;
                let y = |i: usize| 226. - b[i.min(n - 1)] * 214.;
                let line = || {
                    c.move_to(0., y(0));
                    for i in 0..n - 1 {
                        // Through every point, without corners and without swinging over.
                        let lean = |i: usize| {
                            let (l, m, r) = (y(i.saturating_sub(1)), y(i), y(i + 1));
                            if (m - l) * (r - m) <= 0. { 0. } else { (r - l) / 6. }
                        };
                        let x = i as f64 * step;
                        let (from, to) = (y(i) + lean(i), y(i + 1) - lean(i + 1));
                        c.curve_to(x + step / 3., from, x + step * 2. / 3., to, x + step, y(i + 1));
                    }
                };
                line();
                c.line_to(W, H);
                c.line_to(0., H);
                shade(c, &colors, 0.22);
                c.fill()?;
                for (width, a) in [(9., 0.16), (5., 0.3), (2.4, 1.)] {
                    line();
                    shade(c, &colors, a);
                    c.set_line_width(width);
                    c.stroke()?;
                }
            }
            11 => {
                if self.stars.is_empty() {
                    self.stars = (0..260)
                        .map(|_| [rnd() * 2. - 1., rnd() * 2. - 1., rnd()])
                        .collect();
                }
                for [x, y, z] in &mut self.stars {
                    if playing {
                        *z -= k * (0.006 + bass * 0.045 + level * 0.01);
                    }
                    if *z <= 0.02 || x.abs() > *z || y.abs() > *z {
                        *x = rnd() * 2. - 1.;
                        *y = rnd() * 2. - 1.;
                        *z = 1.;
                    }
                    let near = 1. - *z;
                    c.set_source_rgba(0.78 + 0.22 * near, 0.82 + 0.18 * near, 1., 0.5 + near * 0.5);
                    let sz = (near * 6.8).max(1.);
                    soft(c, W / 2. * (1. + *x / *z), H / 2. * (1. + *y / *z), sz, sz);
                }
            }
            12 => {
                c.set_line_width(2. + 6. * bass);
                for k in 0..14 {
                    let f = ((k as f64 + t * 4.) % 14.) / 14.;
                    let r = f * f * W.hypot(H) / 2.;
                    hue(c, k as f64 * 26. + t * 90., (f * 3.).min(1.));
                    for a in 0..=144usize {
                        let angle = a as f64 / 144. * TAU;
                        let p = a.min(144 - a) as f64 / 72. * (n - 1) as f64;
                        let (i, part) = (p as usize, p.fract());
                        let v = b[i] * (1. - part) + b[(i + 1).min(n - 1)] * part;
                        let radius = r * (1. + v * 0.18 * f);
                        c.line_to(
                            W / 2. + radius * angle.cos() * 1.25,
                            H / 2. + radius * angle.sin(),
                        );
                    }
                    c.stroke()?;
                }
            }
            13 | 14 => {
                hue(c, t * 33., 1.);
                c.set_line_width(2.5);
                if style == 13 {
                    for (i, v) in wave.iter().take(240).enumerate() {
                        let a = i as f64 / 240. * TAU;
                        let r = H * 0.3 * (1. + v * 0.5);
                        c.line_to(W / 2. + r * a.cos(), H / 2. + r * a.sin());
                    }
                    c.close_path();
                } else {
                    for i in 0..480 {
                        let (x, y) = (wave[i], wave[i + 36]);
                        c.line_to(
                            W / 2. + H * 0.46 * (x * t.cos() - y * t.sin()),
                            H / 2. + H * 0.46 * (x * t.sin() + y * t.cos()),
                        );
                    }
                }
                c.stroke()?;
            }
            15 => {
                for (i, v) in b.iter().enumerate() {
                    if playing && *v >= 0.15 && rnd() < *v * k && self.particles.len() < 900 {
                        self.particles.push([
                            (i as f64 + rnd()) / 32. * W,
                            H,
                            (rnd() - 0.5) * 2.4,
                            -(3. + v * 6.5) * 1.35,
                            i as f64 / 32. * 280.,
                            1.,
                        ]);
                    }
                }
                self.particles.retain_mut(|[x, y, vx, vy, col, life]| {
                    *x += *vx * k;
                    *y += *vy * k;
                    *vy += 0.24 * k;
                    *life -= 0.008 * k;
                    if *y > H + 2. || *life <= 0. {
                        return false;
                    }
                    hue(c, *col, *life);
                    soft(c, *x, *y, 3.2, 3.2);
                    true
                });
            }
            _ => {
                let mut data = Vec::with_capacity(96 * 42 * 4);
                for y in 0..42 {
                    for x in 0..96 {
                        let (x, y) = (x as f64, y as f64);
                        let v = (x * 0.11 * (1. + bass * 1.5) + t).sin()
                            + (y * 0.15 - t * 1.3).sin()
                            + ((x + y) * 0.07 + t * 0.7).sin()
                            + ((x - 48.).hypot(y - 21.) * 0.16 - t * 1.7).sin();
                        let ch = |a: f64| {
                            ((128. + 127. * (v * PI + t + a).sin()) * (0.3 + level * 0.7)) as u32
                        };
                        data.extend_from_slice(
                            &(ch(0.) << 16 | ch(2.1) << 8 | ch(4.2)).to_ne_bytes(),
                        );
                    }
                }
                let img = ImageSurface::create_for_data(data, Format::Rgb24, 96, 42, 384)?;
                c.scale(W / 96., H / 42.);
                c.set_source_surface(img, 0., 0.)?;
                // (or the edges fade into the dark)
                c.source().set_extend(gtk::cairo::Extend::Pad);
                c.paint()?;
            }
        }
        self.frame = Some(frame);
        Ok(())
    }
}
impl App {
    /// Whether this window is open and not minimized: only then is it worth drawing.
    pub(super) fn on_show(&self, i: usize) -> bool {
        let small = |w: gtk::gdk::Window| w.state().contains(gtk::gdk::WindowState::ICONIFIED);
        self.views[i].is_mapped() && !self.windows[i].window().is_some_and(small)
    }
    /// Show the next picture of the analyser and the visualizer.
    pub(super) fn draw_bars(self: &Rc<Self>) {
        if self.on_show(0) && self.modern_place(0).is_none() {
            self.views[0].queue_draw()
        }
        self.run_mini();
        self.milk_run();
        // The visualizer has its own pace, that of the screen, for as long as something moves.
        let v = &self.views[5];
        if !self.on_show(5) || self.visual_runs.get() {
            return;
        }
        if !self.visual_plays() && self.fx.borrow().still() {
            return;
        }
        self.visual_runs.set(true);
        let a = Rc::downgrade(self);
        v.add_tick_callback(move |v, _| {
            let Some(a) = a.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if !a.on_show(5) || (!a.visual_plays() && a.fx.borrow().still()) {
                a.visual_runs.set(false);
                return glib::ControlFlow::Break;
            }
            // Only what moves: not the frame around it.
            let (w, h) = (v.width_request(), v.height_request());
            v.queue_draw_area(12, 36, w - 24, h - 76);
            glib::ControlFlow::Continue
        });
    }
    /// The small visualizer goes with the screen as well, until it has come to rest.
    fn run_mini(self: &Rc<Self>) {
        let v = &self.views[0];
        let shown = |a: &App| {
            let p = a.p.borrow();
            a.on_show(0) && !p.shaded && (p.mini_vis != 2 || a.modern_visual())
        };
        if self.mini_runs.get() || !shown(self) || (!self.visual_plays() && self.p.borrow().meter.still()) {
            return;
        }
        self.mini_runs.set(true);
        let a = Rc::downgrade(self);
        let last = Cell::new(std::time::Instant::now());
        v.add_tick_callback(move |v, _| {
            let Some(a) = a.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if !shown(&a) {
                a.mini_runs.set(false);
                return glib::ControlFlow::Break;
            }
            // (bars this small don't get smoother with the 120 pictures a second of some screens)
            if last.get().elapsed().as_secs_f32() < 1. / 75. {
                return glib::ControlFlow::Continue;
            }
            let past = last.replace(std::time::Instant::now()).elapsed().as_secs_f32();
            let still = {
                let mut p = a.p.borrow_mut();
                let sound = p.a.sounding();
                p.meter.step(sound.as_ref().map(|(s, rate)| (&s[..], *rate)), past);
                sound.is_none() && p.meter.still()
            };
            let z = v.width_request() as f64 / 275.;
            let px = |n: f64| (n * z) as i32;
            if !a.modern_dance() {
                v.queue_draw_area(px(23.), px(42.), px(78.), px(20.))
            }
            {
                // (and in a wide playlist, on skins that have a display there)
                let (p, list) = (a.p.borrow(), &a.views[2]);
                let (w, h) = (list.width_request(), list.height_request());
                if !p.classic && list.is_mapped() && skin::paint::small_display(&p.art, w / 2) {
                    list.queue_draw_area(w - 450, h - 76, 150, 76)
                }
            }
            if still && !a.visual_plays() {
                a.mini_runs.set(false);
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }
    /// Sound is coming in.
    pub(super) fn visual_plays(&self) -> bool {
        let fed = self.visual_fed.get().is_some_and(|t| t.elapsed() < Duration::from_millis(400));
        fed && self.p.borrow().state() == State::Playing
    }
    /// Paused: the bars sink to the ground instead of standing still.
    pub(super) fn sink_bars(self: &Rc<Self>) {
        let a = Rc::downgrade(self);
        let mut left = 90;
        glib::timeout_add_local(audio::FRAME, move || {
            let Some(a) = a.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if a.p.borrow().state() != State::Paused
                || left == 0
                || ![0, 5].into_iter().any(|i| a.on_show(i))
            {
                return glib::ControlFlow::Break;
            }
            left -= 1;
            a.draw_bars();
            glib::ControlFlow::Continue
        });
    }
    pub fn set_visual(&self, k: usize) {
        self.visual.set(k % NAMES.len());
        self.fx.replace(Default::default());
        self.views[5].queue_draw();
    }
    pub fn cycle_visual(&self, op: usize) {
        let n = NAMES.len();
        let step = match op {
            0 => n - 1,
            1 => 1,
            _ => 1 + rand::random::<usize>() % (n - 1),
        };
        self.set_visual(self.visual.get() + step);
    }
    /// The next picture of the Visualizer, `w` by `h` large and drawn as fine as `dense` says.
    pub(super) fn visual_in(&self, p: &Player, fx: &RefCell<Visual>, c: &Context, (w, h): (f64, f64), dense: f64) {
        let k = self.visual.get();
        let which = fx;
        let mut fx = fx.borrow_mut();
        fx.skin = p.art.look.vis.filter(|_| !p.classic);
        let playing = p.state() == State::Playing
            && self.visual_fed.get().is_some_and(|t| t.elapsed() < Duration::from_millis(400));
        let (sound, rate) = if playing { p.a.heard() } else { (vec![], 48000) };
        let now = std::time::Instant::now();
        let past = fx.at.replace(now).map_or(1. / 60., |t| (now - t).as_secs_f64());
        let size = ((w * dense) as i32, (h * dense) as i32);
        if fx.render(k, (&sound, rate), playing, past, size).is_err() {
            return;
        }
        let _ = c.save();
        c.scale(1. / dense, 1. / dense);
        let fx = &mut *fx;
        // ("Classic bars" wear the skin's colours by themselves)
        let own = fx.skin.filter(|_| k != 6 && self.cfg.borrow().visual_skin);
        // (in a skin's own window for it they stay on black)
        let ground = std::ptr::eq(which, &self.fx);
        if let Some(frame) = &mut fx.frame {
            let tinted = own.and_then(|vis| fx.tint.over(frame, vis, ground));
            let frame = match tinted {
                Some(t) => c.set_source_surface(t, 0., 0.),
                None => c.set_source_surface(&*frame, 0., 0.),
            };
            if frame.is_ok() {
                let _ = c.paint();
            }
        }
        let _ = c.restore();
    }
    pub fn draw_visual(&self, p: &Player, c: &Context, w: i32, h: i32) {
        if h < 50 {
            return;
        }
        let frame = (!p.classic).then(|| p.art.look.bottom.unwrap_or(14));
        let (spectrum_end, label_y, _) = visual_footer(h, frame);
        // As many pixels as the screen has there, or it gets blurred.
        let dense = self.views[5].scale_factor() as f64;
        let _ = c.save();
        c.translate(12., 36.);
        self.visual_in(
            p,
            &self.fx,
            c,
            ((w - 24) as f64, (spectrum_end - 36) as f64),
            dense,
        );
        let _ = c.restore();
        let bold = gtk::cairo::FontWeight::Bold;
        c.select_font_face("Arial", gtk::cairo::FontSlant::Normal, bold);
        let cfg = self.cfg.borrow();
        let overlay = |line: &str, y: f64| {
            let _ = c.save();
            c.rectangle(12., y - 17., (w - 24) as f64, 23.);
            c.clip();
            c.set_source_rgba(0., 0., 0., 0.75);
            let _ = c.paint();
            let line = skin::Words::new(c, line, 15., true);
            color(c, 0xffffff);
            line.show(c, ((w as f64 - line.width) / 2.).max(16.), y);
            let _ = c.restore();
        };
        if cfg.overlay_lyrics {
            if let Some(line) = self.timing.active_line() {
                overlay(&line, f64::from(spectrum_end - 8))
            }
        }
        if cfg.overlay_comments {
            if let Some(line) = self.comment_at(p.time().0) {
                overlay(&line, 55.)
            }
        }
        if p.classic {
            color(c, 0xababc9)
        } else {
            let [r, g, b] = skin::palette(&p.art).label.map(u32::from);
            color(c, r << 16 | g << 8 | b)
        }
        c.set_font_size(13.);
        let label = NAMES[self.visual.get()].to_uppercase();
        let width = c.text_extents(&label).map(|e| e.width()).unwrap_or(102.);
        c.move_to((w as f64 - width - 16.).max(215.), f64::from(label_y));
        let _ = c.show_text(&label);
    }
}

/// The bottom of the spectrum, the mode name's baseline and the top of the buttons.
pub(super) fn visual_footer(height: i32, frame: Option<i32>) -> (i32, i32, i32) {
    let label = height - (frame.unwrap_or(14) + 2).max(16);
    // Give the 22-pixel buttons two pixels clear of the frame.
    let buttons = height - (frame.unwrap_or(0) + 24).max(34);
    ((buttons - 6).min(label - 13), label, buttons)
}

#[test]
fn visualizer_mode_name_fits_above_the_skin_footer() {
    assert_eq!(visual_footer(310, None), (270, 294, 276));
    for height in [310, 480] {
        let (spectrum, label, _) = visual_footer(height, Some(29));
        assert!(label < height - 29);
        assert!(spectrum <= label - 13);
    }
}

#[test]
fn skin_frame_visualizer_controls_clear_the_bottom_trim() {
    for height in [240, 310, 480] {
        for frame in [14, 21, 29, 38] {
            let (spectrum, _, buttons) = visual_footer(height, Some(frame));
            assert!(buttons + 22 + 2 <= height - frame, "{height}, {frame}, {buttons}");
            assert!(spectrum + 6 <= buttons);
        }
    }
}

#[test]
fn distinct_styles() {
    let mut images = std::collections::HashSet::new();
    let sound: Vec<f32> = (0..scope::SPAN as i32)
        .map(|i| (i as f32 * 0.02).sin() * 0.5 + (i as f32 * 0.31).sin() * 0.2)
        .collect();
    for size in [(526, 232), (1500, 300), (300, 700)] {
        for k in 0..NAMES.len() {
            let mut fx = Visual::default();
            for _ in 0..3 {
                fx.render(k, (&sound, 48000), true, 1. / 60., size).unwrap();
            }
            let mut img = fx.frame.take().unwrap();
            assert_eq!((img.width(), img.height()), size);
            assert!(images.insert(img.data().unwrap().to_vec()), "{}", NAMES[k]);
            // Nothing breaks when the music ends, either.
            for _ in 0..200 {
                fx.render(k, (&[], 48000), false, 1. / 60., size).unwrap();
            }
            assert!(fx.still());
        }
    }
}
#[test]
fn narrow_tall_canvas_never_panics_for_any_style() {
    let sound: Vec<f32> = (0..scope::SPAN as i32)
        .map(|i| (i as f32 * 0.05).sin() * 0.5)
        .collect();
    for k in 0..NAMES.len() {
        let mut fx = Visual::default();
        fx.render(k, (&sound, 48000), true, 1. / 60., (16, 300)).unwrap();
    }
}
/// Plays a real song and keeps a picture of every effect: SORANIX_PICTURES says where.
#[test]
#[ignore = "network; draws pictures"]
fn pictures_of_a_real_song() {
    gst::init().unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut a = audio::Audio::new(true).unwrap();
    let mut t = Track::empty();
    t.uri = rt.block_on(ytm::stream("hWhgrA2dhrk")).unwrap();
    a.load(&t).unwrap();
    let _ = a.player.state(gst::ClockTime::from_seconds(12));
    std::thread::sleep(Duration::from_secs(1));
    assert!(a.seek(0.4));
    std::thread::sleep(Duration::from_secs(2));
    let size = (526, 232);
    let mut fx: Vec<Visual> = (0..NAMES.len()).map(|_| Visual::default()).collect();
    let mut took = vec![0.; NAMES.len()];
    for _ in 0..150 {
        let (sound, rate) = a.heard();
        for (k, fx) in fx.iter_mut().enumerate() {
            let from = std::time::Instant::now();
            fx.render(k, (&sound, rate), true, 1. / 60., size).unwrap();
            took[k] += from.elapsed().as_secs_f64() * 1000. / 150.;
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    for (k, fx) in fx.iter_mut().enumerate() {
        println!("{:<14} {:.2} ms", NAMES[k], took[k]);
        if let Some(dir) = std::env::var_os("SORANIX_PICTURES") {
            // (as plain pixels: blue, green, red and nothing)
            let mut img = fx.frame.take().unwrap();
            std::fs::write(PathBuf::from(dir).join(format!("{k:02}.raw")), &*img.data().unwrap())
                .unwrap();
        }
    }
}
impl App {
    pub(super) fn visual_looks(self: &Rc<Self>) -> gtk::Menu {
        let m = popup::popup();
        for (i, name) in NAMES.iter().enumerate() {
            self.tick(&m, name, i == self.visual.get(), move |a| a.set_visual(i));
        }
        m
    }
    pub fn visual_menu(self: &Rc<Self>) {
        let m = self.visual_looks();
        popup::columns(&m, 3);
        let rows = (NAMES.len() as u32).div_ceil(3);
        let below = |item: &gtk::MenuItem, row: u32| {
            m.attach(item, 0, 3, rows + row, rows + row + 1)
        };
        let line = gtk::SeparatorMenuItem::new();
        below(line.upcast_ref(), 0);
        let auto = gtk::CheckMenuItem::with_label("New look with every song");
        auto.set_active(self.cfg.borrow().visual_auto);
        let a = self.clone();
        auto.connect_activate(move |_| {
            let mut cfg = a.cfg.borrow_mut();
            cfg.visual_auto = !cfg.visual_auto;
        });
        below(auto.upcast_ref(), 1);
        let skinned = !self.p.borrow().classic;
        if skinned {
            let own = gtk::CheckMenuItem::with_label("The skin's colours");
            own.set_active(self.cfg.borrow().visual_skin);
            let a = self.clone();
            own.connect_activate(move |_| {
                let mut cfg = a.cfg.borrow_mut();
                cfg.visual_skin = !cfg.visual_skin;
                drop(cfg);
                a.views[5].queue_draw()
            });
            below(own.upcast_ref(), 2);
        }
        let close = gtk::MenuItem::with_label("Close");
        let a = self.clone();
        close.connect_activate(move |_| a.toggle(5));
        below(&close, 2 + u32::from(skinned));
        popup::show(m)
    }
}
/// Plays real songs of YouTube Music and SoundCloud (too quiet to hear) and looks at the small
/// visualizer in the player as they go on, pause and end. Keeps pictures in SORANIX_PICTURES.
#[test]
#[ignore = "network; needs a sound output"]
fn the_small_visualizer_follows_real_songs() {
    use serde_json::json;
    gst::init().unwrap();
    gtk::init().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let s = services::Services::new(dir.path().to_owned(), dir.path().join("covers")).unwrap();
    let mut songs = vec![catalog::track(YT, "hWhgrA2dhrk").unwrap(), catalog::track(YT, "J7p4bzqLvCw").unwrap()];
    let found = s.rt.block_on(s.dispatch(5, "findPage", vec![json!("phonk"), json!("tracks")])).unwrap();
    songs.extend(services::items(5, &found).into_iter().filter(|t| t.kind == "track").take(2));
    let mut p = Player::for_tests();
    p.vol = 0.;
    p.apply();
    let sheet = gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, 8 * 170, songs.len() as i32 * 160).unwrap();
    let c = Context::new(&sheet).unwrap();
    for (n, mut t) in songs.into_iter().enumerate() {
        t.uri = match s.rt.block_on(s.resolve(&mut t)) {
            Ok(url) => url,
            Err(e) => {
                println!("{} {}: {e}", t.service, t.title);
                continue;
            }
        };
        p.a.load(&t).unwrap();
        let _ = p.a.player.state(gst::ClockTime::from_seconds(12));
        std::thread::sleep(Duration::from_millis(700));
        p.a.seek(0.4);
        let _ = p.a.player.state(gst::ClockTime::from_seconds(12));
        std::thread::sleep(Duration::from_millis(1500));
        let (mut full, mut sum, mut hop, mut silent, mut took) = (0, 0f32, 0f32, 0, 0f64);
        let mut last = p.meter.bars;
        let frames = 240;
        for i in 0..frames {
            let from = std::time::Instant::now();
            let sound = p.a.sounding();
            silent += sound.is_none() as i32;
            p.meter.step(sound.as_ref().map(|(s, r)| (&s[..], *r)), 1. / 60.);
            took += from.elapsed().as_secs_f64() * 1000.;
            full += p.meter.bars.iter().filter(|b| **b > 0.97).count();
            sum += p.meter.bars.iter().sum::<f32>();
            hop += p.meter.bars.iter().zip(&last).map(|(a, b)| (a - b).abs()).sum::<f32>();
            last = p.meter.bars;
            if i % 30 == 0 {
                for (row, (look, classic)) in [(0, true), (1, true), (0, false), (1, false)].into_iter().enumerate() {
                    (p.mini_vis, p.classic) = (look, classic);
                    let _ = c.save();
                    c.translate((i / 30 * 170) as f64, (n * 160 + row * 40) as f64);
                    c.scale(2., 2.);
                    c.translate(-22., -42.);
                    p.mini_spectrum(&c);
                    let _ = c.restore();
                }
            }
            std::thread::sleep(Duration::from_millis(13));
        }
        let all = (frames * 19) as f32;
        println!("{} {}: height {:.2}, at the top {:.1} %, moves {:.3} a picture, {silent} of {frames} without sound, {:.2} ms each",
            t.service, t.title, sum / all, full as f32 * 100. / all, hop / all, took / frames as f64);
        assert!(silent < 12 && sum / all > 0.15 && (full as f32) < all * 0.05);
        p.a.set(State::Paused).unwrap();
        for _ in 0..200 {
            let sound = p.a.sounding();
            assert!(sound.is_none());
            p.meter.step(None, 1. / 60.)
        }
        assert!(p.meter.still());
        p.a.set(State::Null).unwrap();
    }
    if let Some(dir) = std::env::var_os("SORANIX_PICTURES") {
        drop(c);
        let all = gtk::gdk::pixbuf_get_from_surface(&sheet, 0, 0, sheet.width(), sheet.height());
        all.unwrap().savev(PathBuf::from(dir).join("mini.png"), "png", &[]).unwrap()
    }
}
/// Names in many scripts on the player's display.
#[test]
#[ignore = "draws a picture"]
fn names_in_every_script() {
    gst::init().unwrap();
    gtk::init().unwrap();
    let p = Player::for_tests();
    let sheet = gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, 700, 560).unwrap();
    let c = Context::new(&sheet).unwrap();
    c.scale(2., 2.);
    let names = ["6. 目黒将司, LOTUS JUICE - P3 FES (1:29)", "عمرو دياب - تملي معاك", "소녀시대 - 다시 만난 세계", "愛IN𝔸𝕀 - 𝟖𝟖.𝟕 𝑓𝑚 𝕷𝖊𝖆𝖓𝖉𝖊𝖗",
        "SONIC HEROES 🔵🟡🔴 🔥 ❤️ 😂", "Іван2006 — ＦＲＵＴＩＧＥＲ ♫ ★ ♥", "ñandú · ฉันรักเธอ · हिन्दी · עברית", "PLAIN BITMAP TITLE"];
    for (i, name) in names.into_iter().enumerate() {
        c.set_source_rgb(1., 0.6, 0.15);
        skin::display(&c, name, 6, 6 + i as i32 * 14);
        let words = skin::Words::new(&c, name, 14., true);
        words.show(&c, 6., 136. + i as f64 * 18.);
        assert!(words.width > 20.);
    }
    drop(p);
    drop(c);
    if let Some(dir) = std::env::var_os("SORANIX_PICTURES") {
        let all = gtk::gdk::pixbuf_get_from_surface(&sheet, 0, 0, sheet.width(), sheet.height());
        all.unwrap().savev(PathBuf::from(dir).join("names.png"), "png", &[]).unwrap()
    }
}
