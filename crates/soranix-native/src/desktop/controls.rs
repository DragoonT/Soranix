//! The player's small controls: sliders that are held, messages in the title, mute, repeat, the
//! sleep timer, the playlist's menus and the keyboard.
use super::popup::{popup, sep, show, sub};
use super::*;
use std::time::Instant;

fn song_menu_rows<'a>(q: &Queue, version: u64, rows: &'a [usize]) -> &'a [usize] {
    // The menu can stay open while the playlist is edited or replaced.
    if q.version == version {
        rows
    } else {
        &[]
    }
}

#[test]
fn song_menu_cannot_use_old_row_numbers_after_a_playlist_edit() {
    let song = |title: &str| Track { title: title.into(), ..Track::empty() };
    let mut q = Queue::default();
    q.replace(vec![song("First"), song("Second"), song("Third")]);
    let version = q.version;
    let rows = [1];
    assert_eq!(song_menu_rows(&q, version, &rows), &[1]);
    assert!(q.advance(false, true));
    assert_eq!(song_menu_rows(&q, version, &rows), &[1]);
    q.remove(&[0]);
    assert_eq!(q.tracks[1].title, "Third");
    assert!(song_menu_rows(&q, version, &rows).is_empty());
}

/// A message shown in place of the song's name, and when it goes away.
pub(super) type Message = Rc<RefCell<Option<(String, Instant)>>>;

/// The slider the mouse holds. It keeps following the mouse outside its own few pixels.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(super) enum Grab {
    #[default]
    None,
    Volume,
    Balance,
    Seek,
    Band(usize),
    /// The volume and the balance in a rolled-up equalizer.
    BarVolume,
    BarBalance,
    /// The volume in mini mode.
    MiniVolume,
}

/// The buttons drawn with the skin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Button {
    #[default]
    None,
    /// Previous, play, pause, stop, next and eject.
    Key(i32),
    Shuffle,
    Repeat,
    Eq,
    List,
    Menu,
    /// Mini mode and back.
    Mini,
    Minimize,
    Shade,
    Close,
    EqOn,
    EqAuto,
    Presets,
    /// O A I D V, at the left of the display.
    Letter(i32),
    Logo,
}
/// A button held down: the window, the button, and where it was hit.
#[derive(Clone, Copy)]
pub(super) struct Down {
    window: usize,
    button: Button,
    at: (i32, i32),
    since: Instant,
}
/// Even the shortest click is seen.
const SEEN: Duration = Duration::from_millis(90);

/// The button at a place of the player or the equalizer, in the skin's own pixels.
pub(super) fn button_at(window: usize, classic: bool, x: i32, y: i32) -> Button {
    use Button::*;
    match (window, x, y) {
        (0, ..=17, ..=13) => Menu,
        (0, 227..=237, ..=13) if classic => Mini,
        (0, 238..=248, ..=13) if classic => Minimize,
        (0, 249..=259, ..=13) if classic => Shade,
        (0, 260.., ..=13) if classic => Close,
        (0, 243..=252, ..=13) => Minimize,
        (0, 253..=262, ..=13) => Shade,
        (0, 263.., ..=13) => Close,
        (0, 10..=18, 24..=61) if classic => Letter((y - 24) * 5 / 38),
        (0, 10..=17, 25..=61) => Letter(match y {
            ..=32 => 0,
            33..=39 => 1,
            40..=46 => 2,
            47..=54 => 3,
            _ => 4,
        }),
        (0, 17..=130, 89..=106) if classic => Key((x - 17) / 23),
        (0, 16..=130, 88..=106) => Key((x - 16) / 23),
        (0, 136..=158, 88..=106) => Key(5),
        (0, 164..=209, 89..=104) => Shuffle,
        (0, 210..=238, 89..=104) => Repeat,
        (0, 219..=241, 58..=70) => Eq,
        (0, 242..=264, 58..=70) => List,
        (0, x, y) if logo::at(x, y) => Logo,
        (4, 14..=39, 17..=31) => EqOn,
        (4, 40..=72, 17..=31) => EqAuto,
        (4, 215.., 17..=31) => Presets,
        _ => None,
    }
}

/// The same in mini mode, which has the same title bar.
pub(super) fn mini_button_at(x: i32, y: i32) -> Button {
    match (x, y) {
        (_, ..=13) => button_at(0, true, x, y),
        (147..=211, 17..=29) => Button::Key((x - 147) / 13),
        _ => Button::None,
    }
}
/// What can be pulled there: the volume, and the line at the bottom.
fn mini_grab_at(x: i32, y: i32) -> Grab {
    match (x, y) {
        (3..=272, 30..) => Grab::Seek,
        (214..=271, 17..=29) => Grab::MiniVolume,
        _ => Grab::None,
    }
}
#[test]
fn mini_mode_answers_where_it_is_drawn() {
    use Button::*;
    for n in 0..5 {
        assert_eq!([147, 159].map(|x| mini_button_at(x + n * 13, 23)), [Key(n); 2]);
    }
    let bar = [10, 232, 243, 254, 265].map(|x| mini_button_at(x, 7));
    assert_eq!(bar, [Menu, Mini, Minimize, Shade, Close]);
    // the time, the song and the volume are no buttons
    assert_eq!([20, 90, 240].map(|x| mini_button_at(x, 23)), [None; 3]);
    assert!(mini_grab_at(240, 23) == Grab::MiniVolume && mini_grab_at(100, 32) == Grab::Seek);
    assert!(mini_grab_at(160, 23) == Grab::None && mini_grab_at(90, 23) == Grab::None);
}

#[derive(Default)]
pub(super) struct Controls {
    pub down: Cell<Option<Down>>,
    pub message: Message,
    pub grab: Cell<Grab>,
    /// Counts volume changes, so only the last of a movement is sent on.
    pub volume_serial: Cell<u32>,
    /// The volume before "mute".
    unmuted: Cell<f64>,
    sleep_at: Cell<Option<Instant>>,
    sleep_end: Cell<bool>,
    sleep_timer: RefCell<Option<glib::SourceId>>,
}

