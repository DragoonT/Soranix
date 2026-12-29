//! The skins' tests, most of them the same as Soranix on Electron has (test\skin-*.test.js).
use super::{
    colors::{Colors, Faces},
    frame::{calm, plan, tile_odd},
    parts::{ink, painted, rects, regions, spell, title_tones, Rect},
    picture::contrast,
    read::{ramp, unzip, Files},
    windows::{box_from, lamp, letter_row},
    *,
};
use crate::desktop::queue::Track;

#[test]
fn skin_visibility_keeps_companion_scroll_thumbs_distinct_from_the_track() {
    use super::windows::{pieces, GENEX};

    for (track, dim, clear) in [
        ([33, 35, 63], [28, 30, 60], [135, 142, 180]),
        ([230, 220, 197], [217, 208, 185], [90, 78, 57]),
    ] {
        let mut colors = Colors::default();
        colors.set("scrollBg", track);
        for face in [dim, clear] {
            let mut genex = Pic::new(112, 59);
            genex.fill(0, 0, genex.w, genex.h, face);
            let pics = pieces(&|key| (key == "genex").then(|| genex.clone()), &colors, false).pics;
            for (name, [_, _, w, h]) in GENEX.into_iter().filter(|(name, _)| name.starts_with("th")) {
                let thumb = &pics[name];
                let upright = name.starts_with("thV");
                let side = if upright { thumb.at(0, 5) } else { thumb.at(5, 0) };
                assert!(contrast(side, track) >= 3., "{name}: {side:?} on {track:?}");
                assert_eq!(thumb.at(w / 2, h / 2), face);
                if face == clear {
                    assert!(thumb.px.chunks_exact(4).all(|p| p[..3] == face));
                }
            }
        }
    }
}

/// Every window in the skins of a folder, to look at: `SORANIX_SKINS=<folder>
/// SORANIX_PICTURES=<folder>`, and `SORANIX_ONLY=<part of a name>`.
#[test]
#[ignore = "writes pictures"]
fn windows_as_pictures() {
    gtk::init().unwrap();
    gstreamer::init().unwrap();
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let only = env("SORANIX_ONLY");
    let mut files: Vec<_> = std::fs::read_dir(env("SORANIX_SKINS"))
        .unwrap()
        .flatten()
        .collect();
    files.sort_by_key(|f| f.file_name());
    for file in files {
        let name = file.file_name().to_string_lossy().into_owned();
        if !only.split('|').any(|o| name.contains(o)) {
            continue;
        }
        let mut p = Player::for_tests();
        p.classic = false;
        p.art = dress(&std::fs::read(file.path()).unwrap(), true).unwrap();
        p.gains = [3., 12., 9., 6., 3., 0., -3., -6., -9., -12., 5.];
        (p.vol, p.balance, p.enabled, p.kbps, p.khz) = (0.7, -0.4, true, 320, 44);
        (p.eq_visible, p.list_visible) = (true, false);
        let song = Track {
            title: "Song".into(),
            artist: "Some Artist".into(),
            dur: 225_000,
            ..Track::empty()
        };
        p.queue.replace(vec![song.clone(), song]);
        p.queue.select(0);
        p.seek = Some(0.4);
        let sheet = cairo::ImageSurface::create(cairo::Format::Rgb24, 1400, 1130).unwrap();
        let c = cairo::Context::new(&sheet).unwrap();
        c.set_source_rgb(0.5, 0.5, 0.5);
        let _ = c.paint();
        let at = |x: i32, y: i32, f: &dyn Fn(&cairo::Context)| {
            let _ = c.save();
            c.translate(x as f64, y as f64);
            f(&c);
            let _ = c.restore();
        };
        for (n, front) in [(0, true), (1, false)] {
            let seen = Seen {
                front,
                on_top: front,
                double: true,
                picked: 225_000,
                list_total: None,
                rolled: false,
            };
            let (x, up) = (
                n * 560,
                Seen {
                    rolled: true,
                    ..seen
                },
            );
            at(x, 0, &|c| p.draw(c, seen));
            at(x, 240, &|c| equalizer(&p, c, seen));
            at(x, 480, &|c| playlist(&p, c, 275 + n * 77, 60, seen));
            at(x, 690, &|c| equalizer(&p, c, up));
            at(x, 725, &|c| playlist(&p, c, 275, 60, up));
            at(x, 795, &|c| {
                paint::frame(&p, c, "SORANIX LIBRARY", (540, 160), front, false);
                c.translate(20., 40.);
                paint::button(&p, c, (120, 26), [false, n == 1, false]);
                c.translate(130., 0.);
                paint::button(&p, c, (120, 26), [true, false, false]);
                c.translate(180., 0.);
                paint::scrollbar(&p, c, (14, 100), (24, 70), true, true, Hold::None);
            });
            at(x, 965, &|c| {
                c.scale(2., 2.);
                paint::frame(&p, c, "UP NEXT 2", (275, 80), front, true);
            });
        }
        p.shaded = true;
        for (n, front) in [(0, true), (1, false)] {
            at(n * 560, 760, &|c| {
                p.draw(
                    c,
                    Seen {
                        front,
                        ..Default::default()
                    },
                )
            })
        }
        for k in 0..5 {
            if p.art.look.strips[k] {
                for row in 0..STRIPS[k].rows.len() {
                    at(1250, k as i32 * 160 + row as i32 * 36, &|c| {
                        c.scale(2., 2.);
                        paint::strip(&p, c, k, row, row == 1)
                    })
                }
            }
        }
        drop(c);
        let all = gtk::gdk::pixbuf_get_from_surface(&sheet, 0, 0, 1400, 1130).unwrap();
        let to = std::path::Path::new(&env("SORANIX_PICTURES")).join(format!("{name}.png"));
        all.savev(to, "png", &[]).unwrap()
    }
}

