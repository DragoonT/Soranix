//! The mouse cursors in a classic skin (.cur, and .ani under the same name). Winamp has one for
//! each part of its player, equalizer and playlist; the other windows take the playlist's.
use super::picture::Pic;

/// Every name a skin can have one for.
pub const NAMES: [&str; 25] = [
    "normal", "titlebar", "mainmenu", "min", "winbut", "close", "posbar", "volbal", "volbar", "songname", "wsnormal", "wsmin",
    "wswinbut", "wsclose", "wsposbar", "eqnormal", "eqtitle", "eqclose", "eqslid", "pnormal", "ptbar", "pwinbut", "pclose",
    "psize", "pwsize",
];
/// One picture of a cursor, and the point in it that points.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub pic: Pic,
    pub hot: (i32, i32),
}
/// A cursor: its pictures one after the other, each with its time in milliseconds. A still one
/// has a single picture.
pub type Film = Vec<(Shape, u64)>;

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)
}
fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}
/// A cursor file of either kind. None: it isn't one, or a damaged one.
pub fn read(b: &[u8]) -> Option<Film> {
    if !b.starts_with(b"RIFF") {
        return Some(vec![(still(b)?, 0)]);
    }
    if b.get(8..12)? != b"ACON" {
        return None;
    }
    let mut a = Ani { pause: 6, ..Ani::default() };
    a.chunks(b.get(12..)?, 0);
    let shapes: Vec<Option<Shape>> = a.frames.iter().map(|f| still(f)).collect();
    let steps = [a.order.len(), a.count, shapes.len()].into_iter().find(|n| *n > 0)?;
    let film: Film = (0..steps.min(200))
        .filter_map(|i| {
            let frame = a.order.get(i).copied().unwrap_or(i);
            let pause = a.pauses.get(i).copied().unwrap_or(a.pause) as u64;
            // (told in sixtieths of a second)
            Some((shapes.get(frame)?.clone()?, (pause * 1000 / 60).clamp(50, 60_000)))
        })
        .collect();
    (!film.is_empty()).then_some(film)
}
#[derive(Default)]
struct Ani<'a> {
    frames: Vec<&'a [u8]>,
    count: usize,
    pause: usize,
    pauses: Vec<usize>,
    order: Vec<usize>,
}
impl<'a> Ani<'a> {
    fn chunks(&mut self, b: &'a [u8], deep: usize) {
        let mut at = 0;
        while let (Some(kind), Some(size)) = (b.get(at..at + 4), u32_at(b, at + 4)) {
            let from = at + 8;
            let to = from.saturating_add(size).min(b.len());
            let part = &b[from..to];
            let numbers = || part.as_chunks::<4>().0.iter().take(200)
                .map(|n| u32::from_le_bytes(*n) as usize).collect();
            match kind {
                b"LIST" if deep < 3 && part.len() >= 4 => self.chunks(&part[4..], deep + 1),
                b"anih" => {
                    self.count = u32_at(part, 8).unwrap_or(0);
                    self.pause = u32_at(part, 28).filter(|n| *n > 0).unwrap_or(6)
                }
                b"rate" => self.pauses = numbers(),
                b"seq " => self.order = numbers(),
                b"icon" if self.frames.len() < 200 => self.frames.push(part),
                _ => {}
            }
            at = to + (size & 1)
        }
    }
}
/// The picture of a .cur file that fits a usual cursor best.
fn still(b: &[u8]) -> Option<Shape> {
    let kind = u16_at(b, 2)?;
    if u16_at(b, 0)? != 0 || !matches!(kind, 1 | 2) {
        return None;
    }
    let wide = |at: usize| if b[at] == 0 { 256 } else { b[at] as i32 };
    let entries = (0..u16_at(b, 4)?.min(64)).map(|i| 6 + 16 * i);
    let best = entries
        .filter(|at| b.len() >= at + 16)
        .min_by_key(|at| ((wide(*at) - 32).abs(), wide(*at) > 32))?;
    let hot = if kind == 2 { (u16_at(b, best + 4)?, u16_at(b, best + 6)?) } else { (0, 0) };
    let (size, from) = (u32_at(b, best + 8)?, u32_at(b, best + 12)?);
    let data = b.get(from..from.saturating_add(size).min(b.len()))?;
    let pic = if data.starts_with(b"\x89PNG") { Pic::read(data)? } else { bitmap(data)? };
    if pic.w < 1 || pic.h < 1 || pic.w > 256 || pic.h > 256 {
        return None;
    }
    let hot = ((hot.0 as i32).min(pic.w - 1), (hot.1 as i32).min(pic.h - 1));
    Some(Shape { pic, hot })
}
/// A bitmap with its mask below it, both from the bottom up.
fn bitmap(b: &[u8]) -> Option<Pic> {
    let (head, w, h) = (u32_at(b, 0)?, u32_at(b, 4)?, u32_at(b, 8)? / 2);
    let bits = u16_at(b, 14)?;
    let fits = (1..=256).contains(&w) && (1..=256).contains(&h) && (40..=124).contains(&head);
    if !fits || !matches!(bits, 1 | 4 | 8 | 24 | 32) || u32_at(b, 16)? != 0 {
        return None;
    }
    let colors = match u32_at(b, 32)? {
        _ if bits > 8 => 0,
        0 => 1 << bits,
        n => n.min(256),
    };
    let (row, mask_row) = ((w * bits).div_ceil(32) * 4, w.div_ceil(32) * 4);
    let first = head + colors * 4;
    let mask = first + row * h;
    let mut out = Pic::new(w as i32, h as i32);
    let mut clear = bits == 32;
    for (i, p) in out.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, up) = (i % w, h - 1 - i / w);
        let line = first + up * row;
        let c = if bits <= 8 {
            let n = *b.get(line + x * bits / 8)? as usize;
            let n = (n >> (8 - bits - (x * bits) % 8)) & ((1 << bits) - 1);
            b.get(head + n * 4..head + n * 4 + 3).unwrap_or(&[0; 3])
        } else {
            b.get(line + x * bits / 8..line + (x + 1) * bits / 8)?
        };
        let hidden = b.get(mask + up * mask_row + x / 8).is_some_and(|m| m >> (7 - x % 8) & 1 == 1);
        let alpha = if bits == 32 { c[3] } else { 255 };
        clear &= alpha == 0;
        p.copy_from_slice(&[c[2], c[1], c[0], alpha]);
        if hidden && bits < 32 {
            // (light under the mask turns what is behind it round; black shows on most of it)
            let turns = c[..3].iter().any(|v| *v > 127);
            p.copy_from_slice(&[0, 0, 0, if turns { 255 } else { 0 }])
        }
    }
    // Without any opacity of its own the mask decides.
    if clear {
        for (i, p) in out.px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, up) = (i % w, h - 1 - i / w);
            let hidden = b.get(mask + up * mask_row + x / 8).is_some_and(|m| m >> (7 - x % 8) & 1 == 1);
            p[3] = if hidden { 0 } else { 255 }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 2 x 2, one bit a pixel: white and black above, nothing and white below.
    fn cur(hot: (u16, u16)) -> Vec<u8> {
        let mut dib = vec![];
        for n in [40u32, 2, 4] {
            dib.extend(n.to_le_bytes())
        }
        dib.extend([1, 0, 1, 0]);
        dib.extend([0; 24]);
        dib.extend([0, 0, 0, 0, 255, 255, 255, 0]);
        dib.extend([0b0100_0000, 0, 0, 0, 0b1000_0000, 0, 0, 0]);
        dib.extend([0b1000_0000, 0, 0, 0, 0, 0, 0, 0]);
        let mut b = vec![0, 0, 2, 0, 1, 0, 2, 2, 0, 0];
        b.extend(hot.0.to_le_bytes());
        b.extend(hot.1.to_le_bytes());
        b.extend((dib.len() as u32).to_le_bytes());
        b.extend(22u32.to_le_bytes());
        b.extend(dib);
        b
    }
    fn chunk(kind: &[u8], body: &[u8]) -> Vec<u8> {
        let mut b = kind.to_vec();
        b.extend((body.len() as u32).to_le_bytes());
        b.extend(body);
        b.resize(b.len() + body.len() % 2, 0);
        b
    }
    #[test]
    fn a_still_cursor() {
        let film = read(&cur((1, 9))).unwrap();
        let [(shape, _)] = &film[..] else { panic!("one picture") };
        assert_eq!((shape.pic.w, shape.pic.h, shape.hot), (2, 2, (1, 1)));
        let (white, black) = ([255; 4], [0, 0, 0, 255]);
        assert_eq!(shape.pic.px, [white, black, [0; 4], white].concat());
    }
    #[test]
    fn a_moving_cursor_goes_in_its_own_order() {
        let mut head = [0u8; 36];
        (head[4], head[8], head[28]) = (2, 3, 12);
        let numbers = |n: [u32; 3]| n.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
        let frames = [&b"fram"[..], &chunk(b"icon", &cur((0, 0))), &chunk(b"icon", &cur((1, 0)))].concat();
        let body = [
            &b"ACON"[..],
            &chunk(b"anih", &head),
            &chunk(b"seq ", &numbers([1, 0, 1])),
            &chunk(b"rate", &numbers([6, 60, 1])),
            &chunk(b"LIST", &frames),
        ]
        .concat();
        let film = read(&chunk(b"RIFF", &body)).unwrap();
        let steps: Vec<_> = film.iter().map(|(s, ms)| (s.hot.0, *ms)).collect();
        assert_eq!(steps, [(1, 100), (0, 1000), (1, 50)]);
    }
    #[test]
    fn half_files_are_no_cursors() {
        let whole = cur((0, 0));
        for n in 0..70 {
            assert!(read(&whole[..n]).is_none(), "{n}")
        }
        assert!(read(b"RIFF\xff\xff\xff\xffACONLIST\xff\xff\xff\xfffram").is_none());
        assert!(read(b"BM nothing").is_none());
    }
}
