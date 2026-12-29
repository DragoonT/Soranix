//! How the windows look in a classic skin, at Winamp 2's positions (Electron: the styles in
//! skin.js, skin-parts.js and skin-windows.js). Sizes are the skin's own pixels.
use super::{
    parts::{has_letters, letters_drawn, spell, Tone, STRIPS},
    picture::{round, Rgb},
    windows, *,
};
use crate::desktop::ui::duration;

/// What a window shows that the player itself doesn't know.
#[derive(Clone, Copy, Default)]
pub struct Seen {
    /// It is the window you use.
    pub front: bool,
    pub rolled: bool,
    /// The lit letters at the player's left side.
    pub on_top: bool,
    pub double: bool,
    /// How long the picked songs of the playlist are, in milliseconds.
    pub picked: u64,
    /// The duration of the rows shown when the Playlist window is in Up Next mode.
    pub list_total: Option<u64>,
}

pub struct Paint<'a> {
    pub art: &'a Sheets,
    pub c: &'a cairo::Context,
}
impl Paint<'_> {
    #[allow(clippy::too_many_arguments)]
    pub fn put(&self, key: &str, sx: i32, sy: i32, w: i32, h: i32, x: i32, y: i32) {
        blitter(self.art, self.c)(key, sx, sy, w, h, x, y)
    }
    /// One of the made pieces, whole.
    fn piece(&self, key: &str, x: i32, y: i32) {
        if let Some(p) = self.art.get(key) {
            self.put(key, 0, 0, p.w, p.h, x, y)
        }
    }
    /// A piece again and again over a place.
    fn tile(&self, key: &str, x: i32, y: i32, w: i32, h: i32) {
        let Some(p) = self.art.get(key).filter(|p| p.w > 0 && p.h > 0) else {
            return;
        };
        for dy in (0..h).step_by(p.h as usize) {
            for dx in (0..w).step_by(p.w as usize) {
                self.put(key, 0, 0, p.w.min(w - dx), p.h.min(h - dy), x + dx, y + dy)
            }
        }
    }
    /// A part of a picture made to fit, every pixel sharp.
    fn stretch(&self, key: &str, [sx, sy, sw, sh]: [i32; 4], [x, y, w, h]: [f64; 4]) {
        let Some(surface) = self.art.get(key).and_then(Sheet::surface) else {
            return;
        };
        if w <= 0. || h <= 0. {
            return;
        }
        let c = self.c;
        let _ = c.save();
        c.rectangle(x, y, w, h);
        c.clip();
        c.translate(x, y);
        c.scale(w / sw as f64, h / sh as f64);
        if c.set_source_surface(surface, -sx as f64, -sy as f64)
            .is_ok()
        {
            c.source().set_filter(cairo::Filter::Nearest);
            c.rectangle(0., 0., sw as f64, sh as f64);
            let _ = c.fill();
        }
        let _ = c.restore();
    }
    pub fn rgb(&self, [r, g, b]: Rgb, a: f64) {
        let [r, g, b] = [r, g, b].map(|v| v as f64 / 255.);
        self.c.set_source_rgba(r, g, b, a)
    }
    pub fn color(&self, name: &str) {
        self.rgb(self.art.look.colors[name], 1.)
    }
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) {
        self.c.rectangle(x as f64, y as f64, w as f64, h as f64);
        let _ = self.c.fill();
    }
    /// Where the letters of a text are in the skin's text.bmp, if it can write them all.
    fn spelled(&self, text: &str) -> Option<Vec<(i32, i32)>> {
        let own = self.art.get("text").map(|t| &t.pic);
        (has_letters(own) && own.is_some_and(letters_drawn))
            .then(|| spell(text))
            .flatten()
    }
    fn wide(&self, text: &str) -> i32 {
        match self.spelled(text) {
            Some(at) => at.len() as i32 * 5,
            None => plain_width(self.c, text),
        }
    }
    /// The display's letters: the skin's own, or Soranix's in the same colour for what the skin
    /// can't write.
    fn letters(&self, text: &str, x: i32, y: i32) {
        match self.spelled(text) {
            Some(at) => {
                for (i, (cx, cy)) in at.into_iter().enumerate() {
                    self.put("text", cx * 5, cy * 6, 5, 6, x + i as i32 * 5, y)
                }
            }
            None => {
                self.color("text");
                display(self.c, text, x, y)
            }
        }
    }
    /// A text in its own place, at the left or the right end of it.
    fn write(&self, text: &str, [x, y, w]: [i32; 3], right: bool) {
        let _ = self.c.save();
        self.c.rectangle(x as f64, y as f64 - 1., w as f64, 8.);
        self.c.clip();
        let from = if right { x + w - self.wide(text) } else { x };
        self.letters(text, from, y);
        let _ = self.c.restore();
    }
    /// The display's own background over words that are painted there.
    fn blank(&self, x: i32, y: i32, w: i32) {
        for dx in (0..w).step_by(5) {
            self.put("text", 150, 0, 5.min(w - dx), 6, x + dx, y)
        }
    }
}
/// A number of a window, in the middle of its box, in the letters the playlist shows its times in.
/// `false`: the skin has none of its own, or not enough room for them.
pub fn number(p: &Player, c: &cairo::Context, (w, h): (i32, i32), text: &str) -> bool {
    let g = p.paint(c);
    let wide = g.wide(text) * 2;
    if p.classic || g.spelled(text).is_none() || wide > w {
        return false;
    }
    let _ = c.save();
    c.rectangle(0., 0., w as f64, h as f64);
    c.clip();
    c.translate(((w - wide) / 2) as f64, ((h - 12) / 2) as f64);
    c.scale(2., 2.);
    g.letters(text, 0, 0);
    let _ = c.restore();
    true
}
fn plain_width(c: &cairo::Context, text: &str) -> i32 {
    let known = |ch: char| font::glyph(ch.to_ascii_uppercase()).is_some();
    if text.chars().all(known) {
        glyph_width(&text.to_uppercase()) + 1
    } else {
        Words::new(c, text, 8., false).width.ceil() as i32
    }
}
/// The digit pictures: nums_ex.bmp, or else numbers.bmp.
fn digits(art: &Sheets) -> Option<&'static str> {
    ["nums_ex", "numbers"]
        .into_iter()
        .find(|k| art.get(*k).is_some())
}
/// A thumb's picture in the rolled-up equalizer: left, middle or right.
fn third(f: f64) -> i32 {
    if f <= 0.34 {
        0
    } else if f <= 0.67 {
        1
    } else {
        2
    }
}
/// The equalizer's curve: how far down it is for each of 113 columns.
pub fn curve(bands: &[f64]) -> Vec<i32> {
    let (w, h) = (113., 19.);
    let at = |i: usize| {
        (
            2. + i as f64 * (w - 5.) / 9.,
            (h - 2.) * (12. - bands[i]) / 24. + 1.,
        )
    };
    (0..113)
        .map(|x| {
            let x = x as f64;
            let k = (0..8).find(|k| at(k + 1).0 >= x).unwrap_or(8);
            let ((x0, y0), (x1, y1)) = (at(k), at(k + 1));
            let t = ((x - x0) / (x1 - x0)).clamp(0., 1.);
            round(y0 + (y1 - y0) * t * t * (3. - 2. * t)).clamp(0., h - 1.) as i32
        })
        .collect()
}
/// Which of the 28 pictures of an equalizer slider: the lowest first.
pub fn slot(db: f64) -> (i32, i32) {
    let n = round((db + 12.) / 24. * 27.).clamp(0., 27.) as i32;
    (13 + n % 14 * 15, 164 + n / 14 * 65)
}
/// How far down an equalizer knob is.
pub fn knob(db: f64) -> i32 {
    round((12. - db) / 24. * 52.) as i32
}

