//! What moves, lights up or changes in a classic skin (Electron: skin-parts.js): the display's own
//! letters, windows that aren't rectangles, titles, and which extra pictures a skin has.
use super::{
    colors::{light, readable, toned, Colors, BLACK, WHITE},
    picture::{contrast, lum, middle, mix, round, Pic, Rgb},
};
use std::collections::{BTreeMap, HashMap};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

/// Where a letter is in text.bmp: 5 x 6 each, 31 in a row, in Winamp's own order.
fn letter(c: char) -> Option<(i32, i32)> {
    let c = match c {
        '{' | '<' => '[',
        '}' | '>' => ']',
        '`' | '\u{2018}' | '\u{2019}' => '\'',
        '\u{201c}' | '\u{201d}' => '"',
        '\u{2013}' | '\u{2014}' | '~' => '-',
        ';' => ':',
        '|' => '/',
        ' ' | '\u{a0}' => return Some((30, 0)),
        c => c,
    };
    [
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ\"@",
        "0123456789\u{2026}.:()-'!_+\\/[]^&%,=$#",
        "\u{c5}\u{d6}\u{c4}?*",
    ]
    .iter()
    .enumerate()
    .find_map(|(y, row)| Some((row.chars().position(|r| r == c)? as i32, y as i32)))
}
/// Where each letter of a text is, or `None` when it has one the skin can't write (Japanese,
/// Russian...). An accent the skin doesn't have is left out, as Winamp does: É is E.
pub fn spell(text: &str) -> Option<Vec<(i32, i32)>> {
    let mut out = vec![];
    for c in text.chars().flat_map(char::to_uppercase) {
        if let Some(at) = letter(c) {
            out.push(at);
            continue;
        }
        let from = out.len();
        for x in c.nfd().filter(|x| !is_combining_mark(*x)) {
            out.push(letter(x)?)
        }
        if out.len() == from {
            return None;
        }
    }
    Some(out)
}
/// Can this text.bmp be written with?
pub fn has_letters(text: Option<&Pic>) -> bool {
    text.is_some_and(|t| t.reaches(155, 18))
}
/// Is there anything to see where its A to Z are? Some skins have one flat colour there: the
/// song's name would be missing.
pub fn letters_drawn(text: &Pic) -> bool {
    let first = text.at(0, 0);
    (0..6).any(|y| (0..130).any(|x| text.at(x, y) != first))
}
/// Words painted on a flat display, on the spot where the song goes: they are covered. A picture
/// that goes on behind the song stays as it is.
pub fn painted(spot: &Pic, back: Rgb) -> bool {
    let (mut n, mut odd, mut long) = (HashMap::<Rgb, usize>::new(), 0, 0);
    for y in 0..spot.h {
        let mut run = 0;
        for x in 0..spot.w {
            let c = spot.at(x, y);
            if super::picture::apart(c, back) <= 24 {
                run = 0;
                continue;
            }
            *n.entry(c).or_default() += 1;
            odd += 1;
            run += 1;
            long = long.max(run);
        }
    }
    let (all, odd) = ((spot.w * spot.h) as f64, odd as f64);
    let most = n.values().max().copied().unwrap_or(0) as f64;
    // (letters: one colour, short strokes, less than half of it)
    odd > all * 0.05 && odd < all * 0.5 && long <= 8 && most > odd * 0.6
}
pub fn painted_at(text: Option<&Pic>, main: Option<&Pic>, x: i32, y: i32, w: i32) -> bool {
    match (text.filter(|t| t.reaches(155, 6)), main) {
        (Some(t), Some(m)) => painted(&m.part(x, y, w, 6), t.at(152, 0)),
        _ => false,
    }
}

