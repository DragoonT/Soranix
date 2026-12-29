//! 25 more looks for the visualizer, each as the original draws it (its viz-more.js). They get the
//! picture to draw on, `w` units wide and `H` high, and keep what they need from one picture to
//! the next in `More`. `k`: thirtieths of a second since the last picture.
use super::{rnd, skin, H};
use gtk::cairo::{Context, Error, LineCap, LineJoin, LinearGradient, Operator, RadialGradient};
use std::f64::consts::{PI, TAU};

pub const NAMES: [&str; 25] = [
    "Spiral",
    "Double helix",
    "Ridge lines",
    "Retro grid",
    "Honeycomb",
    "Kaleidoscope",
    "Bubbles",
    "Digital rain",
    "Fireworks",
    "Lightning",
    "Northern lights",
    "Flower",
    "Orbits",
    "VU needles",
    "Ripples",
    "City skyline",
    "Piano keys",
    "3D bars",
    "Constellation",
    "Lissajous",
    "Snowfall",
    "Heart",
    "Radar",
    "Mosaic",
    "Ribbons",
];
/// One pixel of the original's drawings, in units.
const D: f64 = 2.;
type Done = Result<(), Error>;

/// How many bars a look needs, and how fast they fall.
pub fn bands(i: usize, w: f64) -> (usize, f64) {
    match i {
        0 => (96, 0.03),
        1 => (((w / (9. * D)) as usize).max(20), 0.03),
        2 => (64, 0.05),
        4 | 22 | 23 => (32, 0.03),
        6 => (24, 0.04),
        7 => (((w / LETTER).ceil() as usize).max(4), 0.03),
        13 => (32, 0.05),
        15 => (((w / (13. * D)) as usize).clamp(12, 40), 0.02),
        16 => ((w / (11. * D)).round().clamp(14., 42.) as usize, 0.05),
        17 => (((w / (14. * D)) as usize).clamp(8, 32), 0.03),
        _ => (32, 0.04),
    }
}
const LETTER: f64 = 8. * D;

#[derive(Default)]
struct Bit {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    /// Its size, colour or band.
    v: f64,
    life: f64,
}
#[derive(Default)]
pub struct More {
    /// How wide the last picture was: at another width everything begins anew.
    w: f64,
    /// Moves on with the music.
    t: f64,
    /// Seconds.
    clock: f64,
    /// The bass of the last while, and how long no beat may come.
    usual: f64,
    rest: f64,
    /// Thirtieths of a second that wait for a whole step.
    due: f64,
    bits: Vec<Bit>,
    rows: Vec<Vec<f64>>,
    some: Vec<f64>,
}
/// What a picture is made from.
pub struct Now<'a> {
    pub w: f64,
    pub bars: &'a [f64],
    pub playing: bool,
    pub k: f64,
    pub past: f64,
}

fn between(a: f64, b: f64) -> f64 {
    b + rnd() * (a - b)
}
fn ink(c: &Context, n: u32, a: f64) {
    let part = |by: u32| f64::from(n >> by & 255) / 255.;
    c.set_source_rgba(part(16), part(8), part(0), a)
}
/// Hue in degrees, the rest from 0 to 1.
fn rgb(h: f64, s: f64, l: f64) -> [f64; 3] {
    let a = s * l.min(1. - l);
    [0., 8., 4.].map(|n| {
        let k = (n + h / 30.).rem_euclid(12.);
        l - a * (k - 3.).min(9. - k).clamp(-1., 1.)
    })
}
fn hsl(c: &Context, h: f64, s: f64, l: f64, a: f64) {
    let [r, g, b] = rgb(h, s, l.clamp(0., 1.));
    c.set_source_rgba(r, g, b, a.clamp(0., 1.))
}
fn wipe(c: &Context, n: u32, a: f64) -> Done {
    ink(c, n, a);
    c.paint()
}
/// Colours from one height to another.
fn fall(c: &Context, y0: f64, y1: f64, stops: &[(f64, u32)]) -> Done {
    let g = LinearGradient::new(0., y0, 0., y1);
    for &(at, n) in stops {
        let part = |by: u32| f64::from(n >> by & 255) / 255.;
        g.add_color_stop_rgb(at, part(16), part(8), part(0))
    }
    c.set_source(&g)
}
fn bar(c: &Context, x: f64, y: f64, w: f64, h: f64) -> Done {
    c.rectangle(x, y, w, h);
    c.fill()
}
fn dot(c: &Context, x: f64, y: f64, r: f64) -> Done {
    c.new_path();
    c.arc(x, y, r.max(0.), 0., TAU);
    c.fill()
}
fn path(c: &Context, points: impl IntoIterator<Item = (f64, f64)>) {
    c.new_path();
    for (x, y) in points {
        c.line_to(x, y)
    }
}
fn shape(c: &Context, points: impl IntoIterator<Item = (f64, f64)>) -> Done {
    path(c, points);
    c.close_path();
    c.fill()
}
fn line(c: &Context, points: impl IntoIterator<Item = (f64, f64)>) -> Done {
    path(c, points);
    c.stroke()
}

