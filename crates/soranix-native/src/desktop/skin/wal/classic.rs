//! The classic picture set for every other window, made from the skin's own frame, buttons,
//! scrollbars and colours; and the skin's picture in the skin browser.
use super::{
    draw::{letters, Look, Now},
    is,
    model::{Cut, Layout, Wal},
    xml::Node,
};
use crate::desktop::{
    font,
    skin::{
        colors::{readable, toned, BLACK, WHITE},
        frame::{close_button, has_close_mark},
        parts::{spell, STRIPS},
        picture::{lum, mix, round, Pic, Rgb},
        windows::{boxed, marks, GENEX},
    },
};
use std::{collections::HashMap, rc::Rc};

/// What was made of it.
#[derive(Default)]
pub struct Classic {
    /// By name, as in a .wsz: "gen", "genex", "pledit", "text".
    pub pics: Vec<(&'static str, Pic)>,
    pub pledit: String,
    pub viscolor: String,
    pub metal: Option<Rgb>,
    pub title: Option<Rgb>,
    pub bg: Rgb,
    pub generated_frame: bool,
}
/// What text.bmp has.
const LETTERS: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZ\"@0123456789\u{2026}.:()-'!_+\\/[]^&%,=$#\u{c5}\u{d6}\u{c4}?*";
struct Frame {
    p: Pic,
    title: Option<Rgb>,
    close: Option<Cut>,
    generated: bool,
}
fn bar_color(metal: Rgb, front: bool) -> Rgb {
    mix(metal, BLACK, if front { 0.13 } else { 0.37 })
}
fn fallback_frame(metal: Rgb) -> Frame {
    let mut p = boxed(300, 180, metal, false, &[]);
    p.fill(2, 2, 296, 17, bar_color(metal, true));
    Frame { p, title: None, close: None, generated: true }
}
struct Ink {
    bg: Rgb,
    text: Rgb,
    list: Option<Rgb>,
    now: Rgb,
    picked: Rgb,
    win: Rgb,
    win_text: Option<Rgb>,
    head: Option<Rgb>,
    head_text: Option<Rgb>,
    button: Option<Rgb>,
    line: Option<Rgb>,
}
/// The commonest colours of a part, sixteen shades of each taken together: how many, and their mean.
fn most(p: &Pic, x: i32, y: i32, w: i32, h: i32) -> Vec<(f64, Rgb)> {
    let (mut at, mut n): (HashMap<[u8; 3], usize>, Vec<[u64; 4]>) = Default::default();
    for (x, y) in (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y))) {
        if p.solid(x, y) > 200 {
            let c = p.at(x, y);
            let i = *at.entry(c.map(|v| v >> 4)).or_insert_with(|| {
                n.push([0; 4]);
                n.len() - 1
            });
            n[i][0] += 1;
            for k in 0..3 {
                n[i][k + 1] += c[k] as u64
            }
        }
    }
    n.sort_by_key(|n| std::cmp::Reverse(n[0]));
    let mean = |n: &[u64; 4]| std::array::from_fn(|k| round(n[k + 1] as f64 / n[0] as f64) as u8);
    n.iter().map(|n| (n[0] as f64, mean(n))).collect()
}
impl Wal {
    fn frame(&mut self, w: i32, h: i32, tall: bool) -> Option<Frame> {
        let mut names = ["wasabi.standardframe.nostatusbar", "wasabi.standardframe.statusbar"];
        if tall {
            names.reverse()
        }
        names.into_iter().find_map(|id| {
            if self.has_group(id) { self.frame_group(id, w, h) } else { None }
        })
    }
    fn frame_group(&mut self, id: &str, w: i32, h: i32) -> Option<Frame> {
        let root = self.made("layout");
        self.objs[root].size = (w as f64, h as f64);
        let a = [("id", id), ("x", "0"), ("y", "0"), ("w", "0"), ("h", "0"), ("relatw", "1"), ("relath", "1")];
        let o = self.make(&Rc::new(Node::new("group", &a, vec![])), Some(root), &mut vec![], 0)?;
        self.objs[root].kids.push(o);
        let l = Layout { cont: String::new(), o: root, w: w as f64, h: h as f64, scripts: vec![], layouts: vec![] };
        let p = self.picture(&l, &Look::plain(&Now::sample()), 1.);
        // (its edges have to be there: some skins only name a frame that Winamp has)
        let edges = [(w / 2, 3), (1, h / 2), (w - 2, h / 2), (w / 2, h - 2)];
        if !edges.iter().all(|(x, y)| p.solid(*x, *y) > 200) {
            return None;
        }
        let title = self.get(o, "window.titlebar.title").and_then(|t| self.color(self.objs[t].get("color")));
        let close = self.each(o).into_iter().find_map(|k| {
            let k = &self.objs[k];
            let image = k.get("image").filter(|_| k.low("action") == "close")?.to_owned();
            self.pic(&image)
        });
        Some(Frame { p, title, close, generated: false })
    }
    /// `shot`: a picture of the player instead, for a skin without a frame of its own.
    pub fn classic(&mut self, shot: Option<&Pic>) -> Classic {
        let of = |w: &Self, ids: &[&str]| ids.iter().find_map(|i| w.color(Some(i)));
        let bg = of(self, &["wasabi.list.background", "studio.list.background"]).unwrap_or(BLACK);
        let mut c = Ink {
            bg,
            text: of(self, &["wasabi.list.text", "pledit.text", "studio.list.text"]).unwrap_or([0, 255, 0]),
            list: of(self, &["pledit.text", "wasabi.list.text"]),
            now: of(self, &["pledit.text.current", "wasabi.list.text.current"]).unwrap_or(WHITE),
            picked: of(self, &["wasabi.list.text.selected.background", "studio.list.item.selected"]).unwrap_or([0, 0, 198]),
            win: of(self, &["wasabi.window.background"]).unwrap_or(bg),
            win_text: of(self, &["wasabi.window.text", "wasabi.list.text"]),
            head: of(self, &["wasabi.list.column.background", "studio.list.column.background"]),
            head_text: of(self, &["wasabi.list.column.text", "studio.list.column.text"]),
            button: of(self, &["wasabi.button.text"]),
            line: of(self, &["wasabi.border.sunken"]),
        };
        let mut out = Classic::default();
        let main = self.layout("main", None);
        let frame = self.frame(300, 180, false);
        let tall = self.frame(300, 180, true);
        let explicit = of(self, &[
            "wasabi.window.titlebar.background",
            "wasabi.window.background",
            "wasabi.list.column.background",
            "studio.list.column.background",
            "wasabi.list.background",
            "studio.list.background",
        ]);
        let vis = main.as_ref().and_then(|l| self.each(l.o).into_iter().find(|o| self.objs[*o].tag == "vis"));
        // the metal: the frame's own colour, or the most of the player's picture that isn't nearly
        // black or white
        let mut metal: Option<[f64; 3]> = None;
        if let Some(f) = &frame {
            metal = most(&f.p, 60, 1, 180, 12).first().map(|m| m.1.map(f64::from))
        } else if shot.is_none() && explicit.is_some() {
            metal = explicit.map(|c| c.map(f64::from));
        } else if main.is_some() || shot.is_some() {
            let own = match (&main, shot) {
                (Some(l), None) => {
                    let mut l = l.clone();
                    l.w = l.w.trunc();
                    l.h = l.h.trunc();
                    Some(self.picture(&l, &Look::plain(&Now::sample()), 1.))
                }
                _ => None,
            };
            if let Some(p) = shot.or(own.as_ref()) {
                let weight = |m: &(f64, Rgb)| {
                    let (l, c) = (lum(m.1), m.1.map(f64::from));
                    let far = c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
                    m.0 * if l > 45. && l < 200. { 3. } else { 0.15 } * (1. + far / 160.)
                };
                let mut all: Vec<_> = most(p, 0, 0, p.w, p.h).into_iter().map(|m| (weight(&m), m.1)).collect();
                all.sort_by(|a, b| b.0.total_cmp(&a.0));
                metal = all.first().map(|m| {
                    let up = (52. / lum(m.1).max(1.)).max(1.);
                    m.1.map(|v| round(v as f64 * up).min(255.))
                })
            }
        }
        // (a frame can be white or black; the pictures that only follow its colour stay readable in
        // something softer)
        out.metal = metal.map(|m| {
            let l = (m[0] * 3. + m[1] * 6. + m[2]) / 10.;
            m.map(|v| match () {
                _ if l > 160. => round(v * (160. / l)),
                _ if l < 48. => round(v + 48. - l),
                _ => round(v),
            } as u8)
        });
        let metal = if frame.is_none() && shot.is_none() {
            explicit.or(out.metal).unwrap_or([90, 90, 100])
        } else {
            out.metal.unwrap_or([90, 90, 100])
        };
        if self.n_colors <= 5 {
            let ink = self.fonts.iter().find(|f| f.1.bmp && !f.1.key.is_empty()).map(|f| f.0.clone());
            let dark = mix(metal, BLACK, 0.78);
            let from = ink.map_or(metal, |f| self.letter_ink(&f));
            let text = toned(from, dark, 6.);
            c = Ink {
                bg: dark,
                win: mix(metal, BLACK, 0.35),
                text,
                picked: mix(metal, BLACK, 0.2),
                list: Some(text),
                now: toned(mix(text, WHITE, 0.6), dark, 7.),
                win_text: Some(text),
                head: Some(metal),
                head_text: None,
                button: None,
                line: Some(metal),
            }
        }
        let fallback = (frame.is_none() && shot.is_none()).then(|| fallback_frame(metal));
        out.generated_frame = fallback.is_some();
        if let Some(f) = frame.as_ref().or(fallback.as_ref()) {
            out.title = f.title;
            out.pics.push(("gen", gen(f, &c, metal)))
        }
        let parts = self.parts(&c, metal);
        if let Some(f) = tall.as_ref().or(frame.as_ref()).or(fallback.as_ref()) {
            out.pics.push(("pledit", self.pledit(f, &c, metal, &parts)))
        }
        out.pics.push(("genex", parts));
        // text.bmp: small texts (times, the mini bar) in Soranix's letters and the skin's colours
        let mut text = Pic::new(155, 74);
        text.fill(0, 0, 155, 74, c.bg);
        let display_ink = toned(c.list.unwrap_or(c.text), c.bg, 4.5);
        for ch in LETTERS.chars().filter(|c| font::glyph(*c).is_some()) {
            if let Some([(x, y)]) = spell(ch.encode_utf8(&mut [0; 4])).as_deref() {
                text.put(&letters(ch.encode_utf8(&mut [0; 4]), display_ink, false).0, 0, 0, 5, 5, x * 5, y * 6)
            }
        }
        out.pics.push(("text", text));
        out.bg = c.bg;
        let hex = |[r, g, b]: Rgb| format!("#{r:02x}{g:02x}{b:02x}");
        out.pledit = format!(
            "[Text]\nNormal={}\nCurrent={}\nNormalBG={}\nSelectedBG={}\nFont=Arial\n",
            hex(c.list.unwrap_or(c.text)),
            hex(c.now),
            hex(c.bg),
            hex(c.picked)
        );
        if let Some(vis) = vis {
            let line = |[r, g, b]: &Rgb| format!("{r},{g},{b}");
            out.viscolor = self.vis_colors(vis).iter().map(line).collect::<Vec<_>>().join("\n")
        }
        out
    }
    /// genex.bmp: the colours in its first row, the button in nine pieces, the arrows and thumbs.
    fn parts(&mut self, c: &Ink, metal: Rgb) -> Pic {
        let mut g = Pic::new(112, 59);
        for (up, down, y) in [("", false, 0), ("pressed.", true, 15)] {
            if !self.nine(&mut g, up, metal, [0, y, 47, 15]) {
                g.put(&boxed(47, 15, metal, down, &[]), 0, 0, 47, 15, 0, y)
            }
        }
        for (k, name) in [
            ("arU", "vertical.left"),
            ("arD", "vertical.right"),
            ("arL", "horizontal.left"),
            ("arR", "horizontal.right"),
            ("thV", "vertical.button"),
            ("thH", "horizontal.button"),
        ] {
            for (d, end) in [("", ""), ("d", ".pressed")] {
                let key = format!("{k}{d}");
                let Some([x, y, w, h]) = GENEX.iter().find(|g| g.0 == key).map(|g| g.1) else { continue };
                match self.pic(&format!("studio.scrollbar.{name}{end}")) {
                    Some(b) => g.whole(&b, [x, y, w, h]),
                    None => {
                        // (its thumbs have no lines on them)
                        let marks = if k.starts_with("ar") { marks(k) } else { vec![] };
                        g.put(&boxed(w, h, metal, !d.is_empty(), &marks), 0, 0, w, h, x, y)
                    }
                }
            }
        }
        let line = c.line.unwrap_or(c.text);
        for (i, v) in [
            c.bg,
            c.text,
            c.win,
            c.button.unwrap_or(c.text),
            c.win_text.unwrap_or(c.text),
            line,
            c.picked,
            c.head.unwrap_or(c.bg),
            c.head_text.unwrap_or(c.text),
            c.bg,
            c.text,
            line,
            line,
            c.line.unwrap_or(metal),
            c.bg,
        ]
        .into_iter()
        .enumerate()
        {
            g.fill(48 + i as i32 * 2, 0, 2, 2, v)
        }
        g
    }
    fn nine(&mut self, g: &mut Pic, up: &str, metal: Rgb, [x, y, w, h]: [i32; 4]) -> bool {
        let mut p = |n: &str| self.pic(&format!("wasabi.button.{up}{n}"));
        let (Some(tl), Some(br)) = (p("top.left"), p("bottom.right")) else { return false };
        let Some(m) = p("center").or_else(|| p("middle")) else { return false };
        let (l, t, r, b) = (tl.w, tl.h, br.w, br.h);
        g.fill(x, y, w, h, metal);
        g.whole(&m, [x + l, y + t, w - l - r, h - t - b]);
        for (n, [ax, ay, aw, ah]) in [
            ("top.left", [0, 0, l, t]),
            ("top", [l, 0, w - l - r, t]),
            ("top.right", [w - r, 0, r, t]),
            ("left", [0, t, l, h - t - b]),
            ("right", [w - r, t, r, h - t - b]),
            ("bottom.left", [0, h - b, l, b]),
            ("bottom", [l, h - b, w - l - r, b]),
            ("bottom.right", [w - r, h - b, r, b]),
        ] {
            if let Some(q) = p(n).filter(|_| aw > 0 && ah > 0) {
                g.whole(&q, [x + ax, y + ay, aw, ah])
            }
        }
        true
    }
    /// pledit.bmp: the frame's pieces where Winamp 2 has them, the bottom bar with its five buttons,
    /// and the scroll handle.
    fn pledit(&mut self, f: &Frame, c: &Ink, metal: Rgb, parts: &Pic) -> Pic {
        let mut g = Pic::new(280, 186);
        let (light, dark) = (mix(metal, WHITE, 0.25), mix(metal, BLACK, 0.5));
        let p = &f.p;
        let mut pressed_close = None;
        for y in [0, 21] {
            g.fill(0, y, 178, 20, metal);
            g.put(p, 0, 0, 25, 20, 0, y);
            for x in (26..126).step_by(25) {
                g.put(p, 60, 0, 25, 20, x, y)
            }
            g.put(p, 60, 0, 25, 20, 127, y);
            g.put(p, 275, 0, 25, 20, 153, y);
            g.fill(25, y + 19, 1, 1, c.win);
            if let Some(b) = &f.close {
                g.whole(b, [167, y + 3, 9, 9])
            }
            if f.generated {
                let back = bar_color(metal, y == 0);
                g.fill(2, y + 2, 174, 17, back);
                let ink = readable(back, 4.5, &[]);
                for i in 2..7 {
                    g.set(167 + i, y + 3 + i, ink);
                    g.set(175 - i, y + 3 + i, ink);
                }
                g.fill(159, y + 7, 5, 1, ink);
            } else if let Some(down) = repair_close(&mut g, 167, y + 3) {
                pressed_close.get_or_insert(down);
            } else if f.close.is_none() && pressed_close.is_none() {
                pressed_close = Some(g.part(167, y + 3, 9, 9));
            }
        }
        g.fill(0, 42, 12, 29, metal);
        g.put(p, 0, 80, 6, 29, 0, 42);
        g.fill(6, 42, 6, 29, c.bg);
        g.fill(31, 42, 20, 29, c.bg);
        g.fill(36, 42, 8, 29, mix(c.bg, metal, 0.35));
        g.put(p, 294, 80, 6, 29, 45, 42);
        if let Some(close) = pressed_close {
            g.put(&close, 0, 0, 9, 9, 52, 42);
        } else if let Some(b) = &f.close {
            g.whole(b, [52, 42, 9, 9])
        }
        if f.generated {
            g.put(&boxed(9, 9, metal, true, &[[2, 4, 5, 1]]), 0, 0, 9, 9, 62, 42);
            let mut close = boxed(9, 9, metal, true, &[]);
            let ink = readable(metal, 4.5, &[]);
            for i in 2..7 {
                close.set(i, i, ink);
                close.set(8 - i, i, ink);
            }
            g.put(&close, 0, 0, 9, 9, 52, 42);
        }
        let thumb = self.pic("studio.scrollbar.vertical.button");
        let held = self.pic("studio.scrollbar.vertical.button.pressed").or(thumb.clone());
        for (b, x, down) in [(thumb, 52, false), (held, 61, true)] {
            match b {
                Some(b) => g.whole(&b, [x, 53, 8, 18]),
                None => g.put(&boxed(8, 18, metal, down, &[]), 0, 0, 8, 18, x, 53),
            }
        }
        // the bottom bar: the frame's metal with its own edge, a piece of button behind each word
        for (x, w, left) in [(0, 125, true), (126, 150, false)] {
            g.fill(x, 72, w, 38, metal);
            g.fill(x, 72, w, 1, light);
            for i in (0..w).step_by(100) {
                g.put(p, 60, 174, 100.min(w - i), 6, x + i, 104)
            }
            let (from, to) = if left { (0, x) } else { (294, x + w - 6) };
            g.put(p, from, 142, 6, 38, to, 72)
        }
        g.fill(179, 0, 25, 38, metal);
        g.fill(179, 0, 25, 1, light);
        g.put(p, 60, 174, 25, 6, 179, 32);
        let want: Vec<Rgb> = c.button.into_iter().chain([c.text]).collect();
        let mut button = |x: i32, y: i32, down: bool, lines: &[&str]| {
            // (made like the skin's other buttons, only smaller)
            let from = if down { 15 } else { 0 };
            for (sx, sw, dx, dw) in [(0, 4, 0, 4), (4, 39, 4, 14), (43, 4, 18, 4)] {
                for (sy, sh, dy, dh) in [(0, 4, 0, 4), (4, 7, 4, 10), (11, 4, 14, 4)] {
                    g.put_as(parts, [sx, from + sy, sw, sh], [x + dx, y + dy, dw, dh])
                }
            }
            let ink = readable(g.at(x + 4, y + 5), 4., &want);
            for (i, t) in lines.iter().enumerate() {
                let top = if lines.len() == 1 { 7 } else { 3 + 7 * i as i32 };
                let (n, w) = letters(t, ink, false);
                g.put(&n, 0, 0, n.w, n.h, x + round((22 - w) as f64 / 2.) as i32, y + top)
            }
        };
        for (x, t) in [(14, "ADD"), (43, "REM"), (72, "SEL"), (101, "MISC"), (232, "LIST")] {
            button(x, 80, false, &[t])
        }
        // the small buttons that those open, and the line left of them
        for s in &STRIPS {
            for (y, lines) in s.rows.iter().zip(s.words) {
                button(s.x, *y, false, lines);
                button(s.x + 23, *y, true, lines)
            }
        }
        for s in STRIPS.iter().filter(|s| !s.words.is_empty()) {
            let h = 18 * s.words.len() as i32;
            g.fill(s.bar, 111, 3, h, dark);
            g.fill(s.bar + 1, 111, 1, h, light)
        }
        for (x, y, w, h) in [(131, 80, 92, 10), (189, 95, 34, 8)] {
            g.fill(x - 1, y - 1, w + 2, h + 2, dark);
            g.fill(x, y, w + 1, h + 1, light);
            g.fill(x, y, w, h, c.bg)
        }
        // the title, and the small player buttons, scroll arrows and corner to pull
        let ink = readable(metal, 3.5, &want);
        let title = f.title.unwrap_or(ink);
        for (y, c) in [(0, title), (21, mix(title, metal, 0.5))] {
            let c = if f.generated {
                readable(bar_color(metal, y == 0), 4.5, &want)
            } else {
                // The frame's metal can differ from the strip under the title.
                let back = g.colors(127, y + 6, 25, 5).first().map_or(metal, |c| c.0);
                toned(c, back, 4.5)
            };
            let (n, w) = letters("Soranix playlist", c, true);
            g.put(&n, 0, 0, n.w, n.h, 26 + round((100 - w) as f64 / 2.) as i32, y + 6)
        }
        let icons: [(i32, [&str; 7]); 6] = [
            (132, ["#...#", "#..##", "#.###", "#####", "#.###", "#..##", "#...#"]),
            (141, ["#....", "##...", "###..", "####.", "###..", "##...", "#...."]),
            (150, ["##.##"; 7]),
            (160, [".....", "#####", "#####", "#####", "#####", "#####", "....."]),
            (169, ["#...#", "##..#", "###.#", "#####", "###.#", "##..#", "#...#"]),
            (178, ["...#...", "..###..", ".#####.", "#######", ".......", "#######", "......."]),
        ];
        for (x, rows) in icons {
            for (y, row) in rows.iter().enumerate() {
                for (i, _) in row.bytes().enumerate().filter(|b| b.1 == b'#') {
                    g.set(x + i as i32, 95 + y as i32, ink)
                }
            }
        }
        for i in 0..4 {
            g.fill(265 - i, 74 + i, 1 + i * 2, 1, ink);
            g.fill(265 - i, 83 - i, 1 + i * 2, 1, ink)
        }
        for i in 0..9 {
            for k in (i..9).step_by(3) {
                g.set(261 + k, 105 - k + i, ink)
            }
        }
        g
    }
    /// The skin in the skin browser: its player and equalizer where the classic picture has them.
    /// 550 wide, drawn over `under` (a classic player, equalizer and playlist).
    pub fn shot(&mut self, under: &Pic) -> Pic {
        let mut out = under.clone();
        let l: Vec<Layout> = ["main", "eq"].iter().filter_map(|k| self.layout(k, None)).collect();
        let usual = |l: &Layout| l.w == 275. && l.h == 116.;
        let plain = l.first().is_some_and(usual) && l.get(1).is_none_or(usual);
        for y in 0..if plain && l.len() < 2 { 232 } else { 464 } {
            for x in 0..out.w {
                out.clear(x, y)
            }
        }
        let (wide, high) = (l.iter().map(|l| l.w).fold(0., f64::max), l.iter().map(|l| l.h).sum::<f64>());
        let k = if plain { 2. } else { (550. / wide).min(460. / high).min(2.) };
        let mut y = 0.;
        for l in &l {
            for o in self.each(l.o) {
                let me = &mut self.objs[o];
                let id = me.id.as_str();
                let hidden = id == "seekerghost" || is(me.get("ghost")) || id.contains("equal") || id.starts_with("eq.") || id.contains("volume.group");
                if me.alpha < 2. && !hidden {
                    me.alpha = 255.
                }
            }
            let p = self.picture(l, &Look::words(&Now::sample()), k);
            out.put(&p, 0, 0, p.w, p.h, round((550. - p.w as f64) / 2.) as i32, round(y) as i32);
            y += l.h * k
        }
        out
    }
}