impl Player {
    fn paint<'a>(&'a self, c: &'a cairo::Context) -> Paint<'a> {
        Paint { art: &self.art, c }
    }
    /// The song on the display, moving when it is too long.
    fn song(&self, g: &Paint, [x, y, w]: [i32; 3]) {
        if font::text_font().is_some() {
            g.color("text");
            if self.own_title(g.c, [x, y, w]) {
                return;
            }
        }
        let mut text = self.song_line();
        let all = g.wide(&text);
        if all <= w {
            return g.write(&text, [x, y, w], false);
        }
        text.push_str("  ***  ");
        let len = g.wide(&text).max(1);
        let moved = self.scroll_start.elapsed().as_millis() / 140 % len as u128;
        let _ = g.c.save();
        g.c.rectangle(x as f64, y as f64 - 1., w as f64, 8.);
        g.c.clip();
        for from in [x - moved as i32, x - moved as i32 + len] {
            g.letters(&text, from, y)
        }
        let _ = g.c.restore();
    }
    pub(super) fn skinned_strip(&self, c: &cairo::Context, seen: Seen) {
        let g = self.paint(c);
        g.put(
            "titlebar",
            27,
            if seen.front { 29 } else { 42 },
            275,
            14,
            0,
            0,
        );
        for (b, sx, sy, x) in [
            (Button::Menu, 0, 9, 6),
            (Button::Minimize, 9, 9, 244),
            (Button::Shade, 9, 27, 254),
            (Button::Close, 18, 9, 264),
        ] {
            if self.pressed == b {
                g.put("titlebar", sx, sy, 9, 9, x, 3)
            }
        }
        self.song(&g, [80, 4, 46]);
        // (a blank piece of the same display, over the skin's own colon)
        g.put("titlebar", 125, 32, 30, 8, 128, 3);
        let (pos, len) = self.shown_time();
        if self.state() == State::Null {
            return;
        }
        let left = self.remaining && len > 1;
        let s = if left { len.saturating_sub(pos) } else { pos } / 1_000_000_000;
        let text = format!("{}{}:{:02}", if left { "-" } else { "" }, s / 60, s % 60);
        g.write(&text, [128, 4, 30], true);
        if len > 1 {
            let at = round(played(pos, len) * 14.) as i32;
            g.put("titlebar", 20, 36, 3, 7, 226 + at, 4)
        }
    }
    pub(super) fn skinned(&self, c: &cairo::Context, seen: Seen) {
        let g = self.paint(c);
        let has_part = |key, x, y, w, h| has(&self.art, key, x, y, w, h);
        let is = |b: Button| self.pressed == b;
        g.put("main", 0, 0, 275, 116, 0, 0);
        let title = match (self.egg && self.art.look.has.egg, seen.front) {
            (true, true) => 57,
            (true, false) if has_part("titlebar", 27, 72, 275, 14) => 72,
            (true, false) => 57,
            (false, true) => 0,
            (false, false) if has_part("titlebar", 27, 15, 275, 14) => 15,
            (false, false) => 0,
        };
        g.put("titlebar", 27, title, 275, 14, 0, 0);
        // The roll-up button's pressed picture is at 9,18, as in Winamp.
        for (b, sx, sy, x) in [
            (Button::Menu, 0, 9, 6),
            (Button::Minimize, 9, 9, 244),
            (Button::Shade, 9, 18, 254),
            (Button::Close, 18, 9, 264),
        ] {
            if is(b) {
                g.put("titlebar", sx, sy, 9, 9, x, 3)
            }
        }
        // O A I D V, each lit at its own spot.
        g.put("titlebar", 304, 0, 8, 43, 10, 22);
        for (n, on, x, y, h, to) in [
            (0, false, 304, 47, 8, 3),
            (1, seen.on_top, 312, 55, 7, 11),
            (2, false, 320, 62, 7, 18),
            (3, seen.double, 328, 69, 8, 25),
            (4, false, 336, 77, 7, 33),
        ] {
            if on || is(Button::Letter(n)) {
                g.put("titlebar", x, y, 8, h, 10, 22 + to)
            }
        }
        g.put("cbuttons", 0, 0, 114, 18, 16, 88);
        g.put("cbuttons", 114, 0, 22, 16, 136, 89);
        match self.pressed {
            Button::Key(5) if has_part("cbuttons", 114, 16, 22, 16) => {
                g.put("cbuttons", 114, 16, 22, 16, 136, 89)
            }
            Button::Key(n @ 0..=4) if has_part("cbuttons", 0, 18, 114, 18) => {
                let w = if n == 4 { 22 } else { 23 };
                g.put("cbuttons", n * 23, 18, w, 18, 16 + n * 23, 88)
            }
            _ => {}
        }
        // Each of these has four pictures: off and on, both also pressed.
        let wide = |on: bool, b: Button| {
            let y = if on { 30 } else { 0 };
            face(&self.art, "shufrep", (0, y), (0, y + 15), (74, 15), is(b)).1
        };
        g.put(
            "shufrep",
            28,
            wide(self.queue.shuffle, Button::Shuffle),
            47,
            15,
            164,
            89,
        );
        g.put(
            "shufrep",
            0,
            wide(self.queue.repeat, Button::Repeat),
            28,
            15,
            210,
            89,
        );
        for (from, on, b, x) in [
            (0, self.eq_visible, Button::Eq, 219),
            (23, self.list_visible, Button::List, 242),
        ] {
            let y = if on { 73 } else { 61 };
            let at = face(
                &self.art,
                "shufrep",
                (from, y),
                (from + 46, y),
                (23, 12),
                is(b),
            );
            g.put("shufrep", at.0, y, 23, 12, x, 58)
        }
        let sounds = self.state() != State::Null;
        let lit = |on: bool| if on { 0 } else { 12 };
        g.put("monoster", 29, lit(self.mono && sounds), 27, 12, 212, 41);
        g.put("monoster", 0, lit(!self.mono && sounds), 29, 12, 239, 41);
        // 28 pictures each. The pressed knob comes first in the sheet.
        let picture = |f: f64| round(f * 27.) as i32 * 15;
        let held = |g: Grab| if self.held == g { 0 } else { 15 };
        g.put("volume", 0, picture(self.vol), 68, 13, 107, 57);
        let at = 107 + round(self.vol * 54.) as i32;
        g.put("volume", held(Grab::Volume), 422, 14, 11, at, 58);
        let balance = self.balance as f64;
        g.put("balance", 9, picture(balance.abs()), 38, 13, 177, 57);
        let at = 177 + round((balance + 1.) * 12.) as i32;
        g.put("balance", held(Grab::Balance), 422, 14, 11, at, 58);
        if self.logo {
            let look = (self.lit, self.pressed == Button::Logo);
            draw_pixel_logo(c, self.color, Some(&self.art), Some(palette(&self.art)), look);
        }
        if self.queue.one {
            // The sheet has no picture for "one song": its number on the button.
            c.set_source_rgb(0.08, 0.1, 0.2);
            display(c, "1", 230, 94);
            display(c, "1", 231, 94);
        }
        let (pos, len) = self.shown_time();
        g.put("posbar", 0, 0, 248, 10, 16, 72);
        if self.queue.current().is_some() {
            let on = self.held == Grab::Seek;
            let from = face(&self.art, "posbar", (248, 0), (278, 0), (29, 10), on);
            let at = 16 + round(played(pos, len) * 219.) as i32;
            g.put("posbar", from.0, 0, 29, 10, at, 72);
        }
        let state = match self.state() {
            State::Playing => 0,
            State::Paused => 9,
            _ => 18,
        };
        g.put("playpaus", state, 0, 9, 9, 26, 28);
        if state == 0 {
            g.put("playpaus", 36, 0, 3, 9, 24, 28)
        }
        if self.shows_time() {
            self.time_in_digits(&g, pos, len)
        }
        for (on, text, [x, y, w]) in [
            (self.kbps > 0, self.kbps, [111, 43, 15]),
            (self.khz > 0, self.khz, [156, 43, 10]),
        ] {
            if self.art.look.has.over_rate {
                g.blank(x, y, w)
            }
            // (a FLAC's 1411 is wider than its place, as in Winamp)
            let text = if text > 999 {
                format!("{}H", text / 100)
            } else {
                text.to_string()
            };
            if on {
                g.write(&text, [x, y, w], true)
            }
        }
        self.mini_spectrum(c);
        if self.art.look.has.over_song {
            g.blank(111, 27, 154)
        }
        self.song(&g, [111, 27, 154]);
    }
    fn time_in_digits(&self, g: &Paint, pos: u64, len: u64) {
        let left = self.remaining && len > 1;
        // The clock has two digits for the minutes: past 99:59 it shows hours and minutes.
        let s = ((if left { len.saturating_sub(pos) } else { pos }) / 1_000_000_000) as i32;
        let s = if s >= 6000 { s / 60 } else { s };
        let Some(key) = digits(&self.art) else {
            // (a skin without digits)
            let text = format!("{}{:02}:{:02}", if left { "-" } else { "" }, s / 60, s % 60);
            g.color("text");
            let _ = g.c.save();
            g.c.translate(99., 27.);
            g.c.scale(2., 2.);
            display(g.c, &text, -glyph_width(&text), 0);
            let _ = g.c.restore();
            return;
        };
        if left {
            // The minus sign: its own digit in nums_ex.bmp, the middle of the 2 otherwise.
            if key == "nums_ex" {
                g.put(key, 99, 0, 9, 13, 36, 26)
            } else {
                g.put(key, 20, 6, 5, 1, 38, 32)
            }
        }
        for (x, d) in [
            (48, s / 600 % 10),
            (60, s / 60 % 10),
            (78, s / 10 % 6),
            (90, s % 10),
        ] {
            g.put(key, d * 9, 0, 9, 13, x, 26)
        }
    }
    /// The button of a window's bar that is held down.
    fn bar_down(&self, window: usize, b: Button) -> bool {
        self.bar == Some((window, b))
    }
}

