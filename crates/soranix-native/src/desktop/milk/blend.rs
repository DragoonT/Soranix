//! How one preset turns into the next: which places change first, and values in between.
//! After Butterchurn (MIT).
use super::{
    names::Main::{self, *},
    run::{ACROSS, CORNERS, DOWN},
};
use rand::Rng;
use std::f64::consts::PI;

/// For each corner of the mesh, when it changes: the new preset is seen there as strongly as
/// `a * progress + c` says, held between 0 and 1.
pub struct Pattern(Vec<(f32, f32)>);
impl Pattern {
    /// One of three, thrown by dice: a line that wanders across, spots, or a ring.
    pub fn new(dice: &mut impl Rng, aspect: (f64, f64)) -> Self {
        let (ax, ay) = (aspect.0 as f32, aspect.1 as f32);
        let (band, when): (f32, Vec<f32>) = match dice.gen_range(0..3) {
            0 => {
                let (vy, vx) = dice.gen_range(0f32..6.28).sin_cos();
                let when = corners(|x, y| {
                    let t = (x * ax - 0.5) * vx + (y * ay - 0.5) * vy;
                    t / 2f32.sqrt() + 0.5
                });
                (dice.gen_range(0.1..0.3), when)
            }
            1 => (dice.gen_range(0.12..0.25), spots(dice, ax, ay)),
            _ => {
                let inwards = dice.gen();
                let when = corners(|x, y| {
                    let far = ((x - 0.5) * ax).hypot((y - 0.5) * ay) * 1.41421;
                    if inwards { 1. - far } else { far }
                });
                (0.02 + dice.gen_range(0f32..0.14) + dice.gen_range(0f32..0.34), when)
            }
        };
        Self(when.into_iter().map(|t| ((1. + band) / band, (t - 1.) / band)).collect())
    }
    /// How much of the new preset is seen at a corner: 0 at the start, 1 at the end.
    pub fn at(&self, corner: usize, progress: f64) -> f32 {
        let (a, c) = self.0[corner];
        (a * progress as f32 + c).clamp(0., 1.)
    }
}
fn corners(mut f: impl FnMut(f32, f32) -> f32) -> Vec<f32> {
    let mut out = Vec::with_capacity(CORNERS);
    for y in 0..=DOWN {
        for x in 0..=ACROSS {
            out.push(f(x as f32 / ACROSS as f32, y as f32 / DOWN as f32))
        }
    }
    out
}
/// Spots of every size: each middle is the mean of its corners and a bit of chance.
fn spots(dice: &mut impl Rng, ax: f32, ay: f32) -> Vec<f32> {
    let mut v = vec![0f32; CORNERS];
    let at = |x: usize, y: usize| y * (ACROSS + 1) + x;
    for (x, y) in [(0, 0), (ACROSS, 0), (0, DOWN), (ACROSS, DOWN)] {
        v[at(x, y)] = dice.gen()
    }
    let mut todo = vec![(0, ACROSS, 0, DOWN, 0.25f32)];
    while let Some((x0, x1, y0, y1, far)) = todo.pop() {
        let (mx, my) = ((x0 + x1) / 2, (y0 + y1) / 2);
        let (wide, high) = (x1 - x0 >= 2, y1 - y0 >= 2);
        let mut mean = |v: &mut Vec<f32>, to, of: &[usize], far: f32| {
            let sum: f32 = of.iter().map(|i| v[*i]).sum();
            v[to] = sum / of.len() as f32 + dice.gen_range(-1f32..1.) * far
        };
        if high {
            if x0 == 0 {
                mean(&mut v, at(x0, my), &[at(x0, y0), at(x0, y1)], far * ay)
            }
            mean(&mut v, at(x1, my), &[at(x1, y0), at(x1, y1)], far * ay)
        }
        if wide {
            if y0 == 0 {
                mean(&mut v, at(mx, y0), &[at(x0, y0), at(x1, y0)], far * ax)
            }
            mean(&mut v, at(mx, y1), &[at(x0, y1), at(x1, y1)], far * ax)
        }
        if wide && high {
            mean(&mut v, at(mx, my), &[at(x0, my), at(x1, my), at(mx, y0), at(mx, y1)], far);
            let far = far / 2.;
            todo.extend([(mx, x1, my, y1, far), (x0, mx, my, y1, far), (mx, x1, y0, my, far), (x0, mx, y0, my, far)])
        }
    }
    let low = v.iter().copied().fold(f32::MAX, f32::min);
    let high = v.iter().copied().fold(f32::MIN, f32::max);
    v.iter().map(|t| (t - low) / (high - low).max(1e-6)).collect()
}
/// The values halfway between two presets; `new` may have more behind them, which stay.
pub fn mix(progress: f64, new: &[f64], old: &[f64]) -> Vec<f64> {
    const SOFT: [Main; 37] = [
        decay, wave_a, wave_r, wave_g, wave_b, wave_x, wave_y, wave_mystery, ob_size, ob_r, ob_g, ob_b,
        ob_a, ib_size, ib_r, ib_g, ib_b, ib_a, mv_x, mv_y, mv_dx, mv_dy, mv_l, mv_r, mv_g, mv_b, mv_a,
        echo_zoom, echo_alpha, echo_orient, b1n, b2n, b3n, b1x, b2x, b3x, b1ed,
    ];
    const SUDDEN: [Main; 11] = [
        wave_dots, wave_thick, additivewave, wave_brighten, darken_center, gammaadj, wrap, invert,
        brighten, darken, solarize,
    ];
    let share = 0.5 - 0.5 * (progress * PI).cos();
    let mut out = new.to_vec();
    let v = &mut out[..];
    for at in SOFT {
        v[at] = share * new[at] + (1. - share) * old[at]
    }
    if share < 0.5 {
        for at in SUDDEN {
            v[at] = old[at]
        }
    }
    out
}
#[test]
fn a_blend_begins_with_the_old_one_and_ends_with_the_new_one() {
    use rand::{rngs::StdRng, SeedableRng};
    for seed in 0..40 {
        let p = Pattern::new(&mut StdRng::seed_from_u64(seed), (1., 0.6));
        assert_eq!(p.0.len(), CORNERS);
        for i in 0..CORNERS {
            assert!(p.at(i, 0.) < 1e-4 && p.at(i, 1.) > 0.9999, "seed {seed}, corner {i}")
        }
        let half: f32 = (0..CORNERS).map(|i| p.at(i, 0.5)).sum::<f32>() / CORNERS as f32;
        assert!((0.03..0.97).contains(&half), "seed {seed}: {half}");
    }
}
