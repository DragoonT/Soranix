use super::{font, services, Player};
use gstreamer::State;
use gtk::{
    cairo,
    gdk::prelude::{GdkContextExt, GdkPixbufExt},
    gdk_pixbuf::Pixbuf,
};
use std::{
    cell::{OnceCell, RefCell},
    collections::HashMap,
    io::Read,
    sync::OnceLock,
};
pub const SKINS: &[(&str, &[u8])] = &[
    ("Classic", include_bytes!("../../assets/skins/Classic.wsz")),
    (
        "Classic Amber",
        include_bytes!("../../assets/skins/Classic Amber.wsz"),
    ),
    (
        "Classic Cherry",
        include_bytes!("../../assets/skins/Classic Cherry.wsz"),
    ),
    (
        "Classic Emerald",
        include_bytes!("../../assets/skins/Classic Emerald.wsz"),
    ),
    (
        "Bento Classified",
        include_bytes!("../../assets/skins/Bento Classified.wsz"),
    ),
    (
        "Nucleo NLog",
        include_bytes!("../../assets/skins/Nucleo NLog.wsz"),
    ),
];
/// One skin bitmap. Its pixels and its cairo surface are prepared once: converting the
/// whole sheet for every blit and every sampled pixel made each redraw copy megabytes.
pub struct Sheet {
    pix: Pixbuf,
    bytes: OnceCell<gtk::glib::Bytes>,
    surface: OnceCell<Option<cairo::Surface>>,
}
impl std::ops::Deref for Sheet {
    type Target = Pixbuf;
    fn deref(&self) -> &Pixbuf {
        &self.pix
    }
}
impl Sheet {
    fn new(pix: Pixbuf) -> Self {
        Self {
            pix,
            bytes: OnceCell::new(),
            surface: OnceCell::new(),
        }
    }
    fn surface(&self) -> Option<&cairo::Surface> {
        self.surface
            .get_or_init(|| self.pix.create_surface(1, None::<&gtk::gdk::Window>))
            .as_ref()
    }
    fn rgb(&self, x: i32, y: i32) -> Option<[u8; 3]> {
        if x < 0 || y < 0 || self.pix.width() <= x || self.pix.height() <= y {
            return None;
        }
        let i = (self.pix.rowstride() * y + self.pix.n_channels() * x) as usize;
        self.bytes
            .get_or_init(|| self.pix.read_pixel_bytes())
            .get(i..i + 3)?
            .try_into()
            .ok()
    }
}
/// A loaded skin: its sheets and everything derived from them that every frame needs.
#[derive(Default)]
pub struct Sheets {
    map: HashMap<String, Sheet>,
    palette: OnceCell<SkinPalette>,
    logo: RefCell<Option<(usize, Pixbuf)>>,
    ink: OnceCell<[u8; 3]>,
    /// The playlist's colours (pledit.txt), when the skin has that file.
    list: Option<ListColors>,
    /// The 24 colours of the small visualizer (viscolor.txt).
    pub vis: Option<VisColors>,
}
/// The colours of the playlist: its text, the song that plays, the background, the selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ListColors {
    pub normal: [u8; 3],
    pub current: [u8; 3],
    pub back: [u8; 3],
    pub selected: [u8; 3],
}
/// 0 the background, 1 its dots, 2-17 the bars from the top row down, 18-22 the oscilloscope,
/// brightest in the middle, 23 the peaks.
pub type VisColors = [[u8; 3]; 24];
/// The colour of a row of the oscilloscope, counted down from the top of 16.
const SCOPE_ROW: [usize; 16] = [3, 3, 2, 2, 1, 1, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4];

