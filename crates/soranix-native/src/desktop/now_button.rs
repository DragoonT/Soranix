//! The button that opens and closes the Now Playing window: a small display with bars that go with
//! the music. The user's own drawing (230 x 44), in a narrower frame. A skin gives it its colours.
use super::{
    skin::{contrast, mix, toned, Rgb, Sheets},
    *,
};

pub(super) const WIDE: i32 = 196;
pub(super) const HIGH: i32 = 26;
/// How much more room it takes than the library's layout has for it.
pub(super) const MORE: i32 = WIDE - 101;
const FRAME: Duration = Duration::from_millis(75);
/// How the bars stand when nothing plays, and how they dance when Soranix can't hear the music
/// itself (another app plays it).
const DANCE: [[usize; 6]; 7] = [
    [2, 4, 6, 3, 5, 2],
    [3, 5, 4, 5, 6, 3],
    [4, 6, 3, 6, 4, 4],
    [2, 4, 5, 4, 3, 2],
    [3, 2, 6, 3, 5, 3],
    [2, 3, 5, 4, 6, 2],
    [2, 4, 5, 3, 5, 2],
];
/// From the lowest piece of a bar to the highest.
const COLORS: [u32; 6] = [0x66bb40, 0x82d852, 0xa7ed62, 0xb8ee66, 0xdfed71, 0xffbd52];
const INK: u32 = 0xa6ec62;
/// The letters, five pixels wide.
const TEXT: [[u8; 7]; 11] = [
    [0b10001, 0b11001, 0b11001, 0b10101, 0b10011, 0b10011, 0b10001], // N
    [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110], // O
    [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001], // W
    [0; 7],
    [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000], // P
    [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111], // L
    [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001], // A
    [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100], // Y
    [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111], // I
    [0b10001, 0b11001, 0b11001, 0b10101, 0b10011, 0b10011, 0b10001], // N
    [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110], // G
];

/// The colours it is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Dress {
    rim: Rgb,
    line: Rgb,
    lit: Rgb,
    face: Rgb,
    pressed: Rgb,
    /// Round the display, the display, and the lines across it.
    dark: Rgb,
    back: Rgb,
    lines: Rgb,
    ink: Rgb,
    arrow: Rgb,
    bars: [Rgb; 6],
}
const fn rgb(c: u32) -> Rgb {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}
impl Dress {
    /// The drawing's own, for the Soranix skin.
    const OWN: Self = Self {
        rim: rgb(0x0b0c0f),
        line: rgb(0x62666d),
        lit: rgb(0x9aa0aa),
        face: rgb(0x282c33),
        pressed: rgb(0x1c1f25),
        dark: rgb(0x080a08),
        back: rgb(0x101610),
        lines: rgb(0x141d14),
        ink: rgb(INK),
        arrow: rgb(0xffbd52),
        bars: [
            rgb(COLORS[0]),
            rgb(COLORS[1]),
            rgb(COLORS[2]),
            rgb(COLORS[3]),
            rgb(COLORS[4]),
            rgb(COLORS[5]),
        ],
    };
    /// In a skin: its playlist's background, its display's letters, its visualizer's colours and
    /// its buttons round them.
    fn of(art: &Sheets) -> Self {
        const BLACK: Rgb = [0; 3];
        const WHITE: Rgb = [255; 3];
        let col = &art.look.colors;
        let back = col["lcdBg"];
        let ink = toned(col["text"], back, 4.5);
        let face = art.get("btn").map_or(col["headBg"], |b| b.face());
        let line = mix(face, if contrast(face, WHITE) > 2. { WHITE } else { BLACK }, 0.35);
        // The visualizer's colours go from its highest row (2) to its lowest (17).
        let bars = std::array::from_fn(|i| {
            let own = art.look.vis.as_ref().map(|v| v[17 - i * 3]);
            toned(own.unwrap_or(mix(ink, WHITE, i as f64 * 0.1)), back, 2.5)
        });
        Self {
            rim: mix(face, BLACK, 0.75),
            line,
            lit: mix(line, WHITE, 0.4),
            face,
            pressed: mix(face, BLACK, 0.35),
            dark: mix(back, BLACK, 0.4),
            back,
            lines: mix(back, ink, 0.08),
            ink,
            arrow: toned(bars[5], back, 4.),
            bars,
        }
    }
}

