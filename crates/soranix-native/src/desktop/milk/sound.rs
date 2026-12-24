//! What a preset hears: the wave, the strength of its tones, and how loud the deep, middle and
//! high ones are against the last seconds. After Butterchurn's audio code (MIT).
use std::f32::consts::TAU;

/// Points of the wave a preset gets.
pub const POINTS: usize = 512;
/// How much sound it listens to at once.
pub const LONG: usize = POINTS * 2;

pub struct Sound {
    /// From -128 to 127, as in MilkDrop. (Soranix hears one channel; both sides get it.)
    pub wave: [f32; POINTS],
    pub tones: [f32; POINTS],
    /// Deep, middle and high: right now, and softer.
    pub now: [f64; 3],
    pub soft: [f64; 3],
    average: [f64; 3],
    long: [f64; 3],
    fft: Fft,
}
impl Default for Sound {
    fn default() -> Self {
        Self {
            wave: [0.; POINTS],
            tones: [0.; POINTS],
            now: [1.; 3],
            soft: [1.; 3],
            average: [1.; 3],
            long: [1.; 3],
            fft: Fft::new(),
        }
    }
}
/// A share that stays per picture at 30 pictures a second, at another pace.
fn paced(rate: f64, fps: f64) -> f64 {
    rate.powf(30. / fps)
}
impl Sound {
    /// Listens to the middle of `sound`. `frame`: how many pictures there were.
    pub fn hear(&mut self, sound: &[f32], rate: u32, fps: f64, frame: u64) {
        let spare = sound.len().saturating_sub(LONG) / 2;
        let mut long = [0f32; LONG];
        for (to, v) in long.iter_mut().zip(&sound[spare..]) {
            *to = if v.is_finite() { (v * 128.).floor().clamp(-128., 127.) } else { 0. }
        }
        for i in 0..POINTS {
            let before = long[(i * 2).saturating_sub(2)];
            self.wave[i] = (0.5 * (long[i * 2] + before)).trunc()
        }
        self.tones = self.fft.tones(&long);
        let width = rate.max(1) as f64 / LONG as f64;
        let place = |hz: f64| ((hz / width).round() - 1.).clamp(0., POINTS as f64 - 1.) as usize;
        let edges = [place(20.), place(320.), place(2800.), place(11025.)];
        let fps = if fps.is_finite() { fps.clamp(15., 144.) } else { 30. };
        for i in 0..3 {
            let v: f64 = self.tones[edges[i]..edges[i + 1]].iter().map(|v| *v as f64).sum();
            let keep = paced(if v > self.average[i] { 0.2 } else { 0.5 }, fps);
            self.average[i] = self.average[i] * keep + v * (1. - keep);
            let keep = paced(if frame < 50 { 0.9 } else { 0.992 }, fps);
            self.long[i] = self.long[i] * keep + v * (1. - keep);
            let quiet = self.long[i] < 0.001;
            self.now[i] = if quiet { 1. } else { v / self.long[i] };
            self.soft[i] = if quiet { 1. } else { self.average[i] / self.long[i] };
        }
    }
}
struct Fft {
    /// Music gets weaker the higher it goes; this makes up for it.
    even: Vec<f32>,
    turn: Vec<(f32, f32)>,
}
impl Fft {
    fn new() -> Self {
        let n = POINTS as f32;
        Self {
            even: (0..POINTS).map(|i| -0.02 * ((n - i as f32) / n).ln()).collect(),
            turn: (0..POINTS)
                .map(|i| {
                    let (s, c) = (-(i as f32) * TAU / LONG as f32).sin_cos();
                    (c, s)
                })
                .collect(),
        }
    }
    fn tones(&self, sound: &[f32; LONG]) -> [f32; POINTS] {
        let bits = LONG.trailing_zeros();
        let mut v = [(0f32, 0f32); LONG];
        for (i, s) in sound.iter().enumerate() {
            v[i.reverse_bits() >> (usize::BITS - bits)].0 = *s
        }
        let mut half = 1;
        while half < LONG {
            for start in (0..LONG).step_by(half * 2) {
                for k in 0..half {
                    let (c, s) = self.turn[k * LONG / (half * 2)];
                    let (a, b) = (v[start + k], v[start + k + half]);
                    let b = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                    v[start + k] = (a.0 + b.0, a.1 + b.1);
                    v[start + k + half] = (a.0 - b.0, a.1 - b.1);
                }
            }
            half *= 2
        }
        std::array::from_fn(|i| self.even[i] * v[i].0.hypot(v[i].1))
    }
}
/// Made-up music for tests: a beat twice a second, a tune and some hiss, then a pause.
#[cfg(test)]
pub fn made_up(frame: u64) -> Vec<f32> {
    let from = frame as f32 / 60.;
    let quiet = (frame / 40) % 4 == 3;
    (0..2048u32)
        .map(|i| {
            let t = from + i as f32 / 48000.;
            let beat = (-(t % 0.5) * 9.).exp() * (t * 55. * TAU).sin();
            let tune = (t * [220., 277., 330., 440.][(t * 4.) as usize % 4] * TAU).sin() * 0.25;
            let hiss = ((i.wrapping_mul(2654435761) >> 16) as f32 / 65536. - 0.5) * 0.25;
            let v = beat * 0.6 + tune + hiss * (0.5 + 0.5 * (t * TAU).sin());
            if quiet { 0. } else { v }
        })
        .collect()
}
