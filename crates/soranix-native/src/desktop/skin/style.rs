//! Titles in the style of the skin's own: how high, bold and slanted the letters of its playlist's
//! title are, their colours from top to bottom, and what is drawn round them. For skins without
//! letters for the other windows (gen.bmp).
use super::{
    picture::{contrast, lum, middle, mix, Pic, Rgb},
    Words,
};
use gtk::{cairo, pango};

/// How many rows of a title bar are looked at.
const BAR: i32 = 14;
/// Lower letters are the small ones that Soranix has itself.
const LOWEST: i32 = 6;
/// How high they are written: smaller ones can't be read, bigger ones fill the bar.
const HIGH: (i32, i32) = (7, 9);

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// The first row of the letters in the bar, and one colour for each of their rows: in the
    /// window you use, and in the others.
    pub top: i32,
    pub rows: [Vec<Rgb>; 2],
    pub edge: [Option<Rgb>; 2],
    pub bold: bool,
    pub slanted: bool,
}

/// Where the letters are: what is clearly lighter (or darker) than its row of the bar.
struct Mask {
    w: i32,
    h: i32,
    on: Vec<bool>,
}
impl Mask {
    fn at(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h && self.on[(y * self.w + x) as usize]
    }
    fn row(&self, y: i32) -> i32 {
        (0..self.w).filter(|x| self.at(*x, y)).count() as i32
    }
    fn of(d: &Pic, back: &[Rgb], lighter: bool) -> Self {
        let far = |x, y| (lum(d.at(x, y)) - lum(back[y as usize])) * if lighter { 1. } else { -1. };
        let all = |y| (0..d.w).map(move |x| (x, y));
        let mut most: Vec<f64> = (0..d.h).flat_map(all).map(|(x, y)| far(x, y)).collect();
        most.sort_by(f64::total_cmp);
        // (the strongest are the letters' insides, half of that is their soft rim)
        let strong = most[most.len() * 95 / 100].max(50.);
        let on = (0..d.h).flat_map(all).map(|(x, y)| far(x, y) > strong * 0.5).collect();
        Self { w: d.w, h: d.h, on }
    }
    /// The rows of the letters, without what lies above or below them.
    fn band(&self) -> Option<(i32, i32)> {
        let most = (0..self.h).map(|y| self.row(y)).max()?;
        let full = |y: i32| self.row(y) * 4 >= most;
        let (mut best, mut from) = ((0, 0), None);
        for y in 0..=self.h {
            match (y < self.h && full(y), from) {
                (true, None) => from = Some(y),
                (false, Some(a)) => {
                    if y - a > best.1 {
                        best = (a, y - a)
                    }
                    from = None
                }
                _ => {}
            }
        }
        Some(best)
    }
    /// The first row, width and height of everything that hangs together.
    fn pieces(&self) -> Vec<(i32, i32, i32)> {
        let (mut seen, mut out) = (vec![false; self.on.len()], vec![]);
        for start in 0..self.on.len() {
            if !self.on[start] || seen[start] {
                continue;
            }
            seen[start] = true;
            let (mut todo, mut b) = (vec![start as i32], [i32::MAX, i32::MIN, i32::MAX, i32::MIN]);
            while let Some(i) = todo.pop() {
                let (x, y) = (i % self.w, i / self.w);
                b = [b[0].min(x), b[1].max(x), b[2].min(y), b[3].max(y)];
                for (nx, ny) in (-1..2).flat_map(|dy| (-1..2).map(move |dx| (x + dx, y + dy))) {
                    let n = (ny * self.w + nx) as usize;
                    if self.at(nx, ny) && !seen[n] {
                        seen[n] = true;
                        todo.push(n as i32)
                    }
                }
            }
            out.push((b[2], b[1] - b[0] + 1, b[3] - b[2] + 1))
        }
        out
    }
    /// How sharply the columns stand out when every row is moved by its height times `slant`.
    fn upright(&self, slant: f64) -> f64 {
        let mut n = vec![0f64; (self.w + 2 * self.h) as usize];
        for y in 0..self.h {
            let by = ((y - self.h) as f64 * slant).round() as i32 + self.h;
            for x in (0..self.w).filter(|x| self.at(*x, y)) {
                n[(x + by) as usize] += 1.
            }
        }
        n.iter().map(|v| v * v).sum()
    }
    /// How wide its strokes are, on average.
    fn stroke(&self) -> f64 {
        let (mut ink, mut runs) = (0, 0);
        for y in 0..self.h {
            for x in (0..self.w).filter(|x| self.at(*x, y)) {
                ink += 1;
                runs += i32::from(!self.at(x - 1, y))
            }
        }
        ink as f64 / runs.max(1) as f64
    }
}

