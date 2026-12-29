//! Pictures of a skin as plain RGBA bytes, and the small sums that skins need, done as
//! JavaScript does them (the skins are measured against Soranix on Electron).
use std::collections::HashMap;

pub type Rgb = [u8; 3];

/// JavaScript's `Math.round`: a half always goes up, also below zero.
pub fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pic {
    pub w: i32,
    pub h: i32,
    /// RGBA, row after row.
    pub px: Vec<u8>,
}
impl Pic {
    pub fn new(w: i32, h: i32) -> Self {
        let (w, h) = (w.max(0), h.max(0));
        Self {
            w,
            h,
            px: vec![0; w as usize * h as usize * 4],
        }
    }
    /// A picture out of a file (BMP or PNG, whatever its name says). `None`: it can't be read.
    pub fn read(data: &[u8]) -> Option<Self> {
        if super::gif::Film::is(data) {
            return Some(super::gif::Film::open(data.to_vec())?.show(0).clone());
        }
        let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(256 * 1024 * 1024);
        reader.limits(limits);
        let Ok(img) = reader.decode() else {
            return packed_rows(data);
        };
        let img = img.into_rgba8();
        let (w, h) = (img.width() as i32, img.height() as i32);
        let mut out = Self { w, h, px: img.into_raw() };
        super::tint::right(data, &mut out.px);
        out.settle();
        Some(out)
    }
    /// A canvas keeps colours multiplied by their opacity: what can't be seen is black.
    pub fn settle(&mut self) {
        for p in self.px.chunks_exact_mut(4).filter(|p| p[3] < 255) {
            let a = p[3] as f64;
            for v in &mut p[..3] {
                *v = if a == 0. {
                    0
                } else {
                    round(round(*v as f64 * a / 255.) * 255. / a).min(255.) as u8
                }
            }
        }
    }
    /// As far as a damaged picture can be read.
    fn damaged(b: &[u8]) -> Option<Self> {
        let mut out = super::tint::half(b)?;
        super::tint::right(b, &mut out.px);
        out.settle();
        Some(out)
    }
    /// Many at once, by name; those that can't be read are left out.
    pub fn read_all(files: Vec<(&str, &[u8])>) -> Vec<(String, Self)> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 6);
        std::thread::scope(|s| {
            let work: Vec<_> = (0..threads.min(files.len()))
                .map(|_| {
                    s.spawn(|| {
                        let mut out = vec![];
                        while let Some((k, b)) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                            if let Some(p) = Self::read(b).or_else(|| Self::damaged(b)) {
                                out.push((k.to_string(), p))
                            }
                        }
                        out
                    })
                })
                .collect();
            work.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
        })
    }
    /// The whole picture in another size, each pixel the nearest one.
    pub fn stretched(&self, w: i32, h: i32) -> Self {
        let mut out = Self::new(w, h);
        if self.px.is_empty() || out.px.is_empty() {
            return out;
        }
        let across: Vec<usize> = nearest(0, self.w, 0, w).into_iter().map(|x| x as usize * 4).collect();
        let down = nearest(0, self.h, 0, h);
        for (y, row) in out.px.chunks_exact_mut(out.w as usize * 4).enumerate() {
            let from = &self.px[down[y] as usize * self.w as usize * 4..];
            for (to, x) in row.chunks_exact_mut(4).zip(&across) {
                to.copy_from_slice(&from[*x..*x + 4])
            }
        }
        out
    }
    /// How much of a pixel is there, 0 outside the picture.
    pub fn solid(&self, x: i32, y: i32) -> u8 {
        self.index(x, y).map_or(0, |i| self.px[i + 3])
    }
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h)
            .then(|| (y as usize * self.w as usize + x as usize) * 4)
    }
    /// A pixel, or nothing outside the picture.
    pub fn get(&self, x: i32, y: i32) -> Option<Rgb> {
        let i = self.index(x, y)?;
        Some([self.px[i], self.px[i + 1], self.px[i + 2]])
    }
    /// A pixel; black outside the picture.
    pub fn at(&self, x: i32, y: i32) -> Rgb {
        self.get(x, y).unwrap_or_default()
    }
    pub fn reaches(&self, x: i32, y: i32) -> bool {
        self.w >= x && self.h >= y
    }
    pub fn set(&mut self, x: i32, y: i32, [r, g, b]: Rgb) {
        if let Some(i) = self.index(x, y) {
            self.px[i..i + 4].copy_from_slice(&[r, g, b, 255])
        }
    }
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        for y in y.max(0)..(y + h).min(self.h) {
            for x in x.max(0)..(x + w).min(self.w) {
                self.set(x, y, c)
            }
        }
    }
    /// The same with a colour that lets `1 - a` of what is there through.
    pub fn veil(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb, a: f64) {
        for y in y..y + h {
            for x in x..x + w {
                let old = self.at(x, y);
                self.set(x, y, mix(old, c, a))
            }
        }
    }
    /// A part of `from` onto this one, the same size. What lies outside `from` draws nothing.
    #[allow(clippy::too_many_arguments)]
    pub fn put(&mut self, from: &Pic, sx: i32, sy: i32, w: i32, h: i32, x: i32, y: i32) {
        self.put_as(from, [sx, sy, w, h], [x, y, w, h])
    }
    /// The same in another size, each pixel the nearest one.
    pub fn put_as(&mut self, from: &Pic, [sx, sy, sw, sh]: [i32; 4], [x, y, w, h]: [i32; 4]) {
        if w <= 0 || h <= 0 || sw <= 0 || sh <= 0 {
            return;
        }
        let (across, down) = (nearest(sx, sw, x, w), nearest(sy, sh, y, h));
        for (j, sy) in (0..).zip(down) {
            for (i, sx) in (0..).zip(&across) {
                let (Some(s), Some(d)) = (from.index(*sx, sy), self.index(x + i, y + j)) else {
                    continue;
                };
                match from.px[s + 3] {
                    0 => {}
                    255 => self.px[d..d + 4].copy_from_slice(&from.px[s..s + 4]),
                    a => {
                        // (as a canvas does it, with colours multiplied by their opacity)
                        let (a, under) = (a as u32, self.px[d + 3] as u32);
                        let by = |v: u8, a: u32| (v as u32 * a + 127) / 255;
                        let left = |v: u32| (v * (256 - a)) >> 8;
                        let all = a + left(under);
                        for k in 0..3 {
                            let v = by(from.px[s + k], a) + left(by(self.px[d + k], under));
                            self.px[d + k] = ((v * 255 + all / 2) / all).min(255) as u8
                        }
                        self.px[d + 3] = all as u8
                    }
                }
            }
        }
    }
    /// The whole of `from`, as big as this place.
    pub fn whole(&mut self, from: &Pic, to: [i32; 4]) {
        self.put_as(from, [0, 0, from.w, from.h], to)
    }
    /// Nothing is there any more.
    pub fn clear(&mut self, x: i32, y: i32) {
        if let Some(i) = self.index(x, y) {
            self.px[i..i + 4].fill(0)
        }
    }
    /// A part of the picture as one of its own (see-through where it lies outside).
    pub fn part(&self, x: i32, y: i32, w: i32, h: i32) -> Pic {
        let mut out = Pic::new(w, h);
        out.put(self, x, y, w, h, 0, 0);
        out
    }
    /// The same, or nothing if the picture doesn't reach that far.
    pub fn cut(&self, x: i32, y: i32, w: i32, h: i32) -> Option<Pic> {
        self.reaches(x + w, y + h).then(|| self.part(x, y, w, h))
    }
    /// The colours in a part, the most common first; of two just as common the one seen first.
    pub fn colors(&self, x: i32, y: i32, w: i32, h: i32) -> Vec<(Rgb, usize)> {
        let mut at = HashMap::new();
        let mut n: Vec<(Rgb, usize)> = vec![];
        for y in y..(y + h).min(self.h) {
            for x in x..(x + w).min(self.w) {
                let c = self.at(x, y);
                let i = *at.entry(c).or_insert_with(|| {
                    n.push((c, 0));
                    n.len() - 1
                });
                n[i].1 += 1;
            }
        }
        n.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        n
    }
    /// The average colour of the picture's middle.
    pub fn face(&self) -> Rgb {
        let mut sum = [0u64; 3];
        for (x, y) in (3..self.h - 3).flat_map(|y| (4..self.w - 4).map(move |x| (x, y))) {
            for (s, v) in sum.iter_mut().zip(self.at(x, y)) {
                *s += v as u64
            }
        }
        let n = ((self.w - 8).max(1) * (self.h - 6).max(1)) as f64;
        sum.map(|s| round(s as f64 / n) as u8)
    }
}

