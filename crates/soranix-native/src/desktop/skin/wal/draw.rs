//! A window of the skin, drawn. `Now` is what there is to show: the song, the time, the volume.
use super::{
    model::{Cut, Obj, Wal},
    num, num_or,
};
use crate::desktop::{
    font,
    skin::{
        colors::{BLACK, WHITE},
        js,
        parts::spell,
        picture::{round, Pic, Rgb},
        Sheet, Words,
    },
};
use gtk::{cairo, gdk::prelude::GdkContextExt, gdk_pixbuf::Pixbuf, pango};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Stopped,
    Playing,
    Paused,
}
/// What the player shows right now.
#[derive(Clone, Default)]
pub struct Now {
    pub state: State,
    /// In milliseconds.
    pub pos: f64,
    pub dur: f64,
    pub remaining: bool,
    /// The song as the player's display has it, "1. Artist - Song (3:45)".
    pub title: String,
    pub name: String,
    pub artist: String,
    pub album: String,
    /// Said for a moment in place of the song.
    pub msg: String,
    pub kbps: String,
    pub khz: String,
    /// 0 to 100, and -100 to 100.
    pub vol: f64,
    pub bal: f64,
    /// The preamp and the ten bands, -12 to 12.
    pub eq: [f64; 11],
    pub eq_on: bool,
    pub eq_auto: bool,
    pub shuffle: bool,
    /// 0 off, 1 all, 2 this song.
    pub repeat: u8,
    /// Soranix's windows that are open (`WINDOWS`).
    pub shown: [bool; WINDOWS.len()],
    pub cover: Option<Pixbuf>,
    /// 0 bars, 1 the line, 2 nothing.
    pub vis_mode: u8,
    pub vis_moves: bool,
    /// The loudest bar, 0 to 1.
    pub loud: f64,
    /// How long Soranix runs, in milliseconds.
    pub clock: f64,
    /// The player's list: how long, and which one plays.
    pub list: (usize, usize),
    /// The picture in the skin browser: always the same song.
    pub sample: bool,
}
pub const fn sample_eq() -> [f64; 11] {
    [0.5, 0.72, 0.8, 0.7, 0.55, 0.45, 0.42, 0.5, 0.62, 0.74, 0.8]
}
pub fn minutes(ms: f64) -> String {
    let s = (ms / 1000.).floor().max(0.) as u64;
    if s >= 3600 {
        return format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    }
    format!("{}:{:02}", s / 60, s % 60)
}
impl Now {
    pub fn sample() -> Self {
        Self { sample: true, state: State::Playing, title: "1. Some Artist - First song (3:45)".into(), ..Default::default() }
    }
    pub fn has(&self) -> bool {
        self.state != State::Stopped
    }
    pub fn time(&self, rest: bool, all: bool) -> String {
        if self.sample {
            return "1:23".into();
        }
        if !self.has() {
            return if all { "" } else { "0:00" }.into();
        }
        if !rest && !all && self.state == State::Paused && (self.clock / 500.).floor() % 2. == 1. {
            return String::new();
        }
        if all {
            return minutes(self.dur);
        }
        let left = (rest || self.remaining) && self.dur > 0.;
        let s = ((if left { self.dur - self.pos } else { self.pos }) / 1000.).floor().max(0.) as u64;
        format!("{}{}:{:02}", if left { "-" } else { "" }, s / 60, s % 60)
    }
    pub fn song(&self, length: bool) -> String {
        let t = &self.title;
        if length || self.sample {
            return t.clone();
        }
        let timed = |i: &usize| t[i + 2..].strip_suffix(')').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit() || b == b':'));
        t[..t.rfind(" (").filter(timed).unwrap_or(t.len())].into()
    }
    pub fn info(&self) -> String {
        if self.sample {
            return "320kbps stereo 44khz".into();
        }
        if self.has() && !self.kbps.is_empty() {
            return format!("{}kbps stereo {}khz", self.kbps, self.khz);
        }
        String::new()
    }
    pub fn along(&self) -> f64 {
        match () {
            _ if self.sample => 0.33,
            _ if self.dur > 0. => (self.pos / self.dur).clamp(0., 1.),
            _ => 0.,
        }
    }
    fn volume(&self) -> f64 {
        if self.sample { 0.75 } else { self.vol / 100. }
    }
    fn balance(&self) -> f64 {
        if self.sample { 0.5 } else { (self.bal + 100.) / 200. }
    }
    /// 0 the preamp, 1 to 10 the bands; 0 to 1.
    pub fn band(&self, i: usize) -> f64 {
        if self.sample {
            return sample_eq().get(i).copied().unwrap_or(0.5);
        }
        (self.eq.get(i).copied().unwrap_or(0.) + 12.) / 24.
    }
}

/// Soranix's windows as the skins' small pictures have them: 12 x 12, a row of hexadecimal each.
pub const WINDOWS: [(&str, &str, &str); 9] = [
    ("Playlist", "pl", "fff801bfd801bfd801bfd801bfd801801fff"),
    ("Library", "lib", "000db6db6db6db6db7dbbdbdddb000fff000"),
    ("Up Next", "eq", "000c00e00f0cf8cfccfccf8cf0ce0cc00000"),
    ("Now Playing", "lyr", "0ff0ff0810810810810816077f77f7e60000"),
    ("Visualizer", "vz", "0000400404405455455455455555557ff000"),
    ("MilkDrop", "md", "0f03fc7fe79ef0ff0ff0ff0f79e7fe3fc0f0"),
    ("Equalizer", "eqz", "124124124724127125127125124e24124124"),
    ("Settings", "set", "0f0369ffff9f70e60660670ef9ffff3690f0"),
    ("Skins", "sk", "1861f87fefffdfb1f81f81f81f81f81f81f8"),
];
/// The room one of them takes.
pub const STEP: f64 = 34.;

