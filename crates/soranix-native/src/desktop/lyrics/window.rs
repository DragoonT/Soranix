//! "Search lyrics" and "Upload lyrics": the original player's own two windows, drawn after it
//! pixel by pixel. With a skin they wear the skin's frame, colours and buttons.
use super::smart::{self, Row};
use super::upload::{self, Sheet};
use super::*;
use gtk::cairo::{Context, LinearGradient};
use gtk::gdk::{keys::constants as key, EventMask};
use gtk::glib::Propagation;
use gtk::pango;
use skin::Words;

type Rgb = [u8; 3];
const WIDE: i32 = 520;
/// Where everything in the windows starts, and how wide it may be.
const LEFT: i32 = 15;
const ROOM: i32 = 490;
/// The light line on the left of the window, and beside and under a list.
const LIGHT: u32 = 0x6d6f8e;

thread_local! {
    /// The windows that are open, with the song they are for.
    static OPEN: RefCell<Vec<(&'static str, PathBuf, glib::WeakRef<gtk::Window>)>> = Default::default();
}

// ---- colours and letters ----------------------------------------------------------------------

/// One of the original's greens (as much red as blue: `low`) in the colour of a service.
pub(in super::super) fn tint(high: u8, low: u8, service: usize) -> Rgb {
    let v = u32::from_str_radix(&COLORS[service][1..], 16).unwrap_or(0xe000);
    let c = [v >> 16, (v >> 8) & 255, v & 255].map(f64::from);
    let (least, most) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    // (YouTube Music's own words are plain red there)
    let hue = if service == YT {
        [1., 0., 0.]
    } else {
        c.map(|x| (x - least) / (most - least).max(1.))
    };
    let (high, low) = (f64::from(high), f64::from(low));
    hue.map(|x| (low + (high - low) * x).round() as u8)
}
struct Look {
    classic: bool,
    ground: Rgb,
    ink: Rgb,
    dim: Rgb,
    length: Rgb,
    tag: Rgb,
    synced: Rgb,
    over: Rgb,
    pick: Rgb,
    mark: Rgb,
    line: Rgb,
}
fn look() -> Look {
    let classic = |s: usize| Look {
        classic: true,
        ground: [0; 3],
        ink: tint(0xf8, 0, s),
        dim: tint(0xbf, 0x8f, s),
        length: [0xc8, 0xca, 0xd8],
        tag: [0x9a, 0xa0, 0xc4],
        synced: tint(0xff, 0x33, s),
        over: tint(0x2a, 0x1d, s),
        pick: tint(0x3a, 0x20, s),
        mark: tint(0xff, 0x99, s),
        line: [0x1a, 0x1c, 0x28],
    };
    bars::with(|p| {
        if p.classic {
            return classic(p.color);
        }
        let c = &p.art.look.colors;
        let mix = |a: &str, b: &str| {
            let (a, b) = (c[a], c[b]);
            [0, 1, 2].map(|i| ((u16::from(a[i]) + u16::from(b[i])) / 2) as u8)
        };
        Look {
            classic: false,
            ground: c["itemBg"],
            ink: c["itemFg"],
            dim: c["itemDim"],
            length: c["itemDim"],
            tag: c["itemDim"],
            synced: c["itemFg"],
            over: c["hovBg"],
            pick: c["selBg"],
            mark: c["selText"],
            line: mix("edgeDark", "itemBg"),
        }
    })
    .unwrap_or_else(|| classic(0))
}
fn ink(c: &Context, rgb: Rgb) {
    let [r, g, b] = rgb.map(|v| f64::from(v) / 255.);
    c.set_source_rgb(r, g, b)
}
fn fill(c: &Context, rgb: u32, x: i32, y: i32, w: i32, h: i32) {
    ink(c, [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]);
    c.rectangle(x as f64, y as f64, w as f64, h as f64);
    let _ = c.fill();
}
fn fade(c: &Context, from: u32, to: u32, [x, y, w, h]: [i32; 4]) {
    let g = LinearGradient::new(0., y as f64, 0., (y + h) as f64);
    for (at, v) in [(0., from), (1., to)] {
        let [r, gr, b] = [v >> 16, (v >> 8) & 255, v & 255].map(|v| v as f64 / 255.);
        g.add_color_stop_rgb(at, r, gr, b)
    }
    let _ = c.set_source(&g);
    c.rectangle(x as f64, y as f64, w as f64, h as f64);
    let _ = c.fill();
}
/// The pixel letters are four thirds as big as other fonts of the same size.
fn words(c: &Context, text: &str, size: f64, bold: bool) -> Words {
    let mut font = pango::FontDescription::from_string(font::PIXEL);
    font.set_absolute_size(size * 4. / 3. * pango::SCALE as f64);
    if bold {
        font.set_weight(pango::Weight::Bold)
    }
    exact(Words::of(c, text, &font))
}
fn exact(words: Words) -> Words {
    unmoved(&words.layout.context());
    // SAFETY: Pango copies the options into the layout's own context.
    unsafe {
        use gtk::glib::translate::ToGlibPtr;
        extern "C" {
            fn pango_cairo_context_set_font_options(
                c: *mut pango::ffi::PangoContext,
                o: *const gtk::cairo::ffi::cairo_font_options_t,
            );
        }
        let context = words.layout.context();
        pango_cairo_context_set_font_options(context.to_glib_none().0, as_drawn().to_raw_none())
    }
    words.layout.context_changed();
    let width = words.layout.size().0 as f64 / pango::SCALE as f64;
    Words { width, ..words }
}
/// The letters keep their own shapes and places: moved to whole pixels they get out of shape.
fn as_drawn() -> gtk::cairo::FontOptions {
    let mut o = gtk::cairo::FontOptions::new().expect("cairo has options for fonts");
    o.set_hint_style(gtk::cairo::HintStyle::None);
    o.set_hint_metrics(gtk::cairo::HintMetrics::Off);
    // (ClearType gives their straight edges coloured seams)
    o.set_antialias(gtk::cairo::Antialias::Gray);
    o
}
fn even(w: &impl IsA<gtk::Widget>) {
    letters_as_drawn(w, true)
}
/// The pixel letters need this; other fonts are clearer without.
pub(in super::super) fn letters_as_drawn(w: &impl IsA<gtk::Widget>, yes: bool) {
    w.set_font_options(yes.then(as_drawn).as_ref());
    whole_places(&w.pango_context(), !yes)
}
/// Pango puts every letter on a whole pixel by itself; not these.
fn unmoved(context: &pango::Context) {
    whole_places(context, false)
}
fn whole_places(context: &pango::Context, yes: bool) {
    use gtk::glib::translate::ToGlibPtr;
    // (since Pango 1.44, which the Rust half only knows when it is told so)
    extern "C" {
        fn pango_context_set_round_glyph_positions(c: *mut pango::ffi::PangoContext, yes: i32);
    }
    // SAFETY: the context is alive.
    unsafe { pango_context_set_round_glyph_positions(context.to_glib_none().0, yes.into()) }
}

// ---- the frame --------------------------------------------------------------------------------

/// The original's narrow title bar with its golden ridges, and the body under it.
pub(in super::super) fn frame(c: &Context, title: &str, (w, h): (i32, i32), [front, closing]: [bool; 2]) {
    fill(c, 0x0f1019, 0, 0, w, h);
    fade(c, 0x3c3d55, 0x262738, [1, 1, w - 2, h - 2]);
    fill(c, LIGHT, 1, 1, 1, h - 2);
    title_bar(c, title, w, 18, [front, closing], None)
}
/// The title bar of every window of Soranix's own look: golden ridges, the name, and the cross that
/// closes it. `high`: 18 on the narrow windows, more on the big ones, where everything is a bit
/// bigger too. `roll`: there is a button that rolls the window up, held down or not.
pub(in super::super) fn title_bar(
    c: &Context,
    title: &str,
    w: i32,
    high: i32,
    [front, closing]: [bool; 2],
    roll: Option<bool>,
) {
    let big = high > 20;
    let (size, rows, key) = if big { (11., 10, 13) } else { (9., 8, 11) };
    fade(c, 0x4a4b63, 0x2c2d40, [1, 1, w - 2, high]);
    let name = exact(Words::new(c, title, size, true));
    let spaced = pango::AttrList::new();
    spaced.insert(pango::AttrInt::new_letter_spacing(pango::SCALE));
    name.layout.set_attributes(Some(&spaced));
    let wide = name.layout.size().0 / pango::SCALE;
    let close = w - 5 - key - if big { 3 } else { 0 };
    let right = if roll.is_some() { close - key - 9 } else { close } - 5;
    let ridge = (right - 8 - wide - 14) / 2;
    let (light, dark) = if front {
        (0xd6c89a, 0x5c5440)
    } else {
        (0x787878, 0x323232)
    };
    let top = 1 + (high - rows) / 2;
    let after = 8 + ridge + 5 + wide + 9;
    for (x, wide) in [(8, ridge), (after, right - after)] {
        for y in 0..rows {
            fill(
                c,
                if y % 2 == 0 { light } else { dark },
                x,
                top + y,
                wide.max(0),
                1,
            )
        }
    }
    ink(
        c,
        if front {
            [0xe8, 0xe8, 0xf0]
        } else {
            [0x8a, 0x8c, 0xa0]
        },
    );
    let line = (top + rows - 1) as f64;
    name.show(c, (8 + ridge + 7) as f64, line);
    let y = top - 1;
    let button = |x: i32, held: bool| {
        fill(c, 0, x, y, key, key);
        let inside = key - 2;
        if held {
            fill(c, 0x1c1d28, x + 1, y + 1, inside, inside)
        } else {
            fade(c, 0x555870, 0x2a2c3c, [x + 1, y + 1, inside, inside]);
            fill(c, 0x7a7d96, x + 1, y + 1, inside, 1);
            fill(c, 0x7a7d96, x + 1, y + 1, 1, inside)
        }
    };
    // The cross that closes it.
    button(close, closing);
    ink(c, [0xd8, 0xda, 0xe8]);
    let cross = Words::new(c, "×", size, true);
    cross.show(c, close as f64 + key as f64 / 2. - cross.width / 2., line);
    if let Some(held) = roll {
        // A little window: it rolls this one up.
        let x = close - key - 9;
        button(x, held);
        let (x, y, side) = (x + 3, y + 3, key - 6);
        fill(c, 0xd8dae8, x, y, side, side);
        fill(c, 0x3a3c50, x + 1, y + 2, side - 2, side - 3)
    }
}
pub(in super::super) fn opened(name: &str, song: &Path) -> Option<gtk::Window> {
    let (old, whose) = OPEN.with(|o| {
        let o = o.borrow();
        let found = o.iter().find(|(n, ..)| *n == name)?;
        Some((
            found.2.upgrade().filter(|w| w.is_visible())?,
            found.1.clone(),
        ))
    })?;
    if whose == song {
        return Some(old);
    }
    // (it was for the song before)
    old.close();
    old.is_visible().then_some(old)
}
/// An empty window of this size, and what its things are put on.
pub(in super::super) fn window(app: &App, name: &'static str, song: &Path, h: i32) -> (gtk::Window, gtk::Fixed) {
    let w = gtk::Window::new(gtk::WindowType::Toplevel);
    w.set_title(name);
    w.set_transient_for(Some(&app.windows[0]));
    w.set_destroy_with_parent(true);
    w.set_type_hint(gtk::gdk::WindowTypeHint::Dialog);
    w.set_skip_taskbar_hint(true);
    w.set_position(gtk::WindowPosition::Center);
    w.set_resizable(false);
    bars::slim(&w, frame);
    let body = gtk::Fixed::new();
    body.set_size_request(WIDE, h);
    w.add(&body);
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        o.retain(|(n, ..)| *n != name);
        o.push((name, song.to_owned(), w.downgrade()))
    });
    (w, body)
}

