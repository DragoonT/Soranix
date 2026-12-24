//! A window of the skin, drawn, and what lies under a place in it.
use super::{view::Shape, *};
use crate::desktop::skin::{
    colors,
    picture::round,
    wal::{
        draw::{on_surface, whole},
        live::shape_of,
    },
    Words,
};
use gtk::pango;

/// Soranix's own visualizer, drawn as big as it is asked for.
pub type Look<'a> = Option<&'a dyn Fn(&cairo::Context, f64, f64)>;
/// How high letters stand over their line, of the whole letter size, as a browser counts it.
const TOP: f64 = 0.776;
const MIDDLE: f64 = 0.276;

fn ink(c: &cairo::Context, color: Rgb, a: f64) {
    let [r, g, b] = color.map(|v| v as f64 / 255.);
    c.set_source_rgba(r, g, b, a)
}
fn fill(c: &cairo::Context, color: Rgb, a: f64, [x, y, w, h]: [f64; 4]) {
    ink(c, color, a);
    c.rectangle(x, y, w, h);
    let _ = c.fill();
}
fn within(c: &cairo::Context, x: f64, y: f64, w: f64, h: f64) {
    c.rectangle(x, y, w.max(0.), h.max(0.));
    c.clip()
}
/// Only what is inside the shape of this picture stays.
fn keep_inside(c: &cairo::Context, m: &Sheet, x: f64, y: f64) {
    let Some(s) = m.surface() else { return };
    c.set_operator(cairo::Operator::DestIn);
    if c.set_source_surface(s, x, y).is_ok() {
        c.source().set_filter(cairo::Filter::Nearest);
        let _ = c.paint();
    }
    c.set_operator(cairo::Operator::Over)
}
fn tile(c: &cairo::Context, b: &Sheet, a: f64, w: f64, h: f64, tiled: bool) {
    if !tiled {
        return whole(c, b, a, 0., 0.);
    }
    let Some(s) = b.surface() else { return };
    let (bw, bh) = (b.w as f64, b.h as f64);
    let _ = c.save();
    within(c, 0., 0., w, h);
    // (a thin picture is stretched)
    let (sx, sy) = match () {
        _ if bw < 3. && bh >= h => (w / bw, 1.),
        _ if bh < 3. && bw >= w => (1., h / bh),
        _ => (1., 1.),
    };
    if sx > 0. && sy > 0. {
        c.scale(sx, sy);
        if c.set_source_surface(s, 0., 0.).is_ok() {
            c.source().set_filter(cairo::Filter::Nearest);
            c.source().set_extend(cairo::Extend::Repeat);
            let _ = c.paint_with_alpha(a);
        }
    }
    let _ = c.restore();
}
/// A button of a group: which places of its picture belong to it, by their colour in the map.
struct Slide {
    pad: f64,
    thumb: Ready,
    up: bool,
    long: f64,
    run: f64,
    at: f64,
}
impl Wmz {
    // ---- words