/// A file for the small ZIP writer below. `bad`: its bytes are damaged.
#[derive(Clone, Default)]
struct F {
    name: String,
    data: Vec<u8>,
    store: bool,
    locked: bool,
    bad: bool,
}
fn f(name: &str, data: impl Into<Vec<u8>>) -> F {
    F {
        name: name.into(),
        data: data.into(),
        ..F::default()
    }
}
/// `list`: with the list at the end; `front`: so many other bytes before it.
fn zip(files: &[F], list: bool, front: usize) -> Vec<u8> {
    use std::io::Write;
    let w16 = |b: &mut [u8], at: usize, v: usize| {
        b[at..at + 2].copy_from_slice(&(v as u16).to_le_bytes())
    };
    let w32 = |b: &mut [u8], at: usize, v: usize| {
        b[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes())
    };
    let (mut out, mut dir) = (vec![65; front], vec![]);
    for f in files {
        let mut raw = f.data.clone();
        if !f.store {
            let mut to = flate2::write::DeflateEncoder::new(vec![], Default::default());
            to.write_all(&f.data).unwrap();
            raw = to.finish().unwrap()
        }
        if f.bad {
            raw.fill(0xff)
        }
        let method = if f.store { 0 } else { 8 };
        let (mut h, mut c) = ([0; 30], [0; 46]);
        w32(&mut h, 0, 0x04034b50);
        w32(&mut c, 0, 0x02014b50);
        // (in the list everything is two bytes further on)
        for (b, more) in [(&mut h[..], 0), (&mut c[..], 2)] {
            w16(b, 6 + more, f.locked as usize);
            w16(b, 8 + more, method);
            w32(b, 18 + more, raw.len());
            w32(b, 22 + more, f.data.len());
            w16(b, 26 + more, f.name.len())
        }
        w32(&mut c, 42, out.len() - front);
        dir.extend(c);
        dir.extend(f.name.as_bytes());
        out.extend(h);
        out.extend(f.name.as_bytes());
        out.extend(raw)
    }
    if list {
        let mut e = [0; 22];
        w32(&mut e, 0, 0x06054b50);
        w16(&mut e, 10, files.len());
        w32(&mut e, 12, dir.len());
        w32(&mut e, 16, out.len() - front);
        out.extend(dir);
        out.extend(e)
    }
    out
}
fn bmp(c: &str) -> String {
    c.repeat(3000)
}
fn skin_files(dir: &str, c: &str) -> Vec<F> {
    let names = ["main", "titlebar", "cbuttons", "pledit"];
    names.map(|n| f(&format!("{dir}{n}.bmp"), bmp(c))).to_vec()
}
fn open(files: &[F]) -> Result<Files, String> {
    unzip(&zip(files, true, 0), &|_| true)
}
fn file(files: &Files, name: &str) -> Option<String> {
    let f = files.iter().find(|f| f.0 == name)?;
    Some(String::from_utf8_lossy(&f.1).into_owned())
}

#[test]
fn reader_takes_names_in_any_case_stored_or_deflated() {
    let mut all = skin_files("", "x");
    all[0] = F {
        store: true,
        ..f("MAIN.BMP", bmp("m"))
    };
    let got = open(&all).unwrap();
    let mut names: Vec<&str> = got.iter().map(|f| f.0.as_str()).collect();
    names.sort();
    assert_eq!(
        names,
        ["cbuttons.bmp", "main.bmp", "pledit.bmp", "titlebar.bmp"]
    );
    assert_eq!(file(&got, "main.bmp"), Some(bmp("m")));
    assert_eq!(file(&got, "pledit.bmp"), Some(bmp("x")));
}
#[test]
fn reader_loses_only_the_damaged_file() {
    let mut all = skin_files("", "x");
    all.push(F {
        bad: true,
        ..f("gen.bmp", bmp("g"))
    });
    let got = open(&all).unwrap();
    assert!(file(&got, "main.bmp").is_some() && file(&got, "pledit.bmp").is_some());
    assert!(file(&got, "gen.bmp").is_none());
}
#[test]
fn reader_works_without_the_list_or_with_something_in_front() {
    for (list, front) in [(false, 0), (true, 100)] {
        let got = unzip(&zip(&skin_files("", "x"), list, front), &|_| true).unwrap();
        assert_eq!(file(&got, "titlebar.bmp"), Some(bmp("x")))
    }
}
#[test]
fn reader_picks_the_most_complete_folder() {
    let mut all = skin_files("small/", "s")[..2].to_vec();
    all.extend(skin_files("Full/", "f"));
    all.push(f("small/gen.bmp", "other skin"));
    all.push(f("cursors/normal.cur", "cur"));
    all.push(f("__MACOSX/Full/._main.bmp", "mac"));
    all.push(f("Full/._main.bmp", "mac"));
    let got = open(&all).unwrap();
    assert_eq!(file(&got, "main.bmp"), Some(bmp("f")));
    assert_eq!(file(&got, "normal.cur").as_deref(), Some("cur"));
    assert!(file(&got, "gen.bmp").is_none(), "not a mix of two skins");
    assert!(file(&got, "._main.bmp").is_none());
}
#[test]
fn reader_opens_a_skin_inside_a_zip() {
    let inner = zip(&skin_files("", "i"), true, 0);
    let got = open(&[f("readme.txt", "hello"), f("My skin.wsz", inner)]).unwrap();
    assert_eq!(file(&got, "main.bmp"), Some(bmp("i")));
}
#[test]
fn reader_says_why_a_file_cannot_be_worn() {
    let mut locked = skin_files("", "x");
    locked.iter_mut().for_each(|f| f.locked = true);
    assert!(open(&locked).unwrap_err().contains("password"));
    let words = unzip(b"just some words, more than a few of them", &|_| true);
    assert!(words.unwrap_err().contains("Not a ZIP"));
    assert!(open(&[f("a.txt", "a")]).unwrap().is_empty());
    let why = |files: &[F]| check(&zip(files, true, 0)).unwrap_err();
    assert!(why(&[f("a.txt", "a")]).contains("no main.bmp"));
    assert!(why(&locked).contains("password"));
    assert!(why(&[f("skin.xml", "<container id=\"main\"/>")]).contains("no player"));
}
#[test]
fn pledit_txt_as_people_wrote_it() {
    let o = colors::ini("[Text]\r\nNormal=\"#00FFFF\"\r\nCurrent=#5o5o5o\rNormalBG = 086166 ; dark\nSelectedBG=#00000\nmbFG=#FFF\nFont=Arial");
    let at = |k: &str| o.get(k).copied();
    assert_eq!(at("normal"), Some([0, 255, 255]));
    assert_eq!(at("current"), Some([0x50; 3]));
    assert_eq!(at("normalbg"), Some([8, 0x61, 0x66]));
    assert_eq!(at("selectedbg"), Some([0; 3]));
    assert_eq!(at("mbfg"), Some([255; 3]));
    assert_eq!(at("font"), None);
}
#[test]
fn viscolor_txt_with_tabs_notes_and_missing_lines() {
    let all: Vec<String> = (0..24)
        .map(|i| format!("{i},{i}\t{i} // colour {i}"))
        .collect();
    assert_eq!(colors::vis(&all.join("\r\n")).unwrap()[23], [23; 3]);
    let short = colors::vis(&all[..23].join("\n")).unwrap();
    assert_eq!(short[23], [22; 3], "the peaks like the last one");
    let own = colors::vis(&all[..19].join("\n")).unwrap();
    assert_eq!(own[20], [181, 189, 189], "Winamp's own");
    assert_eq!(
        colors::vis("300 1 2\n1 2 3\n4 5 6").unwrap()[0],
        [255, 1, 2]
    );
    assert!(colors::vis("no colours here").is_none());
}
#[test]
fn a_borrowed_picture_takes_the_metal_and_keeps_the_lights() {
    let px = |c: Rgb, to: Rgb| {
        let mut p = [c[0], c[1], c[2], 255];
        ramp(&mut p, [200; 3], to, None);
        [p[0], p[1], p[2]]
    };
    let metal = [180, 120, 60];
    assert_eq!(px([200; 3], metal), metal);
    assert_eq!(px([0; 3], metal), [0; 3]);
    assert_eq!(px([0, 230, 0], metal), [0, 230, 0]);
    assert!(
        px([0; 3], [20, 20, 30])[0] > 120,
        "dark words on dark metal become light"
    );
}
#[test]
fn a_bottom_that_was_never_drawn_is_noticed() {
    let odd = |tile: Rgb| {
        tile_odd(&|x, y| {
            if y < 38 && (179..204).contains(&x) {
                tile
            } else {
                [60, 60, 80]
            }
        })
    };
    assert!(odd([255; 3]));
    assert!(!odd([70, 70, 90]));
}

