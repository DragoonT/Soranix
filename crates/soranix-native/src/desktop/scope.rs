//! The sound around the moment that is heard, for the visualizer, and how loud its tones are.
use std::collections::VecDeque;

/// Samples of one picture.
pub const SPAN: usize = 2048;
/// The last two seconds that were decoded. They are some way ahead of the speakers.
#[derive(Default)]
pub struct Scope {
    sound: VecDeque<f32>,
    rate: u32,
    /// The place in the song where `sound` ends, in nanoseconds, if it is known.
    end: Option<u64>,
    /// How often sound came.
    count: u64,
}
impl Scope {
    pub fn push(&mut self, at: Option<u64>, rate: u32, sound: impl ExactSizeIterator<Item = f32>) {
        let long = |n: usize| n as u64 * 1_000_000_000 / rate.max(1) as u64;
        // After a jump or in another song, the old sound is of no use.
        let follows = match (self.end, at) {
            (Some(end), Some(at)) => end.abs_diff(at) < 50_000_000,
            (None, None) => true,
            _ => false,
        };
        if rate != self.rate || !follows {
            self.sound.clear()
        }
        self.rate = rate;
        self.count += 1;
        self.end = at.map(|at| at + long(sound.len()));
        self.sound.extend(sound);
        let spare = self.sound.len().saturating_sub(rate as usize * 2);
        self.sound.drain(..spare);
    }
    pub fn clear(&mut self) {
        self.sound.clear();
        self.end = None
    }
    pub fn count(&self) -> u64 {
        self.count
    }
    pub fn end(&self) -> Option<u64> {
        self.end
    }
    pub fn rate(&self) -> u32 {
        self.rate.max(8000)
    }
    /// The sound with the moment `now` in its middle, or the newest there is.
    pub fn around(&self, now: Option<u64>) -> Vec<f32> {
        let len = self.sound.len();
        let back = match (self.end, now) {
            (Some(end), Some(now)) => {
                let ns = end.saturating_sub(now) as u128;
                (ns * self.rate as u128 / 1_000_000_000) as usize
            }
            _ => 0,
        };
        let back = if back > len { 0 } else { back };
        let end = (len - back + SPAN / 2).min(len);
        let from = end.saturating_sub(SPAN);
        let mut out = vec![0.; SPAN - (end - from)];
        out.extend(self.sound.range(from..end));
        out
    }
}

/// How strong each frequency is, 1 for the loudest tone there can be. Item i stands for
/// i * rate / SPAN hertz.
pub fn tones(sound: &[f32]) -> Vec<f32> {
    // (the same for every picture, so it is worked out only once)
    static TABLES: std::sync::OnceLock<(Vec<f32>, Vec<(f32, f32)>)> = std::sync::OnceLock::new();
    let n = SPAN;
    let (soft, turn) = TABLES.get_or_init(|| {
        let part = |i: usize| i as f32 * std::f32::consts::TAU / n as f32;
        let soft = (0..n).map(|i| 0.5 - 0.5 * part(i).cos()).collect();
        let turn = (0..n / 2).map(|i| (-part(i)).sin_cos()).map(|(s, c)| (c, s)).collect();
        (soft, turn)
    });
    let bits = n.trailing_zeros();
    let mut v = vec![(0f32, 0f32); n];
    for (i, (s, soft)) in sound.iter().zip(soft).enumerate() {
        v[i.reverse_bits() >> (usize::BITS - bits)] = (s * soft, 0.);
    }
    let mut half = 1;
    while half < n {
        for both in v.chunks_exact_mut(half * 2) {
            let (first, second) = both.split_at_mut(half);
            let turn = turn.iter().step_by(n / (half * 2));
            for ((a, b), (c, s)) in first.iter_mut().zip(second).zip(turn) {
                let t = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                *b = (a.0 - t.0, a.1 - t.1);
                *a = (a.0 + t.0, a.1 + t.1);
            }
        }
        half *= 2;
    }
    v[..n / 2].iter().map(|(re, im)| re.hypot(*im) * 4. / n as f32).collect()
}
/// `n` bars from the deepest to the highest tones, spaced as the ear hears them.
pub fn bars(tones: &[f32], rate: u32, n: usize) -> Vec<f64> {
    let (low, high) = (45f64, (rate as f64 * 0.45).min(15_000.));
    let edge = |i: f64| low * (high / low).powf(i / n as f64);
    let place = |hz: f64| (hz * SPAN as f64 / rate as f64).clamp(1., tones.len() as f64 - 2.);
    let at = |p: f64| {
        let i = p as usize;
        let f = 0.5 - 0.5 * (p.fract() * std::f64::consts::PI).cos();
        tones[i] as f64 * (1. - f) + tones[i + 1] as f64 * f
    };
    (0..n)
        .map(|i| {
            let (from, mid, to) = (edge(i as f64), edge(i as f64 + 0.5), edge(i as f64 + 1.));
            let whole = place(from).ceil() as usize..place(to).ceil() as usize;
            let top = whole.map(|i| tones[i] as f64).fold(at(place(mid)), f64::max);
            // Music gets weaker the higher it goes; the ear makes up for it, and so does this.
            let db = 20. * (top + 1e-7).log10() + 3. * (mid / 1000.).log2();
            ((db + 58.) / 52.).clamp(0., 1.)
        })
        .collect()
}