// ---- its things -------------------------------------------------------------------------------

#[derive(Clone)]
pub(in super::super) enum Face {
    Silver,
    Gold,
    /// With a little lamp in front.
    Lamp(Rc<Cell<bool>>),
}
pub(in super::super) fn press(label: &str, face: Face, f: impl Fn() + 'static) -> gtk::Button {
    let b = plain_button(label, f);
    b.style_context().add_class("silver");
    if let Some(label) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
        label.set_ellipsize(pango::EllipsizeMode::End)
    }
    b.connect_draw(move |b, c| {
        let (w, h) = (b.allocated_width(), b.allocated_height());
        let lamp = |x: i32, y: i32| {
            let Face::Lamp(on) = &face else {
                return;
            };
            fill(c, 0, x, y, 7, 7);
            if on.get() {
                let service = bars::with(|p| p.color).unwrap_or(0);
                ink(c, tint(0xff, 0x33, service));
                c.rectangle(x as f64 + 1., y as f64 + 1., 5., 5.);
                let _ = c.fill();
                return;
            }
            for (dark, at) in [(0.6, 0), (1., 1)] {
                ink(c, [0x25, 0x32, 0x25].map(|v| (f64::from(v) * dark) as u8));
                let size = (5 - at) as f64;
                c.rectangle((x + 1 + at) as f64, (y + 1 + at) as f64, size, size);
                let _ = c.fill();
            }
        };
        if bars::with(|p| !p.classic && skinned_button(p, b, c)) == Some(true) {
            lamp(9, (h - 7) / 2);
            return Propagation::Stop;
        }
        let down = b.state_flags().contains(gtk::StateFlags::ACTIVE);
        // Top and bottom of its face, the light edge, the dark edge, the letters.
        let [top, end, light, dark, letters] = match (&face, down) {
            (Face::Gold, false) => [0xfff08a, 0xe8bd10, 0xfffbd0, 0xa07c00, 0x2a2000],
            (Face::Gold, true) => [0xe0b400, 0xfff08a, 0xa07c00, 0, 0x2a2000],
            (_, false) => [0xe2e3ee, 0xc3c5d6, 0xffffff, 0x9496ac, 0x2c2e44],
            (_, true) => [0xb9bbcd, 0xd6d7e4, 0x8e90a6, 0, 0x2c2e44],
        };
        c.push_group();
        fill(c, 0x2a2c3c, 0, 0, w, h);
        fade(c, top, end, [2, 2, w - 4, h - 4]);
        if !down {
            fill(c, dark, 2, h - 4, w - 4, 2);
            fill(c, dark, w - 4, 2, 2, h - 4);
        }
        fill(c, light, 2, 2, w - 4, 2);
        fill(c, light, 2, 2, 2, h - 4);
        let text = caption(b).to_uppercase();
        let first = if matches!(face, Face::Lamp(_)) { 13 } else { 0 };
        // (the last letter keeps its space too)
        let wide = skin::glyph_width(&text) * 2 + 2 + first;
        let x = (w - wide) / 2;
        lamp(x, (h - 7) / 2 + 1);
        ink(
            c,
            [(letters >> 16) as u8, (letters >> 8) as u8, letters as u8],
        );
        let _ = c.save();
        let pixels = text.chars().all(|ch| font::glyph(ch).is_some());
        if matches!(face, Face::Gold) {
            let bold = words(c, &text, 12., true);
            let x = if pixels {
                x as f64
            } else {
                (w as f64 - bold.width) / 2.
            };
            bold.show(c, x, (h / 2 + 5) as f64)
        } else if pixels {
            c.translate((x + first) as f64, ((h - 10) / 2) as f64);
            c.scale(2., 2.);
            skin::display(c, &text, 0, 0)
        } else {
            let text = words(c, &text, 12., false);
            text.show(
                c,
                ((w as f64 - text.width) / 2.).round(),
                (h / 2 + 5) as f64,
            )
        }
        let _ = c.restore();
        if b.has_visible_focus() {
            c.set_line_width(1.);
            c.set_dash(&[1., 1.], 0.);
            c.rectangle(5.5, 5.5, (w - 11) as f64, (h - 11) as f64);
            let _ = c.stroke();
        }
        let _ = c.pop_group_to_source();
        let _ = c.paint_with_alpha(if b.is_sensitive() { 1. } else { 0.5 });
        Propagation::Stop
    });
    b
}
/// The original's scrollbar: a silver handle in a dark groove.
pub(in super::super) fn silver_bar(sc: &gtk::ScrolledWindow) {
    sc.set_overlay_scrolling(false);
    for bar in [sc.vscrollbar(), sc.hscrollbar()].into_iter().flatten() {
        let Ok(bar) = bar.downcast::<gtk::Scrollbar>() else {
            continue;
        };
        bar.connect_draw(|bar, c| {
            if !look().classic {
                return Propagation::Proceed;
            }
            let (mut w, mut h) = (bar.allocated_width(), bar.allocated_height());
            let (from, to) = bar.slider_range();
            if bar.orientation() == gtk::Orientation::Horizontal {
                // (the same one, lying)
                c.transform(gtk::cairo::Matrix::new(0., 1., 1., 0., 0., 0.));
                std::mem::swap(&mut w, &mut h)
            }
            fill(c, 0x15162a, 0, 0, w, h);
            fill(c, 0, 0, 0, 1, h);
            fill(c, 0x0a0b14, 1, 0, 1, h);
            let long = to - from;
            if long > 4 {
                fill(c, 0x191b29, 0, from, w, long);
                let g = LinearGradient::new(1., 0., (w - 1) as f64, 0.);
                for (at, [r, gr, b]) in [(0., [0xd6, 0xd8, 0xe6]), (1., [0xa4, 0xa7, 0xbd])] {
                    let v = |v: i32| f64::from(v) / 255.;
                    g.add_color_stop_rgb(at, v(r), v(gr), v(b))
                }
                let _ = c.set_source(&g);
                c.rectangle(1., (from + 1) as f64, (w - 2) as f64, (long - 2) as f64);
                let _ = c.fill();
                fill(c, 0x6e7190, 1, to - 2, w - 2, 1);
                fill(c, 0x6e7190, w - 2, from + 1, 1, long - 2);
                fill(c, 0xf4f5fb, 1, from + 1, w - 2, 1);
                fill(c, 0xf4f5fb, 1, from + 1, 1, long - 2);
            }
            Propagation::Stop
        });
    }
}
pub(in super::super) fn label(body: &gtk::Fixed, name: &str, text: &str, [x, y, w]: [i32; 3]) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_widget_name(name);
    l.set_xalign(0.);
    l.set_ellipsize(pango::EllipsizeMode::End);
    // (else the window grows to the length of the whole text, cut off or not)
    l.set_max_width_chars(1);
    even(&l);
    put(body, &l, x, y, w, -1);
    l
}
/// A box to write in, with its name above it.
pub(in super::super) fn entry(body: &gtk::Fixed, name: &str, text: &str, [x, y, w]: [i32; 3]) -> gtk::Entry {
    label(body, "lyr-name", name, [x, y, w]);
    let e = gtk::Entry::new();
    e.set_widget_name("lyr-box");
    e.set_width_chars(1);
    e.set_text(text);
    even(&e);
    put(body, &e, x, y + 18, w, 26);
    e
}
/// Marks a box that has to be filled in.
fn need(e: &gtk::Entry, yes: bool) {
    let style = e.style_context();
    if yes {
        style.add_class("need");
        e.grab_focus()
    } else {
        style.remove_class("need")
    }
}
/// The light line that makes a list look sunken.
pub(in super::super) fn sunken(body: &gtk::Fixed, [x, y, w, h]: [i32; 4]) {
    body.connect_draw(move |_, c| {
        if look().classic {
            fill(c, LIGHT, x + w, y + 1, 1, h);
            fill(c, LIGHT, x + 1, y + h, w, 1)
        }
        Propagation::Proceed
    });
}