/// `Normal=#00FF00` and the like, from pledit.txt.
fn list_colors(text: &str) -> ListColors {
    let mut c = ListColors {
        normal: [0, 255, 0],
        current: [255, 255, 255],
        back: [0, 0, 0],
        selected: [0, 0, 0xc6],
    };
    for line in text.lines() {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_start_matches('#');
        let Some(n) = value
            .get(..6)
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        else {
            continue;
        };
        let rgb = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        match name.trim().to_ascii_lowercase().as_str() {
            "normal" => c.normal = rgb,
            "current" => c.current = rgb,
            "normalbg" => c.back = rgb,
            "selectedbg" => c.selected = rgb,
            _ => {}
        }
    }
    c
}
/// The lines "r,g,b" of viscolor.txt.
fn vis_colors(text: &str) -> Option<VisColors> {
    let rows: Vec<[u8; 3]> = text
        .lines()
        .filter_map(|line| {
            let mut n = line.split(',').map(|part| {
                let digits = part.trim();
                let end = digits
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(digits.len());
                digits[..end].parse::<u32>().ok().map(|n| n.min(255) as u8)
            });
            Some([n.next()??, n.next()??, n.next()??])
        })
        .take(24)
        .collect();
    rows.try_into().ok()
}
/// How well two colours stand apart: 1 the same, 21 black on white.
fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let light = |c: [u8; 3]| {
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
/// A general window frame (laid out like gen.bmp) made from the playlist's own frame, for
/// skins without one: the playlist without its buttons and its scrollbar.
fn frame_from_playlist(p: &Pixbuf) -> Option<Pixbuf> {
    if p.width() < 276 || p.height() < 110 {
        return None;
    }
    let out = Pixbuf::new(p.colorspace(), p.has_alpha(), 8, 194, 86)?;
    out.fill(0x000000ff);
    let put = |sx: i32, sy: i32, w: i32, h: i32, x: i32, y: i32| {
        p.copy_area(sx, sy, w, h, &out, x, y);
    };
    // The title bars: the one in front, and the one behind other windows.
    for y in [0, 21] {
        put(0, y, 25, 20, 0, y);
        for x in [26, 52, 78, 104] {
            put(127, y, 25, 20, x, y)
        }
        put(153, y, 25, 20, 130, y);
    }
    // The sides, the right one without the 8 columns of the scrollbar.
    put(0, 42, 10, 29, 127, 42);
    put(11, 42, 1, 29, 137, 42);
    put(31, 42, 3, 29, 139, 42);
    put(46, 42, 5, 29, 142, 42);
    // The bottom: the line under the content, then the lowest rows of the playlist's bar.
    for (row, from) in (0..4).chain(28..38).enumerate() {
        let row = row as i32;
        for x in (0..125).step_by(25) {
            put(179, from, 25, 1, x, 42 + row);
            put(179, from, 25, 1, x, 57 + row);
        }
        put(179, from, 25, 1, 127, 72 + row);
        put(0, 72 + from, 11, 1, 0, 42 + row);
        put(256, 72 + from, 20, 1, 105, 57 + row);
    }
    put(52, 42, 9, 9, 148, 42);
    Some(out)
}
impl Sheets {
    /// Take the pictures this skin does not have from `other`. Its general window frame is
    /// left out: a skin without one gets a frame drawn in its own colours.
    pub fn fill_missing(&mut self, other: Sheets) {
        for (key, sheet) in other.map {
            if !matches!(key.as_str(), "gen" | "genex") {
                self.map.entry(key).or_insert(sheet);
            }
        }
        self.palette = OnceCell::new();
        self.ink = OnceCell::new();
        self.logo.take();
    }
    /// The playlist's colours; Winamp's own for a skin without pledit.txt.
    pub fn list(&self) -> ListColors {
        self.list.unwrap_or_else(|| list_colors(""))
    }
    /// The colour of the skin's own display letters (text.bmp), one that reads on its display.
    pub fn ink(&self) -> [u8; 3] {
        *self.ink.get_or_init(|| {
            const GREEN: [u8; 3] = [0, 0xe0, 0];
            // The letters' background is the most common colour of their top row.
            let own = self.colors("text", 0, 0, 155, 6);
            let rest = own.get(1..).unwrap_or_default();
            let mut ink = rest
                .iter()
                .find(|c| contrast(**c, own[0]) >= 2.)
                .or(rest.first())
                .copied()
                .unwrap_or(GREEN);
            if let Some(&under) = self.colors("main", 111, 27, 154, 6).first() {
                if contrast(ink, under) < 2. {
                    let other = [GREEN, [255; 3], [0; 3]];
                    ink = rest
                        .iter()
                        .chain(&other)
                        .find(|c| contrast(**c, under) >= 3.)
                        .copied()
                        .unwrap_or(ink)
                }
            }
            ink
        })
    }
    /// The colours in a part of a sheet, the most common first.
    fn colors(&self, key: &str, x: i32, y: i32, w: i32, h: i32) -> Vec<[u8; 3]> {
        let mut n: Vec<([u8; 3], usize)> = vec![];
        for (x, y) in (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))) {
            if let Some(rgb) = pixel(self, key, x, y) {
                match n.iter_mut().find(|(c, _)| *c == rgb) {
                    Some((_, count)) => *count += 1,
                    None => n.push((rgb, 1)),
                }
            }
        }
        n.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        n.into_iter().map(|(c, _)| c).collect()
    }
    /// The text, background and selection of the other windows' lists.
    pub fn items(&self) -> [[u8; 3]; 3] {
        let (l, at) = (self.list(), |x| pixel(self, "genex", x, 0));
        [
            at(50).unwrap_or(l.normal),
            at(48).unwrap_or(l.back),
            at(60).unwrap_or(l.selected),
        ]
    }
}
impl std::ops::Deref for Sheets {
    type Target = HashMap<String, Sheet>;
    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

#[derive(Clone, Debug, Default)]
pub struct SkinRegion {
    pub normal: Vec<Vec<(i32, i32)>>,
    pub windowshade: Vec<Vec<(i32, i32)>>,
    pub equalizer: Vec<Vec<(i32, i32)>>,
    pub equalizer_ws: Vec<Vec<(i32, i32)>>,
}

#[derive(Clone, Copy, Debug)]
pub struct SkinPalette {
    pub panel: [u8; 3],
    pub head: [u8; 3],
    pub field: [u8; 3],
    pub label: [u8; 3],
    pub selected: [u8; 3],
    pub border_hi: [u8; 3],
    pub border_lo: [u8; 3],
}

fn shift_rgb([r, g, b]: [u8; 3], delta: i16) -> [u8; 3] {
    [
        (r as i16 + delta).clamp(0, 255) as u8,
        (g as i16 + delta).clamp(0, 255) as u8,
        (b as i16 + delta).clamp(0, 255) as u8,
    ]
}

fn blend_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let mix = |x: u8, y: u8| ((x as f32 * (1. - t) + y as f32 * t).round().clamp(0., 255.)) as u8;
    [mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2])]
}

fn rgb_to_hsl([r, g, b]: [u8; 3]) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255., g as f32 / 255., b as f32 / 255.);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let l = (mx + mn) * 0.5;
    let s = if d == 0. {
        0.
    } else {
        d / (1. - (2. * l - 1.).abs())
    };
    let mut h = if d == 0. {
        0.
    } else if (mx - r).abs() < f32::EPSILON {
        ((g - b) / d) % 6.
    } else if (mx - g).abs() < f32::EPSILON {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    h *= 60.;
    if h < 0. {
        h += 360.;
    }
    (h, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    let a = s * l.min(1. - l);
    let f = |n: f32| {
        let k = (n + h / 30.) % 12.;
        let v = l - a * (k - 3.).min(9. - k).clamp(-1., 1.);
        (v * 255.).round().clamp(0., 255.) as u8
    };
    [f(0.), f(8.), f(4.)]
}

fn service_rgb(service: usize) -> [u8; 3] {
    let v = u32::from_str_radix(&services::COLORS[service][1..], 16).unwrap_or(0x33ff33);
    [
        ((v >> 16) & 255) as u8,
        ((v >> 8) & 255) as u8,
        (v & 255) as u8,
    ]
}

fn badge_rgba() -> Option<&'static (u32, u32, Vec<u8>)> {
    static BADGE: OnceLock<Option<(u32, u32, Vec<u8>)>> = OnceLock::new();
    BADGE
        .get_or_init(|| {
            let img = image::load_from_memory(include_bytes!("../../assets/icons/badge.png"))
                .ok()?
                .into_rgba8();
            let (w, h) = img.dimensions();
            Some((w, h, img.into_raw()))
        })
        .as_ref()
}

fn sample_bolt_rgb(art: Option<&Sheets>, pal: SkinPalette) -> [u8; 3] {
    if let Some(sheets) = art {
        let mut best = (0u16, pal.selected);
        for y in 89..=107 {
            for x in 249..=267 {
                if let Some(rgb) = pixel(sheets, "main", x, y) {
                    let maxc = rgb[0].max(rgb[1]).max(rgb[2]) as u16;
                    let minc = rgb[0].min(rgb[1]).min(rgb[2]) as u16;
                    let sat = maxc - minc;
                    if sat > best.0 && maxc >= 90 {
                        best = (sat, rgb);
                    }
                }
            }
        }
        if best.0 >= 45 {
            return best.1;
        }
    }
    if pal.selected == [0x00, 0x00, 0xc6] {
        return [0xf0, 0xb8, 0x20];
    }
    pal.selected
}