#[test]
fn the_search_tab_you_are_on() {
    let on = |head, text, sel, item| {
        let mut c = Colors::default();
        for (k, v) in [
            ("headBg", head),
            ("btnText", text),
            ("selBg", sel),
            ("itemFg", item),
        ] {
            c.set(k, v)
        }
        c.tab_on();
        (c["tabOnBg"], c["tabOnText"])
    };
    let blue = [0, 0, 0xc6];
    assert_eq!(on([0x20; 3], [0xe0; 3], blue, [255; 3]), (blue, [255; 3]));
    let green = [0, 224, 0];
    let (bg, text) = on([32; 3], green, [36; 3], green);
    assert_eq!(
        (bg, text),
        (green, [32; 3]),
        "the buttons' colours turned round"
    );
    assert!(contrast(bg, [32; 3]) >= 1.25);
    let yellow = [255, 255, 0];
    let (bg, text) = on([0; 3], [0xc0; 3], yellow, [255, 255, 0xe0]);
    assert_eq!(
        (bg, text),
        (yellow, [0; 3]),
        "another colour that can be read"
    );
}

/// A playlist's picture: black, with what is given drawn on it.
fn marked(marks: &HashMap<(i32, i32), Rgb>) -> impl Fn(i32, i32) -> Rgb + '_ {
    |x, y| marks.get(&(x, y)).copied().unwrap_or_default()
}
#[test]
fn a_made_frame_keeps_the_grip_whole() {
    let mut m = HashMap::new();
    for y in 24..=32 {
        for x in 275 - (y - 24)..=275 {
            m.insert((x, 72 + y), [240, 220, 0]);
        }
    }
    let p = plan(&marked(&m));
    assert_eq!(p.grip, 24);
    assert_eq!(p.rows, (0..5).chain(24..38).collect::<Vec<_>>());
    // Faint dithering is no grip.
    let faint = (14..30).map(|y| ((270, 72 + y), [if y % 2 == 1 { 30 } else { 0 }, 0, 30]));
    assert_eq!(plan(&marked(&faint.collect())).grip, 38);
    // One that starts high.
    assert_eq!(plan(&marked(&[((265, 86), [0, 200, 0])].into())).grip, 14);
}
#[test]
fn under_the_title_goes_what_continues_the_corner() {
    let (teal, grey) = ([24, 148, 148], [107, 123, 132]);
    let mut m = HashMap::new();
    for y in 14..20 {
        m.insert((24, y), teal);
        m.insert((26, y), teal);
        m.insert((127, y), grey);
    }
    assert!(
        plan(&marked(&m)).title_under,
        "the title piece, not the tile"
    );
    for y in 14..20 {
        m.insert((127, y), teal);
    }
    assert!(
        !plan(&marked(&m)).title_under,
        "the tile when it continues the corner as well"
    );
}
#[test]
fn a_playlist_without_the_empty_columns_after_275_gives_a_frame() {
    let mut p = Pic::new(276, 110);
    p.fill(0, 0, 276, 110, [60, 60, 80]);
    p.set(275, 92, [200; 3]);
    assert!(frame::from_playlist(&p).is_some());
    assert!(frame::from_playlist(&p.part(0, 0, 275, 110)).is_none());
}
#[test]
fn a_drawing_in_the_bottom_is_not_repeated() {
    let (n, line, fig, edge) = ([20, 20, 30], [150; 3], [40, 200, 250], [90, 90, 120]);
    let plain = |_: i32, y: i32| match y {
        1 => line,
        37 => edge,
        _ => n,
    };
    assert!(calm(&plain).is_none(), "a plain tile stays");
    assert!(
        calm(&|x, _| if x % 3 != 0 { n } else { fig }).is_none(),
        "stripes repeat"
    );
    let a = calm(&|x, y| {
        let there = (183..195).contains(&x) && y > 5 && y < 32;
        if there {
            fig
        } else {
            plain(x, y)
        }
    })
    .unwrap();
    assert!(!a.side && a.band == n);
    assert!(
        !a.rows.iter().any(|r| r[2] == 250),
        "nothing of the figure is left"
    );
    assert_eq!((a.rows[1], *a.rows.last().unwrap()), (line, edge));
    let b = calm(&|x, y| {
        if x < 12 && y >= 42 {
            [x as u8 * 10, 0, 0]
        } else {
            [((x * 37 + y * 11) % 256) as u8, ((x * 91) % 256) as u8, 60]
        }
    })
    .unwrap();
    assert!(b.side, "a picture to the top: the side, turned");
    assert_eq!((b.rows[0], *b.rows.last().unwrap()), ([110, 0, 0], [0; 3]));
}