#[derive(Default)]
pub(super) struct NowButton {
    button: RefCell<Option<gtk::Button>>,
    runs: Cell<bool>,
    frame: Cell<usize>,
    /// The six bars, 0 to 6. None: no song has played yet, or it was stopped.
    bars: Cell<Option<[usize; 6]>>,
    meter: RefCell<audio::MiniMeter>,
}
impl App {
    pub(super) fn now_button(self: &Rc<Self>) -> gtk::Button {
        let a = self.clone();
        let b = plain_button("Now Playing", move || {
            if a.windows[6].is_visible() {
                a.toggle(6)
            } else {
                a.lyrics()
            }
        });
        b.set_widget_name("now");
        let a = Rc::downgrade(self);
        b.connect_draw(move |b, c| {
            let Some(a) = a.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let state = b.state_flags();
            let lit = state.contains(gtk::StateFlags::PRELIGHT);
            let down = state.contains(gtk::StateFlags::ACTIVE);
            let dress = {
                let p = a.p.borrow();
                if p.classic { Dress::OWN } else { Dress::of(&p.art) }
            };
            draw(c, &dress, a.now_bars.bars.get().unwrap_or(DANCE[0]), lit, down);
            glib::Propagation::Stop
        });
        let a = Rc::downgrade(self);
        b.connect_map(move |_| {
            if let Some(a) = a.upgrade() {
                a.run_now_button()
            }
        });
        self.now_bars.button.replace(Some(b.clone()));
        b
    }
    /// The bars move while a song plays and the button is on the screen. Paused, they stay as
    /// they are.
    pub(super) fn run_now_button(self: &Rc<Self>) {
        let n = &self.now_bars;
        let shown = |a: &App| {
            let there = a.now_bars.button.borrow();
            a.on_show(3) && there.as_ref().is_some_and(|b| b.is_mapped())
        };
        let draw = |a: &App| {
            if let Some(b) = a.now_bars.button.borrow().as_ref() {
                b.queue_draw()
            }
        };
        let state = self.p.borrow().state();
        if state != State::Playing {
            if state == State::Null && n.bars.take().is_some() {
                n.meter.take();
                draw(self)
            }
            return;
        }
        if n.runs.get() || !shown(self) {
            return;
        }
        n.runs.set(true);
        let a = Rc::downgrade(self);
        let last = Cell::new(std::time::Instant::now());
        glib::timeout_add_local(FRAME, move || {
            let Some(a) = a.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let n = &a.now_bars;
            if !shown(&a) || a.p.borrow().state() != State::Playing {
                n.runs.set(false);
                return glib::ControlFlow::Break;
            }
            let past = last.replace(std::time::Instant::now()).elapsed().as_secs_f32();
            let sound = a.p.borrow().a.sounding();
            let bars = match &sound {
                Some((s, rate)) => {
                    let mut m = n.meter.borrow_mut();
                    m.step(Some((&s[..], *rate)), past);
                    six(&m.bars)
                }
                None => {
                    let at = (n.frame.get() + 1) % DANCE.len();
                    n.frame.set(at);
                    DANCE[at]
                }
            };
            if n.bars.replace(Some(bars)) != Some(bars) {
                draw(&a)
            }
            glib::ControlFlow::Continue
        });
    }
}
/// The player's bars in six groups: the highest of each counts. One piece always stays.
fn six(bars: &[f32]) -> [usize; 6] {
    std::array::from_fn(|i| {
        let part = &bars[i * bars.len() / 6..(i + 1) * bars.len() / 6];
        let high = part.iter().copied().fold(0f32, f32::max);
        ((high * 6.).round() as usize).clamp(1, 6)
    })
}
fn draw(c: &gtk::cairo::Context, dress: &Dress, bars: [usize; 6], lit: bool, down: bool) {
    let fill = |color: Rgb, x: i32, y: i32, w: i32, h: i32| {
        let [r, g, b] = color.map(|v| f64::from(v) / 255.);
        c.set_source_rgb(r, g, b);
        c.rectangle(f64::from(x), f64::from(y), f64::from(w), f64::from(h));
        let _ = c.fill();
    };
    let (w, h) = (WIDE, HIGH);
    fill(dress.rim, 0, 0, w, h);
    fill(if lit { dress.lit } else { dress.line }, 1, 1, w - 2, h - 2);
    fill(if down { dress.pressed } else { dress.face }, 2, 2, w - 4, h - 4);
    fill(dress.dark, 3, 3, w - 6, h - 6);
    fill(dress.back, 4, 4, w - 8, h - 8);
    for y in (4..h - 4).step_by(2) {
        fill(dress.lines, 4, y, w - 8, 1)
    }
    let push = i32::from(down);
    let (x, y) = (8 + push, push);
    for (i, high) in bars.into_iter().enumerate() {
        for (n, color) in dress.bars.into_iter().take(high).enumerate() {
            fill(color, x + 5 * i as i32, y + 19 - 3 * n as i32, 4, 2)
        }
    }
    let mut x = x + 36;
    for letter in TEXT {
        if letter == [0; 7] {
            x += 5;
            continue;
        }
        for (row, dots) in letter.into_iter().enumerate() {
            for dot in (0..5).filter(|d| dots & (16 >> d) != 0) {
                fill(dress.ink, x + 2 * dot, y + 6 + 2 * row as i32, 2, 2)
            }
        }
        x += 13
    }
    for n in 0..6 {
        fill(dress.arrow, x + 4 + n, y + 7 + n, 1, 12 - 2 * n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skin_gives_it_colours_that_can_be_read() {
        for (back, text) in [([0; 3], [0, 230, 250]), ([255; 3], [250, 240, 20]), ([128; 3], [120; 3])] {
            let mut art = Sheets::default();
            art.look.colors.set("lcdBg", back);
            art.look.colors.set("text", text);
            let d = Dress::of(&art);
            assert_eq!(d.back, back);
            assert!(contrast(d.ink, back) >= 4.5, "{d:?}");
            assert!(d.bars.iter().all(|b| contrast(*b, back) >= 2.5), "{d:?}")
        }
    }
    #[test]
    fn the_bars_go_with_the_music() {
        assert_eq!(six(&[0.; 19]), [1; 6]);
        assert_eq!(six(&[1.; 19]), [6; 6]);
        let mut low = [0.; 19];
        low[0] = 0.5;
        assert_eq!(six(&low), [3, 1, 1, 1, 1, 1]);
        // (every bar of the player is in one of them)
        for i in 0..19 {
            let mut one = [0.; 19];
            one[i] = 1.;
            assert_eq!(six(&one).iter().filter(|h| **h == 6).count(), 1)
        }
    }
}
