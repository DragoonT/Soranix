//! Moving pictures (GIF), one frame at a time, put together as a browser does it. A damaged one
//! ends where it is damaged.
use super::picture::Pic;

type Palette = Vec<[u8; 3]>;
struct Frame {
    /// Where its pixels begin in the file.
    at: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    colors: Option<Palette>,
    woven: bool,
    clear: Option<u8>,
    /// What happens to it afterwards: 2 it goes, 3 what was there before comes back.
    after: u8,
    /// In milliseconds; 0: nothing was said.
    delay: u32,
}
pub struct Film {
    data: Vec<u8>,
    colors: Palette,
    frames: Vec<Frame>,
    /// How often it starts again; `None`: for ever.
    pub again: Option<u32>,
    now: Pic,
    before: Option<Pic>,
    shown: Option<usize>,
}
fn n16(d: &[u8], at: usize) -> Option<i32> {
    Some(u16::from_le_bytes([*d.get(at)?, *d.get(at + 1)?]) as i32)
}
fn palette(d: &[u8], at: usize, flags: u8) -> (Option<Palette>, usize) {
    if flags & 0x80 == 0 {
        return (None, at);
    }
    let end = at + 3 * (2usize << (flags & 7));
    let part = d.get(at..end.min(d.len())).unwrap_or(&[]);
    (Some(part.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()), end)
}
/// After a row of blocks, each with its length in front.
fn past(d: &[u8], mut at: usize) -> usize {
    while let Some(n) = d.get(at).filter(|n| **n > 0) {
        at += 1 + *n as usize
    }
    at + 1
}
impl Film {
    pub fn is(d: &[u8]) -> bool {
        d.starts_with(b"GIF8")
    }
    pub fn open(data: Vec<u8>) -> Option<Self> {
        let d = &data[..];
        if !Self::is(d) {
            return None;
        }
        let (mut w, mut h) = (n16(d, 6)?, n16(d, 8)?);
        let (colors, mut at) = palette(d, 13, *d.get(10)?);
        let (mut frames, mut again): (Vec<Frame>, _) = (vec![], Some(0));
        let (mut clear, mut after, mut delay) = (None, 0, 0);
        while let Some(kind) = d.get(at) {
            match kind {
                0x21 => {
                    let label = d.get(at + 1).copied().unwrap_or(0);
                    let b = d.get(at + 2..).unwrap_or(&[]);
                    if label == 0xf9 && b.len() > 5 {
                        clear = (b[1] & 1 == 1).then_some(b[4]);
                        after = b[1] >> 2 & 7;
                        delay = u16::from_le_bytes([b[2], b[3]]) as u32 * 10
                    }
                    let named = b.get(1..12).is_some_and(|n| n == b"NETSCAPE2.0" || n == b"ANIMEXTS1.0");
                    if label == 0xff && named && b.get(12) == Some(&3) && b.len() > 15 {
                        again = Some(u16::from_le_bytes([b[14], b[15]]) as u32).filter(|n| *n > 0)
                    }
                    at = past(d, at + 2)
                }
                0x2c => {
                    let n = |i| n16(d, at + i);
                    let (Some(x), Some(y), Some(fw), Some(fh), Some(flags)) = (n(1), n(3), n(5), n(7), d.get(at + 9)) else { break };
                    let (own, start) = palette(d, at + 10, *flags);
                    if fw > 8192 || fh > 8192 {
                        return None;
                    }
                    if frames.is_empty() {
                        (w, h) = (w.max(x + fw), h.max(y + fh));
                        if w < 1 || h < 1 || w > 8192 || h > 8192 {
                            return None;
                        }
                    }
                    let woven = flags & 0x40 > 0;
                    frames.push(Frame { at: start, x, y, w: fw, h: fh, colors: own, woven, clear, after, delay });
                    (clear, after, delay) = (None, 0, 0);
                    at = past(d, start + 1)
                }
                0x3b => break,
                _ => at += 1,
            }
        }
        if frames.is_empty() {
            return None;
        }
        Some(Self { now: Pic::new(w, h), colors: colors.unwrap_or_default(), frames, again, before: None, shown: None, data })
    }
    pub fn len(&self) -> usize {
        self.frames.len()
    }
    pub fn delay(&self, i: usize) -> u32 {
        self.frames.get(i).map_or(0, |f| f.delay)
    }
    /// The picture as it is at frame `i`.
    pub fn show(&mut self, i: usize) -> &Pic {
        if self.shown.is_some_and(|s| s > i) {
            self.shown = None
        }
        if self.shown.is_none() {
            self.now.px.fill(0);
            self.before = None
        }
        for i in self.shown.map_or(0, |s| s + 1)..=i.min(self.frames.len() - 1) {
            self.go(i)
        }
        &self.now
    }
    fn go(&mut self, i: usize) {
        if let Some(old) = i.checked_sub(1).map(|i| &self.frames[i]) {
            match (old.after, self.before.take()) {
                (3, Some(before)) => self.now = before,
                (2, _) => {
                    let ys = old.y.max(0)..old.y.saturating_add(old.h).min(self.now.h);
                    let xs = old.x.max(0)..old.x.saturating_add(old.w).min(self.now.w);
                    for (y, x) in ys.flat_map(|y| xs.clone().map(move |x| (y, x))) {
                        self.now.clear(x, y)
                    }
                }
                _ => {}
            }
        }
        let f = &self.frames[i];
        if f.after == 3 {
            self.before = Some(self.now.clone())
        }
        let colors = f.colors.as_ref().unwrap_or(&self.colors);
        let most = (f.w.max(0) as usize).saturating_mul(f.h.max(0) as usize);
        let px = pixels(&self.data, f.at, most);
        let rows: Vec<i32> = if f.woven {
            [(0, 8), (4, 8), (2, 4), (1, 2)].iter().flat_map(|(from, by)| (*from..f.h).step_by(*by)).collect()
        } else {
            (0..f.h).collect()
        };
        for (row, y) in px.chunks(f.w.max(1) as usize).zip(rows) {
            for (v, x) in row.iter().zip(f.x..) {
                let (x, y) = (x, y + f.y);
                if Some(*v) == f.clear || x >= self.now.w || y >= self.now.h {
                    continue;
                }
                let [r, g, b] = colors.get(*v as usize).copied().unwrap_or_default();
                let i = ((y * self.now.w + x) * 4) as usize;
                self.now.px[i..i + 4].copy_from_slice(&[r, g, b, 255])
            }
        }
        self.shown = Some(i)
    }
}
/// The packed pixels of a frame (LZW).
fn pixels(d: &[u8], mut at: usize, most: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(most.min(65536));
    let Some(small) = d.get(at).copied().filter(|n| (1..=11).contains(n)) else { return out };
    at += 1;
    let (clear, end) = (1usize << small, (1usize << small) + 1);
    // (each word is the one before it and one pixel more)
    let mut words: Vec<(u16, u8, u8)> = (0..=end).map(|i| (0, i as u8, i as u8)).collect();
    let mut long = vec![1usize; end + 1];
    let (mut size, mut bits, mut n) = (small as u32 + 1, 0u32, 0u32);
    let mut last: Option<usize> = None;
    let (mut block, mut left) = (at, 0usize);
    loop {
        while n < size {
            if left == 0 {
                match d.get(block) {
                    Some(l) if *l > 0 => {
                        left = *l as usize;
                        block += 1
                    }
                    _ => return out,
                }
            }
            let Some(b) = d.get(block) else { return out };
            bits |= (*b as u32) << n;
            n += 8;
            block += 1;
            left -= 1
        }
        let code = (bits & ((1 << size) - 1)) as usize;
        bits >>= size;
        n -= size;
        if code == clear {
            words.truncate(end + 1);
            long.truncate(end + 1);
            size = small as u32 + 1;
            last = None;
            continue;
        }
        if code == end || out.len() >= most {
            return out;
        }
        let from = match last {
            _ if code < words.len() => code,
            Some(l) if code == words.len() => l,
            _ => return out,
        };
        let start = out.len();
        let (mut w, len) = (from, long[from]);
        out.resize(start + len, 0);
        for i in (0..len).rev() {
            out[start + i] = words[w].1;
            w = words[w].0 as usize
        }
        let first = words[from].2;
        if from != code {
            out.push(first)
        }
        if let Some(l) = last {
            if words.len() < 4096 {
                words.push((l as u16, first, words[l].2));
                long.push(long[l] + 1);
                if words.len() == 1 << size && size < 12 {
                    size += 1
                }
            }
        }
        last = Some(code);
        out.truncate(most)
    }
}
#[test]
fn frames_lie_over_each_other() {
    // 2x1: red and green; then blue over the first one, for 90 ms, for ever
    let mut d = b"GIF89a".to_vec();
    d.extend([2, 0, 1, 0, 0x81, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0]);
    d.extend(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00");
    // (codes of 3 bits: clear 4, the pixels, end 5)
    let word = |codes: &[u32]| codes.iter().rev().fold(0u32, |a, c| a << 3 | c);
    let w = word(&[4, 0, 1, 5]).to_le_bytes();
    d.extend([0x2c, 0, 0, 0, 0, 2, 0, 1, 0, 0, 2, 2, w[0], w[1], 0]);
    let w = word(&[4, 2, 5]).to_le_bytes();
    d.extend([0x21, 0xf9, 4, 2 << 2, 9, 0, 0, 0, 0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, w[0], w[1], 0, 0x3b]);
    let mut f = Film::open(d.clone()).unwrap();
    assert_eq!((f.len(), f.again, f.delay(1)), (2, None, 90));
    let of = |p: &Pic| (p.at(0, 0), p.at(1, 0));
    assert_eq!(of(f.show(0)), ([255, 0, 0], [0, 255, 0]));
    assert_eq!(of(f.show(1)), ([0, 0, 255], [0, 255, 0]));
    assert_eq!(of(f.show(0)), ([255, 0, 0], [0, 255, 0]));
    for n in 0..d.len() {
        if let Some(mut f) = Film::open(d[..n].to_vec()) {
            f.show(f.len() - 1);
        }
    }
}
#[test]
fn oversized_or_out_of_bounds_later_frames_never_panic_or_hang() {
    let mut base = b"GIF89a".to_vec();
    base.extend([2, 0, 1, 0, 0x81, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0]);
    let word = |codes: &[u32]| codes.iter().rev().fold(0u32, |a, c| a << 3 | c);
    let f0 = word(&[4, 0, 1, 5]).to_le_bytes();
    base.extend([0x2c, 0, 0, 0, 0, 2, 0, 1, 0, 0, 2, 2, f0[0], f0[1], 0]);

    // A later frame with 65535x65535 must be rejected rather than overflowing i32 or OOMing.
    let mut huge = base.clone();
    huge.extend([0x2c, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 2, 0, 0x3b]);
    assert!(Film::open(huge).is_none());

    // A later frame with disposal=2 larger than the canvas clears only in-bounds pixels quickly.
    let mut big_clear = base;
    let f1 = word(&[4, 2, 5]).to_le_bytes();
    big_clear.extend([0x21, 0xf9, 4, 2 << 2, 2, 0, 0, 0]);
    big_clear.extend([0x2c, 0, 0, 0, 0, 0x00, 0x1f, 0x00, 0x1f, 0, 2, 2, f1[0], f1[1], 0]);
    big_clear.extend([0x2c, 1, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, f1[0], f1[1], 0, 0x3b]);
    let start = std::time::Instant::now();
    let mut f = Film::open(big_clear).unwrap();
    let pic = f.show(2);
    assert!(start.elapsed().as_secs() < 2);
    assert_eq!(pic.solid(0, 0), 0);
    assert_eq!(pic.at(1, 0), [0, 0, 255]);
}
