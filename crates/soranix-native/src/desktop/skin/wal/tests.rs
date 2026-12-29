//! The tests of the original (wal.test.js), asked of this one.
use super::{
    draw::{Now, WINDOWS},
    live::Act,
    maki::{read, Val},
    model::{find, path, Files},
    *,
};
use std::collections::HashMap;

fn files(all: &[(&str, &[u8])]) -> Files {
    all.iter().map(|(k, v)| (k.to_string(), v.to_vec())).collect()
}
#[test]
fn wheel_seeks_only_on_the_wal_seek_slider() {
    use super::live::Place;
    let xml = br#"<container id="main"><layout id="normal" w="100" h="50">
        <slider id="time" action="SEEK" x="0" y="0" w="100" h="10" rectrgn="1"/>
        <slider id="volume" action="VOLUME" x="0" y="20" w="100" h="10" rectrgn="1"/>
        </layout></container>"#;
    let mut skin = Wal::parse(files(&[("skin.xml", xml)]));
    skin.wear(Now::default(), HashMap::new(), (100., 50.));
    skin.live.acts.clear();
    assert!(skin.wheel(Place::Main, 10., 5., true));
    assert!(skin.wheel(Place::Main, 10., 5., false));
    assert!(!skin.wheel(Place::Main, 10., 25., true));
    assert_eq!(skin.live.acts, [Act::SeekBy(1.), Act::SeekBy(-1.)]);
}
#[test]
fn files_in_folders_never_outside_the_skin() {
    let f = files(&[("pic/bg.png", b""), ("xml/player.xml", b""), ("xml/sub/eq.xml", b"")]);
    assert_eq!(find(&f, "PIC\\BG.png", "xml/"), "pic/bg.png");
    assert_eq!(find(&f, "sub/eq.xml", "xml/"), "xml/sub/eq.xml");
    assert_eq!(find(&f, "other/bg.png", ""), "pic/bg.png");
    assert_eq!(path("../../../windows/win.ini"), "windows/win.ini");
    assert_eq!(find(&f, "none.png", ""), "");
}
#[test]
fn relative_places_groups_in_groups_and_colours_by_name() {
    let xml = br#"<WasabiXML><include file="xml/a.xml"/><include file="xml/a.xml"/><color id="c" value="1,2,300"/><color id="d" value="c"/>
      <groupdef id="g"><button id="b" action="PLAY" x="5" y="5" w="10" h="10" rectrgn="1"/><layer id="wide" x="4" y="0" w="-8" h="6" relatw="1" rectrgn="1"/></groupdef>
      <container id="main"><layout id="normal" w="100" h="50"><layer id="bg" x="0" y="0" w="0" h="0" relatw="1" relath="1"/><group id="g" x="10" y="20" w="50" h="25"/><layer id="right" x="-20" relatx="1" y="-1" relaty="1" w="50" relatw="%" h="1"/></layout></container></WasabiXML>"#;
    let mut w = Wal::parse(files(&[("skin.xml", xml), ("xml/a.xml", br#"<include file="../skin.xml"/>"#)]));
    let l = w.layout("main", None).unwrap();
    assert_eq!((l.w, l.h), (100., 50.));
    for (id, want) in [("wide", [4., 0., 42., 6.]), ("right", [80., 49., 50., 1.]), ("bg", [0., 0., 100., 50.])] {
        let o = w.get(l.o, id).unwrap();
        assert_eq!(w.place(o), want, "{id}")
    }
    assert_eq!((w.color(Some("d")), w.color(Some("nothing"))), (Some([1, 2, 255]), None));
    let mut under = |x, y| w.under(l.o, x, y).map(|o| w.objs[o].id.clone());
    assert_eq!(under(16., 26.).as_deref(), Some("b"));
    assert_eq!(under(2., 2.).as_deref(), Some("bg"));
}
#[test]
fn a_group_that_holds_itself_does_not_hang() {
    let xml = br#"<groupdef id="g"><group id="g"/><group id="g"/></groupdef><container id="main"><layout id="normal"><group id="g"/></layout></container>"#;
    let mut w = Wal::parse(files(&[("skin.xml", xml)]));
    let l = w.layout("main", None).unwrap();
    let n = w.each(l.o).len();
    assert!(n > 1 && n <= most::THINGS, "{n}");
}

#[test]
fn wal_playlist_keeps_its_close_mark_readable() {
    use crate::desktop::skin::picture::{contrast, Pic};

    let xml = br#"<WasabiXML>
      <bitmap id="bar" file="bar.png"/>
      <bitmap id="cross" file="cross.png"/>
      <groupdef id="wasabi.standardframe.nostatusbar">
        <layer image="bar" w="0" h="0" relatw="1" relath="1"/>
        <button image="cross" action="CLOSE" x="287" y="3" w="9" h="9"/>
      </groupdef>
    </WasabiXML>"#;
    for (face, authored) in [
        ([20; 3], None),
        ([17, 80, 128], Some([0; 3])),
        ([20; 3], Some([12; 3])),
        ([20; 3], Some([238, 210, 80])),
    ] {
        let mut wal = Wal::parse(files(&[("skin.xml", xml)]));
        wal.bitmaps.get_mut("bar").unwrap().key = "bar.png".into();
        wal.bitmaps.get_mut("cross").unwrap().key = "cross.png".into();
        let mut bar = Pic::new(1, 1);
        bar.set(0, 0, [54; 3]);
        wal.pics.insert("bar.png".into(), bar);
        if let Some(ink) = authored {
            let mut close = Pic::new(9, 9);
            close.fill(0, 0, 9, 9, face);
            for i in 2..7 {
                close.set(i, i, ink);
                close.set(8 - i, i, ink);
            }
            wal.pics.insert("cross.png".into(), close);
        }
        let classic = wal.classic(None);
        assert!(!classic.generated_frame, "the fixture supplies a frame");
        let (_, list) = classic.pics.iter().find(|(name, _)| *name == "pledit").unwrap();
        for (x, y) in [(167, 3), (167, 24), (52, 42)] {
            let ink = list.at(x + 4, y + 4);
            assert!(
                contrast(ink, list.at(x + 4, y + 2)) >= 4.5,
                "{authored:?} at {x},{y}"
            );
            if authored == Some([238, 210, 80]) {
                assert_eq!(ink, authored.unwrap());
            }
        }
        if authored.is_some() {
            let (_, gen) = classic.pics.iter().find(|(name, _)| *name == "gen").unwrap();
            for (x, y) in [(144, 3), (144, 24), (148, 42)] {
                let ink = gen.at(x + 4, y + 4);
                assert!(contrast(ink, gen.at(x + 4, y + 2)) >= 4.5, "{authored:?} at {x},{y}");
                if authored == Some([238, 210, 80]) {
                    assert_eq!(ink, authored.unwrap());
                }
            }
        }
    }
}

#[test]
fn wal_playlist_clock_uses_readable_digits() {
    use crate::desktop::skin::{parts::spell, picture::contrast};

    for (background, ink) in [
        ("0,0,0", "14,70,112"),
        ("242,241,234", "201,186,160"),
        ("0,0,0", "122,214,235"),
    ] {
        let xml = format!(r#"<WasabiXML>
            <color id="wasabi.list.background" value="{background}"/>
            <color id="wasabi.list.text" value="{ink}"/>
            <color id="wasabi.window.background" value="54,55,60"/>
            <color id="wasabi.window.text" value="210,215,221"/>
            <color id="wasabi.button.text" value="200,200,215"/>
            <color id="wasabi.border.sunken" value="16,16,26"/>
            <container id="main"><layout id="normal" w="100" h="50"/></container>
        </WasabiXML>"#);
        let color = |s: &str| -> [u8; 3] {
            let mut values = s.split(',').map(|part| part.parse::<u8>().unwrap());
            std::array::from_fn(|_| values.next().unwrap())
        };
        let mut wal = Wal::open(files(&[("skin.xml", xml.as_bytes())]), "").unwrap();
        let classic = wal.classic(None);
        let (_, text) = classic.pics.iter().find(|(name, _)| *name == "text").unwrap();
        let (_, list) = classic.pics.iter().find(|(name, _)| *name == "pledit").unwrap();
        let (x, y) = spell("8").unwrap()[0];
        let pixels = text.colors(x * 5, y * 6, 5, 6);
        assert_eq!(pixels.len(), 2);
        let bg = color(background);
        assert_eq!(list.at(131, 80), bg);
        assert_eq!(list.at(189, 95), bg);
        let digit = pixels.iter().find(|(pixel, _)| *pixel != bg).unwrap().0;
        assert!(contrast(digit, bg) >= 4.5, "{digit:?} on {bg:?}");
        if contrast(color(ink), bg) >= 4.5 {
            assert_eq!(digit, color(ink));
        }
    }
}

#[test]
fn wal_playlist_title_contrasts_with_the_authored_bar() {
    use crate::desktop::skin::picture::{contrast, Pic};

    let xml = br#"<WasabiXML>
      <bitmap id="bar" file="bar.png"/>
      <groupdef id="wasabi.standardframe.nostatusbar">
        <layer image="bar" w="0" h="0" relatw="1" relath="1"/>
        <text id="window.titlebar.title" color="65,65,65"/>
      </groupdef>
    </WasabiXML>"#;
    for ground in [[64; 3], [210; 3]] {
        let mut wal = Wal::parse(files(&[("skin.xml", xml)]));
        wal.bitmaps.get_mut("bar").unwrap().key = "bar.png".into();
        let mut bar = Pic::new(1, 1);
        bar.set(0, 0, ground);
        wal.pics.insert("bar.png".into(), bar);
        let classic = wal.classic(None);
        assert!(!classic.generated_frame);
        let (_, list) = classic.pics.iter().find(|(name, _)| *name == "pledit").unwrap();
        assert_eq!(list.at(138, 8), ground);
        for top in [0, 21] {
            let title = (top + 6..top + 11).flat_map(|y| (26..126).map(move |x| list.at(x, y)));
            assert!(
                title.filter(|ink| contrast(*ink, ground) >= 4.5).count() > 100,
                "{ground:?} in the title row at {top}"
            );
        }
        if ground == [210; 3] {
            assert!((26..126).any(|x| list.at(x, 6) == [65; 3]));
        }
    }
}

/// A small writer of .maki files. `vars`: 0 the system, 2 a number, 6 a text; `code`: instruction
/// and value (a jump's value is the number of the instruction it goes to).
#[derive(Clone, Copy)]
enum V {
    Sys,
    N(u32),
    T(&'static str),
}
fn maki(calls: &[&str], vars: &[V], code: &[(u8, u32, u8)]) -> Vec<u8> {
    let mut o = b"FG".to_vec();
    let u32s = |o: &mut Vec<u8>, v: usize| o.extend((v as u32).to_le_bytes());
    let text = |o: &mut Vec<u8>, s: &str| {
        o.extend((s.len() as u16).to_le_bytes());
        o.extend(s.bytes())
    };
    o.extend([3, 4]);
    u32s(&mut o, 23);
    u32s(&mut o, 1);
    o.extend([0x64, 0x0f, 0xf5, 0xd6]);
    o.extend([0; 12]);
    u32s(&mut o, calls.len());
    for c in calls {
        o.extend([0; 4]);
        text(&mut o, c)
    }
    u32s(&mut o, vars.len());
    for v in vars {
        let (t, sys, n) = match v {
            V::Sys => (0, 1, 0),
            V::N(n) => (2, 0, *n),
            V::T(_) => (6, 0, 0),
        };
        o.extend([t, sys, 0, 0]);
        u32s(&mut o, n as usize);
        u32s(&mut o, 0);
        o.extend([1, sys])
    }
    let texts: Vec<_> = vars.iter().enumerate().filter_map(|(i, v)| if let V::T(s) = v { Some((i, s)) } else { None }).collect();
    u32s(&mut o, texts.len());
    for (i, s) in texts {
        u32s(&mut o, i);
        text(&mut o, s)
    }
    let size = |op: u8| match op {
        1 | 3 | 16 | 17 | 18 | 24 | 25 | 96 => 5,
        112 => 6,
        _ => 1,
    };
    let mut at = vec![0i64];
    code.iter().for_each(|c| at.push(at.last().unwrap() + size(c.0)));
    u32s(&mut o, 1);
    u32s(&mut o, 0);
    u32s(&mut o, 0);
    u32s(&mut o, 0);
    u32s(&mut o, *at.last().unwrap() as usize);
    for (i, (op, v, n)) in code.iter().enumerate() {
        o.push(*op);
        if size(*op) > 1 {
            let jump = matches!(op, 16 | 17 | 18 | 25);
            let v = if jump { (at[*v as usize] - at[i + 1]) as i32 as u32 } else { *v };
            u32s(&mut o, v as usize)
        }
        if *op == 112 {
            o.push(*n)
        }
    }
    o
}
/// A skin that wears just this script; it was started already.
fn put(m: &[u8]) -> Wal {
    let xml = br#"<container id="main"><layout id="normal" w="9" h="9"/></container><scripts><script id="s" file="a.maki"/></scripts>"#;
    let mut w = Wal::parse(files(&[("skin.xml", xml), ("a.maki", m)]));
    w.wear(Now { vol: 50., ..Default::default() }, HashMap::new(), (1920., 1080.));
    w
}
fn again(w: &mut Wal) {
    let sys = w.live.sys;
    w.tell(sys, "onscriptloaded", &[]);
}
#[test]
fn sums_texts_jumps_and_own_functions() {
    // v1 = 0; do v1 = v1 + 7 while (v1 < 30); v4 = "n" + integerToString(f(v1)); f(x): return x * 2
    let m = maki(
        &["onScriptLoaded", "integerToString"],
        &[V::Sys, V::N(0), V::N(7), V::N(30), V::T(""), V::T("n"), V::N(2), V::N(0)],
        &[
            (1, 1, 0), (1, 1, 0), (1, 2, 0), (64, 0, 0), (48, 0, 0), (2, 0, 0), (1, 1, 0), (1, 3, 0), (12, 0, 0), (17, 0, 0),
            (1, 4, 0), (1, 5, 0), (1, 0, 0), (1, 1, 0), (25, 21, 0), (112, 1, 1), (64, 0, 0), (48, 0, 0), (2, 0, 0), (1, 7, 0), (33, 0, 0),
            (3, 7, 0), (1, 7, 0), (1, 6, 0), (66, 0, 0), (33, 0, 0),
        ],
    );
    let w = put(&m);
    let p = &w.live.progs[0];
    assert_eq!((p.vars[1].v.clone(), p.vars[4].v.clone(), p.dead), (Val::Num(35.), Val::from("n70"), false));
}
#[test]
fn one_that_never_ends_is_stopped_and_stays_off() {
    let t = std::time::Instant::now();
    for code in [&[(0, 0, 0), (18, 0, 0)][..], &[(25, 0, 0)]] {
        let mut w = put(&maki(&["onScriptLoaded"], &[V::Sys], code));
        assert!(w.live.progs[0].dead);
        again(&mut w)
    }
    assert!(t.elapsed().as_secs() < 5)
}
#[test]
fn play_and_volume_only_while_you_click_and_unknown_calls_do_nothing() {
    let m = maki(
        &["onScriptLoaded", "play", "setVolume", "navigateUrl", "constructor"],
        &[V::Sys, V::N(255), V::T("http://x/")],
        &[
            (1, 0, 0), (112, 1, 0), (2, 0, 0), (1, 0, 0), (1, 1, 0), (112, 2, 1), (2, 0, 0), (1, 0, 0), (1, 2, 0), (112, 3, 1), (2, 0, 0),
            (1, 0, 0), (112, 4, 0), (2, 0, 0), (33, 0, 0),
        ],
    );
    let mut w = put(&m);
    let pressed = |w: &Wal| w.live.acts.iter().filter(|a| matches!(a, Act::Press(_) | Act::Volume(_))).cloned().collect::<Vec<_>>();
    assert!(pressed(&w).is_empty());
    assert_eq!(w.live.said, ["navigateurl", "constructor"]);
    w.touch();
    again(&mut w);
    assert!(matches!(pressed(&w)[..], [Act::Press("play"), Act::Volume(v)] if v == 100.), "{:?}", pressed(&w).len());
}
#[test]
fn only_so_many_timers_and_none_left_when_it_goes() {
    let mut w = put(&maki(&["onScriptLoaded"], &[V::Sys], &[(33, 0, 0)]));
    let all: Vec<usize> = (0..60).map(|_| w.made("timer")).collect();
    all.iter().for_each(|t| w.timer(*t, true));
    assert_eq!(w.live.timers.len(), most::TIMERS);
    w.stop();
    assert!(w.live.timers.is_empty())
}
#[test]
fn a_damaged_script_is_refused_never_half_read() {
    let good = maki(&["onScriptLoaded"], &[V::Sys], &[(1, 0, 0), (33, 0, 0)]);
    assert!(read(&good).is_some());
    assert!(read(&good[..40]).is_none() && read(&[0; 100]).is_none() && read(&[]).is_none());
    let mut x = 7u32;
    for _ in 0..400 {
        let mut b = good.clone();
        for _ in 0..4 {
            x = x.wrapping_mul(1103515245).wrapping_add(12345) & 0x7fff_ffff;
            let i = 8 + x as usize % (b.len() - 8);
            b[i] = (x >> 8) as u8
        }
        if read(&b).is_some() {
            put(&b);
        }
    }
}
#[test]
fn its_small_window_opens_real_windows() {
    let names: std::collections::HashSet<_> = WINDOWS.iter().map(|w| w.1).collect();
    assert_eq!(names.len(), WINDOWS.len());
    assert_eq!(WINDOWS.iter().find(|w| w.0 == "Now Playing").map(|w| w.1), Some("lyr"));
}
#[test]
fn malformed_wal_sizes_huge_tiles_and_eq_band_overflow_stay_safe() {
    use crate::desktop::skin::{picture::Pic, shape};
    use std::rc::Rc;

    // Negative layout dimensions fall back cleanly instead of producing a negative scale.
    let xml = br#"<WasabiXML>
      <bitmap id="dot" file="dot.png"/>
      <container id="main"><layout id="normal" w="-100" h="-50">
        <layer id="huge" image="dot" x="0" y="0" w="32768" h="32768" tile="1"/>
      </layout></container>
    </WasabiXML>"#;
    let mut w = Wal::parse(files(&[("skin.xml", xml)]));
    let mut dot = Pic::new(1, 1);
    dot.set(0, 0, [10, 20, 30]);
    w.pics.insert("dot.png".into(), dot);
    if let Some(b) = w.bitmaps.get_mut("dot") {
        b.key = "dot.png".into();
    }
    let l = w.layout("main", None).unwrap();
    assert_eq!((l.w, l.h), (275., 116.));
    assert!(shape(Some(&vec![[0, 0, 10, 10]]), (0, 10), (10, 10)).is_none());

    let start = std::time::Instant::now();
    let pic = w.picture(&l, &draw::Look::words(&Now::sample()), 1.);
    assert!(start.elapsed().as_secs() < 2);
    assert_eq!(pic.at(100, 50), [10, 20, 30]);

    // Huge float index in getEqBand must not overflow usize or wrap to preamp eq[0].
    let mut w = put(&maki(&["onScriptLoaded"], &[V::Sys], &[(33, 0, 0)]));
    {
        let now = Rc::make_mut(&mut w.live.now);
        now.eq[0] = 12.;
        now.eq[1] = 6.;
    }
    let sys = Val::Obj(w.live.sys);
    assert_eq!(w.call(0, &sys, "geteqband", &[Val::Num(0.)]).unwrap().v, Val::Num(64.));
    assert_eq!(w.call(0, &sys, "geteqband", &[Val::Num(1e20)]).unwrap().v, Val::Num(0.));
}