fn fill(c: &cairo::Context, color: Rgb, a: f64, x: f64, y: f64, w: f64, h: f64) {
    let [r, g, b] = color.map(|v| v as f64 / 255.);
    if a < 1. { c.set_source_rgba(r, g, b, a) } else { c.set_source_rgb(r, g, b) }
    c.rectangle(x, y, w, h);
    let _ = c.fill();
}
/// A part of a picture at a place.
#[allow(clippy::too_many_arguments)]
pub fn put(c: &cairo::Context, p: &Sheet, a: f64, sx: f64, sy: f64, w: f64, h: f64, x: f64, y: f64) {
    let Some(s) = p.surface() else { return };
    // (nothing outside the picture)
    let (w, h) = (w.min(p.w as f64 - sx), h.min(p.h as f64 - sy));
    if w <= 0. || h <= 0. || c.set_source_surface(s, x - sx, y - sy).is_err() {
        return;
    }
    c.source().set_filter(cairo::Filter::Nearest);
    c.rectangle(x, y, w, h);
    if a >= 1. {
        let _ = c.fill();
        return;
    }
    let _ = c.save();
    c.clip();
    let _ = c.paint_with_alpha(a);
    let _ = c.restore();
}
pub fn whole(c: &cairo::Context, p: &Sheet, a: f64, x: f64, y: f64) {
    put(c, p, a, 0., 0., p.w as f64, p.h as f64, x, y)
}

/// Winamp's own small buttons, which some skins only name: these are Soranix's.
pub fn own_button(id: &str) -> Option<Pic> {
    let name = id.strip_prefix("wasabi.button.")?;
    let (name, down) = name.strip_suffix(".pressed").map_or((name, false), |n| (n, true));
    let glyph = match name {
        "appmenu" => ["..#..", "..#..", "#####", "..#..", "..#.."],
        "minimize" => [".....", ".....", ".....", ".....", "#####"],
        "winshade" => ["#####", "#####", ".....", ".....", "....."],
        "unshade" => ["#####", "#...#", "#...#", "#...#", "#####"],
        "more" => [".....", "#####", ".###.", "..#..", "....."],
        "close" => ["#...#", ".#.#.", "..#..", ".#.#.", "#...#"],
        "help" => [".###.", "...#.", "..#..", ".....", "..#.."],
        _ => return None,
    };
    const DARK: Rgb = [0x14, 0x14, 0x1c];
    let either = |a: Rgb, b: Rgb| if down { a } else { b };
    let mut p = Pic::new(11, 9);
    p.fill(0, 0, 11, 9, DARK);
    p.fill(1, 1, 9, 7, either([0x8b, 0x8a, 0x80], [0xd9, 0xd6, 0xc8]));
    p.fill(1, 1, 9, 1, either([0x55, 0x54, 0x4c], [0xff, 0xfe, 0xf4]));
    p.fill(1, 7, 9, 1, either([0xc9, 0xc6, 0xb8], [0x8b, 0x8a, 0x80]));
    for (y, row) in glyph.iter().enumerate() {
        for (x, _) in row.bytes().enumerate().filter(|b| b.1 == b'#') {
            p.set(x as i32 + 3, y as i32 + 2, DARK)
        }
    }
    Some(p)
}
/// Words in Soranix's own pixel letters, and how wide they are.
pub fn letters(text: &str, color: Rgb, wide: bool) -> (Pic, i32) {
    let gap = if wide { 2 } else { 1 };
    let (mut at, mut x) = (vec![], 0);
    for ch in text.chars().flat_map(char::to_uppercase) {
        let rows = font::glyph(ch).or_else(|| font::glyph(' ')).unwrap_or("...");
        at.push((rows, x));
        x += rows.find('|').unwrap_or(rows.len()) as i32 + gap
    }
    let w = (x - gap).max(1);
    let mut p = Pic::new(w + 1, 5);
    for (rows, x) in at {
        for (y, row) in rows.split('|').enumerate() {
            for (i, _) in row.bytes().enumerate().filter(|b| b.1 == b'#') {
                p.set(x + i as i32, y as i32, color)
            }
        }
    }
    (p, w)
}