type Polygon = Vec<(i32, i32)>;
/// A piece of a window: x, y, width, height.
pub type Rect = [i32; 4];
/// region.txt: one or more polygons for each window, by its name in small letters.
pub fn regions(text: &str) -> BTreeMap<String, Vec<Polygon>> {
    let numbers = |s: &str| -> Vec<i32> {
        let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
        while i < b.len() {
            let from = i;
            if b[i] == b'-' && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
                i += 1
            }
            while b.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1
            }
            match i == from {
                true => i += 1,
                false => out.push(s[from..i].parse().unwrap_or(0)),
            }
        }
        out
    };
    let mut found: BTreeMap<String, [Option<Vec<i32>>; 2]> = BTreeMap::new();
    let mut section = String::new();
    for line in text.split('\n').map(str::trim) {
        if line.is_empty() || line.starts_with(';') || line.starts_with("//") {
            continue;
        }
        if let Some(end) = line
            .strip_prefix('[')
            .and_then(|l| l.char_indices().skip(1).find(|c| c.1 == ']'))
        {
            section = line[1..1 + end.0].to_lowercase();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let at = match key.trim_end().to_ascii_lowercase().as_str() {
            "numpoints" => 0,
            "pointlist" => 1,
            _ => continue,
        };
        if !section.is_empty() {
            // (said twice: the first one counts)
            found.entry(section.clone()).or_default()[at].get_or_insert_with(|| numbers(value));
        }
    }
    let mut out = BTreeMap::new();
    for (name, [counts, points]) in found {
        let (points, mut i, mut list) = (points.unwrap_or_default(), 0, vec![]);
        for n in counts.unwrap_or_default() {
            let mut one = vec![];
            for _ in 0..n {
                let Some(p) = points.get(i..i + 2) else {
                    break;
                };
                one.push((p[0], p[1]));
                i += 2
            }
            if one.len() > 2 {
                list.push(one)
            }
        }
        if !list.is_empty() {
            out.insert(name, list);
        }
    }
    out
}
/// The polygons as whole pixels in a `w` x `h` window, rows that are the same put together.
/// `None`: all of it, or next to nothing (some skins hid a window that way).
pub fn rects(polys: &[Polygon], w: i32, h: i32) -> Option<Vec<Rect>> {
    let (mut out, mut last, mut area) = (Vec::<Rect>::new(), vec![], 0);
    for y in 0..h {
        let (mut on, mid) = (vec![false; w as usize], y as f64 + 0.5);
        for p in polys {
            let mut xs = vec![];
            for (i, (x0, y0)) in p.iter().enumerate() {
                let (x1, y1) = p[(i + 1) % p.len()];
                let (x0, y0, x1, y1) = (*x0 as f64, *y0 as f64, x1 as f64, y1 as f64);
                if (y0 <= mid) != (y1 <= mid) {
                    xs.push(x0 + (mid - y0) * (x1 - x0) / (y1 - y0))
                }
            }
            xs.sort_by(f64::total_cmp);
            for x in xs.chunks_exact(2) {
                let [from, to] = [x[0], x[1]].map(|x| round(x).clamp(0., w as f64) as usize);
                if from < to {
                    on[from..to].fill(true)
                }
            }
        }
        let (mut runs, mut x) = (vec![], 0);
        while x < w {
            let from = x;
            while x < w && on[x as usize] {
                x += 1
            }
            if x > from {
                runs.push((from, x - from));
                area += x - from
            }
            x += 1
        }
        if !runs.is_empty() && runs == last {
            let n = out.len() - runs.len();
            out[n..].iter_mut().for_each(|r| r[3] += 1)
        } else {
            out.extend(runs.iter().map(|(x, w)| [*x, y, *w, 1]))
        }
        last = runs
    }
    (area != w * h && area as f64 >= (w * h) as f64 * 0.1).then_some(out)
}

/// How a title is written: its colour, what is round its letters, and what lies under them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tone {
    pub ink: Rgb,
    /// A soft edge, where the bar is busy or close to the letters.
    pub edge: Option<Rgb>,
    /// A glow, for light letters of the window in front.
    pub glow: Option<Rgb>,
    /// A quiet piece of the bar's own colour, over stripes or a drawing.
    pub plate: Option<Rgb>,
    pub(super) back: Option<Rgb>,
}