#[test]
fn kept_tables_change_nothing() {
    fn before(sound: &[f32]) -> Vec<f32> {
        let n = SPAN;
        let bits = n.trailing_zeros();
        let mut v = vec![(0f32, 0f32); n];
        for (i, s) in sound.iter().take(n).enumerate() {
            let soft = 0.5 - 0.5 * (i as f32 * std::f32::consts::TAU / n as f32).cos();
            v[i.reverse_bits() >> (usize::BITS - bits)] = (s * soft, 0.);
        }
        let turn: Vec<(f32, f32)> = (0..n / 2)
            .map(|i| {
                let (s, c) = (-(i as f32) * std::f32::consts::TAU / n as f32).sin_cos();
                (c, s)
            })
            .collect();
        let mut half = 1;
        while half < n {
            for start in (0..n).step_by(half * 2) {
                for k in 0..half {
                    let (c, s) = turn[k * n / (half * 2)];
                    let (a, b) = (v[start + k], v[start + k + half]);
                    let b = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                    v[start + k] = (a.0 + b.0, a.1 + b.1);
                    v[start + k + half] = (a.0 - b.0, a.1 - b.1);
                }
            }
            half *= 2;
        }
        v[..n / 2].iter().map(|(re, im)| re.hypot(*im) * 4. / n as f32).collect()
    }
    let mut x = 1u32;
    let mut noise = || {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        x as f32 / u32::MAX as f32 * 2. - 1.
    };
    for len in [SPAN, SPAN, 100] {
        let s: Vec<f32> = (0..len).map(|_| noise()).collect();
        assert_eq!(tones(&s), before(&s));
    }
}
#[test]
fn a_tone_stands_where_it_belongs() {
    let rate = 48000;
    for hz in [60., 440., 5000.] {
        let s: Vec<f32> = (0..SPAN)
            .map(|i| (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * 0.5)
            .collect();
        let t = tones(&s);
        let top = t.iter().copied().fold(0., f32::max);
        assert!((0.4..0.52).contains(&top), "{hz}: {top}");
        let b = bars(&t, rate, 60);
        let best = (0..60).max_by(|x, y| b[*x].total_cmp(&b[*y])).unwrap();
        let want = 60. * (hz as f64 / 45.).ln() / (15000f64 / 45.).ln();
        assert!((best as f64 - want).abs() < 4., "{hz}: bar {best}, not {want}");
    }
    assert!(bars(&tones(&[0.; SPAN]), rate, 60).iter().all(|b| *b == 0.));
}
#[test]
fn the_scope_shows_what_is_heard() {
    let mut s = Scope::default();
    assert_eq!(s.around(Some(5)), [0.; SPAN]);
    for i in 0..100u64 {
        // (each sample tells its own time)
        s.push(Some(i * 10_000_000), 48000, (0..480).map(|k| (i * 480) as f32 + k as f32));
    }
    let heard = s.around(Some(500_000_000));
    assert_eq!((heard.len(), heard[SPAN / 2]), (SPAN, 24000.));
    assert_eq!(*s.around(None).last().unwrap(), 47999.);
    s.push(Some(90_000_000_000), 48000, [7.; 480].into_iter());
    let v = s.around(Some(90_000_000_000));
    assert_eq!((v[0], v[SPAN - 1]), (0., 7.), "nothing is left from before a jump");
}
