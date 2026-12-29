//! The timed lyrics: every line of the song, the one being sung in the middle. They follow the
//! song, scroll freely, and a click on a line goes there in the song.
use super::{
    super::skin::picture::{contrast, mix, Rgb},
    themes::{Ink, Shadow, Theme},
    *,
};
use gtk::pango;
use std::time::Instant;

/// The line being sung is this much bigger.
const GROWTH: f64 = 0.14;
/// The same in pixel letters: 12 pixels high among lines of 10.
const PIXEL_GROWTH: f64 = 0.2;
/// Around that line its light reaches this far, and is this strong.
const GLOW: i32 = 6;
const GLOW_LIGHT: f64 = 0.4;
/// Room between two lines, and at the sides.
const GAP: f64 = 12.;
const PIXEL_GAP: f64 = 13.5;
const SIDE: f64 = 12.;
/// How long the lyrics stay where the user scrolled to.
const HOLD: Duration = Duration::from_secs(4);
/// The longest change from one line to the next, in milliseconds.
const TURN: i64 = 560;

/// What the Player theme writes other scripts in.
const PLAIN: &str = "Lucida Console,Consolas,monospace bold 13px";

/// The fades and sung highlight must remain legible against the current skin's display.
#[derive(Clone, Copy)]
struct SkinInk {
    sung_end: Rgb,
    min_opacity: f64,
}
impl SkinInk {
    fn new(ground: Rgb, ink: Rgb) -> Self {
        let sung_end = [[0; 3], [255; 3]]
            .into_iter()
            .find(|&end| contrast(mix(ink, end, 0.4), ground) > contrast(ink, ground))
            .unwrap_or(ink);
        let min_opacity = (3..=10)
            .map(|step| f64::from(step) / 10.)
            .find(|&alpha| contrast(mix(ground, ink, alpha), ground) >= 4.5)
            .unwrap_or(1.);
        Self {
            sung_end,
            min_opacity,
        }
    }
}

#[test]
fn skin_windows_lyrics_contrast() {
    for (ground, ink, end) in [
        ([216; 3], [80; 3], [0; 3]),
        ([16; 3], [140; 3], [255; 3]),
        ([10, 40, 48], [82, 182, 215], [255; 3]),
    ] {
        let look = SkinInk::new(ground, ink);
        assert_eq!(look.sung_end, end);
        let alpha = 0.3_f64.max(look.min_opacity);
        assert!(contrast(mix(ground, ink, alpha), ground) >= 4.5);
        assert!(contrast(mix(ground, mix(ink, look.sung_end, 0.4), alpha), ground) >= 4.5);
    }
}
/// The words with letters that the pixel font doesn't have.
fn odd_words(text: &str) -> Vec<(u32, u32)> {
    let drawn = |w: &&str| w.chars().all(|c| font::glyph(c).is_some());
    let place = |w: &str| {
        let from = w.as_ptr() as usize - text.as_ptr() as usize;
        (from as u32, (from + w.len()) as u32)
    };
    let words = text.split_whitespace().filter(|w| !drawn(w));
    words.map(place).collect()
}
#[test]
fn only_words_of_other_scripts_get_another_font() {
    assert_eq!(odd_words("GOING (BIRDBRAIN) 2:09"), vec![]);
    let text = "HEY تملي YOU";
    let odd = odd_words(text);
    assert_eq!(odd.len(), 1);
    assert_eq!(&text[odd[0].0 as usize..odd[0].1 as usize], "تملي");
}