impl Tone {
    pub fn ink(&self, built_in: bool) -> Rgb {
        match self.back {
            Some(back) if !built_in => toned(self.ink, back, 4.5),
            _ => self.ink,
        }
    }
}
/// The colour most of a title's letters have; `back`: what is behind them on each row.
pub fn ink(d: &Pic, back: &dyn Fn(i32) -> Rgb) -> Option<Rgb> {
    let (mut n, mut tot): (Vec<(Rgb, f64, [f64; 4])>, _) = (vec![], 0);
    for y in 0..d.h {
        let (b, mut seen) = (back(y), HashMap::new());
        for x in 0..d.w {
            let rgb = d.at(x, y);
            let c = *seen.entry(rgb).or_insert_with(|| contrast(rgb, b));
            if c < 1.8 {
                continue;
            }
            let q = rgb.map(|v| v >> 4);
            let at = n.iter().position(|e| e.0 == q).unwrap_or_else(|| {
                n.push((q, 0., [0.; 4]));
                n.len() - 1
            });
            n[at].1 += c.sqrt();
            tot += 1;
            for k in 0..3 {
                n[at].2[k] += rgb[k] as f64
            }
            n[at].2[3] += 1.;
        }
    }
    if tot < 40 {
        return None;
    }
    n.sort_by(|a, b| b.1.total_cmp(&a.1));
    let s = n[0].2;
    Some(std::array::from_fn(|k| round(s[k] / s[3]) as u8))
}
/// The two colours for a title on these bars, lit and dim. `pairs`: what the skin's own titles
/// have, the best first.
pub fn title_tones(
    bar: Rgb,
    bar0: Rgb,
    pairs: &[(Option<Rgb>, Option<Rgb>)],
    more: &[Rgb],
) -> (Rgb, Rgb) {
    let reads = |a: &Option<Rgb>| a.is_some_and(|a| contrast(a, bar) >= 3.);
    let differ = |p: &&(Option<Rgb>, Option<Rgb>)| matches!(p, (Some(a), Some(b)) if contrast(*a, *b) >= 1.25);
    let (a, b) = pairs
        .iter()
        .find(|p| differ(p) && reads(&p.0))
        .or_else(|| pairs.iter().find(|p| reads(&p.0)))
        .copied()
        .unwrap_or_default();
    let want: Vec<Rgb> = a.into_iter().chain(more.iter().copied()).collect();
    let on = readable(bar, 3., &want);
    let dim = mix(on, bar0, 0.5);
    // (dim: never brighter than the lit one, always still there)
    let off = [b, Some(dim), Some(mix(on, bar0, 0.3))]
        .into_iter()
        .flatten()
        .find(|c| {
            contrast(*c, bar0) >= 2.2
                && contrast(*c, on) >= 1.25
                && contrast(*c, bar0) < contrast(on, bar) * 1.05
        });
    (on, off.unwrap_or_else(|| toned(dim, bar0, 2.4)))
}
/// The titles of the other windows: lit in the window you use, dim in the others.
pub fn titles(
    pledit: Option<&Pic>,
    eqmain: Option<&Pic>,
    gen: Option<&Pic>,
    col: &Colors,
) -> [Tone; 2] {
    let row = |d: &Pic, y: i32| (0..d.w).map(|x| d.at(x, y)).collect::<Vec<_>>();
    let playlist = |y: i32| {
        let (d, b) = (
            pledit?.cut(26, y + 2, 100, 10)?,
            pledit?.cut(127, y + 2, 25, 10)?,
        );
        ink(&d, &|r| middle(&row(&b, r)))
    };
    let equalizer = |y: i32| {
        let d = eqmain?.cut(30, y + 2, 215, 10)?;
        ink(&d, &|r| middle(&row(&d, r)))
    };
    // The bar the title lies on: its usual colour, and how much goes on in it.
    let (from, x) = if gen.is_some() {
        (gen, 52)
    } else {
        (pledit, 127)
    };
    // (a bar that is shaded from top to bottom isn't busy: only what changes along it)
    let bar = |y: i32| -> (Rgb, f64, f64) {
        let Some(d) = from.and_then(|p| p.cut(x, y + 3, 25, 8)) else {
            return ([128; 3], 0., 0.);
        };
        let all: Vec<Rgb> = (0..8).flat_map(|r| row(&d, r)).collect();
        let n = all.len() as f64;
        let avg = all.iter().map(|c| lum(*c)).sum::<f64>() / n;
        let var = all.iter().map(|c| (lum(*c) - avg).powi(2)).sum::<f64>() / n;
        let along = (0..8)
            .map(|r| {
                let row = row(&d, r);
                let mid = lum(middle(&row));
                row.iter().map(|c| (lum(*c) - mid).powi(2)).sum::<f64>()
            })
            .sum::<f64>();
        // (or hard lines across it, which would strike the words through)
        let mids: Vec<f64> = (0..8).map(|r| lum(middle(&row(&d, r)))).collect();
        let lines = mids.windows(2).any(|m| (m[0] - m[1]).abs() > 40.);
        let var = var.sqrt();
        (middle(&all), var, if lines { var } else { (along / n).sqrt() })
    };
    let ((b1, n1, a1), (b0, n0, a0)) = (bar(0), bar(21));
    let pairs = [
        (playlist(0), playlist(21)),
        (equalizer(134), equalizer(149)),
    ];
    let (on, off) = title_tones(b1, b0, &pairs, &[col["plNormal"], col["winText"]]);
    let bright = |[r, g, b]: Rgb| r as f64 * 0.3 + g as f64 * 0.6 + b as f64 * 0.1;
    let edge = |c: Rgb, b: Rgb| mix(b, if bright(c) > bright(b) { BLACK } else { WHITE }, 0.6);
    let plate = |b: Rgb, busy: f64| (busy > 26. && gen.is_none()).then_some(b);
    [
        Tone {
            ink: on,
            edge: (n1 > 14. || contrast(on, b1) < 4.).then(|| edge(on, b1)),
            glow: (bright(on) > bright(b1)).then(|| mix(on, WHITE, 0.25)),
            plate: plate(b1, a1),
            back: Some(b1),
        },
        Tone {
            ink: off,
            edge: (n0 > 26. || contrast(off, b0) < 2.6).then(|| edge(off, b0)),
            glow: None,
            plate: plate(b0, a0),
            back: Some(b0),
        },
    ]
}

