//! The colours a skin gives its windows (Electron: skin.js and skin-windows.js).
use super::picture::{apart, contrast, lum, mix, Pic, Rgb};
use std::collections::BTreeMap;

pub const WHITE: Rgb = [255; 3];
pub const BLACK: Rgb = [0; 3];
const GREEN: Rgb = [0, 0xe0, 0];

/// A file of a skin as text. They are older than UTF-8: a letter is a byte.
pub fn text(b: &[u8]) -> String {
    b.iter().map(|b| *b as char).collect()
}
/// Lines that end in `\r\n`, `\n` or only `\r`.
fn lines(t: &str) -> impl Iterator<Item = &str> {
    t.split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .flat_map(|l| l.split('\r'))
}
fn digits(s: &str) -> usize {
    s.bytes().take_while(u8::is_ascii_digit).count()
}

/// pledit.txt: `Normal=#00FF00` and the like, by name in small letters. Also in quotes,
/// without the `#`, with a zero missing, or an o for a zero.
pub fn ini(t: &str) -> BTreeMap<String, Rgb> {
    let mut out = BTreeMap::new();
    for l in lines(t) {
        let Some((name, value)) = l.split_once('=') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphabetic()) {
            continue;
        }
        let v = value.trim_start();
        let v = v.strip_prefix(['"', '\'']).unwrap_or(v).trim_start();
        let v = v.strip_prefix('#').unwrap_or(v).trim_start();
        let n = v
            .bytes()
            .take_while(|b| b.is_ascii_hexdigit() || matches!(b, b'o' | b'O'))
            .count();
        let ends = !v[n..].starts_with(|c: char| c.is_ascii_alphanumeric());
        if !(3..=8).contains(&n) || !ends {
            continue;
        }
        let mut hex = v[..n].replace(['o', 'O'], "0");
        if n == 3 {
            hex = hex.chars().flat_map(|c| [c, c]).collect()
        }
        let hex = format!("{hex:0>6}");
        if let Ok(c) = u32::from_str_radix(&hex[..6], 16) {
            let rgb = [(c >> 16) as u8, (c >> 8) as u8, c as u8];
            out.insert(name.to_ascii_lowercase(), rgb);
        }
    }
    out
}
/// The playlist's font, when pledit.txt names one.
pub fn list_font(t: &str) -> Option<String> {
    lines(t).find_map(|l| {
        let (name, font) = l.split_once('=')?;
        let font = font.trim();
        let good = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' ');
        (name.trim().eq_ignore_ascii_case("font") && !font.is_empty() && font.chars().all(good))
            .then(|| font.to_owned())
    })
}

/// 0 the background, 1 its dots, 2-17 the bars from the top row down, 18-22 the oscilloscope,
/// brightest in the middle, 23 the peaks.
pub type VisColors = [Rgb; 24];
/// Winamp's own.
const VIS: VisColors = [
    [0, 0, 0],
    [24, 33, 41],
    [239, 49, 16],
    [206, 41, 16],
    [214, 90, 0],
    [214, 102, 0],
    [214, 115, 0],
    [198, 123, 8],
    [222, 165, 24],
    [214, 181, 33],
    [189, 222, 41],
    [148, 222, 33],
    [41, 206, 16],
    [50, 190, 16],
    [57, 181, 16],
    [49, 156, 8],
    [41, 148, 0],
    [24, 132, 8],
    [255, 255, 255],
    [214, 214, 222],
    [181, 189, 189],
    [160, 170, 175],
    [148, 156, 165],
    [150, 150, 150],
];
/// viscolor.txt: 24 lines "r,g,b", some with tabs or spaces between, or a word in front. Many
/// skins leave the last ones out: a missing peak colour is the last one's, more than that is
/// Winamp's own.
pub fn vis_lines(t: &str) -> Vec<Rgb> {
    let row = |l: &str| -> Option<Rgb> {
        let from = l.find(|c: char| c.is_ascii_digit() || matches!(c, '/' | ';'))?;
        let (mut rest, mut out) = (&l[from..], [0; 3]);
        for (i, v) in out.iter_mut().enumerate() {
            if i > 0 {
                let after = rest.trim_start();
                let after = after
                    .strip_prefix([',', '.', ';'])
                    .unwrap_or(after)
                    .trim_start();
                if after.len() == rest.len() {
                    return None;
                }
                rest = after
            }
            let n = digits(rest).min(3);
            *v = rest[..n].parse::<u16>().ok()?.min(255) as u8;
            rest = &rest[n..]
        }
        Some(out)
    };
    let mut out: Vec<Rgb> = lines(t).filter_map(row).collect();
    if out.len() < 3 {
        return vec![];
    }
    while out.len() < 24 {
        out.push(if out.len() == 23 {
            out[22]
        } else {
            VIS[out.len()]
        })
    }
    out
}
/// The colours of the small visualizer, when the skin has them.
pub fn vis(t: &str) -> Option<VisColors> {
    vis_lines(t).get(..24)?.try_into().ok()
}

