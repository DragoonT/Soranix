//! What happens to the sound between the decoder and the speakers: preamp, equalizer, a limiter
//! and the balance.
//!
//! The bands are Winamp's, at the frequencies the sliders are labelled with. One peaking filter
//! per band, each as wide as the distance to its neighbours. Neighbours overlap, so the gains are
//! solved together until what plays meets every slider at its band's centre.
use std::f64::consts::{LN_2, PI};
use std::sync::{Arc, Mutex};

pub const BANDS: [f64; 10] = [
    70., 180., 320., 600., 1000., 3000., 6000., 12000., 14000., 16000.,
];
pub const LABELS: [&str; 10] = [
    "70", "180", "320", "600", "1K", "3K", "6K", "12K", "14K", "16K",
];
/// Below this a band counts as flat and gets no filter.
const FLAT: f64 = 0.05;
/// The most a single filter may do to meet its slider.
const LIMIT: f64 = 36.;

/// Name and ten bands in dB: Winamp's own in its order, then a few more.
pub const PRESETS: [(&str, [f64; 10]); 25] = [
    (
        "Classical",
        [0., 0., 0., 0., 0., 0., -7.2, -7.2, -7.2, -9.6],
    ),
    ("Club", [0., 0., 8., 5.6, 5.6, 5.6, 3.2, 0., 0., 0.]),
    ("Dance", [9.6, 7.2, 2.4, 0., 0., -5.6, -7.2, -7.2, 0., 0.]),
    (
        "Full Bass",
        [-8., 9.6, 9.6, 5.6, 1.6, -4., -8., -10.4, -11.2, -11.2],
    ),
    (
        "Full Bass & Treble",
        [7.2, 5.6, 0., -7.2, -4.8, 1.6, 8., 11.2, 12., 12.],
    ),
    (
        "Full Treble",
        [-9.6, -9.6, -9.6, -4., 2.4, 11.2, 12., 12., 12., 12.],
    ),
    (
        "Laptop Speakers / Headphones",
        [4.8, 11.2, 5.6, -3.2, -2.4, 1.6, 4.8, 9.6, 12., 12.],
    ),
    (
        "Large Hall",
        [10.4, 10.4, 5.6, 5.6, 0., -4.8, -4.8, -4.8, 0., 0.],
    ),
    ("Live", [-4.8, 0., 4., 5.6, 5.6, 5.6, 4., 2.4, 2.4, 2.4]),
    ("Party", [7.2, 7.2, 0., 0., 0., 0., 0., 0., 7.2, 7.2]),
    ("Pop", [-1.6, 4.8, 7.2, 8., 5.6, 0., -2.4, -2.4, -1.6, -1.6]),
    ("Reggae", [0., 0., 0., -5.6, 0., 6.4, 6.4, 0., 0., 0.]),
    (
        "Rock",
        [8., 4.8, -5.6, -8., -3.2, 4., 8.8, 11.2, 11.2, 11.2],
    ),
    ("Ska", [-2.4, -4.8, -4., 0., 4., 5.6, 8.8, 9.6, 11.2, 9.6]),
    ("Soft", [4.8, 1.6, 0., -2.4, 0., 4., 8., 9.6, 11.2, 12.]),
    (
        "Soft Rock",
        [4., 4., 2.4, 0., -4., -5.6, -3.2, 0., 2.4, 8.8],
    ),
    ("Techno", [8., 5.6, 0., -5.6, -4.8, 0., 8., 9.6, 9.6, 8.8]),
    (
        "Bass Booster",
        [8.8, 7.2, 5.6, 3.2, 0.8, 0., 0., 0., 0., 0.],
    ),
    (
        "Bass Reducer",
        [-8.8, -7.2, -5.6, -3.2, -0.8, 0., 0., 0., 0., 0.],
    ),
    (
        "Treble Booster",
        [0., 0., 0., 0., 0., 0.8, 3.2, 5.6, 7.2, 8.8],
    ),
    (
        "Vocal Booster",
        [-2.4, -4.8, -4.8, 1.6, 5.6, 5.6, 4., 1.6, 0., -2.4],
    ),
    (
        "Small Speakers",
        [-8., -6.4, -4., -1.6, 1.6, 3.2, 4.8, 5.6, 5.6, 5.6],
    ),
    (
        "Spoken Word",
        [-3.2, -0.8, 0., 0.8, 4., 5.6, 4.8, 2.4, 0.8, 0.],
    ),
    ("Loudness", [9.6, 6.4, 0., 0., -2.4, 0., -1.6, 0., 8., 1.6]),
    (
        "Night Listening",
        [-4.8, -3.2, -1.6, 0.8, 2.4, 3.2, 2.4, 0.8, -1.6, -3.2],
    ),
];