    pub(super) fn font_size(&mut self, o: usize) -> f64 {
        let n = num_or(&self.val(o, "fontsize"), 10.);
        (if n == 0. { 10. } else { n } * 4. / 3.).clamp(5., 120.)
    }
    fn face(&mut self, o: usize) -> pango::FontDescription {
        let style = self.low(o, "fontstyle");
        let mut name = self.val(o, "fontface");
        if name.none() {
            name = self.val(o, "fonttype")
        }
        let name = if name.none() { "Arial".into() } else { text(&name) };
        let name: String = name.chars().filter(|c| !"\"\\;{},".contains(*c)).take(60).collect();
        let mut f = pango::FontDescription::new();
        f.set_family(&format!("{name},Arial,sans-serif"));
        f.set_absolute_size(self.font_size(o) * pango::SCALE as f64);
        if style.contains("italic") {
            f.set_style(pango::Style::Italic)
        }
        if style.contains("bold") || self.low(o, "fontweight").contains("bold") {
            f.set_weight(pango::Weight::Bold)
        }
        f
    }
    pub(super) fn words(&mut self, o: usize) -> String {
        let does = self.things[o].does;
        if does.is_empty() || self.has(o, "value") {
            return text(&self.val(o, "value"));
        }
        match does {
            "position" => clock(self.now.at),
            "status" => match self.now.state {
                State::Playing => "Playing",
                State::Paused => "Paused",
                State::Stopped => "Stopped",
            }
            .into(),
            _ => self.now.song.as_ref().map_or(String::new(), |s| s.name.clone()),
        }
    }
    pub(super) fn text_width(&mut self, o: usize) -> f64 {
        let (words, f) = (self.words(o), self.face(o));
        let Some(c) = self.ruler.as_ref().filter(|_| !words.is_empty()) else { return 0. };
        Words::of(c, &js::slice(&words, 0, 2000), &f).width
    }
    fn text_draw(&mut self, c: &cairo::Context, o: usize, a: f64, w: f64, h: f64) {
        if self.plain {
            return;
        }
        let (words, size, f) = (self.words(o), self.font_size(o), self.face(o));
        let (hover, on) = (self.things[o].hover, self.can_press(o));
        let mut pick = |k: &str, when: bool| if when { self.color(o, k) } else { Color::No };
        let or = |a: Color, b: Color| if a == Color::No { b } else { a };
        let back = or(pick("hoverbackgroundcolor", hover), pick("backgroundcolor", true));
        let front = or(or(pick("disabledforegroundcolor", !on), pick("hoverforegroundcolor", hover)), pick("foregroundcolor", true));
        if let Some(b) = back.rgb() {
            fill(c, b, a, [0., 0., w, h])
        }
        if words.is_empty() {
            return;
        }
        let _ = c.save();
        within(c, 0., 0., w, h);
        let (y, how) = (size * 0.08, self.low(o, "justification"));
        let left = |wide: f64| match how.as_str() {
            "center" => (w - wide) / 2.,
            "right" => w - wide,
            _ => 0.,
        };
        ink(c, front.rgb().unwrap_or(BLACK), a);
        let all = Words::of(c, &words, &f);
        let base = y + size * TOP;
        if self.on(o, "wordwrap") {
            let (mut line, mut y) = (String::new(), base);
            let mut put = |s: &str| {
                let l = Words::of(c, s, &f);
                l.show(c, left(l.width), y);
                y += size * 1.2;
                y - base > h
            };
            let mut full = false;
            for s in js::slice(&words, 0, 3000).split_whitespace() {
                let more = if line.is_empty() { s.to_owned() } else { format!("{line} {s}") };
                if !line.is_empty() && Words::of(c, &more, &f).width > w {
                    full = put(&line);
                    line = s.into();
                    if full {
                        break;
                    }
                } else {
                    line = more
                }
            }
            if !line.is_empty() && !full {
                put(&line);
            }
        } else if all.width > w && self.on(o, "scrolling") {
            let run = all.width + 30.;
            self.things[o].roll = run;
            let x = -(self.things[o].off % run);
            all.show(c, x, base);
            all.show(c, x + run, base)
        } else {
            self.things[o].roll = 0.;
            all.show(c, if all.width > w { 0. } else { left(all.width) }, base)
        }
        if self.low(o, "fontstyle").contains("underline") {
            c.rectangle(0., y + size * 1.02, w.min(all.width), 1.);
            let _ = c.fill();
        }
        let _ = c.restore();
    }

    // ---- the playlist

