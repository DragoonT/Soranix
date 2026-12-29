// Soranix's own look, the same as Electron Soranix draws it with CSS: a 275-unit grid, and the
// bitmap font. (Electron's player is 118 units high; the 2 at the bottom, empty there, are left out.)
use super::{
    controls::{Button, Grab},
    lyrics::window::title_bar,
    services,
    skin::{accent, display, glyph_width, sliders},
    Player, State,
};
use gtk::cairo::{Context, LineJoin, LinearGradient};
type Rgb = (f64, f64, f64);
const INK: u32 = 0x2c2e44;
const SIGN: u32 = 0xd8dae8;
const LIGHT: u32 = 0x6d6f8e;
fn rgb(n: u32) -> Rgb {
    (
        (n >> 16) as f64 / 255.,
        ((n >> 8) & 255) as f64 / 255.,
        (n & 255) as f64 / 255.,
    )
}
/// CSS's hsl(): the hue in degrees, the others from 0 to 1.
fn hsl(h: f64, s: f64, l: f64) -> Rgb {
    let c = (1. - (2. * l - 1.).abs()) * s;
    let h = h.rem_euclid(360.) / 60.;
    let x = c * (1. - (h % 2. - 1.).abs());
    let m = l - c / 2.;
    let (r, g, b) = match h as i32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    (r + m, g + m, b + m)
}
/// The hue of a service's colour, for what is tinted with it, and how bright that is then.
/// Spotify's green is the display's own.
fn hue(service: usize) -> Option<(f64, f64)> {
    if services::SHORT_NAMES[service] == "spotify" {
        return None;
    }
    if services::SHORT_NAMES[service] == "ytm" {
        return Some((0., 1.));
    }
    let (r, g, b) = rgb(u32::from_str_radix(&services::COLORS[service][1..], 16).ok()?);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let d = most - least;
    let h = if d == 0. {
        0.
    } else if most == r {
        (g - b) / d
    } else if most == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    let bright = ((most + least) / 1.2).min(1.);
    Some(((h * 60.).rem_euclid(360.), (bright * 100.).round() / 100.))
}
/// A colour of the display (green, yellow, red) as it is with this service: what CSS's
/// `hue-rotate(..) saturate(1.1) brightness(..)` makes of it.
fn tinted(n: u32, service: usize) -> Rgb {
    let Some((h, bright)) = hue(service) else { return rgb(n) };
    let (s, c) = (h - 120.).to_radians().sin_cos();
    let turn = |(r, g, b): Rgb, m: [[f64; 3]; 3]| {
        let v = m.map(|m| (m[0] * r + m[1] * g + m[2] * b).clamp(0., 1.));
        (v[0], v[1], v[2])
    };
    let k = 1.1;
    let turned = turn(
        rgb(n),
        [
            [0.213 + c * 0.787 - s * 0.213, 0.715 - c * 0.715 - s * 0.715, 0.072 - c * 0.072 + s * 0.928],
            [0.213 - c * 0.213 + s * 0.143, 0.715 + c * 0.285 + s * 0.140, 0.072 - c * 0.072 - s * 0.283],
            [0.213 - c * 0.213 - s * 0.787, 0.715 - c * 0.715 + s * 0.715, 0.072 + c * 0.928 + s * 0.072],
        ],
    );
    let (r, g, b) = turn(
        turned,
        [
            [0.213 + 0.787 * k, 0.715 - 0.715 * k, 0.072 - 0.072 * k],
            [0.213 - 0.213 * k, 0.715 + 0.285 * k, 0.072 - 0.072 * k],
            [0.213 - 0.213 * k, 0.715 - 0.715 * k, 0.072 + 0.928 * k],
        ],
    );
    (r * bright, g * bright, b * bright)
}
/// The colour of a slider: green when low, yellow in the middle, red when high.
fn level(v: f64) -> f64 {
    120. - 120. * v.clamp(0., 1.)
}
/// The small signs under the playlist, in half units.
const SMALL: [&str; 10] = [
    "     #    #        #                 ########                          #    #               ##    ",
    "#   ##   ##        ###               ########         ##########       ##   ##   #         #  #   ",
    "#  ###  ###        #####             # #### #         ##      ##       ###  ###  #        #    #  ",
    "# ## # # ##        ##  ###           # #### #         ##      ##       ## # # ## #       #      # ",
    "###  ##  ##        ##    ##          # #### #         ##      ##       ##  ##  ###      #        #",
    "###  ##  ##        ##    ##          # #### #         ##      ##       ##  ##  ###      ##########",
    "# ## # # ##        ##  ###           # #### #         ##      ##       ## # # ## #                ",
    "#  ###  ###        #####             # #### #         ##      ##       ###  ###  #      ##########",
    "#   ##   ##        ###               ########         ##########       ##   ##   #      ##########",
    "     #    #        #                 ########                          #    #           ##########",
];
struct Face<'a>(&'a Context, &'a Player);
impl Face<'_> {
    fn paint(&self, (r, g, b): Rgb) {
        self.0.set_source_rgb(r, g, b)
    }
    fn color(&self, n: u32) {
        self.paint(rgb(n))
    }
    fn rect(&self, x: f64, y: f64, w: f64, h: f64) {
        self.0.rectangle(x, y, w, h);
        let _ = self.0.fill();
    }
    fn fill(&self, x: f64, y: f64, w: f64, h: f64, n: u32) {
        self.color(n);
        self.rect(x, y, w, h)
    }
    /// From one colour to others, from the top down or (`across`) from left to right.
    fn blend(&self, [x, y, w, h]: [f64; 4], across: bool, colors: &[(f64, Rgb)]) {
        let g = if across {
            LinearGradient::new(x, 0., x + w, 0.)
        } else {
            LinearGradient::new(0., y, 0., y + h)
        };
        for (at, (r, gr, b)) in colors {
            g.add_color_stop_rgb(*at, *r, *gr, *b)
        }
        let _ = self.0.set_source(&g);
        self.rect(x, y, w, h);
    }
    fn gradient(&self, x: f64, y: f64, w: f64, h: f64, a: u32, b: u32) {
        self.blend([x, y, w, h], false, &[(0., rgb(a)), (1., rgb(b))])
    }
    /// Text of the bitmap font, also between two units.
    fn write(&self, x: f64, y: f64, s: &str) {
        let _ = self.0.save();
        self.0.translate(x, y);
        display(self.0, s, 0, 0);
        let _ = self.0.restore();
    }
    fn label(&self, x: f64, y: f64, s: &str, n: u32) {
        self.color(n);
        self.write(x, y, s)
    }
    fn lit(&self) {
        accent(self.0, self.1.color)
    }
    /// A sunken box: the light falls on its lower right edge.
    fn inset(&self, x: f64, y: f64, w: f64, h: f64) {
        self.fill(x + 1., y + 1., w, h, LIGHT);
        self.fill(x, y, w, h, 0)
    }
    /// A silver button; held down, its shadow is at the upper left.
    fn key(&self, x: f64, y: f64, w: f64, h: f64, down: bool) {
        self.fill(x, y, w, h, 0x2a2c3c);
        let (x, y, w, h) = (x + 1., y + 1., w - 2., h - 2.);
        if down {
            self.gradient(x, y, w, h, 0xb9bbcd, 0xd6d7e4);
            self.fill(x, y, w, 1., 0x8e90a6);
            self.fill(x, y, 1., h, 0x8e90a6);
            return;
        }
        self.gradient(x, y, w, h, 0xe2e3ee, 0xc3c5d6);
        self.fill(x, y + h - 1., w, 1., 0x9496ac);
        self.fill(x + w - 1., y, 1., h, 0x9496ac);
        self.fill(x, y, w, 1., 0xffffff);
        self.fill(x, y, 1., h, 0xffffff);
    }
    /// A small button with a lamp. `lamp`: how far in it is.
    #[allow(clippy::too_many_arguments)]
    fn toggle(&self, x: f64, y: f64, w: f64, h: f64, lamp: f64, s: &str, on: bool, b: Button) {
        self.key(x, y, w, h, self.1.pressed == b);
        let (lx, ly) = (x + lamp, y + (h - 4.) / 2.);
        if on {
            // (its light on the button)
            let _ = self.0.save();
            self.0.rectangle(x + 1., y + 1., w - 2., h - 2.);
            self.0.clip();
            let (r, g, b) = rgb(u32::from_str_radix(&services::COLORS[self.1.color][1..], 16).unwrap_or(0));
            self.0.set_source_rgba(r, g, b, 0.13);
            for d in [0.5, 1., 1.5, 2.] {
                self.rect(lx - d, ly - d, 4. + 2. * d, 4. + 2. * d)
            }
            let _ = self.0.restore();
        }
        self.fill(lx, ly, 4., 4., 0);
        if on {
            self.lit()
        } else {
            self.paint(hue(self.1.color).map_or(rgb(0x3c4a3c), |(h, _)| hsl(h, 0.276, 0.227)))
        }
        self.rect(lx + 1., ly + 1., 2., 2.);
        self.label(x + lamp + 6., y + h / 2. - 2.5, s, INK)
    }
    fn body(&self, w: i32, h: i32) {
        let (w, h) = (w as f64, h as f64);
        self.fill(0., 0., w, h, 0x0f1019);
        let shades = [(0., rgb(0x3c3d55)), (0.4, rgb(0x30314a)), (1., rgb(0x262738))];
        self.blend([1., 1., w - 2., h - 2.], false, &shades);
        self.fill(1., 1., 1., h - 2., LIGHT);
        self.fill(1., h - 2., w - 2., 1., 0x14151f);
        self.fill(w - 2., 1., 1., h - 2., 0x14151f);
    }
    /// The title: golden ridges, the name, and its buttons from the right. The window in use has
    /// the bright one.
    fn title(&self, title: &str, w: i32, menu: Option<Button>, buttons: &[Button], front: bool, held: Option<Button>) {
        let w = w as f64;
        self.gradient(1., 1., w - 2., 14., 0x4a4b63, 0x2c2d40);
        let left = if menu.is_some() { 19. } else { 8. };
        let right = w - 14. - (buttons.len() as f64 - 1.) * 11. - 5.;
        let wide = glyph_width(title) as f64 + 1.;
        let ridge = ((right - left - wide - 14.) / 2.).floor();
        let (light, dark) = if front {
            (0xd6c89a, 0x5c5440)
        } else {
            (0x787878, 0x323232)
        };
        for x in [left, left + ridge + 14. + wide] {
            for y in 0..8 {
                let n = if y % 2 == 0 { light } else { dark };
                self.fill(x, 4. + y as f64, ridge, 1., n)
            }
        }
        let name = if front { 0xe8e8f0 } else { 0x8a8ca0 };
        self.label(left + ridge + 7., 5.5, title, name);
        if let Some(b) = menu {
            self.small(5., b, held == Some(b))
        }
        for (i, b) in buttons.iter().rev().enumerate() {
            self.small(w - 14. - i as f64 * 11., *b, held == Some(*b))
        }
    }
    /// A button of the title.
    fn small(&self, x: f64, b: Button, down: bool) {
        let c = self.0;
        self.fill(x, 3.5, 9., 9., 0);
        if down {
            self.fill(x + 1., 4.5, 7., 7., 0x1c1d28)
        } else {
            self.gradient(x + 1., 4.5, 7., 7., 0x555870, 0x2a2c3c)
        }
        self.fill(x + 1., 4.5, 7., 1., 0x7a7d96);
        self.fill(x + 1., 4.5, 1., 7., 0x7a7d96);
        self.color(SIGN);
        match b {
            Button::Menu => {
                for y in [6.5, 8., 9.5] {
                    self.rect(x + 2.75, y, 3.5, 1.)
                }
            }
            Button::Mini => self.rect(x + 1., 8.5, 7., 1.5),
            Button::Minimize => self.rect(x + 2.5, 8.5, 4., 1.),
            Button::Shade => {
                self.rect(x + 2.75, 8., 3.5, 0.5);
                self.rect(x + 2.75, 10.5, 3.5, 0.5);
                self.rect(x + 2.75, 8., 0.75, 3.);
                self.rect(x + 5.5, 8., 0.75, 3.)
            }
            _ => {
                c.set_line_width(1.1);
                for (from, to) in [(2.75, 5.75), (5.75, 2.75)] {
                    c.move_to(x + from, 6.75);
                    c.line_to(x + to, 9.75)
                }
                let _ = c.stroke();
            }
        }
    }
    /// The player's own bar, with its menu and four buttons.
    fn bar(&self, title: &str, w: i32, h: i32, front: bool) {
        self.body(w, h);
        let buttons = [Button::Mini, Button::Minimize, Button::Shade, Button::Close];
        self.title(title, w, Some(Button::Menu), &buttons, front, Some(self.1.pressed))
    }
    /// The body and the bar of the windows that are drawn on the player's grid and roll up.
    fn window(&self, title: &str, w: i32, h: i32, window: usize, front: bool) {
        self.body(w, h);
        // (another window's button may be the one held down)
        let held = self.1.bar.filter(|(i, _)| *i == window).map(|(_, b)| b);
        self.title(title, w, None, &[Button::Shade, Button::Close], front, held)
    }
    fn clock(&self, seconds: u64, left: bool) {
        let m = (seconds / 60).min(99);
        let s = seconds % 60;
        let active = self.1.shows_time();
        let [on, off] = [0x00e000, 0x0b2a0b].map(|n| tinted(n, self.1.color));
        for (x, d) in [(46., m / 10), (58., m % 10), (73., s / 10), (85., s % 10)] {
            let bits = [0x3f, 6, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 7, 0x7f, 0x6f][d as usize];
            // (the unlit parts first: they never cover a lit one)
            for lit in [false, true] {
                self.paint(if lit { on } else { off });
                for (j, (dx, y, w, h)) in [
                    (1., 28., 7., 2.),
                    (7., 29., 2., 5.5),
                    (7., 34.5, 2., 5.5),
                    (1., 39., 7., 2.),
                    (0., 34.5, 2., 5.5),
                    (0., 29., 2., 5.5),
                    (1., 33.5, 7., 2.),
                ]
                .into_iter()
                .enumerate()
                {
                    if lit == (active && bits & (1 << j) != 0) {
                        self.rect(x + dx, y, w, h)
                    }
                }
            }
        }
        self.paint(if active { on } else { off });
        self.rect(69., 31., 2., 2.);
        self.rect(69., 37., 2., 2.);
        self.paint(if active && left { on } else { off });
        self.rect(39., 34., 5., 2.);
    }
    /// The signs of the buttons, 12 × 10 units: solid, cut into the silver. `on`: what the player
    /// does now, it glows in the colour of the service.
    fn icon(&self, x: f64, y: f64, i: i32, scale: f64, on: bool) {
        let c = self.0;
        let shape = |points: &[(f64, f64)]| {
            c.new_sub_path();
            for (x, y) in points {
                c.line_to(*x, *y)
            }
            c.close_path()
        };
        let path = || {
            c.new_path();
            match i {
                0 => {
                    c.rectangle(1.2, 1.6, 1.2, 6.8);
                    shape(&[(6.6, 1.6), (6.6, 8.4), (3., 5.)]);
                    shape(&[(10.9, 1.6), (10.9, 8.4), (7.3, 5.)])
                }
                1 => shape(&[(3., 1.1), (3., 8.9), (9.9, 5.)]),
                2 => {
                    c.rectangle(2.6, 1.4, 2.1, 7.2);
                    c.rectangle(7.3, 1.4, 2.1, 7.2)
                }
                3 => c.rectangle(2.4, 1.4, 7.2, 7.2),
                4 => {
                    shape(&[(1.1, 1.6), (1.1, 8.4), (4.7, 5.)]);
                    shape(&[(5.4, 1.6), (5.4, 8.4), (9., 5.)]);
                    c.rectangle(9.6, 1.6, 1.2, 6.8)
                }
                _ => {
                    shape(&[(6., 1.1), (10.2, 5.4), (1.8, 5.4)]);
                    c.rectangle(1.8, 7.4, 8.4, 1.3)
                }
            }
        };
        let _ = c.save();
        c.translate(x, y);
        c.scale(scale, scale);
        c.set_line_join(LineJoin::Round);
        self.cut(&path, 0.8, true);
        if on {
            let glow = rgb(u32::from_str_radix(&services::COLORS[self.1.color][1..], 16).unwrap_or(0));
            let mixed = |(r, g, b): Rgb, to: f64, k: f64| (r + (to - r) * k, g + (to - g) * k, b + (to - b) * k);
            let g = LinearGradient::new(0., 1., 0., 9.);
            for (at, (r, gr, b)) in [(0., mixed(glow, 1., 0.55)), (0.5, glow), (1., mixed(glow, 0., 0.25))] {
                g.add_color_stop_rgb(at, r, gr, b)
            }
            let _ = c.set_source(&g);
            path();
            let _ = c.fill();
        }
        let _ = c.restore();
    }
    /// Is this button what the player does now?
    fn does(&self, i: i32) -> bool {
        matches!((i, self.1.state()), (1, State::Playing) | (2, State::Paused))
    }
    /// A sign cut into a silver button: dark, lighter at the top, with the light on its lower
    /// edge. `rim`: how much wider its round edge makes it; `solid`: filled, not only a line.
    fn cut(&self, path: &dyn Fn(), rim: f64, solid: bool) {
        let c = self.0;
        let draw = || {
            path();
            if solid {
                let _ = c.fill_preserve();
            }
            c.set_line_width(rim);
            let _ = c.stroke();
        };
        let _ = c.save();
        c.translate(0.5, 0.6);
        c.set_source_rgba(1., 1., 1., 0.85);
        draw();
        let _ = c.restore();
        path();
        let (_, top, _, bottom) = c.path_extents().unwrap_or((0., 0., 0., 10.));
        let g = LinearGradient::new(0., top, 0., bottom);
        for (at, n) in [(0., 0x54587c), (0.5, 0x2c2e44), (1., 0x14151f)] {
            let (r, gr, b) = rgb(n);
            g.add_color_stop_rgb(at, r, gr, b)
        }
        let _ = c.set_source(&g);
        draw();
    }
    /// Two arrows that chase each other round (`x`, `y`), with a 1 between them for one song.
    fn round(&self, x: f64, y: f64, one: bool) {
        let c = self.0;
        let half = |turned: bool, head: bool| {
            let _ = c.save();
            if turned {
                c.rotate(std::f64::consts::PI)
            }
            if head {
                for (x, y) in [(1.7, -5.), (4.6, -3.), (1.7, -1.)] {
                    c.line_to(x, y)
                }
                c.close_path()
            } else {
                c.move_to(-4.6, 0.6);
                c.line_to(-4.6, -1.4);
                c.arc(-3., -1.4, 1.6, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
                c.line_to(1.8, -3.)
            }
            let _ = c.restore();
        };
        let _ = c.save();
        c.translate(x, y);
        c.set_line_join(LineJoin::Round);
        for (head, rim) in [(false, 1.3), (true, 0.4)] {
            let path = || {
                c.new_path();
                half(false, head);
                c.new_sub_path();
                half(true, head)
            };
            self.cut(&path, rim, head)
        }
        if one {
            self.color(INK);
            self.rect(-0.4, -1.5, 1., 3.);
            self.rect(-1., -1.2, 0.8, 0.8)
        }
        let _ = c.restore();
    }
    /// The small visualizer: green, yellow and red, tinted by the service.
    fn visual(&self) {
        let p = self.1;
        // (after the song it sinks first)
        if p.mini_vis == 2 || (p.state() == State::Null && p.meter.still()) {
            return;
        }
        let of = |n| tinted(n, p.color);
        if p.mini_vis == 1 {
            self.paint(of(0x00e000));
            p.line(8., 7., |x, row| self.0.rectangle((25 + x) as f64, (46 + row.clamp(0, 15)) as f64, 1., 1.));
            let _ = self.0.fill();
            return;
        }
        let [low, middle, high] = [0x00c000, 0xe0c000, 0xe02000].map(of);
        for (i, (bar, peak)) in p.meter.bars.iter().zip(&p.meter.peaks).enumerate() {
            let x = 25. + i as f64 * 4.;
            let high_up = (*bar as f64 * 16.).round().clamp(0., 16.);
            // (yellow from the 10th of the 16 rows, red from the 14th)
            for (from, to, color) in [(0., 9., low), (9., 13., middle), (13., 16., high)] {
                let to = high_up.min(to);
                if to > from {
                    self.paint(color);
                    self.rect(x, 62. - to, 3., to - from)
                }
            }
            if *peak > 0.02 {
                self.paint(of(0xa8a8c8));
                self.rect(x, 61. - (*peak as f64 * 15.).round().clamp(0., 15.), 3., 1.)
            }
        }
    }
    /// The volume or the balance: a line in the colour of its level, and the knob.
    fn slider(&self, x: f64, w: f64, at: f64, high: f64) {
        self.fill(x + 1., 61., w - 2., 5., 0x0a0b12);
        let h = level(high);
        let shades = [(0., hsl(h, 1., 0.68)), (1., hsl(h, 0.78, 0.42))];
        self.blend([x + 2., 62., w - 4., 3.], false, &shades);
        let x = x + ((w - 14.) * at).round();
        self.fill(x, 58., 14., 11., 0);
        self.blend([x + 1., 59., 12., 9.], true, &[(0., rgb(0xd6d8e4)), (1., rgb(0x9a9db3))]);
        self.fill(x + 1., 59., 12., 1., 0xffffff);
        self.fill(x + 1., 59., 1., 9., 0xffffff);
        for j in [5., 7.] {
            self.fill(x + j, 61., 1., 5., 0x4a4d62)
        }
    }
}
/// The player's letters: options, always on top, song info, double size, visualizer.
pub fn letters(p: &Player, c: &Context, top: bool, double: bool) {
    let f = Face(c, p);
    f.blend([11., 24., 7., 38.], true, &[(0., rgb(0x2d2e40)), (1., rgb(0x3b3c52))]);
    for (i, letter) in ["O", "A", "I", "D", "V"].iter().enumerate() {
        if (i == 1 && top) || (i == 3 && double) {
            f.lit()
        } else {
            f.color(0x8d90a8)
        }
        let x = 14.5 - glyph_width(letter) as f64 / 2.;
        f.write(x.floor(), 25.5 + (i as f64 * 15.).floor() / 2., letter)
    }
}
pub fn player(p: &Player, c: &Context, front: bool) {
    let f = Face(c, p);
    f.bar("SORANIX", 275, 116, front);
    f.fill(9., 22., 94., 40., 0x1a1b26);
    f.inset(10., 23., 94., 40.);
    let (pos, len) = p.shown_time();
    let left = p.remaining && len > 1;
    f.clock(
        if left { len.saturating_sub(pos) } else { pos } / 1_000_000_000,
        left,
    );
    f.lit();
    match p.state() {
        State::Playing => {
            c.move_to(27., 30.);
            c.line_to(34., 34.);
            c.line_to(27., 38.);
            let _ = c.fill();
        }
        State::Paused => {
            f.rect(27., 30., 2., 8.);
            f.rect(31., 30., 2., 8.);
        }
        _ => f.rect(27., 31., 6., 6.),
    }
    f.visual();
    f.inset(111., 25., 155., 13.);
    f.lit();
    // (the words keep off the edges of their box)
    p.marquee(c, 115, 29, 147);
    for (x, v, s) in [(111., p.kbps, "KBPS"), (150., p.khz, "KHZ")] {
        f.inset(x, 42., 17., 10.);
        f.label(x + 19., 43., s, 0xc8cad8);
        if v > 0 {
            f.lit();
            let v = v.to_string();
            f.write(x + 15.5 - glyph_width(&v) as f64, 44.5, &v);
        }
    }
    for (x, label, active) in [(213., "MONO", p.mono), (237., "STEREO", !p.mono)] {
        if active && p.state() != State::Null {
            f.lit();
            f.write(x, 43., label)
        } else {
            f.label(x, 43., label, 0x6a6c82)
        }
    }
    f.slider(108., 68., p.vol, p.vol);
    let side = p.balance as f64;
    f.slider(178., 38., (side + 1.) / 2., side.abs());
    f.toggle(220., 59., 23., 12., 3., "EQ", p.eq_visible, Button::Eq);
    f.toggle(243., 59., 23., 12., 3., "PL", p.list_visible, Button::List);
    f.inset(17., 73., 248., 10.);
    f.fill(18., 74., 246., 8., 0x141522);
    let x = 18. + (217. * super::skin::played(pos, len)).round();
    f.fill(x, 74., 29., 8., 0);
    f.gradient(x + 1., 75., 27., 6., 0xd0d2df, 0x8f92a8);
    f.fill(x + 1., 75., 27., 1., 0xffffff);
    f.fill(x + 1., 75., 1., 6., 0xffffff);
    for j in [12., 14., 16.] {
        f.fill(x + j, 76., 1., 4., 0x4a4d62)
    }
    for i in 0..6 {
        let (x, y, w, h) = match i {
            4 => (109., 89., 22., 18.),
            5 => (137., 90., 22., 16.),
            i => (17. + i as f64 * 23., 89., 23., 18.),
        };
        f.key(x, y, w, h, p.pressed == Button::Key(i));
        let down = if p.pressed == Button::Key(i) { 0.5 } else { 0. };
        f.icon(x + w / 2. - 6. + down, y + h / 2. - 5. + down, i, 1., f.does(i));
    }
    f.toggle(165., 91., 44., 14., 3., "SHUFFLE", p.queue.shuffle, Button::Shuffle);
    f.toggle(211., 91., 27., 14., 3., "", p.queue.repeat, Button::Repeat);
    f.round(228.2, 98., p.queue.one);
    let _ = c.save();
    c.translate(1., 1.);
    super::skin::draw_pixel_logo(c, p.color, None, None, (p.lit, p.pressed == Button::Logo));
    let _ = c.restore();
}
/// Rolled up: only the title is left, as in Electron Soranix.
pub fn strip(p: &Player, c: &Context, front: bool) {
    let f = Face(c, p);
    f.bar("SORANIX", 275, 14, front);
    f.fill(0., 13., 275., 1., 0x0f1019);
}
/// The height of mini mode: a title bar and one row.
pub const MINI: i32 = 36;
/// Mini mode: the time, the song, the buttons, the volume, and the place in the song below.
pub fn mini(p: &Player, c: &Context, front: bool) {
    let f = Face(c, p);
    f.bar("SORANIX", 275, MINI, front);
    let (pos, len) = p.shown_time();
    f.fill(6., 18., 30., 11., 0);
    if p.shows_time() {
        let left = p.remaining && len > 1;
        let s = if left { len.saturating_sub(pos) } else { pos } / 1_000_000_000;
        let text = format!("{}{}:{:02}", if left { "-" } else { "" }, s / 60, s % 60);
        f.lit();
        display(c, &text, 21 - glyph_width(&text) / 2, 21);
    }
    f.fill(39., 18., 104., 11., 0);
    f.lit();
    p.marquee(c, 42, 21, 98);
    for i in 0..5 {
        let x = 147. + i as f64 * 13.;
        f.key(x, 18., 13., 11., p.pressed == Button::Key(i));
        f.icon(x + 2., 19.75, i, 0.75, f.does(i))
    }
    f.fill(217., 21., 52., 5., 0);
    f.fill(218., 22., 50., 3., 0x0a0b12);
    let h = level(p.vol);
    let shades = [(0., hsl(h, 1., 0.68)), (1., hsl(h, 0.78, 0.42))];
    f.blend([218., 22., (50. * p.vol).round(), 3.], false, &shades);
    // The place in the song: a thin line along the bottom.
    f.fill(4., 31., 267., 3., 0x141522);
    f.color(if p.held == Grab::Seek { 0xf0cc58 } else { 0xc9a83a });
    f.rect(4., 31., (267. * super::skin::played(pos, len)).round(), 3.);
}
pub fn equalizer(p: &Player, c: &Context, front: bool) {
    let f = Face(c, p);
    f.window("SORANIX EQUALIZER", 275, 116, 4, front);
    f.toggle(15., 19., 25., 12., 3., "ON", p.enabled, Button::EqOn);
    f.toggle(41., 19., 30., 12., 4., "AUTO", p.auto, Button::EqAuto);
    f.key(218., 19., 44., 12., p.pressed == Button::Presets);
    f.label(226.5, 22.5, "PRESETS", INK);
    // The curve: a smooth line through the sliders.
    for i in 0..10 {
        f.fill(89. + i as f64 * 12., 18., 1., 19., 0x9497b4)
    }
    let at = |i: usize| (2. + i as f64 * 12., 17. * (12. - p.gains[i + 1]) / 24. + 1.);
    let (r, g, b) = rgb(if p.enabled { 0xf0d020 } else { 0xa09a60 });
    c.set_source_rgba(r, g, b, 0.78);
    c.set_line_width(1.);
    for x in 0..113 {
        let x = x as f64;
        let k = (((x - 2.) / 12.).ceil() as i32 - 1).clamp(0, 8) as usize;
        let ((x0, y0), (x1, y1)) = (at(k), at(k + 1));
        let t = ((x - x0) / (x1 - x0)).clamp(0., 1.);
        c.line_to(87.5 + x, 18. + y0 + (y1 - y0) * t * t * (3. - 2. * t))
    }
    let _ = c.stroke();
    for (y, dash, s) in [(41.5, 44., "+12DB"), (67.5, 70., "+0DB"), (94.5, 97., "-12DB")] {
        f.label(61. - glyph_width(s) as f64, y, s, 0xe6e0a0);
        f.rect(63., dash, 4., 1.)
    }
    for (y, n) in [(44., 0x6e7192), (70., 0x8a8db0), (96., 0x6e7192)] {
        f.fill(17., y, 4., 1., n);
        for i in 0..11 {
            f.fill(74. + i as f64 * 18., y, 4., 1., n)
        }
    }
    for (i, x) in sliders().enumerate() {
        let x = x as f64;
        // Red when boosted, yellow at 0, green when cut.
        let h = level((p.gains[i] + 12.) / 24.);
        let mut shades = [(0., hsl(h, 0.95, 0.66)), (1., hsl(h, 0.9, 0.42))];
        if !p.enabled {
            // (off: nearly grey, and darker)
            for (_, (r, g, b)) in &mut shades {
                let grey = 0.2126 * *r + 0.7152 * *g + 0.0722 * *b;
                for v in [r, g, b] {
                    *v = (grey + (*v - grey) * 0.15) * 0.7
                }
            }
        }
        f.fill(x + 5., 38., 5., 65., 0x0a0b12);
        f.blend([x + 6., 39., 3., 63.], true, &shades);
        let (x, y) = (x + 2., 65. - (p.gains[i] * 26. / 12.).round());
        f.fill(x, y, 11., 11., 0x191b29);
        f.gradient(x + 1., y + 1., 9., 9., 0xbcc0d8, 0x8f94b2);
        f.fill(x + 1., y + 9., 9., 1., 0x60647f);
        f.fill(x + 9., y + 1., 1., 9., 0x60647f);
        f.fill(x + 1., y + 1., 9., 1., 0xdde0f0);
        f.fill(x + 1., y + 1., 1., 9., 0xdde0f0);
        for j in [3., 5., 7.] {
            f.fill(x + 3., y + j, 5., 1., 0x2a2d42)
        }
        for j in [3., 7.] {
            f.fill(x + j, y + 3., 1., 5., 0x2a2d42)
        }
        let s = [
            "PREAMP", "70", "180", "320", "600", "1K", "3K", "6K", "12K", "14K", "16K",
        ][i];
        f.label((2. * x + 11. - glyph_width(s) as f64).ceil() / 2., 104., s, 0xe6e8f2);
    }
}
/// A length of time, also of hours.
fn long(s: u64) -> String {
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}
pub fn playlist(p: &Player, c: &Context, w: i32, footer: i32, seen: super::skin::Seen) {
    let f = Face(c, p);
    f.window("SORANIX PLAYLIST", w, footer + 38, 2, seen.front);
    let (wide, y) = (w as f64, footer as f64);
    f.fill(1., 15., wide - 2., y - 16., 0x2a2b3d);
    // (the list itself is a widget on top of this)
    f.fill(12., 15., wide - 19., y - 16., 0);
    f.fill(wide - 7., 15., 1., y - 16., LIGHT);
    f.gradient(1., y, wide - 2., 37., 0x3a3b52, 0x26273a);
    f.fill(1., y - 1., wide - 2., 1., 0);
    for (x, lines) in [
        (12., &["ADD"][..]),
        (37., &["REM"]),
        (62., &["SEL"]),
        (87., &["MISC"]),
        (wide - 54., &["MY", "LISTS"]),
        (wide - 29., &["LIST", "OPTS"]),
    ] {
        f.key(x, y + 9.5, 22., 18., false);
        for (i, s) in lines.iter().enumerate() {
            let top = if lines.len() == 1 { 16. } else { 12.5 + 7. * i as f64 };
            f.label(x + (22. - glyph_width(s) as f64) / 2., y + top, s, 0x232538)
        }
    }
    let all = seen.list_total.unwrap_or_else(|| p.queue.duration()) / 1000;
    let now = if p.state() == State::Null {
        ":".into()
    } else {
        long(p.time().0 / 1_000_000_000)
    };
    let sums = format!("{}/{}", long(seen.picked / 1000), long(all));
    let room = (glyph_width(&sums) as f64 + 6.).max(62.);
    for (x, top, width, s) in [
        (wide - 93. - room, 10.5, room, sums),
        (wide - 90., 15., 30., now),
    ] {
        f.inset(x, y + top, width, 7.);
        f.lit();
        f.write(x + (width - glyph_width(&s) as f64) / 2., y + top + 1., &s);
    }
    f.color(0xc8cad8);
    for (j, row) in SMALL.iter().enumerate() {
        for (i, dot) in row.bytes().enumerate() {
            if dot == b'#' {
                c.rectangle(wide - 149. + i as f64 / 2., y + 20.5 + j as f64 / 2., 0.5, 0.5)
            }
        }
    }
    let _ = c.fill();
}