pub fn equalizer(p: &Player, c: &cairo::Context, seen: Seen) {
    let (g, look) = (p.paint(c), &p.art.look);
    let down = |b| p.bar_down(4, b);
    if seen.rolled && look.has.eq_shade {
        g.put("eq_ex", 0, if seen.front { 0 } else { 15 }, 275, 14, 0, 0);
        if down(Button::Shade) {
            g.put("eq_ex", 1, 47, 9, 9, 254, 3)
        }
        if down(Button::Close) {
            g.put("eq_ex", 11, 47, 9, 9, 264, 3)
        }
        let balance = (p.balance as f64 + 1.) / 2.;
        for (f, from, x, w) in [(p.vol, 1, 61, 97), (balance, 11, 164, 43)] {
            let at = x + round(f * (w - 3) as f64) as i32;
            g.put("eq_ex", from + 3 * third(f), 30, 3, 7, at, 4)
        }
        return;
    }
    g.put("eqmain", 0, 0, 275, 116, 0, 0);
    let dim = !seen.front && has(&p.art, "eqmain", 0, 149, 275, 14);
    g.put("eqmain", 0, if dim { 149 } else { 134 }, 275, 14, 0, 0);
    if down(Button::Shade) && look.has.eq_shade {
        g.put("eq_ex", 1, 38, 9, 9, 254, 3)
    }
    if down(Button::Close) {
        g.put("eqmain", 0, 125, 9, 9, 264, 3)
    }
    // Pressed, the same buttons are 118 further on.
    let is = |x: i32, w: i32, b: Button| {
        face(
            &p.art,
            "eqmain",
            (x, 119),
            (x + 118, 119),
            (w, 12),
            p.pressed == b,
        )
        .0
    };
    let on = is(if p.enabled { 69 } else { 10 }, 26, Button::EqOn);
    g.put("eqmain", on, 119, 26, 12, 14, 18);
    let auto = is(if p.auto { 95 } else { 36 }, 32, Button::EqAuto);
    g.put("eqmain", auto, 119, 32, 12, 40, 18);
    let presets = if p.pressed == Button::Presets {
        176
    } else {
        164
    };
    g.put("eqmain", 224, presets, 44, 12, 217, 18);
    for (i, x) in sliders().enumerate() {
        let (db, held) = (p.gains[i], p.held == Grab::Band(i));
        let y = 38 + knob(db);
        if look.has.sliders {
            let (sx, sy) = slot(db);
            g.put("eqmain", sx, sy, 14, 63, x, 38);
            g.put("eqmain", 0, if held { 176 } else { 164 }, 11, 11, x + 1, y)
        } else {
            g.rgb(look.colors["eqLine"], 0.85);
            g.rect(x + 6, 38, 1, 63);
            g.piece(if held { "knobD" } else { "knob" }, x + 1, y)
        }
    }
    // Each height of the graph has its own colour in the skin. (older skins have no graph: only
    // the line, over their picture)
    let own = p.art.get("eqmain").is_some_and(|e| e.h >= 313);
    if own {
        g.put("eqmain", 0, 294, 113, 19, 86, 17);
        let pre = round(17. * (12. - p.gains[0]) / 24. + 1.) as i32;
        g.put("eqmain", 0, 314, 113, 1, 86, 17 + pre)
    } else {
        g.color("eqLine")
    }
    for (x, y) in curve(&p.gains[1..]).into_iter().enumerate() {
        let x = 86 + x as i32;
        if own {
            g.put("eqmain", 115, 294 + y, 1, 1, x, 17 + y)
        } else {
            g.rect(x, 17 + y, 1, 1)
        }
    }
}

