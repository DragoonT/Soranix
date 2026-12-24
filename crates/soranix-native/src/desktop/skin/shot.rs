//! The picture of a skin in the skin chooser (Electron: skinShotDraw): its player, equalizer and
//! playlist from its own pictures, at Winamp's positions, twice as big.
use super::{
    colors,
    parts::{has_letters, painted_at, rects, regions, spell},
    picture::{round, Pic},
    read::Skin,
};

const W: i32 = 275;
const LIST: i32 = 145;

/// Every pixel four times: the size the skin browser shows it in.
pub fn twice(p: &Pic) -> Pic {
    let mut out = Pic::new(p.w * 2, p.h * 2);
    for (y, x) in (0..out.h).flat_map(|y| (0..out.w).map(move |x| (y, x))) {
        let i = ((y / 2 * p.w + x / 2) * 4) as usize;
        let o = ((y * out.w + x) * 4) as usize;
        out.px[o..o + 4].copy_from_slice(&p.px[i..i + 4])
    }
    out
}
/// At its own size.
pub fn shot(s: &Skin) -> Pic {
    let mut out = Pic::new(W, 116 + 116 + LIST);
    let polys = regions(&s.text("region.txt"));
    let mut window = |top: i32, cut: &str, h: i32, draw: &dyn Fn(&mut Pic)| {
        let mut p = Pic::new(W, h);
        draw(&mut p);
        let whole = vec![[0, 0, W, h]];
        let shape = polys.get(cut).and_then(|p| rects(p, W, 116));
        for [x, y, w, h] in shape.unwrap_or(whole) {
            out.put(&p, x, y, w, h, x, top + y)
        }
    };
    let put = |g: &mut Pic, k: &str, sx, sy, w, h, x, y| {
        if let Some(p) = s.pic(k) {
            g.put(p, sx, sy, w, h, x, y)
        }
    };
    let text = s.pic("text").filter(|t| has_letters(Some(t)));
    let write = |g: &mut Pic, t: &str, x: i32, y: i32, w: i32| {
        let Some(tx) = text else { return };
        if painted_at(text, s.pic("main"), x, y, w) {
            for i in (0..w).step_by(5) {
                g.put(tx, 150, 0, 5.min(w - i), 6, x + i, y)
            }
        }
        let at = spell(t).unwrap_or_default();
        for (i, (cx, cy)) in at.iter().take((w / 5) as usize).enumerate() {
            g.put(tx, cx * 5, cy * 6, 5, 6, x + i as i32 * 5, y)
        }
    };
    window(0, "normal", 116, &|g| {
        put(g, "main", 0, 0, W, 116, 0, 0);
        put(g, "titlebar", 27, 0, W, 14, 0, 0);
        put(g, "titlebar", 304, 0, 8, 43, 10, 22);
        put(g, "playpaus", 0, 0, 9, 9, 26, 28);
        let digits = if s.pic("nums_ex").is_some() {
            "nums_ex"
        } else {
            "numbers"
        };
        for (d, x) in [48, 60, 78, 90].into_iter().enumerate() {
            put(g, digits, d as i32 * 9, 0, 9, 13, x, 26)
        }
        write(g, "1. Some Artist - First song", 111, 27, 154);
        write(g, "320", 111, 43, 15);
        write(g, "44", 156, 43, 10);
        put(g, "monoster", 29, 12, 27, 12, 212, 41);
        put(g, "monoster", 0, 0, 29, 12, 239, 41);
        put(g, "volume", 0, 15 * 21, 68, 13, 107, 57);
        put(g, "volume", 15, 422, 14, 11, 107 + 40, 58);
        put(g, "balance", 9, 0, 38, 13, 177, 57);
        put(g, "balance", 15, 422, 14, 11, 177 + 12, 58);
        put(g, "shufrep", 0, 73, 23, 12, 219, 58);
        put(g, "shufrep", 23, 73, 23, 12, 242, 58);
        put(g, "posbar", 0, 0, 248, 10, 16, 72);
        put(g, "posbar", 248, 0, 29, 10, 16 + 70, 72);
        for x in [0, 23, 46, 69] {
            put(g, "cbuttons", x, 0, 23, 18, 16 + x, 88)
        }
        put(g, "cbuttons", 92, 0, 22, 18, 108, 88);
        put(g, "cbuttons", 114, 0, 22, 16, 136, 89);
        put(g, "shufrep", 28, 0, 47, 15, 164, 89);
        put(g, "shufrep", 0, 0, 28, 15, 210, 89);
    });
    if let Some(eq) = s.pic("eqmain") {
        window(116, "equalizer", 116, &|g| {
            let mut e = |sx, sy, w, h, x, y| g.put(eq, sx, sy, w, h, x, y);
            e(0, 0, W, 116, 0, 0);
            e(0, 134, W, 14, 0, 0);
            e(69, 119, 26, 12, 14, 18);
            e(36, 119, 32, 12, 40, 18);
            e(224, 164, 44, 12, 217, 18);
            // The preamp, then the ten bands.
            let v = [0.5, 0.72, 0.8, 0.7, 0.55, 0.45, 0.42, 0.5, 0.62, 0.74, 0.8];
            for (i, h) in v.into_iter().enumerate() {
                let n = round(h * 27.) as i32;
                let x = if i > 0 { 78 + 18 * (i as i32 - 1) } else { 21 };
                e(13 + n % 14 * 15, 164 + n / 14 * 65, 14, 63, x, 38);
                e(0, 164, 11, 11, x + 1, 39 + round((1. - h) * 50.) as i32);
            }
            if eq.h >= 313 {
                e(0, 294, 113, 19, 86, 17);
                for x in 0..113 {
                    let p = x as f64 / 112. * 9.;
                    let i = (p.floor() as usize).min(8);
                    let t = p - i as f64;
                    let h = v[i + 1] + (v[i + 2] - v[i + 1]) * t * t * (3. - 2. * t);
                    let y = round((1. - h) * 18.) as i32;
                    e(115, 294 + y, 1, 1, 86 + x, 17 + y)
                }
            }
        })
    }
    if let Some(p) = s.pic("pledit") {
        window(232, "", LIST, &|g| {
            let ini = colors::ini(&s.text("pledit.txt"));
            let color = |k: &str, or| ini.get(k).copied().unwrap_or(or);
            g.fill(12, 20, 243, LIST - 58, color("normalbg", colors::BLACK));
            g.fill(12, 49, 243, 13, color("selectedbg", [0, 0, 0xc6]));
            for y in (20..LIST - 38).step_by(29) {
                let h = 29.min(LIST - 38 - y);
                g.put(p, 0, 42, 12, h, 0, y);
                g.put(p, 31, 42, 20, h, 255, y)
            }
            for x in (25..250).step_by(25) {
                g.put(p, 127, 0, 25, 20, x, 0)
            }
            g.put(p, 0, 0, 25, 20, 0, 0);
            g.put(p, 26, 0, 100, 20, 87, 0);
            g.put(p, 153, 0, 25, 20, 250, 0);
            g.put(p, 0, 72, 125, 38, 0, LIST - 38);
            g.put(p, 126, 72, 150, 38, 125, LIST - 38);
            g.put(p, 52, 53, 8, 18, 260, 24)
        })
    }
    out
}