/// Whose equalizer a service uses: the name it is kept under, and the one to show.
pub fn home(service: usize) -> (&'static str, &'static str) {
    match service {
        super::catalog::SP => ("spotify", "SPOTIFY"),
        super::catalog::YT => ("ytm", "YOUTUBE MUSIC"),
        5 => ("sc", "SOUNDCLOUD"),
        super::services::YM => ("ym", "YANDEX MUSIC"),
        _ => ("other", "OTHER MUSIC"),
    }
}

/// What the user set.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tone {
    pub on: bool,
    /// Preamp and bands, in dB.
    pub gains: [f64; 11],
    /// -1 (left) to 1 (right).
    pub balance: f64,
    /// The volume that comes after this, so the limiter only works when something would clip.
    pub volume: f64,
}
impl Default for Tone {
    fn default() -> Self {
        Self {
            on: false,
            gains: [0.; 11],
            balance: 0.,
            volume: 1.,
        }
    }
}
pub type Shared = Arc<Mutex<Tone>>;

/// A second-order filter: b0, b1, b2, a1, a2.
type Coeffs = [f64; 5];

/// Each band's width in octaves: half the way to both neighbours.
fn widths() -> [f64; 10] {
    std::array::from_fn(|i| {
        let at = |i: usize| BANDS[i].log2();
        let below = if i > 0 { at(i - 1) } else { at(0) - 3. };
        let above = if i < 9 { at(i + 1) } else { at(9) + 1. };
        (above - below) / 2.
    })
}
fn q_of(hz: f64, width: f64, rate: f64) -> f64 {
    let w = 2. * PI * hz / rate;
    1. / (2. * (LN_2 / 2. * width * w / w.sin()).sinh())
}
/// A peaking filter (Audio EQ Cookbook).
fn peak(hz: f64, q: f64, db: f64, rate: f64) -> Coeffs {
    let a = 10f64.powf(db / 40.);
    let w = 2. * PI * hz / rate;
    let alpha = w.sin() / (2. * q);
    let a0 = 1. + alpha / a;
    [
        (1. + alpha * a) / a0,
        -2. * w.cos() / a0,
        (1. - alpha * a) / a0,
        -2. * w.cos() / a0,
        (1. - alpha / a) / a0,
    ]
}
/// What a filter does at a frequency, in dB.
fn db_at([b0, b1, b2, a1, a2]: Coeffs, hz: f64, rate: f64) -> f64 {
    let w = 2. * PI * hz / rate;
    let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2. * w).cos(), (2. * w).sin());
    let (nr, ni) = (b0 + b1 * c1 + b2 * c2, b1 * s1 + b2 * s2);
    let (dr, di) = (1. + a1 * c1 + a2 * c2, a1 * s1 + a2 * s2);
    10. * ((nr * nr + ni * ni) / (dr * dr + di * di)).log10()
}
/// Solve m·x = r (Gaussian elimination).
fn solve(mut m: Vec<Vec<f64>>, mut r: Vec<f64>) -> Vec<f64> {
    let n = r.len();
    for c in 0..n {
        let p = (c..n)
            .max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs()))
            .unwrap_or(c);
        m.swap(c, p);
        r.swap(c, p);
        if m[c][c].abs() < 1e-12 {
            continue;
        }
        for i in c + 1..n {
            let k = m[i][c] / m[c][c];
            for j in c..n {
                m[i][j] -= k * m[c][j]
            }
            r[i] -= k * r[c];
        }
    }
    let mut x = vec![0.; n];
    for i in (0..n).rev() {
        let rest: f64 = (i + 1..n).map(|j| m[i][j] * x[j]).sum();
        if m[i][i].abs() >= 1e-12 {
            x[i] = (r[i] - rest) / m[i][i]
        }
    }
    x
}
/// The filters that together play the sliders.
fn design(sliders: &[f64], rate: f64) -> Vec<Coeffs> {
    // A band above what this file can hold (22 kHz sampling, say) has nothing to filter.
    let bands: Vec<usize> = (0..10).filter(|&i| BANDS[i] < rate * 0.49).collect();
    let target: Vec<f64> = bands.iter().map(|&i| sliders[i]).collect();
    if target.iter().all(|g| g.abs() <= FLAT) {
        return vec![];
    }
    let wide = widths();
    let make = |j: usize, db: f64| {
        let i = bands[j];
        peak(BANDS[i], q_of(BANDS[i], wide[i], rate), db, rate)
    };
    let n = bands.len();
    let unit: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            (0..n)
                .map(|j| db_at(make(j, 1.), BANDS[bands[i]], rate))
                .collect()
        })
        .collect();
    let mut gains = target.clone();
    let filters = |gains: &[f64]| -> Vec<Coeffs> {
        (0..n)
            .filter(|&j| gains[j].abs() > FLAT)
            .map(|j| make(j, gains[j]))
            .collect()
    };
    for _ in 0..6 {
        let now = filters(&gains);
        let off: Vec<f64> = (0..n)
            .map(|i| {
                now.iter()
                    .map(|&f| db_at(f, BANDS[bands[i]], rate))
                    .sum::<f64>()
                    - target[i]
            })
            .collect();
        if off.iter().all(|v| v.abs() < 0.01) {
            break;
        }
        for (g, step) in gains.iter_mut().zip(solve(unit.clone(), off)) {
            *g = (*g - step).clamp(-LIMIT, LIMIT)
        }
    }
    filters(&gains)
}