pub fn playlist(p: &Player, c: &cairo::Context, w: i32, footer: i32, seen: Seen) {
    let (g, look) = (p.paint(c), &p.art.look);
    let down = |b| p.bar_down(2, b);
    let playing = p.state() != State::Null;
    let now = if playing {
        duration(p.time().0 / 1_000_000)
    } else {
        ":".into()
    };
    if seen.rolled && look.has.list_shade {
        for x in (0..w).step_by(25) {
            g.put("pledit", 72, 57, 25, 14, x, 0)
        }
        g.put(
            "pledit",
            99,
            if seen.front { 42 } else { 57 },
            50,
            14,
            w - 50,
            0,
        );
        g.put("pledit", 72, 42, 25, 14, 0, 0);
        if playing {
            g.write(&p.caption(), [5, 4, w - 67], false);
            g.write(&now, [w - 62, 4, 32], true)
        }
        if down(Button::Shade) {
            g.put("pledit", 150, 42, 9, 9, w - 21, 3)
        }
    } else {
        for y in (20..footer).step_by(29) {
            g.put("pledit", 0, 42, 12, 29.min(footer - y), 0, y);
            g.put("pledit", 31, 42, 20, 29.min(footer - y), w - 20, y)
        }
        let row = if seen.front { 0 } else { 21 };
        for x in (0..w).step_by(25) {
            g.put("pledit", 127, row, 25, 20, x, 0)
        }
        g.put("pledit", 26, row, 100, 20, (w - 100) / 2, 0);
        g.put("pledit", 153, row, 25, 20, w - 25, 0);
        g.put("pledit", 0, row, 25, 20, 0, 0);
        if down(Button::Shade) {
            g.put("pledit", 62, 42, 9, 9, w - 21, 3)
        }
        // The bottom, with a stretch between its two ends when it is wider than Winamp's.
        for x in (125..w - 150).step_by(25) {
            match p.art.get("plB") {
                Some(_) => g.piece("plB", x, footer),
                None => g.put("pledit", 179, 0, 25, 38, x, footer),
            }
        }
        g.put("pledit", 126, 72, 150, 38, w - 150, footer);
        g.put("pledit", 0, 72, 125, 38, 0, footer);
        if small_display(&p.art, w) {
            g.put("pledit", 205, 0, 75, 38, w - 225, footer);
            let _ = c.save();
            c.rectangle((w - 223) as f64, (footer + 12) as f64, 72., 16.);
            c.clip();
            c.translate((w - 223 - 24) as f64, (footer + 12 - 43) as f64);
            p.mini_spectrum(c);
            let _ = c.restore();
        }
        let all = seen.list_total.unwrap_or_else(|| p.queue.duration());
        let text = format!("{}/{}", clock(seen.picked), clock(all));
        g.write(&text, [w - 143, footer + 10, 90], false);
        g.write(&now, [w - 92, footer + 23, 40], true);
    }
    if down(Button::Close) {
        g.put("pledit", 52, 42, 9, 9, w - 11, 3)
    }
}
fn clock(ms: u64) -> String {
    if ms < 1000 {
        "0:00".into()
    } else {
        duration(ms)
    }
}
/// Is there room in the playlist for the skin's small display?
/// (Electron: 320 for the list, with 32 for the frame at its sides)
pub fn small_display(art: &Sheets, w: i32) -> bool {
    art.look.has.list_vis && w >= 352
}