#[test]
fn where_each_letter_is() {
    let at = |t: &str| spell(t).unwrap();
    assert_eq!(at("Az 09"), [(0, 0), (25, 0), (30, 0), (0, 1), (9, 1)]);
    assert_eq!(at("å?*"), [(0, 2), (3, 2), (4, 2)]);
    assert_eq!(
        at("Beyoncé"),
        at("Beyonce"),
        "an accent it has no letter for is left out"
    );
    assert!(
        spell("宿命").is_none() && spell("Кино").is_none(),
        "Soranix writes those"
    );
}
#[test]
fn region_txt_in_every_way_skins_write_it() {
    let one = vec![vec![(0, 0), (275, 0), (275, 116), (0, 116)]];
    for list in [
        "0,0 275,0 275,116 0,116",
        "0,0, 275,0, 275,116, 0,116",
        "0 0 275 0 275 116 0 116",
    ] {
        let text = format!("; a note\r\n[Normal]\r\nNumPoints=4\r\nPointList={list}\r\n");
        assert_eq!(regions(&text)["normal"], one, "{list}")
    }
    let two =
        regions("[Equalizer]\nNumPoints = 4, 4\nPointList = 0,0 10,0 10,5 0,5 20,0 30,0 30,5 20,5");
    assert_eq!(two["equalizer"].len(), 2);
    let notes = regions("[Normal]\n;NumPoints=4\n;PointList=0,0 1,0 1,1 0,1");
    assert!(notes.is_empty(), "a template with only notes is no shape");
}
#[test]
fn shapes_are_pieces_of_whole_pixels() {
    let of = |polys: &[&[(i32, i32)]]| {
        rects(
            &polys.iter().map(|p| p.to_vec()).collect::<Vec<_>>(),
            20,
            10,
        )
    };
    assert!(
        of(&[&[(0, 0), (20, 0), (20, 10), (0, 10)]]).is_none(),
        "nothing to cut"
    );
    assert!(
        of(&[&[(0, 0), (1, 0), (1, 1), (0, 1)]]).is_none(),
        "it would be gone"
    );
    let two: Vec<Rect> = vec![[0, 0, 8, 10], [12, 0, 8, 10]];
    let (left, right) = (
        &[(0, 0), (8, 0), (8, 10), (0, 10)],
        &[(12, 0), (20, 0), (20, 10), (12, 10)],
    );
    assert_eq!(of(&[left, right]), Some(two));
    let (a, b) = (
        &[(0, 0), (10, 0), (10, 10), (0, 10)],
        &[(5, 0), (15, 0), (15, 10), (5, 10)],
    );
    assert_eq!(
        of(&[a, b]),
        Some(vec![[0, 0, 15, 10]]),
        "pieces that overlap are one"
    );
    for [x, y, w, h] in of(&[&[(-5, -5), (40, -5), (10, 30)]]).unwrap() {
        assert!(x >= 0 && y >= 0 && x + w <= 20 && y + h <= 10)
    }
}
#[test]
fn a_shape_grows_with_its_window() {
    let s = shape(
        Some(&vec![[0, 0, 100, 116], [175, 0, 100, 58]]),
        (275, 116),
        (550, 232),
    )
    .unwrap();
    assert!(s.contains_point(199, 231) && !s.contains_point(200, 5));
    assert!(s.contains_point(350, 115) && !s.contains_point(350, 116));
    assert!(shape(None, (275, 116), (550, 232)).is_none());
}
#[test]
fn titles_can_be_read_lit_and_dim() {
    let c = |v: u32| Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
    let both = [255; 3];
    for (bar, bar0, pairs) in [
        (0x38375a, 0x2a2a40, vec![(c(0xffffff), c(0xa8a8b8))]),
        (0x5a68b6, 0x5a68b6, vec![(c(0x030303), c(0x030303))]),
        (0, 0, vec![(None, None), (None, None)]),
        (0xffffff, 0xececec, vec![(c(0x272727), c(0xf8f8f8))]),
        (0x808080, 0x808080, vec![(c(0x828282), c(0x7e7e7e))]),
    ] {
        let (bar, bar0) = (c(bar).unwrap(), c(bar0).unwrap());
        let (on, off) = title_tones(bar, bar0, &pairs, &[both, [0; 3]]);
        assert!(contrast(on, bar) >= 2.4, "{on:?} on {bar:?}");
        assert!(contrast(off, bar0) >= 1.55, "{off:?} on {bar0:?}");
        assert!(contrast(on, off) >= 1.2, "{on:?} / {off:?} on {bar:?}")
    }
    let own = (c(0xffffff), c(0xa8a8b8));
    let kept = title_tones(c(0x38375a).unwrap(), c(0x2a2a40).unwrap(), &[own], &[both]);
    assert_eq!(
        (Some(kept.0), Some(kept.1)),
        own,
        "the skin's own two are kept"
    );
}

