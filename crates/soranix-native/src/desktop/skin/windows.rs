//! Buttons, scrollbars and title letters for Soranix's other windows (Electron: skin-windows.js):
//! from genex.bmp and gen.bmp, or made from the skin's own player buttons, or drawn in its colours.
use super::{
    colors::{readable, toned, Colors, Faces, BLACK, WHITE},
    picture::{apart, contrast, lum, middle, mix, round, Pic, Rgb},
};
use std::collections::BTreeMap;

/// genex.bmp's layout. `D` and `d`: pressed.
pub const GENEX: [(&str, [i32; 4]); 14] = [
    ("btn", [0, 0, 47, 15]),
    ("btnD", [0, 15, 47, 15]),
    ("arU", [0, 31, 14, 14]),
    ("arD", [14, 31, 14, 14]),
    ("arL", [0, 45, 14, 14]),
    ("arR", [14, 45, 14, 14]),
    ("arUd", [28, 31, 14, 14]),
    ("arDd", [42, 31, 14, 14]),
    ("arLd", [28, 45, 14, 14]),
    ("arRd", [42, 45, 14, 14]),
    ("thV", [56, 31, 14, 28]),
    ("thVd", [70, 31, 14, 28]),
    ("thH", [84, 31, 28, 14]),
    ("thHd", [84, 45, 28, 14]),
];

/// The row or column that fills the length of a stretched scrollbar thumb.
pub const THUMB_REPEAT: i32 = 5;