/// The frame of every other window. False: the skin has none.
pub fn frame(
    p: &Player,
    c: &cairo::Context,
    title: &str,
    (w, h): (i32, i32),
    front: bool,
    close: bool,
) -> bool {
    let (g, look) = (p.paint(c), &p.art.look);
    let Some(bottom) = look.bottom else {
        return false;
    };
    let named = |name: &str| {
        let dim = format!("{name}i");
        if front || !p.art.contains_key(&dim) {
            name.to_owned()
        } else {
            dim
        }
    };
    // The title is as big as the player's: twice its size, 14 of its 20 rows. The sides stay
    // narrow, there is more room for what is in the window. Up Next is drawn twice as big already.
    let k = if w > 275 { 2 } else { 1 };
    let high = |key: &str| p.art.get(key).map_or(0, |s| s.w);
    let (top, rest) = (14 * k, if look.from_list { 6 } else { 0 });
    g.color("winBg");
    g.rect(0, 0, w, h);
    let from = top + rest;
    g.tile("gL", 0, from, high("gL"), h - from);
    g.tile("gR", w - high("gR"), from, high("gR"), h - from);
    g.tile("gB", 0, h - bottom, w, bottom);
    g.piece("gBR", w - high("gBR"), h - bottom);
    g.piece("gBL", 0, h - bottom);
    let (left, fill, right) = (named("gTL"), named("gTF"), named("gTR"));
    let row = |sy: i32, h: i32, y: i32, w: i32, tail: f64| {
        let wide = high(&fill).max(1);
        let span = w + i32::from(tail > 0.);
        for x in (0..span).step_by(wide as usize) {
            g.put(&fill, 0, sy, wide.min(span - x), h, x, y)
        }
        let _ = c.save();
        c.translate(tail, 0.);
        g.put(&right, 0, sy, 25, h, w - 25, y);
        let _ = c.restore();
        g.put(&left, 0, sy, 25, h, 0, y)
    };
    if rest > 0 {
        // (the line round what is in the window)
        row(14, rest, top, w, 0.)
    }
    let _ = c.save();
    c.scale(k as f64, k as f64);
    let tail = f64::from(w % k) / f64::from(k);
    let w = w / k;
    row(0, 14, 0, w, tail);
    let _ = c.save();
    if !p.classic {
        c.rectangle(13., 0., (w - 26).max(0) as f64, 14.);
        c.clip();
    }
    lettering(p, &g, title, w, front);
    let _ = c.restore();
    c.translate(tail, 0.);
    let fallback = match (front, close) {
        (true, false) => "gCloseIdle",
        (true, true) => "gCloseDown",
        (false, false) => "gCloseIdlei",
        (false, true) => "gCloseDowni",
    };
    if !p.classic && p.art.contains_key(fallback) {
        g.piece(fallback, w - 11, 3);
    } else if close {
        let (x, y) = if look.from_list {
            (w - 11, 3)
        } else {
            (w - 12, 4)
        };
        g.piece("gClose", x, y)
    }
    let _ = c.restore();
    if look.colors.0.contains_key("lamp") {
        lamps(&g, w * k, top)
    }
    true
}
/// A title in the middle of its bar: in gen.bmp's letters, or in Soranix's own.
fn lettering(p: &Player, g: &Paint, title: &str, w: i32, front: bool) {
    let (c, look) = (g.c, &p.art.look);
    let written = look.letters.as_ref().and_then(|l| {
        let own = windows::title(&p.art.get("gen")?.pic, l, title, front)?;
        Some((Sheet::new(own), l.same))
    });
    let words = Words::new(c, title, 8., true);
    let pixels = title.chars().all(|ch| font::glyph(ch).is_some());
    let wide = match &written {
        Some((s, _)) => s.w,
        None if pixels => glyph_width(title),
        None => words.width.ceil() as i32,
    };
    let x = (w - wide) / 2;
    if !look.from_list && !look.generated_frame {
        // The plate under the title, with its two ends.
        let name = |n: &str| if front { n.to_owned() } else { format!("{n}i") };
        let end = ((w - wide) / 2 - 14).clamp(3, 25);
        g.put(&name("gTLE"), 25 - end, 0, end, 14, x - end, 0);
        g.put(&name("gTRE"), 0, 0, end, 14, x + wide, 0);
        for dx in (0..wide).step_by(25) {
            g.put(&name("gTC"), 0, 0, 25.min(wide - dx), 14, x + dx, 0)
        }
    }
    if let Some((s, same)) = written {
        if let Some(surface) = s.surface() {
            let _ = c.set_source_surface(surface, x as f64, 4.);
            c.source().set_filter(cairo::Filter::Nearest);
            // (the same letters for every window: dimmed in the ones you don't use)
            let _ = c.paint_with_alpha(if same && !front { 0.5 } else { 1. });
        }
        return;
    }
    let tone = &look.titles[!front as usize];
    // (the frame's corners are 25 wide)
    let styled = look.style.as_ref().filter(|_| !p.classic);
    if let Some((pic, above)) = styled.and_then(|s| s.write(title, w - 50, front)) {
        let (x, y) = ((w - pic.w) / 2, look.style.as_ref().map_or(0, |s| s.top) - above);
        if let Some(plate) = tone.plate {
            g.rgb(plate, 1.);
            g.rect(x - 3, 2, pic.w + 6, 10)
        }
        let sheet = Sheet::new(pic);
        if let Some(surface) = sheet.surface() {
            let _ = c.set_source_surface(surface, x as f64, y as f64);
            c.source().set_filter(cairo::Filter::Nearest);
            let _ = c.paint();
        }
        return;
    }
    let Tone { edge, glow, plate, .. } = *tone;
    if let Some(plate) = plate.filter(|_| look.from_list) {
        g.rgb(plate, 1.);
        g.rect(x - 7, 2, wide + 14, 10)
    }
    let show = |dx: f64, dy: f64| {
        let _ = c.save();
        c.translate(dx, dy);
        if pixels {
            display(c, title, x, 5)
        } else {
            words.show(c, x as f64, 10.)
        }
        let _ = c.restore();
    };
    let around = |far: f64| {
        for (dx, dy) in [
            (-1., 0.),
            (1., 0.),
            (0., -1.),
            (0., 1.),
            (-0.7, -0.7),
            (0.7, 0.7),
            (-0.7, 0.7),
            (0.7, -0.7),
        ] {
            show(dx * far, dy * far)
        }
    };
    if let Some(glow) = glow {
        g.rgb(glow, 0.1);
        around(1.)
    }
    if let Some(edge) = edge {
        g.rgb(edge, 0.55);
        around(0.5)
    }
    g.rgb(tone.ink(p.classic), 1.);
    show(0., 0.)
}
/// A skin whose display is lit by lamps has them under every window's bar.
fn lamps(g: &Paint, w: i32, top: i32) {
    let colors = &g.art.look.colors;
    let wide = (w - 12) as f64;
    for part in [0.18, 0.5, 0.82] {
        for (name, a, rx, ry) in [("lamp2", 0.5, 0.14, 24.), ("lamp", 1., 0.1, 11.)] {
            let [r, gr, b] = colors[name].map(|v| v as f64 / 255.);
            let light = cairo::RadialGradient::new(0., 0., 0.1, 0., 0., 1.);
            light.add_color_stop_rgba(0., r, gr, b, a);
            light.add_color_stop_rgba(1., r, gr, b, 0.);
            let _ = g.c.save();
            g.c.rectangle(0., top as f64, w as f64, ry);
            g.c.clip();
            g.c.translate(6. + part * wide, top as f64 - 2.);
            g.c.scale(rx * wide, ry);
            let _ = g.c.set_source(&light);
            let _ = g.c.paint();
            let _ = g.c.restore();
        }
    }
}