/// One of the playlist's buttons that open a strip of small ones: how far its button is from the
/// left (`right`: from the right), where the strip is in pledit.bmp, and the line left of it.
pub struct Strip {
    pub at: i32,
    pub right: bool,
    pub x: i32,
    pub bar: i32,
    /// The row of each item in the picture, from top to bottom.
    pub rows: &'static [i32],
    /// What they say, for a look without a picture of them. (LIST opens a menu instead)
    pub words: &'static [&'static [&'static str]],
}
/// ADD, REM, SEL, MISC, LIST.
pub const STRIPS: [Strip; 5] = [
    Strip {
        at: 14,
        right: false,
        x: 0,
        bar: 48,
        rows: &[111, 130, 149],
        words: &[&["ADD", "URL"], &["ADD", "DIR"], &["ADD", "FILE"]],
    },
    Strip {
        at: 43,
        right: false,
        x: 54,
        bar: 100,
        rows: &[111, 130, 149, 168],
        words: &[&["REM", "ALL"], &["CROP"], &["REM", "SEL"], &["REM", "MISC"]],
    },
    Strip {
        at: 72,
        right: false,
        x: 104,
        bar: 150,
        rows: &[111, 130, 149],
        words: &[&["INV", "SEL"], &["SEL", "ZERO"], &["SEL", "ALL"]],
    },
    Strip {
        at: 101,
        right: false,
        x: 154,
        bar: 200,
        rows: &[111, 130, 149],
        words: &[&["SORT", "LIST"], &["FILE", "INF"], &["MISC", "OPTS"]],
    },
    Strip {
        at: 22,
        right: true,
        x: 204,
        bar: 250,
        rows: &[111, 130, 149],
        words: &[],
    },
];
/// Which of them this skin has drawn. (an empty piece of the sheet is one colour)
pub fn strips(p: Option<&Pic>) -> [bool; 5] {
    let Some(p) = p.filter(|p| p.reaches(253, 167)) else {
        return [false; 5];
    };
    std::array::from_fn(|i| {
        STRIPS[i].rows.iter().all(|y| {
            y + 18 <= p.h
                && [0, 23]
                    .iter()
                    .all(|d| p.colors(STRIPS[i].x + d, *y, 22, 18).len() > 1)
        })
    })
}
/// What a skin has besides the usual.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Has {
    /// A rolled-up equalizer (eq_ex.bmp).
    pub eq_shade: bool,
    /// A rolled-up playlist.
    pub list_shade: bool,
    /// The small display of a wide playlist.
    pub list_vis: bool,
    /// The second title bar.
    pub egg: bool,
    /// Words painted behind the song, and behind kbps and kHz.
    pub over_song: bool,
    pub over_rate: bool,
    /// Pictures of the equalizer's sliders.
    pub sliders: bool,
    /// A display that is dark.
    pub dark: bool,
}
impl Has {
    pub fn of(pic: &dyn Fn(&str) -> Option<Pic>, col: &Colors) -> Self {
        let many = |p: &Option<Pic>, x: i32, y: i32, w: i32, h: i32| {
            p.as_ref()
                .is_some_and(|p| p.reaches(x + w, y + h) && p.colors(x, y, w, h).len() > 2)
        };
        let (eq_ex, list, eq) = (pic("eq_ex"), pic("pledit"), pic("eqmain"));
        let (text, main) = (pic("text"), pic("main"));
        let words = |x, y, w| painted_at(text.as_ref(), main.as_ref(), x, y, w);
        Self {
            eq_shade: many(&eq_ex, 0, 0, 275, 14) && eq_ex.as_ref().is_some_and(|p| p.h >= 56),
            list_shade: list
                .as_ref()
                .is_some_and(|p| p.reaches(149, 71) && p.colors(99, 42, 50, 14).len() > 1),
            list_vis: many(&list, 205, 0, 75, 38),
            egg: many(&pic("titlebar"), 27, 57, 275, 14),
            over_song: words(111, 27, 154),
            over_rate: words(111, 43, 15) || words(156, 43, 10),
            sliders: eq.is_some_and(|p| p.h >= 290),
            dark: !light(col["lcdBg"], 40.),
        }
    }
}