fn logo_pixels(service: usize, art: Option<&Sheets>, pal: Option<SkinPalette>) -> Option<Pixbuf> {
    let (w, h, base) = badge_rgba()?;
    let (one, two) = if let Some(p) = pal {
        let bolt_rgb = sample_bolt_rgb(art, p);
        let (h, s, mut l) = rgb_to_hsl(bolt_rgb);
        if l < 0.42 {
            l = 0.52;
        } else if l > 0.78 {
            l = 0.65;
        }
        let accent = (h, s.max(0.45), l);
        (accent, accent)
    } else {
        let one = rgb_to_hsl(service_rgb(service));
        let two = if service == 2 {
            rgb_to_hsl([0x1a, 0x1a, 0x1a])
        } else {
            one
        };
        (one, two)
    };
    let mut pixels = base.clone();
    let half = *w as usize / 2;
    for (idx, px) in pixels.chunks_exact_mut(4).enumerate() {
        if px[3] < 8 {
            continue;
        }
        let (hue, sat, l) = rgb_to_hsl([px[0], px[1], px[2]]);
        if sat > 0.08 && (70.0..=170.0).contains(&hue) {
            let (th, ts, tl) = if idx % (*w as usize) < half { one } else { two };
            let nl = if l < 0.38 {
                tl * (l / 0.38) * 0.85
            } else if l > 0.62 {
                tl + (1. - tl) * ((l - 0.62) / 0.38) * 0.8
            } else {
                tl
            }
            .clamp(0., 1.);
            let [r, g, b] = hsl_to_rgb(th, ts, nl);
            px[0] = r;
            px[1] = g;
            px[2] = b;
        } else if let Some(p) = pal {
            let target = if l > 0.25 {
                blend_rgb(p.border_hi, p.label, 0.35)
            } else {
                p.border_lo
            };
            let tinted = blend_rgb([px[0], px[1], px[2]], target, 0.65);
            px[0] = tinted[0];
            px[1] = tinted[1];
            px[2] = tinted[2];
        }
    }
    Some(Pixbuf::from_mut_slice(
        pixels,
        gtk::gdk_pixbuf::Colorspace::Rgb,
        true,
        8,
        *w as i32,
        *h as i32,
        (*w * 4) as i32,
    ))
}

pub fn draw_pixel_logo(
    c: &cairo::Context,
    service: usize,
    art: Option<&Sheets>,
    pal: Option<SkinPalette>,
) {
    let Some((w, h, _)) = badge_rgba() else {
        return;
    };
    let cached = art.and_then(|a| {
        let logo = a.logo.borrow();
        logo.as_ref()
            .filter(|l| l.0 == service)
            .map(|l| l.1.clone())
    });
    let pix = cached.or_else(|| {
        let pix = logo_pixels(service, art, pal)?;
        if let Some(a) = art {
            a.logo.replace(Some((service, pix.clone())));
        }
        Some(pix)
    });
    let Some(pix) = pix else { return };
    let (bx, by) = if pal.is_some() {
        (247., 87.)
    } else {
        (248., 86.)
    };
    let _ = c.save();
    if let Some(p) = pal {
        let bg = art
            .and_then(|sheets| pixel(sheets, "main", 244, 98))
            .unwrap_or(p.panel);
        c.set_source_rgb(
            bg[0] as f64 / 255.,
            bg[1] as f64 / 255.,
            bg[2] as f64 / 255.,
        );
        c.move_to(bx + 11., by + 1.);
        c.line_to(bx + 21., by + 11.);
        c.line_to(bx + 11., by + 21.);
        c.line_to(bx + 1., by + 11.);
        c.close_path();
        let _ = c.fill();
    }
    c.set_source_pixbuf(&pix, bx, by);
    c.source().set_filter(cairo::Filter::Nearest);
    c.rectangle(bx, by, *w as f64, *h as f64);
    let _ = c.fill();
    let _ = c.restore();
}

pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn parse_nums(s: &str) -> Vec<i32> {
    s.split(|c: char| !c.is_ascii_digit() && c != '-')
        .filter(|tok| !tok.is_empty())
        .filter_map(|tok| tok.parse::<i32>().ok())
        .collect()
}

pub fn parse_region_txt(text: &str) -> SkinRegion {
    let mut out = SkinRegion::default();
    let mut section = String::new();
    let mut counts: HashMap<String, Vec<usize>> = HashMap::new();
    let mut points: HashMap<String, Vec<i32>> = HashMap::new();
    for raw in text.lines() {
        let line = raw.split([';', '#']).next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let vals = parse_nums(v);
        if key == "numpoints" {
            counts
                .entry(section.clone())
                .or_default()
                .extend(vals.into_iter().filter(|&n| n >= 3).map(|n| n as usize));
        } else if key == "pointlist" {
            points.entry(section.clone()).or_default().extend(vals);
        }
    }
    let build = |sec: &str| -> Vec<Vec<(i32, i32)>> {
        let Some(ns) = counts.get(sec) else {
            return vec![];
        };
        let Some(pts) = points.get(sec) else {
            return vec![];
        };
        let mut polys = vec![];
        let mut idx = 0usize;
        for &n in ns {
            if idx + n * 2 > pts.len() {
                break;
            }
            let mut poly = Vec::with_capacity(n);
            for k in 0..n {
                poly.push((pts[idx + k * 2], pts[idx + k * 2 + 1]));
            }
            idx += n * 2;
            polys.push(poly);
        }
        polys
    };
    out.normal = build("normal");
    out.windowshade = build("windowshade");
    out.equalizer = build("equalizer");
    out.equalizer_ws = build("equalizerws");
    out
}

pub fn region_from_bytes(bytes: &[u8]) -> SkinRegion {
    let Ok(mut z) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
        return SkinRegion::default();
    };
    for i in 0..z.len() {
        let Ok(f) = z.by_index(i) else {
            continue;
        };
        let name = f
            .name()
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if name == "region.txt" {
            let mut text = String::new();
            if f.take(512 * 1024).read_to_string(&mut text).is_ok() {
                return parse_region_txt(&text);
            }
        }
    }
    SkinRegion::default()
}

pub fn load_regions(name: &str) -> SkinRegion {
    if name == "Soranix" {
        return SkinRegion::default();
    }
    if let Some((_, data)) = SKINS.iter().find(|(n, _)| *n == name) {
        return region_from_bytes(data);
    }
    if !name.to_lowercase().ends_with(".wsz") || name.contains(['/', '\\']) {
        return SkinRegion::default();
    }
    let path = super::root().join("skins").join(name);
    if let Ok(bytes) = std::fs::read(path) {
        return region_from_bytes(&bytes);
    }
    SkinRegion::default()
}

