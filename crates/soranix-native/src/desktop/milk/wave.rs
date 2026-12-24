//! The wave that every preset has (in eight kinds) and the small lines that show how the picture
//! moves. After Butterchurn (MIT).
use super::{
    names::{Main::*, NOW},
    run::{soften, Now, ACROSS, DOWN},
    sound::POINTS,
};
use std::f64::consts::PI;

/// Points of one or two lines, and how strong they are.
struct Kind {
    lines: [Vec<[f64; 2]>; 2],
    strong: f64,
}
/// What is drawn: the lines and their colour.
pub struct Drawn {
    pub lines: Vec<Vec<[f32; 2]>>,
    pub color: [f32; 4],
}
fn value(v: &[f64], name: &str) -> f64 {
    NOW.iter().position(|n| *n == name).map_or(0., |i| v[i])
}
fn mode(v: f64) -> usize {
    if v.is_finite() { (v.floor() as i64 % 8).max(0) as usize } else { 0 }
}
/// `v`: the values of the picture. `old`: the kind of wave of the preset before and how far the
/// change is, from 0 to 1.
pub fn wave(v: &[f64], sound: &[f32; POINTS], now: &Now, old: Option<(f64, f64)>) -> Option<Drawn> {
    let loud = now.loud.iter().sum::<f64>() / 3.;
    if v[wave_a].is_nan() || v[wave_a] <= 0.001 || loud < -0.01 {
        return None;
    }
    let new_mode = mode(v[wave_mode]);
    let kind = kind(new_mode, v, sound, now, loud);
    let (mut lines, mut strong) = (kind.lines, kind.strong);
    if let Some((old, progress)) = old.map(|o| (mode(o.0), o.1)).filter(|o| o.0 != new_mode) {
        let share = 0.5 - 0.5 * (progress * PI).cos();
        let old = self::kind(old, v, sound, now, loud);
        strong = share * strong + (1. - share) * old.strong;
        // A second line of the new one comes out of the second half of an old single line; a
        // second old one fades into nothing.
        let two = !lines[1].is_empty();
        let whole = lines[0].len() + lines[1].len();
        let from = &old.lines[0];
        for (n, line) in lines.iter_mut().enumerate() {
            let before = n * if two { whole / 2 } else { 0 };
            for (i, p) in line.iter_mut().enumerate() {
                let at = (i + before) as f64 * (from.len() - 1) as f64 / whole.max(1) as f64;
                let (k, t) = (at as usize, at.fract());
                let next = from[(k + 1).min(from.len() - 1)];
                for side in 0..2 {
                    let o = from[k][side] * (1. - t) + next[side] * t;
                    p[side] = p[side] * share + o * (1. - share)
                }
            }
        }
    }
    let mut color = [v[wave_r], v[wave_g], v[wave_b]].map(|c| c.clamp(0., 1.));
    let most = color.iter().copied().fold(0., f64::max);
    if v[wave_brighten] != 0. && most > 0.01 {
        color = color.map(|c| c / most)
    }
    let [r, g, b] = color.map(|c| c as f32);
    let down = |line: Vec<[f64; 2]>| {
        let line: Vec<_> = line.into_iter().map(|[x, y]| [x as f32, -y as f32]).collect();
        soften(&line)
    };
    let lines = lines.into_iter().filter(|l| !l.is_empty()).map(down).collect();
    Some(Drawn { lines, color: [r, g, b, strong as f32] })
}
fn kind(mode: usize, v: &[f64], sound: &[f32; POINTS], now: &Now, loud: f64) -> Kind {
    let (ax, ay) = now.size.aspect();
    let wide = now.size.w;
    let time = now.time;
    let (mx, my) = (v[wave_x] * 2. - 1., v[wave_y] * 2. - 1.);
    let scale = v[wave_scale] / 128.;
    let mut last = 0.;
    let s: Vec<f64> = sound
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let p = *p as f64 * scale;
            last = if i == 0 { p } else { p * (1. - v[wave_smoothing]) + last * v[wave_smoothing] };
            last
        })
        .collect();
    let n = s.len();
    let mut odd = v[wave_mystery];
    if matches!(mode, 0 | 1 | 4) && !(-1. ..=1.).contains(&odd) {
        odd = odd * 0.5 + 0.5;
        odd = (odd - odd.floor()).abs() * 2. - 1.
    }
    let by_width = |small, middle, large| match wide {
        ..1024 => small,
        1024..2048 => middle,
        _ => large,
    };
    let high = value(v, "treb");
    let mut strong = v[wave_a]
        * match mode {
            1 => 1.25,
            2 | 5 => by_width(0.09, 0.11, 0.13),
            3 => by_width(0.15, 0.22, 0.33) * 1.3 * high * high,
            _ => 1.,
        };
    if v[modwavealphabyvolume] > 0. {
        strong *= (loud - v[modwavealphastart]) / (v[modwavealphaend] - v[modwavealphastart])
    }
    let strong = if strong.is_nan() { 0. } else { strong.clamp(0., 1.) };
    let mut two = vec![];
    let line: Vec<[f64; 2]> = match mode {
        // A ring
        0 => {
            let n = n / 2 + 1;
            let from = (s.len() - n) / 2;
            let mut ring: Vec<_> = (0..n - 1)
                .map(|i| {
                    let mut r = 0.5 + 0.4 * s[i + from] + odd;
                    // (its end goes softly over into its beginning)
                    let tenth = n as f64 * 0.1;
                    if (i as f64) < tenth {
                        let m = 0.5 - 0.5 * (i as f64 / tenth * PI).cos();
                        r = (1. - m) * (0.5 + 0.4 * s[(i + n + from).min(s.len() - 1)] + odd) + r * m
                    }
                    let (sin, cos) = (i as f64 / (n - 1) as f64 * 2. * PI + time * 0.2).sin_cos();
                    [r * cos * ay + mx, r * sin * ax + my]
                })
                .collect();
            ring.push(ring[0]);
            ring
        }
        // A knot around the middle
        1 => (0..n / 2)
            .map(|i| {
                let r = 0.53 + 0.43 * s[i] + odd;
                let (sin, cos) = (s[i + 32] * 0.5 * PI + time * 2.3).sin_cos();
                [r * cos * ay + mx, r * sin * ax + my]
            })
            .collect(),
        // The sound against itself a moment later
        2 | 3 => (0..n).map(|i| [s[i] * ay + mx, s[(i + 32) % n] * ax + my]).collect(),
        // From left to right, with a swing
        4 => {
            let n = n.min((wide as usize / 3).max(1));
            let from = (s.len() - n) / 2;
            let w1 = 0.45 + 0.5 * (odd * 0.5 + 0.5);
            let w2 = 1. - w1;
            let mut out: Vec<[f64; 2]> = Vec::with_capacity(n);
            for i in 0..n {
                let mut x = 2. * i as f64 / n as f64 + (mx - 1.) + s[(i + 25 + from) % s.len()] * 0.44;
                let mut y = s[i + from] * 0.47 + my;
                if let [.., [x2, y2], [x1, y1]] = out[..] {
                    x = x * w2 + w1 * (x1 * 2. - x2);
                    y = y * w2 + w1 * (y1 * 2. - y2)
                }
                out.push([x, y])
            }
            out
        }
        5 => {
            let (sin, cos) = (time * 0.3).sin_cos();
            (0..n)
                .map(|i| {
                    let (a, b) = (s[i], s[(i + 32) % n]);
                    let (x, y) = (a * b * 2., a * a - b * b);
                    [(x * cos - y * sin) * (ay + mx), (x * sin + y * cos) * (ax + my)]
                })
                .collect()
        }
        // One line at an angle, or two
        _ => {
            let n = (n / 2).min((wide as usize / 3).max(1));
            let from = (s.len() - n) / 2;
            let ends = ends(PI * 0.5 * odd, mx);
            let step = [0, 1].map(|k| (ends[1][k] - ends[0][k]) / n as f64);
            let (sin, cos) = (step[1].atan2(step[0]) + PI * 0.5).sin_cos();
            let line = |apart: f64| -> Vec<[f64; 2]> {
                (0..n)
                    .map(|i| {
                        let far = 0.25 * s[i + from] + apart;
                        let at = |k: usize| ends[0][k] + step[k] * i as f64;
                        [at(0) + cos * far, at(1) + sin * far]
                    })
                    .collect()
            };
            if mode == 6 {
                line(0.)
            } else {
                let apart = (my * 0.5 + 0.5).powi(2);
                two = line(-apart);
                line(apart)
            }
        }
    };
    Kind { lines: [line, two], strong }
}
/// Where a line at this angle leaves the picture.
fn ends(angle: f64, shift: f64) -> [[f64; 2]; 2] {
    let (up, right) = angle.sin_cos();
    let (py, px) = (angle + PI * 0.5).sin_cos();
    let mut e = [-3., 3.].map(|far| [shift * px + right * far, shift * py + up * far]);
    for i in 0..2 {
        for (side, edge) in [(0, 1.1), (0, -1.1), (1, 1.1), (1, -1.1f64)] {
            let (this, other) = (e[i], e[1 - i]);
            if this[side] * edge.signum() > 1.1 {
                let t = (edge - other[side]) / (this[side] - other[side]);
                e[i] = [0, 1].map(|k| other[k] + (this[k] - other[k]) * t)
            }
        }
    }
    e
}
/// Short lines from where the picture is to where it was, in pairs.
pub fn motion(v: &[f64], mesh: &[[f32; 2]], width: i32) -> Vec<[f32; 2]> {
    let mut out = vec![];
    let count = |v: f64, most: f64| {
        let n = v.floor();
        if n > most { (most, 0.) } else { (n, v - n) }
    };
    let ((nx, off_x), (ny, off_y)) = (count(v[mv_x], 64.), count(v[mv_y], 48.));
    if !(v[mv_a] > 0.001 && nx > 0. && ny > 0.) {
        return out;
    }
    let least = 1. / width as f64;
    for j in 0..ny as usize {
        let y = (j as f64 + 0.25) / (ny + off_y + 0.25 - 1.) - v[mv_dy];
        for i in 0..nx as usize {
            let x = (i as f64 + 0.25) / (nx + off_x + 0.25 - 1.) + v[mv_dx];
            if !(y > 0.0001 && y < 0.9999 && x > 0.0001 && x < 0.9999) {
                continue;
            }
            let (gx, gy) = (x * ACROSS as f64, y * DOWN as f64);
            let (kx, ky) = (gx as usize, gy as usize);
            let (tx, ty) = (gx.fract(), gy.fract());
            let at = |x: usize, y: usize, k: usize| mesh[y * (ACROSS + 1) + x][k] as f64;
            let from = [0, 1].map(|k| {
                (at(kx, ky, k) * (1. - tx) + at(kx + 1, ky, k) * tx) * (1. - ty)
                    + (at(kx, ky + 1, k) * (1. - tx) + at(kx + 1, ky + 1, k) * tx) * ty
            });
            let (mut far_x, mut far_y) = ((from[0] - x) * v[mv_l], (1. - from[1] - y) * v[mv_l]);
            let far = far_x.hypot(far_y);
            if far <= 1e-8 {
                (far_x, far_y) = (least, least)
            } else if far < least {
                (far_x, far_y) = (far_x * least / far, far_y * least / far)
            }
            let place = |x: f64, y: f64| [(2. * x - 1.) as f32, (2. * y - 1.) as f32];
            out.push(place(x, y));
            out.push(place(x + far_x, y + far_y))
        }
    }
    out
}