#[test]
fn generated_companion_title_ink_reads_on_both_skin_bars() {
    let on = [208, 209, 212];
    let off = [62, 66, 78];
    let gen = drawn(155, 86, |_, y| if y < 21 { on } else { off });
    let mut colors = Colors::default();
    colors.set("plNormal", [132, 138, 146]);
    let tones = super::parts::titles(None, None, Some(&gen), &colors);
    for (tone, bar) in tones.into_iter().zip([on, off]) {
        let ink = tone.ink(false);
        assert!(contrast(ink, bar) >= 4.5, "{ink:?} on {bar:?}");
        assert_eq!(tone.ink(true), tone.ink);
    }
}

#[test]
fn skin_frame_titles_follow_playlist_when_gen_is_truncated() {
    let light = [232; 3];
    let dark = [12; 3];
    let playlist = drawn(276, 110, |_, _| light);
    let gen = drawn(129, 41, |_, _| dark);
    let skin = super::read::Skin {
        files: Vec::new(),
        pics: [("gen".into(), gen), ("pledit".into(), playlist)].into(),
    };
    let look = super::look::Look::of(&skin, true);
    assert!(look.from_list);
    for tone in look.titles {
        let ink = tone.ink(false);
        assert!(contrast(ink, light) >= 4.5, "{ink:?} on {light:?}");
    }
}

/// A picture out of a function.
fn drawn(w: i32, h: i32, f: impl Fn(i32, i32) -> Rgb) -> Pic {
    let mut p = Pic::new(w, h);
    for y in 0..h {
        for x in 0..w {
            p.set(x, y, f(x, y))
        }
    }
    p
}
#[test]
fn the_colour_of_a_titles_letters() {
    let p = drawn(40, 10, |x, y| {
        if (y * 40 + x) % 4 != 0 {
            [20, 20, 60]
        } else {
            [250, 240, 10]
        }
    });
    assert_eq!(ink(&p, &|_| [20, 20, 60]), Some([250, 240, 10]));
    assert_eq!(
        ink(&drawn(40, 10, |_, _| [0; 3]), &|_| [0; 3]),
        None,
        "an empty bar has none"
    );
}
#[test]
fn only_words_painted_on_a_flat_display_are_covered() {
    let (n, c) = ([0, 0, 47], [90, 220, 250]);
    let spot = |f: &dyn Fn(i32, i32) -> Rgb| painted(&drawn(154, 6, f), n);
    assert!(spot(&|x, _| if x % 5 < 2 { c } else { n }), "words");
    assert!(!spot(&|_, _| n), "a plain display");
    assert!(
        !spot(&|_, _| [250, 200, 160]),
        "another colour than the letters' background"
    );
    assert!(
        !spot(&|x, _| if x > 110 && x < 140 { c } else { n }),
        "a drawing in one colour"
    );
    let many = |x: i32, y: i32| {
        if x % 5 < 2 {
            [x as u8 + 60, y as u8 * 30, 90]
        } else {
            n
        }
    };
    assert!(!spot(&many), "a drawing in many");
}

fn dark() -> (Colors, Faces) {
    let mut c = Colors::default();
    for (k, v) in [
        ("itemBg", 0),
        ("itemFg", 0x00ff00),
        ("winBg", 0x38375a),
        ("winText", 0xffffff),
        ("btnText", 0),
        ("divider", 0x757497),
        ("selBg", 0x0000c6),
        ("headBg", 0x484878),
        ("headText", 0xffffff),
        ("plNormal", 0x00ff00),
        ("plCurrent", 0xffffff),
        ("plBg", 0),
        ("plSel", 0x0000c6),
        ("text", 0x00e000u32),
    ] {
        c.set(k, [(v >> 16) as u8, (v >> 8) as u8, v as u8])
    }
    let face = Faces {
        up: [0xbd, 0xce, 0xd6],
        down: [0x7b, 0x8c, 0x9c],
        on: [0x39, 0x39, 0xde],
    };
    (c, face)
}
#[test]
fn every_text_can_be_read() {
    let (paper, brown) = ([0xf7, 0xdb, 0xa9], [0x5a, 0x42, 0x18]);
    let mut light = dark().0;
    for (k, v) in [
        ("itemBg", paper),
        ("itemFg", brown),
        ("winBg", paper),
        ("winText", brown),
        ("selBg", [0xe6, 0xc7, 0x8c]),
        ("headBg", [0xbd, 0xb5, 0xa5]),
        ("plBg", paper),
        ("plNormal", brown),
        ("plCurrent", [0x84, 0x63, 0x3a]),
    ] {
        light.set(k, v)
    }
    let mut same = dark().0;
    same.0.values_mut().for_each(|c| *c = [0x80; 3]);
    let bronze = Faces {
        up: [0xbd, 0xb5, 0xa5],
        down: [0xa5, 0x9c, 0x8c],
        on: [0x73, 0x5a, 0x39],
    };
    let grey = Faces {
        up: [0x80; 3],
        down: [0x80; 3],
        on: [0x80; 3],
    };
    for (name, (mut o, face)) in [
        ("dark", dark()),
        ("light", (light, bronze)),
        ("same", (same, grey)),
    ] {
        o.windows(face);
        for (fg, bg, min) in [
            ("itemFg", o["itemBg"], 3.),
            ("itemDim", o["itemBg"], 3.),
            ("itemFg", o["hovBg"], 2.9),
            ("winText", o["winBg"], 4.5),
            ("winDim", o["winBg"], 4.5),
            ("selText", o["selBg"], 3.5),
            ("headText", o["headBg"], 3.5),
            ("curText", o["itemBg"], 3.),
            ("lcdText", o["lcdBg"], 3.5),
            ("lcdDim", o["lcdBg"], 4.5),
            ("lcdOn", o["lcdBg"], 4.5),
            ("btnText", face.up, 3.9),
            ("btnDim", face.up, 3.),
            ("btnDText", face.down, 3.9),
            ("btnOnText", face.on, 3.9),
            ("btnBad", face.up, 3.9),
        ] {
            assert!(o.0.contains_key(fg), "{fg}");
            assert!(
                contrast(o[fg], bg) >= min,
                "{name}: {fg} {:?} on {bg:?}",
                o[fg]
            )
        }
        assert!(
            contrast(o["selBg"], o["itemBg"]) >= 1.15,
            "{name}: the selection"
        );
        let services: Vec<_> = o.0.iter().filter(|c| c.0.starts_with("svc_")).collect();
        assert_eq!(services.len(), 11);
        for (k, c) in services {
            assert!(contrast(*c, o["itemBg"]) >= 3.4, "{name}: {k}")
        }
    }
}
#[test]
fn colours_that_can_be_read_stay() {
    let (own, face) = dark();
    let mut o = own.clone();
    o.windows(face);
    for k in ["itemFg", "winText", "selBg"] {
        assert_eq!(o[k], own[k], "{k}")
    }
    assert_eq!(o["svc_sp"], [0x2f, 0xd5, 0x2f]);
}