/// A box as Winamp draws one: a dark outline, light and dark edges inside it, turned round when
/// pressed; `marks` on it.
pub fn boxed(w: i32, h: i32, face: Rgb, down: bool, marks: &[[i32; 4]]) -> Pic {
    let mut p = Pic::new(w, h);
    let (light, dark) = (mix(face, WHITE, 0.45), mix(face, BLACK, 0.45));
    p.fill(0, 0, w, h, mix(face, BLACK, 0.8));
    let inside = if down { mix(face, BLACK, 0.25) } else { face };
    p.fill(1, 1, w - 2, h - 2, inside);
    let (first, second) = if down { (dark, light) } else { (light, dark) };
    p.fill(1, 1, w - 2, 1, first);
    p.fill(1, 1, 1, h - 2, first);
    p.fill(1, h - 2, w - 2, 1, second);
    p.fill(w - 2, 1, 1, h - 2, second);
    for [x, y, w, h] in marks {
        p.fill(*x, *y, *w, *h, readable(face, 4., &[dark]))
    }
    p
}
pub fn marks(name: &str) -> Vec<[i32; 4]> {
    let arrow = |f: fn(i32) -> [i32; 4]| (0..4).map(f).collect();
    match name {
        "arU" | "arUd" => arrow(|i| [6 - i, 5 + i, 2 + i * 2, 1]),
        "arD" | "arDd" => arrow(|i| [6 - i, 8 - i, 2 + i * 2, 1]),
        "arL" | "arLd" => arrow(|i| [5 + i, 6 - i, 1, 2 + i * 2]),
        "arR" | "arRd" => arrow(|i| [8 - i, 6 - i, 1, 2 + i * 2]),
        "thV" | "thVd" => (0..3).map(|i| [4, 11 + 3 * i, 6, 1]).collect(),
        "thH" | "thHd" => (0..3).map(|i| [11 + 3 * i, 4, 1, 6]).collect(),
        _ => vec![],
    }
}
/// A button of any size out of one of the skin's own, its picture in the middle left out: its
/// corners, its edges, and between them each row's usual colour. `None`: it isn't a plain box.
/// `e`: how wide its edges are.
pub fn box_from(d: &Pic, to_w: i32, to_h: i32, e: i32) -> Option<Pic> {
    let (w, h) = (d.w, d.h);
    let mut rows: Vec<Rgb> = (0..h)
        .map(|y| {
            let ends = [e, e + 1, e + 2, w - e - 3, w - e - 2, w - e - 1];
            middle(&ends.map(|x| d.at(x, y)))
        })
        .collect();
    // A box: its top and bottom edges look the same all along, and so do its sides.
    let (mut off, mut n) = (0, 0);
    for y in [0, 1, h - 2, h - 1] {
        let m = middle(&(e..w - e).map(|x| d.at(x, y)).collect::<Vec<_>>());
        for x in e..w - e {
            off += (apart(d.at(x, y), m) > 40) as i32;
            n += 1
        }
        rows[y as usize] = m
    }
    for x in [0, 1, w - 2, w - 1] {
        let m = middle(&(e..h - e).map(|y| d.at(x, y)).collect::<Vec<_>>());
        for y in e..h - e {
            off += (apart(d.at(x, y), m) > 60) as i32;
            n += 1
        }
    }
    if off as f64 / n as f64 > 0.18 {
        return None;
    }
    // Shaded softly from top to bottom: no line or letters across it.
    let inner = &rows[e as usize..(h - e) as usize];
    if inner
        .windows(2)
        .any(|r| (lum(r[0]) - lum(r[1])).abs() > 34.)
    {
        return None;
    }
    // And one that stands out: its edges aren't its middle's colour.
    let face = middle(inner);
    let edge = [0, 1, h - 2, h - 1]
        .map(|y| (lum(rows[y as usize]) - lum(face)).abs())
        .into_iter()
        .fold(0., f64::max);
    if edge < 14. {
        return None;
    }
    let mut out = Pic::new(to_w, to_h);
    for y in 0..to_h {
        let sy = if y < e {
            y
        } else if y >= to_h - e {
            h - (to_h - y)
        } else {
            let at = (y - e) as f64 + 0.5;
            let at = at * (h - 2 * e) as f64 / (to_h - 2 * e) as f64;
            (h - e - 1).min(e + at.floor() as i32)
        };
        for x in 0..to_w {
            let c = if x < e {
                d.at(x, sy)
            } else if x >= to_w - e {
                d.at(w - (to_w - x), sy)
            } else {
                rows[sy as usize]
            };
            out.set(x, y, c)
        }
    }
    Some(out)
}
/// Some skins' buttons have the window's own colour and next to no edge: words that don't look
/// like buttons. A thin line round them then. (an edge: one of the button's first three rings that
/// can be told from the window for more than half of its length)
fn edged(p: &mut Pic, bg: Rgb) {
    let ring = |r: i32| {
        let (mut n, mut off) = (0, 0);
        for y in r..p.h - r {
            let step = if y == r || y == p.h - r - 1 {
                1
            } else {
                p.w - 2 * r - 1
            };
            for x in (r..p.w - r).step_by(step.max(1) as usize) {
                n += 1;
                off += (contrast(p.at(x, y), bg) >= 1.22) as i32
            }
        }
        off as f64 > n as f64 * 0.55
    };
    if (0..3).any(ring) {
        return;
    }
    let (w, h, c) = (p.w, p.h, mix(bg, readable(bg, 21., &[]), 0.38));
    p.fill(0, 0, w, 1, c);
    p.fill(0, h - 1, w, 1, c);
    p.fill(0, 0, 1, h, c);
    p.fill(w - 1, 0, 1, h, c);
}
/// The light and dark of `under` in the colour of `c` (a canvas calls this "color").
fn tinted(under: Rgb, c: Rgb) -> Rgb {
    let light = |c: [f64; 3]| c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
    let (to, c) = (light(under.map(f64::from)), c.map(f64::from));
    let c = c.map(|v| v + to - light(c));
    let (l, low, high) = (
        light(c),
        c.iter().copied().fold(f64::MAX, f64::min),
        c.iter().copied().fold(f64::MIN, f64::max),
    );
    c.map(|mut v| {
        if low < 0. {
            v = l + (v - l) * l / (l - low)
        }
        if high > 255. {
            v = l + (v - l) * (255. - l) / (high - l)
        }
        round(v.clamp(0., 255.)) as u8
    })
}