pub fn build_shape_region(
    polys: &[Vec<(i32, i32)>],
    base_w: i32,
    base_h: i32,
    w: i32,
    h: i32,
) -> Option<cairo::Region> {
    if polys.is_empty() || w <= 0 || h <= 0 || base_w <= 0 || base_h <= 0 {
        return None;
    }
    let mut surface = cairo::ImageSurface::create(cairo::Format::A8, w, h).ok()?;
    {
        let c = cairo::Context::new(&surface).ok()?;
        let sx = w as f64 / base_w as f64;
        let sy = h as f64 / base_h as f64;
        c.set_source_rgba(1., 1., 1., 1.);
        for poly in polys {
            if let Some(&(x0, y0)) = poly.first() {
                c.move_to(x0 as f64 * sx, y0 as f64 * sy);
                for &(x, y) in &poly[1..] {
                    c.line_to(x as f64 * sx, y as f64 * sy);
                }
                c.close_path();
            }
        }
        let _ = c.fill();
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data().ok()?;
    let region = cairo::Region::create();
    let mut any = false;
    for y in 0..h {
        let row = &data[y as usize * stride..y as usize * stride + w as usize];
        let mut x = 0i32;
        while x < w {
            while x < w && row[x as usize] < 128 {
                x += 1;
            }
            let start = x;
            while x < w && row[x as usize] >= 128 {
                x += 1;
            }
            if x > start {
                any = true;
                let _ = region.union_rectangle(&cairo::RectangleInt::new(start, y, x - start, 1));
            }
        }
    }
    any.then_some(region)
}

pub fn palette(art: &Sheets) -> SkinPalette {
    *art.palette.get_or_init(|| sample_palette(art))
}
fn sample_palette(art: &Sheets) -> SkinPalette {
    if art.contains_key("genex") {
        let panel = pixel(art, "genex", 52, 0).unwrap_or([0x39, 0x39, 0x52]);
        let field = pixel(art, "genex", 48, 0).unwrap_or([0x00, 0x00, 0x00]);
        let head = pixel(art, "genex", 62, 0).unwrap_or([0x49, 0x49, 0x72]);
        let label = pixel(art, "genex", 64, 0).unwrap_or([0xff, 0xff, 0xff]);
        let selected = pixel(art, "genex", 60, 0).unwrap_or([0x00, 0x00, 0xc6]);
        return SkinPalette {
            panel,
            head,
            field,
            label,
            selected,
            border_hi: shift_rgb(panel, 44),
            border_lo: shift_rgb(panel, -44),
        };
    }
    // Without genex.bmp the playlist's colours stand in, as in Winamp.
    if let Some(l) = art.list {
        return SkinPalette {
            panel: l.back,
            head: l.back,
            field: l.back,
            label: l.normal,
            selected: l.selected,
            border_hi: shift_rgb(l.back, 64),
            border_lo: shift_rgb(l.back, -48),
        };
    }
    // Sample frame colors from the skin's own pledit/main bitmaps when both are absent.
    let mut sum = [0u64; 3];
    let mut count = 0u64;
    let mut best_sat = (0u16, [0x4a, 0x42, 0x38]);
    let sample_from = |key: &str,
                       coords: &[(i32, i32)],
                       sum: &mut [u64; 3],
                       count: &mut u64,
                       best: &mut (u16, [u8; 3])| {
        for &(x, y) in coords {
            if let Some(rgb) = pixel(art, key, x, y) {
                let lum = (rgb[0] as u16 + rgb[1] as u16 + rgb[2] as u16) / 3;
                if (24..=225).contains(&lum) {
                    sum[0] += rgb[0] as u64;
                    sum[1] += rgb[1] as u64;
                    sum[2] += rgb[2] as u64;
                    *count += 1;
                }
                let maxc = rgb[0].max(rgb[1]).max(rgb[2]) as u16;
                let minc = rgb[0].min(rgb[1]).min(rgb[2]) as u16;
                let sat = maxc - minc;
                if sat > best.0 && maxc > 60 {
                    *best = (sat, rgb);
                }
            }
        }
    };
    sample_from(
        "pledit",
        &[
            (6, 45),
            (6, 55),
            (14, 10),
            (30, 10),
            (130, 10),
            (60, 75),
            (100, 80),
        ],
        &mut sum,
        &mut count,
        &mut best_sat,
    );
    sample_from(
        "main",
        &[
            (10, 72),
            (100, 72),
            (180, 72),
            (240, 72),
            (150, 20),
            (200, 40),
            (12, 100),
            (250, 100),
        ],
        &mut sum,
        &mut count,
        &mut best_sat,
    );
    let panel = if count > 0 {
        [
            (sum[0] / count) as u8,
            (sum[1] / count) as u8,
            (sum[2] / count) as u8,
        ]
    } else {
        [0x39, 0x39, 0x52]
    };
    let lum = (panel[0] as u16 * 3 + panel[1] as u16 * 6 + panel[2] as u16) / 10;
    let head = shift_rgb(panel, if lum > 140 { -22 } else { 22 });
    let field = [
        (panel[0] / 7).min(24),
        (panel[1] / 7).min(24),
        (panel[2] / 7).min(24),
    ];
    let label = if lum > 165 {
        [0x18, 0x18, 0x18]
    } else {
        [0xf2, 0xf2, 0xf2]
    };
    let selected = if best_sat.0 >= 30 {
        shift_rgb(best_sat.1, -24)
    } else {
        shift_rgb(panel, 36)
    };
    SkinPalette {
        panel,
        head,
        field,
        label,
        selected,
        border_hi: shift_rgb(panel, 48),
        border_lo: shift_rgb(panel, -48),
    }
}
pub fn skin(bytes: &[u8]) -> Result<Sheets, String> {
    if bytes.len() > 20_000_000 {
        return Err("Skin exceeds 20 MB".into());
    }
    let mut z =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| "Invalid WSZ archive")?;
    if z.len() > 512 {
        return Err("Too many skin entries".into());
    }
    let mut map = HashMap::new();
    let (mut list, mut vis) = (None, None);
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(|_| "Invalid skin file")?;
        let name = f
            .name()
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(name.as_str(), "pledit.txt" | "viscolor.txt") {
            let mut text = vec![];
            if f.take(64 * 1024).read_to_end(&mut text).is_ok() {
                let text = String::from_utf8_lossy(&text);
                if name == "pledit.txt" {
                    list = Some(list_colors(&text))
                } else {
                    vis = vis_colors(&text)
                }
            }
            continue;
        }
        let Some(key) = name
            .strip_suffix(".bmp")
            .or_else(|| name.strip_suffix(".png"))
        else {
            continue;
        };
        // The digits with a minus sign win over the older ones, whichever comes first.
        let extended = key == "nums_ex";
        let key = if extended { "numbers" } else { key };
        if ![
            "main", "titlebar", "numbers", "volume", "posbar", "balance", "cbuttons", "shufrep",
            "monoster", "playpaus", "text", "gen", "genex", "pledit", "eqmain",
        ]
        .contains(&key)
            || (map.contains_key(key) && !extended)
        {
            continue;
        }
        let mut buf = vec![];
        f.take(4_000_001)
            .read_to_end(&mut buf)
            .map_err(|_| "Unreadable skin")?;
        if buf.len() > 4_000_000 {
            return Err("Oversized skin sheet".into());
        }
        // One damaged picture should not lose the whole skin: the player works without
        // any sheet but main.bmp, which is checked below.
        if let Some(pix) = decode(&buf, 1024) {
            map.insert(key.to_owned(), Sheet::new(pix));
        }
    }
    if !map
        .get("main")
        .is_some_and(|p| p.width() >= 275 && p.height() >= 116)
    {
        return Err("Expected a classic Winamp skin".into());
    }
    Ok(Sheets {
        map,
        list,
        vis,
        ..Default::default()
    })
}
pub fn decode_pixbuf_fallback(data: &[u8], max_size: i32) -> Option<Pixbuf> {
    use gtk::gdk_pixbuf::prelude::PixbufLoaderExt;
    let loader = gtk::gdk_pixbuf::PixbufLoader::new();
    loader.write(data).ok()?;
    loader.close().ok()?;
    let pix = loader.pixbuf()?;
    if pix.width() > max_size || pix.height() > max_size {
        let scale = max_size as f64 / pix.width().max(pix.height()) as f64;
        let nw = (pix.width() as f64 * scale).round().max(1.) as i32;
        let nh = (pix.height() as f64 * scale).round().max(1.) as i32;
        return pix.scale_simple(nw, nh, gtk::gdk_pixbuf::InterpType::Bilinear);
    }
    Some(pix)
}
/// A picture as `side` × `side` RGB bytes. Runs on a worker thread, so decoding never holds up
/// the windows. Formats the `image` crate was built without (WebP) go through GdkPixbuf.
pub fn decode_small(data: &[u8], side: u32) -> Option<Vec<u8>> {
    let direct = || {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let img = reader.decode().ok()?;
        Some(
            img.resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                .into_rgb8()
                .into_raw(),
        )
    };
    direct().or_else(|| {
        let pix = decode_square_fallback(data, side as i32)?;
        let (n, stride) = (pix.n_channels() as usize, pix.rowstride() as usize);
        let bytes = pix.read_pixel_bytes();
        let mut out = Vec::with_capacity((side * side * 3) as usize);
        for y in 0..side as usize {
            for x in 0..side as usize {
                out.extend_from_slice(bytes.get(y * stride + x * n..y * stride + x * n + 3)?)
            }
        }
        Some(out)
    })
}
pub fn small_pixbuf(rgb: &[u8], side: i32) -> Pixbuf {
    Pixbuf::from_mut_slice(
        rgb.to_vec(),
        gtk::gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        side,
        side,
        side * 3,
    )
}
fn decode_square_fallback(data: &[u8], side: i32) -> Option<Pixbuf> {
    use gtk::gdk_pixbuf::prelude::PixbufLoaderExt;
    let loader = gtk::gdk_pixbuf::PixbufLoader::new();
    loader.write(data).ok()?;
    loader.close().ok()?;
    let pix = loader.pixbuf()?;
    pix.scale_simple(side, side, gtk::gdk_pixbuf::InterpType::Bilinear)
}
pub fn decode(data: &[u8], size: u32) -> Option<Pixbuf> {
    if let Ok(mut reader) =
        image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format()
    {
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(size);
        limits.max_image_height = Some(size);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        if let Ok(decoded) = reader.decode() {
            let img = decoded.into_rgb8();
            let (w, h) = img.dimensions();
            return Some(Pixbuf::from_mut_slice(
                img.into_raw(),
                gtk::gdk_pixbuf::Colorspace::Rgb,
                false,
                8,
                w as i32,
                h as i32,
                (w * 3) as i32,
            ));
        }
    }
    decode_pixbuf_fallback(data, size as i32)
}
pub fn pixel(art: &Sheets, key: &str, x: i32, y: i32) -> Option<[u8; 3]> {
    art.get(key)?.rgb(x, y)
}
pub fn accent(c: &cairo::Context, service: usize) {
    let v = u32::from_str_radix(&services::COLORS[service][1..], 16).unwrap();
    c.set_source_rgb(
        (v >> 16) as f64 / 255.,
        ((v >> 8) & 255) as f64 / 255.,
        (v & 255) as f64 / 255.,
    );
}
pub(super) fn display(c: &cairo::Context, text: &str, mut x: i32, y: i32) {
    if text
        .chars()
        .any(|ch| font::glyph(ch.to_ascii_uppercase()).is_none())
    {
        c.set_font_size(8.);
        c.move_to(x as f64, y as f64 + 5.);
        let _ = c.show_text(text);
        return;
    }
    for ch in text.chars() {
        let rows = font::glyph(ch.to_ascii_uppercase()).unwrap();
        for (j, row) in rows.split('|').enumerate() {
            for (i, b) in row.bytes().enumerate() {
                if b == b'#' {
                    c.rectangle(x as f64 + i as f64, y as f64 + j as f64, 1., 1.)
                }
            }
        }
        x += rows.find('|').unwrap_or(3) as i32 + 1;
    }
    let _ = c.fill();
}
pub fn blitter<'a>(
    art: &'a Sheets,
    c: &'a cairo::Context,
) -> impl Fn(&str, i32, i32, i32, i32, i32, i32) + 'a {
    move |key, sx, sy, w, h, x, y| {
        if let Some(p) = art.get(key).and_then(Sheet::surface) {
            if c.set_source_surface(p, (x - sx) as f64, (y - sy) as f64)
                .is_err()
            {
                return;
            }
            c.source().set_filter(cairo::Filter::Nearest);
            c.rectangle(x as f64, y as f64, w as f64, h as f64);
            let _ = c.fill();
        }
    }
}
/// How far a song is, from 0 to 1. Live radio has no length: it stays at the start.
pub(super) fn played(pos: u64, len: u64) -> f64 {
    if len > 1 {
        (pos as f64 / len as f64).min(1.)
    } else {
        0.
    }
}
impl Player {
    pub fn draw(&self, c: &cairo::Context) {
        c.scale(2., 2.);
        let blit = blitter(&self.art, c);
        if self.shaded {
            blit("titlebar", 27, 29, 275, 14, 0, 0);
            self.ink(c);
            // The strip as in Winamp: title, time, its own small buttons and seek bar.
            self.marquee(c, 79, 4, 38);
            let (pos, len) = self.shown_time();
            if self.state() != State::Null {
                let left = self.remaining && len > 1;
                let s = if left { len.saturating_sub(pos) } else { pos } / 1_000_000_000;
                let text = format!("{}{}:{:02}", if left { "-" } else { "" }, s / 60, s % 60);
                display(c, &text, 157 - glyph_width(&text), 4);
                if len > 1 {
                    blit("titlebar", 0, 36, 17, 7, 226, 4);
                    let x = (14. * played(pos, len)) as i32;
                    blit("titlebar", 17, 36, 3, 7, 226 + x, 4);
                }
            }
            return;
        }
        if self.classic {
            return super::classic::player(self, c);
        }
        blit("main", 0, 0, 275, 116, 0, 0);
        blit("titlebar", 27, 0, 275, 14, 0, 0);

        blit("cbuttons", 0, 0, 114, 18, 16, 88);
        blit("cbuttons", 114, 0, 22, 16, 136, 89);
        blit(
            "shufrep",
            28,
            if self.queue.shuffle { 30 } else { 0 },
            46,
            15,
            164,
            89,
        );
        blit(
            "shufrep",
            0,
            if self.queue.repeat { 30 } else { 0 },
            28,
            15,
            210,
            89,
        );
        blit(
            "shufrep",
            0,
            if self.eq_visible { 73 } else { 61 },
            23,
            12,
            219,
            58,
        );
        blit(
            "shufrep",
            23,
            if self.list_visible { 73 } else { 61 },
            23,
            12,
            242,
            58,
        );
        blit(
            "monoster",
            29,
            if self.mono && self.state() != State::Null {
                0
            } else {
                12
            },
            27,
            12,
            212,
            41,
        );
        blit(
            "monoster",
            0,
            if !self.mono && self.state() != State::Null {
                0
            } else {
                12
            },
            29,
            12,
            239,
            41,
        );
        if self.state() != State::Null {
            let x = if self.mono { 225. } else { 253. };
            let glow = cairo::RadialGradient::new(0., 0., 0., 0., 0., 1.);
            glow.add_color_stop_rgba(0., 0.3, 1., 0.2, 0.24);
            glow.add_color_stop_rgba(1., 0., 1., 0., 0.);
            let _ = c.save();
            c.translate(x, 47.);
            c.scale(17., 7.);
            let _ = c.set_source(&glow);
            c.rectangle(-1., -1., 2., 2.);
            let _ = c.fill();
            let _ = c.restore();
        }
        blit(
            "volume",
            0,
            (self.vol * 27.).round() as i32 * 15,
            68,
            13,
            107,
            57,
        );
        blit("volume", 15, 422, 14, 11, 107 + (self.vol * 54.) as i32, 58);
        blit(
            "balance",
            9,
            (self.balance.abs() * 27.) as i32 * 15,
            38,
            13,
            177,
            57,
        );
        blit(
            "balance",
            15,
            422,
            14,
            11,
            189 + (12. * self.balance) as i32,
            58,
        );
        if self.logo {
            draw_pixel_logo(c, self.service, Some(&self.art), Some(palette(&self.art)));
        }
        if self.queue.one {
            // The sheet has no picture for "one song": its number on the button.
            c.set_source_rgb(0.08, 0.1, 0.2);
            display(c, "1", 230, 94);
            display(c, "1", 231, 94);
        }
        let (pos, len) = self.shown_time();
        let left = self.remaining && len > 1;
        // The clock has two digits for the minutes: past 99:59 it shows hours and minutes.
        let s = ((if left { len.saturating_sub(pos) } else { pos }) / 1000000000) as i32;
        let s = if s >= 6000 { s / 60 } else { s };
        if self.queue.current().is_some() {
            blit("posbar", 0, 0, 248, 10, 16, 72);
            blit(
                "posbar",
                248,
                0,
                29,
                10,
                16 + (219. * played(pos, len)) as i32,
                72,
            );
        }
        blit(
            "playpaus",
            match self.state() {
                State::Playing => 0,
                State::Paused => 9,
                _ => 18,
            },
            0,
            9,
            9,
            24,
            28,
        );
        if self.shows_time() {
            if left {
                // The minus sign: its own digit in nums_ex.bmp, the middle of the 2 otherwise.
                if self.art.get("numbers").is_some_and(|n| n.width() >= 108) {
                    blit("numbers", 99, 0, 9, 13, 36, 26)
                } else {
                    blit("numbers", 20, 6, 5, 1, 38, 32)
                }
            }
            for (x, d) in [
                (48, s / 600 % 10),
                (60, s / 60 % 10),
                (78, s / 10 % 6),
                (90, s % 10),
            ] {
                blit("numbers", d * 9, 0, 9, 13, x, 26);
            }
        }
        self.ink(c);
        if self.kbps > 0 {
            display(c, &self.kbps.to_string(), 112, 44)
        }
        if self.khz > 0 {
            display(c, &self.khz.to_string(), 157, 44)
        }
        self.mini_spectrum(c);
        self.marquee(c, 112, 27, 150);
    }
}
#[test]
fn embedded_skins_have_a_face_clock_and_controls() {
    for (name, data) in SKINS {
        let art = skin(data).unwrap();
        for key in ["main", "cbuttons", "numbers", "shufrep", "volume", "posbar"] {
            assert!(art.contains_key(key), "{name}: {key}");
        }
        assert_eq!((art["main"].width(), art["main"].height()), (275, 116));
        assert!(art.contains_key("eqmain"));
    }
}