/// A button of the other windows in the skin's own buttons. Its words come from `words`, which
/// gets the colour and how far they move when it is pressed.
pub fn button(
    p: &Player,
    c: &cairo::Context,
    (w, h): (i32, i32),
    [down, lit, over]: [bool; 3],
) -> Rgb {
    let g = p.paint(c);
    let (key, ink) = if down {
        ("btnD", "btnDText")
    } else if lit {
        ("btnOn", "btnOnText")
    } else {
        ("btn", "btnText")
    };
    nine(&g, key, w as f64, h as f64, 4);
    if over && !down {
        c.set_source_rgba(1., 1., 1., 0.1);
        g.rect(0, 0, w, h)
    }
    p.art.look.colors[ink]
}
/// The colour of a button that can't be pressed now.
pub fn faint(p: &Player) -> Rgb {
    p.art.look.colors["btnDim"]
}
/// A picture with its corners as they are, and the rest between them stretched.
fn nine(g: &Paint, key: &str, w: f64, h: f64, e: i32) {
    let Some((pw, ph)) = g.art.get(key).map(|p| (p.w, p.h)) else {
        return;
    };
    let f = e as f64;
    let across = [
        (0, e, 0., f),
        (e, pw - 2 * e, f, w - 2. * f),
        (pw - e, e, w - f, f),
    ];
    let along = [
        (0, e, 0., f),
        (e, ph - 2 * e, f, h - 2. * f),
        (ph - e, e, h - f, f),
    ];
    for (sy, sh, y, h) in along {
        for (sx, sw, x, w) in across {
            g.stretch(key, [sx, sy, sw, sh], [x, y, w, h])
        }
    }
}