/// Lamps: some skins light their display from above. Very light pixels, most of them in the
/// display's top, that fade out softly (letters and lines have hard edges). The light's colour and
/// its rim's.
pub fn lamp(d: &Pic) -> Option<[Rgb; 2]> {
    let (w, h) = (d.w, d.h);
    let n = (w * h) as usize;
    let l: Vec<f64> = (0..w * h)
        .map(|i| lum(d.at(i % w, i / w)) as f32 as f64)
        .collect();
    let mut sorted = l.clone();
    sorted.sort_by(f64::total_cmp);
    let over = (sorted.get(n / 2)? + 8.).max(226.);
    let (mut lit, mut soft, mut top, mut sum) = (0., 0., 0., [0.; 3]);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = (y * w + x) as usize;
            if l[i] < over {
                continue;
            }
            let step = [i - 1, i + 1, i + w as usize]
                .map(|k| (l[i] - l[k]).abs())
                .into_iter()
                .fold(0., f64::max);
            lit += 1.;
            if (y as f64) < h as f64 * 0.37 {
                top += 1.
            }
            if step > 0. && step < 16. {
                soft += 1.
            }
            for (s, v) in sum.iter_mut().zip(d.at(x, y)) {
                *s += v as f64
            }
        }
    }
    let n = n as f64;
    if !(lit > n * 0.02 && lit < n * 0.2 && soft > lit * 0.5 && top > lit * 0.6) {
        return None;
    }
    // Its rim: the part of the display's top with the most colour in it, as bright as it gets.
    let high = w * (h as f64 * 0.37).floor() as i32;
    let mut rim: Vec<(u8, Rgb)> = (0..high)
        .filter(|i| l[*i as usize] > 120.)
        .map(|i| d.at(i % w, i / w))
        .map(|c| (c.iter().max().unwrap() - c.iter().min().unwrap(), c))
        .collect();
    rim.sort_by_key(|r| std::cmp::Reverse(r.0));
    rim.truncate((rim.len() / 25).max(1));
    let warm: [f64; 3] = std::array::from_fn(|k| {
        rim.iter().map(|r| r.1[k] as f64).sum::<f64>() / rim.len().max(1) as f64
    });
    let most = warm.iter().copied().fold(1., f64::max);
    Some([
        sum.map(|v| round(v / lit) as u8),
        warm.map(|v| round(v * 255. / most) as u8),
    ])
}