#[test]
fn skin_windows_text_is_readable_on_its_own_surface() {
    let ini = colors::ini("Normal=#189cff\nCurrent=#2589db\nNormalBG=#000000\nSelectedBG=#0000c6");
    let mut col = Colors::of(&ini, None, None, None);
    col.windows(Faces {
        up: [225; 3],
        down: [192; 3],
        on: [52; 3],
    });
    for (ink, ground) in [
        ("plSelText", "plSel"),
        ("plSelCur", "plSel"),
        ("selText", "selBg"),
        ("itemDim", "itemBg"),
    ] {
        assert!(contrast(col[ink], col[ground]) >= 4.5, "{ink} on {ground}");
    }

    // A light column header can have dark ink even when the sidebar has a dark ground.
    let (mut col, face) = dark();
    col.set("headBg", [240; 3]);
    col.set("headText", [32; 3]);
    col.windows(face);
    assert_eq!(col["headText"], [32; 3]);
    assert!(contrast(col["itemDim"], col["itemBg"]) >= 4.5);
    assert!(include_str!("../skin.css").contains("#sidebar #section {color:@itemDim@;}"));
    assert!(include_str!("../skin.css").contains("@define-color placeholder_text_color currentColor;"));
}

#[test]
fn skin_playlist_unselected_text_is_readable() {
    for (ground, ink, current, selection, kept) in [
        ("000000", "70665f", "6b6b6b", "333333", false),
        ("ffffff", "808080", "857d73", "cccccc", false),
        ("050505", "6ac8e5", "eaeaea", "666666", true),
    ] {
        let ini = colors::ini(&format!(
            "Normal=#{ink}\nCurrent=#{current}\nNormalBG=#{ground}\nSelectedBG=#{selection}"
        ));
        let col = Colors::of(&ini, None, None, None);
        for (role, key) in [("plNormal", "normal"), ("plCurrent", "current")] {
            assert!(contrast(col[role], col["plBg"]) >= 4.5, "{ground}: {role}");
            if kept {
                assert_eq!(col[role], ini[key]);
            }
        }
    }
}

#[test]
fn skin_hover_keeps_the_text_readable() {
    let (_, face) = dark();
    for (ground, foreground, selection) in [
        ([28; 3], [132; 3], [215; 3]),
        ([226; 3], [100; 3], [28; 3]),
    ] {
        let mut col = Colors::default();
        col.set("itemBg", ground);
        col.set("itemFg", foreground);
        col.set("selBg", selection);
        col.windows(face);
        assert_ne!(col["hovBg"], ground);
        for (hover, normal) in [("hovText", "itemFg"), ("hovDim", "itemDim")] {
            let ink = col.0.get(hover).copied().unwrap_or(col[normal]);
            assert!(contrast(ink, col["hovBg"]) >= 4.5, "{ground:?}: {normal}");
        }
    }
}

#[test]
fn skin_lyrics_timing_uses_stronger_ink_for_its_small_labels() {
    let (_, face) = dark();
    for (ground, ink) in [([0; 3], [130; 3]), ([255; 3], [110; 3])] {
        let mut col = Colors::default();
        col.set("plBg", ground);
        col.set("plNormal", ink);
        col.set("plCurrent", ink);
        col.windows(face);
        assert_eq!(col["lcdOn"], ink);
        assert!(contrast(col["timerText"], col["lcdBg"]) >= 7.0);
    }
    assert!(include_str!("../skin.css")
        .contains("#native #timer {background:@lcdBg@; color:@timerText@; font-weight:bold;"));
}