/// The first of these colours that can be read on `bg`; if none can, white or black.
pub fn readable(bg: Rgb, min: f64, want: &[Rgb]) -> Rgb {
    want.iter()
        .copied()
        .find(|c| contrast(*c, bg) >= min)
        .unwrap_or_else(|| far_end(bg))
}
fn far_end(bg: Rgb) -> Rgb {
    if contrast(WHITE, bg) >= contrast(BLACK, bg) {
        WHITE
    } else {
        BLACK
    }
}
/// A colour, lighter or darker until it can be read on `bg`.
pub fn toned(c: Rgb, bg: Rgb, min: f64) -> Rgb {
    let (to, mut out) = (far_end(bg), c);
    for i in 1..=10 {
        if contrast(out, bg) >= min {
            break;
        }
        out = mix(c, to, i as f64 / 10.)
    }
    out
}
pub fn light(c: Rgb, over: f64) -> bool {
    lum(c) > over
}

/// The colour of the skin's own display letters. In the top row of text.bmp the background is
/// the most common colour, the letters the most common of the rest that stands apart from it.
/// It has to read on main.bmp's display too.
pub fn letters(text: Option<&Pic>, main: Option<&Pic>) -> Rgb {
    let n = text.map(|t| t.colors(0, 0, 155, 6)).unwrap_or_default();
    let rest: Vec<Rgb> = n.iter().skip(1).map(|c| c.0).collect();
    let col = rest
        .iter()
        .find(|c| contrast(**c, n[0].0) >= 2.)
        .or(rest.first())
        .copied()
        .unwrap_or(GREEN);
    let under = main.and_then(|m| m.colors(111, 27, 154, 6).first().map(|c| c.0));
    match under {
        Some(under) if contrast(col, under) < 2. => rest
            .into_iter()
            .chain([GREEN, WHITE, BLACK])
            .find(|c| contrast(*c, under) >= 3.)
            .unwrap_or(col),
        _ => col,
    }
}

/// The colours of the services in mixed lists, kept, but made readable on the skin's lists.
/// The names: in lists, in the playlist, on a selection.
const SERVICES: [([&str; 3], Rgb); 11] = [
    (["svc_sp", "svcp_sp", "svcs_sp"], [0x2f, 0xd5, 0x2f]),
    (["svc_yt", "svcp_yt", "svcs_yt"], [0xff, 0x3b, 0x3b]),
    (["svc_sc", "svcp_sc", "svcs_sc"], [0xff, 0x9f, 0x27]),
    (["svc_lf", "svcp_lf", "svcs_lf"], [0x4c, 0xc9, 0xf0]),
    (["svc_nd", "svcp_nd", "svcs_nd"], [0xb0, 0x7c, 0xff]),
    (["svc_px", "svcp_px", "svcs_px"], [0xe5, 0xa0, 0x0d]),
    (["svc_jf", "svcp_jf", "svcs_jf"], [0x00, 0xa4, 0xdc]),
    (["svc_rb", "svcp_rb", "svcs_rb"], [0x2e, 0xe6, 0xa8]),
    (["svc_pd", "svcp_pd", "svcs_pd"], [0x4f, 0x7b, 0xff]),
    (["svc_ti", "svcp_ti", "svcs_ti"], [0x14, 0xd8, 0xcc]),
    (["svc_ym", "svcp_ym", "svcs_ym"], [0xff, 0xcc, 0x00]),
];