    pub(super) fn row_height(&mut self, o: usize) -> f64 {
        round(self.font_size(o) * 1.4)
    }
    /// A list that names no text colour: black or white, whichever can be read on what lies behind.
    fn readable(&mut self, o: usize) -> Rgb {
        let ((x, y), [_, _, w, h]) = (self.at(o), self.place(o));
        let mut at = Some(o);
        while let Some(p) = at {
            at = self.things[p].p;
            let (b, back) = (self.pic_of(p, ""), self.color(p, "backgroundcolor"));
            if let Some(b) = b.filter(|b| b.film.is_none()) {
                let ((l, t), tiled) = (self.at(p), self.on(p, "backgroundtiled"));
                let (mut sum, mut n) = (0., 0.);
                for i in 0..25 {
                    let mut u = (x - l + w * ((i % 5) as f64 + 0.5) / 5.).floor() as i32;
                    let mut v = (y - t + h * ((i / 5) as f64 + 0.5) / 5.).floor() as i32;
                    if tiled {
                        (u, v) = (u % b.w.max(1), v % b.h.max(1))
                    }
                    if b.solid(u, v) > 127 {
                        let [r, g, b] = b.at(u, v).map(f64::from);
                        sum += (r * 3. + g * 6. + b) / 10.;
                        n += 1.
                    }
                }
                if n > 8. {
                    return if sum / n > 110. { BLACK } else { WHITE };
                }
            }
            if let Some(back) = back.rgb() {
                return if colors::light(back, 110.) { BLACK } else { WHITE };
            }
        }
        WHITE
    }
    fn list_draw(&mut self, c: &cairo::Context, o: usize, a: f64, w: f64, h: f64) {
        if self.plain {
            return;
        }
        let back = self.color(o, "backgroundcolor").rgb();
        let col = match self.color(o, "foregroundcolor") {
            Color::No => self.readable(o),
            c => c.rgb().unwrap_or(BLACK),
        };
        let (pic, tiled) = (self.pic_of(o, ""), self.on(o, "backgroundtiled"));
        let playing = self.color(o, "itemplayingcolor").rgb().unwrap_or(col);
        let playing_back = self.color(o, "itemplayingbackgroundcolor").rgb();
        let pick_back = self.color(o, "itemselectedbackgroundcolor");
        let pick_col = self.color(o, "itemselectedcolor").rgb().filter(|_| pick_back != Color::No);
        if let Some(b) = back {
            fill(c, b, a, [0., 0., w, h])
        }
        if let Some(b) = pic {
            tile(c, &b, a, w, h, tiled)
        }
        let (rows, high, f) = (self.now.rows.clone(), self.row_height(o), self.face(o));
        let room = (h / high).floor().max(1.) as usize;
        let last = rows.len().saturating_sub(room);
        let (now, song) = (self.now.row, self.now.song.as_ref().map(|s| s.name.clone()));
        let me = &mut self.things[o];
        me.first = me.first.min(last);
        if me.follow != song {
            me.follow = song;
            if let Some(i) = now.filter(|i| *i < me.first || *i >= me.first + room) {
                me.first = i.saturating_sub(room / 2).min(last)
            }
        }
        let first = me.first;
        let bar = if rows.len() > room { round(w / 10.).min(9.) } else { 0. };
        let handle = (h * room as f64 / rows.len().max(1) as f64).max(14.);
        me.bar = (bar > 0.).then_some((handle, last as f64));
        let all = w;
        let w = w - bar;
        let _ = c.save();
        within(c, 0., 0., all, h);
        let middle = high / 2. + self.font_size(o) * MIDDLE;
        if rows.is_empty() && self.live && h >= high {
            ink(c, col, a * 0.7);
            Words::of(c, self.now.empty, &f).show(c, 4., middle)
        }
        for (i, r) in rows.iter().enumerate().skip(first).take(room + 1) {
            let y = (i - first) as f64 * high;
            let picked = self.live && self.now.picked.contains(&i);
            let time = Words::of(c, &if r.len > 0. { clock(r.len) } else { String::new() }, &f);
            if let Some(b) = playing_back.filter(|_| r.on) {
                fill(c, b, a, [0., y, w, high])
            }
            if picked {
                match pick_back.rgb() {
                    Some(b) => fill(c, b, a, [0., y, w, high]),
                    None => fill(c, col, a * 0.22, [0., y, w, high]),
                }
            }
            ink(c, if r.on { playing } else { pick_col.filter(|_| picked).unwrap_or(col) }, a);
            time.show(c, w - time.width - 6., y + middle);
            let words = match () {
                _ if r.artist.is_empty() => r.name.clone(),
                _ if w < 260. => format!("{} - {}", r.name, r.artist),
                _ => format!("{} - {}", r.artist, r.name),
            };
            let _ = c.save();
            within(c, 0., y, w - time.width - 12., high);
            Words::of(c, &format!("{}. {words}", i + 1), &f).show(c, 4., y + middle);
            let _ = c.restore();
        }
        if bar > 0. {
            fill(c, col, a * 0.14, [w, 0., bar, h]);
            fill(c, col, a * 0.6, [w + 1., (h - handle) * first as f64 / last.max(1) as f64, bar - 2., handle])
        }
        let _ = c.restore();
    }

    // ---- buttons and sliders