fn minutes(n: u32) -> String {
    match n {
        90 => "1 hour 30".into(),
        n => format!("{n} minutes"),
    }
}
pub(super) fn clock(ns: u64) -> String {
    match ns / 1_000_000 {
        ms if ms < 1000 => "0:00".into(),
        ms => duration(ms),
    }
}
/// "Artist - Title", the way it is copied and searched for.
fn name_of(t: &Track) -> String {
    if t.artist.is_empty() {
        t.title.clone()
    } else {
        format!("{} - {}", t.artist, t.title)
    }
}
/// A song's own page, on the services that have one.
pub(super) fn page_of(t: &Track) -> Option<String> {
    items::link_of("", t)
}
/// The address Spotify's own apps use for a shareable row.
pub(super) fn spotify_uri(t: &Track) -> Option<String> {
    let shareable = match t.kind.as_str() {
        "track" => !t.id.is_empty(),
        "album" | "artist" | "playlist" | "show" => catalog::valid_id(SP, &t.id),
        _ => false,
    };
    (t.service == SP && shareable).then(|| spotify::address(t))
}
#[test]
fn spotify_uris() {
    let song = |service, id: &str| Track { service, id: id.into(), ..Track::empty() };
    assert_eq!(spotify_uri(&song(SP, "4uLU6")).as_deref(), Some("spotify:track:4uLU6"));
    assert_eq!(spotify_uri(&song(YT, "4uLU6")), None);
    let id = "a".repeat(22);
    for kind in ["album", "artist", "playlist", "show"] {
        let item = Track { kind: kind.into(), ..song(SP, &id) };
        let uri = spotify_uri(&item).unwrap();
        assert_eq!(uri, format!("spotify:{kind}:{id}"));
        assert!(links::parse(&uri).is_some());
        assert!(spotify_uri(&Track { id: "a:b".into(), ..item }).is_none());
    }
}
/// The letter on a key, also on a keyboard set to Russian, say, or with Caps Lock on.
fn letter(e: &gtk::gdk::EventKey) -> Option<char> {
    // (a key can type nothing GTK knows, or two characters, like B on an Arabic keyboard)
    let typed = e.keyval().to_unicode();
    let small = typed.and_then(|c| c.to_lowercase().next());
    if let Some(c) = small.filter(char::is_ascii) {
        return Some(c);
    }
    let code = e.hardware_keycode();
    if cfg!(windows) {
        return (0x41..=0x5a)
            .contains(&code)
            .then(|| (code as u8).to_ascii_lowercase() as char);
    }
    for (first, row) in [(24, "qwertyuiop"), (38, "asdfghjkl"), (52, "zxcvbnm")] {
        if let Some(c) = code
            .checked_sub(first)
            .and_then(|i| row.chars().nth(i as usize))
        {
            return Some(c);
        }
    }
    None
}

impl App {
    /// Say something in the player's title for a moment.
    pub(super) fn flash(&self, text: &str, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        self.controls.message.replace(Some((
            popup::tr(self.language(), text).to_uppercase(),
            until,
        )));
        let view = self.views[0].clone();
        view.queue_draw();
        glib::timeout_add_local_once(Duration::from_millis(ms + 20), move || view.queue_draw());
    }