/// How the buttons look: not pressed, pressed, and the one that is on.
#[derive(Clone, Copy, Debug)]
pub struct Faces {
    pub up: Rgb,
    pub down: Rgb,
    pub on: Rgb,
}
/// A skin's colours by their names in Electron (`winBg`, `itemFg`...).
#[derive(Clone, Debug, Default)]
pub struct Colors(pub BTreeMap<&'static str, Rgb>);
impl std::ops::Index<&str> for Colors {
    type Output = Rgb;
    fn index(&self, name: &str) -> &Rgb {
        self.0.get(name).unwrap_or(&BLACK)
    }
}
impl Colors {
    pub fn set(&mut self, name: &'static str, c: Rgb) {
        self.0.insert(name, c);
    }
    /// The skin's own: from text.bmp, pledit.txt and genex.bmp.
    pub fn of(
        ini: &BTreeMap<String, Rgb>,
        text: Option<&Pic>,
        main: Option<&Pic>,
        genex: Option<&Pic>,
    ) -> Self {
        let mut c = Self::default();
        let named = |name: &str, or: Rgb| ini.get(name).copied().unwrap_or(or);
        c.set("text", letters(text, main));
        c.set("plNormal", named("normal", [0, 255, 0]));
        c.set("plCurrent", named("current", WHITE));
        c.set("plBg", named("normalbg", BLACK));
        c.set("plSel", named("selectedbg", [0, 0, 0xc6]));
        // genex.bmp has the colours of Winamp's general windows at fixed pixels. (some have a
        // dot in its place) Without it the playlist's stand in.
        let gx = genex.filter(|g| g.w >= 77);
        for (name, x, or) in [
            ("itemBg", 48, "plBg"),
            ("itemFg", 50, "plNormal"),
            ("winBg", 52, "plBg"),
            ("btnText", 54, "plNormal"),
            ("winText", 56, "plNormal"),
            ("divider", 58, "plNormal"),
            ("selBg", 60, "plSel"),
            ("headBg", 62, "plBg"),
            ("headText", 64, "plNormal"),
            ("scrollFg", 74, "plNormal"),
            ("scrollBg", 76, "plBg"),
        ] {
            c.set(name, gx.map_or(c[or], |g| g.at(x, 0)));
        }
        // A skin's button text is meant for its own button picture.
        let head = c["headBg"];
        if contrast(c["btnText"], head) < 3. {
            let other = [c["headText"], WHITE, BLACK];
            let found = other.into_iter().find(|t| contrast(*t, head) >= 4.5);
            c.set("btnText", found.unwrap_or(c["headText"]));
        }
        c.tab_on();
        // A playlist in its background's colour can't be read.
        let seen = |c: Rgb, bg: Rgb| {
            if contrast(c, bg) >= 3. {
                c
            } else {
                toned(c, bg, 4.5)
            }
        };
        let (bg, sel) = (c["plBg"], c["plSel"]);
        c.set("plNormal", seen(c["plNormal"], bg));
        c.set("plCurrent", seen(c["plCurrent"], bg));
        c.set("plSelText", seen(c["plNormal"], sel));
        c.set("plSelCur", seen(c["plCurrent"], sel));
        c
    }
    /// The search tab you're on: in the selection's colour, or in the buttons' colours turned
    /// round when that is too close to the other tabs' own.
    pub fn tab_on(&mut self) {
        let head = self["headBg"];
        let bg = if contrast(self["selBg"], head) >= 1.25 {
            self["selBg"]
        } else {
            self["btnText"]
        };
        let text = [self["itemFg"], head, WHITE, BLACK]
            .into_iter()
            .find(|t| contrast(*t, bg) >= 3.);
        self.set("tabOnBg", bg);
        self.set("tabOnText", text.unwrap_or(self["itemFg"]));
    }
    /// The colours the windows need besides the skin's own: text that can be read on each
    /// background, and the light and dark edges of a raised or sunken box.
    pub fn windows(&mut self, face: Faces) {
        let col = self.clone();
        let (item, win) = (col["itemBg"], col["winBg"]);
        let mut o = |name: &'static str, c: Rgb| {
            self.set(name, c);
            c
        };
        let item_fg = o(
            "itemFg",
            readable(item, 3., &[col["itemFg"], col["plNormal"], col["winText"]]),
        );
        let win_text = o(
            "winText",
            readable(win, 3.5, &[col["winText"], col["itemFg"], col["btnText"]]),
        );
        o(
            "winDim",
            readable(win, 3., &[mix(win_text, win, 0.3), win_text]),
        );
        let item_dim = o(
            "itemDim",
            readable(item, 3., &[mix(item_fg, item, 0.35), item_fg]),
        );
        // A selection the colour of the list itself can't be seen.
        let sel = o(
            "selBg",
            if contrast(col["selBg"], item) >= 1.15 {
                col["selBg"]
            } else {
                mix(item, item_fg, 0.3)
            },
        );
        // The line under the mouse: as much of the selection's colour as leaves its words readable.
        let over = [0.42, 0.3, 0.2, 0.12]
            .map(|t| mix(item, sel, t))
            .into_iter()
            .find(|c| contrast(*c, item_fg) >= 3. && contrast(*c, item_dim) >= 2.6);
        o("hovBg", over.unwrap_or(mix(item, item_fg, 0.08)));
        o(
            "selText",
            readable(sel, 3.5, &[item_fg, col["plCurrent"], col["winText"]]),
        );
        o(
            "headText",
            readable(col["headBg"], 3.5, &[col["headText"], item_fg, win_text]),
        );
        // The song playing now: the playlist's colour for it, if it stands apart in this list.
        let now = [col["plCurrent"], col["text"], win_text]
            .into_iter()
            .find(|c| contrast(*c, item) >= 4. && apart(*c, item_fg) > 40);
        o("curText", now.unwrap_or(item_fg));
        let lcd = o("lcdBg", col["plBg"]);
        let lcd_text = o(
            "lcdText",
            readable(lcd, 3.5, &[col["plNormal"], col["text"], col["plCurrent"]]),
        );
        o(
            "lcdDim",
            readable(lcd, 3., &[mix(lcd_text, lcd, 0.35), lcd_text]),
        );
        o("lcdOn", readable(lcd, 4., &[col["plCurrent"], lcd_text]));
        let btn = o(
            "btnText",
            readable(face.up, 4., &[col["btnText"], col["headText"], win_text]),
        );
        o("btnDText", readable(face.down, 4., &[btn, col["btnText"]]));
        o(
            "btnOnText",
            readable(face.on, 4.5, &[col["plCurrent"], col["itemFg"], btn]),
        );
        o("btnBad", toned([0xc0, 0x20, 0x20], face.up, 4.));
        o("edgeLight", mix(win, WHITE, 0.28));
        o("edgeDark", mix(win, BLACK, 0.55));
        o("headLight", mix(col["headBg"], WHITE, 0.3));
        o("headDark", mix(col["headBg"], BLACK, 0.5));
        for ([list, playlist, selected], c) in SERVICES {
            o(list, toned(c, item, 3.5));
            o(playlist, toned(c, col["plBg"], 3.5));
            o(selected, toned(c, sel, 3.5));
        }
    }
}