pub fn playlist(p: &Player, c: &cairo::Context, width: i32, footer: i32) {
    c.scale(2., 2.);
    if p.classic {
        return super::classic::playlist(p, c, width, footer);
    }
    let b = blitter(&p.art, c);
    for x in (0..width).step_by(25) {
        b("pledit", 127, 0, 25, 20, x, 0)
    }
    b("pledit", 0, 0, 25, 20, 0, 0);
    b("pledit", 153, 0, 25, 20, width - 25, 0);
    b("pledit", 26, 0, 100, 20, (width - 100) / 2, 0);

    for y in (20..footer).step_by(29) {
        b("pledit", 0, 42, 12, 29, 0, y);
        b("pledit", 31, 42, 20, 29, width - 20, y)
    }
    b("pledit", 0, 72, 125, 38, 0, footer);
    b("pledit", 126, 72, 150, 38, width - 150, footer);
    p.ink(c);
    let seconds = p.list().tracks.iter().map(|t| t.dur / 1000).sum::<u64>();
    center_display(
        c,
        &format!(
            "{} / {}:{:02}",
            p.list().tracks.len(),
            seconds / 60,
            seconds % 60
        ),
        width - 145,
        footer + 8,
        92,
        10,
    );
    let now = p.time().0 / 1_000_000_000;
    // The skin embeds its own colon. Clear it before drawing the complete clock.
    c.set_source_rgb(0., 0., 0.);
    c.rectangle((width - 87) as f64, (footer + 22) as f64, 34., 8.);
    let _ = c.fill();
    p.ink(c);
    center_display(
        c,
        &format!("{:02}:{:02}", now / 60, now % 60),
        width - 87,
        footer + 22,
        34,
        8,
    );
}
pub fn equalizer(p: &Player, c: &cairo::Context) {
    c.scale(2., 2.);
    if p.classic {
        return super::classic::equalizer(p, c);
    }
    let b = blitter(&p.art, c);
    b("eqmain", 0, 0, 275, 116, 0, 0);
    b("eqmain", 0, 134, 275, 14, 0, 0);

    b(
        "eqmain",
        if p.enabled { 69 } else { 10 },
        119,
        26,
        12,
        14,
        18,
    );
    b("eqmain", if p.auto { 95 } else { 36 }, 119, 32, 12, 40, 18);
    b("eqmain", 224, 164, 44, 12, 217, 18);
    b("eqmain", 0, 294, 113, 19, 86, 17);
    for (i, x) in sliders().enumerate() {
        let v = p.gains[i];
        let slot = ((12. - v) * 27. / 24.).round() as i32;
        b(
            "eqmain",
            13 + 15 * (slot % 14),
            164 + 65 * (slot / 14),
            14,
            63,
            x,
            38,
        );
        b(
            "eqmain",
            0,
            164,
            11,
            11,
            x + 1,
            38 + ((12. - v) * 52. / 24.) as i32,
        );
    }
    match pixel(&p.art, "eqmain", 115, 303).filter(|_| !p.classic) {
        Some([r, g, b]) => c.set_source_rgb(r as f64 / 255., g as f64 / 255., b as f64 / 255.),
        None => accent(c, p.service),
    }
    c.set_line_width(1.);
    for i in 1..11 {
        c.line_to(86. + (i - 1) as f64 * 12.4, 26. - p.gains[i] * 0.7)
    }
    let _ = c.stroke();
}
pub fn sliders() -> impl Iterator<Item = i32> {
    std::iter::once(21).chain((0..10).map(|i| 78 + i * 18))
}
/// A skin ready to wear: pictures it does not have come from the classic one, and its general
/// window frame from its playlist (`framed`).
pub fn wear(name: &str, framed: bool) -> Result<Sheets, String> {
    let mut art = load(name)?;
    if framed && !art.contains_key("gen") {
        if let Some(pix) = art.get("pledit").and_then(|p| frame_from_playlist(p)) {
            art.map.insert("gen".into(), Sheet::new(pix));
        }
    }
    if !art.contains_key("eqmain") || !art.contains_key("pledit") {
        if let Ok(classic) = skin(SKINS[0].1) {
            art.fill_missing(classic)
        }
    }
    Ok(art)
}
fn load(name: &str) -> Result<Sheets, String> {
    if name == "Soranix" {
        return skin(SKINS[0].1);
    }
    if let Some((_, data)) = SKINS.iter().find(|(n, _)| *n == name) {
        return skin(data);
    }
    if !name.to_lowercase().ends_with(".wsz") || name.contains(['/', '\\']) {
        return Err("Invalid skin name".into());
    }
    let path = super::root().join("skins").join(name);
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 20_000_000)
    {
        return Err("Choose a skin up to 20 MB".into());
    }
    let bytes = std::fs::read(path).map_err(|_| "Cannot read skin")?;
    skin(&bytes)
}

