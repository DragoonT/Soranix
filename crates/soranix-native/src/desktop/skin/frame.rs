//! The frame of the other windows for a skin without gen.bmp, made from the playlist's own as
//! skin authors make theirs: the playlist without its buttons and its scrollbar.
use super::{
    colors::{readable, BLACK, WHITE},
    picture::{apart, contrast, middle, mix, Pic, Rgb},
    windows::boxed,
};

pub type At<'a> = &'a dyn Fn(i32, i32) -> Rgb;

/// Where the resize grip starts, which rows make the bottom, and which stretch goes under the
/// title: the plain tile, or the title piece when that continues the corner's line.
#[derive(Debug, PartialEq)]
pub struct Plan {
    pub grip: i32,
    pub rows: Vec<i32>,
    pub title_under: bool,
}
pub fn plan(at: At) -> Plan {
    let near = |a, b| apart(a, b) <= 40;
    let grip = (14..38)
        .find(|y| (256..276).any(|x| !near(at(x, 72 + y), at(x, 72 + 13))))
        .unwrap_or(38);
    let off = |x0: i32| -> i32 {
        (14..20)
            .map(|y| {
                let (a, b) = (at(24, y), at(x0, y));
                (0..3)
                    .map(|k| (a[k] as i32 - b[k] as i32).abs())
                    .sum::<i32>()
            })
            .sum()
    };
    // (a title piece with a drawing that hangs under the bar would be repeated along the window)
    let drawn = |x0: i32| {
        (14..20)
            .flat_map(|y| (1..100).map(move |x| (x, y)))
            .filter(|(x, y)| !near(at(x0 + x, *y), at(x0 + x - 1, *y)))
            .count()
    };
    Plan {
        grip,
        rows: (0..5).chain(grip..38).collect(),
        title_under: off(26) < off(127) && drawn(26) < 40,
    }
}
/// A calm bottom, for a tile that can't be repeated along a window.
#[derive(Debug, PartialEq)]
pub struct Calm {
    /// The rows are the left side's, turned.
    pub side: bool,
    /// The tile was never drawn at all.
    pub odd: bool,
    pub band: Rgb,
    pub rows: Vec<Rgb>,
}
fn side_bottom(at: At) -> Calm {
    let rows: Vec<Rgb> = (0..12)
        .map(|i| middle(&(0..29).map(|y| at(11 - i, 42 + y)).collect::<Vec<_>>()))
        .collect();
    Calm {
        side: true,
        odd: false,
        band: middle(&rows),
        rows,
    }
}
/// Some skins have a drawing in the bottom's stretch tile, meant for one place in a wide
/// playlist. `None`: a plain tile, or a small pattern made to repeat.
pub fn calm(at: At) -> Option<Calm> {
    let off = |a, b| apart(a, b) > 24;
    let tile: Vec<Vec<Rgb>> = (0..38)
        .map(|y| (0..25).map(|x| at(179 + x, y)).collect())
        .collect();
    let mids: Vec<Rgb> = tile.iter().map(|r| middle(r)).collect();
    let odd: Vec<usize> = tile
        .iter()
        .zip(&mids)
        .map(|(r, m)| r.iter().filter(|c| off(**c, *m)).count())
        .collect();
    if odd.iter().filter(|n| **n > 3).count() < 10 {
        return None;
    }
    for s in 1..=8 {
        let n = tile
            .iter()
            .flat_map(|r| r.iter().zip(&r[s..]))
            .filter(|(a, b)| off(**a, **b))
            .count();
        if (n as f64) < 38. * 25. * 0.03 {
            return None;
        }
    }
    // The band: the colour most of it has.
    let mut count: Vec<(Rgb, Vec<Rgb>)> = vec![];
    for c in tile[4..34].iter().flatten() {
        let k = c.map(|v| v >> 3);
        match count.iter_mut().find(|e| e.0 == k) {
            Some(e) => e.1.push(*c),
            None => count.push((k, vec![*c])),
        }
    }
    count.sort_by_key(|e| std::cmp::Reverse(e.1.len()));
    let band = middle(&count[0].1);
    if odd[..4].iter().any(|n| *n > 12) {
        return Some(Calm {
            band,
            ..side_bottom(at)
        });
    }
    let plain = |y: usize| if odd[y] <= 12 { mids[y] } else { band };
    Some(Calm {
        side: false,
        odd: false,
        band,
        rows: (0..4)
            .map(plain)
            .chain([band; 8])
            .chain((34..38).map(plain))
            .collect(),
    })
}
/// The bottom's stretch shows only in a playlist wider than Winamp's own, so many authors never
/// drew it: it has nothing to do with the pieces it goes between.
pub fn tile_odd(at: At) -> bool {
    let (mut l, mut r) = (0, 0);
    let few = |x: i32, y: i32| middle(&(x..x + 4).map(|x| at(x, 72 + y)).collect::<Vec<_>>());
    for y in 4..34 {
        let t = middle(&(0..25).map(|x| at(179 + x, y)).collect::<Vec<_>>());
        l += apart(t, few(121, y));
        r += apart(t, few(126, y));
    }
    l.min(r) as f64 / 30. > 48.
}