impl More {
    pub fn draw(&mut self, i: usize, c: &Context, now: &Now) -> Done {
        let fresh = self.w != now.w;
        if fresh {
            *self = More {
                w: now.w,
                ..Default::default()
            };
            wipe(c, 0, 1.)?
        }
        self.clock += now.past.min(0.1);
        c.set_line_cap(LineCap::Butt);
        c.set_line_join(LineJoin::Miter);
        let b = now.bars;
        let level = b.iter().sum::<f64>() / b.len() as f64;
        let bass = b.iter().take(4).sum::<f64>() / 4.;
        // Looks that move on with the music: slowly, and faster the louder it is.
        let (slow, loud, by) = match i {
            1 => (0.02, 0.06, b[2]),
            3 => (0.006, 0.02, level),
            5 => (0.008, 0.03, level),
            10 => (0.008, 0.02, level),
            11 | 19 => (0.006, 0.02, level),
            12 | 24 => (0.01, 0.03, level),
            _ => (0., 0., 0.),
        };
        if now.playing {
            self.t += (slow + by * loud) * now.k
        }
        match i {
            0 => self.spiral(c, now),
            1 => self.helix(c, now),
            2 => self.ridges(c, now),
            3 => self.retro(c, now, level, bass),
            4 => honey(c, now),
            5 => self.kaleido(c, now),
            6 => self.bubbles(c, now),
            7 => self.rain(c, now),
            8 => self.works(c, now, level, bass),
            9 => self.bolt(c, now, level, bass),
            10 => self.aurora(c, now, level),
            11 => self.flower(c, now, bass),
            12 => self.orbits(c, now, bass),
            13 => self.needles(c, now),
            14 => self.ripples(c, now, level, bass),
            15 => self.city(c, now),
            16 => piano(c, now),
            17 => blocks(c, now),
            18 => self.web(c, now, level, bass),
            19 => self.lissa(c, now, level, bass),
            20 => self.snow(c, now, level, bass),
            21 => heart(c, now, level, bass),
            22 => self.radar(c, now),
            23 => self.mosaic(c, now),
            _ => self.ribbons(c, now),
        }
    }
    /// Once for each beat: the bass jumps well over what it usually is.
    fn beat(&mut self, now: &Now, bass: f64) -> bool {
        let usual = if self.usual == 0. { bass } else { self.usual };
        self.usual = usual + (bass - usual) * (1. - 0.92f64.powf(now.k));
        self.rest -= now.k;
        let hit = now.playing && self.rest <= 0. && bass > 0.25 && bass > usual * 1.12;
        if hit {
            self.rest = 9.
        }
        hit
    }
    fn spiral(&self, c: &Context, now: &Now) -> Done {
        wipe(c, 0x05030c, 1.)?;
        let (w, n) = (now.w, now.bars.len() as f64);
        let (big, turn) = (w.min(H) * 0.47, self.clock / 5.);
        let wide = (w / H).clamp(1., 1.4);
        for (i, v) in now.bars.iter().enumerate() {
            let f = i as f64 / n;
            let (a, r) = (turn + f * TAU * 3., big * (0.08 + f * 0.92));
            hsl(c, f * 300. + turn * 40., 0.9, 0.35 + v * 0.4, 1.);
            let size = (0.8 + v * 5.5) * D * (0.5 + f * 0.7);
            dot(c, w / 2. + a.cos() * r * wide, H / 2. + a.sin() * r, size)?
        }
        Ok(())
    }
    fn helix(&self, c: &Context, now: &Now) -> Done {
        wipe(c, 0x020812, 1.)?;
        let n = now.bars.len() as f64;
        for (i, v) in now.bars.iter().enumerate() {
            let x = (i as f64 + 0.5) / n * now.w;
            let a = i as f64 * 0.35 + self.t * 2.;
            let high = a.sin() * H * (0.12 + v * 0.32);
            let (y1, y2) = (H / 2. + high, H / 2. - high);
            ink(c, 0x78aadc, 0.15 + v * 0.4);
            c.set_line_width(D);
            line(c, [(x, y1), (x, y2)])?;
            for (y, near, color) in [(y1, a.cos(), 0x50dcff), (y2, -a.cos(), 0xff5aaa)] {
                ink(c, color, 0.55 + near * 0.4);
                dot(c, x, y, (2. + near * 0.9) * D)?
            }
        }
        Ok(())
    }
    /// The last moments of the spectrum, one line behind the other.
    fn ridges(&mut self, c: &Context, now: &Now) -> Done {
        const ROWS: usize = 22;
        self.due += now.k;
        if self.due >= 3. || self.rows.is_empty() {
            self.due %= 3.;
            self.rows.insert(0, now.bars.to_vec());
            self.rows.truncate(ROWS)
        }
        wipe(c, 0, 1.)?;
        c.set_line_width(D);
        c.set_line_join(LineJoin::Round);
        for (r, row) in self.rows.iter().enumerate().rev() {
            let (n, back) = (row.len(), r as f64 / ROWS as f64);
            let (y, wide) = (H * (0.94 - back * 0.68), now.w * (0.86 - back * 0.3));
            path(
                c,
                (0..n).map(|i| {
                    let at = i as f64 / (n - 1) as f64;
                    let side = (at - 0.5).abs() * 2.;
                    let v = row[((side * n as f64 * 0.9) as usize).min(n - 1)];
                    let v = v * (1. - side).powf(1.3);
                    ((now.w - wide) / 2. + at * wide, y - v * H * 0.34)
                }),
            );
            ink(c, 0, 1.);
            c.fill_preserve()?;
            ink(c, 0xffffff, 1. - back * 0.75);
            c.stroke()?
        }
        Ok(())
    }
    fn retro(&self, c: &Context, now: &Now, level: f64, bass: f64) -> Done {
        let (w, sky) = (now.w, (H * 0.55).round());
        fall(
            c,
            0.,
            sky,
            &[(0., 0x12002e), (0.7, 0x5a0f6b), (1., 0xff4f8b)],
        )?;
        bar(c, 0., 0., w, sky)?;
        let r = (w * 0.2).min(sky * 0.62) * (1. + bass * 0.12);
        let sun = sky - r * 0.25;
        c.save()?;
        c.rectangle(0., 0., w, sky);
        c.clip();
        fall(
            c,
            sun - r,
            sun + r,
            &[(0., 0xffe66a), (0.6, 0xff7a5a), (1., 0xff2f8e)],
        )?;
        dot(c, w / 2., sun, r)?;
        ink(c, 0x7a1a72, 1.);
        for i in 0..5 {
            let i = f64::from(i);
            let high = (r * (0.025 + i * 0.012)).max(1.);
            bar(c, w / 2. - r, sun + r * (i * 0.17 - 0.12), r * 2., high)?
        }
        ink(c, 0x16052e, 1.);
        for i in 0..32usize {
            let v = now.bars[if i < 16 { 15 - i } else { i - 16 }];
            let h = v * sky * 0.4 * (i as f64 - 15.5).abs() / 16.;
            super::rect(c, i as f64 / 32. * w, sky - h, w / 32. + 0.5, h)
        }
        c.restore()?;
        ink(c, 0x0b0218, 1.);
        bar(c, 0., sky, w, H - sky)?;
        ink(c, 0xff46c8, 0.55 + level * 0.45);
        c.set_line_width(D);
        for i in -14..=14 {
            let i = f64::from(i);
            line(
                c,
                [(w / 2. + i * w * 0.035, sky), (w / 2. + i * w * 0.24, H)],
            )?
        }
        for i in 0..10 {
            let f = ((f64::from(i) + self.t * 6.) % 10.) / 10.;
            let y = sky + f.powf(2.4) * (H - sky);
            line(c, [(0., y), (w, y)])?
        }
        Ok(())
    }
    fn kaleido(&self, c: &Context, now: &Now) -> Done {
        const SIDES: u32 = 12;
        wipe(c, 0, 1. - 0.88f64.powf(now.k))?;
        let (t, big) = (self.t, now.w.hypot(H) / 2.);
        for side in 0..SIDES {
            c.save()?;
            c.translate(now.w / 2., H / 2.);
            c.rotate(f64::from(side) * TAU / f64::from(SIDES) + t * 0.4);
            if side % 2 == 1 {
                c.scale(1., -1.)
            }
            for i in 0..7usize {
                let (v, f) = (now.bars[i * 4], i as f64);
                let r = big * ((f / 7. + t * 0.5) % 1.);
                let y = (t * 1.7 + f).sin() * 0.25 * r;
                hsl(c, f * 50. + t * 90., 0.95, 0.6, v * 0.8);
                shape(
                    c,
                    [
                        (r, y),
                        (r + (4. + v * 26.) * D, y + v * 12. * D),
                        (r + v * 10. * D, y + (3. + v * 18.) * D),
                    ],
                )?
            }
            c.restore()?
        }
        Ok(())
    }
    fn bubbles(&mut self, c: &Context, now: &Now) -> Done {
        fall(c, 0., H, &[(0., 0x06263c), (1., 0x010a14)])?;
        c.paint()?;
        for (i, v) in now.bars.iter().enumerate() {
            if now.playing && self.bits.len() < 160 && rnd() < v * 0.14 * now.k {
                self.bits.push(Bit {
                    x: (i as f64 + rnd()) / 24. * now.w,
                    y: H + 8. * D,
                    v: (2. + v * between(9., 3.)) * D,
                    vy: between(1., 0.4),
                    vx: rnd() * TAU,
                    ..Default::default()
                })
            }
        }
        c.set_line_width(0.8 * D);
        for b in &mut self.bits {
            b.y -= (0.5 + b.vy) * H / 130. * now.k;
            b.vx += 0.05 * now.k;
            let x = b.x + b.vx.sin() * 3. * D;
            c.new_path();
            c.arc(x, b.y, b.v, 0., TAU);
            ink(c, 0x78dcff, 0.12);
            c.fill_preserve()?;
            ink(c, 0xaaf0ff, 0.65);
            c.stroke()?;
            ink(c, 0xffffff, 0.7);
            dot(c, x - b.v * 0.35, b.y - b.v * 0.35, b.v * 0.18)?
        }
        self.bits.retain(|b| b.y > -b.v);
        Ok(())
    }
    fn rain(&mut self, c: &Context, now: &Now) -> Done {
        if self.some.len() != now.bars.len() {
            self.some = now.bars.iter().map(|_| rnd() * H).collect()
        }
        // (letters on letters would only be a smear: thirty steps a second)
        self.due += now.k;
        if self.due < 1. || !now.playing {
            return Ok(());
        }
        self.due = (self.due - 1.).min(1.);
        wipe(c, 0x000600, 0.13)?;
        for (i, (y, v)) in self.some.iter_mut().zip(now.bars).enumerate() {
            match *v > 0.55 {
                true => ink(c, 0xd8ffd8, 1.),
                false => hsl(c, 130., 1., 0.22 + v * 0.45, 1.),
            }
            let letter = char::from_u32(0x30a0 + (rnd() * 90.) as u32).unwrap_or('ア');
            let mut own = [0; 4];
            let words = skin::Words::new(c, letter.encode_utf8(&mut own), LETTER, true);
            words.show(c, i as f64 * LETTER, *y);
            *y += LETTER * (0.15 + v * 0.9);
            if *y > H + LETTER {
                *y = -rnd() * H * 0.3
            }
        }
        Ok(())
    }
    fn works(&mut self, c: &Context, now: &Now, level: f64, bass: f64) -> Done {
        wipe(c, 0x000006, 1. - 0.8f64.powf(now.k))?;
        if self.beat(now, bass) {
            let (x, y) = (
                between(now.w * 0.88, now.w * 0.12),
                between(H * 0.6, H * 0.12),
            );
            let (color, n) = (rnd() * 360., 40 + (level * 50.).round() as usize);
            let speed = now.w.min(H) / 70. * (0.7 + bass);
            for i in 0..n {
                let a = i as f64 / n as f64 * TAU;
                let s = speed * between(1., 0.35);
                self.bits.push(Bit {
                    x,
                    y,
                    vx: a.cos() * s,
                    vy: a.sin() * s,
                    v: color + rnd() * 40.,
                    life: 1.,
                })
            }
            let over = self.bits.len().saturating_sub(700);
            self.bits.drain(..over);
        }
        let slower = 0.97f64.powf(now.k);
        for b in &mut self.bits {
            b.x += b.vx * now.k;
            b.y += b.vy * now.k;
            b.vx *= slower;
            b.vy = b.vy * slower + H / 5500. * now.k;
            b.life -= 0.016 * now.k;
            hsl(c, b.v, 1., 0.5 + b.life * 0.3, b.life);
            bar(c, b.x, b.y, 1.5 * D, 1.5 * D)?
        }
        self.bits.retain(|b| b.life > 0.);
        Ok(())
    }
    fn bolt(&mut self, c: &Context, now: &Now, level: f64, bass: f64) -> Done {
        wipe(c, 0x02030e, 1. - 0.7f64.powf(now.k))?;
        let hit = self.beat(now, bass);
        if hit {
            wipe(c, 0x96aaff, 0.08 + bass * 0.12)?
        }
        let n = match hit {
            _ if !now.playing => 0,
            true => 3,
            false => usize::from(rnd() < level * 0.5 * now.k),
        };
        // Its light: the same line wider and weaker.
        let flash = |points: &[(f64, f64)], wide: f64| -> Done {
            for (more, a) in [(9., 0.08), (5., 0.14), (2., 0.25)] {
                ink(c, 0x7a9cff, a);
                c.set_line_width(wide + more * D);
                line(c, points.iter().copied())?
            }
            ink(c, 0xe6ecff, 1.);
            c.set_line_width(wide);
            line(c, points.iter().copied())
        };
        c.set_line_join(LineJoin::Round);
        for _ in 0..n {
            let (mut x, mut y) = (rnd() * now.w, 0.);
            let mut points = vec![(x, y)];
            while y < H * if hit { 1. } else { 0.6 } {
                y += between(H * 0.12, H * 0.04);
                x += between(now.w * 0.05, -now.w * 0.05);
                points.push((x, y))
            }
            flash(&points, if hit { 2. * D } else { D })?;
            let side = if rnd() < 0.5 { -1. } else { 1. };
            let mut at = points[points.len() / 2];
            let mut branch = vec![at];
            for _ in 0..4 {
                at = (at.0 + side * rnd() * now.w * 0.05, at.1 + rnd() * H * 0.08);
                branch.push(at)
            }
            flash(&branch, 0.8 * D)?
        }
        Ok(())
    }
    fn aurora(&self, c: &Context, now: &Now, level: f64) -> Done {
        fall(c, 0., H, &[(0., 0x020614), (1., 0x061a20)])?;
        c.paint()?;
        const STEP: f64 = 3. * D;
        let t = self.t;
        c.set_operator(Operator::Add);
        for (hue, late, y0) in [(150., 0., 0.62), (175., 2.1, 0.5), (285., 4.2, 0.42)] {
            let [r, g, b] = rgb(hue, 0.9, 0.55);
            for i in 0..(now.w / STEP).ceil() as usize {
                let x = i as f64 * STEP;
                let f = x / now.w;
                let y = y0 + 0.1 * (f * 5. + t * 2. + late).sin();
                let y = H * (y + 0.05 * (f * 13. - t * 3. + late).sin());
                let h = H * (0.12 + now.bars[(f * 24.) as usize] * 0.5);
                let light = LinearGradient::new(0., y - h, 0., y);
                light.add_color_stop_rgba(0., r, g, b, 0.);
                light.add_color_stop_rgba(1., r, g, b, 0.16 + level * 0.4);
                c.set_source(&light)?;
                super::rect(c, x, y - h, STEP, h)
            }
        }
        c.set_operator(Operator::Over);
        Ok(())
    }
    fn flower(&self, c: &Context, now: &Now, bass: f64) -> Done {
        wipe(c, 0x0a0410, 1.)?;
        let (b, m) = (now.bars, now.w.min(H) * 0.46);
        for ring in (1..=4usize).rev() {
            let f = ring as f64;
            let petals = 5 + ring;
            let r = m * f / 4. * (0.6 + b[ring * 3] * 0.45);
            let side = r * 0.34;
            for i in 0..petals {
                c.save()?;
                c.translate(now.w / 2., H / 2.);
                let turn = if ring % 2 == 1 { self.t } else { -self.t };
                c.rotate(i as f64 / petals as f64 * TAU + turn);
                let light = 0.38 + b[(i * 2 + ring) % 24] * 0.3;
                hsl(c, 320. + f * 28. + self.t * 30., 0.85, light, 0.72);
                let (near, far) = (r / 3., r * 2. / 3.);
                let high = side * 2. / 3.;
                c.new_path();
                c.move_to(0., 0.);
                c.curve_to(near, -high, far, -high, r, 0.);
                c.curve_to(far, high, near, high, 0., 0.);
                c.fill()?;
                c.restore()?
            }
        }
        ink(c, 0xffe27a, 1.);
        dot(c, now.w / 2., H / 2., m * (0.07 + bass * 0.07))
    }
    fn orbits(&self, c: &Context, now: &Now, bass: f64) -> Done {
        wipe(c, 0x000008, 1. - 0.84f64.powf(now.k))?;
        let (x, y) = (now.w / 2., H / 2.);
        let (wide, m) = ((now.w / H).clamp(1., 1.8), now.w.min(H) * 0.46);
        for i in 0..9usize {
            let (f, v) = (i as f64, now.bars[i * 3]);
            let r = m * (0.2 + f / 9. * 0.8);
            let a = self.t * (3.2 - f * 0.28) + f * 1.9;
            hsl(c, f * 40., 0.9, 0.45 + v * 0.3, 1.);
            dot(
                c,
                x + a.cos() * r * wide,
                y + a.sin() * r,
                (1.4 + v * 6.) * D,
            )?
        }
        let sun = m * (0.08 + bass * 0.1);
        let g = RadialGradient::new(x, y, 0., x, y, sun * 2.);
        g.add_color_stop_rgba(0., 1., 0.965, 0.753, 1.);
        g.add_color_stop_rgba(0.5, 1., 0.69, 0.125, 1.);
        g.add_color_stop_rgba(1., 1., 0.47, 0., 0.);
        c.set_source(&g)?;
        dot(c, x, y, sun * 2.)
    }
    /// Two old needle meters: the low half of the sound and the high half.
    fn needles(&mut self, c: &Context, now: &Now) -> Done {
        wipe(c, 0x17120c, 1.)?;
        self.some.resize(2, 0.);
        let beside = now.w > H * 1.3;
        let (w, h) = if beside {
            (now.w / 2., H)
        } else {
            (now.w, H / 2.)
        };
        for (i, name) in ["LOW", "HIGH"].into_iter().enumerate() {
            let half = &now.bars[i * 16..i * 16 + 16];
            let to = (half.iter().sum::<f64>() / 16. * 1.45).min(1.);
            self.some[i] += (to - self.some[i]) * (1. - 0.78f64.powf(now.k));
            let (x0, y0) = if beside {
                (i as f64 * w, 0.)
            } else {
                (0., i as f64 * h)
            };
            let (x, y) = (x0 + w / 2., y0 + h * 1.02);
            let r = (w * 0.52).min(h * 0.78);
            let edge = 5. * D;
            c.save()?;
            c.rectangle(x0 + edge, y0 + edge, w - 2. * edge, h - 2. * edge);
            c.clip();
            fall(c, y0, y0 + h, &[(0., 0xffefc0), (1., 0xe2b765)])?;
            c.paint()?;
            let at = |f: f64| -PI / 2. + (f - 0.5) * 1.75;
            let ray = |f: f64, from: f64, to: f64| {
                let (s, co) = at(f).sin_cos();
                line(
                    c,
                    [
                        (x + co * r * from, y + s * r * from),
                        (x + co * r * to, y + s * r * to),
                    ],
                )
            };
            c.set_line_width(D);
            for n in 0..=20 {
                ink(c, if n > 14 { 0xc02010 } else { 0x2a2015 }, 1.);
                ray(f64::from(n) / 20., if n % 5 > 0 { 0.94 } else { 0.88 }, 1.)?
            }
            ink(c, 0xc02010, 1.);
            c.set_line_width(2. * D);
            c.new_path();
            c.arc(x, y, r, at(0.72), at(1.));
            c.stroke()?;
            ink(c, 0x2a2015, 1.);
            let words = skin::Words::new(c, name, 8. * D, true);
            words.show(c, x - words.width / 2., y - r * 0.42);
            ink(c, 0x101010, 1.);
            c.set_line_width(1.4 * D);
            ray(self.some[i], 0., 0.97)?;
            c.restore()?
        }
        Ok(())
    }
    fn ripples(&mut self, c: &Context, now: &Now, level: f64, bass: f64) -> Done {
        fall(c, 0., H, &[(0., 0x04263a), (1., 0x021018)])?;
        c.paint()?;
        if self.beat(now, bass) || (now.playing && rnd() < level * 0.06 * now.k) {
            self.bits.push(Bit {
                x: rnd() * now.w,
                y: rnd() * H,
                v: 0.4 + bass * 0.6,
                ..Default::default()
            })
        }
        let big = now.w.max(H) * 0.45;
        c.set_line_width(1.4 * D);
        for b in &mut self.bits {
            b.life += big / 90. * now.k;
            for ring in 0..3 {
                let ring = f64::from(ring);
                let r = b.life - ring * 7. * D;
                if r > 0. {
                    c.save()?;
                    c.translate(b.x, b.y);
                    c.scale(1., 0.55);
                    c.new_path();
                    c.arc(0., 0., r, 0., TAU);
                    c.restore()?;
                    let a = (1. - b.life / big) * b.v * (1. - ring * 0.3);
                    ink(c, 0x96e6ff, a.max(0.));
                    c.stroke()?
                }
            }
        }
        self.bits.retain(|b| b.life < big);
        Ok(())
    }
    fn city(&mut self, c: &Context, now: &Now) -> Done {
        const S: f64 = 2. * D;
        let n = now.bars.len();
        if self.some.len() != n * 60 {
            self.some = (0..n * 60).map(|_| rnd()).collect()
        }
        fall(c, 0., H, &[(0., 0x070a24), (0.7, 0x2a1f56), (1., 0x6a3560)])?;
        c.paint()?;
        ink(c, 0xf4f0d0, 1.);
        dot(c, now.w * 0.84, H * 0.2, now.w.min(H) * 0.07)?;
        let each = now.w / n as f64;
        for (i, v) in now.bars.iter().enumerate() {
            let h = (H * (0.12 + self.some[i] * 0.16 + v * 0.62)).round();
            let (x, w) = ((i as f64 * each).round(), each.ceil() - D);
            ink(c, if i % 2 == 1 { 0x0b0d1c } else { 0x11142a }, 1.);
            super::rect(c, x, H - h, w, h);
            let mut k = 0;
            let mut y = H - h + 2. * S;
            while y < H - S {
                let mut q = x + S;
                while q < x + w - S {
                    let lit = self.some[(i * 37 + k) % self.some.len()];
                    if lit > 0.45 {
                        ink(c, if lit > 0.93 { 0x8fd8ff } else { 0xffd36a }, 1.);
                        super::rect(c, q.round(), y, S, S)
                    }
                    q += 2.5 * S;
                    k += 1
                }
                y += 3. * S
            }
        }
        Ok(())
    }
    fn web(&mut self, c: &Context, now: &Now, level: f64, bass: f64) -> Done {
        if self.bits.is_empty() {
            let some = |i| Bit {
                x: rnd() * now.w,
                y: rnd() * H,
                vx: between(1., -1.),
                vy: between(1., -1.),
                v: f64::from(i % 28),
                life: 1.,
            };
            self.bits = (0..56).map(some).collect()
        }
        wipe(c, 0x030612, 1.)?;
        let speed = if now.playing {
            (0.15 + level * 2.4) * D * now.k
        } else {
            0.
        };
        for b in &mut self.bits {
            for (at, v, end) in [(&mut b.x, &mut b.vx, now.w), (&mut b.y, &mut b.vy, H)] {
                *at += *v * speed;
                if *at < 0. || *at > end {
                    *v = -*v;
                    *at = at.clamp(0., end)
                }
            }
        }
        let near = now.w.min(H) * (0.28 + bass * 0.22);
        c.set_line_width(0.7 * D);
        for (i, p) in self.bits.iter().enumerate() {
            for q in &self.bits[i + 1..] {
                let far = (p.x - q.x).hypot(p.y - q.y);
                if far < near {
                    ink(c, 0x6eaaff, (1. - far / near) * (0.2 + level));
                    line(c, [(p.x, p.y), (q.x, q.y)])?
                }
            }
            let v = now.bars[p.v as usize];
            hsl(c, 200. + p.v * 4., 1., 0.6 + v * 0.35, 1.);
            dot(c, p.x, p.y, (1. + v * 3.5) * D)?
        }
        Ok(())
    }
    fn lissa(&self, c: &Context, now: &Now, level: f64, bass: f64) -> Done {
        wipe(c, 0x04000a, 1. - 0.86f64.powf(now.k))?;
        let (a, b) = (3. + (bass * 2.).round(), 2. + (now.bars[12] * 3.).round());
        let big = 0.46 * (0.3 + level * 0.7);
        hsl(c, self.t * 140., 1., 0.65, 1.);
        c.set_line_width(1.3 * D);
        c.set_line_join(LineJoin::Round);
        line(
            c,
            (0..=260).map(|i| {
                let p = f64::from(i) / 260. * TAU;
                let x = (a * p + self.t * 3.).sin() * now.w * big;
                (now.w / 2. + x, H / 2. + (b * p).sin() * H * big)
            }),
        )
    }
    fn snow(&mut self, c: &Context, now: &Now, level: f64, bass: f64) -> Done {
        fall(c, 0., H, &[(0., 0x0a1830), (1., 0x2c4a70)])?;
        c.paint()?;
        if self.bits.is_empty() {
            let flake = |_| Bit {
                x: rnd() * now.w,
                y: rnd() * H,
                v: between(1., 0.25),
                vx: rnd() * TAU,
                ..Default::default()
            };
            self.bits = (0..170).map(flake).collect()
        }
        let wind = (self.clock / 3.).sin() * (0.4 + bass * 3.) * D;
        for b in &mut self.bits {
            if now.playing {
                b.vx += 0.03 * now.k;
                b.y += (0.3 + level * 2.6) * b.v * D * now.k;
                b.x += (wind * b.v + b.vx.sin() * 0.3 * D) * now.k
            }
            if b.y > H {
                (b.x, b.y) = (rnd() * now.w, -2.)
            }
            b.x = b.x.rem_euclid(now.w);
            ink(c, 0xffffff, 0.35 + b.v * 0.6);
            dot(c, b.x, b.y, (0.6 + b.v * 1.5 + bass * b.v) * D)?
        }
        ink(c, 0xeef6ff, 1.);
        let hill = |(i, v): (usize, &f64)| (i as f64 / 31. * now.w, H - H * (0.04 + v * 0.22));
        let hills = now.bars.iter().enumerate().map(hill);
        shape(c, [(0., H)].into_iter().chain(hills).chain([(now.w, H)]))
    }
    fn radar(&mut self, c: &Context, now: &Now) -> Done {
        let (x, y, r) = (now.w / 2., H / 2., now.w.min(H) * 0.47);
        wipe(c, 0x010a04, 1.)?;
        ink(c, 0x0c4a22, 1.);
        c.set_line_width(0.8 * D);
        for ring in 1..=4 {
            c.new_path();
            c.arc(x, y, r * f64::from(ring) / 4., 0., TAU);
            c.stroke()?
        }
        line(c, [(x - r, y), (x + r, y)])?;
        line(c, [(x, y - r), (x, y + r)])?;
        if now.playing {
            self.t += 0.035 * now.k;
            for (i, v) in now.bars.iter().enumerate().step_by(2) {
                if *v > 0.4 && rnd() < v * 0.35 * now.k {
                    self.bits.push(Bit {
                        x: self.t,
                        y: r * (0.1 + i as f64 / 32. * 0.88),
                        v: *v,
                        life: 1.,
                        ..Default::default()
                    })
                }
            }
        }
        for part in 0..26 {
            let part = f64::from(part);
            ink(c, 0x3cff78, 0.16 * (1. - part / 26.));
            c.new_path();
            c.move_to(x, y);
            c.arc(x, y, r, self.t - (part + 1.) * 0.03, self.t - part * 0.03);
            c.fill()?
        }
        for b in &mut self.bits {
            b.life -= 0.008 * now.k;
            ink(c, 0x96ffaa, b.life.max(0.));
            dot(
                c,
                x + b.x.cos() * b.y,
                y + b.x.sin() * b.y,
                (1. + b.v * 2.4) * D,
            )?
        }
        self.bits.retain(|b| b.life > 0.);
        Ok(())
    }
    fn mosaic(&mut self, c: &Context, now: &Now) -> Done {
        let s = (now.w.min(H) / 9.).round().max(8.);
        let (cols, rows) = ((now.w / s).ceil() as usize, (H / s).ceil() as usize);
        if self.bits.len() != cols * rows {
            let tile = |_| Bit {
                v: (rnd() * 32.).floor(),
                x: rnd() * 50.,
                ..Default::default()
            };
            self.bits = (0..cols * rows).map(tile).collect()
        }
        wipe(c, 0, 1.)?;
        let hue = self.clock * 1000. / 60.;
        for (i, b) in self.bits.iter_mut().enumerate() {
            let v = now.bars[(b.v as usize).min(31)];
            if now.playing && rnd() < 0.004 * now.k {
                b.v = (rnd() * 32.).floor()
            }
            hsl(c, hue + b.x + b.v * 4., 0.8, 0.08 + v * 0.55, 1.);
            super::rect(
                c,
                (i % cols) as f64 * s,
                (i / cols) as f64 * s,
                s - D,
                s - D,
            )
        }
        Ok(())
    }
    fn ribbons(&self, c: &Context, now: &Now) -> Done {
        const N: u32 = 48;
        wipe(c, 0x07040f, 1.)?;
        let t = self.t;
        c.set_operator(Operator::Add);
        for ribbon in 0..5usize {
            let (k, v) = (ribbon as f64, now.bars[ribbon * 5]);
            let y = |f: f64, side: f64| {
                let wave = (f * (3. + k * 0.7) + t * (1.4 + k * 0.3) + k).sin();
                let thick = side * (2. + v * 16.) * D * (f * 4. + t * 2. + k * 2.).sin();
                H / 2. + wave * H * (0.12 + v * 0.3) + thick
            };
            let at = |i: u32, side: f64| {
                let f = f64::from(i) / f64::from(N);
                (f * now.w, y(f * 3., side))
            };
            hsl(c, k * 62. + t * 40., 0.9, 0.58, 0.5);
            let back = (0..=N).rev().map(|i| at(i, -1.));
            shape(c, (0..=N).map(|i| at(i, 1.)).chain(back))?
        }
        c.set_operator(Operator::Over);
        Ok(())
    }
}
fn honey(c: &Context, now: &Now) -> Done {
    wipe(c, 0x0c0700, 1.)?;
    let r = (now.w.min(H) / 11.).max(5. * D);
    let (dx, dy) = (r * 1.74, r * 1.5);
    let far = (now.w / 2.).hypot(H / 2.);
    for row in 0..=(H / dy).ceil() as usize {
        for col in 0..=(now.w / dx).ceil() as usize {
            let odd = if row % 2 == 1 { dx / 2. } else { 0. };
            let (x, y) = (col as f64 * dx + odd, row as f64 * dy);
            let away = (x - now.w / 2.).hypot((y - H / 2.) * 1.4) / far;
            let v = now.bars[((away * 26.) as usize).min(31)];
            hsl(c, 24. + v * 28., 1., 0.06 + v * 0.52, 1.);
            shape(
                c,
                (0..6).map(|side| {
                    let a = TAU / 12. + f64::from(side) * TAU / 6.;
                    (x + a.cos() * r * 0.9, y + a.sin() * r * 0.9)
                }),
            )?
        }
    }
    Ok(())
}
fn piano(c: &Context, now: &Now) -> Done {
    let (n, top) = (now.bars.len(), (H * 0.55).round());
    let each = now.w / n as f64;
    wipe(c, 0x08080e, 1.)?;
    for (i, v) in now.bars.iter().enumerate() {
        let (x, hue) = (i as f64 * each, i as f64 / n as f64 * 300.);
        if *v > 0.03 {
            let [r, g, b] = rgb(hue, 0.95, 0.6);
            let light = LinearGradient::new(0., top, 0., top - v * top);
            light.add_color_stop_rgba(0., r, g, b, 0.95);
            light.add_color_stop_rgba(1., r, g, b, 0.);
            c.set_source(&light)?;
            bar(c, x + 1., top - v * top, each - 2., v * top)?
        }
        match *v > 0.35 {
            true => hsl(c, hue, 0.95, 0.92 - v * 0.3, 1.),
            false => ink(c, 0xf2f2ea, 1.),
        }
        bar(c, x, top, each - D * 0.7, H - top)?
    }
    for i in (0..n - 1).filter(|i| !matches!(i % 7, 2 | 6)) {
        match (now.bars[i] + now.bars[i + 1]) / 2. > 0.45 {
            true => hsl(c, i as f64 / n as f64 * 300., 0.8, 0.45, 1.),
            false => ink(c, 0x101014, 1.),
        }
        bar(
            c,
            (i as f64 + 0.68) * each,
            top,
            each * 0.6,
            (H - top) * 0.6,
        )?
    }
    Ok(())
}
fn blocks(c: &Context, now: &Now) -> Done {
    fall(c, 0., H, &[(0., 0x10141f), (1., 0x04060a)])?;
    c.paint()?;
    let n = now.bars.len() as f64;
    let s = now.w / (n + 1.);
    let (w, z, low) = (s * 0.62, s * 0.3, H - 4. * D);
    for (i, v) in now.bars.iter().enumerate() {
        let x = s * 0.5 + i as f64 * s;
        let h = (v * (H - z - 10. * D)).max(2. * D);
        let (y, hue) = (low - h, 190. + i as f64 / n * 150.);
        hsl(c, hue, 0.75, 0.48, 1.);
        bar(c, x, y, w, h)?;
        hsl(c, hue, 0.75, 0.28, 1.);
        shape(
            c,
            [
                (x + w, y),
                (x + w + z, y - z),
                (x + w + z, low - z),
                (x + w, low),
            ],
        )?;
        hsl(c, hue, 0.85, 0.68, 1.);
        shape(c, [(x, y), (x + z, y - z), (x + w + z, y - z), (x + w, y)])?
    }
    Ok(())
}
fn heart(c: &Context, now: &Now, level: f64, bass: f64) -> Done {
    wipe(c, 0x12020a, 1.)?;
    let m = now.w.min(H) * 0.026 * (0.8 + bass * 0.45);
    let outline = |big: f64, moves: bool| {
        path(
            c,
            (0..=90i32).map(|i| {
                let p = f64::from(i) / 90. * TAU;
                let v = now.bars[(f64::from((i - 45).abs()) / 45. * 24.) as usize];
                let r = big * if moves { 1. + v * 0.22 } else { 1. } * m;
                let x = 16. * p.sin().powi(3);
                let y = 13. * p.cos() - 5. * (2. * p).cos() - 2. * (3. * p).cos() - (4. * p).cos();
                (now.w / 2. + x * r, H / 2. - (y + 2.) * r)
            }),
        );
        c.close_path()
    };
    c.set_line_width(1.4 * D);
    for ring in (1..=3).rev() {
        let ring = f64::from(ring);
        outline(1. + ring * 0.16 + level * ring * 0.2, true);
        ink(c, 0xff5082, 0.5 - ring * 0.12);
        c.stroke()?
    }
    outline(0.95, false);
    fall(c, H * 0.2, H * 0.85, &[(0., 0xff7aa0), (1., 0xc0103c)])?;
    c.fill()
}
#[test]
fn hues_are_those_of_css() {
    let hex = |h, s, l| rgb(h, s, l).map(|v| (v * 255.).round() as u8);
    assert_eq!(hex(0., 1., 0.5), [255, 0, 0]);
    assert_eq!(hex(130., 1., 0.4), [0, 204, 34]);
    assert_eq!(hex(285. + 360., 0.9, 0.55), [192, 37, 244]);
}