impl Player {
    pub fn marquee(&self, c: &cairo::Context, x: i32, y: i32, width: i32) {
        let message = self
            .message
            .borrow()
            .as_ref()
            .filter(|(_, until)| *until > std::time::Instant::now())
            .map(|(text, _)| text.clone());
        let mut title = message
            .clone()
            .unwrap_or_else(|| self.caption())
            .replace('–', "-")
            .to_uppercase();
        if let Some(i) = self.queue.index().filter(|_| message.is_none()) {
            title = format!("{}. {}", i + 1, title);
            let dur = self.queue.current().map_or(0, |t| t.dur);
            if dur > 0 {
                title.push_str(&format!(" ({})", super::ui::duration(dur)))
            }
        }
        let _ = c.save();
        c.rectangle(x as f64, (y - 2) as f64, width as f64, 10.);
        c.clip();
        c.set_font_size(8.);
        let measure = |s: &str| -> i32 {
            if s.chars().all(|ch| font::glyph(ch).is_some()) {
                s.chars()
                    .map(|ch| font::glyph(ch).unwrap().find('|').unwrap_or(3) as i32 + 1)
                    .sum()
            } else {
                c.text_extents(s).map_or(1, |e| e.x_advance().ceil() as i32)
            }
        };
        if measure(&title) > width {
            title.push_str("  ***  ");
            let len = measure(&title).max(1);
            let start = x - (self.scroll_start.elapsed().as_millis() / 140 % len as u128) as i32;
            for pos in [start, start + len] {
                display(c, &title, pos, y);
            }
        } else {
            display(c, &title, x, y)
        }
        let _ = c.restore();
    }
    /// Text on the displays: in the service's colour, or on a skin in the skin's own.
    fn ink(&self, c: &cairo::Context) {
        if self.classic {
            accent(c, self.service)
        } else {
            let [r, g, b] = self.art.ink().map(|v| v as f64 / 255.);
            c.set_source_rgb(r, g, b)
        }
    }
    /// The small visualizer in the skin's own colours: 76 x 16, as in Winamp.
    fn skin_spectrum(&self, c: &cairo::Context, v: &VisColors) {
        let ink = |i: usize| {
            let [r, g, b] = v[i].map(|n| n as f64 / 255.);
            c.set_source_rgb(r, g, b)
        };
        ink(0);
        c.rectangle(24., 43., 76., 16.);
        let _ = c.fill();
        ink(1);
        for x in (0..76).step_by(2) {
            for y in (1..16).step_by(2) {
                c.rectangle((24 + x) as f64, (43 + y) as f64, 1., 1.)
            }
        }
        let _ = c.fill();
        if self.mini_vis == 1 {
            let wave = self.a.wave.lock().unwrap();
            for x in 0..76 {
                let v = wave.get(x * wave.len() / 76).copied().unwrap_or_default();
                let row = (8. - v * 13.).round().clamp(0., 15.) as usize;
                ink(18 + SCOPE_ROW[row.saturating_sub(1)]);
                c.rectangle((24 + x) as f64, (43 + row) as f64, 1., 1.);
                let _ = c.fill();
            }
            return;
        }
        // One colour for each row, from the top down.
        for row in 0..16 {
            ink(2 + row);
            for (i, bar) in self.meter.bars.iter().enumerate() {
                if (bar * 16.).round() as usize >= 16 - row {
                    c.rectangle(24. + i as f64 * 4., (43 + row) as f64, 3., 1.)
                }
            }
            let _ = c.fill();
        }
        ink(23);
        for (i, peak) in self.meter.peaks.iter().enumerate() {
            if *peak > 0.02 {
                let y = 58. - (peak * 15.).round() as f64;
                c.rectangle(24. + i as f64 * 4., y, 3., 1.)
            }
        }
        let _ = c.fill();
    }
    pub fn mini_spectrum(&self, c: &cairo::Context) {
        if self.mini_vis == 2 || self.state() == State::Null {
            return;
        }
        let _ = c.save();
        c.rectangle(24., 43., 76., 18.);
        c.clip();
        if let Some(v) = self.art.vis.filter(|_| !self.classic) {
            self.skin_spectrum(c, &v);
            let _ = c.restore();
            return;
        }
        if self.mini_vis == 1 {
            let wave = self.a.wave.lock().unwrap();
            for x in 0..75 {
                let v = wave.get(x * wave.len() / 75).copied().unwrap_or_default();
                c.rectangle((24 + x) as f64, 52. - (v * 13.).round() as f64, 1., 1.);
            }
            let _ = c.fill();
        } else {
            let grad = cairo::LinearGradient::new(0., 44., 0., 61.);
            for (t, r, g, b) in [
                (0., 0.25, 0.35, 1.),
                (0.4, 0.95, 0.6, 1.),
                (1., 1., 0.05, 0.22),
            ] {
                grad.add_color_stop_rgb(t, r, g, b)
            }
            let _ = c.set_source(&grad);
            for (i, b) in self.meter.bars.iter().enumerate() {
                let h = (b * 17.).round() as f64;
                c.rectangle(24. + i as f64 * 4., 61. - h, 3., h);
            }
            let _ = c.fill();
            c.set_source_rgb(0.98, 0.85, 0.75);
            for (i, peak) in self.meter.peaks.iter().enumerate() {
                if *peak > 0.02 {
                    c.rectangle(
                        24. + i as f64 * 4.,
                        60. - (peak * 17.).round() as f64,
                        3.,
                        1.,
                    );
                }
            }
            let _ = c.fill();
        }
        let _ = c.restore();
    }
}