/// The outline of a text, from the current point on.
fn outline(cr: &gtk::cairo::Context, layout: &pango::Layout) {
    use gtk::glib::translate::ToGlibPtr;
    extern "C" {
        fn pango_cairo_layout_path(
            cr: *mut gtk::cairo::ffi::cairo_t,
            layout: *mut pango::ffi::PangoLayout,
        );
    }
    // SAFETY: both are alive, and are only read and drawn on.
    unsafe { pango_cairo_layout_path(cr.to_glib_none().0, layout.to_glib_none().0) }
}
/// Blurs a picture of `wide` bytes a row, like a shadow; `spread`: the standard deviation.
fn blurred(from: &[u8], wide: usize, spread: f64) -> Vec<u8> {
    let pass = |from: &[u8], step: usize, reach: usize, down: bool| -> Vec<u8> {
        let (long, high) = (wide.max(1), from.len() / wide.max(1));
        let (n, lines) = if down { (high, long) } else { (long, high) };
        let mut to = vec![0; from.len()];
        for line in 0..lines {
            let start = if down { line } else { line * long };
            let at = |i: usize| u32::from(from[start + i * step]);
            let mut sum: u32 = (0..reach.min(n)).map(at).sum();
            for i in 0..n {
                if i + reach < n {
                    sum += at(i + reach)
                }
                to[start + i * step] = (sum / (2 * reach as u32 + 1)) as u8;
                if i >= reach {
                    sum -= at(i - reach)
                }
            }
        }
        to
    };
    // Three plain averages in a row are very nearly the bell curve, at any size.
    let reach = |k: usize| {
        let all = ((spread * spread * 4. + 1.).sqrt() * 3. / 2. - 1.5)
            .max(1.)
            .round() as usize;
        ((all + k) / 3).max(usize::from(k > 0 || all > 1))
    };
    let mut now = from.to_vec();
    for k in 0..3 {
        now = pass(&now, 1, reach(k), false);
        now = pass(&now, wide, reach(k), true)
    }
    now
}
#[test]
fn light_spreads_evenly() {
    let mut dot = vec![0; 21 * 17];
    dot[8 * 21 + 10] = 255;
    let b = blurred(&dot, 21, 2.);
    let at = |x: usize, y: usize| b[y * 21 + x];
    assert!(at(10, 8) > at(11, 8) && at(11, 8) > at(12, 8) && at(0, 0) == 0);
    assert_eq!([at(8, 8), at(10, 6), at(10, 10)], [at(12, 8); 3]);
}
/// The light around the line being sung: whose, and its picture.
type Glow = ((usize, i32), gtk::cairo::ImageSurface);
/// The shadows of the line being sung: whose, and each one's picture, place and colour.
type Shadows = ((usize, i32), Vec<(gtk::cairo::ImageSurface, f64, f64, Ink)>);