// ---- searching --------------------------------------------------------------------------------

const HIGH: i32 = 41;
#[derive(Default)]
struct List {
    rows: RefCell<Vec<Row>>,
    /// What to say in place of rows.
    says: RefCell<String>,
    /// The row under the pointer, or the one reached with the arrow keys.
    over: Cell<Option<usize>>,
    /// The number of the lyrics that were picked before.
    picked: Cell<i64>,
    asked: Cell<u32>,
}
impl List {
    fn at(&self, y: f64) -> Option<usize> {
        let i = (y.max(0.) / f64::from(HIGH)) as usize;
        (i < self.rows.borrow().len()).then_some(i)
    }
    fn draw(&self, c: &Context, w: i32) {
        let look = look();
        ink(c, look.ground);
        let _ = c.paint();
        let says = self.says.borrow();
        if !says.is_empty() {
            let text = words(c, "", 12., false);
            text.layout.set_single_paragraph_mode(false);
            text.layout.set_width((w - 24) * pango::SCALE);
            text.layout.set_alignment(pango::Alignment::Center);
            text.layout.set_wrap(pango::WrapMode::WordChar);
            text.layout.set_spacing(2 * pango::SCALE);
            text.layout.set_text(&says);
            ink(c, look.ink);
            return text.show(c, 12., 26.);
        }
        let seen = c.clip_extents().unwrap_or((0., 0., 0., f64::MAX));
        for (i, row) in self.rows.borrow().iter().enumerate() {
            let y = i as i32 * HIGH;
            if f64::from(y + HIGH) < seen.1 || f64::from(y) > seen.3 {
                continue;
            }
            let picked = row.id != 0 && row.id == self.picked.get();
            let back = match () {
                _ if picked => Some(look.pick),
                _ if self.over.get() == Some(i) => Some(look.over),
                _ => None,
            };
            for (rgb, y, h) in [(back, y, HIGH), (Some(look.line), y + HIGH - 1, 1)] {
                if let Some(rgb) = rgb {
                    ink(c, rgb);
                    c.rectangle(0., f64::from(y), f64::from(w), f64::from(h));
                    let _ = c.fill();
                }
            }
            let y = f64::from(y);
            let tag = words(c, &row.kind().to_uppercase(), 9., false);
            let wide = tag.width.floor() + 12.;
            let x = f64::from(w) - 9. - wide;
            ink(
                c,
                if row.synced.is_empty() {
                    look.tag
                } else {
                    look.synced
                },
            );
            c.set_line_width(1.);
            c.rectangle(x + 0.5, y + 12.5, wide - 1., 15.);
            let _ = c.stroke();
            tag.show(c, x + 6., y + 24.);
            let length = words(c, &duration(row.dur), 11., false);
            let x = (x - 10. - length.width).floor();
            ink(c, look.length);
            length.show(c, x, y + 25.);
            let room = ((x - 19.).max(1.) * f64::from(pango::SCALE)) as i32;
            let line = |text: &str, y: f64| {
                let line = words(c, "", 11., false);
                line.layout.set_ellipsize(pango::EllipsizeMode::End);
                line.layout.set_width(room);
                line.layout.set_markup(text);
                line.show(c, 9., y)
            };
            let safe =
                |t: &str| glib::markup_escape_text(&t.replace(['\n', '\r', '\0'], " ")).to_string();
            let mut title = format!("<b>{}</b>", safe(&row.title));
            if picked {
                let mark = skin::hex(look.mark);
                title.push_str(&format!("<span foreground=\"{mark}\">  ✓ your pick</span>"))
            }
            ink(
                c,
                if picked && !look.classic {
                    look.mark
                } else {
                    look.ink
                },
            );
            line(&title, y + 17.);
            let mut by = safe(&row.artist);
            let empty = matches!(
                row.album.to_lowercase().as_str(),
                "" | "null" | "undefined" | "-"
            );
            if !empty && row.album != row.title {
                by.push_str(&format!(" · {}", safe(&row.album)))
            }
            ink(
                c,
                if picked && !look.classic {
                    look.mark
                } else {
                    look.dim
                },
            );
            line(&by, y + 32.);
        }
    }
    /// The first lines of the lyrics of a row.
    fn peek(&self, i: usize) -> String {
        let rows = self.rows.borrow();
        let Some(row) = rows.get(i) else {
            return String::new();
        };
        let timed = parse(&row.synced);
        let lines: Vec<_> = if row.plain.is_empty() {
            timed.iter().map(|l| l.1.as_str()).collect()
        } else {
            row.plain.lines().collect()
        };
        let lines = lines.into_iter().filter(|l| !l.trim().is_empty());
        lines.take(4).collect::<Vec<_>>().join("\n")
    }
}
impl App {
    pub(super) fn search_lyrics(self: &Rc<Self>) {
        const NAME: &str = "SEARCH LYRICS";
        let Some(t) = self.p.borrow().queue.current().cloned() else {
            return self.flash("PLAY A SONG FIRST", 1500);
        };
        let file = file_of(&t);
        if let Some(w) = opened(NAME, &file) {
            return w.present();
        }
        let (w, body) = window(self, NAME, &file, 452);
        let names = as_shown(&t);
        label(
            &body,
            "lyr-note",
            &format!("For: {names}"),
            [LEFT, 31, ROOM],
        );
        let read = smart::as_song(&t);
        let song = entry(&body, "Song", &read.title, [LEFT, 53, 199]);
        let artist = entry(&body, "Artist", &read.artist, [222, 53, 199]);
        artist.set_placeholder_text(Some("optional"));

        let list = Rc::new(List::default());
        let old = kept(&t);
        list.picked.set(if old.picked { old.id } else { 0 });
        let area = gtk::DrawingArea::new();
        area.set_can_focus(true);
        area.set_has_tooltip(true);
        area.add_events(
            EventMask::POINTER_MOTION_MASK
                | EventMask::LEAVE_NOTIFY_MASK
                | EventMask::BUTTON_PRESS_MASK
                | EventMask::BUTTON_RELEASE_MASK
                | EventMask::KEY_PRESS_MASK,
        );
        let sc = scroller();
        silver_bar(&sc);
        sc.set_widget_name("lyr-list");
        sc.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        sc.add(&area);
        put(&body, &sc, LEFT, 106, ROOM, 260);
        sunken(&body, [LEFT, 106, ROOM, 260]);
        let me = list.clone();
        area.connect_draw(move |area, c| {
            me.draw(c, area.allocated_width());
            Propagation::Stop
        });
        let over = {
            let me = list.clone();
            move |area: &gtk::DrawingArea, i: Option<usize>| {
                if me.over.replace(i) != i {
                    area.queue_draw()
                }
            }
        };
        let (me, go) = (list.clone(), over.clone());
        area.connect_motion_notify_event(move |area, e| {
            go(area, me.at(e.position().1));
            Propagation::Proceed
        });
        area.connect_leave_notify_event(move |area, _| {
            over(area, None);
            Propagation::Proceed
        });
        let me = list.clone();
        area.connect_query_tooltip(move |area, _, y, _, tip| {
            let Some(i) = me.at(f64::from(y)) else {
                return false;
            };
            tip.set_text(Some(&me.peek(i)));
            let (w, y) = (area.allocated_width(), i as i32 * HIGH);
            tip.set_tip_area(&gtk::gdk::Rectangle::new(0, y, w, HIGH));
            true
        });
        // The lyrics of a row are this song's from now on.
        let pick = {
            let (a, me, t, w) = (self.clone(), list.clone(), t.clone(), w.downgrade());
            Rc::new(move |i: usize| {
                let Some(row) = me.rows.borrow().get(i).cloned() else {
                    return;
                };
                a.pick_lyrics(&t, &row);
                a.flash("LYRICS SAVED FOR THIS SONG", 1500);
                if let Some(w) = w.upgrade() {
                    w.close()
                }
            })
        };
        // (a click counts when the pointer is still on the row it was pressed on)
        let pressed = Rc::new(Cell::new(None));
        let (me, on) = (list.clone(), pressed.clone());
        area.connect_button_press_event(move |area, e| {
            let at = me.at(e.position().1).filter(|_| e.button() == 1);
            on.set(at);
            me.over.set(at);
            area.queue_draw();
            Propagation::Stop
        });
        let (me, go) = (list.clone(), pick.clone());
        area.connect_button_release_event(move |_, _| {
            if let Some(i) = pressed.take().filter(|i| me.over.get() == Some(*i)) {
                go(i)
            }
            Propagation::Stop
        });

        let search = {
            let (a, me, dur) = (self.clone(), list.clone(), t.dur);
            let (song, artist) = (song.clone(), artist.clone());
            let area = area.downgrade();
            Rc::new(move || {
                let title = song.text().trim().to_owned();
                let by = artist.text().trim().to_owned();
                need(&song, title.is_empty());
                if title.is_empty() {
                    return;
                }
                let show = {
                    let (me, area) = (me.clone(), area.clone());
                    move |says: String, rows: Vec<Row>| {
                        let Some(area) = area.upgrade() else {
                            return;
                        };
                        area.set_size_request(-1, rows.len() as i32 * HIGH);
                        me.says.replace(says);
                        me.rows.replace(rows);
                        me.over.set(None);
                        area.queue_draw()
                    }
                };
                show("Searching LRCLIB...".into(), vec![]);
                let my = me.asked.get().wrapping_add(1);
                me.asked.set(my);
                let me = me.clone();
                let ask = smart::search(a.services.client.clone(), title.clone(), by.clone(), dur);
                a.services.task(ask, move |found| {
                    // (another search was started meanwhile)
                    if me.asked.get() != my {
                        return;
                    }
                    match found {
                        Err(why) => show(
                            format!("Could not reach the lyrics service.\n{why}"),
                            vec![],
                        ),
                        Ok(rows) if rows.is_empty() => {
                            let by = if by.is_empty() {
                                by
                            } else {
                                format!(" by {by}")
                            };
                            let hint = "Try fewer words, or leave the artist empty.";
                            show(
                                format!("No lyrics found for \"{title}\"{by}.\n{hint}"),
                                rows,
                            )
                        }
                        Ok(rows) => show(String::new(), rows),
                    }
                })
            })
        };
        for e in [&song, &artist] {
            let go = search.clone();
            e.connect_activate(move |_| go());
        }
        let go = search.clone();
        put(
            &body,
            &press("Search", Face::Gold, move || go()),
            429,
            69,
            76,
            28,
        );

        let on = Rc::new(Cell::new(self.cfg.borrow().smart_lyrics));
        let (a, lamp) = (self.clone(), on.clone());
        let b = press("Smart lyrics", Face::Lamp(on), move || {
            lamp.set(!lamp.get());
            a.set_smart_lyrics(lamp.get())
        });
        b.set_tooltip_text(Some(
            "Smart lyrics: for every song, Soranix searches the lyrics itself, picks the best match and sets \
             the timing (videos with an intro get shifted; your corrections are kept per song)",
        ));
        put(&body, &b, LEFT, 377, 138, 28);
        let (a, win) = (self.clone(), w.downgrade());
        let b = press("Upload lyrics", Face::Silver, move || {
            if let Some(w) = win.upgrade() {
                w.close()
            }
            a.upload_lyrics()
        });
        b.set_tooltip_text(Some(
            "Upload lyrics for this song to LRCLIB (lrclib.net) for everyone: paste them or open an .lrc file",
        ));
        put(&body, &b, 211, 377, 130, 28);
        let (a, win, whose) = (self.clone(), w.downgrade(), t.clone());
        let b = press("Automatic lyrics", Face::Silver, move || {
            a.unpick_lyrics(&whose);
            a.flash("AUTOMATIC LYRICS AGAIN", 1500);
            if let Some(w) = win.upgrade() {
                w.close()
            }
        });
        b.set_tooltip_text(Some(
            "Forget your pick for this song and use the lyrics Soranix finds by itself",
        ));
        b.set_sensitive(old.picked);
        put(&body, &b, 347, 377, 158, 28);
        let win = w.downgrade();
        let b = press("Close", Face::Silver, move || {
            if let Some(w) = win.upgrade() {
                w.close()
            }
        });
        put(&body, &b, 429, 411, 76, 28);

        let me = list.clone();
        w.connect_key_press_event(move |w, e| {
            let rows = me.rows.borrow().len();
            let k = e.keyval();
            if k == key::Escape {
                w.close()
            } else if (k == key::Down || k == key::Up) && rows > 0 {
                let i = match me.over.get().filter(|_| area.has_focus()) {
                    None => 0,
                    Some(i) if k == key::Down => (i + 1).min(rows - 1),
                    Some(i) => i.saturating_sub(1),
                };
                area.grab_focus();
                me.over.set(Some(i));
                let y = i as f64 * f64::from(HIGH);
                sc.vadjustment().clamp_page(y, y + f64::from(HIGH));
                area.queue_draw()
            } else if area.has_focus()
                && (k == key::Return || k == key::KP_Enter || k == key::space)
            {
                if let Some(i) = me.over.get() {
                    pick(i)
                }
            } else {
                return Propagation::Proceed;
            }
            Propagation::Stop
        });
        song.grab_focus();
        w.show_all();
        search()
    }
    /// Smart lyrics on or off: what was found by itself is looked up again.
    fn set_smart_lyrics(self: &Rc<Self>, on: bool) {
        self.cfg.borrow_mut().smart_lyrics = on;
        self.save();
        forget_found();
        self.flash(
            if on {
                "SMART LYRICS: ON"
            } else {
                "SMART LYRICS: OFF"
            },
            1500,
        );
        let now = self.p.borrow().queue.current().cloned();
        if let Some(t) = now {
            self.load_lyrics(&t)
        }
    }
}
fn as_shown(t: &Track) -> String {
    if t.artist.is_empty() || t.service == YT && ytm::missing_artist(t) {
        t.title.clone()
    } else {
        format!("{} - {}", t.title, t.artist)
    }
}