/// One of the small buttons that ADD, REM, SEL and MISC open, with the line at its left: 25 x 18.
pub fn small_button(p: &Player, c: &Context, lines: &[&str], lit: bool) {
    let f = Face(c, p);
    f.fill(0., 0., 3., 18., 0x14151f);
    f.fill(1., 0., 1., 18., LIGHT);
    f.key(3., 0., 22., 18., lit);
    for (i, s) in lines.iter().enumerate() {
        let top = if lines.len() == 1 { 6.5 } else { 3. + 7. * i as f64 };
        f.label(3. + (22. - glyph_width(s) as f64) / 2., top, s, 0x232538)
    }
}

pub fn frame(p: &Player, c: &Context, title: &str, (w, h): (i32, i32), state: [bool; 2]) {
    let f = Face(c, p);
    let (x, y) = (w as f64, h as f64);
    f.fill(0., 0., x, y, 0x686982);
    f.fill(0., 0., x - 1., y - 1., 0x10101d);
    f.fill(1., 1., x - 2., y - 2., 0x252638);
    f.gradient(2., 2., x - 4., y - 4., 0x39394f, 0x252637);
    title_bar(c, title, w, 25, state, None)
}
#[test]
fn colours_are_the_ones_electron_shows() {
    let is = |(r, g, b): Rgb, want: u32, what: &str| {
        let got = [r, g, b].map(|v| (v * 255.).round() as i32);
        let want = [want >> 16, want >> 8 & 255, want & 255].map(|v| v as i32);
        // (a browser works with whole numbers in between)
        assert!(got.iter().zip(want).all(|(a, b)| (a - b).abs() <= 2), "{what}: {got:?} {want:?}");
    };
    // Measured in Electron Soranix with SoundCloud: bars, their peaks, the clock.
    let sc = services::SHORT_NAMES.iter().position(|n| *n == "sc").unwrap();
    for (from, to) in [
        (0x00c000, 0xf56b00),
        (0xe0c000, 0xf576d2),
        (0xe02000, 0x981be1),
        (0xa8a8c8, 0x84ada3),
        (0x00e000, 0xf57e00),
        (0x0b2a0b, 0x361b06),
    ] {
        is(tinted(from, sc), to, &format!("{from:x}"))
    }
    let spotify = services::SHORT_NAMES.iter().position(|n| *n == "spotify").unwrap();
    is(tinted(0x00c000, spotify), 0x00c000, "Spotify's own green");
    // Sliders: green at the bottom, yellow in the middle, red at the top.
    is(hsl(level(0.), 1., 0.5), 0x00ff00, "low");
    is(hsl(level(0.5), 1., 0.5), 0xffff00, "middle");
    is(hsl(level(1.), 1., 0.5), 0xff0000, "high");
}
#[test]
fn buttons_answer_where_they_are_drawn() {
    use super::controls::button_at;
    // Each button as it is drawn: its corners, inside the edge it may share with the next one.
    let mut all = vec![
        (0, 220, 59, 23, 12, Button::Eq),
        (0, 243, 59, 23, 12, Button::List),
        (0, 165, 91, 44, 14, Button::Shuffle),
        (0, 211, 91, 27, 14, Button::Repeat),
        (0, 137, 90, 22, 16, Button::Key(5)),
        (0, 109, 89, 22, 18, Button::Key(4)),
        (4, 15, 19, 25, 12, Button::EqOn),
        (4, 41, 19, 30, 12, Button::EqAuto),
        (4, 218, 19, 44, 12, Button::Presets),
        (0, 228, 3, 9, 9, Button::Mini),
        (0, 239, 3, 9, 9, Button::Minimize),
        (0, 250, 3, 9, 9, Button::Shade),
        (0, 261, 3, 9, 9, Button::Close),
        (0, 5, 3, 9, 9, Button::Menu),
    ];
    all.extend((0..4).map(|i| (0, 17 + i * 23, 89, 23, 18, Button::Key(i))));
    for (window, x, y, w, h, b) in all {
        for (x, y) in [(x + 1, y + 1), (x + w - 2, y + 1), (x + 1, y + h - 2), (x + w - 2, y + h - 2)] {
            assert_eq!(button_at(window, true, x, y), b, "{x} {y}");
        }
    }
}