/// A line's text in one weight, and what it was coloured for last.
struct Face {
    layout: pango::Layout,
    ink: Cell<Option<(u16, usize, [u16; 3])>>,
}
struct Row {
    text: String,
    /// The words the pixel font can't write.
    odd: Vec<(u32, u32)>,
    light: Face,
    bold: Face,
    top: f64,
    height: f64,
}
impl Row {
    fn attributes(&self) -> pango::AttrList {
        let attrs = pango::AttrList::new();
        let font = pango::FontDescription::from_string(PLAIN);
        for (from, to) in &self.odd {
            let mut a = pango::AttrFontDesc::new(&font);
            a.set_start_index(*from);
            a.set_end_index(*to);
            attrs.insert(a)
        }
        attrs
    }
    /// The same with room between the letters.
    fn spaced(&self, apart: f64) -> pango::AttrList {
        let list = self.attributes();
        if apart != 0. {
            let apart = (apart * f64::from(pango::SCALE)) as i32;
            list.insert(pango::AttrInt::new_letter_spacing(apart))
        }
        list
    }
    fn middle(&self) -> f64 {
        self.top + self.height / 2.
    }
}
/// Something that goes on for a while: since when, and for how long (in milliseconds).
#[derive(Clone, Copy)]
struct Span(Instant, i64);
impl Span {
    fn even(self) -> f64 {
        (self.0.elapsed().as_secs_f64() * 1000. / self.1.max(1) as f64).min(1.)
    }
    /// How far it is, gentle at both ends.
    fn part(self) -> f64 {
        let x = self.even();
        x * x * (3. - 2. * x)
    }
}
#[derive(Default)]
pub(super) struct View {
    /// The timed lyrics here, or a text without times in its label.
    pub stack: gtk::Stack,
    area: gtk::DrawingArea,
    scroll: RefCell<Option<gtk::Adjustment>>,
    rows: RefCell<Vec<Row>>,
    /// The Player theme: the letters of the player's own display, in one size and colour.
    pixel: Cell<bool>,
    skin: Cell<Option<SkinInk>>,
    glow: RefCell<Option<Glow>>,
    /// A theme with colours and letters of its own.
    theme: Cell<Option<&'static Theme>>,
    /// How the line being sung comes in, and how far it is.
    motion: Cell<motion::Motion>,
    coming: Cell<Option<Span>>,
    shadows: RefCell<Option<Shadows>>,
    /// The width and height the rows were made for.
    size: Cell<(i32, i32)>,
    /// The row being sung, the one before it, and the change between them.
    now: Cell<Option<usize>>,
    before: Cell<Option<usize>>,
    turn: Cell<Option<Span>>,
    fill: Cell<usize>,
    /// On the way to the row being sung, from here.
    glide: Cell<Option<(Span, f64)>>,
    /// Where the lyrics were put last, and how long they were then.
    placed: Cell<(f64, f64)>,
    /// When the user scrolled.
    hand: Cell<Option<Instant>>,
    /// The mouse, from the top of what is seen.
    pointer: Cell<Option<f64>>,
    hover: Cell<Option<usize>>,
    clicked: Cell<Option<Instant>>,
}
impl View {
    /// Put it in its scrolling place. `text`: the label for lyrics without times.
    pub fn build(
        self: &Rc<Self>,
        scroll: &gtk::ScrolledWindow,
        text: &gtk::Label,
        go: impl Fn(usize) + 'static,
    ) {
        use gtk::gdk::EventMask;
        self.stack.set_homogeneous(false);
        for child in [text.upcast_ref::<gtk::Widget>(), self.area.upcast_ref()] {
            child.show();
            self.stack.add(child)
        }
        scroll.add(&self.stack);
        let adj = scroll.vadjustment();
        let area = self.area.clone();
        // (its background stays in place while the lines move)
        adj.connect_value_changed(move |_| area.queue_draw());
        self.scroll.replace(Some(adj));
        self.area.add_events(
            EventMask::BUTTON_PRESS_MASK
                | EventMask::POINTER_MOTION_MASK
                | EventMask::LEAVE_NOTIFY_MASK
                | EventMask::SCROLL_MASK
                | EventMask::SMOOTH_SCROLL_MASK,
        );
        let me = Rc::downgrade(self);
        self.area.connect_draw(move |_, cr| {
            if let Some(me) = me.upgrade() {
                me.draw(cr)
            }
            glib::Propagation::Stop
        });
        let me = Rc::downgrade(self);
        self.area.connect_style_updated(move |_| {
            if let Some(me) = me.upgrade() {
                me.size.take();
            }
        });
        let me = Rc::downgrade(self);
        self.area.connect_scroll_event(move |_, _| {
            if let Some(me) = me.upgrade() {
                me.hold()
            }
            // (the scrolling place moves it)
            glib::Propagation::Proceed
        });
        let me = Rc::downgrade(self);
        self.area.connect_motion_notify_event(move |_, e| {
            if let Some(me) = me.upgrade() {
                me.pointer.set(Some(e.position().1 - me.place()));
                me.point()
            }
            glib::Propagation::Proceed
        });
        let me = Rc::downgrade(self);
        self.area.connect_leave_notify_event(move |_, _| {
            if let Some(me) = me.upgrade() {
                me.pointer.take();
                me.point()
            }
            glib::Propagation::Proceed
        });
        let me = Rc::downgrade(self);
        self.area.connect_button_press_event(move |_, e| {
            let Some(me) = me.upgrade().filter(|_| e.button() == 1) else {
                return glib::Propagation::Proceed;
            };
            // The lines move after a click: the second one of a double-click would hit another.
            let again = |at: Instant| at.elapsed() < Duration::from_millis(350);
            if e.event_type() == gtk::gdk::EventType::ButtonPress
                && !me.clicked.get().is_some_and(again)
            {
                if let Some(row) = me.row_at(e.position().1) {
                    me.clicked.set(Some(Instant::now()));
                    go(row)
                }
            }
            glib::Propagation::Stop
        });
    }
    pub fn set_theme(&self, name: &str, skin: Option<(Rgb, Rgb)>) {
        self.pixel.set(name == "Player");
        self.theme.set(themes::theme(name));
        self.skin.set(skin.map(|(ground, ink)| SkinInk::new(ground, ink)));
        window::letters_as_drawn(&self.area, self.pixel.get());
        self.area.set_widget_name(themes::id(name));
        self.size.take();
        self.area.queue_draw();
    }
    pub fn set_motion(&self, motion: motion::Motion) {
        self.motion.set(motion);
        self.coming.take();
        self.area.queue_draw()
    }
    /// Draws the line being sung, on its way in. `grown`: how much bigger than its layout it is.
    fn come_in(&self, cr: &gtk::cairo::Context, row: &Row, wide: f64, grown: f64, draw: &dyn Fn(&gtk::cairo::Context)) {
        let motion = self.motion.get();
        let Some(x) = self.coming.get().map(Span::even).filter(|_| motion != motion::Motion::Smooth) else {
            return draw(cr);
        };
        let layout = &row.bold.layout;
        let unit = f64::from(pango::SCALE);
        let (w, h) = (f64::from(layout.width()) / unit / 2., f64::from(layout.size().1) / unit / 2.);
        let letters: Vec<_> = layout.text().char_indices()
            .map(|(i, _)| layout.index_to_pos(i as i32))
            .filter(|r| r.width() != 0)
            .map(|r| [r.x().min(r.x() + r.width()), r.y(), r.width().abs(), r.height()].map(|v| f64::from(v) / unit))
            .collect();
        // Light around the letters goes past the ends of a line, and above and below them all.
        let ends = |y: f64| {
            let line = letters.iter().filter(move |l| l[1] == y);
            line.fold((f64::MAX, f64::MIN), |(a, b), l| (a.min(l[0]), b.max(l[0])))
        };
        let (first, last) = letters.iter().fold((f64::MAX, f64::MIN), |(a, b), l| (a.min(l[1]), b.max(l[1])));
        const ROOM: f64 = 24.;
        let letters: Vec<motion::Letter> = letters.iter().map(|&[x, y, lw, lh]| {
            let (from, to) = ends(y);
            let left = if x == from { ROOM } else { 0. };
            let right = if x == to { ROOM } else { 0. };
            let top = if y == first { ROOM } else { 0. };
            let under = if y == last { ROOM } else { 0. };
            [(x - w) * grown - left, (y - h) * grown - top, lw * grown + left + right, lh * grown + top + under]
        }).collect();
        motion.show(cr, x, (wide / 2., row.middle()), (w * 2. * grown, row.height * grown), &letters, draw)
    }
    pub fn is_seen(&self) -> bool {
        self.area.is_mapped()
    }
    pub fn on_map(&self, f: impl Fn() + 'static) {
        self.area.connect_map(move |_| f());
    }
    pub fn moving(&self) -> bool {
        self.turn.get().is_some() || self.glide.get().is_some() || self.coming.get().is_some()
    }
    pub fn each_frame(&self, f: impl Fn() -> glib::ControlFlow + 'static) -> gtk::TickCallbackId {
        self.area.add_tick_callback(move |_, _| f())
    }
    /// Show these lines; none: the text without times.
    pub fn set(&self, lines: &[(i64, String)], text: &gtk::Label) {
        let layout = || Face {
            layout: self.area.create_pango_layout(None),
            ink: Cell::new(None),
        };
        // (the music before the first line, and between two)
        let texts = std::iter::once("● ● ●").chain(lines.iter().map(|l| match l.1.trim() {
            "" => "♪",
            line => line,
        }));
        self.glow.take();
        self.rows.replace(if lines.is_empty() {
            vec![]
        } else {
            texts
                .map(|text| Row {
                    text: text.to_owned(),
                    odd: vec![],
                    light: layout(),
                    bold: layout(),
                    top: 0.,
                    height: 0.,
                })
                .collect()
        });
        self.size.take();
        self.restart();
        self.hand.take();
        if lines.is_empty() {
            self.stack.set_visible_child(text)
        } else {
            self.stack.set_visible_child(&self.area)
        }
        if let Some(adj) = &*self.scroll.borrow() {
            adj.set_value(0.);
            // (it wasn't the user who scrolled there)
            self.placed.set((adj.value(), adj.upper()))
        }
    }
    /// Go to the row being sung without a change from another one.
    pub fn restart(&self) {
        self.now.take();
        self.before.take();
        self.turn.take();
        self.coming.take();
        self.glide.take();
    }
    pub fn text(&self, row: usize) -> String {
        let rows = self.rows.borrow();
        rows.get(row).map_or(String::new(), |r| r.text.clone())
    }
    fn place(&self) -> f64 {
        self.scroll.borrow().as_ref().map_or(0., |a| a.value())
    }
    fn hold(&self) {
        self.hand.set(Some(Instant::now()));
        self.glide.take();
    }
    /// Follow the song again, from where the lyrics are now.
    pub fn follow(&self) {
        self.hand.take();
        self.glide
            .set(Some((Span(Instant::now(), TURN), self.place())));
    }
    fn row_at(&self, y: f64) -> Option<usize> {
        let rows = self.rows.borrow();
        let i = rows.partition_point(|r| r.top + r.height <= y);
        rows.get(i).filter(|r| r.top <= y).map(|_| i)
    }
    /// The row under the mouse lights up.
    fn point(&self) {
        let row = self
            .pointer
            .get()
            .and_then(|y| self.row_at(y + self.place()));
        if self.hover.replace(row) == row {
            return;
        }
        if let Some(w) = self.area.window() {
            let hand = row.and_then(|_| gtk::gdk::Cursor::from_name(&w.display(), "pointer"));
            w.set_cursor(hand.as_ref())
        }
        self.area.queue_draw()
    }
    /// Give every row its place, when the window or the theme changed.
    fn arrange(&self, page: f64) {
        let size = (self.area.allocated_width(), page as i32);
        if size.0 < 40 || self.size.replace(size) == size {
            return;
        }
        // (as wide as fits when it has grown: its words never move to another line)
        let pixel = self.pixel.get();
        self.glow.take();
        self.shadows.take();
        let theme = self.theme.get();
        let growth = match theme {
            Some(t) => t.sung_size / t.size - 1.,
            None if pixel => PIXEL_GROWTH,
            None => GROWTH,
        };
        // (even: then the pixels of centred letters stay on the screen's)
        let wide = ((f64::from(size.0) - 2. * SIDE) / (1. + growth) / 2.).floor() * 2.;
        let context = self.area.pango_context();
        let mut font = context.font_description().unwrap_or_default();
        let mut bold = font.clone();
        if let Some(t) = theme {
            font = t.letters(false);
            bold = t.letters(true)
        } else if !pixel {
            bold.set_weight(pango::Weight::Bold)
        }
        // Room for the first and the last line to stand in the middle.
        let edge = (page / 2. - 14.).max(20.);
        let mut top = edge;
        for row in self.rows.borrow_mut().iter_mut() {
            let big = pixel || theme.is_some_and(|t| t.capitals);
            let capitals = big.then(|| row.text.to_uppercase());
            row.odd = match &capitals {
                Some(text) if pixel => odd_words(text),
                _ => vec![],
            };
            let text = capitals.as_ref().unwrap_or(&row.text);
            let attrs = row.spaced(theme.map_or(0., |t| t.spacing));
            let mut height = 0;
            let mut lines = 1;
            for (face, font) in [(&row.light, &font), (&row.bold, &bold)] {
                let l = &face.layout;
                l.context_changed();
                l.set_font_description(Some(font));
                l.set_text(text);
                l.set_attributes(Some(&attrs));
                l.set_spacing(if pixel { 4 * pango::SCALE } else { 0 });
                face.ink.take();
                l.set_width((wide * f64::from(pango::SCALE)) as i32);
                l.set_wrap(pango::WrapMode::WordChar);
                l.set_alignment(pango::Alignment::Center);
                lines = lines.max(l.line_count());
                if let Some(t) = theme.filter(|_| l.line_count() > 0) {
                    // (as in CSS: from line to line it is this far, whatever the font says)
                    let own = f64::from(l.size().1) / f64::from(l.line_count());
                    l.set_spacing((t.step * t.size * f64::from(pango::SCALE) - own) as i32)
                }
                height = height.max(l.pixel_size().1);
            }
            row.top = top;
            row.height = match theme {
                Some(t) => {
                    let line = (t.step * t.size).max(t.step * t.sung_size - 6.);
                    f64::from(lines) * line + 8.
                }
                None => f64::from(height) + if pixel { PIXEL_GAP } else { GAP },
            };
            top += row.height;
        }
        self.area.set_size_request(-1, (top + edge) as i32);
        self.area.queue_draw()
    }
    /// The song is at this row, sung up to `fill`; `gap`: the time until the next one.
    pub fn step(&self, now: usize, fill: usize, gap: Option<i64>) {
        let Some(adj) = self.scroll.borrow().clone() else {
            return;
        };
        self.arrange(adj.page_size());
        // (the scroll bar was used)
        let (at, long) = self.placed.get();
        if long == adj.upper() && (adj.value() - at).abs() > 0.5 {
            self.hold()
        }
        let old = self.now.replace(Some(now));
        if old != Some(now) {
            if old.is_some() {
                let span = Span(Instant::now(), gap.unwrap_or(TURN).clamp(1, TURN));
                self.turn.set(Some(span));
                self.glide.set(Some((span, adj.value())));
                let long = gap.unwrap_or(motion::LONG).clamp(1, motion::LONG);
                let coming = Span(Instant::now(), long);
                self.coming.set((self.motion.get() != motion::Motion::Smooth).then_some(coming));
            }
            self.before.set(old);
            self.area.queue_draw()
        }
        if self.turn.get().is_some() {
            self.area.queue_draw();
            if self.turn.get().is_some_and(|t| t.part() >= 1.) {
                self.turn.take();
            }
        }
        if let Some(coming) = self.coming.get() {
            self.area.queue_draw();
            if coming.even() >= 1. {
                self.coming.take();
            }
        }
        if self.fill.replace(fill) != fill {
            if let Some(r) = self.rows.borrow().get(now) {
                let (y, h) = (r.top as i32 - 8, r.height as i32 + 16);
                self.area
                    .queue_draw_area(0, y, self.area.allocated_width(), h)
            }
        }
        match self.hand.get() {
            Some(at) if at.elapsed() < HOLD => {}
            hand => {
                if hand.is_some() {
                    self.follow()
                }
                if let Some(r) = self.rows.borrow().get(now) {
                    let mut to = r.middle() - adj.page_size() / 2.;
                    if let Some((span, from)) = self.glide.get() {
                        let part = span.part();
                        to = from + (to - from) * part;
                        if part >= 1. {
                            self.glide.take();
                        }
                    }
                    if (to - adj.value()).abs() > 0.25 {
                        adj.set_value(to)
                    }
                }
            }
        }
        self.placed.set((adj.value(), adj.upper()));
        self.point()
    }
    fn draw(&self, cr: &gtk::cairo::Context) {
        let style = self.area.style_context();
        let (wide, top) = (f64::from(self.area.allocated_width()), self.place());
        let page = self.scroll.borrow().as_ref().map_or(0., |a| a.page_size());
        gtk::render_background(&style, cr, 0., top, wide, page);
        // A paused song can repaint after a skin change without a playback tick.
        self.arrange(page);
        if wide < 40. {
            return;
        }
        if let Some(theme) = self.theme.get() {
            return self.draw_themed(cr, theme, (wide, top, page));
        }
        let ink = style.color(gtk::StateFlags::NORMAL);
        let skin = self.skin.get();
        let end = skin
            .map_or([255; 3], |ink| ink.sung_end)
            .map(|v| f64::from(v) / 255.);
        let min_opacity = skin.map_or(0., |ink| ink.min_opacity);
        // The sung words move farther from the background on a skin's display.
        let lit = |amount: f64| {
            let from = [ink.red(), ink.green(), ink.blue()];
            std::array::from_fn(|i| {
                ((from[i] + (end[i] - from[i]) * amount * 0.4) * 65535.).round() as u16
            })
        };
        let turn = self.turn.get().map_or(1., Span::part);
        let (now, before) = (self.now.get().unwrap_or(0), self.before.get());
        let pixel = self.pixel.get();
        // (the original's for the Player theme: its greens, and those as another colour)
        let green = ink.red() < 0.05 && ink.blue() < 0.05;
        let [past, next, later] = if green {
            [0.26, 0.71, 0.54]
        } else {
            [0.23, 1., 0.48]
        };
        let rest = |i: usize, now: usize| match i {
            _ if pixel && i < now => past,
            _ if pixel && i == now + 1 => next,
            _ if pixel => later,
            _ if i < now => 0.3,
            _ if i == now + 1 => 0.9,
            _ => 0.48,
        };
        let rows = self.rows.borrow();
        let first = rows.partition_point(|r| r.top + r.height < top - GAP);
        for (i, row) in rows.iter().enumerate().skip(first) {
            if row.top > top + page + GAP {
                break;
            }
            let (alpha, size, sung, color) = if i == now {
                let from = if pixel { next } else { 0.9 };
                (from + (1. - from) * turn, turn, self.fill.get(), lit(1.))
            } else if Some(i) == before && turn < 1. {
                let alpha = 1. + (rest(i, now) - 1.) * turn;
                (alpha, 1. - turn, row.text.len(), lit(1. - turn))
            } else {
                let was = before.map_or(rest(i, now), |b| rest(i, b));
                (was + (rest(i, now) - was) * turn, 0., 0, [0; 3])
            };
            let alpha = if self.hover.get() == Some(i) {
                1.
            } else {
                alpha.max(min_opacity)
            };
            let (size, sung) = if pixel { (0., 0) } else { (size, sung) };
            let face = if size >= 0.5 { &row.bold } else { &row.light };
            let look = ((alpha * 65535.) as u16, sung, color);
            if face.ink.replace(Some(look)) != Some(look) {
                let attrs = row.attributes();
                attrs.insert(pango::AttrInt::new_foreground_alpha(look.0));
                if sung > 0 {
                    let [r, g, b] = color;
                    let mut a = pango::AttrColor::new_foreground(r, g, b);
                    a.set_start_index(0);
                    a.set_end_index(sung as u32);
                    attrs.insert(a)
                }
                face.layout.set_attributes(Some(&attrs))
            }
            let w = f64::from(face.layout.width()) / f64::from(pango::SCALE) / 2.;
            let h = f64::from(face.layout.pixel_size().1) / 2.;
            let (mut x, mut y) = (wide / 2., row.middle());
            if pixel {
                // Whole pixels, or the letters get blurred.
                (x, y) = ((x - w).floor() + w, (y - h).floor() + h)
            }
            if pixel && i == now {
                self.come_in(cr, row, wide, 1. + PIXEL_GROWTH, &|cr| {
                    self.draw_big(cr, (i, row), (x, y), (w, h), &ink, turn)
                });
                continue;
            }
            let draw = |cr: &gtk::cairo::Context| {
                let _ = cr.save();
                cr.rectangle(0., row.top - 4., wide, row.height + 8.);
                cr.clip();
                cr.translate(x, y);
                cr.scale(1. + GROWTH * size, 1. + GROWTH * size);
                gtk::render_layout(&style, cr, -w, -h, &face.layout);
                let _ = cr.restore();
            };
            if i == now {
                self.come_in(cr, row, wide, 1. + GROWTH * size, &draw)
            } else {
                draw(cr)
            }
        }
    }
    /// The line being sung in the player's own letters: every pixel of them sharp, in its light.
    fn draw_big(
        &self,
        cr: &gtk::cairo::Context,
        (i, row): (usize, &Row),
        (x, y): (f64, f64),
        (w, h): (f64, f64),
        ink: &gtk::gdk::RGBA,
        turn: f64,
    ) {
        use gtk::cairo::{Antialias, Context, Format, ImageSurface};
        const SIZE: f64 = 1. + PIXEL_GROWTH;
        let (left, top) = ((x - w * SIZE).floor(), (y - h * SIZE).floor());
        let write = |cr: &Context, x: f64, y: f64| {
            let _ = cr.save();
            cr.translate(x, y);
            cr.scale(SIZE, SIZE);
            cr.move_to(0., 0.);
            outline(cr, &row.light.layout);
            let _ = cr.restore();
            // (round letters of other scripts are nicer when smooth)
            cr.set_antialias(match row.odd.is_empty() {
                true => Antialias::None,
                false => Antialias::Default,
            });
            let _ = cr.fill();
        };
        let size = (
            (w * 2. * SIZE) as i32 + 2 * GLOW,
            (h * 2. * SIZE) as i32 + 2 * GLOW,
        );
        let mut glow = self.glow.borrow_mut();
        if glow.as_ref().is_none_or(|g| g.0 != (i, size.0)) {
            let make = || -> Option<ImageSurface> {
                let mut shape = ImageSurface::create(Format::A8, size.0, size.1).ok()?;
                write(
                    &Context::new(&shape).ok()?,
                    f64::from(GLOW),
                    f64::from(GLOW),
                );
                let step = shape.stride();
                let light = blurred(&shape.data().ok()?, step as usize, 2.);
                ImageSurface::create_for_data(light, Format::A8, size.0, size.1, step).ok()
            };
            *glow = make().map(|g| ((i, size.0), g))
        }
        let _ = cr.save();
        if let Some((_, light)) = &*glow {
            cr.set_source_rgba(ink.red(), ink.green(), ink.blue(), GLOW_LIGHT * turn);
            let _ = cr.mask_surface(light, left - f64::from(GLOW), top - f64::from(GLOW));
        }
        cr.set_source_rgb(ink.red(), ink.green(), ink.blue());
        write(cr, left, top);
        let _ = cr.restore();
    }
    /// The lines in a theme's own colours: past, next, the others, and the one being sung.
    fn draw_themed(
        &self,
        cr: &gtk::cairo::Context,
        theme: &Theme,
        (wide, top, page): (f64, f64, f64),
    ) {
        let style = self.area.style_context();
        let turn = self.turn.get().map_or(1., Span::part);
        let (now, before) = (self.now.get().unwrap_or(0), self.before.get());
        let rest = |i: usize, now: usize| match i {
            _ if i < now => theme.past,
            _ if i == now + 1 => theme.next,
            _ => theme.line,
        };
        let rows = self.rows.borrow();
        let first = rows.partition_point(|r| r.top + r.height < top - GAP);
        for (i, row) in rows.iter().enumerate().skip(first) {
            if row.top > top + page + GAP {
                break;
            }
            let _ = cr.save();
            if i == now {
                let was = rest(i, before.unwrap_or(now));
                let grown = 1. + (theme.sung_size / theme.size - 1.) * turn;
                self.come_in(cr, row, wide, grown, &|cr| {
                    // (it moves what it draws on)
                    let _ = cr.save();
                    self.draw_sung(cr, theme, (i, row), wide, was, turn);
                    let _ = cr.restore();
                })
            } else if Some(i) == before && turn < 1. {
                self.draw_sung(cr, theme, (i, row), wide, rest(i, now), 1. - turn)
            } else {
                let was = rest(i, before.unwrap_or(now));
                let ([r, g, b], alpha) = match self.hover.get() == Some(i) {
                    true => theme.over,
                    false => mixed(was, rest(i, now), turn),
                };
                let layout = &row.light.layout;
                let look = (
                    (alpha * 65535.) as u16,
                    usize::MAX,
                    [r, g, b].map(|v| u16::from(v) * 257),
                );
                if row.light.ink.replace(Some(look)) != Some(look) {
                    let attrs = row.spaced(theme.spacing);
                    let [r, g, b] = look.2;
                    attrs.change(pango::AttrColor::new_foreground(r, g, b));
                    attrs.change(pango::AttrInt::new_foreground_alpha(look.0));
                    layout.set_attributes(Some(&attrs))
                }
                let w = f64::from(layout.width()) / f64::from(pango::SCALE) / 2.;
                let h = f64::from(layout.pixel_size().1) / 2.;
                let (x, y) = ((wide / 2. - w).round(), (row.middle() - h).round());
                edges(cr, layout, theme.edge, (x, y), alpha);
                gtk::render_layout(&style, cr, x, y, layout)
            }
            let _ = cr.restore();
        }
    }
    /// The line being sung, `part` of the way from its resting look (`rest`) to its own.
    fn draw_sung(
        &self,
        cr: &gtk::cairo::Context,
        theme: &Theme,
        (i, row): (usize, &Row),
        wide: f64,
        rest: Ink,
        part: f64,
    ) {
        use gtk::cairo::{Context, Format, ImageSurface, LinearGradient};
        let face = if part >= 0.5 { &row.bold } else { &row.light };
        let layout = &face.layout;
        let size = 1. + (theme.sung_size / theme.size - 1.) * part;
        let unit = f64::from(pango::SCALE);
        let (w, h) = (
            f64::from(layout.width()) / unit / 2.,
            f64::from(layout.size().1) / unit / 2.,
        );
        cr.translate(wide / 2., row.middle());
        cr.scale(size, size);
        cr.translate(-w, -h);
        // Its light, kept from one picture to the next.
        let full = theme.sung_size / theme.size;
        let mut shadows = self.shadows.borrow_mut();
        if !theme.glow.is_empty() && part >= 0.5 {
            let id = (i, (w * 2.) as i32);
            if shadows.as_ref().is_none_or(|s| s.0 != id) {
                let make = |&(dx, dy, blur, ink): &Shadow| {
                    let room = (blur * 1.6).ceil() + 1.;
                    let wide = (w * 2. * full + 2. * room).ceil() as i32;
                    let high = (h * 2. * full + 2. * room).ceil() as i32;
                    let mut shape = ImageSurface::create(Format::A8, wide, high).ok()?;
                    let own = Context::new(&shape).ok()?;
                    own.translate(room, room);
                    own.scale(full, full);
                    own.move_to(0., 0.);
                    outline(&own, layout);
                    let _ = own.fill();
                    drop(own);
                    if blur > 0. {
                        let step = shape.stride();
                        let soft = blurred(&shape.data().ok()?, step as usize, blur / 2.);
                        shape = ImageSurface::create_for_data(soft, Format::A8, wide, high, step)
                            .ok()?
                    }
                    Some((shape, dx - room, dy - room, ink))
                };
                *shadows = Some((id, theme.glow.iter().filter_map(make).collect()))
            }
            for (shape, x, y, ([r, g, b], alpha)) in shadows.iter().flat_map(|s| &s.1) {
                let _ = cr.save();
                cr.scale(1. / full, 1. / full);
                let [r, g, b] = [r, g, b].map(|v| f64::from(*v) / 255.);
                cr.set_source_rgba(r, g, b, alpha * (part * 2. - 1.));
                let _ = cr.mask_surface(shape, *x, *y);
                let _ = cr.restore();
            }
        }
        if part < 1. {
            edges(cr, layout, theme.edge, (0., 0.), rest.1 * (1. - part))
        }
        cr.move_to(0., 0.);
        outline(cr, layout);
        if let [(_, one)] = theme.sung {
            let ([r, g, b], alpha) = mixed(rest, (*one, 1.), part);
            let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.);
            cr.set_source_rgba(r, g, b, alpha);
            let _ = cr.fill();
            return;
        }
        let place = layout.extents().1;
        let (x, long) = (f64::from(place.x()) / unit, f64::from(place.width()) / unit);
        let colors = match theme.across {
            true => LinearGradient::new(x, 0., x + long, 0.),
            false => LinearGradient::new(0., 2. * h, 0., 0.),
        };
        for (at, color) in theme.sung {
            let ([r, g, b], alpha) = mixed(rest, (*color, 1.), part);
            let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.);
            colors.add_color_stop_rgba(*at, r, g, b, alpha)
        }
        let _ = cr.set_source(&colors);
        let _ = cr.fill();
    }
}
/// A colour on the way from one to another.
fn mixed(from: Ink, to: Ink, part: f64) -> Ink {
    let between = |a: f64, b: f64| a + (b - a) * part;
    let color = [0, 1, 2].map(|i| between(f64::from(from.0[i]), f64::from(to.0[i])).round() as u8);
    (color, between(from.1, to.1))
}
/// The hard edge around a theme's letters.
fn edges(
    cr: &gtk::cairo::Context,
    layout: &pango::Layout,
    edge: &[Shadow],
    (x, y): (f64, f64),
    alpha: f64,
) {
    for (dx, dy, _, ([r, g, b], own)) in edge {
        cr.move_to(x + dx, y + dy);
        outline(cr, layout);
        let [r, g, b] = [r, g, b].map(|v| f64::from(*v) / 255.);
        cr.set_source_rgba(r, g, b, own * alpha);
        let _ = cr.fill();
    }
}