    // ---- sliders ------------------------------------------------------------------------
    /// Which slider is under a point of the player (in its own 275 × 116 pixels).
    pub(super) fn grab_at(&self, i: usize, x: i32, y: i32) -> Grab {
        if i == 4 && self.rolls.borrow().contains_key(&4) {
            let p = self.p.borrow();
            let there = !p.classic && p.art.look.has.eq_shade && (3..=11).contains(&y);
            return match x {
                61..=157 if there => Grab::BarVolume,
                164..=206 if there => Grab::BarBalance,
                _ => Grab::None,
            };
        }
        if i == 4 {
            return skin::sliders()
                .position(|xx| (xx..xx + 14).contains(&x))
                .filter(|_| (37..=103).contains(&y))
                .map_or(Grab::None, Grab::Band);
        }
        if i != 0 {
            return Grab::None;
        }
        if self.p.borrow().mini_bar() {
            return mini_grab_at(x, y);
        }
        if self.p.borrow().shaded {
            let own = self.p.borrow().classic;
            return if !own && (226..=244).contains(&x) && (2..=12).contains(&y) {
                Grab::Seek
            } else {
                Grab::None
            };
        }
        match (x, y) {
            (107..=175, 57..=70) => Grab::Volume,
            (177..=215, 57..=70) => Grab::Balance,
            (16..=264, 72..=82) => Grab::Seek,
            _ => Grab::None,
        }
    }
    /// A button goes down. What it does happens when it is let go, as in Winamp.
    pub(super) fn button_down(&self, window: usize, button: Button, at: (i32, i32)) {
        self.controls.down.set(Some(Down {
            window,
            button,
            at,
            since: Instant::now(),
        }));
        self.look_pressed(window, button)
    }
    /// The button in the bar of a window that isn't the player.
    pub(super) fn bar_at(&self, window: usize, x: i32, y: i32) -> Button {
        let w = self.windows[window].size().0 / 2;
        match window {
            0 => Button::None,
            _ if y < 0 || y >= ui::BARS[window] / 2 => Button::None,
            _ if x > w - 12 => Button::Close,
            2 | 4 if x > w - 25 => Button::Shade,
            _ => Button::None,
        }
    }
    pub(super) fn look_pressed(&self, window: usize, button: Button) {
        if window != 0 {
            let now = matches!(button, Button::Close | Button::Shade).then_some((window, button));
            if std::mem::replace(&mut self.p.borrow_mut().bar, now) != now {
                self.views[window].queue_draw()
            }
            if now.is_some() {
                return;
            }
        }
        let was = std::mem::replace(&mut self.p.borrow_mut().pressed, button);
        if was != button {
            self.views[0].queue_draw();
            self.views[4].queue_draw()
        }
    }
    /// The button at a place of a window, as the player looks now.
    pub(super) fn button_here(&self, window: usize, x: i32, y: i32) -> Button {
        let p = self.p.borrow();
        if window == 0 && p.mini_bar() {
            mini_button_at(x, y)
        } else {
            match button_at(window, p.classic, x, y) {
                Button::Logo if !p.has_logo() => Button::None,
                button => button,
            }
        }
    }
    /// The pointer moves with the button held. False: none is.
    pub(super) fn button_drag(&self, window: usize, x: i32, y: i32) -> bool {
        let Some(down) = self.controls.down.get() else {
            return false;
        };
        let bar = window != 0 && matches!(down.button, Button::Close | Button::Shade);
        let over = if bar {
            self.bar_at(window, x, y)
        } else {
            self.button_here(window, x, y)
        };
        let on = window == down.window && over == down.button;
        self.look_pressed(down.window, if on { down.button } else { Button::None });
        true
    }
    /// Let go: only on the button itself it counts.
    pub(super) fn button_up(self: &Rc<Self>) {
        let Some(down) = self.controls.down.take() else {
            return;
        };
        let on = {
            let p = self.p.borrow();
            p.pressed == down.button || p.bar == Some((down.window, down.button))
        };
        self.come_up(down.window, down.button, SEEN.saturating_sub(down.since.elapsed()));
        if !on {
            return;
        }
        match down.button {
            Button::Close if down.window != 0 => self.toggle(down.window),
            Button::Shade if down.window == 0 && self.mini.borrow().is_some() => self.mini_mode(),
            Button::Shade => self.shade(down.window),
            Button::Mini => self.mini_mode(),
            Button::Key(n) if self.p.borrow().mini_bar() => self.transport(n),
            Button::Minimize => self.minimize_group(),
            Button::Letter(n) => self.player_option(n),
            Button::Menu => self.menu(),
            Button::Logo => self.logo_switch(down.since),
            Button::Close => self.close_player(),
            _ => self.press(down.window, down.at.0, down.at.1),
        }
    }
    fn come_up(self: &Rc<Self>, window: usize, button: Button, after: Duration) {
        let a = self.clone();
        glib::timeout_add_local_once(after, move || {
            // (it may be held down again by now)
            let same = {
                let p = a.p.borrow();
                p.pressed == button || p.bar == Some((window, button))
            };
            if a.controls.down.get().is_none() && same {
                a.look_pressed(window, Button::None)
            }
        });
    }
    /// A key of the keyboard: its button moves too.
    fn tap(self: &Rc<Self>, n: i32) {
        self.look_pressed(0, Button::Key(n));
        self.come_up(0, Button::Key(n), SEEN);
        self.transport(n)
    }
    pub(super) fn slide(self: &Rc<Self>, x: i32, y: i32) {
        self.p.borrow_mut().held = self.controls.grab.get();
        match self.controls.grab.get() {
            Grab::None => return,
            Grab::Volume => {
                self.set_volume((x - 115) as f64 / 54.);
                return;
            }
            Grab::MiniVolume => {
                self.set_volume((x - 217) as f64 / 51.);
                return;
            }
            Grab::BarVolume => {
                self.set_volume((x as f64 - 62.5) / 94.);
                return;
            }
            Grab::BarBalance => {
                let v = (x as f32 - 165.5) / 20. - 1.;
                self.set_balance(if v.abs() < 0.12 { 0. } else { v })
            }
            Grab::Balance => self.set_balance((x - 197) as f32 / 12.),
            Grab::Seek => {
                let mut p = self.p.borrow_mut();
                let len = p.shown_time().1;
                if len <= 1 || p.queue.current().is_none() {
                    return;
                }
                let f = if p.mini_bar() {
                    (x - 4) as f64 / 267.
                } else if p.shaded {
                    (x - 228) as f64 / 14.
                } else {
                    (x - 32) as f64 / 217.
                }
                .clamp(0., 1.);
                p.seek = Some(f);
                drop(p);
                self.seek_says(f, len);
            }
            Grab::Band(n) => self.set_band(n, (69 - y) as f64 * 12. / 26.),
        }
        self.redraw()
    }
    pub(super) fn seek_says(&self, f: f64, len: u64) {
        let to = clock((len as f64 * f) as u64);
        self.flash(&format!("SEEK TO: {to}/{} ({:.0}%)", clock(len), f * 100.), 1200)
    }
    pub(super) fn seek_by(self: &Rc<Self>, steps: f64) {
        let p = self.p.borrow();
        if p.queue.current().is_some_and(Track::live) {
            return;
        }
        let (pos, len) = self.yt_recovery.get().map_or_else(|| p.time(), |r| (r.to, r.len));
        drop(p);
        if let Some(to) = seek_step(pos, len, steps) {
            self.seek_to(to as f64 / len as f64);
            self.flash(&format!("SEEK: {}", clock(to)), 1200)
        }
    }
    pub(super) fn volume_by(self: &Rc<Self>, steps: f64) {
        let now = self.p.borrow().vol;
        self.set_volume(now + steps * 0.05)
    }
    /// The mouse button is up: only now does the song jump.
    pub(super) fn slide_end(self: &Rc<Self>) {
        self.controls.grab.set(Grab::None);
        let held = std::mem::take(&mut self.p.borrow_mut().held);
        if held != Grab::None {
            self.redraw()
        }
        let (to, idle, len) = {
            let mut p = self.p.borrow_mut();
            let len = p.shown_time().1;
            (p.seek.take(), p.state() == State::Null, len)
        };
        if let Some(f) = to.filter(|_| idle) {
            // Nothing plays: the song starts from there.
            self.failures.set(0);
            self.resume_at.set(Some((len as f64 * f / 1e6) as u64));
            self.play();
        } else if let Some(f) = to {
            self.seek_to(f);
            self.redraw()
        }
    }
    pub(super) fn set_balance(&self, v: f32) {
        // The middle is easy to miss by a pixel.
        let v = if v.abs() < 0.09 { 0. } else { v.clamp(-1., 1.) };
        let mut p = self.p.borrow_mut();
        p.balance = v;
        p.apply();
        drop(p);
        let pct = (v.abs() * 100.).round();
        self.flash(
            &if v == 0. {
                "BALANCE: CENTER".to_string()
            } else {
                format!("BALANCE: {pct}% {}", if v < 0. { "LEFT" } else { "RIGHT" })
            },
            1200,
        )
    }
    /// A slider of the equalizer: 0 is the preamp, 1 to 10 the bands.
    pub(super) fn set_band(&self, n: usize, db: f64) {
        let db = (db.clamp(-12., 12.) * 10.).round() / 10.;
        let mut p = self.p.borrow_mut();
        p.gains[n] = db;
        p.apply();
        self.remember_eq(&p);
        drop(p);
        let name = match n {
            0 => "PREAMP".to_string(),
            n => format!("{} HZ", equalizer::LABELS[n - 1]),
        };
        self.flash(&format!("EQ {name}: {db:+.1} DB"), 1200);
        self.eq_note();
        self.redraw()
    }
    pub(super) fn toggle_mute(self: &Rc<Self>) {
        let vol = self.p.borrow().vol;
        if vol > 0. {
            self.controls.unmuted.set(vol);
            self.set_volume(0.);
            self.flash("MUTED  (CTRL+SHIFT+DOWN AGAIN TO UNMUTE)", 1800);
        } else {
            let back = self.controls.unmuted.get();
            self.set_volume(if back > 0. { back } else { 0.5 })
        }
    }