/// A BMP with packed rows (RLE) that a strict reader refuses: old programs wrote rows a pixel too
/// long, or left out the end. What is too much is left out, what is missing stays the first colour.
fn packed_rows(b: &[u8]) -> Option<Pic> {
    let long = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    if !b.starts_with(b"BM") || long(14)? < 40 {
        return None;
    }
    let (w, h) = (long(18)? as i32, long(22)? as i32);
    let four = match (b[28], long(30)?) {
        (8, 1) => false,
        (4, 2) => true,
        _ => return None,
    };
    if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
        return None;
    }
    let colors = 14 + long(14)? as usize;
    let color = |i: u8| {
        let at = colors + i as usize * 4;
        b.get(at..at + 3).map_or([0; 3], |c| [c[2], c[1], c[0]])
    };
    let mut out = Pic::new(w, h);
    out.fill(0, 0, w, h, color(0));
    let (mut at, mut x, mut y) = (long(10)? as usize, 0, h - 1);
    while let Some(&[n, v]) = b.get(at..at + 2) {
        at += 2;
        let (len, one) = match (n, v) {
            (0, 0) => {
                (x, y) = (0, y - 1);
                continue;
            }
            (0, 1) => break,
            (0, 2) => {
                let Some(&[dx, dy]) = b.get(at..at + 2) else { break };
                (x, y, at) = (x + dx as i32, y - dy as i32, at + 2);
                continue;
            }
            (0, len) => (len as usize, None),
            (len, v) => (len as usize, Some(v)),
        };
        if y < 0 {
            break;
        }
        for i in 0..len {
            let byte = one.or_else(|| b.get(at + if four { i / 2 } else { i }).copied());
            let index = match byte.unwrap_or(0) {
                v if four && i % 2 == 0 => v >> 4,
                v if four => v & 15,
                v => v,
            };
            if x < w {
                out.set(x, y, color(index))
            }
            x += 1
        }
        if one.is_none() {
            // (each run fills whole pairs of bytes)
            let bytes = if four { len.div_ceil(2) } else { len };
            at += bytes.next_multiple_of(2)
        }
    }
    Some(out)
}