pub type Pieces = Vec<(&'static str, Pic)>;

/// Look inside the bevel so a plain frame edge or a horizontal stripe does not count as a mark.
pub fn has_close_mark(at: At, min_contrast: f64) -> bool {
    (2..8)
        .filter(|&y| (2..7).any(|x| contrast(at(x, y), at(x + 1, y)) >= min_contrast))
        .count()
        >= 3
}

/// A close button for a bare title corner.
pub fn close_fallback(pic: &Pic, (left, top): (i32, i32), ground: Rgb) -> Option<(Pic, Pic)> {
    let at = |x, y| {
        let (x, y) = (left + x, top + y);
        mix(ground, pic.at(x, y), f64::from(pic.solid(x, y)) / 255.)
    };
    if has_close_mark(&at, 2.) {
        return None;
    }
    let bar = at(4, 4);
    Some((close_button(bar, false), close_button(bar, true)))
}

pub fn close_button(face: Rgb, down: bool) -> Pic {
    let mut pic = boxed(9, 9, face, down, &[]);
    let ink = readable(pic.at(4, 2), 4.5, &[]);
    for i in 2..7 {
        pic.set(i, i, ink);
        pic.set(8 - i, i, ink);
    }
    pic
}

/// The frame's pieces by their names in Electron, and how high its bottom is.
pub fn from_playlist(p: &Pic) -> Option<(Pieces, i32)> {
    if !p.reaches(276, 110) {
        return None;
    }
    let at = |x, y| p.at(x, y);
    let Plan {
        grip,
        rows,
        title_under,
    } = plan(&at);
    let draw = |w, h, f: &dyn Fn(&mut Pic)| {
        let mut g = Pic::new(w, h);
        f(&mut g);
        g
    };
    let stretch_row = |g: &mut Pic, y: i32, dy: i32, w: i32| {
        for x in (0..w).step_by(25) {
            g.put(p, 179, y, 25.min(w - x), 1, x, dy)
        }
    };
    // 20 columns of a right edge without the scrollbar's 8.
    let no_scroll = |g: &mut Pic, sx: i32, sy: i32, h: i32, dx: i32, dy: i32| {
        g.put(p, sx, sy, 5, h, dx, dy);
        g.put(p, sx + 13, sy, 7, h, dx + 5, dy);
    };
    let (w, under) = if title_under { (100, 26) } else { (25, 127) };
    let left = |y0: i32| p.part(0, y0, 25, 20);
    let fill = |y0: i32| {
        draw(w, 20, &|g| {
            for x in (0..w).step_by(25) {
                g.put(p, 127, y0, 25, 14, x, 0)
            }
            g.put(p, under, y0 + 14, w, 6, 0, 14)
        })
    };
    let right = |y0: i32| {
        draw(25, 20, &|g| {
            g.put(p, 153, y0, 25, 14, 0, 0);
            g.put(p, under, y0 + 14, 8, 6, 0, 14);
            g.put(p, 153, y0 + 14, 5, 6, 8, 14);
            no_scroll(g, 158, y0 + 14, 6, 13, 14);
        })
    };
    let (f, fi) = (fill(0), fill(21));
    let mut out: Pieces = vec![
        ("gTL", left(0)),
        ("gTF", f.clone()),
        ("gTR", right(0)),
        ("gTLE", f.clone()),
        ("gTC", f.clone()),
        ("gTRE", f),
        ("gTLi", left(21)),
        ("gTFi", fi.clone()),
        ("gTRi", right(21)),
        ("gTLEi", fi.clone()),
        ("gTCi", fi.clone()),
        ("gTREi", fi),
        ("gL", p.part(0, 42, 12, 29)),
        ("gR", draw(12, 29, &|g| no_scroll(g, 31, 42, 29, 0, 0))),
        ("gClose", p.part(52, 42, 9, 9)),
    ];
    let quiet = if tile_odd(&at) {
        Some(Calm {
            odd: true,
            ..side_bottom(&at)
        })
    } else {
        calm(&at)
    };
    let high = match &quiet {
        Some(calm) => {
            let h = calm.rows.len() as i32;
            let bar = |g: &mut Pic| {
                for (i, c) in calm.rows.iter().enumerate() {
                    g.fill(0, i as i32, g.w, 1, *c)
                }
            };
            // How much of a side goes down on row i: all of it, and at the bottom's edge up to
            // the corner's diagonal.
            let up_to = |i: i32| {
                if calm.side || h - i <= 4 {
                    12.min(h - i)
                } else {
                    11
                }
            };
            let under = calm.rows[calm.rows.len() - 5];
            let to = if contrast(under, WHITE) > 3. {
                WHITE
            } else {
                BLACK
            };
            let hatch = mix(under, to, 0.65);
            out.push(("gB", draw(25, h, &|g| bar(g))));
            out.push((
                "gBL",
                draw(31, h, &|g| {
                    bar(g);
                    for i in 0..h {
                        g.put(p, 0, 42 + i % 29, up_to(i), 1, 0, i)
                    }
                }),
            ));
            out.push((
                "gBR",
                draw(35, h, &|g| {
                    bar(g);
                    for i in 0..h {
                        for k in 0..up_to(i).min(if calm.side { 7 } else { 12 }) {
                            let from = if k < 7 { 50 - k } else { 42 - k };
                            g.put(p, from, 42 + i % 29, 1, 1, 34 - k, i)
                        }
                    }
                    for d in [2, 5, 8] {
                        for k in 0..=d {
                            g.fill(32 - k, h - 3 - d + k, 1, 1, hatch)
                        }
                    }
                }),
            ));
            // A wide playlist: its bottom goes on in the colours of the piece before.
            if calm.odd {
                let piece = draw(25, 38, &|g| {
                    for x in 0..25 {
                        g.put(p, 124, 72, 1, 38, x, 0)
                    }
                });
                out.push(("plB", piece));
            }
            h
        }
        None => {
            let h = rows.len() as i32;
            let each = |g: &mut Pic, w: i32, f: &dyn Fn(&mut Pic, i32, i32)| {
                for (i, y) in rows.iter().enumerate() {
                    stretch_row(g, *y, i as i32, w);
                    f(g, *y, i as i32)
                }
            };
            out.push(("gB", draw(25, h, &|g| each(g, 25, &|_, _, _| {}))));
            out.push((
                "gBL",
                draw(31, h, &|g| {
                    each(g, 31, &|g, y, i| {
                        g.put(p, 0, 72 + y, 11, 1, 0, i);
                        if y >= 34 {
                            g.put(p, 11, 72 + y, 20, 1, 11, i)
                        }
                    })
                }),
            ));
            out.push((
                "gBR",
                draw(35, h, &|g| {
                    each(g, 35, &|g, y, i| {
                        if y >= 34 {
                            g.put(p, 241, 72 + y, 15, 1, 0, i)
                        }
                        if y >= grip {
                            // The grip's corner as drawn.
                            g.put(p, 256, 72 + y, 20, 1, 15, i)
                        } else {
                            // Above it: the line's corner, then the right edge.
                            g.put(p, 256, 72 + y, 5, 1, 23, i);
                            g.put(p, 44, 42 + y % 29, 7, 1, 28, i)
                        }
                    })
                }),
            ));
            h
        }
    };
    Some((out, high))
}
/// The same pieces out of a skin's own gen.bmp. `None`: it has none that can be used.
pub fn from_gen(g: &Pic) -> Option<(Pieces, i32)> {
    if !g.reaches(155, 86) {
        return None;
    }
    let mut out: Pieces = vec![];
    for (name, x, y, w, h) in [
        ("gTL", 0, 0, 25, 20),
        ("gTLE", 26, 0, 25, 20),
        ("gTC", 52, 0, 25, 20),
        ("gTRE", 78, 0, 25, 20),
        ("gTF", 104, 0, 25, 20),
        ("gTR", 130, 0, 25, 20),
        ("gTLi", 0, 21, 25, 20),
        ("gTLEi", 26, 21, 25, 20),
        ("gTCi", 52, 21, 25, 20),
        ("gTREi", 78, 21, 25, 20),
        ("gTFi", 104, 21, 25, 20),
        ("gTRi", 130, 21, 25, 20),
        ("gBL", 0, 42, 125, 14),
        ("gBR", 0, 57, 125, 14),
        ("gB", 127, 72, 25, 14),
        ("gL", 127, 42, 11, 29),
        ("gR", 139, 42, 8, 29),
        ("gClose", 148, 42, 9, 9),
    ] {
        if let Some(pic) = g.cut(x, y, w, h) {
            out.push((name, pic))
        }
    }
    Some((out, 14))
}