pub struct Pieces {
    /// By their names in Electron: `btn`, `btnD`, `btnOn`, `arU`, `thV`, `knob`...
    pub pics: BTreeMap<String, Pic>,
    pub face: Faces,
}
/// The colour skins paint what region.txt cuts out of the player.
const CUT_OUT: Rgb = [255, 0, 255];
/// A button without the cut-out colour round it: that goes in the button's own colour. `None`:
/// there is hardly anything else.
fn without_cut_out(mut p: Pic) -> Option<Pic> {
    let all: Vec<_> = (0..p.h).flat_map(|y| (0..p.w).map(move |x| (x, y))).collect();
    let (out, kept): (Vec<_>, Vec<_>) = all.into_iter().partition(|(x, y)| p.at(*x, *y) == CUT_OUT);
    if out.is_empty() {
        return Some(p);
    }
    if kept.len() < out.len() {
        return None;
    }
    let face = middle(&kept.iter().map(|(x, y)| p.at(*x, *y)).collect::<Vec<_>>());
    for (x, y) in out {
        p.set(x, y, face)
    }
    Some(p)
}
/// `shaped`: the skin's region.txt cuts pieces out of the player.
pub fn pieces(pic: &dyn Fn(&str) -> Option<Pic>, col: &Colors, shaped: bool) -> Pieces {
    let mut pics = BTreeMap::new();
    if let Some(gx) = pic("genex").filter(|g| g.reaches(112, 59)) {
        for (name, [x, y, w, h]) in GENEX {
            let mut p = gx.part(x, y, w, h);
            if name.starts_with("btn") {
                edged(&mut p, col["winBg"])
            }
            pics.insert(name.to_owned(), p);
        }
    } else {
        let (list, main, keys) = (pic("pledit"), pic("main"), pic("cbuttons"));
        // The commonest colour of the playlist's bottom bar: the skin's metal. (a black one gets
        // lighter, or the edges can't be seen)
        let first = |p: &Option<Pic>, x, y, w, h| {
            let all = p.as_ref()?.colors(x, y, w, h);
            all.into_iter().map(|c| c.0).find(|c| !shaped || *c != CUT_OUT)
        };
        let metal = first(&list, 179, 4, 25, 30).or_else(|| first(&main, 16, 74, 220, 30));
        let mut face = metal.unwrap_or(col["headBg"]);
        if face.iter().all(|v| *v < 45) {
            face = mix(face, WHITE, 0.2)
        }
        let sized = |p: &Option<Pic>, [x, y, w, h]: [i32; 4], to_w, to_h, e| {
            let mut own = p.as_ref()?.cut(x, y, w, h)?;
            if shaped {
                own = without_cut_out(own)?
            }
            box_from(&own, to_w, to_h, e)
        };
        // The player's buttons: the first that is a plain box, not pressed and pressed.
        let mut own = vec![];
        for (x, w, h) in [
            (69, 23, 18),
            (46, 23, 18),
            (23, 23, 18),
            (0, 23, 18),
            (92, 22, 18),
            (114, 22, 16),
        ] {
            if let Some(up) = sized(&keys, [x, 0, w, h], 47, 15, 3) {
                let down = sized(&keys, [x, h, w, h], 47, 15, 3);
                face = up.face();
                own.push(("btnD", down.unwrap_or_else(|| up.clone())));
                own.push(("btn", up));
                break;
            }
        }
        // The playlist's own scroll handle, as wide as the bar needs.
        if let Some(up) = sized(&list, [52, 53, 8, 18], 14, 28, 2) {
            let down = sized(&list, [61, 53, 8, 18], 14, 28, 2);
            own.push(("thVd", down.unwrap_or_else(|| up.clone())));
            own.push(("thV", up));
        }
        for (name, [_, _, w, h]) in GENEX {
            let down = name.ends_with('d') || name == "btnD";
            pics.insert(name.to_owned(), boxed(w, h, face, down, &marks(name)));
        }
        pics.extend(own.into_iter().map(|(k, p)| (k.to_owned(), p)));
    }
    for (name, upright) in [("thV", true), ("thVd", true), ("thH", false), ("thHd", false)] {
        if let Some(thumb) = pics.get_mut(name) {
            edge_thumb(thumb, upright, col["scrollBg"]);
        }
    }
    let up = pics["btn"].face();
    let line = [[2, 5, 7, 1]];
    pics.insert("knob".into(), boxed(11, 11, up, false, &line));
    pics.insert("knobD".into(), boxed(11, 11, up, true, &line));
    // The button that is on: the pressed one, in the selection's colour.
    let (mut on, sel) = (pics["btnD"].clone(), col["selBg"]);
    for y in 2..13 {
        for x in 2..45 {
            let c = tinted(on.at(x, y), sel);
            on.set(x, y, c)
        }
    }
    on.veil(2, 2, 43, 11, sel, 0.55);
    if contrast(on.face(), up) < 1.35 {
        // (too close to the others)
        let other = if contrast(BLACK, up) > 4. {
            BLACK
        } else {
            WHITE
        };
        on.veil(2, 2, 43, 11, other, 0.45)
    }
    let face = Faces {
        up,
        down: pics["btnD"].face(),
        on: on.face(),
    };
    pics.insert("btnOn".into(), on);
    Pieces { pics, face }
}

fn edge_thumb(thumb: &mut Pic, upright: bool, track: Rgb) {
    let width = if upright { thumb.w } else { thumb.h };
    let visible = (0..width)
        .filter(|&i| {
            let (x, y) = if upright { (i, THUMB_REPEAT) } else { (THUMB_REPEAT, i) };
            let paint = mix(track, thumb.at(x, y), f64::from(thumb.solid(x, y)) / 255.);
            contrast(paint, track) >= 3.
        })
        .take(2)
        .count();
    if visible >= 2 {
        return;
    }
    let edge = toned(thumb.face(), track, 3.);
    for i in [0, width - 1] {
        if upright {
            thumb.fill(i, 0, 1, thumb.h, edge);
        } else {
            thumb.fill(0, i, thumb.w, 1, edge);
        }
    }
}