    // ---- order --------------------------------------------------------------------------
    /// Off, all songs, one song.
    pub(super) fn cycle_repeat(&self) {
        let mut p = self.p.borrow_mut();
        let q = &mut p.queue;
        (q.repeat, q.one) = match (q.repeat, q.one) {
            (false, false) => (true, false),
            (true, false) => (true, true),
            _ => (false, false),
        };
        let now = match (q.repeat, q.one) {
            (_, true) => "ONE SONG",
            (true, _) => "ALL",
            _ => "OFF",
        };
        drop(p);
        self.flash(&format!("REPEAT: {now}"), 1200);
        self.redraw()
    }
    pub(super) fn set_shuffle(&self, on: bool) {
        let mut p = self.p.borrow_mut();
        if p.queue.shuffle != on {
            p.queue.toggle_shuffle();
        }
        drop(p);
        self.flash(if on { "SHUFFLE: ON" } else { "SHUFFLE: OFF" }, 1200);
        self.refresh_queue()
    }
    pub(super) fn set_time_mode(&self, remaining: bool) {
        self.p.borrow_mut().remaining = remaining;
        self.flash(
            if remaining {
                "TIME: REMAINING"
            } else {
                "TIME: ELAPSED"
            },
            1200,
        );
        self.redraw()
    }
    pub(super) fn toggle_double(&self) {
        let double = self.player_width() >= 550;
        self.size(if double { 275 } else { 550 });
        self.flash(
            if double {
                "DOUBLESIZE: OFF"
            } else {
                "DOUBLESIZE: ON"
            },
            1200,
        )
    }

    // ---- sleep timer --------------------------------------------------------------------
    fn sleep_off(&self) {
        if let Some(t) = self.controls.sleep_timer.take() {
            t.remove()
        }
        self.controls.sleep_at.set(None);
        self.controls.sleep_end.set(false);
    }
    pub(super) fn sleep_in(self: &Rc<Self>, n: u32) {
        self.sleep_off();
        let wait = Duration::from_secs(n as u64 * 60);
        self.controls.sleep_at.set(Some(Instant::now() + wait));
        let weak = Rc::downgrade(self);
        let timer = glib::timeout_add_local_once(wait, move || {
            let Some(a) = weak.upgrade() else { return };
            a.controls.sleep_timer.take();
            a.controls.sleep_at.set(None);
            if a.p.borrow().state() == State::Playing {
                a.pause()
            }
            a.flash("SLEEP TIMER: GOOD NIGHT", 4000);
        });
        self.controls.sleep_timer.replace(Some(timer));
        self.flash(&format!("SLEEP TIMER: {}", minutes(n)), 2000);
    }
    /// The song is over and the timer was set to its end: stand on the next one, silent.
    pub(super) fn sleep_now(&self) -> bool {
        self.controls.sleep_end.replace(false)
    }
    pub(super) fn sleep_items(self: &Rc<Self>) -> gtk::Menu {
        let m = popup();
        let left = self.controls.sleep_at.get().map(|at| {
            at.saturating_duration_since(Instant::now())
                .as_secs()
                .div_ceil(60) as u32
        });
        let steps = [5, 15, 30, 45, 60, 90];
        // Tick the choice the time left belongs to.
        let on = left.and_then(|l| steps.into_iter().find(|&n| l <= n));
        for n in steps {
            self.tick(&m, &minutes(n), on == Some(n), move |a| a.sleep_in(n));
        }
        self.tick(&m, "End of this song", self.controls.sleep_end.get(), |a| {
            a.sleep_off();
            a.controls.sleep_end.set(true);
            a.flash("SLEEP TIMER: END OF THIS SONG", 2000)
        });
        if left.is_some() || self.controls.sleep_end.get() {
            sep(&m);
            let label = match left {
                Some(n) => format!("Turn off ({n} min left)"),
                None => "Turn off".into(),
            };
            self.item(&m, &label, |a| {
                a.sleep_off();
                a.flash("SLEEP TIMER: OFF", 1500)
            });
        }
        m
    }