/// Works on the samples as they pass. Lives on GStreamer's streaming thread.
#[derive(Default)]
pub struct Filter {
    tone: Tone,
    rate: u32,
    channels: usize,
    bands: Vec<Coeffs>,
    /// Two memories per band and channel.
    memory: Vec<[f64; 2]>,
    /// The loudness the limiter follows.
    level: f64,
}
impl Filter {
    fn prepare(&mut self, tone: Tone, rate: u32, channels: usize) {
        let format = rate != self.rate || channels != self.channels;
        if format || tone.on != self.tone.on || tone.gains[1..] != self.tone.gains[1..] {
            self.bands = if tone.on {
                design(&tone.gains[1..], rate as f64)
            } else {
                vec![]
            };
            let need = self.bands.len() * channels;
            // While a slider is dragged the filters keep what they hold: starting them from
            // silence each time would click.
            if format || need != self.memory.len() {
                self.memory = vec![[0.; 2]; need]
            }
        }
        self.tone = tone;
        self.rate = rate;
        self.channels = channels;
    }
    /// Whether the samples would come out as they went in.
    pub fn idle(&mut self, tone: Tone, rate: u32, channels: usize) -> bool {
        self.prepare(tone, rate, channels);
        self.bands.is_empty() && !(tone.on && tone.gains[0].abs() > FLAT) && tone.balance == 0.
    }
    /// Interleaved samples. Call `idle` first: it takes over the settings.
    pub fn run(&mut self, samples: &mut [f32]) {
        let n = self.channels.max(1);
        let pre = if self.tone.on {
            10f64.powf(self.tone.gains[0] / 20.)
        } else {
            1.
        };
        for (b, &[b0, b1, b2, a1, a2]) in self.bands.iter().enumerate() {
            for ch in 0..n {
                let m = &mut self.memory[b * n + ch];
                for s in samples.iter_mut().skip(ch).step_by(n) {
                    let x = *s as f64;
                    let y = b0 * x + m[0];
                    m[0] = b1 * x - a1 * y + m[1];
                    m[1] = b2 * x - a2 * y;
                    *s = y as f32
                }
                // Numbers close to nothing make a processor slow.
                for v in m {
                    if v.abs() < 1e-20 {
                        *v = 0.
                    }
                }
            }
        }
        // What is boosted past full scale is held just under it instead of crackling.
        let boosted = self.tone.on;
        let ceiling = 10f64.powf(-1. / 20.) / self.tone.volume.max(0.01);
        let per = |seconds: f64| (-1. / (seconds * self.rate as f64)).exp();
        let (rise, fall) = (per(0.002), per(0.08));
        let side = [
            (1. - self.tone.balance).clamp(0., 1.),
            (1. + self.tone.balance).clamp(0., 1.),
        ];
        for frame in samples.chunks_mut(n) {
            let mut gain = pre;
            if boosted {
                let top = frame.iter().fold(0f32, |t, s| t.max(s.abs())) as f64 * pre;
                let k = if top > self.level { rise } else { fall };
                self.level = top + (self.level - top) * k;
                if self.level > ceiling {
                    gain *= (ceiling / self.level).powf(0.95)
                }
            }
            for (ch, s) in frame.iter_mut().enumerate() {
                let lr = if n == 2 { side[ch] } else { 1. };
                *s = (*s as f64 * gain * lr) as f32
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tone(gains: [f64; 11]) -> Tone {
        Tone {
            on: true,
            gains,
            ..Tone::default()
        }
    }
    /// How loud a quiet sine comes out, in dB against how it went in.
    fn measured(t: Tone, hz: f64, rate: u32) -> f64 {
        let mut f = Filter::default();
        let n = rate as usize;
        let mut s: Vec<f32> = (0..n)
            .map(|i| ((2. * PI * hz * i as f64 / rate as f64).sin() * 0.01) as f32)
            .collect();
        let power = |s: &[f32]| s[n / 2..].iter().map(|&v| (v as f64).powi(2)).sum::<f64>();
        let before = power(&s);
        if !f.idle(t, rate, 1) {
            f.run(&mut s)
        }
        10. * (power(&s) / before).log10()
    }
    #[test]
    fn every_band_plays_what_its_slider_says() {
        for (name, bands) in PRESETS {
            let mut gains = [0.; 11];
            gains[1..].copy_from_slice(&bands);
            for (i, hz) in BANDS.into_iter().enumerate() {
                let got = measured(tone(gains), hz, 44100);
                assert!(
                    (got - bands[i]).abs() < 0.6,
                    "{name}, {hz} Hz: slider {} dB, sound {got:.2} dB",
                    bands[i]
                );
            }
        }
    }
    #[test]
    fn flat_and_off_leave_the_sound_alone() {
        let mut f = Filter::default();
        assert!(f.idle(tone([0.; 11]), 44100, 2));
        assert!(f.idle(
            Tone {
                on: false,
                ..tone([12.; 11])
            },
            44100,
            2
        ));
    }
    #[test]
    fn boosts_are_held_under_full_scale() {
        let mut f = Filter::default();
        assert!(!f.idle(tone([12.; 11]), 44100, 2));
        let mut s: Vec<f32> = (0..88200)
            .map(|i| (2. * PI * 440. * (i / 2) as f64 / 44100.).sin() as f32)
            .collect();
        f.run(&mut s);
        let peak = s[4410..].iter().fold(0f32, |t, v| t.max(v.abs()));
        assert!(peak < 1.25 && peak > 0.5, "{peak}");
    }
    #[test]
    fn balance_only_lowers_the_other_side() {
        let mut f = Filter::default();
        let t = Tone {
            balance: 0.5,
            ..Tone::default()
        };
        assert!(!f.idle(t, 48000, 2));
        let mut s = [0.5f32, 0.5];
        f.run(&mut s);
        assert_eq!(s, [0.25, 0.5]);
    }
    #[test]
    fn low_sampling_rates_work() {
        assert!(
            (measured(
                tone([0., 6., 6., 6., 6., 6., 6., 6., 6., 6., 6.]),
                1000.,
                8000
            ) - 6.)
                .abs()
                < 0.6
        );
    }
    /// A Bluetooth headset in a call: 16 kHz, less than the highest band needs.
    #[test]
    fn a_headset_in_a_call_still_plays() {
        for (rate, db) in [(16000, 12.), (16000, -12.), (8000, 12.), (11025, 12.)] {
            for channels in [1, 2] {
                let mut f = Filter::default();
                let mut s: Vec<f32> = (0..rate as usize * channels)
                    .map(|i| {
                        let at = (i / channels) as f64 / rate as f64;
                        ((2. * PI * 440. * at).sin() * 0.1) as f32
                    })
                    .collect();
                assert!(!f.idle(tone([db / 2., db, db, db, db, db, db, db, db, db, db]), rate, channels));
                f.run(&mut s);
                assert!(s.iter().all(|v| v.is_finite()), "{rate} Hz, {db} dB");
                let peak = s[s.len() / 2..].iter().fold(0f32, |t, v| t.max(v.abs()));
                assert!((0.005..1.3).contains(&peak), "{rate} Hz, {db} dB: {peak}");
            }
        }
    }
    #[test]
    fn the_same_filter_keeps_the_sliders_when_the_rate_changes() {
        let mut f = Filter::default();
        let mut gains = [0.; 11];
        gains[5] = 6.;
        gains[8] = 12.;
        let mut low_only = gains;
        low_only[8] = 0.;
        let signal = |rate: u32, channels: usize, hz: f64| {
            (0..rate as usize * channels).map(|i| {
                ((2. * PI * hz * (i / channels) as f64 / rate as f64).sin() * 0.01) as f32
            }).collect::<Vec<_>>()
        };
        for (rate, channels, hz) in [(48000, 2, 12000.), (16000, 1, 1000.), (48000, 2, 12000.)] {
            let mut samples = signal(rate, channels, hz);
            assert!(!f.idle(tone(gains), rate, channels));
            f.run(&mut samples);
            assert!(samples.iter().all(|v| v.is_finite()));
            let peak = samples[samples.len() / 2..].iter().fold(0f32, |p, v| p.max(v.abs()));
            if rate == 16000 {
                let mut reference = Filter::default();
                let mut low = signal(rate, channels, hz);
                assert!(!reference.idle(tone(low_only), rate, channels));
                reference.run(&mut low);
                assert_eq!(samples, low);
                assert!((0.019..0.022).contains(&peak), "{peak}");
            } else {
                // The combined filters can shift the 12 kHz peaks between samples.
                assert!((0.032..0.045).contains(&peak), "{peak}");
            }
        }
    }
}

/// The equalizer as it was set for one song. Versions before this one kept only the sliders.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum SongEq {
    Sliders([f64; 11]),
    Full { on: bool, gains: [f64; 11], at: i64 },
}
impl SongEq {
    pub fn new(on: bool, gains: [f64; 11]) -> Self {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let at = now.map_or(0, |d| d.as_millis() as i64);
        Self::Full { on, gains, at }
    }
    pub fn parts(&self) -> (Option<bool>, [f64; 11]) {
        match *self {
            Self::Sliders(gains) => (None, gains),
            Self::Full { on, gains, .. } => (Some(on), gains),
        }
    }
    fn at(&self) -> i64 {
        match *self {
            Self::Sliders(_) => 0,
            Self::Full { at, .. } => at,
        }
    }
}
/// Keeps the settings of the 500 newest songs.
pub fn remember(all: &mut std::collections::HashMap<String, SongEq>, key: String, eq: SongEq) {
    all.insert(key.clone(), eq);
    while all.len() > 500 {
        let others = all.iter().filter(|(k, _)| **k != key);
        let Some(oldest) = others.min_by_key(|(_, e)| e.at()).map(|(k, _)| k.clone()) else {
            return;
        };
        all.remove(&oldest);
    }
}
#[test]
fn songs_keep_their_own_equalizer() {
    let old: SongEq = serde_json::from_str("[1,2,3,4,5,6,7,8,9,10,11]").unwrap();
    assert_eq!(old.parts().0, None);
    let new = SongEq::new(false, [3.; 11]);
    let again: SongEq = serde_json::from_str(&serde_json::to_string(&new).unwrap()).unwrap();
    assert_eq!(again.parts(), (Some(false), [3.; 11]));
    let mut all = std::collections::HashMap::new();
    all.insert("first".to_string(), old);
    for i in 0..500 {
        remember(&mut all, i.to_string(), new)
    }
    assert_eq!(all.len(), 500);
    assert!(!all.contains_key("first") && all.contains_key("499"));
}