#[test]
fn skin_windows_keep_visible_close_art() {
    for (bar, ink) in [([30; 3], [230; 3]), ([230; 3], [30; 3])] {
        let mut corner = Pic::new(25, 20);
        corner.fill(0, 0, 25, 20, bar);
        corner.fill(23, 0, 1, 20, ink);
        corner.fill(0, 4, 25, 1, ink);
        let (up, down) = frame::close_fallback(&corner, (14, 3), bar).unwrap();
        assert!(contrast(up.at(4, 4), up.at(4, 2)) >= 4.5);
        assert!(contrast(down.at(4, 4), down.at(4, 2)) >= 4.5);
        assert_ne!(up.px, down.px);

        for i in 0..5 {
            corner.set(16 + i, 5 + i, ink);
            corner.set(20 - i, 5 + i, ink);
        }
        assert!(frame::close_fallback(&corner, (14, 3), bar).is_none());
    }
}
#[test]
fn every_colour_the_styles_name_is_made() {
    let art = wear("Classic", true).unwrap();
    let made = ["btnFace", "btnDFace", "btnOnFace", "plFont"];
    let css = include_str!("../skin.css");
    let css: String = css
        .split("*/")
        .filter_map(|p| p.split("/*").next())
        .collect();
    let tokens = regex::Regex::new(r"@([a-zA-Z][a-zA-Z0-9_]*)@").unwrap();
    for token in tokens.captures_iter(&css) {
        let name = &token[1];
        assert!(
            made.contains(&name) || art.look.colors.0.contains_key(name),
            "{name}"
        )
    }
    assert_eq!(css.matches('{').count(), css.matches('}').count());
}
#[test]
fn gens_letters_are_found_by_the_columns_between_them() {
    let widths: Vec<i32> = (0..26).map(|i| 4 + i % 3).collect();
    let mut row = vec![0];
    for w in &widths {
        row.extend(vec![1; *w as usize]);
        row.push(0)
    }
    let at = |x: i32, y: i32| {
        [if y == 88 {
            row.get(x as usize).copied().unwrap_or(0)
        } else {
            0
        }; 3]
    };
    let found = letter_row(&at, row.len() as i32, 88).unwrap();
    assert_eq!(found.iter().map(|l| l.1).collect::<Vec<_>>(), widths);
    assert!(
        letter_row(&at, row.len() as i32, 96).is_none(),
        "an empty row has none"
    );
    let stripe = |x: i32, _: i32| [(x > 0) as u8; 3];
    assert!(
        letter_row(&stripe, 200, 88).is_none(),
        "one long stripe isn't letters"
    );
}
#[test]
fn a_buttons_shape_without_its_picture() {
    let (w, h) = (23, 18);
    let p = drawn(w, h, |x, y| {
        if y == 0 || x == 0 {
            [250; 3]
        } else if y == h - 1 || x == w - 1 {
            [20; 3]
        } else if x > 8 && x < 14 && y > 6 && y < 12 {
            [255, 0, 0]
        } else {
            [150 - y as u8; 3]
        }
    });
    let out = box_from(&p, 47, 15, 3).unwrap();
    assert_eq!((out.w, out.h), (47, 15));
    let edges = [(20, 0), (0, 7), (20, 14), (46, 7)].map(|(x, y)| out.at(x, y)[0]);
    assert_eq!(edges, [250, 250, 20, 20]);
    assert!((0..15).all(|y| (0..47).all(|x| out.at(x, y) != [255, 0, 0])));
    assert!(
        out.at(20, 4)[0] > out.at(20, 11)[0],
        "it stays shaded from top to bottom"
    );
}
#[test]
fn a_knob_a_patch_or_a_drawing_is_no_button() {
    let no = |f: &dyn Fn(i32, i32) -> u8| {
        assert!(box_from(&drawn(23, 18, |x, y| [f(x, y); 3]), 47, 15, 3).is_none())
    };
    no(&|x, y| {
        if ((x - 11) as f64).hypot((y - 9) as f64) < 8. {
            220
        } else {
            40
        }
    });
    no(&|_, _| 90);
    no(&|x, y| ((x * 97 + y * 61) % 256) as u8);
}
#[test]
fn the_cut_out_colour_stays_out_of_the_buttons() {
    const CUT: Rgb = [255, 0, 255];
    let keys = drawn(136, 36, |_, y| match y % 18 {
        0 => [230; 3],
        14 => [40; 3],
        15.. => CUT,
        _ => [150; 3],
    });
    let list = drawn(280, 186, |_, _| CUT);
    let made = |shaped| {
        let pic = |k: &str| match k {
            "cbuttons" => Some(keys.clone()),
            "pledit" => Some(list.clone()),
            _ => None,
        };
        super::windows::pieces(&pic, &Colors::default(), shaped).pics
    };
    let cut = |p: &Pic| (0..p.h).any(|y| (0..p.w).any(|x| p.at(x, y) == CUT));
    assert!(made(true).values().all(|p| !cut(p)));
    assert!(
        made(false).values().any(cut),
        "without region.txt it is a colour like any other"
    );
}
#[test]
fn a_bmp_with_rows_a_pixel_too_long_is_read() {
    let mut b = b"BM".to_vec();
    for v in [0u32, 0, 62, 40, 3, 2, 1 | 4 << 16, 2, 0, 0, 0, 2, 0] {
        b.extend(v.to_le_bytes())
    }
    b.extend([10, 20, 30, 0, 40, 50, 60, 0]);
    // The lower row in one run of four, the upper one in single pixels.
    b.extend([4, 0x01, 0, 0, 0, 4, 0x11, 0x00, 0, 0]);
    let p = Pic::read(&b).unwrap();
    let (first, second) = ([30, 20, 10], [60, 50, 40]);
    assert_eq!((p.w, p.h), (3, 2));
    assert_eq!([0, 1, 2].map(|x| p.at(x, 1)), [first, second, first]);
    assert_eq!([0, 1, 2].map(|x| p.at(x, 0)), [second, second, first]);
    b[28] = 24;
    assert!(Pic::read(&b).is_none());
}
#[test]
fn a_title_is_read_and_written_in_the_skins_style() {
    use super::style::{of, Style};
    let bar = |y: i32| [20, 60 + y as u8 * 4, 120];
    let sample = Style {
        top: 3,
        rows: [vec![[240; 3]; 8], vec![[150; 3]; 8]],
        edge: [Some([0; 3]), None],
        bold: true,
        slanted: true,
    };
    let list = |style: Option<&Style>| {
        let mut p = drawn(280, 186, |_, y| bar(y % 21));
        for (y0, front) in [(0, true), (21, false)].into_iter().filter(|_| style.is_some()) {
            let (t, above) = style.unwrap().write("PLAYLIST", 100, front).unwrap();
            p.put(&t, 0, 0, t.w, t.h, 26 + (100 - t.w) / 2, y0 + 3 - above)
        }
        p
    };
    let found = of(Some(&list(Some(&sample)))).unwrap();
    assert!((found.top - 3).abs() <= 1 && (7..=9).contains(&found.rows[0].len()), "{found:?}");
    assert!(found.bold, "{found:?}");
    // (the sample is written with the computer's own font, with soft edges: in some fonts its outline
    // is too thin to be seen. The skins' own titles are sharp.)
    assert!(found.edge[0].is_none_or(|c| super::picture::lum(c) < 100.), "{found:?}");
    assert!(super::picture::lum(found.rows[0][3]) > 200., "{found:?}");
    assert!(found.write("SORANIX NOW PLAYING", 60, true).is_none(), "no room");
    assert_eq!(of(Some(&list(None))), None, "an empty bar has no style");
}
#[test]
fn a_flat_text_picture_has_no_letters() {
    let flat = drawn(155, 18, |_, _| [255, 0, 128]);
    assert!(!super::parts::letters_drawn(&flat));
    let own = drawn(155, 18, |x, y| [if x == 40 && y == 3 { 255 } else { 0 }; 3]);
    assert!(super::parts::letters_drawn(&own));
}
#[test]
fn lamps_are_found_by_their_soft_light() {
    let (w, h) = (259, 44);
    let lit = drawn(w, h, |x, y| {
        let far = |c: i32| ((x - c) as f64 / 2.).hypot(y as f64 * 2.);
        let near = [50, 130, 210].map(far).into_iter().fold(f64::MAX, f64::min);
        let g = (1. - near / 32.).max(0.);
        [200. + 55. * g, 170. + 80. * g, 110. + 100. * g].map(|v| v.round_ties_even() as u8)
    });
    assert!(picture::lum(lamp(&lit).unwrap()[0]) > 220.);
    let words = drawn(w, h, |x, y| {
        if x % 9 == 0 && y < 16 {
            [255; 3]
        } else {
            [30; 3]
        }
    });
    assert!(lamp(&words).is_none(), "plain white letters aren't lamps");
    assert!(lamp(&drawn(w, h, |_, _| [0; 3])).is_none());
}