    // ---- the playlist's own menus -------------------------------------------------------
    fn arrange(self: &Rc<Self>, change: impl FnOnce(&mut Queue)) {
        change(&mut self.p.borrow_mut().queue);
        self.playlist.tree.selection().unselect_all();
        self.refresh_queue()
    }
    pub(super) fn clear_playlist(self: &Rc<Self>) {
        self.arrange(|q| q.arrange(&[]));
        if self.p.borrow().state() == State::Null {
            self.p.borrow_mut().queue.settle();
            self.redraw()
        }
    }
    /// REM MISC: what can be cleaned up.
    pub(super) fn clean_menu(self: &Rc<Self>) {
        let m = popup();
        self.item(&m, "Remove duplicates", |a| {
            let mut n = 0;
            a.arrange(|q| n = q.dedupe());
            a.flash(
                &match n {
                    0 => "NO DUPLICATES".into(),
                    1 => "1 DUPLICATE REMOVED".into(),
                    n => format!("{n} DUPLICATES REMOVED"),
                },
                1500,
            )
        });
        self.item(&m, "Remove missing files", |a| {
            let gone = missing_files(&a.p.borrow().queue.tracks);
            a.remove_rows(&gone);
            a.flash(
                &match gone.len() {
                    0 => "NO FILES ARE MISSING".into(),
                    1 => "1 MISSING FILE REMOVED".into(),
                    n => format!("{n} MISSING FILES REMOVED"),
                },
                1500,
            )
        });
        self.show_menu(m);
    }
    /// SORT LIST.
    pub(super) fn sort_menu(self: &Rc<Self>) {
        if self.up_next_on() {
            return self.queue_window();
        }
        let m = popup();
        self.item(&m, "Randomize order", |a| a.arrange(Queue::randomize));
        self.item(&m, "Reverse order", |a| a.arrange(Queue::reverse));
        self.item(&m, "Sort by title", |a| {
            a.arrange(|q| q.sort_by(|t| natural(&t.title)))
        });
        self.item(&m, "Sort by artist", |a| {
            a.arrange(|q| q.sort_by(|t| natural(&t.artist)))
        });
        self.item(&m, "Sort by album", |a| {
            a.arrange(|q| q.sort_by(|t| (t.album.is_empty(), natural(&t.album))))
        });
        self.item(&m, "Sort by time", |a| a.arrange(|q| q.sort_by(|t| t.dur)));
        self.item(&m, "Sort by service", |a| {
            a.arrange(|q| q.sort_by(|t| NAMES.get(t.service).copied().unwrap_or("")))
        });
        self.item(&m, "Sort by file name", |a| {
            a.arrange(|q| {
                q.sort_by(|t| {
                    let file = t.uri.to_file_path().ok().filter(|_| t.service == 0);
                    natural(
                        &file
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .map_or(t.title.clone(), |n| n.to_string_lossy().into_owned()),
                    )
                })
            })
        });
        self.show_menu(m);
    }
    pub(super) fn list_menu(self: &Rc<Self>) {
        let m = popup();
        let up_next = self.up_next_on();
        self.tick(&m, "Show Up Next", up_next, |a| a.set_playlist_view(!a.up_next_on()));
        if self.p.borrow().queue.index().is_some() {
            self.item(&m, "Show current song", App::show_current_song);
        }
        if up_next {
            self.item(&m, "Queue window", |a| a.queue_window());
            self.item(&m, "Select none", |a| a.playlist_table().tree.selection().unselect_all());
            return self.show_menu(m);
        }
        sep(&m);
        let own = self.p.borrow().own.as_ref().map_or(0, |q| q.tracks.len());
        if own > 0 {
            let s = if own == 1 { "" } else { "s" };
            self.item(&m, &format!("Back to my playlist ({own} song{s})"), |a| a.back_to_playlist());
            sep(&m)
        }
        self.item(&m, "Queue window", |a| a.queue_window());
        let names: Vec<String> = self
            .cfg
            .borrow()
            .mixed_playlists
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let mine = popup();
        if names.is_empty() {
            popup::unavailable(&mine, "(none saved yet)")
        }
        for name in names {
            let n = name.clone();
            self.item(&mine, &name, move |a| {
                let rows: Vec<Track> = a
                    .cfg
                    .borrow()
                    .mixed_playlists
                    .iter()
                    .find(|p| p.name == n)
                    .map(|p| p.tracks.iter().filter_map(SavedTrack::to_track).collect())
                    .unwrap_or_default();
                a.replace(rows, None)
            });
        }
        sub(&m, "My playlists", mine);
        self.item(&m, "My lists...", |a| a.my_lists());
        self.item(&m, "Save playlist...", |a| a.save_list());
        self.item(&m, "Open playlist...", |a| a.open_list());
        self.item(&m, "Import playlist...", |a| a.import_list(None));
        self.item(&m, "Download playlist...", |a| {
            let songs = a.p.borrow().queue.tracks.clone();
            a.download_songs(songs, Some("Soranix playlist".into()))
        });
        self.item(&m, "Download a YouTube link...", |a| a.download_link());
        sep(&m);
        self.item(&m, "Open library...", |a| a.windows[3].present());
        self.item(&m, "Select none", |a| {
            a.playlist.tree.selection().unselect_all()
        });
        self.item(&m, "Clear playlist", |a| a.clear_playlist());
        self.show_menu(m);
    }
    /// The menu on a song: `rows` are places in the playlist. With `next` (in the queue window and
    /// on the player's title) the songs that come after it stay in their order.
    pub(super) fn song_menu(self: &Rc<Self>, rows: Vec<usize>, next: bool) {
        let (version, playing, has_current, songs) = {
            let p = self.p.borrow();
            let playing = next && rows.len() == 1 && p.queue.index() == rows.first().copied();
            let songs = rows.iter().filter_map(|&i| p.queue.tracks.get(i).cloned());
            (p.queue.version, playing, p.queue.current().is_some(), songs.collect::<Vec<Track>>())
        };
        let Some(first) = songs.first().cloned() else {
            return;
        };
        let m = popup();
        let play = rows[0];
        self.item(&m, "Play", move |a| {
            let row = song_menu_rows(&a.p.borrow().queue, version, &[play]).first().copied();
            if let Some(row) = row {
                a.play_row(row, next)
            }
        });
        let list = songs.clone();
        self.item(&m, "Add to queue", move |a| a.queue_tracks(list.clone()));
        if has_current {
            let list = songs.clone();
            self.item(&m, "Add to front of queue", move |a| a.queue_tracks_first(list.clone()));
        }
        let list = songs.clone();
        self.item(&m, "Add to Soranix playlist", move |a| a.enqueue(list.clone()));
        let list = songs.clone();
        self.item(&m, "Add to mixed playlist…", move |a| {
            a.add_to_mixed_playlist(list.clone())
        });
        if let Some(path) = first
            .uri
            .to_file_path()
            .ok()
            .filter(|_| first.service == 0 && songs.len() == 1)
        {
            self.item(&m, "Show in folder", move |a| a.show_in_folder(&path));
        }
        self.item(&m, "Remove from playlist   (Del)", move |a| {
            let current = {
                let p = a.p.borrow();
                !song_menu_rows(&p.queue, version, &rows).is_empty()
            };
            if current {
                a.remove_rows(&rows)
            }
        });
        let mut more: Actions = vec![];
        self.download_item(&mut more, &songs);
        self.keep_items(&mut more, &songs);
        if let [one] = &songs[..] {
            self.places_of(&mut more, one)
        }
        popup::fill(&m, more);
        let keep = match (songs.len(), playing) {
            (1, true) => self.playing_from(),
            (1, _) => kept::Kept::of(&first),
            _ => None,
        };
        if let Some(k) = keep {
            let name = if first.live() { "station" } else { &k.name };
            let label = format!("Add {name} to Favorites");
            self.item(&m, &label, move |a| a.keep_favorite(k.clone()));
        }
        let one = first.clone();
        self.item(&m, "Song info...", move |a| a.song_info(&one));
        self.selection_length_item(&m, &songs, true);
        sep(&m);
        sub(&m, "Sleep timer", self.sleep_items());
        self.share_items(&m, &songs, true);
        self.watch_liked(&m, &songs);
        popup::best_first(&m, &songs);
        self.song_mnemonics(&m);
        self.show_menu(m);
    }
    pub(super) fn selection_length_item(self: &Rc<Self>, m: &gtk::Menu, songs: &[Track], only_songs: bool) {
        let language = self.language();
        if let Some(text) = selection_length(songs, only_songs, language) {
            let label = popup::tr(language, "Selection length");
            let title = label.clone();
            self.item(m, &label, move |a| a.info(&title, &text));
        }
    }
    pub(super) fn share_items(self: &Rc<Self>, m: &gtk::Menu, songs: &[Track], only_songs: bool) {
        let share = popup();
        // A SoundCloud song kept from another day has to be asked for its page.
        let known = |t: &&Track| page_of(t).is_some() || t.service == 5;
        let paged: Vec<Track> = songs.iter().filter(known).cloned().collect();
        if !paged.is_empty() {
            let label = match paged.len() {
                1 => "Copy song link".to_string(),
                n => format!("Copy {n} song links"),
            };
            self.item(&share, &label, move |a| a.copy_links(paged.clone()));
        }
        let uris: Vec<String> = songs.iter().filter_map(spotify_uri).collect();
        if !uris.is_empty() {
            self.item(&share, "Copy Spotify URI", move |a| {
                copy(&uris.join("\n"));
                a.flash("SPOTIFY URI COPIED", 1500)
            });
        }
        let names: Vec<String> = songs.iter().map(name_of).collect();
        self.item(&share, "Copy \"Artist - Title\"", move |a| {
            copy(&names.join("\n"));
            a.flash("TITLE COPIED", 1500)
        });
        if let Some(path) = file_path_to_copy(songs, only_songs) {
            let label = popup::tr(self.language(), "Copy file path");
            self.item(&share, &label, move |a| {
                copy(&path);
                a.flash("File path copied", 1500)
            });
        }
        sub(m, "Share", share);
    }
    fn copy_links(self: &Rc<Self>, songs: Vec<Track>) {
        let (a, s) = (self.clone(), self.services.clone());
        let done = move |links: Vec<String>| match links.len() {
            0 => a.flash("NO LINK FOR THIS", 2000),
            n => {
                copy(&links.join("\n"));
                let many = format!("{n} LINKS COPIED");
                a.flash(if n == 1 { "LINK COPIED" } else { &many }, 1500)
            }
        };
        if songs.iter().all(|t| page_of(t).is_some()) {
            return done(songs.iter().filter_map(page_of).collect());
        }
        self.services.task(
            async move {
                let mut links = vec![];
                for t in songs {
                    let link = match page_of(&t) {
                        Some(l) => Some(l),
                        None => {
                            let page = s.dispatch(5, "trackLink", vec![json!(t.id)]).await;
                            page.ok().and_then(|v| v.as_str().map(String::from))
                        }
                    };
                    links.extend(link.filter(|l| !l.is_empty()))
                }
                links
            },
            done,
        )
    }
    pub(super) fn show_in_folder(&self, path: &Path) {
        #[cfg(windows)]
        let shown = explorer_select_arg(path).is_some_and(|arg| {
            use std::os::windows::process::CommandExt;
            // Explorer reads its own command line: the comma belongs to the switch.
            std::process::Command::new("explorer.exe")
                .raw_arg(arg)
                .spawn()
                .is_ok()
        });
        #[cfg(not(windows))]
        let shown = path
            .parent()
            .and_then(|d| url::Url::from_directory_path(d).ok())
            .is_some_and(|u| catalog::open(u.as_str()));
        if !shown {
            self.status("Cannot open the folder")
        }
    }
    /// Play a row of the playlist, or (`keep`) of what plays: the songs after it stay as listed.
    pub(super) fn play_row(self: &Rc<Self>, row: usize, keep: bool) {
        {
            let mut p = self.p.borrow_mut();
            if keep {
                p.queue.jump(row)
            } else {
                p.queue.select(row)
            }
        }
        self.failures.set(0);
        self.resume_at.set(None);
        self.play()
    }
    fn show_menu(&self, m: gtk::Menu) {
        self.translate_menu(&m);
        show(m)
    }