/// What is drawn, and how.
pub struct Look<'a> {
    pub now: &'a Now,
    /// Without words, handles and the x: what never looks different.
    pub plain: bool,
    /// The small visualizer: 76 x 16 of the player's own.
    pub vis: Option<&'a dyn Fn(&cairo::Context)>,
}
impl<'a> Look<'a> {
    pub fn plain(now: &'a Now) -> Self {
        Self { now, plain: true, vis: None }
    }
    pub fn words(now: &'a Now) -> Self {
        Self { now, plain: false, vis: None }
    }
}
/// (the pictures of a film lie one below the other, or side by side)
pub fn across(o: &Obj, b: &Sheet, w: f64, h: f64) -> bool {
    o.num("framewidth") != 0. || (b.w as f64 > w && b.h as f64 <= h)
}
impl Wal {
    fn image(&mut self, o: usize, k: &str) -> Option<Cut> {
        let id = self.objs[o].full(k)?.to_owned();
        self.pic(&id)
    }
    pub fn frames(&mut self, o: usize) -> f64 {
        let Some(b) = self.image(o, "image") else { return 1. };
        let [_, _, w, h] = self.place(o);
        let n = if across(&self.objs[o], &b, w, h) { b.w as f64 / w.max(1.) } else { b.h as f64 / h.max(1.) };
        n.floor().max(1.)
    }
    /// How far along a slider is, 0 to 1 (up and right are more).
    pub fn slid(&self, o: usize, now: &Now) -> f64 {
        let o = &self.objs[o];
        if let Some(h) = o.hold {
            return h;
        }
        match o.low("action").as_str() {
            "seek" => now.along(),
            "volume" => now.volume(),
            "pan" => now.balance(),
            "eq_preamp" => now.band(0),
            "eq_band" => {
                let i = num_or(o.get("param"), 1.) - 1.;
                if i.fract() == 0. && i >= -1. { now.band((i + 1.) as usize) } else { 0.5 }
            }
            _ => o.val.unwrap_or(0.),
        }
    }
    pub fn thumb(&mut self, o: usize) -> Option<Cut> {
        let me = &self.objs[o];
        let id = me.full("downthumb").filter(|_| me.down).or(me.full("hoverthumb").filter(|_| me.hover)).or(me.get("thumb"))?;
        let id = id.to_owned();
        self.pic(&id)
    }
    /// A setting that a button shows. `None`: it shows none.
    pub fn setting(&self, o: usize, now: &Now) -> Option<f64> {
        let c = self.objs[o].low("cfgattrib");
        if c.is_empty() {
            return None;
        }
        if now.sample {
            return Some(f64::from(u8::from(c.contains("shuffle"))));
        }
        Some(if c.ends_with(";shuffle") {
            f64::from(u8::from(now.shuffle))
        } else if c.ends_with(";repeat") {
            [0., 1., -1.][now.repeat.min(2) as usize]
        } else {
            self.live.kept_num(&format!("cfg/{c}"))
        })
    }
    /// Is what this button does already so? `None`: that can't be said.
    fn on(&self, o: usize, now: &Now) -> Option<bool> {
        let me = &self.objs[o];
        let action = me.low("action");
        if now.sample {
            let what = me.low("param");
            return (action == "eq_toggle" || (action == "toggle" && (what.contains("eq") || what.contains("pl")))).then_some(true);
        }
        match action.as_str() {
            "eq_toggle" => Some(now.eq_on),
            "eq_auto" => Some(now.eq_auto),
            "toggle" if me.full("param").is_some() => {
                let k = window_of(me);
                Some(WINDOWS.iter().position(|w| Some(w.1) == k).is_some_and(|i| now.shown[i]) || (k == Some("wx") && self.live.small))
            }
            _ => None,
        }
    }
    /// A button that is on (1), or the state of one that has several.
    pub fn state(&self, o: usize, now: &Now) -> i32 {
        let (me, setting) = (&self.objs[o], self.setting(o, now));
        if me.tag == "nstatesbutton" {
            let n = num_or(me.get("nstates"), 2.).max(2.) as i32;
            if let Some(v) = setting {
                let vals = me.get("cfgvals").unwrap_or("");
                let at = vals.split(';').filter(|v| !v.is_empty()).position(|x| x == js::text(v));
                return at.map_or(if v != 0. { 1.min(n - 1) } else { 0 }, |i| i as i32);
            }
            return self.on(o, now).map_or(me.on % n, i32::from);
        }
        match setting {
            Some(v) => i32::from(v != 0.),
            None => self.on(o, now).map_or(i32::from(me.on != 0), i32::from),
        }
    }
    /// What a text says.
    pub fn value(&self, o: usize, now: &Now) -> String {
        let me = &self.objs[o];
        if let Some(alt) = me.alt.as_ref().filter(|a| !a.is_empty()) {
            return alt.clone();
        }
        let shows = me.low("display");
        let msg = if me.id == "songticker" || shows == "songname" { now.msg.as_str() } else { "" };
        let part = |i: usize| now.info().split(' ').nth(i).unwrap_or("").to_owned();
        let rate = || {
            let p = part(0);
            // (the first piece that isn't a number is left out)
            let from = p.find(|c: char| !c.is_ascii_digit()).unwrap_or(p.len());
            let to = p[from..].find(|c: char| c.is_ascii_digit()).map_or(p.len(), |i| from + i);
            p[..from].to_owned() + &p[to..]
        };
        let khz = || {
            let p = part(2);
            let from = p.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(p.len());
            let to = p[from..].find(|c: char| !c.is_ascii_alphabetic()).map_or(p.len(), |i| from + i);
            p[..from].to_owned() + &p[to..]
        };
        match shows.as_str() {
            "time" | "timeelapsed" => now.time(false, false),
            "timeremaining" => now.time(true, false),
            "songname" | "songtitle" if msg.is_empty() => now.song(me.unless("showlen")),
            "songname" | "songtitle" => msg.into(),
            "songinfo" => now.info(),
            "songbitrate" | "bitrate" => rate(),
            "songsamplerate" | "frequency" => khz(),
            "songlength" => now.time(false, true),
            "componentbucket" => self.live.bucket.map(|b| &self.objs[b]).filter(|_| !now.sample).map_or(String::new(), |b| {
                b.over2.and_then(|i| WINDOWS.get(b.first + i)).map_or(String::new(), |w| w.0.into())
            }),
            _ => {
                let t = me.text.as_deref().or(me.get("text")).or(me.get("default")).unwrap_or("");
                if super::low(t) == ":componentname" { "Soranix".into() } else { t.into() }
            }
        }
    }
    /// A line in the skin's own letters, how wide it is and how wide one letter is; `None` when it
    /// has some they can't write (Japanese, Russian...).
    pub fn spelled(&mut self, font: &str, text: &str) -> Option<(Cut, f64)> {
        let f = &self.fonts[font];
        if !f.bmp {
            return None;
        }
        let n = |k: &str| num(f.node.get(k));
        let (cw, ch, from) = (n("charwidth"), n("charheight"), f.from);
        let p = self.pics.get(&f.key).filter(|_| cw >= 1. && ch >= 1. && cw <= 200. && ch <= 200.)?;
        let key = format!("{font}\n{text}");
        if let Some(l) = self.lines.get(&key) {
            return l.clone();
        }
        let step = cw + n("hspacing");
        let line = spell(text).map(|at| {
            let wide = ((at.len() as f64 * step + cw).max(1.) as i32).min(30_000);
            let mut out = Pic::new(wide, ch as i32);
            for (i, (x, y)) in at.iter().enumerate() {
                let (sx, sy) = (from.0 + *x as f64 * cw, from.1 + *y as f64 * ch);
                out.put(p, sx as i32, sy as i32, cw as i32, ch as i32, (i as f64 * step) as i32, 0)
            }
            (out, (at.len() as f64 * step).max(0.))
        });
        let line = line.map(|(mut p, w)| {
            if let Some(g) = self.fonts[font].node.get("gammagroup") {
                self.gamma(g, &mut p)
            }
            (Rc::new(Sheet::new(p)), w)
        });
        if self.lines.len() > 300 {
            self.lines.clear()
        }
        self.lines.insert(key, line.clone());
        line
    }
    /// The colour of the skin's letters: for words they can't write.
    pub fn letter_ink(&mut self, font: &str) -> Rgb {
        let f = &self.fonts[font];
        if let Some(c) = f.ink {
            return c;
        }
        let Some(p) = self.pics.get(&f.key) else { return WHITE };
        let (mut at, mut n): (HashMap<Rgb, usize>, Vec<(Rgb, f64)>) = Default::default();
        for px in p.px.chunks_exact(4).filter(|p| p[3] > 128) {
            let c = [px[0], px[1], px[2]];
            let i = *at.entry(c).or_insert_with(|| {
                n.push((c, 0.));
                n.len() - 1
            });
            n[i].1 += 1. + c.iter().map(|v| *v as f64).sum::<f64>() / 100.
        }
        n.sort_by(|a, b| b.1.total_cmp(&a.1));
        let c = n.first().map_or(WHITE, |n| n.0);
        self.fonts[font].ink = Some(c);
        c
    }
    /// The words of a text in an ordinary font.
    fn ordinary(&self, o: usize, font: Option<&str>, c: &cairo::Context, text: &str) -> Words {
        let (me, f) = (&self.objs[o], font.map(|f| &self.fonts[f]));
        let size = num_or(me.get("fontsize"), 11.);
        let px = match f {
            Some(f) if f.bmp => round((num(f.node.get("charheight")) * 1.35).max(9.)),
            Some(_) => round(size * 0.8),
            None => round(size * 0.86),
        };
        let named = me.get("font").filter(|n| {
            let n = n.to_lowercase();
            f.is_none()
                && (2..=40).contains(&n.len())
                && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b' ' | b'-'))
        });
        let mut look = pango::FontDescription::new();
        let own = f.and_then(|f| f.family.as_deref()).or(named);
        look.set_family(&own.map_or("Arial,sans-serif".into(), |f| format!("{f},Arial,sans-serif")));
        look.set_absolute_size(px.clamp(6., 400.) * pango::SCALE as f64);
        if me.is("bold") {
            look.set_weight(pango::Weight::Bold)
        }
        if me.is("italic") {
            look.set_style(pango::Style::Italic)
        }
        Words::of(c, text, &look)
    }
    pub fn text_width(&mut self, o: usize, now: &Now) -> f64 {
        let text = self.value(o, now);
        let font = self.objs[o].get("font").and_then(|f| self.font(f)).map(String::from);
        if let Some(l) = font.as_deref().and_then(|f| self.spelled(f, &text)) {
            return l.1;
        }
        let Some(c) = scratch() else { return 0. };
        self.ordinary(o, font.as_deref(), &c, &text).width.ceil()
    }
    fn draw_text(&mut self, c: &cairo::Context, o: usize, w: f64, h: f64, now: &Now, alpha: f64) {
        let text = js::slice(&self.value(o, now), 0, super::most::TEXT);
        if text.is_empty() {
            return;
        }
        let me = &self.objs[o];
        let (shows, align) = (me.low("display"), me.low("align"));
        let time = shows.starts_with("time");
        let colon = if time { me.num("timecolonwidth") } else { 0. };
        let (dx, dy) = (me.num("offsetx"), me.num("offsety"));
        let rolls = me.is("ticker") || shows == "songname";
        let font = me.get("font").and_then(|f| self.font(f)).map(String::from);
        let line = font.as_deref().and_then(|f| self.spelled(f, &text));
        let mut put_at: Vec<(Cut, f64)> = vec![];
        let (mut words, wide);
        words = None;
        match (line, &font) {
            // (a narrower : between the digits)
            (Some(_), Some(f)) if colon != 0. => {
                let step = num(self.fonts[f].node.get("charwidth")) + num(self.fonts[f].node.get("hspacing"));
                let mut x = 0.;
                for ch in text.chars() {
                    let Some((l, _)) = self.spelled(f, &ch.to_string()) else { continue };
                    put_at.push((l, x + if ch == ':' { round((colon - step) / 2.) } else { 0. }));
                    x += if ch == ':' { colon } else { step }
                }
                wide = x
            }
            (Some((l, w)), _) => {
                put_at.push((l, 0.));
                wide = w
            }
            _ => {
                let t = self.ordinary(o, font.as_deref(), c, &text);
                wide = t.width.ceil();
                words = Some(t)
            }
        }
        let roll = wide > w && !time && rolls;
        let me = &mut self.objs[o];
        me.roll = if roll { wide + 24. } else { 0. };
        let mut x = dx + match align.as_str() {
            "right" => w - wide,
            "center" => (w - wide) / 2.,
            _ => 0.,
        };
        if wide > w && !time {
            x = 0.
        }
        if roll {
            x = -(me.off % me.roll)
        }
        let turns = [Some(0.), roll.then_some(me.roll)];
        let _ = c.save();
        c.rectangle(0., 0., w, h);
        c.clip();
        let color = match font.as_deref().filter(|f| self.fonts[*f].bmp) {
            Some(f) if words.is_some() => self.letter_ink(f),
            _ => self.shift(self.objs[o].get("gammagroup"), self.color(self.objs[o].get("color")).unwrap_or(WHITE)),
        };
        for turn in turns.into_iter().flatten() {
            let x = x + turn;
            if let Some((first, _)) = put_at.first() {
                let y = round((h - first.h as f64) / 2.) + dy;
                for (p, at) in &put_at {
                    whole(c, p, alpha, round(x + at), y)
                }
            } else if let Some(t) = &words {
                let (_, high) = t.layout.size();
                let base = t.layout.baseline() as f64 / pango::SCALE as f64;
                // (in the middle of its line)
                let y = h / 2. + 0.5 - high as f64 / pango::SCALE as f64 / 2. + base;
                let me = &self.objs[o];
                let write = |color: Rgb, x: f64, y: f64| {
                    let [r, g, b] = color.map(|v| v as f64 / 255.);
                    c.set_source_rgba(r, g, b, alpha);
                    t.show(c, x, y)
                };
                if me.is("shadowcolor") {
                    let shadow = self.color(me.get("shadowcolor")).unwrap_or(BLACK);
                    write(shadow, round(x) + num_or(me.get("shadowx"), 1.), y + num_or(me.get("shadowy"), 1.))
                }
                write(color, round(x), y + dy)
            }
        }
        let _ = c.restore();
    }
    fn stretch(&mut self, c: &cairo::Context, id: &str, w: f64, h: f64, tile: bool, a: f64) {
        let Some(b) = self.pic(id) else { return };
        if !tile {
            if let Some(b) = self.sized(id, &b, w as i32, h as i32) {
                whole(c, &b, a, 0., 0.)
            }
            return;
        }
        let Some(s) = b.surface() else { return };
        if w <= 0. || h <= 0. || b.w <= 0 || b.h <= 0 || c.set_source_surface(s, 0., 0.).is_err() {
            return;
        }
        c.source().set_filter(cairo::Filter::Nearest);
        c.source().set_extend(cairo::Extend::Repeat);
        c.rectangle(0., 0., w, h);
        if a >= 1. {
            let _ = c.fill();
        } else {
            let _ = c.save();
            c.clip();
            let _ = c.paint_with_alpha(a);
            let _ = c.restore();
        }
    }
    /// `top`: the window itself, which nothing cuts off.
    pub fn paint(&mut self, c: &cairo::Context, o: usize, e: &Look, top: bool, alpha: f64) {
        let me = &self.objs[o];
        if !me.vis || me.alpha < 2. {
            return;
        }
        if e.plain && (me.tag == "text" || me.tag == "layoutstatus" || (me.tag == "button" && me.low("action") == "close")) {
            return;
        }
        let a = alpha * me.alpha / 255.;
        let [x, y, w, h] = self.place(o);
        let _ = c.save();
        c.translate(x, y);
        let me = &self.objs[o];
        if me.tag == "group" || top {
            if !top && !me.free {
                c.rectangle(0., 0., w, h);
                c.clip()
            }
            let (own, kids) = (me.own, me.kids.clone());
            if let Some(id) = me.full("background").filter(|_| me.unless("drawbackground")).map(String::from) {
                if let Some(b) = self.pic(&id) {
                    self.stretch(c, &id, w, h, (b.w as f64) < w || (b.h as f64) < h, a)
                }
            }
            if own {
                self.own_frame(c, o, w, h, a)
            }
            for k in kids {
                self.paint(c, k, e, false, a)
            }
        } else {
            self.paint_one(c, o, w, h, e, a)
        }
        let _ = c.restore();
    }
    fn paint_one(&mut self, c: &cairo::Context, o: usize, w: f64, h: f64, e: &Look, a: f64) {
        let me = &self.objs[o];
        let (image, now) = (me.get("image").unwrap_or("").to_owned(), e.now);
        match me.tag.as_str() {
            // (sysregion -2: a piece that cuts the window's corners round)
            "layer" => {
                let (cuts, tile) = (me.num("sysregion") == -2., me.is("tile"));
                if cuts {
                    c.set_operator(cairo::Operator::DestOut)
                }
                self.stretch(c, &image, w, h, tile && !cuts, a)
            }
            "animatedlayer" => {
                let Some(b) = self.pic(&image) else { return };
                let n = self.frames(o);
                let me = &self.objs[o];
                let i = round(me.frame).min(n - 1.).max(0.);
                if across(me, &b, w, h) {
                    put(c, &b, a, i * w, 0., w, h.min(b.h as f64), 0., 0.)
                } else {
                    put(c, &b, a, 0., i * h, w.min(b.w as f64), h, 0., 0.)
                }
            }
            "button" | "togglebutton" | "nstatesbutton" => {
                let on = self.state(o, now);
                let me = &self.objs[o];
                let held = me.down && me.over;
                let many = me.tag == "nstatesbutton";
                let id = |k: &str, yes: bool| me.full(k).filter(|_| yes).map(String::from);
                let all = [id("downimage", held), id("activeimage", on != 0 && !many), id("hoverimage", me.hover), id("image", true)];
                let moved = if held && me.full("downimage").is_none() { 1. } else { 0. };
                let b = all.into_iter().flatten().find_map(|n| {
                    let own = if many { self.pic(&format!("{n}{on}")) } else { None };
                    own.or_else(|| self.pic(&n))
                });
                if let Some(b) = b {
                    whole(c, &b, a, moved, moved)
                }
            }
            "slider" => {
                let Some(t) = self.thumb(o).filter(|_| !e.plain) else { return };
                let (f, me) = (self.slid(o, now).clamp(0., 1.), &self.objs[o]);
                if me.low("action") == "seek" && !now.has() {
                    return;
                }
                let (tw, th) = (t.w as f64, t.h as f64);
                if me.low("orientation").starts_with('v') {
                    whole(c, &t, a, round((w - tw) / 2.), round((1. - f) * (h - th)))
                } else {
                    whole(c, &t, a, round(f * (w - tw)), round((h - th) / 2.))
                }
            }
            "text" => self.draw_text(c, o, w, h, now, a),
            "songticker" => {
                let me = &mut self.objs[o];
                if me.full("display").is_none() {
                    me.a.insert("display".into(), "songname".into());
                }
                me.a.insert("ticker".into(), "1".into());
                self.draw_text(c, o, w, h, now, a)
            }
            "vis" => self.draw_vis(c, o, w, h, e, a),
            "eqvis" => self.curve(c, o, w, h, now, a),
            "status" => {
                let k = match now.state {
                    State::Playing => "playbitmap",
                    State::Paused => "pausebitmap",
                    State::Stopped => "stopbitmap",
                };
                if let Some(b) = self.image(o, k) {
                    whole(c, &b, a, 0., 0.)
                }
            }
            "rect" => {
                let color = self.shift(me.get("gammagroup"), self.color(me.get("color")).unwrap_or(BLACK));
                if me.unless("filled") {
                    fill(c, color, a, 0., 0., w, h)
                } else {
                    let [r, g, b] = color.map(|v| v as f64 / 255.);
                    c.set_source_rgba(r, g, b, a);
                    c.set_line_width(1.);
                    c.rectangle(0.5, 0.5, w - 1., h - 1.);
                    let _ = c.stroke();
                }
            }
            "grid" | "progressgrid" => self.grid(c, o, w, h, now, a),
            "albumart" => match &now.cover {
                Some(p) => {
                    let (pw, ph) = (p.width() as f64, p.height() as f64);
                    let k = (w / pw).min(h / ph);
                    c.translate((w - pw * k) / 2., (h - ph * k) / 2.);
                    c.scale(k, k);
                    c.set_source_pixbuf(p, 0., 0.);
                    c.source().set_filter(cairo::Filter::Good);
                    let _ = c.paint_with_alpha(a);
                }
                None => {
                    let id = me.get("notfoundimage").unwrap_or("").to_owned();
                    self.stretch(c, &id, w, h, false, a)
                }
            },
            "componentbucket" => self.draw_bucket(c, o, w, h, now, a),
            _ => {}
        }
    }
    /// Nine pieces that make a box of any size.
    fn grid(&mut self, c: &cairo::Context, o: usize, w: f64, h: f64, now: &Now, a: f64) {
        let mut full = w;
        if self.objs[o].tag != "grid" {
            if !now.has() {
                return;
            }
            full = round(w * now.along().clamp(0., 1.))
        }
        let names = ["left", "topleft", "bottomleft", "right", "topright", "bottomright", "top", "bottom", "middle"];
        let p = names.map(|k| self.image(o, k));
        let first = |of: [usize; 3]| of.into_iter().find_map(|i| p[i].clone());
        let wide = |of| first(of).map_or(0., |b: Cut| b.w as f64);
        let high = |of| first(of).map_or(0., |b: Cut| b.h as f64);
        let (l, r) = (wide([0, 1, 2]), wide([3, 4, 5]));
        let (t, b) = (high([6, 1, 1]), high([7, 2, 2]));
        for (k, x, y, q, z) in [
            ("middle", l, t, full - l - r, h - t - b),
            ("top", l, 0., full - l - r, t),
            ("bottom", l, h - b, full - l - r, b),
            ("left", 0., t, l, h - t - b),
            ("right", full - r, t, r, h - t - b),
            ("topleft", 0., 0., l, t),
            ("topright", full - r, 0., r, t),
            ("bottomleft", 0., h - b, l, b),
            ("bottomright", full - r, h - b, r, b),
        ] {
            let Some(id) = self.objs[o].full(k).map(String::from).filter(|_| q > 0. && z > 0.) else {
                continue;
            };
            let _ = c.save();
            c.translate(x, y);
            self.stretch(c, &id, q, z, true, a);
            let _ = c.restore();
        }
    }
    /// The equalizer's curve, from the top's colour over the middle's to the bottom's.
    fn curve(&mut self, c: &cairo::Context, o: usize, w: f64, h: f64, now: &Now, a: f64) {
        let me = &self.objs[o];
        let color = |k: &str, or: Rgb| self.color(me.get(k)).unwrap_or(or);
        let [top, middle, bottom] = ["colortop", "colormiddle", "colorbottom"].map(|k| color(k, [200; 3]).map(f64::from));
        fill(c, color("colorpreamp", [128; 3]), a, 0., round((1. - now.band(0)) * (h - 1.)), w, 1.);
        let y: Vec<f64> = (1..=10).map(|i| (1. - now.band(i)) * (h - 1.)).collect();
        let mut was: Option<f64> = None;
        for x in 0..w as i32 {
            let p = x as f64 / (w - 1.).max(1.) * 9.;
            let i = (p.floor() as usize).min(8);
            let t = p - i as f64;
            let at = round(y[i] + (y[i + 1] - y[i]) * t * t * (3. - 2. * t));
            let near = was.map_or(at, |was| was + if at > was { 1. } else if at < was { -1. } else { 0. });
            let (from, to) = (at.min(near), at.max(near));
            let mut q = from;
            while q <= to {
                let f = q / (h - 1.).max(1.);
                let (one, other, f) = if f < 0.5 { (top, middle, f * 2.) } else { (middle, bottom, (f - 0.5) * 2.) };
                let c3: Rgb = std::array::from_fn(|k| round(one[k] + (other[k] - one[k]) * f).clamp(0., 255.) as u8);
                fill(c, c3, a, x as f64, q, 1., 1.);
                q += 1.
            }
            was = Some(at)
        }
    }
    /// A row of small pictures, one for each of Soranix's windows.
    fn draw_bucket(&mut self, c: &cairo::Context, o: usize, w: f64, h: f64, now: &Now, a: f64) {
        let f = self.fonts.iter().find(|f| f.1.bmp && !f.1.key.is_empty()).map(|f| f.0.clone());
        let color = f.map_or(WHITE, |f| self.letter_ink(&f));
        let n = (w / STEP).floor().max(1.) as usize;
        let pad = round((w - n as f64 * STEP) / 2.);
        let me = &mut self.objs[o];
        me.show = n;
        me.first = me.first.min(WINDOWS.len().saturating_sub(n));
        for (i, (_, _, bits)) in WINDOWS.iter().skip(me.first).take(n).enumerate() {
            let (x, y) = (pad + i as f64 * STEP + 5., round((h - 24.) / 2.));
            let (lit, on) = (me.over2 == Some(i), now.shown[me.first + i]);
            if lit || on {
                fill(c, color, a * if lit { 0.3 } else { 0.15 }, x - 4., y - 4., 32., 32.)
            }
            let a = a * if lit || on { 1. } else { 0.75 };
            for (d, color) in [(1., BLACK), (0., color)] {
                let [r, g, b] = color.map(|v| v as f64 / 255.);
                c.set_source_rgba(r, g, b, a);
                for r in 0..12 {
                    let row = u32::from_str_radix(&bits[r * 3..r * 3 + 3], 16).unwrap_or(0);
                    for q in (0..12).filter(|q| row >> (11 - q) & 1 == 1) {
                        c.rectangle(x + q as f64 * 2. + d, y + r as f64 * 2. + d, 2., 2.)
                    }
                }
                let _ = c.fill();
            }
        }
    }
    fn draw_vis(&mut self, c: &cairo::Context, o: usize, w: f64, h: f64, e: &Look, a: f64) {
        if e.now.sample {
            if e.plain {
                return;
            }
            let (colors, high) = (self.vis_colors(o), h.min(16.));
            let mut i = 0.;
            while i * 4. < w {
                let n = round(high * (0.35 + 0.5 * (i * 1.7 + 1f64).sin().abs() * (1. - i / 40.)));
                for y in 0..n.max(0.) as i32 {
                    let row = ((high - 1. - y as f64) * 16. / high).floor() as usize;
                    fill(c, colors[(2 + row).min(23)], a, i * 4., h - 1. - y as f64, 3., 1.)
                }
                i += 1.
            }
            return;
        }
        let Some(vis) = e.vis.filter(|_| e.now.vis_mode != 2) else { return };
        // (the player's own small visualizer, in this skin's colours)
        let k = (w / 72.).min(h / 16.).floor().max(1.);
        let _ = c.save();
        c.rectangle(0., h - 16. * k, w, 16. * k);
        c.clip();
        c.translate(0., h - 16. * k);
        c.scale(if w > 76. * k { w / 76. } else { k }, k);
        if a < 1. {
            c.push_group();
            vis(c);
            let _ = c.pop_group_to_source();
            let _ = c.paint_with_alpha(a);
        } else {
            vis(c)
        }
        let _ = c.restore();
    }
    /// The visualizer's 24 colours, as in viscolor.txt: the skin has 16 bands from the bottom up,
    /// the peaks and the oscilloscope's five.
    pub fn vis_colors(&mut self, o: usize) -> Rc<[Rgb; 24]> {
        if let Some(c) = &self.objs[o].vis_colors {
            return c.clone();
        }
        let me = &self.objs[o];
        let color = |k: &str, or: Rgb| self.shift(me.get("gammagroup"), self.color(me.get(k)).unwrap_or(or));
        let all = me.full("colorallbands").map(|_| color("colorallbands", WHITE));
        let first = color("colorband1", all.unwrap_or(WHITE));
        let mut out = [BLACK; 24];
        for i in 0..16 {
            out[2 + i] = color(&format!("colorband{}", 16 - i), all.unwrap_or(first))
        }
        for i in 0..5 {
            out[18 + i] = color(&format!("colorosc{}", i + 1), first)
        }
        out[23] = color("colorbandpeak", first);
        let out = Rc::new(out);
        self.objs[o].vis_colors = Some(out.clone());
        out
    }
    fn own_frame(&mut self, c: &cairo::Context, o: usize, w: f64, h: f64, a: f64) {
        let put = |v: Rgb, x: f64, y: f64, w: f64, h: f64| {
            if w > 0. && h > 0. {
                fill(c, self.shift(Some("Backgrounds"), v), a, x, y, w, h)
            }
        };
        let (lit, mid, low) = ([158, 160, 184], [104, 106, 130], [44, 45, 60]);
        put([18, 18, 26], 0., 0., w, h);
        put(lit, 1., 1., w - 2., h - 2.);
        put(low, 2., 2., w - 3., h - 3.);
        put(mid, 2., 2., w - 4., h - 4.);
        put(low, 5., 15., w - 10., h - 20.);
        put(lit, 6., 16., w - 11., h - 21.);
        put(mid, 6., 16., w - 12., h - 22.);
        let t = self.get(o, "window.titlebar.title").map(|t| &self.objs[t]);
        let name = t.and_then(|t| t.text.as_deref().or(t.get("default"))).unwrap_or("Soranix");
        let (n, tw) = letters(name, WHITE, true);
        let (tw, x) = (tw as f64, round((w - tw as f64) / 2.));
        for (from, to) in [(34., x - 6.), (x + tw + 6., w - 48.)] {
            if to > from {
                for y in [5., 9.] {
                    put([255, 232, 160], from, y, to - from, 1.);
                    put([160, 122, 52], from, y + 1., to - from, 1.)
                }
            }
        }
        whole(c, &Sheet::new(n), a, x, 6.)
    }
    /// A window as a picture of its own, `k` times as big.
    pub fn picture(&mut self, l: &super::model::Layout, e: &Look, k: f64) -> Pic {
        let (w, h) = ((l.w * k).ceil() as i32, (l.h * k).ceil() as i32);
        on_surface(w, h, |c| {
            c.scale(k, k);
            self.paint(c, l.o, e, true, 1.)
        })
    }
}
/// Somewhere to measure words.
pub fn scratch() -> Option<cairo::Context> {
    let s = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).ok()?;
    cairo::Context::new(&s).ok()
}
/// Something drawn, as plain pixels.
pub fn on_surface(w: i32, h: i32, draw: impl FnOnce(&cairo::Context)) -> Pic {
    let mut out = Pic::new(w, h);
    let Ok(mut s) = cairo::ImageSurface::create(cairo::Format::ARgb32, out.w.max(1), out.h.max(1)) else {
        return out;
    };
    if let Ok(c) = cairo::Context::new(&s) {
        draw(&c)
    }
    s.flush();
    let stride = s.stride() as usize;
    let Ok(data) = s.data() else { return out };
    if out.px.is_empty() {
        return out;
    }
    for (row, from) in out.px.chunks_exact_mut(w as usize * 4).zip(data.chunks_exact(stride)) {
        for (to, p) in row.chunks_exact_mut(4).zip(from.chunks_exact(4)) {
            let v = u32::from_ne_bytes([p[0], p[1], p[2], p[3]]);
            let a = v >> 24;
            if a == 0 {
                continue;
            }
            let own = |v: u32| if a == 255 { v as u8 } else { ((v * 255 + a / 2) / a).min(255) as u8 };
            to.copy_from_slice(&[own(v >> 16 & 255), own(v >> 8 & 255), own(v & 255), a as u8])
        }
    }
    out
}
/// What the skins' buttons open: Winamp's windows and Soranix's.
pub fn window_of(o: &Obj) -> Option<&'static str> {
    let p = o.get("param").unwrap_or("").to_lowercase();
    let p = p.strip_prefix("guid:").unwrap_or(&p).replace(['{', '}'], "");
    Some(match p.as_str() {
        "ml" | "6b0edf80-c9a5-11d3-9f26-00c04f39ffc6" | "browser" => "lib",
        "pl" | "45f3f7c1-a6f3-4ee6-a15e-125e92fc3f8d" => "pl",
        "avs" | "vis" | "0000000a-000c-0010-ff7b-01014263450c" => "md",
        "eq" | "equalizer" => "eqz",
        "thinger" => "wx",
        "video" | "f0816d7b-fffc-4343-80f2-e8199aa15cc3" => "lyr",
        _ => return None,
    })
}