pub(super) fn center_display(
    c: &cairo::Context,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) {
    let len = glyph_width(text);
    let _ = c.save();
    c.rectangle(x as f64, y as f64, width as f64, height as f64);
    c.clip();
    display(c, text, x + (width - len) / 2, y + (height - 5) / 2);
    let _ = c.restore();
}
pub(super) fn options(c: &cairo::Context, top: bool, double: bool) {
    c.set_source_rgb(0.18, 0.19, 0.26);
    c.rectangle(10., 24., 9., 38.);
    let _ = c.fill();
    for (i, letter) in ["O", "A", "I", "D", "V"].iter().enumerate() {
        if (i == 1 && top) || (i == 3 && double) {
            c.set_source_rgb(0.3, 1., 0.25)
        } else {
            c.set_source_rgb(0.74, 0.76, 0.87)
        }
        center_display(c, letter, 10, 24 + i as i32 * 38 / 5, 9, 8)
    }
}

pub(super) fn glyph_width(text: &str) -> i32 {
    text.chars()
        .filter_map(font::glyph)
        .map(|g| g.find('|').unwrap_or(3) as i32 + 1)
        .sum::<i32>()
        .saturating_sub(1)
        .max(0)
}

#[test]
fn region_txt_parses_normal_and_equalizer_polygons() {
    let reg = parse_region_txt(
        "; sample\n[Normal]\nNumPoints=4\nPointList=0,0, 275,0, 275,116, 0,116\n[Equalizer]\nNumPoints=3\nPointList=0,0, 100,0, 50,50\n",
    );
    assert_eq!(reg.normal.len(), 1);
    assert_eq!(reg.normal[0].len(), 4);
    assert_eq!(reg.equalizer.len(), 1);
    assert_eq!(reg.equalizer[0], vec![(0, 0), (100, 0), (50, 50)]);
    let shape = build_shape_region(&reg.normal, 275, 116, 550, 232).unwrap();
    assert!(shape.contains_point(275, 116));
    assert!(!shape.contains_point(600, 116));
}
#[test]
fn pixel_badge_asset_decodes_cleanly() {
    let (w, h, data) = badge_rgba().expect("embedded badge.png");
    assert_eq!((*w, *h), (22, 22));
    assert_eq!(data.len(), 22 * 22 * 4);
    let classic = skin(SKINS[0].1).unwrap();
    let bolt = sample_bolt_rgb(Some(&classic), palette(&classic));
    // Classic default skin should produce a warm golden-yellow bolt (R > B, G > B).
    assert!(
        bolt[0] > bolt[2] + 60 && bolt[1] > bolt[2] + 40,
        "got {bolt:?}"
    );
}
#[test]
fn bitmap_width_uses_variable_glyphs_and_excludes_trailing_spacing() {
    assert_eq!(glyph_width(""), 0);
    assert_eq!(glyph_width("00"), 7);
    assert!(glyph_width("COMMENTS") > glyph_width("LYRICS"));
}