    // ---- the keyboard -------------------------------------------------------------------
    pub(super) fn key(self: &Rc<Self>, i: usize, e: &gtk::gdk::EventKey) -> glib::Propagation {
        use glib::Propagation::{Proceed, Stop};
        use gtk::gdk::{keys::constants as key, ModifierType as Mod};
        let held = |m: Mod| e.state().contains(m);
        let (ctrl, shift, alt) = (
            held(Mod::CONTROL_MASK),
            held(Mod::SHIFT_MASK),
            held(Mod::MOD1_MASK),
        );
        if held(Mod::SUPER_MASK) {
            return Proceed;
        }
        let code = e.keyval();
        let c = letter(e);
        if code == key::F1 && !ctrl && !alt {
            self.guide(None);
            return Stop;
        }
        // These two only move to the search box, so they also work while typing.
        if ctrl && !alt && !shift {
            if let Some(k @ ('k' | 'l' | 'f')) = c {
                self.focus_search(k == 'f');
                return Stop;
            }
        }
        let focus = gtk::prelude::GtkWindowExt::focused_widget(&self.windows[i]);
        if i == 3 && self.lib.sp_login.visible.get()
            && matches!(code, key::space | key::Return | key::KP_Enter)
            && focus.as_ref().is_some_and(|w| w.is::<gtk::Button>())
        {
            return Proceed;
        }
        // Typing in a box: every other key belongs to the box.
        if focus
            .as_ref()
            .is_some_and(|w| w.is::<gtk::Entry>() || w.is::<gtk::TextView>())
        {
            return Proceed;
        }
        let in_list = focus.as_ref().is_some_and(|w| w.is::<gtk::TreeView>());
        if ctrl && !alt {
            match code {
                key::Right if !shift => self.transport(4),
                key::Left if !shift => self.transport(0),
                key::Up if !shift => self.volume_by(1.),
                key::Down if shift => self.toggle_mute(),
                key::Down => self.volume_by(-1.),
                _ if shift => return Proceed,
                _ => match c {
                    Some('s') => {
                        let on = self.p.borrow().queue.shuffle;
                        self.set_shuffle(!on)
                    }
                    Some('r') => self.cycle_repeat(),
                    Some('t') => {
                        let on = self.p.borrow().remaining;
                        self.set_time_mode(!on)
                    }
                    Some('d') => self.toggle_double(),
                    Some('n') => self.new_playlist(),
                    Some('p') => self.settings(None),
                    Some('m') => self.mini_mode(),
                    Some('e') => self.toggle(4),
                    Some('v') => self.paste_link(),
                    Some('a') if i == 2 => self.playlist_table().tree.selection().select_all(),
                    _ => return Proceed,
                },
            }
            return Stop;
        }
        if alt && !ctrl {
            match code {
                key::Left => self.back(),
                key::Right => self.forward(),
                _ if c == Some('g') => self.toggle(4),
                _ if c == Some('s') => self.skin_browser(None),
                _ => return Proceed,
            }
            return Stop;
        }
        if ctrl || alt {
            return Proceed;
        }
        match code {
            key::space if !shift => {
                // (and never "clicks" the button that happens to have the focus)
                let idle = self.p.borrow().state() == State::Null;
                self.tap(if idle { 1 } else { 2 });
                return Stop;
            }
            key::Delete | key::BackSpace if i == 2 => {
                self.remove_selected();
                return Stop;
            }
            key::Escape if i > 0 && i != 3 => {
                self.toggle(i);
                return Stop;
            }
            key::Up | key::Down if !in_list => {
                self.volume_by(if code == key::Up { 1. } else { -1. });
                return Stop;
            }
            key::Left | key::Right if !in_list || shift => {
                self.seek_by(if code == key::Right { 1. } else { -1. });
                return Stop;
            }
            _ => {}
        }
        match c {
            Some('z') => self.tap(0),
            Some('x') => self.tap(1),
            Some('c') => self.tap(2),
            Some('v') => self.tap(3),
            Some('b') => self.tap(4),
            Some('l') => self.tap(5),
            Some('s') => {
                let on = self.p.borrow().queue.shuffle;
                self.set_shuffle(!on)
            }
            Some('r') => self.cycle_repeat(),
            _ => return Proceed,
        }
        Stop
    }
    pub(super) fn paste_link(self: &Rc<Self>) {
        let text = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).wait_for_text();
        match text.as_deref().and_then(links::pasted) {
            Some(t) => self.play_link(t),
            None => self.flash("NO LINK TO PLAY WAS COPIED", 2000),
        }
    }
}