/// Where a scrollbar is held.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Hold {
    #[default]
    None,
    Handle,
    Less,
    More,
}
/// A scrollbar: the skin's arrows and handle. `on`: where the handle begins and ends.
pub fn scrollbar(
    p: &Player,
    c: &cairo::Context,
    (w, h): (i32, i32),
    on: (i32, i32),
    upright: bool,
    arrows: bool,
    hold: Hold,
) {
    let g = p.paint(c);
    let (thick, long) = if upright { (w, h) } else { (h, w) };
    g.color("scrollBg");
    g.rect(0, 0, w, h);
    g.color("edgeDark");
    g.rect(0, 0, w, 1);
    g.rect(0, 0, 1, h);
    let place = |at: f64, size: f64| {
        if upright {
            [0., at, thick as f64, size]
        } else {
            [at, 0., size, thick as f64]
        }
    };
    let (less, more, name) = if upright {
        ("arU", "arD", "thV")
    } else {
        ("arL", "arR", "thH")
    };
    let d = |name: &str, down: bool| {
        if down {
            format!("{name}d")
        } else {
            name.to_owned()
        }
    };
    if arrows {
        let t = thick as f64;
        g.stretch(&d(less, hold == Hold::Less), [0, 0, 14, 14], place(0., t));
        g.stretch(
            &d(more, hold == Hold::More),
            [0, 0, 14, 14],
            place((long - thick) as f64, t),
        )
    }
    // The handle: its two ends, the marks in its middle, and one of its rows between them.
    let key = d(name, hold == Hold::Handle);
    let (from, to) = (on.0 as f64, on.1 as f64);
    let part = |at: i32, size: i32| {
        if upright {
            [0, at, 14, size]
        } else {
            [at, 0, size, 14]
        }
    };
    g.stretch(&key, part(windows::THUMB_REPEAT, 1), place(from, to - from));
    if to - from >= 24. {
        g.stretch(
            &key,
            part(6, 16),
            place(((from + to) / 2. - 8.).round(), 16.),
        )
    }
    g.stretch(&key, part(24, 4), place(to - 4., 4.));
    g.stretch(&key, part(0, 4), place(from, 4.));
}
/// The playlist's: the skin's own handle in the frame's groove, twice as big.
pub fn list_scrollbar(
    p: &Player,
    c: &cairo::Context,
    (w, h): (i32, i32),
    on: (i32, i32),
    hold: Hold,
) {
    let g = p.paint(c);
    c.scale(2., 2.);
    let x = (w / 2 - 8).max(0);
    for y in (0..(h + 1) / 2).step_by(29) {
        g.put("pledit", 36 - x, 42, 8 + x, 29, 0, y)
    }
    // (nothing to scroll: GTK's handle fills it, Winamp's stays at the top)
    let at = if on.1 - on.0 >= h - 2 {
        0
    } else {
        (on.0 + on.1) / 4 - 9
    };
    let at = at.clamp(0, (h / 2 - 18).max(0));
    let from = if hold == Hold::Handle { 61 } else { 52 };
    g.put("pledit", from, 53, 8, 18, x, at)
}
/// One of the small buttons that ADD, REM, SEL, MISC and LIST open, with its part of the line at
/// the left: 25 x 18.
pub fn strip(p: &Player, c: &cairo::Context, which: usize, row: usize, lit: bool) {
    if p.classic || !p.art.look.strips[which] {
        return super::super::classic::small_button(p, c, STRIPS[which].words[row], lit);
    }
    let (g, s) = (p.paint(c), &STRIPS[which]);
    g.put("pledit", s.bar, 111 + 18 * row as i32, 3, 18, 0, 0);
    g.put(
        "pledit",
        s.x + if lit { 23 } else { 0 },
        s.rows[row],
        22,
        18,
        3,
        0,
    )
}