#[test]
fn colour_files_of_a_skin() {
    let nucleo = SKINS.iter().find(|(n, _)| *n == "Nucleo NLog").unwrap();
    let art = skin(nucleo.1).unwrap();
    assert_eq!(art.list().normal, [0xa2, 0x87, 0x57]);
    assert_eq!(art.list().back, [0xf4, 0xd9, 0xa9]);
    let vis = art.vis.unwrap();
    assert_eq!((vis[0], vis[23]), ([244, 217, 169], [190, 163, 115]));
    // Every skin's letters read on its own display.
    for (name, data) in SKINS {
        let art = skin(data).unwrap();
        let under = art.colors("main", 111, 27, 154, 6)[0];
        assert!(contrast(art.ink(), under) >= 2., "{name}");
    }
    // Comments, missing lines and wrong values.
    let l = list_colors(
        "[Text]\r\n normal = #102030 ; x\r\nCurrent=zz\r\nSelectedBG=\u{e9}\u{e9}\u{e9}\u{e9}\r\n",
    );
    assert_eq!((l.normal, l.current), ([16, 32, 48], [255, 255, 255]));
    assert!(vis_colors("1,2,3 // one line").is_none());
    let text = "0,0,0, // background\n".to_owned() + &"300, 5 ,6\n".repeat(23);
    assert_eq!(vis_colors(&text).unwrap()[1], [255, 5, 6]);
}
#[test]
fn a_frame_from_the_playlist() {
    let art = skin(SKINS[0].1).unwrap();
    let pl = art.get("pledit").unwrap();
    let gen = Sheet::new(frame_from_playlist(pl).unwrap());
    // The title's corner, the outermost column of the right side, the lowest row.
    assert_eq!(gen.rgb(3, 3), pl.rgb(3, 3));
    assert_eq!(gen.rgb(146, 50), pl.rgb(50, 50));
    assert_eq!(gen.rgb(0, 55), pl.rgb(0, 109));
    assert_eq!(gen.rgb(124, 70), pl.rgb(275, 109));
}