/// The rows whose own file is no longer there.
fn missing_files(songs: &[Track]) -> Vec<usize> {
    let gone = |t: &Track| t.service == 0 && t.uri.to_file_path().is_ok_and(|p| !p.exists());
    (0..songs.len()).filter(|&i| gone(&songs[i])).collect()
}
#[test]
fn only_own_files_that_are_gone_count_as_missing() {
    let dir = tempfile::tempdir().unwrap();
    let here = dir.path().join("here.mp3");
    std::fs::write(&here, b"").unwrap();
    let own = |p: &Path| Track { uri: url::Url::from_file_path(p).unwrap(), ..Track::empty() };
    let song = catalog::track(YT, "aqz-KE-bpKQ").unwrap();
    let songs = [own(&here), own(&dir.path().join("gone.mp3")), song];
    assert_eq!(missing_files(&songs), [1]);
}

fn seek_step(pos: u64, len: u64, steps: f64) -> Option<u64> {
    if len <= 1 || !steps.is_finite() {
        return None;
    }
    let to = (pos as f64 + steps * 5e9).clamp(0., len as f64) as u64;
    (to != pos).then_some(to)
}

#[test]
fn relative_seek_clamps_to_the_track_and_needs_a_known_length() {
    let s = 1_000_000_000;
    assert_eq!(seek_step(12 * s, 20 * s, 1.), Some(17 * s));
    assert_eq!(seek_step(2 * s, 20 * s, -1.), Some(0));
    assert_eq!(seek_step(18 * s, 20 * s, 1.), Some(20 * s));
    assert_eq!(seek_step(20 * s, 20 * s, 1.), None);
    assert_eq!(seek_step(0, 1, 1.), None);
}

fn selection_length(songs: &[Track], only_songs: bool, language: usize) -> Option<String> {
    if !only_songs || songs.len() < 2 {
        return None;
    }
    let mut total: u64 = 0;
    let mut complete = true;
    for song in songs {
        if song.dur == 0 || song.live() {
            complete = false;
        } else {
            total = total.saturating_add(song.dur);
        }
    }
    let message = match (total, complete) {
        (0, _) => "None of the selected songs has a known length.",
        (_, false) => "The songs with a known length add up to {time}.",
        (_, true) => "Total length is {time}.",
    };
    Some(popup::tr(language, message).replace("{time}", &duration(total)))
}

#[test]
fn selection_length_counts_occurrences_and_reports_missing_durations() {
    let song = Track { dur: 1_832_750, ..Track::empty() };
    let missing = Track::empty();
    let station = Track { service: 3, dur: 30_000, ..Track::empty() };
    let two = [song.clone(), song.clone()];
    assert_eq!(selection_length(&two, true, 0).unwrap(), "Total length is 1:01:05.");
    assert_eq!(
        selection_length(&[song.clone(), missing.clone()], true, 0).unwrap(),
        "The songs with a known length add up to 30:32."
    );
    assert_eq!(
        selection_length(&[missing, station], true, 0).unwrap(),
        "None of the selected songs has a known length."
    );
    assert!(selection_length(&two, false, 0).is_none());
    assert!(selection_length(&[song], true, 0).is_none());
    assert!(selection_length(&[], true, 0).is_none());
}