/// gen.bmp's letters, A to Z: where each one starts and how wide it is, in its two rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Letters {
    /// For the window in front, in row 88.
    pub on: Vec<(i32, i32)>,
    /// For the others.
    pub off: Vec<(i32, i32)>,
    pub off_y: i32,
    /// They are the same twice: dimmed for the windows you don't use.
    pub same: bool,
    /// What is behind them, row by row (a space is made of it).
    pub back_on: [Rgb; 7],
    pub back_off: [Rgb; 7],
}
/// A column in the background's colour (the row's first pixel) is between two letters.
pub fn letter_row(at: &dyn Fn(i32, i32) -> Rgb, width: i32, y: i32) -> Option<Vec<(i32, i32)>> {
    let (gap, mut out, mut x) = (at(0, y), vec![], 1);
    for _ in 0..26 {
        let from = x;
        while x < width && at(x, y) != gap {
            x += 1
        }
        if x == from || x - from > 14 {
            return None;
        }
        out.push((from, x - from));
        x += 1
    }
    Some(out)
}
pub fn letters(gen: Option<&Pic>) -> Option<Letters> {
    let g = gen.filter(|g| g.h >= 103)?;
    let at = |x, y| g.at(x, y);
    let mut on = letter_row(&at, g.w, 88)?;
    let mut off = letter_row(&at, g.w, 96)?;
    // Z has nothing after it to end it: the plain columns after it aren't part of it.
    let plain = |x: i32, y: i32| (1..7).all(|r| at(x, y + r) == at(x, y));
    for (row, y) in [(&mut on, 88), (&mut off, 96)] {
        let z = &mut row[25];
        while z.1 > 4 && plain(z.0 + z.1 - 1, y) && plain(z.0 + z.1 - 2, y) {
            z.1 -= 1
        }
    }
    // Behind them: the last column of L above its foot, and of F below its arms.
    let back = |rows: &[(i32, i32)], y: i32| -> [Rgb; 7] {
        std::array::from_fn(|r| {
            let (x, w) = rows[if r < 5 { 11 } else { 5 }];
            at(x + w - 1, y + r as i32)
        })
    };
    let (back_on, back_off) = (back(&on, 88), back(&off, 96));
    let seen = |rows: &[(i32, i32)], y: i32, back: &[Rgb; 7], min: f64| {
        rows.iter()
            .filter(|(x, w)| {
                (0..7).any(|r| (0..*w).any(|i| contrast(at(x + i, y + r), back[r as usize]) >= min))
            })
            .count()
    };
    // (ones hardly darker or lighter than their bar can't be read: Soranix's own then)
    if seen(&on, 88, &back_on, 3.) < 24 {
        return None;
    }
    let same = on.iter().zip(&off).all(|(a, b)| {
        a.1 == b.1
            && (0..7).all(|r| {
                (0..a.1).all(|k| contrast(at(a.0 + k, 88 + r), at(b.0 + k, 96 + r)) <= 1.15)
            })
    });
    // (the others' can hardly be seen: the lit ones, dimmed, there too)
    if seen(&off, 96, &back_off, 2.) < 24 {
        return Some(Letters {
            off: on.clone(),
            on,
            off_y: 88,
            same: true,
            back_on,
            back_off: back_on,
        });
    }
    Some(Letters {
        on,
        off,
        off_y: 96,
        same,
        back_on,
        back_off,
    })
}
/// A window's title in the skin's letters. `None`: it has something else than A to Z.
pub fn title(gen: &Pic, l: &Letters, text: &str, front: bool) -> Option<Pic> {
    use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
    let text: String = text.nfd().filter(|c| !is_combining_mark(*c)).collect();
    let text = text.trim().to_uppercase();
    if text.is_empty() || !text.bytes().all(|b| b == b' ' || b.is_ascii_uppercase()) {
        return None;
    }
    let (rows, y, back) = if front {
        (&l.on, 88, &l.back_on)
    } else {
        (&l.off, l.off_y, &l.back_off)
    };
    let at = |b: u8| (b != b' ').then(|| rows[(b - b'A') as usize]);
    let width = text.bytes().map(|b| at(b).map_or(5, |r| r.1)).sum();
    let mut out = Pic::new(width, 7);
    for (i, c) in back.iter().enumerate() {
        out.fill(0, i as i32, width, 1, *c)
    }
    let mut x = 0;
    for b in text.bytes() {
        match at(b) {
            Some((from, w)) => {
                out.put(gen, from, y, w, 7, x, 0);
                x += w
            }
            None => x += 5,
        }
    }
    Some(out)
}