/// How well two colours stand apart: 1 the same, 21 black on white.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let light = |c: Rgb| {
        let [r, g, b] = c.map(|v| {
            let v = v as f64 / 255.;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
/// From `a` to `b`, `t` of the way.
pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    std::array::from_fn(|i| {
        let (a, b) = (a[i] as f64, b[i] as f64);
        round(a + (b - a) * t) as u8
    })
}
/// How light a colour is, 0 to 255.
pub fn lum([r, g, b]: Rgb) -> f64 {
    (r as f64 * 3. + g as f64 * 6. + b as f64) / 10.
}
/// The biggest difference between two colours in one of red, green and blue.
pub fn apart(a: Rgb, b: Rgb) -> i32 {
    (0..3)
        .map(|k| (a[k] as i32 - b[k] as i32).abs())
        .max()
        .unwrap()
}
/// The middle one of many, for each of red, green and blue.
pub fn middle(l: &[Rgb]) -> Rgb {
    std::array::from_fn(|k| {
        let mut v: Vec<u8> = l.iter().map(|c| c[k]).collect();
        v.sort();
        v.get(v.len() / 2).copied().unwrap_or_default()
    })
}
/// For each pixel of a row that `len` pixels from `at` on are drawn into, `size` long and beginning
/// at `to`: which one is nearest. Between two it is mostly the first; a browser calculates with few
/// decimals, and so does this.
fn nearest(at: i32, len: i32, to: i32, size: i32) -> Vec<i32> {
    if len == size {
        return (at..at + len.max(0)).collect();
    }
    let scale = size as f32 / len as f32;
    let back = 1. / scale;
    let start = -((to as f64 - (at as f32 * scale) as f64) as f32) * back;
    let first = back.mul_add(to as f32 + 0.5, start);
    let whole = |v: f32| (v as f64 * 4_294_967_296.) as i64;
    let (first, step) = (whole(first) - 65_536, whole(back));
    (0..size as i64).map(|i| ((first + i * step) >> 32) as i32).map(|i| i.clamp(at, (at + len - 1).max(at))).collect()
}
#[test]
fn a_picture_is_shrunk_as_a_browser_does_it() {
    // (42 pixels in 9: three of them lie just between two)
    assert_eq!(nearest(0, 42, 144, 9), [2, 6, 11, 16, 20, 25, 30, 34, 39]);
    assert_eq!(nearest(0, 42, 148, 9), [2, 7, 11, 16, 21, 25, 30, 35, 39]);
    assert_eq!((nearest(3, 2, 0, 4), nearest(5, 3, 9, 3)), (vec![3, 3, 4, 4], vec![5, 6, 7]));
}