#[test]
fn sliders_and_the_curve_are_where_winamp_has_them() {
    assert_eq!([12., 0., -12.].map(paint::knob), [0, 26, 52]);
    assert_eq!(paint::slot(-12.), (13, 164));
    assert_eq!(paint::slot(12.), (13 + 13 * 15, 229));
    let flat = paint::curve(&[0.; 10]);
    assert_eq!(flat.len(), 113);
    assert!(flat.iter().all(|y| *y == flat[0]) && (9..=10).contains(&flat[0]));
    let full = paint::curve(&[12.; 10]);
    assert!(full.iter().all(|y| *y == 1));
}
#[test]
fn a_skin_is_worn_whole_and_soranix_keeps_its_own_look() {
    for (name, _) in SKINS {
        let art = wear(name, true).unwrap();
        assert!(
            art.look.bottom.is_some(),
            "{name}: a frame for the other windows"
        );
        for piece in [
            "btn", "btnD", "btnOn", "arU", "thV", "thH", "knob", "gTL", "gBR",
        ] {
            assert!(art.contains_key(piece), "{name}: {piece}")
        }
    }
    let own = wear("Soranix", true).unwrap();
    assert!(own.look.shapes.normal.is_none());
    let bare = wear("Classic", false);
    assert!(bare.is_ok());
    assert!(wear("../Classic.wsz", true).is_err() && wear("nothing.txt", true).is_err());
}
/// A ZIP full of skins, also a big one, of which only the list and the wanted skin are read.
#[test]
fn collection_of_skins() {
    let dir = std::env::temp_dir().join(format!("soranix-many-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let to = dir.join("all.zip");
    let (one, two) = (zip(&skin_files("", "a"), true, 0), zip(&skin_files("", "b"), true, 0));
    let raw = |name: &str, data: &[u8], store| F { name: name.into(), data: data.into(), store, ..F::default() };
    let big = vec![7; 61_000_000];
    let mut inside = vec![
        raw("set/One.wsz", &one, false),
        raw("set/readme.txt", b"hello", false),
        raw("__MACOSX/set/._One.wsz", b"no", false),
        raw("Two.WSZ", &two, true),
        F { locked: true, ..raw("Three.wsz", &two, true) },
    ];
    for (more, front) in [(false, 0), (true, 0), (false, 61_000_000)] {
        if more {
            inside.insert(0, raw("film.bin", &big, true))
        }
        std::fs::write(&to, zip(&inside, true, front)).unwrap();
        if more {
            inside.remove(0);
        }
        let all = skins_in(&to).unwrap();
        assert_eq!(all.iter().map(|s| &*s.name).collect::<Vec<_>>(), ["One.wsz", "Two.WSZ"]);
        assert!(all[0].read(&to).unwrap() == one && all[1].read(&to).unwrap() == two);
    }
    // A skin that is itself in the ZIP is one skin, and other files are left to the reader.
    std::fs::write(&to, zip(&skin_files("x/", "a"), true, 0)).unwrap();
    assert_eq!(skins_in(&to).unwrap()[0].name, "all.zip");
    std::fs::write(&to, b"nothing").unwrap();
    assert_eq!(skins_in(&to).unwrap().len(), 1);
    std::fs::remove_dir_all(&dir).unwrap()
}