/// The style of the title that is drawn at `x`, `w` wide, in a bar of `d` (`rows`: where the lit
/// and the dim one begin). `back`: the bar without a title, for each row of both.
fn read(d: &Pic, (x, w): (i32, i32), rows: [i32; 2], back: [&[Rgb]; 2]) -> Option<Style> {
    let lit = d.cut(x, rows[0], w, BAR)?;
    let dim = d.cut(x, rows[1], w, BAR)?;
    let one = |lighter: bool| {
        let all = Mask::of(&lit, back[0], lighter);
        let (top, high) = all.band()?;
        let part = |high: i32| {
            let from = (top * w) as usize;
            Mask { w, h: high, on: all.on[from..from + (high * w) as usize].to_vec() }
        };
        // Most letters are capitals or as high as one; what hangs under the line (y, p) is left out.
        let mut tall: Vec<i32> = part(high).pieces().iter().filter(|p| p.0 < 2 && p.2 > 3).map(|p| p.2).collect();
        tall.sort();
        let high = tall.get(tall.len() / 2).copied().unwrap_or(high);
        if high < LOWEST || high > 11 {
            return None;
        }
        let m = part(high);
        // Letters: several of the same height, side by side, with room in between.
        let pieces = m.pieces();
        let whole = pieces.iter().filter(|p| p.2 >= high - 1).count();
        let ink = m.on.iter().filter(|v| **v).count() as f64;
        let wide = pieces.iter().map(|p| p.1).max()?;
        let across = pieces.iter().map(|p| p.1).sum::<i32>() as f64;
        let fits = whole >= 4
            && whole * 2 >= pieces.len()
            && wide <= high * 6
            && (0.25..0.8).contains(&(ink / (across * high as f64)));
        fits.then_some((top, m))
    };
    let (top, m) = match one(true) {
        Some(m) => m,
        None => one(false)?,
    };
    let high = m.h;
    // One colour for each row: the middle one of the stronger half of its pixels.
    let ink = |p: &Pic, y: i32, back: Rgb| -> Option<Rgb> {
        let mut c: Vec<Rgb> = (0..w).filter(|x| m.at(*x, y)).map(|x| p.at(x, top + y)).collect();
        c.sort_by(|a, b| contrast(*b, back).total_cmp(&contrast(*a, back)));
        c.truncate(c.len().div_ceil(2));
        (!c.is_empty()).then(|| middle(&c))
    };
    let colors = |p: &Pic, back: &[Rgb]| -> Option<Vec<Rgb>> {
        (0..high).map(|y| ink(p, y, back[(top + y) as usize])).collect()
    };
    let reads = |rows: &[Rgb], back: &[Rgb]| {
        let all = rows.iter().zip(&back[top as usize..]);
        all.map(|(c, b)| contrast(*c, *b)).sum::<f64>() / high as f64
    };
    let mut on = colors(&lit, back[0])?;
    // What is right beside the letters: an outline or a shadow, when it isn't the bar itself.
    let edge = |p: &Pic, back: &[Rgb], rows: &[Rgb]| -> Option<Rgb> {
        let mut c = vec![];
        let mut b = vec![];
        for y in 0..high {
            for x in (1..w - 1).filter(|x| !m.at(*x, y) && (m.at(x - 1, y) || m.at(x + 1, y))) {
                c.push(p.at(x, top + y));
                b.push(back[(top + y) as usize])
            }
        }
        let (c, b, ink) = (middle(&c), middle(&b), middle(rows));
        let other_way = (lum(c) - lum(b)) * (lum(ink) - lum(b)) < 0.;
        (other_way && contrast(c, b) >= 1.25).then_some(c)
    };
    // (an outline helps letters that are close to their bar)
    if reads(&on, back[0]) < if edge(&lit, back[0], &on).is_some() { 2. } else { 3. } {
        return None;
    }
    let row = |c: Rgb, y: usize, back: &[Rgb]| contrast(c, back[top as usize + y]);
    // (a row that gets lost in the bar takes the colour of the one before it)
    for y in (0..on.len()).filter(|y| row(on[*y], *y, back[0]) < 1.8).collect::<Vec<_>>() {
        let clear = |n: &usize| row(on[*n], y, back[0]) >= 1.8;
        if let Some(n) = (0..on.len()).filter(clear).min_by_key(|n| n.abs_diff(y)) {
            on[y] = on[n]
        }
    }
    // (dim ones that can hardly be seen: the lit ones, closer to their bar)
    let off = colors(&dim, back[1]).filter(|off| (0..off.len()).all(|y| row(off[y], y, back[1]) >= 1.9));
    let off = off.unwrap_or_else(|| {
        let all = on.iter().zip(&back[1][top as usize..]);
        all.map(|(c, b)| mix(*c, *b, 0.4)).collect()
    });
    let edge = [edge(&lit, back[0], &on), edge(&dim, back[1], &off)];
    let plain = m.upright(0.);
    let slanted = [0.15, 0.2, 0.25, 0.3, 0.35, 0.4].iter().any(|s| m.upright(*s) > plain * 1.03);
    if high == LOWEST && !slanted && edge[0].is_none() {
        // (plain and small: Soranix's own letters are like that)
        return None;
    }
    // The same middle, in a height that fits.
    let drawn = high.clamp(HIGH.0, HIGH.1);
    let fit = |rows: Vec<Rgb>| (0..drawn).map(|y| rows[(y * high / drawn) as usize]).collect();
    Some(Style {
        top: (top + (high - drawn) / 2).clamp(2, BAR - 1 - drawn),
        bold: m.stroke() >= high as f64 * 0.21,
        slanted,
        rows: [on, off].map(fit),
        edge,
    })
}