#[test]
fn selection_length_translates_each_duration_message() {
    let song = Track { dur: 30_000, ..Track::empty() };
    let missing = Track::empty();
    for (songs, time) in [
        ([song.clone(), song.clone()], "1:00"),
        ([song, missing.clone()], "0:30"),
        ([missing.clone(), missing], ""),
    ] {
        let english = selection_length(&songs, true, 0).unwrap();
        for language in 1..5 {
            let message = selection_length(&songs, true, language).unwrap();
            assert_ne!(message, english);
            assert!(message.contains(time) && !message.contains("{time}"), "{message}");
        }
    }
}

thread_local! {
    static COPIED: RefCell<String> = const { RefCell::new(String::new()) };
}
fn file_path_to_copy(songs: &[Track], only_songs: bool) -> Option<String> {
    let [song] = songs else { return None };
    if !only_songs || song.service != 0 {
        return None;
    }
    let path = song.uri.to_file_path().ok()?.into_os_string().into_string().ok()?;
    (!path.contains('\0')).then_some(path)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn explorer_select_arg(path: &Path) -> Option<String> {
    let s = path.to_str()?;
    if s.is_empty() || !path.is_absolute() || s.contains(['"', '\0', '\r', '\n']) {
        return None;
    }
    Some(format!("/select,\"{s}\""))
}
/// Soranix's own "Copy link" is not a link to ask about.
pub(super) fn copied_here(text: &str) -> bool {
    COPIED.with(|c| *c.borrow() == text)
}
pub(super) fn copy(text: &str) {
    COPIED.with(|c| c.replace(text.trim().into()));
    gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).set_text(text)
}

/// Sorting as people read it: without case, and 2 before 10.
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Part {
    Number(u128),
    Text(String),
}
pub(super) fn natural(s: &str) -> impl Ord {
    let mut parts: Vec<Part> = vec![];
    let mut digits = String::new();
    let mut text = String::new();
    for c in s.trim().to_lowercase().chars() {
        if c.is_ascii_digit() && digits.len() < 30 {
            if !text.is_empty() {
                parts.push(Part::Text(std::mem::take(&mut text)))
            }
            digits.push(c)
        } else {
            if !digits.is_empty() {
                parts.push(Part::Number(digits.parse().unwrap_or(0)));
                digits.clear()
            }
            text.push(c)
        }
    }
    if !digits.is_empty() {
        parts.push(Part::Number(digits.parse().unwrap_or(0)))
    }
    if !text.is_empty() {
        parts.push(Part::Text(text))
    }
    parts
}

#[test]
fn sorting_counts_like_people_do() {
    let mut names = ["track 10", "Track 2", "01 intro", "abc", "Track 1"];
    names.sort_by_cached_key(|s| natural(s));
    assert_eq!(names, ["01 intro", "abc", "Track 1", "Track 2", "track 10"]);
}
#[test]
fn songs_have_links_only_where_there_is_a_page() {
    let song = catalog::link("https://music.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
    let page = page_of(&song).unwrap();
    assert_eq!(catalog::link(&page).unwrap().id, song.id);
    assert!(page_of(&Track::empty()).is_none());
}
#[test]
fn only_a_single_local_song_offers_its_file_path() {
    let path = if cfg!(windows) {
        r"C:\Music\Café #1 50%.wav"
    } else {
        "/music/Café #1 50%.wav"
    };
    let mut song = Track { uri: url::Url::from_file_path(path).unwrap(), ..Track::empty() };
    assert_eq!(file_path_to_copy(std::slice::from_ref(&song), true).as_deref(), Some(path));
    assert_eq!(file_path_to_copy(std::slice::from_ref(&song), false), None);
    assert_eq!(file_path_to_copy(&[song.clone(), song.clone()], true), None);
    assert_eq!(file_path_to_copy(&[], true), None);

    song.service = SP;
    assert_eq!(file_path_to_copy(std::slice::from_ref(&song), true), None);
    song.service = 0;
    song.uri = url::Url::parse("https://example.invalid/radio").unwrap();
    assert_eq!(file_path_to_copy(std::slice::from_ref(&song), true), None);
    let invalid = if cfg!(windows) { "file:///C:/a%00b.wav" } else { "file:///a%00b.wav" };
    song.uri = url::Url::parse(invalid).unwrap();
    assert_eq!(file_path_to_copy(&[song], true), None);
}

#[test]
fn explorer_select_rejects_quotes_newlines_and_relative_paths() {
    let abs = if cfg!(windows) {
        r"C:\Music\Song.mp3"
    } else {
        "/music/song.mp3"
    };
    assert_eq!(
        explorer_select_arg(Path::new(abs)),
        Some(format!("/select,\"{abs}\""))
    );
    for bad in [
        "",
        "relative/song.mp3",
        if cfg!(windows) {
            r#"C:\Music\" calc.exe"#
        } else {
            "/music/\" calc"
        },
        if cfg!(windows) {
            "C:\\Music\\a\nb.mp3"
        } else {
            "/music/a\nb.mp3"
        },
        if cfg!(windows) {
            "C:\\Music\\a\0b.mp3"
        } else {
            "/music/a\0b.mp3"
        },
    ] {
        assert!(explorer_select_arg(Path::new(bad)).is_none(), "{bad:?}");
    }
}
#[test]
fn every_drawn_button_answers_where_it_is_drawn() {
    use Button::*;
    for classic in [false, true] {
        for n in 0..5 {
            let x = if classic { 18 } else { 16 } + n * 23;
            for x in [x, x + 20] {
                assert_eq!(button_at(0, classic, x, 97), Key(n), "{classic} {x}");
            }
        }
        for (x, y, b) in [
            (147, 97, Key(5)),
            (186, 97, Shuffle),
            (224, 97, Repeat),
            (230, 64, Eq),
            (253, 64, List),
            (10, 7, Menu),
            (248, 7, Minimize),
            (258, 7, Shade),
            (268, 7, Close),
            // the sliders, the title and the space between are no buttons
            (140, 63, None),
            (100, 77, None),
            (137, 7, None),
            (133, 97, None),
        ] {
            assert_eq!(button_at(0, classic, x, y), b, "{classic} {x} {y}");
        }
        assert_eq!(button_at(4, classic, 20, 24), EqOn);
        assert_eq!(button_at(4, classic, 50, 24), EqAuto);
        assert_eq!(button_at(4, classic, 235, 24), Presets);
        assert_eq!(button_at(2, classic, 20, 97), None);
    }
}
