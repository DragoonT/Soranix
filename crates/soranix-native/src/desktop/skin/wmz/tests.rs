//! The tests of the original (wmz.test.js), asked of this one.
use super::*;

struct Skin {
    w: Wmz,
    v: usize,
}
fn files(all: &[(&str, &str)]) -> Files {
    all.iter().map(|(k, v)| (k.to_string(), v.as_bytes().to_vec())).collect()
}
fn song(name: &str) -> Song {
    Song { name: name.into(), artist: "Band".into(), len: 200., ..Default::default() }
}
fn open_with(wms: &str, js: &str, now: Now) -> Skin {
    let mut w = Wmz::open(files(&[("a.wms", wms), ("a.js", js)]), "A.wmz").unwrap();
    (w.live, w.now) = (true, now);
    let v = w.make_view(None).unwrap();
    (w.base, w.player) = (Some(v), Some(v));
    Skin { w, v }
}
fn open(wms: &str, js: &str) -> Skin {
    let looks = ["Bars", "Rings", "Plasma"].map(String::from).to_vec();
    let presets = Rc::new(vec![("Club".into(), [2.; 10])]);
    let now = Now { song: Some(song("Song")), at: 65., vol: 50., state: State::Playing, eq_on: true, looks: Rc::new(looks), look: 1, presets, ..Default::default() };
    open_with(wms, js, now)
}
impl Skin {
    fn id(&mut self, n: &str) -> usize {
        self.w.view(self.v).ids[n]
    }
    fn top(&mut self) -> usize {
        self.w.view(self.v).o
    }
    fn get(&mut self, n: &str, k: &str) -> String {
        let o = self.id(n);
        text(&self.w.get(o, k))
    }
    fn put(&mut self, n: &str, k: &str, v: impl Into<Val>) {
        let o = self.id(n);
        self.w.put(o, k, v.into())
    }
    fn place(&mut self, n: &str) -> [f64; 4] {
        let o = self.id(n);
        self.w.place(o)
    }
    /// Tell the window something, with your click a moment ago or without.
    fn tell(&mut self, what: &str, click: bool) -> Vec<Act> {
        self.w.hand = click.then_some(self.w.now.clock);
        let o = self.top();
        self.w.tell(o, what, &[]);
        std::mem::take(&mut self.w.acts)
    }
    fn hit(&mut self, x: f64, y: f64) -> Option<String> {
        let o = self.top();
        let o = self.w.hit(o, x, y)?;
        Some(self.w.things[o].id.clone())
    }
}
fn acts(a: &[Act]) -> Vec<String> {
    let one = |a: &Act| match a {
        Act::Press(s) => s.to_string(),
        Act::Open(s) => format!("open {s}"),
        Act::Volume(v) => format!("volume {v}"),
        Act::Mute => "mute".into(),
        Act::Band(n, v) => format!("band {n} {v}"),
        Act::Seek(f, _) => format!("seek {f}"),
        Act::Look(n) => format!("look {n}"),
        Act::Minimize => "minimize".into(),
        Act::Leave => "leave".into(),
        _ => "?".into(),
    };
    a.iter().map(one).collect()
}
#[test]
fn wheel_seeks_in_wmz_and_still_scrolls_its_playlist() {
    let mut skin = open(
        r#"<theme><view id="v" width="100" height="60">
        <seekslider id="time" width="100" height="10"/>
        <slider id="linked" top="10" width="100" height="10" value="wmpprop:player.controls.currentPosition"/>
        <playlist id="list" top="20" width="100" height="40"/>
        </view></theme>"#,
        "",
    );
    skin.w.put_in(skin.v, Place::Main);
    skin.w.acts.clear();
    assert!(skin.w.wheel(Place::Main, 8., 5., false));
    assert!(skin.w.wheel(Place::Main, 8., 15., true));
    assert_eq!(skin.w.acts, [Act::SeekBy(-1.), Act::SeekBy(1.)]);
    skin.w.acts.clear();
    assert!(skin.w.wheel(Place::Main, 8., 25., false));
    let list = skin.id("list");
    assert_eq!(skin.w.things[list].first, 3);
    assert!(skin.w.acts.is_empty());
}
#[test]
fn parts_and_values_worked_out_by_a_script() {
    let mut k = open(
        r#"<THEME><VIEW id="v" width="300" height="100" scriptFile="a.js;res://x" onload="start()">
        <SUBVIEW id="s" left="jscript:view.width/2" top="5" width="40" height="20"><BUTTON id="b" left="2" width="8" height="8" upToolTip="Hi"/></SUBVIEW><TEXT id="t" value="wmpprop:player.currentMedia.name"/></VIEW></THEME>"#,
        "var n = 1; function start(){ n++; s.top = n * 10; b.visible = false; }",
    );
    assert!(k.w.note.is_empty(), "{:?}", k.w.note);
    assert_eq!(k.place("s"), [150., 20., 40., 20.]);
    assert_eq!((k.get("b", "visible"), k.get("t", "value")), ("false".into(), "Song".into()));
    k.w.now.song = Some(song("Next one"));
    k.w.follow(k.v);
    assert_eq!(k.get("t", "value"), "Next one");
}
#[test]
fn a_window_that_grows_takes_its_parts_along() {
    let mut k = open(
        r#"<theme><view id="v" width="200" height="100"><subview id="r" left="150" width="50" height="10" horizontalAlignment="right"/><subview id="w" width="200" height="10" horizontalAlignment="stretch"/><subview id="c" left="90" width="20" height="10" horizontalAlignment="center"/><subview id="d" top="90" width="9" height="10" verticalAlignment="bottom"/></view></theme>"#,
        "",
    );
    k.put("v", "width", 260.);
    k.put("v", "height", 130.);
    let all = ["r", "w", "c", "d"].map(|n| k.place(n)).map(|[x, y, w, _]| [x, y, w]);
    assert_eq!(all, [[210., 0., 50.], [0., 0., 260.], [120., 0., 20.], [0., 120., 9.]]);
}
#[test]
fn scripts_press_only_while_you_click() {
    let mut k = open(
        r#"<theme><view id="v" width="9" height="9" scriptFile="a.js" onload="go()"><equalizersettings id="eq"/></view></theme>"#,
        "function go(){ player.controls.pause(); player.controls.next(); player.settings.volume = 5; player.settings.mute = true; eq.gainLevel1 = 14; player.controls.currentPosition = 10; view.returnToMediaCenter(); player.launchURL('http://x'); theme.playSound('a.wav'); }",
    );
    assert!(k.w.acts.is_empty());
    assert_eq!((k.w.now.vol, k.w.now.eq[0]), (50., 0.));
    let done = k.tell("onload", true);
    assert_eq!(acts(&done), ["pause", "next", "volume 5", "mute", "band 1 12", "seek 0.05", "open lib"]);
    // (and not when the click was long ago)
    k.w.now = Now { clock: 5000., ..k.w.now.clone() };
    k.w.hand = Some(4000.);
    let o = k.top();
    k.w.tell(o, "onload", &[]);
    assert!(k.w.acts.is_empty());
}
#[test]
fn the_player_tells_of_a_new_song_and_pause() {
    let mut k = open(
        r#"<theme><view id="v" width="9" height="9" scriptFile="a.js"><player openState_onchange="o(NewState)" playState_onchange="p(NewState)"/><text id="t"/></view></theme>"#,
        r#"function o(s){ t.value += "o" + (s == osMediaOpen); } function p(s){ t.value += " p" + (s == psPaused); }"#,
    );
    k.w.news(k.v);
    assert_eq!(k.get("t", "value"), "");
    (k.w.now.song, k.w.now.state) = (Some(song("B")), State::Paused);
    k.w.news(k.v);
    assert!(k.get("t", "value").ends_with("otrue ptrue"), "{}", k.get("t", "value"));
}
#[test]
fn what_it_remembers_is_kept_for_it() {
    let mut k = open(
        r#"<theme><view id="v" width="9" height="9" onload="t.value = theme.loadPreference('a'); theme.savePreference('A', true); u.value = theme.loadPreference('a')"><text id="t"/><text id="u"/></view></theme>"#,
        "",
    );
    assert_eq!((k.get("t", "value"), k.get("u", "value")), ("--".into(), "true".into()));
    assert!(k.w.changed && k.w.kept.len() == 1 && k.w.kept["a"] == "true");
}
#[test]
fn scripts_see_the_skin_and_nothing_else() {
    let names = ["window", "document", "fetch", "process", "require", "globalThis", "constructor", "ActiveXObject", "WScript"];
    let js: String = names.iter().map(|n| format!("try {{ t.value += typeof {n} + ' '; }} catch (e) {{ t.value += 'x '; }}\n")).collect();
    let js = format!("function go(){{ {js} try {{ t.value += view.constructor + '|' + t.__proto__ + '|' + player.constructor; }} catch (z) {{}} }}");
    let mut k = open(r#"<theme><view id="v" width="9" height="9" scriptFile="a.js" onload="go()"><text id="t" value=""/></view></theme>"#, &js);
    let left = k.get("t", "value").replace("undefined", "").replace([' ', 'x', '|'], "");
    assert_eq!(left, "");
}
#[test]
fn endless_ones_are_stopped_and_broken_ones_say_why() {
    let mut k = open(r#"<theme><view id="v" width="9" height="9" onload="while(true){}"/></theme>"#, "");
    assert_eq!(k.w.view(k.v).stops, 1);
    let why = |f: &[(&str, &str)]| Wmz::open(files(f), "").err().unwrap_or_default();
    assert!(why(&[("a.js", "")]).contains("no .wms"));
    assert!(why(&[("a.wms", "<theme/>")]).contains("no window"));
}
#[test]
fn the_right_wms_colours_clock_and_films() {
    let w = Wmz::open(
        files(&[
            ("z.wms", r#"<theme><view id="good" backgroundImage="a.txt"/></theme>"#),
            ("a.wms", r#"<theme><view id="old" backgroundImage="gone.bmp"/></theme>"#),
            ("a.txt", ""),
        ]),
        "",
    )
    .unwrap();
    assert_eq!(w.nodes[0].get("id"), Some("good"));
    let c = |s: &str| Color::read(&s.into());
    assert_eq!(["#FF00ff", "none", "#ff", "auto", "ff00ff", "<b>"].map(c), [PINK, Color::No, Color::Is([0, 0, 255]), Color::Auto, PINK, Color::No]);
    let named = ["green", "gray", "maroon", "purple", "red", "lime", "navy", "teal", "silver", "white", "nothing"].map(c);
    let want = [[0, 128, 0], [128; 3], [128, 0, 0], [128, 0, 128], [255, 0, 0], [0, 255, 0], [0, 0, 128], [0, 128, 128], [192; 3], [255; 3]];
    assert!(named.iter().zip(want).all(|(a, b)| *a == Color::Is(b)) && named[10] == Color::No, "{named:?}");
    assert_eq!((clock(65.), clock(3700.)), ("01:05".into(), "01:01:40".into()));
    let frame = [0x21, 0xf9, 4, 0, 9, 0, 0, 0, 0];
    let head = [0; 13];
    assert!(!moves(&[&head[..], &frame].concat()));
    assert!(moves(&[&head[..], &frame, &frame, &[0]].concat()));
}
#[test]
fn its_playlist_is_the_playlist() {
    let mut k = open(
        r#"<theme><view id="v" width="9" height="9" scriptFile="a.js" onload="go()"><player currentPlaylist_onChange="say()"/><playlist id="p" width="80" height="20"/><text id="t"/><text id="u"/><text id="n"/></view></theme>"#,
        r#"function go(){ t.value = player.currentPlaylist.count; u.value = player.currentPlaylist.item(1) ? player.currentPlaylist.item(1).name : ""; } function say(){ n.value = "Items: " + p.itemCount; }"#,
    );
    // (a song plays from somewhere else: not an empty player)
    assert_eq!(k.get("t", "value"), "1");
    let row = |n: &str| Row { name: n.into(), artist: "One".into(), len: 65., on: n == "A" };
    k.w.now.rows = Rc::new(vec![row("A"), row("B")]);
    k.tell("onload", false);
    k.w.news(k.v);
    assert_eq!((k.get("t", "value"), k.get("u", "value"), k.get("n", "value")), ("2".into(), "B".into(), "Items: 2".into()));
    k.w.now.rows = Rc::new(vec![row("A"), row("B"), row("C")]);
    k.w.news(k.v);
    assert_eq!(k.get("n", "value"), "Items: 3");
}
#[test]
fn only_your_click_changes_the_look() {
    let mut k = open(
        r#"<theme><view id="v" width="9" height="9" scriptFile="a.js" onload="go()"><effects id="fx" width="5" height="5" currentPreset="0"/><text id="t" value="wmpprop:fx.currentPresetTitle"/></view></theme>"#,
        "function go(){ fx.next(); fx.currentPreset = 1; }",
    );
    assert!(k.w.acts.is_empty());
    assert_eq!((k.get("fx", "currentpreset"), k.get("t", "value")), ("1".into(), "Rings".into()));
    let done = k.tell("onload", true);
    assert_eq!(acts(&done), ["look 2", "look 1"]);
}
#[test]
fn what_lies_over_what() {
    let mut k = open(
        r##"<theme><view id="v" width="50" height="50"><playlist id="p" width="40" height="40" zIndex="-3"/><subview id="s" width="50" height="50" zIndex="9" backgroundColor="#112233"/><effects id="e" left="20" width="30" height="30"/><video id="f" width="30" height="30"/><video id="g" left="0" top="40" width="9" height="9"/></view></theme>"##,
        "",
    );
    let (top, p, f, g) = (k.top(), k.id("p"), k.id("f"), k.id("g"));
    assert_eq!(k.w.order(top).last(), Some(&p));
    assert_eq!(k.hit(5., 5.).as_deref(), Some("p"));
    assert_eq!((k.w.twice(f), k.w.twice(g)), (true, false));
    k.put("e", "visible", false);
    assert!(!k.w.twice(f));
    // (in a frame of its own, under a plain panel)
    let mut n = open(
        r##"<theme><view id="v" width="50" height="50"><subview id="cover" zIndex="10" width="50" height="50" backgroundColor="#000000"/><subview id="frame" width="40" height="40"><playlist id="p" width="40" height="40"/></subview></view></theme>"##,
        "",
    );
    assert_eq!(n.hit(5., 5.).as_deref(), Some("p"));
    n.put("p", "visible", false);
    assert_eq!(n.hit(5., 5.).as_deref(), Some("cover"));
}
#[test]
fn a_visual_that_waits_for_a_film_is_on_at_once() {
    let film = |end: &str, on: bool| {
        open(
            &format!(r#"<theme><view id="v" width="50" height="50" scriptFile="a.js"><effects id="e" width="30" height="30" visible="{on}"/><video id="f" width="30" height="30" onVideoEnd="{end}"/><text id="t" value="-"/></view></theme>"#),
            r#"function EndVideo(){ e.visible = true; t.value = "told"; }"#,
        )
    };
    assert_eq!(film("EndVideo();", false).get("e", "visible"), "true");
    assert_eq!(film("EndVideo();", true).get("t", "value"), "-");
    assert_eq!(film("EndVideo(); theme.closeView('v');", false).get("t", "value"), "-");
}
#[test]
fn sentences_for_scripts_are_not_drawn() {
    let mut k = open(
        r#"<theme><view id="v" width="90" height="40" scriptFile="a.js" onload="t.value=spare.value"><subview><text id="spare" value="Insert an audio CD"/><text id="tip" value="Rate" toolTip="x"/></subview>
        <text id="t" left="4" top="5" value="A"/><text id="big" value="Big" fontSize="20"/><text id="now" value="wmpprop:player.currentMedia.name"/><text id="said" value="Yes" visible="true"/></view></theme>"#,
        "",
    );
    let seen = ["spare", "tip", "t", "big", "now", "said"].map(|n| k.get(n, "visible") == "true");
    assert_eq!(seen, [false, false, true, true, true, true]);
    assert_eq!(k.get("t", "value"), "Insert an audio CD");
    k.put("spare", "visible", true);
    assert_eq!(k.get("spare", "visible"), "true");
}
#[test]
fn closes_and_minimizes_only_at_a_click_and_closes_once() {
    let mut k = open(r#"<theme><view id="v" width="9" height="9" onTimer="view.minimize()"/></theme>"#, "");
    assert!(k.tell("ontimer", false).is_empty());
    assert_eq!(acts(&k.tell("ontimer", true)), ["minimize"]);
    let mut k = open(
        r#"<theme><view id="v" width="9" height="9" scriptFile="a.js" onTimer="look()"/></theme>"#,
        r#"function look(){ if("true"==theme.loadPreference("exitView")) view.close(); }"#,
    );
    k.w.kept.insert("exitview".into(), "true".into());
    assert!(k.tell("ontimer", false).is_empty());
    let all: Vec<_> = (0..4).flat_map(|_| acts(&k.tell("ontimer", true))).collect();
    assert_eq!(all, ["leave"]);
}
#[test]
fn a_typo_in_an_on_off_value_changes_nothing() {
    let mut k = open(
        r#"<theme><view id="v" width="50" height="50"><subview id="a" visible="wmppprop:b.visible"/><subview id="b" visible="False"/><subview id="c" visible="1"/><button id="d" down="player.settings.mute"/></view></theme>"#,
        "",
    );
    assert_eq!(["a", "b", "c"].map(|n| k.get(n, "visible")), ["true", "false", "true"]);
    assert_eq!(k.get("d", "down"), "false");
}
/// Its windows come and go, and their things are used again: nothing is left behind.
#[test]
fn windows_open_and_close_without_leaving_anything() {
    let mut k = open(
        r##"<theme><view id="v" width="50" height="50" backgroundColor="#112233" onload="theme.openView('list')"><button id="b" width="9" height="9" onclick="player.controls.play()"/></view><view id="list" width="40" height="40" backgroundColor="#445566"><playlist width="30" height="30"/></view></theme>"##,
        "",
    );
    k.w.player = None;
    k.w.queue();
    assert!(k.w.win(Place::Main).is_some() && k.w.win(Place::Small).is_some());
    let n = k.w.things.len();
    for _ in 0..5 {
        k.w.close_small();
        k.w.queue();
        assert!(k.w.win(Place::Small).is_none());
        k.w.later("open", "list");
        k.w.queue();
        assert!(k.w.win(Place::Small).is_some());
    }
    assert_eq!(k.w.things.len(), n);
}
#[test]
fn a_big_mess_of_parts_is_cut_off() {
    let deep = format!("<theme><view id='v' width='9' height='9'>{}{}</view></theme>", "<subview>".repeat(300), "</subview>".repeat(300));
    let mut k = open(&deep, "");
    let deepest = |k: &mut Skin| {
        let all = k.w.view(k.v).all.clone();
        let up = |o: &usize| std::iter::successors(Some(*o), |o| k.w.things[*o].p).count();
        all.iter().map(up).max().unwrap()
    };
    assert!(deepest(&mut k) <= most::NEST + 1, "{}", deepest(&mut k));
    let wide = format!("<theme><view id='v' width='9' height='9'>{}</view></theme>", "<subview/>".repeat(6000));
    let mut k = open(&wide, "");
    assert!(k.w.view(k.v).all.len() <= most::THINGS);
    assert!(Wmz::open(files(&[("a.wms", "<theme><view width='99999' height='-5'/></theme>")]), "").is_ok());
}