/// Out of the playlist's title.
pub fn of(pledit: Option<&Pic>) -> Option<Style> {
    let p = pledit?;
    // The bar beside the title.
    let bar = |y0: i32| -> Option<Vec<Rgb>> {
        let d = p.cut(127, y0, 25, BAR)?;
        Some((0..BAR).map(|y| middle(&(0..25).map(|x| d.at(x, y)).collect::<Vec<_>>())).collect())
    };
    let (on, off) = (bar(0)?, bar(21)?);
    read(p, (26, 100), [0, 21], [&on, &off])
}

impl Style {
    /// `title` in this style, in the skin's own pixels, and how far above the letters it begins.
    /// `None`: it is wider than `room`.
    pub fn write(&self, title: &str, room: i32, front: bool) -> Option<(Pic, i32)> {
        let rows = &self.rows[usize::from(!front)];
        let edge = self.edge[usize::from(!front)];
        let high = rows.len() as i32;
        let paper = |w: i32| {
            let s = cairo::ImageSurface::create(cairo::Format::ARgb32, w, high + 6).ok()?;
            let c = cairo::Context::new(&s).ok()?;
            Some((s, c))
        };
        // Capitals of these fonts are 0.73 of their size.
        let mut font = pango::FontDescription::from_string("Verdana, DejaVu Sans, Arial");
        font.set_absolute_size(high as f64 / 0.73 * pango::SCALE as f64);
        if self.bold {
            font.set_weight(pango::Weight::Bold)
        }
        if self.slanted {
            font.set_style(pango::Style::Italic)
        }
        let (_, c) = paper(1)?;
        let words = Words::of(&c, &title.to_uppercase(), &font);
        // (a long title in a narrow window: a bit narrower)
        let narrow = ((room - 6) as f64 / words.width.max(1.)).min(1.);
        if narrow < 0.78 {
            return None;
        }
        let w = (words.width * narrow).ceil() as i32 + 6;
        let (mut s, c) = paper(w)?;
        c.translate(3., 0.);
        c.scale(narrow, 1.);
        c.set_source_rgb(1., 1., 1.);
        let words = Words::of(&c, &title.to_uppercase(), &font);
        words.show(&c, 0., (high + 3) as f64);
        drop((words, c));
        s.flush();
        let stride = s.stride() as usize;
        let data = s.data().ok()?;
        let ink = |x: i32, y: i32| -> f64 {
            if x < 0 || y < 0 || x >= w || y >= high + 6 {
                return 0.;
            }
            data[y as usize * stride + x as usize * 4 + 3] as f64 / 255.
        };
        let mut out = Pic::new(w, high + 6);
        for y in 0..high + 6 {
            let color = rows[(y - 3).clamp(0, high - 1) as usize];
            for x in 0..w {
                let a = ink(x, y);
                let round = [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)];
                let near = round.iter().map(|(dx, dy)| ink(x + dx, y + dy)).fold(a, f64::max);
                let under = if edge.is_some() { near * 0.85 } else { 0. };
                let all = a + under * (1. - a);
                if all <= 0.01 {
                    continue;
                }
                let c = mix(edge.unwrap_or(color), color, a / all);
                let i = ((y * w + x) * 4) as usize;
                out.px[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], (all * 255.).round() as u8])
            }
        }
        Some((out, 3))
    }
}