    fn region(&mut self, o: usize) -> Ready {
        let p = self.things[o].p?;
        let (color, map) = (self.color(o, "mappingcolor").rgb()?, self.val(p, "mappingimage"));
        let m = self.pic(&map, Color::No, Color::No)?;
        let id = format!("map\x01{}\x01{color:?}", text(&map));
        if let Some(c) = self.cuts.get(&id) {
            return c.clone();
        }
        let mut out = Pic::new(m.w, m.h);
        let mut n = 0;
        // (exact first, then nearly)
        for by in [0, 10] {
            for (to, p) in out.px.chunks_exact_mut(4).zip(m.px.chunks_exact(4)) {
                if p[3] > 0 && near(p, color, by) {
                    to[3] = 255;
                    n += 1
                }
            }
            if n > 0 {
                break;
            }
        }
        self.keep(id, (n > 0).then(|| Cut::new(out, None)))
    }
    fn cut_out(&mut self, b: &Rc<Cut>, r: &Rc<Cut>, id: &str) -> Ready {
        let id = format!("cut\x01{id}");
        if let Some(c) = self.cuts.get(&id) {
            return c.clone();
        }
        let c = Cut::new(inside(b, r), b.film);
        self.keep(id, Some(c))
    }
    fn faces(&mut self, o: usize) -> &'static [&'static str] {
        let on = self.on(o, "down");
        let press = self.can_press(o);
        let me = &self.things[o];
        match () {
            _ if !press => &["disabledimage"],
            _ if me.down && me.over => &["downimage", "hoverdownimage"],
            _ if on && me.hover => &["hoverdownimage", "downimage"],
            _ if on => &["downimage"],
            _ if me.hover => &["hoverimage"],
            _ => &[],
        }
    }
    pub(super) fn auto(&mut self, o: usize) -> f64 {
        match self.things[o].does {
            "volume" => self.now.vol,
            "seek" => self.now.at,
            "balance" => self.now.pan,
            "progress" => 100.,
            _ => self.n(o, "min"),
        }
    }
    pub(super) fn ends(&mut self, o: usize) -> (f64, f64) {
        let (a, b, does) = (self.val(o, "min"), self.val(o, "max"), self.things[o].does);
        let len = self.now.song.as_ref().map_or(0., |s| s.len);
        let low = if does == "balance" { -100. } else { 0. };
        let high = match does {
            "seek" if len > 0. => len,
            "seek" => 1.,
            _ => 100.,
        };
        (if a.none() { low } else { num(&a) }, if b.none() { high } else { num(&b) })
    }
    pub(super) fn part(&mut self, o: usize) -> f64 {
        let (a, b) = self.ends(o);
        let v = if self.things[o].hold || self.has(o, "value") { self.n(o, "value") } else { self.auto(o) };
        if a == b { 0. } else { ((v - a) / (b - a)).clamp(0., 1.) }
    }
    fn slide(&mut self, o: usize, w: f64, h: f64) -> Slide {
        let (pad, thumb) = (self.n(o, "bordersize"), self.pic_of(o, "thumbimage"));
        let up = self.low(o, "direction").starts_with('v');
        let long = thumb.as_ref().map_or(0., |t| if up { t.h } else { t.w } as f64);
        let run = ((if up { h } else { w }) - pad * 2. - long).max(0.);
        let f = self.part(o);
        Slide { pad, thumb, up, long, run, at: pad + run * if up { 1. - f } else { f } }
    }
    /// Where the mouse is on a slider, 0 to 1.
    pub(super) fn slide_at(&mut self, o: usize, x: f64, y: f64) -> f64 {
        let [_, _, w, h] = self.place(o);
        let s = self.slide(o, w, h);
        let at = if s.up { y } else { x } - s.pad - s.long / 2.;
        let f = if s.run > 0. { (at / s.run).clamp(0., 1.) } else { 0. };
        if s.up { 1. - f } else { f }
    }
    fn slider_draw(&mut self, c: &cairo::Context, o: usize, a: f64, w: f64, h: f64) {
        let s = self.slide(o, w, h);
        let off = !self.can_press(o);
        let (hover, down) = (self.things[o].hover, self.things[o].down);
        let mut one = |k: &str, when: bool| if when { self.pic_of(o, k) } else { None };
        let back = one("disabledimage", off).or_else(|| one("backgroundimage", true));
        let front = one("foregroundhoverimage", hover).or_else(|| one("foregroundimage", true));
        let thumb = one("thumbdisabledimage", off).or_else(|| one("thumbdownimage", down)).or_else(|| one("thumbhoverimage", hover));
        let thumb = thumb.or(s.thumb.clone());
        let tiled = self.on(o, "tiled");
        if let Some(b) = self.color(o, "backgroundcolor").rgb() {
            fill(c, b, a, [0., 0., w, h])
        }
        if let Some(b) = back {
            tile(c, &b, a, w, h, tiled)
        }
        let color = self.color(o, "foregroundcolor");
        if front.is_some() || (color != Color::No && s.thumb.is_none()) {
            let part = if self.on(o, "useforegroundprogress") {
                (self.n(o, "foregroundprogress") / 100.).clamp(0., 1.) * if s.up { h } else { w }
            } else if s.up {
                h - s.at - s.long / 2.
            } else {
                s.at + s.long / 2.
            };
            let _ = c.save();
            if s.up { within(c, 0., h - part, w, part) } else { within(c, 0., 0., part, h) }
            match front {
                Some(b) => tile(c, &b, a, w, h, tiled),
                None => fill(c, color.rgb().unwrap_or([128; 3]), a, [0., 0., w, h]),
            }
            let _ = c.restore();
        }
        if let Some(t) = thumb {
            let (tw, th) = (t.w as f64, t.h as f64);
            let (x, y) = if s.up { ((w - tw) / 2., s.at) } else { (s.at, (h - th) / 2.) };
            whole(c, &t, a, round(x), round(y))
        }
    }
    /// A slider of pictures: one for each place of its handle.
    fn film_draw(&mut self, c: &cairo::Context, o: usize, a: f64) {
        let f = self.val(o, "positionimage");
        let Some(p) = self.pic(&f, Color::No, Color::No) else { return };
        let off = !self.can_press(o);
        let (hover, down) = (self.things[o].hover, self.things[o].down);
        let mut one = |k: &str, when: bool| if when { self.pic_of(o, k) } else { None };
        let b = one("downimage", down).or_else(|| one("hoverimage", hover)).or_else(|| one("disabledimage", off)).or_else(|| one("", true));
        let Some(b) = b else { return };
        let across = b.w >= p.w * 2 || b.h <= p.h;
        let n = if across { b.w as f64 / p.w.max(1) as f64 } else { b.h as f64 / p.h.max(1) as f64 };
        let i = round(self.part(o) * (round(n).max(1.) - 1.));
        let (w, h) = (p.w as f64, p.h as f64);
        let (x, y) = if across { (i * w, 0.) } else { (0., i * h) };
        crate::desktop::skin::wal::draw::put(c, &b, a, x, y, w, h, 0., 0.)
    }
    /// How far along a slider of pictures is at a place: its map says that in greys.
    pub(super) fn film_at(&mut self, o: usize, x: f64, y: f64) -> Option<f64> {
        let f = self.val(o, "positionimage");
        let p = self.pic(&f, Color::No, Color::No)?;
        let (x, y) = (x.floor() as i32, y.floor() as i32);
        let [r, g, b] = p.get(x, y).filter(|_| p.solid(x, y) > 0)?.map(i32::from);
        ((r - g).abs() < 6 && (r - b).abs() < 6).then_some(r as f64 / 255.)
    }

    // ---- the visual

    /// Its pictures are seen where Media Player had its film or its visualization.
    fn screen_draw(&mut self, c: &cairo::Context, o: usize, w: f64, h: f64, look: Look) {
        let back = self.color(o, "backgroundcolor").rgb().unwrap_or(BLACK);
        let _ = c.save();
        within(c, 0., 0., w, h);
        fill(c, back, 1., [0., 0., w, h]);
        if !self.outline {
            match look.filter(|_| self.live) {
                Some(look) => look(c, w, h),
                None if self.live => {}
                None => {
                    // (a still one for the skin browser)
                    let one = w / 19.;
                    for i in 0..19 {
                        let v = (4. + 9. * (i as f64 * 1.7 + 1.).sin().abs()) / 16. * h * 0.8;
                        fill(c, [0x5a, 0xd1, 0xff], 1., [i as f64 * one + 1., h - v, (one - 2.).max(1.), v])
                    }
                }
            }
        }
        let _ = c.restore();
    }
    /// A film or the bars behind a picture with a hole in it: only the hole shows it, not what is
    /// see-through around the picture.
    fn hole(&mut self, o: usize) -> Option<(Rc<Cut>, f64, f64)> {
        let p = self.things[o].p.filter(|_| !self.over(o))?;
        if let Some(own) = self.pic_of(p, "") {
            return Some((own, 0., 0.)).filter(|b| self.n(o, "zindex") < 0. && b.0.hole().is_some());
        }
        // (the picture can also be a panel next to it, that lies over it)
        let (all, [x, y, w, h]) = (self.order(p), self.place(o));
        let after = all.iter().position(|k| *k == o)? + 1;
        for k in all[after..].iter().copied() {
            if self.things[k].tag != "subview" || !self.shown(k) || self.on(k, "backgroundtiled") {
                continue;
            }
            let Some(b) = self.pic_of(k, "") else { continue };
            let [l, t, ..] = self.place(k);
            let around = l <= x + 1. && t <= y + 1. && l + b.w as f64 >= x + w - 1. && t + b.h as f64 >= y + h - 1.;
            if around && b.hole().is_some() {
                return Some((b, l, t));
            }
        }
        None
    }
    fn visual_draw(&mut self, c: &cairo::Context, o: usize, a: f64, [x, y, w, h]: [f64; 4], look: Look) {
        if w < 1. || h < 1. || self.twice(o) {
            return;
        }
        let hole = self.hole(o);
        // (what the skin itself cuts it to, as a round window)
        let file = self.val(o, "clippingimage");
        let mask = file.truth().then(|| {
            let mut by = self.color(o, "clippingcolor");
            if by == Color::No {
                by = self.color(o, "transparencycolor")
            }
            let on = self.painting.take();
            let m = self.pic(&file, if by == Color::No { Color::Button } else { by }, Color::No);
            self.painting = on;
            m
        });
        let mask = mask.flatten();
        if hole.is_none() && mask.is_none() && a >= 1. {
            return self.screen_draw(c, o, w, h, look);
        }
        let _ = c.save();
        within(c, 0., 0., w.ceil(), h.ceil());
        c.push_group();
        self.screen_draw(c, o, w, h, look);
        if let Some((b, l, t)) = &hole {
            if let Some(m) = b.hole() {
                keep_inside(c, m, round(*l) - round(x), round(*t) - round(y))
            }
        }
        if let Some(m) = mask {
            keep_inside(c, &m, 0., 0.)
        }
        if c.pop_group_to_source().is_ok() {
            let _ = c.paint_with_alpha(a);
        }
        let _ = c.restore();
    }
    /// A film's window over a visual: there is no film, so the visual under it is the one to see.
    pub(super) fn twice(&mut self, o: usize) -> bool {
        if self.things[o].tag != "video" {
            return false;
        }
        let ((x, y), [_, _, w, h], v) = (self.at(o), self.place(o), self.things[o].view);
        self.view(v).all.clone().iter().copied().any(|k| {
            if self.things[k].tag != "effects" || !self.shown(k) {
                return false;
            }
            let ((a, b), [_, _, c, d]) = (self.at(k), self.place(k));
            c > 1. && d > 1. && a < x + w && x < a + c && b < y + h && y < b + d
        })
    }

    // ---- what lies over what

    /// A playlist, and a visual that says so, were windows of their own in Media Player: always over
    /// the skin's pictures. A frame with nothing else in it comes along.
    fn over(&mut self, o: usize) -> bool {
        match self.things[o].tag.as_str() {
            "playlist" => true,
            "effects" => self.on(o, "windowed") || self.backed(o),
            "subview" => {
                let mut n = 0;
                for k in self.things[o].kids.clone().iter().copied().filter(|k| seen(&self.things[*k].tag)).collect::<Vec<_>>() {
                    if !self.over(k) || self.off(k, "visible") {
                        return false;
                    }
                    n += 1
                }
                n > 0
            }
            _ => false,
        }
    }
    /// A visual that says nothing about it, with a plain panel of just its own size: that is its
    /// back.
    fn backed(&mut self, o: usize) -> bool {
        let Some(p) = self.things[o].p.filter(|_| !self.things[o].a.contains_key("windowed")) else { return false };
        self.things[p].kids.clone().iter().copied().any(|k| {
            let me = &self.things[k];
            me.tag == "subview"
                && me.kids.is_empty()
                && me.a.contains_key("backgroundimage")
                && !self.off(k, "visible")
                && ["left", "top", "width", "height"].iter().all(|s| self.n(k, s) == self.n(o, s))
        })
    }
    pub(super) fn order(&mut self, o: usize) -> Vec<usize> {
        let kids = self.things[o].kids.clone();
        let mut all: Vec<_> = kids
            .iter()
            .copied()
            .filter(|k| seen(&self.things[*k].tag))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|k| (self.over(k), self.n(k, "zindex"), self.things[k].z, k))
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        all.into_iter().map(|a| a.3).collect()
    }
    fn under(&mut self, k: usize) -> bool {
        self.n(k, "zindex") < 0. && !self.over(k)
    }
    /// A part that names no size of its own is as big as its picture, but what hangs over the edge
    /// (a drawer) can still be seen.
    fn room(&mut self, o: usize, mut w: f64, mut h: f64) -> (f64, f64) {
        let (wide, high) = (!self.has(o, "width"), !self.has(o, "height"));
        if self.things[o].p.is_none() || self.things[o].tag != "subview" || !(wide || high) {
            return (w, h);
        }
        for k in self.things[o].kids.clone().iter().copied() {
            if self.things[k].tag == "subview" && !self.off(k, "visible") {
                let [x, y, a, b] = self.place(k);
                if wide {
                    w = w.max(x + a)
                }
                if high {
                    h = h.max(y + b)
                }
            }
        }
        (w, h)
    }

    // ---- all of it

    fn inside_draw(&mut self, c: &cairo::Context, o: usize, a: f64, w: f64, h: f64, look: Look) {
        let kids: Vec<_> = self.order(o).into_iter().map(|k| (self.under(k), k)).collect();
        let (back, b, tiled) = (self.color(o, "backgroundcolor"), self.pic_of(o, ""), self.on(o, "backgroundtiled"));
        if let Some(rgb) = back.rgb().filter(|_| back != self.color(o, "transparencycolor")) {
            fill(c, rgb, a, [0., 0., w, h])
        }
        for (_, k) in kids.iter().filter(|k| k.0) {
            self.paint(c, *k, a, look)
        }
        if let Some(b) = b {
            tile(c, &b, a, w, h, tiled)
        }
        for (_, k) in kids.iter().filter(|k| !k.0) {
            self.paint(c, *k, a, look)
        }
    }
    /// A window (or a part of it) cut to a shape: where its clipping picture, or else its
    /// background, has the clipping colour there is nothing.
    fn cutter(&mut self, o: usize) -> Ready {
        let by = self.color(o, "clippingcolor");
        if by == Color::No {
            return None;
        }
        let mut file = self.val(o, "clippingimage");
        if !file.truth() {
            file = if self.on(o, "backgroundtiled") { Val::Undef } else { self.val(o, "backgroundimage") }
        }
        self.pic(&file, by, Color::No)
    }
    fn paint(&mut self, c: &cairo::Context, o: usize, a: f64, look: Look) {
        let top = self.things[o].p.is_none();
        if !top && self.off(o, "visible") {
            if self.is_loose(o) {
                let [x, y, ..] = self.place(o);
                let _ = c.save();
                c.translate(round(x), round(y));
                for k in self.loose(o) {
                    self.paint(c, k, a, look)
                }
                let _ = c.restore();
            }
            return;
        }
        let own = num_or(&self.val(o, "alphablend"), 255.);
        if own < 3. {
            return;
        }
        let a = a * own.min(255.) / 255.;
        let [x, y, w, h] = if top {
            let v = self.things[o].view;
            let v = self.view(v);
            [0., 0., v.w, v.h]
        } else {
            self.place(o)
        };
        let _ = c.save();
        c.translate(round(x), round(y));
        match self.things[o].tag.clone().as_str() {
            "view" | "subview" if w > 0. && h > 0. => {
                let (rw, rh) = self.room(o, w, h);
                within(c, 0., 0., rw, rh);
                match self.cutter(o) {
                    None => self.inside_draw(c, o, a, w, h, look),
                    Some(cut) => {
                        within(c, 0., 0., w.ceil(), h.ceil());
                        c.push_group();
                        self.inside_draw(c, o, 1., w, h, look);
                        // (a screen behind a hole in the picture stays)
                        let kids: Vec<usize> = self.things[o].kids.iter().copied().filter(|k| seen(&self.things[*k].tag)).collect();
                        let back = kids.into_iter().any(|k| self.under(k) && !self.off(k, "visible"));
                        match cut.hole().filter(|_| back) {
                            Some(m) => keep_inside(c, m, 0., 0.),
                            None => keep_inside(c, &cut, 0., 0.),
                        }
                        if c.pop_group_to_source().is_ok() {
                            let _ = c.paint_with_alpha(a);
                        }
                    }
                }
            }
            "button" => {
                let mut b = None;
                for k in self.faces(o) {
                    b = b.or_else(|| self.pic_of(o, k))
                }
                match b.or_else(|| self.pic_of(o, "")) {
                    Some(b) if self.on(o, "tiled") => tile(c, &b, a, w, h, true),
                    Some(b) => whole(c, &b, a, 0., 0.),
                    None if !self.things[o].a.contains_key("image") => self.sign(c, o, a, w, h),
                    None => {}
                }
            }
            "buttongroup" => self.group_draw(c, o, a),
            "slider" => self.slider_draw(c, o, a, w, h),
            "customslider" => self.film_draw(c, o, a),
            "text" | "editbox" => self.text_draw(c, o, a, w, h),
            "playlist" => self.list_draw(c, o, a, w, h),
            "video" | "effects" => self.visual_draw(c, o, a, [x, y, w, h], look),
            _ => {}
        }
        let _ = c.restore();
    }
    /// A button without a picture.
    fn sign(&mut self, c: &cairo::Context, o: usize, a: f64, w: f64, h: f64) {
        let sign = match self.things[o].does {
            "play" => "\u{25b6}",
            "pause" => "\u{275a}\u{275a}",
            "stop" => "\u{25a0}",
            "next" => "\u{25b6}\u{2759}",
            "previous" => "\u{2759}\u{25c0}",
            "fastforward" => "\u{25b6}\u{25b6}",
            "fastreverse" => "\u{25c0}\u{25c0}",
            "mute" => "\u{266a}",
            "return" => "\u{25f1}",
            "shuffle" => "\u{21c4}",
            "loop" => "\u{21bb}",
            "eject" => "\u{23cf}",
            _ => return,
        };
        let size = round(w.min(h) * 0.7);
        if size > 0. {
            ink(c, [0xd8, 0xdc, 0xe4], a);
            let t = Words::new(c, sign, size, false);
            t.show(c, (w - t.width) / 2., h / 2. + size * MIDDLE)
        }
    }
    fn group_draw(&mut self, c: &cairo::Context, o: usize, a: f64) {
        if let Some(b) = self.pic_of(o, "").filter(|_| self.on(o, "showbackground")) {
            whole(c, &b, a, 0., 0.)
        }
        let clear = match self.val(o, "transparencycolor") {
            Val::Undef => PINK,
            c => Color::read(&c),
        };
        let map = text(&self.val(o, "mappingimage"));
        for k in self.things[o].kids.clone().iter().copied() {
            if self.things[k].tag != "buttonelement" || self.off(k, "visible") {
                continue;
            }
            for f in self.faces(k).iter().chain(&["image"]) {
                let name = self.val(o, f);
                let Some(p) = self.pic(&name, clear, Color::No) else { continue };
                let Some(r) = self.region(k) else { continue };
                let id = format!("{}\x01{clear:?}\x01{map}\x01{}", text(&name), text(&self.val(k, "mappingcolor")));
                if let Some(b) = self.cut_out(&p, &r, &id) {
                    whole(c, &b, a, 0., 0.)
                }
                break;
            }
        }
    }
    /// A window, drawn; it remembers which moving pictures it shows.
    pub(super) fn draw(&mut self, c: &cairo::Context, v: usize, look: Look) {
        self.painting = Some(v);
        self.films_now.clear();
        let o = self.view(v).o;
        self.paint(c, o, 1., look);
        self.painting = None;
        self.view(v).films = std::mem::take(&mut self.films_now)
    }
    pub(super) fn see(&mut self, v: usize) -> Shape {
        let (w, h, o) = (self.view(v).w as i32, self.view(v).h as i32, self.view(v).o);
        self.outline = true;
        let rows = shape_of(w, h, true, |c| self.paint(c, o, 1., None)).unwrap_or_default();
        self.outline = false;
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for [x, y, w, h] in &rows {
            (x0, y0) = (x0.min(*x), y0.min(*y));
            (x1, y1) = (x1.max(x + w), y1.max(y + h))
        }
        let full = rows.len() == 1 && rows[0][2] == w && rows[0][3] == h;
        Shape { rows, full, around: (x1 > x0).then_some([x0, y0, x1 - x0, y1 - y0]) }
    }
    /// A window as a picture of its own; `plain`: without words and lists.
    pub fn picture(&mut self, v: usize, plain: bool) -> Pic {
        let [x, y, w, h] = self.see(v).around.unwrap_or_default();
        let o = self.view(v).o;
        self.plain = plain;
        let p = on_surface(w, h, |c| {
            c.translate(-x as f64, -y as f64);
            self.paint(c, o, 1., None)
        });
        self.plain = false;
        p
    }
    /// The skin in the skin browser: 550 wide, over `under` (a classic player, equalizer and
    /// playlist).
    pub fn shot(&mut self, under: &Pic) -> Option<Pic> {
        let v = self.still()?;
        let p = Sheet::new(self.picture(v, false));
        let (w, h) = (p.w as f64, p.h as f64);
        let k = (550. / w).min(460. / h).min(2.);
        let own = on_surface(550, 464, |c| {
            c.translate((550. - w * k) / 2., (464. - h * k) / 2.);
            c.scale(k, k);
            if let Some(s) = p.surface().filter(|s| c.set_source_surface(s, 0., 0.).is_ok()) {
                let _ = s;
                c.source().set_filter(if k < 1. { cairo::Filter::Best } else { cairo::Filter::Nearest });
                let _ = c.paint();
            }
        });
        let mut out = under.clone();
        let (wide, high) = (out.w, out.h);
        for (x, y) in (0..464.min(high)).flat_map(|y| (0..wide).map(move |x| (x, y))) {
            out.clear(x, y)
        }
        out.put(&own, 0, 0, 550, 464, 0, 0);
        Some(out)
    }

    // ---- what is under the mouse

    pub(super) fn hit(&mut self, o: usize, x: f64, y: f64) -> Option<usize> {
        let top = self.things[o].p.is_none();
        let hidden = !top && self.off(o, "visible");
        if hidden && !self.is_loose(o) || self.n_alpha(o) < 3. {
            return None;
        }
        let [bx, by, w, h] = if top {
            let v = self.things[o].view;
            let v = self.view(v);
            [0., 0., v.w, v.h]
        } else {
            self.place(o)
        };
        let (x, y) = (x - round(bx), y - round(by));
        if hidden {
            return self.loose(o).into_iter().rev().find_map(|k| self.hit(k, x, y));
        }
        let (rw, rh) = self.room(o, w, h);
        if x < 0. || y < 0. || x >= rw || y >= rh {
            return None;
        }
        let (px, py) = (x.floor() as i32, y.floor() as i32);
        let solid = |b: &Ready| b.as_ref().is_some_and(|b| b.solid(px, py) > 20);
        let through = self.on(o, "passthrough");
        let a = self.things[o].a.clone();
        let hears = |k: &str| a.get(k).is_some_and(|s| !s.is_empty());
        let yes = match self.things[o].tag.clone().as_str() {
            "view" | "subview" => {
                for k in self.order(o).into_iter().rev() {
                    let r = self.hit(k, x, y);
                    if r.is_some() {
                        return r;
                    }
                }
                let (back, b) = (self.color(o, "backgroundcolor").rgb(), self.pic_of(o, ""));
                let drawn = b.is_some() && (self.on(o, "backgroundtiled") || solid(&b));
                !through && x < w && y < h && (back.is_some() || drawn || (b.is_none() && hears("onclick")))
            }
            "button" => {
                let b = self.pic_of(o, "").or_else(|| self.pic_of(o, "hoverimage"));
                !through && (solid(&b) || b.is_none_or(|b| b.blank()) || self.on(o, "tiled"))
            }
            "buttongroup" => {
                for k in self.things[o].kids.clone().iter().copied() {
                    if self.things[k].tag == "buttonelement" && !self.off(k, "visible") {
                        let r = self.region(k);
                        if solid(&r) {
                            return Some(k);
                        }
                    }
                }
                solid(&self.pic_of(o, ""))
            }
            "slider" => !through,
            "customslider" => self.film_at(o, x, y).is_some(),
            "text" => !through && ["onclick", "ondblclick", "onmousedown", "hoverforegroundcolor"].iter().any(|k| hears(k)),
            "playlist" | "video" | "effects" => true,
            _ => false,
        };
        yes.then_some(o)
    }
    fn n_alpha(&mut self, o: usize) -> f64 {
        num_or(&self.val(o, "alphablend"), 255.)
    }
}
