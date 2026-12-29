pub mod cursor;
pub(super) mod colors;
#[cfg(test)]
mod export;
mod frame;
mod gif;
mod js;
mod look;
mod parts;
pub(super) mod picture;
mod read;
mod shot;
mod style;
#[cfg(test)]
mod tests;
mod tint;
pub(super) mod wal;
pub(super) mod wmz;
mod windows;
pub(super) mod paint;
use look::Look;
pub use paint::{Hold, Seen};
pub use parts::STRIPS;
pub use picture::{contrast, mix, Rgb};
use picture::Pic;
const NAME: &str = "Soranix";
fn classic_file() -> &'static [u8] {
    SKINS[0].1
}
use super::{
    controls::{Button, Grab},
    font, services, Player,
};
use gstreamer::State;
use gtk::{
    cairo,
    gdk::prelude::GdkContextExt,
    gdk_pixbuf::Pixbuf,
};
use std::{
    cell::{OnceCell, RefCell},
    collections::HashMap,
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
/// One picture of a skin. Its cairo surface is made once, when it is first drawn.
pub struct Sheet {
    pic: Pic,
    surface: OnceCell<Option<cairo::ImageSurface>>,
}
impl std::ops::Deref for Sheet {
    type Target = Pic;
    fn deref(&self) -> &Pic {
        &self.pic
    }
}
impl Sheet {
    fn new(pic: Pic) -> Self {
        Self {
            pic,
            surface: OnceCell::new(),
        }
    }
    fn surface(&self) -> Option<&cairo::ImageSurface> {
        self.surface
            .get_or_init(|| {
                let (w, h) = (self.pic.w, self.pic.h);
                let mut out = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()?;
                let stride = out.stride() as usize;
                let mut data = out.data().ok()?;
                let rows = self.pic.px.chunks_exact((w as usize * 4).max(4));
                for (row, to) in rows.zip(data.chunks_exact_mut(stride.max(4))) {
                    for (p, to) in row.chunks_exact(4).zip(to.chunks_exact_mut(4)) {
                        // (cairo's colours are multiplied by their opacity)
                        let [r, g, b, a] = [p[0], p[1], p[2], p[3]].map(u32::from);
                        let by = |v: u32| (v * a + 127) / 255;
                        let all = a << 24 | by(r) << 16 | by(g) << 8 | by(b);
                        to.copy_from_slice(&all.to_ne_bytes())
                    }
                }
                drop(data);
                Some(out)
            })
            .as_ref()
    }
}
/// A loaded skin: its pictures, the pieces made from them, and everything else that is worked
/// out once.
#[derive(Default)]
pub struct Sheets {
    map: HashMap<String, Sheet>,
    pub look: Look,
    /// The files of its mouse cursors, by name.
    pub cursors: HashMap<String, Vec<u8>>,
    palette: SkinPalette,
    logo: RefCell<Option<(usize, Pixbuf)>>,
    /// What a modern skin has beside the classic pictures: whoever puts the skin on takes it.
    pub modern: RefCell<Option<Modern>>,
}
/// A modern skin of either kind.
pub enum Modern {
    Wal(Box<wal::Wal>),
    Wmz(Box<wmz::Wmz>),
}
pub use colors::{toned, VisColors};
/// The colour of a row of the oscilloscope, counted down from the top of 16.
const SCOPE_ROW: [usize; 16] = [3, 3, 2, 2, 1, 1, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4];

impl std::ops::Deref for Sheets {
    type Target = HashMap<String, Sheet>;
    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SkinPalette {
    pub panel: Rgb,
    pub head: Rgb,
    pub field: Rgb,
    pub label: Rgb,
    pub selected: Rgb,
    pub border_hi: Rgb,
    pub border_lo: Rgb,
}

fn shift_rgb([r, g, b]: [u8; 3], delta: i16) -> [u8; 3] {
    [
        (r as i16 + delta).clamp(0, 255) as u8,
        (g as i16 + delta).clamp(0, 255) as u8,
        (b as i16 + delta).clamp(0, 255) as u8,
    ]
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
                mix(p.border_hi, p.label, 0.35)
            } else {
                p.border_lo
            };
            let tinted = mix([px[0], px[1], px[2]], target, 0.65);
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
    (lit, down): (bool, bool),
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
    if down {
        c.translate(1., 1.)
    }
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
    if pal.is_none() {
        // (its shadow, as in Electron Soranix)
        c.set_source_pixbuf(&pix, bx + 1., by + 1.);
        c.source().set_filter(cairo::Filter::Nearest);
        let shape = c.source();
        c.set_source_rgba(0., 0., 0., 0.53);
        let _ = c.mask(&shape);
    }
    c.set_source_pixbuf(&pix, bx, by);
    c.source().set_filter(cairo::Filter::Nearest);
    c.rectangle(bx, by, *w as f64, *h as f64);
    let _ = c.fill_preserve();
    if down {
        let shape = c.source();
        c.set_source_rgba(0., 0., 0., 0.1);
        let _ = c.mask(&shape);
    } else if lit {
        c.clip();
        c.set_operator(cairo::Operator::Add);
        let _ = c.paint_with_alpha(0.25);
    }
    c.new_path();
    let _ = c.restore();
}

pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A window's shape in its own size: `rects` are pieces of `base`. `None`: a plain rectangle.
pub fn shape(rects: Option<&Vec<parts::Rect>>, base: (i32, i32), size: (i32, i32)) -> Option<cairo::Region> {
    if base.0 <= 0 || base.1 <= 0 || size.0 <= 0 || size.1 <= 0 {
        return None;
    }
    let region = cairo::Region::create();
    let to = |v: i32, base: i32, size: i32| (v * size + base / 2) / base;
    for [x, y, w, h] in rects? {
        let (left, right) = (to(*x, base.0, size.0), to(x + w, base.0, size.0));
        let (top, bottom) = (to(*y, base.1, size.1), to(y + h, base.1, size.1));
        let piece = cairo::RectangleInt::new(left, top, right - left, bottom - top);
        let _ = region.union_rectangle(&piece);
    }
    Some(region)
}

pub fn palette(art: &Sheets) -> SkinPalette {
    art.palette
}
impl SkinPalette {
    /// Of a skin that is worn.
    fn of(col: &colors::Colors) -> Self {
        Self {
            panel: col["winBg"],
            head: col["headBg"],
            field: col["itemBg"],
            label: col["winText"],
            selected: col["selBg"],
            border_hi: col["edgeLight"],
            border_lo: col["edgeDark"],
        }
    }
    /// Of Soranix's own look: the Classic skin's colours just as they are.
    fn own(genex: Option<&Pic>) -> Self {
        let at = |x: i32, or: Rgb| genex.and_then(|g| g.get(x, 0)).unwrap_or(or);
        let panel = at(52, [0x39, 0x39, 0x52]);
        Self {
            panel,
            head: at(62, [0x49, 0x49, 0x72]),
            field: at(48, [0; 3]),
            label: at(64, [0xff; 3]),
            selected: at(60, [0, 0, 0xc6]),
            border_hi: shift_rgb(panel, 44),
            border_lo: shift_rgb(panel, -44),
        }
    }
}
/// A skin out of its file, ready to wear. `framed`: one without a frame for the other windows
/// gets it from its playlist.
fn dress(bytes: &[u8], framed: bool) -> Result<Sheets, String> {
    let (mut own, modern) = read::read_any(bytes, classic_file(), false)?;
    let mut look = Look::of(&own, framed);
    let modern = match modern {
        read::Modern::No => None,
        read::Modern::Wal(_, worn) | read::Modern::Wmz(_, worn) => {
            if let Some(gen) = own.pic("gen").filter(|_| worn.generated_frame) {
                look.generated_frame = true;
                for (tone, y) in look.titles.iter_mut().zip([6, 27]) {
                    let back = gen.at(60, y);
                    *tone = parts::Tone {
                        ink: colors::readable(back, 4.5, &[tone.ink]),
                        ..Default::default()
                    };
                }
            }
            if let (Some(title), Some(metal)) = (worn.title, worn.metal) {
                look.titles[0].ink = colors::readable(metal, 2.5, &[title])
            }
            match modern {
                read::Modern::Wal(w, _) => Some(Modern::Wal(w)),
                read::Modern::Wmz(w, _) => Some(Modern::Wmz(w)),
                read::Modern::No => None,
            }
        }
    };
    let palette = SkinPalette::of(&look.colors);
    let cursors = std::mem::take(&mut own.files).into_iter();
    let cursors = cursors.filter_map(|(n, b)| Some((n.strip_suffix(".cur")?.to_owned(), b)));
    let cursors = cursors.collect();
    let pics = own.pics.drain();
    let pieces = look.pieces.iter().map(|(k, p)| (k.clone(), p.clone()));
    let map = pics.chain(pieces).map(|(k, p)| (k, Sheet::new(p)));
    Ok(Sheets {
        map: map.collect(),
        look,
        cursors,
        palette,
        logo: RefCell::default(),
        modern: RefCell::new(modern),
    })
}
/// Can this file be worn, and as what is it kept? If not: why.
pub fn check(bytes: &[u8]) -> Result<&'static str, String> {
    let (_, modern) = read::read_any(bytes, classic_file(), false)?;
    Ok(match modern {
        read::Modern::No => ".wsz",
        read::Modern::Wal(..) => ".wal",
        read::Modern::Wmz(..) => ".wmz",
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
/// Soranix's own icon, with nothing around it. (`decode` is for covers: it knows no transparency.)
pub fn icon() -> Option<Pixbuf> {
    let img = image::load_from_memory(include_bytes!("../../assets/icons/icon-64.png")).ok()?.into_rgba8();
    let (w, h) = (img.width() as i32, img.height() as i32);
    Some(Pixbuf::from_mut_slice(img.into_raw(), gtk::gdk_pixbuf::Colorspace::Rgb, true, 8, w, h, 4 * w))
}
#[test]
fn the_icon_has_nothing_around_it() {
    let own = icon().unwrap();
    assert!(own.has_alpha() && own.read_pixel_bytes()[3] == 0);
    // Windows draws a frame around a program's icon that has no large picture.
    let ico = include_bytes!("../../assets/icons/soranix.ico");
    let sizes: Vec<u8> = (0..ico[4] as usize).map(|i| ico[6 + 16 * i]).collect();
    // (0 is 256)
    for side in [0, 128, 64, 48, 32, 16] {
        assert!(sizes.contains(&side), "{sizes:?}")
    }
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
    art.get(key)?.get(x, y)
}
pub fn accent(c: &cairo::Context, service: usize) {
    let v = u32::from_str_radix(&services::COLORS[service][1..], 16).unwrap();
    c.set_source_rgb(
        (v >> 16) as f64 / 255.,
        ((v >> 8) & 255) as f64 / 255.,
        (v & 255) as f64 / 255.,
    );
}
/// Text in any language: what one font doesn't have, like Japanese or emoji, comes from another.
/// (cairo's own text knows only one font, and draws squares then)
pub(super) struct Words {
    pub layout: gtk::pango::Layout,
    pub width: f64,
}
impl Words {
    pub fn new(c: &cairo::Context, text: &str, size: f64, bold: bool) -> Self {
        use gtk::pango;
        let mut font = pango::FontDescription::from_string("Arial");
        font.set_absolute_size(size * pango::SCALE as f64);
        if bold {
            font.set_weight(pango::Weight::Bold)
        }
        Self::of(c, text, &font)
    }
    pub fn of(c: &cairo::Context, text: &str, font: &gtk::pango::FontDescription) -> Self {
        use gtk::{glib::translate::from_glib_full, pango};
        // GTK draws its own text with this library, but its Rust half isn't one of ours.
        extern "C" {
            fn pango_cairo_create_layout(c: *mut cairo::ffi::cairo_t) -> *mut pango::ffi::PangoLayout;
        }
        // SAFETY: `c` is alive, and the new layout is ours alone.
        let layout: pango::Layout =
            unsafe { from_glib_full(pango_cairo_create_layout(c.to_raw_none())) };
        layout.set_font_description(Some(font));
        layout.set_single_paragraph_mode(true);
        layout.set_text(&text.replace(['\n', '\r', '\0'], " "));
        let width = layout.size().0 as f64 / pango::SCALE as f64;
        Self { layout, width }
    }
    /// `y`: the line that the letters stand on.
    pub fn show(&self, c: &cairo::Context, x: f64, y: f64) {
        use gtk::{glib::translate::ToGlibPtr, pango};
        extern "C" {
            fn pango_cairo_show_layout(c: *mut cairo::ffi::cairo_t, l: *mut pango::ffi::PangoLayout);
        }
        c.move_to(x, y - self.layout.baseline() as f64 / pango::SCALE as f64);
        // SAFETY: both are alive, and the layout was made for this context.
        unsafe { pango_cairo_show_layout(c.to_raw_none(), self.layout.to_glib_none().0) }
    }
}
pub(super) fn display(c: &cairo::Context, text: &str, mut x: i32, y: i32) {
    if text
        .chars()
        .any(|ch| font::glyph(ch.to_ascii_uppercase()).is_none())
    {
        Words::new(c, text, 8., false).show(c, x as f64, y as f64 + 5.);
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
/// Does the skin's sheet reach this far? Some leave out the pictures of pressed buttons.
fn has(art: &Sheets, key: &str, x: i32, y: i32, w: i32, h: i32) -> bool {
    art.get(key)
        .is_some_and(|s| s.reaches(x + w, y + h))
}
/// Where the picture of a button is: with `down` the one of it pressed, if there is one.
fn face(art: &Sheets, key: &str, up: (i32, i32), down: (i32, i32), size: (i32, i32), on: bool) -> (i32, i32) {
    if on && has(art, key, down.0, down.1, size.0, size.1) {
        down
    } else {
        up
    }
}
impl Player {
    pub fn draw(&self, c: &cairo::Context, seen: Seen) {
        c.scale(2., 2.);
        if self.mini_bar() {
            return super::classic::mini(self, c, seen.front);
        }
        match (self.shaded, self.classic) {
            (false, true) => super::classic::player(self, c, seen.front),
            (false, false) => self.skinned(c, seen),
            (true, false) => self.skinned_strip(c, seen),
            (true, true) => super::classic::strip(self, c, seen.front),
        }
    }
    /// Mini mode in Soranix's own look.
    pub(super) fn small_look(&self) -> bool {
        self.small && self.classic
    }
    pub(super) fn mini_bar(&self) -> bool {
        self.small_look() && self.shaded
    }
}
pub fn playlist(p: &Player, c: &cairo::Context, width: i32, footer: i32, seen: Seen) {
    c.scale(2., 2.);
    if p.classic {
        super::classic::playlist(p, c, width, footer, seen)
    } else {
        paint::playlist(p, c, width, footer, seen)
    }
}
pub fn equalizer(p: &Player, c: &cairo::Context, seen: Seen) {
    c.scale(2., 2.);
    if p.classic {
        super::classic::equalizer(p, c, seen.front)
    } else {
        paint::equalizer(p, c, seen)
    }
}
pub fn sliders() -> impl Iterator<Item = i32> {
    std::iter::once(21).chain((0..10).map(|i| 78 + i * 18))
}
/// A skin by its name: one of Soranix's own, or a file in the skins folder.
pub fn wear(name: &str, framed: bool) -> Result<Sheets, String> {
    if name == "Soranix" {
        let mut art = dress(classic_file(), framed)?;
        art.palette = SkinPalette::own(art.get("genex").map(|g| &g.pic));
        art.look.shapes = Default::default();
        return Ok(art);
    }
    dress(&file(name)?, framed)
}
/// What is in the file of a skin.
fn file(name: &str) -> Result<std::borrow::Cow<'static, [u8]>, String> {
    if let Some((_, data)) = SKINS.iter().find(|(n, _)| *n == name) {
        return Ok((*data).into());
    }
    if kind(name).is_none() || name.contains(['/', '\\']) {
        return Err("Invalid skin name".into());
    }
    let path = super::root().join("skins").join(name);
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= LARGEST)
    {
        return Err("Choose a skin up to 60 MB".into());
    }
    Ok(std::fs::read(path).map_err(|_| "Cannot read skin")?.into())
}
/// The skins somebody wants to add, in a file.
pub use read::{skins_in, Found};
/// A skin's picture for the skin browser. (made on a thread of its own, drawn on the window's)
pub struct Shot {
    pic: Pic,
    /// The letters of the playlist: their font, their colour, and the one of the song that plays.
    list: Option<(String, [Rgb; 2])>,
}
/// Looking at a skin doesn't put it on.
pub fn shot(name: &str) -> Result<Shot, String> {
    if name == "Soranix" {
        let pic = Pic::read(include_bytes!("../../assets/icons/skin-none.png"));
        return Ok(Shot { pic: pic.ok_or("Cannot read skin")?, list: None });
    }
    let (skin, modern) = read::read_any(&file(name)?, classic_file(), false)?;
    let pic = shot::twice(&shot::shot(&skin));
    let ini = colors::ini(&skin.text("pledit.txt"));
    let color = |k: &str, or| ini.get(k).copied().unwrap_or(or);
    let list = skin.pic("pledit").map(|_| {
        let text = skin.text("pledit.txt");
        let font = text.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            let v = v.trim();
            let plain = |c: char| c.is_alphanumeric() || " -_".contains(c);
            (k.trim().eq_ignore_ascii_case("font") && !v.is_empty() && v.chars().all(plain)).then(|| v.to_owned())
        });
        let now = color("current", [255; 3]);
        let ink = colors::readable(color("normalbg", colors::BLACK), 2., &[color("normal", [0, 255, 0]), now]);
        (font.unwrap_or_else(|| "Arial".into()), [ink, now])
    });
    let pic = match modern {
        read::Modern::No => pic,
        read::Modern::Wal(mut w, _) => w.shot(&pic),
        read::Modern::Wmz(mut w, _) => w.shot(&pic).ok_or("There is nothing to see in it")?,
    };
    Ok(Shot { pic, list })
}
impl Shot {
    pub fn surface(self) -> Option<cairo::ImageSurface> {
        let sheet = Sheet::new(self.pic);
        sheet.surface()?;
        let out = sheet.surface.into_inner()??;
        if let Some((family, inks)) = self.list {
            let c = cairo::Context::new(&out).ok()?;
            let mut font = gtk::pango::FontDescription::from_string(&format!("{family}, Arial"));
            font.set_absolute_size(18. * gtk::pango::SCALE as f64);
            let songs = [
                ("1. Some Artist - First song", "3:45"),
                ("2. Some Artist - Second song", "4:12"),
                ("3. Some Artist - Third song", "2:58"),
                ("4. Another Band - Last one", "5:20"),
            ];
            for (i, (song, long)) in songs.into_iter().enumerate() {
                let [r, g, b] = inks[usize::from(i == 0)].map(|v| v as f64 / 255.);
                c.set_source_rgb(r, g, b);
                // (the middle of a row, from the top of the playlist)
                let y = 2. * (232. + 23. + 13. * i as f64 + 7.);
                for (text, right) in [(song, false), (long, true)] {
                    let w = Words::of(&c, text, &font);
                    let base = w.layout.baseline() as f64 / gtk::pango::SCALE as f64;
                    let high = w.layout.size().1 as f64 / gtk::pango::SCALE as f64;
                    let x = if right { 502. - w.width } else { 30. };
                    w.show(&c, x, y - high / 2. + base)
                }
            }
        }
        Some(out)
    }
}
/// Which kind of skin file it is, by its name.
pub fn kind(name: &str) -> Option<&'static str> {
    let low = name.to_lowercase();
    [".wsz", ".wal", ".wmz"].into_iter().find(|end| low.ends_with(end) && low.len() > end.len())
}
/// No skin is bigger than this.
pub const LARGEST: u64 = 60_000_000;

