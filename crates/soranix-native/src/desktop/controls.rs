//! The player's small controls: sliders that are held, messages in the title, mute, repeat, the
//! sleep timer, the playlist's menus and the keyboard.
use super::popup::{popup, sep, show, sub};
use super::*;
use std::time::Instant;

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
}

#[derive(Default)]
pub(super) struct Controls {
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
        if i == 4 {
            return skin::sliders()
                .position(|xx| (xx..xx + 14).contains(&x))
                .filter(|_| (37..=103).contains(&y))
                .map_or(Grab::None, Grab::Band);
        }
        if i != 0 {
            return Grab::None;
        }
        if self.p.borrow().shaded {
            return if (226..=244).contains(&x) && (2..=12).contains(&y) {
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
    pub(super) fn slide(self: &Rc<Self>, x: i32, y: i32) {
        match self.controls.grab.get() {
            Grab::None => return,
            Grab::Volume => {
                self.set_volume((x - 114) as f64 / 54.);
                return;
            }
            Grab::Balance => self.set_balance((x - 196) as f32 / 12.),
            Grab::Seek => {
                let mut p = self.p.borrow_mut();
                let len = p.time().1;
                if len <= 1 || p.queue.current().is_none() {
                    return;
                }
                let f = if p.shaded {
                    (x - 228) as f64 / 14.
                } else {
                    (x - 30) as f64 / 219.
                }
                .clamp(0., 1.);
                p.seek = Some(f);
                drop(p);
                self.flash(
                    &format!(
                        "SEEK TO: {}/{} ({:.0}%)",
                        clock((len as f64 * f) as u64),
                        clock(len),
                        f * 100.
                    ),
                    1200,
                );
            }
            Grab::Band(n) => self.set_band(n, (69 - y) as f64 * 12. / 26.),
        }
        self.redraw()
    }
    /// The mouse button is up: only now does the song jump.
    pub(super) fn slide_end(self: &Rc<Self>) {
        self.controls.grab.set(Grab::None);
        let to = self.p.borrow_mut().seek.take();
        if let Some(f) = to {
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
        let double = self.views[0].width_request() >= 550;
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
        change(self.p.borrow_mut().list_mut());
        self.playlist.tree.selection().unselect_all();
        self.refresh_queue()
    }
    pub(super) fn clear_playlist(self: &Rc<Self>) {
        self.arrange(|q| q.arrange(&[]));
        if self.p.borrow().state() == State::Null {
            self.p.borrow_mut().list_mut().settle();
            self.redraw()
        }
    }
    pub(super) fn misc_menu(self: &Rc<Self>) {
        let m = popup();
        self.item(&m, "Clear playlist", |a| a.clear_playlist());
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
        sep(&m);
        self.item(&m, "Randomize order", |a| a.arrange(Queue::randomize));
        self.item(&m, "Reverse order", |a| a.arrange(Queue::reverse));
        self.item(&m, "Sort by title", |a| {
            a.arrange(|q| q.sort_by(|t| natural(&t.title)))
        });
        self.item(&m, "Sort by artist", |a| {
            a.arrange(|q| q.sort_by(|t| natural(&t.artist)))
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
        sep(&m);
        self.item(&m, "Open library...", |a| a.windows[3].present());
        self.item(&m, "Select none", |a| {
            a.playlist.tree.selection().unselect_all()
        });
        self.item(&m, "Clear playlist", |a| a.clear_playlist());
        self.show_menu(m);
    }
    /// The menu on a song: `rows` are places in the playlist, or in what plays (`next`).
    pub(super) fn song_menu(self: &Rc<Self>, rows: Vec<usize>, next: bool) {
        // (one and the same list, unless a list from the library plays)
        let (playing, next) = {
            let p = self.p.borrow();
            let playing = next && rows.len() == 1 && p.queue.index() == rows.first().copied();
            (playing, next && p.own.is_some())
        };
        let songs: Vec<Track> = {
            let p = self.p.borrow();
            let list = if next { &p.queue } else { p.list() };
            rows.iter()
                .filter_map(|&i| list.tracks.get(i).cloned())
                .collect()
        };
        let Some(first) = songs.first().cloned() else {
            return;
        };
        let m = popup();
        let row = rows[0];
        self.item(&m, "Play", move |a| a.play_row(row, next));
        let list = songs.clone();
        self.item(&m, "Add to queue", move |a| a.queue_tracks(list.clone()));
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
        let remove = match next {
            true => "Remove from what plays next",
            false => "Remove from playlist   (Del)",
        };
        self.item(&m, remove, move |a| a.remove_rows(&rows, next));
        let mut more: Actions = vec![];
        self.keep_items(&mut more, &songs);
        if let [one] = &songs[..] {
            self.places_of(&mut more, one)
        }
        for (label, f) in more {
            popup::add(&m, &label, f)
        }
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
        sep(&m);
        sub(&m, "Sleep timer", self.sleep_items());
        self.share_items(&m, &songs);
        self.show_menu(m);
    }
    pub(super) fn share_items(self: &Rc<Self>, m: &gtk::Menu, songs: &[Track]) {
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
        let names: Vec<String> = songs.iter().map(name_of).collect();
        self.item(&share, "Copy \"Artist - Title\"", move |a| {
            copy(&names.join("\n"));
            a.flash("TITLE COPIED", 1500)
        });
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
        let shown = {
            use std::os::windows::process::CommandExt;
            // Explorer reads its own command line: the comma belongs to the switch.
            std::process::Command::new("explorer.exe")
                .raw_arg(format!("/select,\"{}\"", path.display()))
                .spawn()
                .is_ok()
        };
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
                p.back_to_list();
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
        // These two only move to the search box, so they also work while typing.
        if ctrl && !alt && !shift {
            if let Some(k @ ('k' | 'l' | 'f')) = c {
                self.focus_search(k == 'f');
                return Stop;
            }
        }
        let focus = gtk::prelude::GtkWindowExt::focused_widget(&self.windows[i]);
        // Typing in a box: every other key belongs to the box.
        if focus
            .as_ref()
            .is_some_and(|w| w.is::<gtk::Entry>() || w.is::<gtk::TextView>())
        {
            return Proceed;
        }
        let in_list = focus.as_ref().is_some_and(|w| w.is::<gtk::TreeView>());
        let by = |sign: f64| {
            let vol = self.p.borrow().vol;
            self.set_volume(vol + sign * 0.05)
        };
        if ctrl && !alt {
            match code {
                key::Right if !shift => self.transport(4),
                key::Left if !shift => self.transport(0),
                key::Up if !shift => by(1.),
                key::Down if shift => self.toggle_mute(),
                key::Down => by(-1.),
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
                    Some('p') => self.settings_menu(),
                    Some('m') => self.mini_mode(),
                    Some('e') => self.toggle(4),
                    Some('v') => self.paste_link(),
                    Some('a') if i == 2 => self.playlist.tree.selection().select_all(),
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
                self.transport(if idle { 1 } else { 2 });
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
            key::Up | key::Down if !(in_list && i != 2) => {
                by(if code == key::Up { 1. } else { -1. });
                return Stop;
            }
            key::Left | key::Right => {
                let (pos, len) = self.p.borrow().time();
                if len > 1 {
                    let step = if code == key::Right { 5e9 } else { -5e9 };
                    let to = (pos as f64 + step).clamp(0., len as f64);
                    self.seek_to(to / len as f64);
                    self.flash(&format!("SEEK: {}", clock(to as u64)), 1200)
                }
                return Stop;
            }
            _ => {}
        }
        match c {
            Some('z') => self.transport(0),
            Some('x') => self.transport(1),
            Some('c') => self.transport(2),
            Some('v') => self.transport(3),
            Some('b') => self.transport(4),
            Some('l') => self.transport(5),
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
        match text.as_deref().and_then(links::parse) {
            Some(t) => self.play_link(t),
            None => self.flash("NO LINK TO PLAY WAS COPIED", 2000),
        }
    }
}
thread_local! {
    static COPIED: RefCell<String> = const { RefCell::new(String::new()) };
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