/// Keep a readable skin-supplied mark. The fallback takes its face from above the X.
fn repair_close(pic: &mut Pic, x: i32, y: i32) -> Option<Pic> {
    if has_close_mark(&|dx, dy| pic.at(x + dx, y + dy), 4.5) {
        return None;
    }
    let face = pic.at(x + 4, y + 2);
    pic.put(&close_button(face, false), 0, 0, 9, 9, x, y);
    Some(close_button(face, true))
}

fn gen(f: &Frame, c: &Ink, metal: Rgb) -> Pic {
    let (mut g, p) = (Pic::new(194, 87), &f.p);
    g.fill(0, 0, 194, 87, c.win);
    let mut pressed_close = None;
    for y in [0, 21] {
        g.put(p, 0, 0, 25, 20, 0, y);
        for x in [26, 52, 78, 104] {
            g.put(p, 60, 0, 25, 20, x, y)
        }
        g.put(p, 275, 0, 25, 20, 130, y);
        if let Some(b) = &f.close {
            g.whole(b, [144, y + 3, 9, 9]);
            if let Some(down) = repair_close(&mut g, 144, y + 3) {
                pressed_close.get_or_insert(down);
            }
        }
        if f.generated {
            g.fill(2, y + 2, 151, 17, bar_color(metal, y == 0));
        }
    }
    for [sx, sy, w, h, x, y] in [
        [0, 166, 60, 14, 0, 42],
        [60, 166, 65, 14, 60, 42],
        [60, 166, 65, 14, 0, 57],
        [240, 166, 60, 14, 65, 57],
        [60, 166, 25, 14, 127, 72],
        [0, 80, 11, 29, 127, 42],
        [292, 80, 8, 29, 139, 42],
    ] {
        g.put(p, sx, sy, w, h, x, y)
    }
    // (round corners)
    for (sx, sy, x, ys) in [(0, 0, 0, vec![0, 21]), (292, 0, 147, vec![0, 21]), (0, 172, 0, vec![48]), (292, 172, 117, vec![63])] {
        for (i, j) in (0..8).flat_map(|j| (0..8).map(move |i| (i, j))) {
            if p.solid(sx + i, sy + j) < 100 {
                for y in &ys {
                    g.clear(x + i, y + j)
                }
            }
        }
    }
    match (&f.close, pressed_close) {
        (_, Some(down)) => g.put(&down, 0, 0, 9, 9, 148, 42),
        (Some(b), None) => g.whole(b, [148, 42, 9, 9]),
        (None, None) => {
            if f.generated {
                g.put(&boxed(9, 9, metal, false, &[]), 0, 0, 9, 9, 148, 42);
            }
            let ink = readable(metal, if f.generated { 4.5 } else { 3. }, &f.title.into_iter().collect::<Vec<_>>());
            for i in 1..8 {
                g.set(148 + i, 42 + i, ink);
                g.set(156 - i, 42 + i, ink)
            }
        }
    }
    g
}
/// The Classic playlist's words, once it has another colour: painted again in something you can
/// read (its letters are all one shade).
pub fn words(was: &Pic, now: &mut Pic) {
    if was.w < 276 || was.h < 110 {
        return;
    }
    let word = was.at(18, 86);
    let face = readable(now.at(16, 84), 4.5, &[]);
    let set = |now: &mut Pic, x: i32, y: i32, c: Rgb| {
        // (as see-through as it was)
        let i = (y as usize * now.w as usize + x as usize) * 4;
        now.px[i..i + 3].copy_from_slice(&c)
    };
    let spots = [[14, 81, 20, 15], [43, 81, 20, 15], [72, 81, 20, 15], [101, 81, 20, 15], [232, 81, 20, 15], [0, 111, was.w, was.h - 111]];
    for [x, y, w, h] in spots {
        for (i, j) in (y..y + h).flat_map(|j| (x..x + w).map(move |i| (i, j))) {
            if was.get(i, j) == Some(word) {
                set(now, i, j, face)
            }
        }
    }
    for (y, top, need) in [(4, 255., 5.), (25, 179., 2.8)] {
        let back = now.at(50, y + 8);
        let ink = readable(back, need, &[]);
        for (i, j) in (y..y + 8).flat_map(|j| (30..122).map(move |i| (i, j))) {
            let t = ((lum(was.at(i, j)) - 66.) / (top - 66.)).min(1.);
            if t > 0.04 {
                let c = std::array::from_fn(|k| (back[k] as f64 + (ink[k] as f64 - back[k] as f64) * t).round_ties_even() as u8);
                set(now, i, j, c)
            }
        }
    }
}