impl Player {
    /// What the player's display says: the song, or a message for a moment.
    fn song_line(&self) -> String {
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
        title
    }
    /// The song's name in the text font, when one is chosen. Messages keep the pixel letters.
    fn own_title(&self, c: &cairo::Context, [x, y, width]: [i32; 3]) -> bool {
        let now = std::time::Instant::now();
        let message = self.message.borrow();
        let Some(f) = font::text_font().filter(|_| !message.as_ref().is_some_and(|m| m.1 > now))
        else {
            return false;
        };
        drop(message);
        let look = f.at(if f.name == "8-bit" { 6. } else { 8. });
        let mut title = self.song_line();
        let mut words = Words::of(c, &title, &look);
        let _ = c.save();
        c.rectangle(x as f64, (y - 2) as f64, width as f64, 10.);
        c.clip();
        if words.width.ceil() as i32 <= width {
            words.show(c, x as f64, y as f64 + 5.)
        } else {
            title.push_str("  ***  ");
            words = Words::of(c, &title, &look);
            let len = words.width.ceil().max(1.) as i32;
            let start = x - (self.scroll_start.elapsed().as_millis() / 140 % len as u128) as i32;
            for pos in [start, start + len] {
                words.show(c, pos as f64, y as f64 + 5.)
            }
        }
        let _ = c.restore();
        true
    }
    pub fn marquee(&self, c: &cairo::Context, x: i32, y: i32, width: i32) {
        if self.own_title(c, [x, y, width]) {
            return;
        }
        let mut title = self.song_line();
        let _ = c.save();
        c.rectangle(x as f64, (y - 2) as f64, width as f64, 10.);
        c.clip();
        let measure = |s: &str| -> i32 {
            if s.chars().all(|ch| font::glyph(ch).is_some()) {
                s.chars()
                    .map(|ch| font::glyph(ch).unwrap().find('|').unwrap_or(3) as i32 + 1)
                    .sum()
            } else {
                Words::new(c, s, 8., false).width.ceil() as i32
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
    /// What a modern skin shows: the song as the player's display has it, in its own letters.
    pub(super) fn song_words(&self) -> String {
        let Some(t) = self.shown() else { return NAME.into() };
        let mut s = t.label();
        if let Some(i) = self.queue.index() {
            s = format!("{}. {s}", i + 1)
        }
        if t.dur > 0 {
            s.push_str(&format!(" ({})", super::ui::duration(t.dur)))
        }
        s
    }
    /// The small visualizer on a modern skin: only what moves, from the corner.
    pub(super) fn modern_spectrum(&self, c: &cairo::Context) {
        let Some(v) = self.art.look.vis.filter(|_| self.mini_vis != 2) else { return };
        c.translate(-24., -43.);
        self.skin_dance(c, &v)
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
        self.skin_dance(c, v)
    }
    fn skin_dance(&self, c: &cairo::Context, v: &VisColors) {
        let ink = |i: usize| {
            let [r, g, b] = v[i].map(|n| n as f64 / 255.);
            c.set_source_rgb(r, g, b)
        };
        if self.mini_vis == 1 {
            self.line(7.5, 7., |x, row| {
                ink(18 + SCOPE_ROW[(row as usize).saturating_sub(1)]);
                c.rectangle((24 + x) as f64, (43 + row) as f64, 1., 1.);
                let _ = c.fill();
            });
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
    /// The pixels of the line, each column joined to the one before it.
    pub(super) fn line(&self, middle: f32, high: f32, mut dot: impl FnMut(i32, i32)) {
        let mut before = None;
        for (x, v) in self.meter.line.iter().enumerate() {
            let row = (middle - v * high).round() as i32;
            let (from, to) = match before {
                Some(b) if b < row => (b + 1, row),
                Some(b) if b > row => (row, b - 1),
                _ => (row, row),
            };
            (from..=to).for_each(|row| dot(x as i32, row));
            before = Some(row)
        }
    }
    pub fn mini_spectrum(&self, c: &cairo::Context) {
        // (after the song it sinks first)
        if self.mini_vis == 2 || (self.state() == State::Null && self.meter.still()) {
            return;
        }
        let _ = c.save();
        c.rectangle(24., 43., 76., 18.);
        c.clip();
        if let Some(v) = self.art.look.vis.filter(|_| !self.classic) {
            self.skin_spectrum(c, &v);
            let _ = c.restore();
            return;
        }
        if self.mini_vis == 1 {
            self.line(9., 7.5, |x, row| {
                c.rectangle((24 + x) as f64, (43 + row) as f64, 1., 1.)
            });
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

pub(super) fn glyph_width(text: &str) -> i32 {
    text.chars()
        .filter_map(font::glyph)
        .map(|g| g.find('|').unwrap_or(3) as i32 + 1)
        .sum::<i32>()
        .saturating_sub(1)
        .max(0)
}

#[test]
fn every_button_of_the_embedded_skins_looks_pressed() {
    let part = |s: &Sheet, x: i32, y: i32, w: i32, h: i32| -> Vec<_> {
        (0..w * h).map(|i| s.get(x + i % w, y + i / w)).collect()
    };
    for (name, data) in SKINS {
        let art = dress(data, true).unwrap();
        let two = |key: &str, up: (i32, i32), down: (i32, i32), w: i32, h: i32| {
            let s = &art[key];
            assert!(has(&art, key, down.0, down.1, w, h), "{name}: {key} {down:?}");
            let same = part(s, up.0, up.1, w, h) == part(s, down.0, down.1, w, h);
            // (other skins draw some small ones the same)
            let must = key == "cbuttons" || name.starts_with("Classic");
            assert!(!(same && must), "{name}: {key} {up:?} looks the same pressed");
        };
        for n in 0..5 {
            two("cbuttons", (n * 23, 0), (n * 23, 18), 22, 18);
        }
        two("cbuttons", (114, 0), (114, 16), 22, 16);
        for (x, w) in [(0, 28), (28, 46)] {
            two("shufrep", (x, 0), (x, 15), w, 15);
            two("shufrep", (x, 30), (x, 45), w, 15);
        }
        for x in [0, 23] {
            two("shufrep", (x, 61), (x + 46, 61), 23, 12);
            two("shufrep", (x, 73), (x + 46, 73), 23, 12);
        }
        two("posbar", (248, 0), (278, 0), 29, 10);
        // (Bento Classified has a volume without a knob)
        if has(&art, "volume", 15, 422, 14, 11) {
            two("volume", (15, 422), (0, 422), 14, 11);
        }
        for (x, w) in [(10, 26), (69, 26), (36, 32), (95, 32)] {
            two("eqmain", (x, 119), (x + 118, 119), w, 12);
        }
        two("eqmain", (224, 164), (224, 176), 44, 12);
        two("eqmain", (0, 164), (0, 176), 11, 11);
    }
}
#[test]
fn embedded_skins_have_a_face_clock_and_controls() {
    for (name, data) in SKINS {
        let art = dress(data, true).unwrap();
        for key in ["main", "cbuttons", "shufrep", "volume", "posbar"] {
            assert!(art.contains_key(key), "{name}: {key}");
        }
        assert_eq!((art["main"].w, art["main"].h), (275, 116));
        assert!(art.contains_key("eqmain"));
        // (the digits are in one of two files)
        assert!(art.contains_key("numbers") || art.contains_key("nums_ex"), "{name}");
    }
}

#[test]
fn wal_without_a_usable_frame_gets_legible_playlist_and_library_chrome() {
    use std::io::{Cursor, Write};
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("skin.xml", zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(br#"<WasabiXML>
        <color id="wasabi.window.background" value="34,140,210"/>
        <groupdef id="wasabi.standardframe.nostatusbar"/>
        <container id="main"><layout id="normal" w="275" h="116"/></container>
    </WasabiXML>"#).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let art = dress(&bytes, true).unwrap();
    assert!(matches!(*art.modern.borrow(), Some(Modern::Wal(_))));
    assert!(art.look.generated_frame);
    let list = &art["pledit"].pic;
    let gen = &art["gen"].pic;
    for (i, top) in [0, 21].into_iter().enumerate() {
        let bg = gen.at(60, top + 6);
        assert!(bg[2] > bg[0] + 80, "{bg:?}");
        assert!(picture::contrast(bg, art.look.titles[i].ink) >= 4.5);
        let bg = list.at(138, top + 6);
        assert!((26..126).any(|x| (top + 6..top + 12)
            .any(|y| list.solid(x, y) == 255 && picture::contrast(bg, list.at(x, y)) >= 4.5)));
        assert_ne!(list.at(171, top + 7), list.at(168, top + 4));
    }
    assert_ne!(gen.at(60, 6), gen.at(60, 27));
    assert!(!dress(classic_file(), true).unwrap().look.generated_frame);

    gstreamer::init().unwrap();
    let mut p = Player::for_tests();
    p.classic = false;
    p.art = art;
    assert_visible_close_mark(&p);
    let corner = |width, list, front| {
        let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, width, 180).unwrap();
        {
            let c = cairo::Context::new(&image).unwrap();
            if list {
                paint::playlist(&p, &c, width, 130, Seen { front, ..Seen::default() });
            } else {
                let title = "Library and playlists".repeat(6);
                assert!(paint::frame(&p, &c, &title, (width, 180), front, true));
            }
        }
        let stride = image.stride() as usize;
        let data = image.data().unwrap();
        (0..14).flat_map(|y| {
            let end = y * stride + width as usize * 4;
            data[end - 48..end].to_vec()
        }).collect::<Vec<_>>()
    };
    for list in [false, true] {
        for front in [false, true] {
            assert_eq!(corner(350, list, front), corner(840, list, front));
        }
    }
}

#[test]
fn wmz_compatibility_playlist_keeps_its_close_mark_readable() {
    let art = dress(&wmz_fixture("4660a5"), true).unwrap();
    assert!(matches!(*art.modern.borrow(), Some(Modern::Wmz(_))));
    let list = &art["pledit"].pic;
    assert!(art.look.has.list_shade);
    for (x, y) in [(167, 3), (167, 24), (138, 45), (138, 60), (52, 42)] {
        let ink = list.at(x + 4, y + 4);
        let back = list.at(x + 4, y + 2);
        assert!(
            picture::contrast(ink, back) >= 4.5,
            "close at {x},{y}: {ink:?} on {back:?}"
        );
    }
}

#[test]
fn wmz_compatibility_playlist_keeps_its_scroll_marks_readable() {
    for color in ["404040", "a0a0a0"] {
        let art = dress(&wmz_fixture(color), true).unwrap();
        let list = &art["pledit"].pic;
        for y in [75, 81] {
            let (ink, face) = (list.at(265, y), list.at(269, y));
            assert!(
                picture::contrast(ink, face) >= 4.5,
                "{color} arrow at {y}: {ink:?} on {face:?}"
            );
        }
    }
}

#[test]
fn wmz_compatibility_playlist_transport_is_readable() {
    for color in ["404040", "a0a0a0", "d0d0d0", "4596b3"] {
        let art = dress(&wmz_fixture(color), true).unwrap();
        let list = &art["pledit"].pic;
        for (x, y) in [(132, 98), (143, 98), (151, 98), (163, 98), (171, 98), (181, 98)] {
            let (ink, face) = (list.at(x, y), list.at(x, 94));
            assert!(
                picture::contrast(ink, face) >= 4.5,
                "{color} transport at {x},{y}: {ink:?} on {face:?}"
            );
        }
    }
}

#[cfg(test)]
fn wmz_fixture(color: &str) -> Vec<u8> {
    use std::io::{Cursor, Write};

    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("skin.wms", zip::write::SimpleFileOptions::default())
        .unwrap();
    write!(
        zip,
        r##"<theme><view id="main" width="100" height="50" backgroundColor="#{color}"/></theme>"##
    )
    .unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn wmz_compatibility_equalizer_keeps_its_labels_and_close_readable() {
    for color in ["4660a5", "d0d0d0"] {
        let art = dress(&wmz_fixture(color), true).unwrap();
        let eq = &art["eqmain"].pic;
        let readable = |x, y, back_x, back_y| {
            let (ink, back) = (eq.at(x, y), eq.at(back_x, back_y));
            assert!(
                picture::contrast(ink, back) >= 4.5,
                "{color} at {x},{y}: {ink:?} on {back:?}"
            );
        };
        for (x, y, face) in [
            (140, 139, 137),
            (140, 154, 152),
            (18, 103, 109),
            (21, 122, 121),
            (141, 124, 123),
            (47, 122, 121),
            (166, 124, 123),
            (229, 167, 166),
            (231, 181, 180),
        ] {
            readable(x, y, x, face);
        }
        for (x, y) in [(264, 137), (264, 152), (0, 125)] {
            readable(x + 4, y + 4, x + 4, y + 2);
        }
        assert_eq!(eq.at(18, 200), [42, 154, 22]);
        assert_eq!(eq.at(18, 270), [224, 205, 48]);
    }
}

#[test]
fn wmz_compatibility_equalizer_title_uses_one_ink_across_the_gradient() {
    let base = dress(classic_file(), true).unwrap();
    let source = &base["eqmain"].pic;
    for color in ["909090", "a0a0a0", "b0b0b0"] {
        let art = dress(&wmz_fixture(color), true).unwrap();
        let eq = &art["eqmain"].pic;
        let ink = eq.at(140, 139);
        for y in 139..146 {
            for x in 94..189 {
                if source.at(x, y) == [249, 254, 255] {
                    assert_eq!(eq.at(x, y), ink, "{color} at {x},{y}");
                }
            }
        }
    }
}

#[test]
fn wmz_compatibility_equalizer_title_edges_follow_the_ink() {
    for color in ["909090", "202020"] {
        let art = dress(&wmz_fixture(color), true).unwrap();
        let eq = &art["eqmain"].pic;
        for (top, letters) in [(137, 139), (152, 154)] {
            let face = eq.at(98, top);
            let edge = eq.at(98, letters);
            let ink = eq.at(140, letters);
            // This edge of the W is partly covered. It should shade into the local face.
            for ((face, edge), ink) in face.into_iter().zip(edge).zip(ink) {
                assert!(
                    (face.min(ink)..=face.max(ink)).contains(&edge),
                    "{color} at row {letters}: edge {edge}, ink {ink}, face {face}"
                );
            }
            assert_ne!(edge, face);
            assert_ne!(edge, ink);
            // The opening in the W keeps the original face.
            assert!(picture::apart(eq.at(97, letters), eq.at(97, top)) <= 3);
        }
    }
}

#[cfg(test)]
fn assert_visible_close_mark(p: &Player) {
    use picture::contrast;
    for (width, scale) in [(275, 1), (350, 2), (351, 2)] {
        for front in [false, true] {
            for close in [false, true] {
                let mut image =
                    cairo::ImageSurface::create(cairo::Format::ARgb32, width, 160).unwrap();
                {
                    let c = cairo::Context::new(&image).unwrap();
                    assert!(paint::frame(p, &c, "", (width, 160), front, close));
                }
                let stride = image.stride() as usize;
                let data = image.data().unwrap();
                let at = |from_right, y| {
                    let i = (y * scale) as usize * stride + (width - from_right * scale) as usize * 4;
                    [data[i + 2], data[i + 1], data[i]]
                };
                assert!(contrast(at(7, 7), at(7, 5)) >= 4.5, "{width}, {front}, {close}");
            }
        }
    }
}

#[test]
fn pixel_badge_asset_decodes_cleanly() {
    let (w, h, data) = badge_rgba().expect("embedded badge.png");
    assert_eq!((*w, *h), (22, 22));
    assert_eq!(data.len(), 22 * 22 * 4);
    let classic = wear("Soranix", true).unwrap();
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