// ---- uploading --------------------------------------------------------------------------------

const HINT: &str = "Paste the lyrics here, or open an .lrc file.\n\nSynced lyrics: one line each, like\n\
                    [00:12.30] First line\n[00:15.80] Second line\n\nWithout times they are uploaded as plain lyrics.";
fn seconds_text(secs: u64) -> String {
    duration(secs.saturating_mul(1000))
}
/// The window's own height, without a message.
const TALL: i32 = 492;

struct Form {
    win: gtk::Window,
    body: gtk::Fixed,
    boxes: [gtk::Entry; 4],
    text: gtk::TextView,
    kind: gtk::Label,
    hint: gtk::Label,
    says: gtk::Label,
    /// "Upload" and "Cancel", which make room for the message.
    ends: RefCell<Vec<(gtk::Button, i32)>>,
    busy: Cell<bool>,
}
impl Form {
    fn text(&self) -> String {
        let b = self.text.buffer();
        let all = b.and_then(|b| b.text(&b.start_iter(), &b.end_iter(), false));
        all.map_or(String::new(), |t| t.to_string())
    }
    fn say(&self, text: &str, bad: bool) {
        self.says.set_text(text);
        self.says
            .set_widget_name(if bad { "lyr-bad" } else { "lyr-note" });
        self.says.set_visible(!text.is_empty());
        let more = if text.is_empty() {
            0
        } else {
            self.says.preferred_height_for_width(ROOM).1 + 9
        };
        for (b, x) in self.ends.borrow().iter() {
            self.body.move_(b, *x, 451 + more)
        }
        self.body.set_size_request(WIDE, TALL + more)
    }
    fn refresh(&self) {
        let text = self.text();
        self.hint.set_visible(text.is_empty());
        let w = upload::written(&text);
        let kind = match (w.synced.lines().count(), w.plain.is_empty()) {
            (0, true) => String::new(),
            (0, false) => "(plain, no times)".into(),
            (n, _) => format!("(synced: {n} timed lines)"),
        };
        let look = if look().classic {
            " foreground=\"#9aa0c4\""
        } else {
            ""
        };
        self.kind.set_markup(&format!(
            "Lyrics <span weight=\"normal\"{look}> {kind}</span>"
        ));
        // A file for a song of another length is probably for another version of it.
        let theirs = w.tags.get("length").map_or(0, |l| upload::seconds(l));
        let ours = upload::seconds(&self.boxes[3].text());
        if theirs > 0 && ours > 0 && theirs.abs_diff(ours) > 3 {
            let (theirs, ours) = (seconds_text(theirs), seconds_text(ours));
            self.say(
                &format!(
                    "Note: the file says the song is {theirs} long, the playing song is {ours}. \
                     Make sure the timing fits this version."
                ),
                false,
            )
        } else {
            self.say("", false)
        }
    }
    fn fill(&self, text: &str) {
        let text = text
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n")
            .replace(['\r', '\0'], "\n");
        let tags = upload::written(&text).tags;
        // (a file's own names only go where there are none)
        for (e, tag) in self.boxes.iter().zip(["ti", "ar", "al"]) {
            if let Some(name) = tags.get(tag).filter(|_| e.text().trim().is_empty()) {
                e.set_text(name)
            }
        }
        if let Some(b) = self.text.buffer() {
            b.set_text(&text)
        }
        self.refresh()
    }
    fn read(&self, app: &App, file: &Path) {
        let small = std::fs::metadata(file).is_ok_and(|m| m.len() <= 512 * 1024);
        if !small {
            return self.say("That file is too big for lyrics.", true);
        }
        match std::fs::read(file) {
            Ok(bytes) => {
                self.fill(&local::text_of(&bytes));
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                app.flash(&format!("LYRICS FROM {}", name.to_uppercase()), 1500)
            }
            Err(_) => self.say("That file can't be read.", true),
        }
    }
    /// What will be sent, when all of it is there.
    fn sheet(&self) -> Option<Sheet> {
        let [title, artist, album, length] = &self.boxes;
        self.boxes.iter().for_each(|e| need(e, false));
        let said = |e: &gtk::Entry| e.text().trim().to_owned();
        if let Some(e) = [title, artist, album]
            .into_iter()
            .find(|e| said(e).is_empty())
        {
            need(e, true);
            return None;
        }
        let seconds = upload::seconds(&length.text());
        if seconds == 0 {
            need(length, true);
            return None;
        }
        let lyrics = upload::written(&self.text());
        if lyrics.plain.is_empty() {
            self.say("Paste lyrics or open an .lrc file first.", true);
            self.text.grab_focus();
            return None;
        }
        Some(Sheet {
            title: said(title),
            artist: said(artist),
            album: said(album),
            seconds,
            lyrics,
        })
    }
    fn send(self: &Rc<Self>, app: &Rc<App>) {
        let Some(sheet) = self.sheet() else {
            return;
        };
        let what = if sheet.lyrics.synced.is_empty() {
            "plain"
        } else {
            "synced"
        };
        let question = format!(
            "Upload {what} lyrics for \"{}\" by {} ({}, {}) to LRCLIB?\n\nThey become public for everyone and \
             can't be edited or deleted afterwards.",
            sheet.title,
            sheet.artist,
            sheet.album,
            seconds_text(sheet.seconds)
        );
        if self.busy.get() || !extras::yes_or_no(&self.win, &question) {
            return;
        }
        self.wait(true);
        self.say(
            "Uploading... (LRCLIB's anti-spam check first: about 10 seconds)",
            false,
        );
        let (me, a) = (self.clone(), app.clone());
        let send = upload::publish(app.services.client.clone(), LRCLIB, sheet);
        app.services.task(send, move |done| {
            me.wait(false);
            match done {
                Ok(()) => {
                    a.flash("LYRICS UPLOADED TO LRCLIB - THANK YOU", 3000);
                    me.win.close()
                }
                Err(why) => me.say(&format!("Could not upload: {why}"), true),
            }
        })
    }
    fn wait(&self, yes: bool) {
        self.busy.set(yes);
        for (b, _) in self.ends.borrow().iter() {
            b.set_sensitive(!yes)
        }
    }
}
impl App {
    fn upload_lyrics(self: &Rc<Self>) {
        const NAME: &str = "UPLOAD LYRICS";
        let Some(t) = self.p.borrow().queue.current().cloned() else {
            return self.flash("PLAY A SONG FIRST", 1500);
        };
        let file = file_of(&t);
        if let Some(w) = opened(NAME, &file) {
            return w.present();
        }
        let (w, body) = window(self, NAME, &file, TALL);
        let about = "For LRCLIB (lrclib.net), the free lyrics database Soranix uses. Uploads are public for \
                     everyone and can't be edited or deleted afterwards.";
        let note = label(&body, "lyr-note", about, [LEFT, 31, ROOM]);
        let read = smart::as_song(&t);
        let length = if t.dur == 0 {
            String::new()
        } else {
            duration(t.dur.saturating_add(500) / 1000 * 1000)
        };
        let boxes = [
            entry(&body, "Song", &read.title, [LEFT, 68, 241]),
            entry(&body, "Artist", &read.artist, [264, 68, 241]),
            entry(&body, "Album", &read.album, [LEFT, 118, 241]),
            entry(&body, "Length", &length, [264, 118, 70]),
        ];
        boxes[3].set_tooltip_text(Some(
            "The song's length (minutes:seconds). LRCLIB matches lyrics to songs by it, so it must be right within 2 seconds.",
        ));
        let kind = label(&body, "lyr-name", "Lyrics", [LEFT, 171, ROOM]);
        let text = gtk::TextView::new();
        text.set_widget_name("lyr-text");
        even(&text);
        text.set_left_margin(7);
        text.set_right_margin(7);
        text.set_top_margin(5);
        text.set_bottom_margin(5);
        text.set_pixels_below_lines(1);
        text.set_accepts_tab(false);
        let sc = scroller();
        silver_bar(&sc);
        sc.set_widget_name("lyr-write");
        sc.add(&text);
        // (its edge shows that it is written in)
        let edge = sc.downgrade();
        text.connect_has_focus_notify(move |text| {
            if let Some(sc) = edge.upgrade() {
                let style = sc.style_context();
                if text.has_focus() {
                    style.add_class("on")
                } else {
                    style.remove_class("on")
                }
            }
        });
        let over = gtk::Overlay::new();
        over.add(&sc);
        let hint = gtk::Label::new(Some(HINT));
        hint.set_widget_name("lyr-hint");
        hint.set_halign(gtk::Align::Start);
        hint.set_valign(gtk::Align::Start);
        hint.set_margin_start(9);
        hint.set_margin_top(7);
        hint.set_xalign(0.);
        even(&hint);
        hint.set_no_show_all(true);
        over.add_overlay(&hint);
        over.set_overlay_pass_through(&hint, true);
        put(&body, &over, LEFT, 189, ROOM, 220);
        let says = label(&body, "lyr-note", "", [LEFT, 449, ROOM]);
        says.set_no_show_all(true);
        for l in [&note, &says] {
            l.set_ellipsize(pango::EllipsizeMode::None);
            l.set_line_wrap(true);
            l.set_max_width_chars(1);
        }
        let form = Rc::new(Form {
            win: w.clone(),
            body: body.clone(),
            boxes,
            text,
            kind,
            hint,
            says,
            ends: Default::default(),
            busy: Default::default(),
        });
        // (the window's own things only know the form as long as it is there)
        let weak = Rc::downgrade(&form);
        let with = move |f: &dyn Fn(&Rc<Form>)| {
            if let Some(form) = weak.upgrade() {
                f(&form)
            }
        };
        let (a, me) = (self.clone(), with.clone());
        let open = press("Open .lrc file...", Face::Silver, move || {
            me(&|f| {
                if let Some(file) = extras::pick(&f.win, "Open lyrics", None) {
                    f.read(&a, &file)
                }
            })
        });
        put(&body, &open, LEFT, 418, 138, 22);
        let showing = self.lyrics_showing(&t);
        let (a, me, now) = (self.clone(), with.clone(), showing.clone());
        let use_now = press("Use the lyrics showing now", Face::Silver, move || {
            me(&|f| f.fill(&now));
            a.flash("LYRICS FROM THE LYRICS WINDOW", 1500)
        });
        use_now.set_tooltip_text(Some(if showing.is_empty() {
            "No lyrics are showing for this song"
        } else {
            "The lyrics showing for this song now, with your timing (Sync and the shift buttons) built in"
        }));
        use_now.set_sensitive(!showing.is_empty());
        put(&body, &use_now, 159, 418, 232, 22);
        let (a, me) = (self.clone(), with.clone());
        let go = press("Upload", Face::Gold, move || me(&|f| f.send(&a)));
        put(&body, &go, 345, 451, 76, 28);
        let win = w.downgrade();
        let cancel = press("Cancel", Face::Silver, move || {
            if let Some(w) = win.upgrade() {
                w.close()
            }
        });
        put(&body, &cancel, 427, 451, 78, 28);
        form.ends.replace(vec![(go, 345), (cancel, 427)]);

        if let Some(b) = form.text.buffer() {
            let me = with.clone();
            b.connect_changed(move |_| me(&|f| f.refresh()));
        }
        let me = with.clone();
        form.boxes[3].connect_changed(move |_| me(&|f| f.refresh()));
        // An .lrc file can be dropped anywhere on the window.
        let files = [gtk::TargetEntry::new(
            "text/uri-list",
            gtk::TargetFlags::OTHER_APP,
            0,
        )];
        w.drag_dest_set(gtk::DestDefaults::ALL, &files, gtk::gdk::DragAction::COPY);
        let (a, me) = (self.clone(), with);
        let dropped = Rc::new(move |data: &gtk::SelectionData| {
            let files = data.uris();
            let mut files = files
                .iter()
                .filter_map(|u| url::Url::parse(u).ok()?.to_file_path().ok());
            let words = |f: &PathBuf| {
                let end = f
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase();
                matches!(end.as_str(), "lrc" | "txt")
            };
            if let Some(file) = files.find(words) {
                me(&|f| f.read(&a, &file))
            }
        });
        let read = dropped.clone();
        w.connect_drag_data_received(move |_, _, _, _, data, _, _| read(data));
        // (the big box takes what is dropped on it itself, and would write down the file's name)
        form.text
            .drag_dest_set_target_list(Some(&gtk::TargetList::new(&files)));
        form.text
            .connect_drag_data_received(move |text, drag, _, _, data, _, time| {
                text.stop_signal_emission_by_name("drag-data-received");
                drag.drag_finish(true, false, time);
                dropped(data)
            });
        w.connect_key_press_event(|w, e| {
            if e.keyval() == key::Escape {
                w.close();
                return Propagation::Stop;
            }
            Propagation::Proceed
        });
        // It stays until the upload is through.
        let me = form.clone();
        w.connect_delete_event(move |_, _| {
            if me.busy.get() {
                Propagation::Stop
            } else {
                Propagation::Proceed
            }
        });
        if showing.is_empty() {
            form.refresh()
        } else {
            form.fill(&showing)
        }
        form.text.grab_focus();
        w.show_all()
    }
}

#[test]
fn greens_become_the_colour_of_the_service() {
    assert_eq!(tint(0xbf, 0x8f, SP), [0x8f, 0xbf, 0x8f]);
    assert_eq!(tint(0xbf, 0x8f, YT), [0xbf, 0x8f, 0x8f]);
    assert_eq!(tint(0xff, 0x33, 5)[0], 0xff);
    assert_eq!(tint(0xff, 0x33, 5)[2], 0x33);
}
#[test]
fn huge_lyrics_durations_never_panic() {
    assert_eq!(seconds_text(230), "3:50");
    assert!(!seconds_text(upload::seconds("99999999999999999")).is_empty());
    assert!(!seconds_text(u64::MAX).is_empty());
}
