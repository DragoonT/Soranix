use super::*;
use std::time::Instant;

pub(super) mod motion;
mod customize;
mod smart;
pub(super) mod themes;
mod upload;
mod view;
pub(super) mod window;
pub(super) use window::tint;

const LRCLIB: &str = "https://lrclib.net/api";
const AGENT: &str = concat!("Soranix/", env!("CARGO_PKG_VERSION"));
/// What stands in place of the lyrics of a song that has none to sing.
const INSTRUMENTAL: &str = "♪ Instrumental ♪";

/// Lyrics for a song, and the timing they need (as in `Kept`).
#[derive(Clone, Default, Debug, PartialEq)]
pub(super) struct Found {
    pub text: String,
    offset: i32,
    speed: f64,
}
impl From<String> for Found {
    fn from(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub struct Timing {
    lines: RefCell<Vec<(i64, String)>>,
    /// The lines with the times they came with; `lines` has them stretched by `speed`.
    raw: RefCell<Vec<(i64, String)>>,
    /// The song's lyrics when they have no times.
    plain: RefCell<String>,
    /// How much longer this version of the song is than the one the lyrics are for (0: the same).
    speed: Cell<f64>,
    /// "Sync" is on: the lines clicked so far, and where the song was then.
    taps: RefCell<Option<Vec<(usize, i64)>>>,
    /// Where this song's timing and lyrics are kept.
    song: RefCell<Option<PathBuf>>,
    current: Cell<Option<usize>>,
    offset: Cell<i32>,
    /// A line was clicked: the place in the song it goes to, until the song is there.
    goal: Cell<Option<(i64, Instant)>>,
    view: Rc<view::View>,
    pub(super) revision: Cell<u64>,
    timer: RefCell<Option<gtk::TickCallbackId>>,

    badge: gtk::Label,
    delay: gtk::Label,
}
fn keep(file: &Path, kept: &Kept) {
    let _ = std::fs::create_dir_all(kept_dir());
    if let Ok(text) = serde_json::to_vec(kept) {
        let _ = std::fs::write(file, text);
    }
}
fn timestamp(tag: &str) -> Option<i64> {
    let (m, s) = tag.split_once(':')?;
    let (s, f) = s.split_once('.').unwrap_or((s, ""));
    if !f.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let minutes = m.parse::<u32>().ok()?;
    let seconds = s.parse::<u8>().ok()?;
    if seconds >= 60 {
        return None;
    }
    let ms = f
        .bytes()
        .chain([b'0'; 3])
        .take(3)
        .fold(0, |v, b| v * 10 + (b - b'0') as i64);
    Some(i64::from(minutes) * 60000 + i64::from(seconds) * 1000 + ms)
}
fn parse(raw: &str) -> Vec<(i64, String)> {
    let mut lines = vec![];
    let mut offset = 0;
    for line in raw.trim_start_matches('\u{feff}').lines() {
        let mut text = line.trim();
        let tag = text
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .and_then(|s| s.split_once(':'));
        if let Some((_, value)) = tag.filter(|(name, _)| name.eq_ignore_ascii_case("offset")) {
            if let Ok(ms) = value.trim().parse::<i32>() {
                offset = i64::from(ms);
            }
            continue;
        }
        let mut times = vec![];
        while let Some((tag, rest)) = text.strip_prefix('[').and_then(|s| s.split_once(']')) {
            let Some(ms) = timestamp(tag) else { break };
            times.push(ms);
            text = rest.trim_start();
            if times.len() == 16 {
                break;
            }
        }
        for ms in times {
            lines.push((ms, text.to_owned()))
        }
    }
    // A positive LRC offset moves every line earlier, even if the tag comes last.
    for (ms, _) in &mut lines {
        *ms = ms.saturating_sub(offset).max(0);
    }
    lines.sort_by_key(|l| l.0);
    lines
}
/// What is kept for a song: the lyrics found or picked for it, and how they were lined up.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Kept {
    pub text: String,
    /// Picked by hand: never replaced by a search.
    pub picked: bool,
    /// The number LRCLIB has for picked ones.
    id: i64,
    offset: i32,
    speed: f64,
    /// This timing is a guess of Smart lyrics, not the user's own.
    smart: bool,
}
impl Kept {
    /// Lined up by hand.
    fn own_timing(&self) -> bool {
        !self.smart && (self.offset != 0 || self.speed != 0.)
    }
}
/// What to keep for a song when these lyrics are shown for it. `own_file`: the lyrics of a music
/// file are with the file already.
fn kept_now(old: &Kept, found: &Found, picked: Option<i64>, own_file: bool) -> Kept {
    // The timing goes on while the lyrics are the same.
    let same = match picked {
        Some(id) => old.picked && (old.id == id && id != 0 || old.text == found.text),
        None => old.own_timing() || old.text == found.text,
    };
    let guess = found.offset != 0 || found.speed != 0.;
    let (offset, speed, smart) = match same {
        true => (old.offset, old.speed, old.smart),
        false => (found.offset, found.speed, guess),
    };
    Kept {
        text: if picked.is_some() || !own_file {
            found.text.clone()
        } else {
            old.text.clone()
        },
        picked: picked.is_some() || old.picked,
        id: picked.unwrap_or(old.id),
        offset,
        speed,
        smart,
    }
}
/// Lines with their times as an .lrc file has them: "[01:23.45] text".
fn lrc(lines: &[(i64, String)]) -> String {
    let line = |(ms, text): &(i64, String)| {
        let cs = (*ms.max(&0)).saturating_add(5) / 10;
        let line = format!(
            "[{:02}:{:02}.{:02}] {text}",
            cs / 6000,
            cs / 100 % 60,
            cs % 100
        );
        line.trim_end().to_owned()
    };
    lines.iter().map(line).collect::<Vec<_>>().join("\n")
}
pub(super) fn is_timed(text: &str) -> bool {
    !parse(text).is_empty()
}
pub(super) fn kept_dir() -> PathBuf {
    root().join("lyrics")
}
/// The file for a song's lyrics. Its name says nothing about the song.
fn file_of(t: &Track) -> PathBuf {
    use sha2::Digest;
    // (a file has no id of its own)
    let own = if t.id.is_empty() {
        t.uri.as_str()
    } else {
        &t.id
    };
    let name = sha2::Sha256::digest(format!("{}:{own}", t.service));
    let name: String = name[..12].iter().map(|b| format!("{b:02x}")).collect();
    kept_dir().join(format!("{name}.json"))
}
pub(super) fn kept(t: &Track) -> Kept {
    std::fs::read(file_of(t))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
/// Forget the lyrics that were found by themselves; picked ones and timings stay.
pub(super) fn forget_found() {
    for file in std::fs::read_dir(kept_dir())
        .into_iter()
        .flatten()
        .flatten()
    {
        let own = std::fs::read(file.path())
            .ok()
            .and_then(|b| serde_json::from_slice::<Kept>(&b).ok())
            .is_some_and(|k| k.picked || k.own_timing());
        if !own {
            let _ = std::fs::remove_file(file.path());
        }
    }
}
fn stretched(raw: &[(i64, String)], speed: f64) -> Vec<(i64, String)> {
    let by = if speed > 0. { speed } else { 1. };
    raw.iter()
        .map(|(ms, text)| ((*ms as f64 * by).round() as i64, text.clone()))
        .collect()
}
/// The shift and the speed that put the clicked lines where the song was. `taps` are a line's
/// own time and the song's place, the last one clicked at the end.
fn line_up(taps: &[(i64, i64)], speed: f64) -> (i32, f64) {
    let mut speed = if speed > 0. { speed } else { 1. };
    if let [.., (t1, at1), (t2, at2)] = taps {
        // Far enough apart, two lines also tell how fast this version is.
        if (t2 - t1).abs() >= 8000 && (at2 - at1).abs() >= 5000 {
            let s = (at2 - at1) as f64 / (t2 - t1) as f64;
            if (0.7..=1.45).contains(&s) {
                speed = (s * 1000.).round() / 1000.
            }
        }
    }
    let shift = taps.last().map_or(0, |(t, at)| {
        ((*t as f64 * speed).round() as i64 - at).clamp(-600_000, 600_000) as i32
    });
    (shift, speed)
}

pub(super) use themes::NAMES as THEMES;
impl App {
    fn lyrics_theme(&self) -> &'static str {
        let cfg = self.cfg.borrow();
        THEMES
            .into_iter()
            .find(|name| *name == cfg.lyrics_theme && (*name != "Skin" || !self.p.borrow().classic))
            .unwrap_or("Default")
    }
    pub(super) fn lyrics_themes(self: &Rc<Self>) -> gtk::Menu {
        let menu = popup::popup();
        let selected = self.lyrics_theme();
        for name in THEMES {
            if name == "Skin" && self.p.borrow().classic {
                continue;
            }
            self.tick(&menu, name, selected == name, move |a| {
                a.cfg.borrow_mut().lyrics_theme = name.into();
                a.apply_lyrics_theme();
                a.save();
            });
        }
        menu
    }
    pub(super) fn apply_lyrics_theme(&self) {
        let name = self.lyrics_theme();
        window::letters_as_drawn(&self.lyrics_text, name == "Player");
        self.lyrics_text.set_widget_name(themes::id(name));
        self.timing.view.set_theme(name, self.lyrics_skin());
        self.timing.view.set_motion(motion::named(&self.cfg.borrow().lyrics_motion));
    }
    /// The ground and the letters of the skin's display, when there is a skin.
    fn lyrics_skin(&self) -> Option<([u8; 3], [u8; 3])> {
        let p = self.p.borrow();
        let colors = &p.art.look.colors;
        (!p.classic).then(|| (colors["lcdBg"], colors["lcdText"]))
    }

    /// The lyrics in their scrolling place.
    pub(super) fn lyrics_view(self: &Rc<Self>, scroll: &gtk::ScrolledWindow) {
        let weak = Rc::downgrade(self);
        self.timing.view.on_map(move || {
            if let Some(a) = weak.upgrade() {
                a.run_lyrics();
            }
        });
        let weak = Rc::downgrade(self);
        self.windows[6].connect_window_state_event(move |_, event| {
            if event.changed_mask().contains(gtk::gdk::WindowState::ICONIFIED) {
                if let Some(a) = weak.upgrade() {
                    a.run_lyrics();
                }
            }
            glib::Propagation::Proceed
        });
        let a = Rc::downgrade(self);
        self.timing.view.build(
            scroll,
            &self.lyrics_text,
            move |row| {
                if let Some(a) = a.upgrade() {
                    a.line_clicked(row)
                }
            },
        )
    }
    pub fn timing_controls(self: &Rc<Self>, f: &gtk::Fixed) {
        let t = &self.timing;
        for l in [&t.badge, &t.delay] {
            l.set_widget_name("timer");
            let a = Rc::downgrade(self);
            l.connect_draw(move |l, c| {
                let Some(a) = a.upgrade() else {
                    return glib::Propagation::Proceed;
                };
                let (w, h) = (l.allocated_width(), l.allocated_height());
                let style = l.style_context();
                gtk::render_background(&style, c, 0., 0., w as f64, h as f64);
                let text = l.text();
                if !skin::paint::number(&a.p.borrow(), c, (w, h), &text) {
                    let ink = style.color(l.state_flags());
                    c.set_source_rgb(ink.red(), ink.green(), ink.blue());
                    let wide = skin::glyph_width(&text);
                    let big = if wide * 2 <= w { 2 } else { 1 };
                    c.translate(((w - wide * big) / 2) as f64, ((h - 5 * big) / 2) as f64);
                    c.scale(big as f64, big as f64);
                    skin::display(c, &text, 0, 0)
                }
                glib::Propagation::Stop
            });
        }
        put(f, &t.badge, 404, 31, 68, 24);
        put(f, &t.delay, 38, 468, 54, 24);
        for (name, x, delta) in [("◀", 6, -100), ("▶", 148, 100)] {
            let a = self.clone();
            let b = button(name, move || {
                let t = &a.timing;
                t.offset
                    .set((t.offset.get() + delta).clamp(-600_000, 600_000));
                a.timing_changed();
            });
            b.set_tooltip_text(Some("Shift lyrics by 0.1 seconds (kept for this song)"));
            put(f, &b, x, 468, 28, 24);
        }
        let a = self.clone();
        let sync = button("Sync", move || a.sync_lyrics());
        sync.set_tooltip_text(Some(
            "Line the lyrics up: press, then click the line being sung right now.\n\
             A second line later in the song sets the speed too. Right-click: back to 0",
        ));
        let a = Rc::downgrade(self);
        sync.connect_button_press_event(move |_, e| match a.upgrade() {
            Some(a) if e.button() == 3 => {
                a.timing.offset.set(0);
                a.timing.speed.set(0.);
                a.timing.taps.take();
                a.timing_changed();
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        put(f, &sync, 96, 468, 48, 24);
        let a = self.clone();
        put(
            f,
            &button("Customize", move || a.customize_lyrics()),
            180,
            468,
            88,
            24,
        );
        let a = self.clone();
        put(
            f,
            &button("Search", move || a.search_lyrics()),
            272,
            468,
            72,
            24,
        );
        self.apply_lyrics_theme();
        self.set_lyrics("");
    }
    pub fn set_lyrics(self: &Rc<Self>, raw: &str) {
        if let Some(timer) = self.timing.timer.take() {
            timer.remove();
        }
        let t = &self.timing;
        t.revision.set(t.revision.get().wrapping_add(1));
        let lines = parse(raw);
        t.current.set(None);
        t.goal.take();
        t.taps.take();
        t.song.take();
        t.offset.set(0);
        t.speed.set(0.);
        t.delay.set_text("0.0s");
        t.raw.replace(lines.clone());
        t.plain.take();
        if lines.is_empty() {
            let none = raw.is_empty() || raw == INSTRUMENTAL;
            t.badge.set_text(if none { "—" } else { "PLAIN" });
            self.lyrics_text.set_text(if raw.is_empty() {
                "No lyrics found"
            } else {
                raw
            });
        } else {
            t.badge.set_text("SYNCED");
        }
        t.view.set(&lines, &self.lyrics_text);
        t.lines.replace(lines);
        self.tick_lyrics();
        self.run_lyrics();
    }
    /// Show a song's lyrics with its own timing, and keep them with it.
    /// `picked`: chosen by hand, with the number LRCLIB has for them.
    pub(super) fn song_lyrics(self: &Rc<Self>, t: &Track, found: &Found, picked: Option<i64>) {
        let old = kept(t);
        self.set_lyrics(&found.text);
        let time = &self.timing;
        if !is_timed(&found.text) && found.text != INSTRUMENTAL {
            time.plain.replace(found.text.clone());
        }
        time.song.replace(Some(file_of(t)));
        let new = kept_now(&old, found, picked, t.service == 0);
        time.offset.set(new.offset);
        time.speed.set(new.speed);
        if new != old && !new.text.is_empty() {
            keep(&file_of(t), &new)
        }
        self.show_timing()
    }
    /// Is this the song in the player?
    fn plays(&self, t: &Track) -> bool {
        self.p
            .borrow()
            .queue
            .current()
            .is_some_and(|now| file_of(now) == file_of(t))
    }
    fn pick_lyrics(self: &Rc<Self>, t: &Track, row: &smart::Row) {
        let found = Found::from(row.text().to_owned());
        if self.plays(t) {
            self.song_lyrics(t, &found, Some(row.id))
        } else {
            keep(
                &file_of(t),
                &kept_now(&kept(t), &found, Some(row.id), t.service == 0),
            )
        }
    }
    /// Forget the picked lyrics, and the timing made for them.
    fn unpick_lyrics(self: &Rc<Self>, t: &Track) {
        let _ = std::fs::remove_file(file_of(t));
        if self.plays(t) {
            self.load_lyrics(t)
        }
    }
    /// The lyrics that are shown for this song, with the timing they have now.
    fn lyrics_showing(&self, t: &Track) -> String {
        let time = &self.timing;
        if time.song.borrow().as_ref() != Some(&file_of(t)) {
            return String::new();
        }
        let lines = time.lines.borrow();
        if lines.is_empty() {
            return time.plain.borrow().clone();
        }
        let by = i64::from(time.offset.get());
        let lines: Vec<_> = lines
            .iter()
            .map(|(ms, text)| (ms - by, text.clone()))
            .collect();
        lrc(&lines)
    }
    fn show_timing(&self) {
        let t = &self.timing;
        t.lines.replace(stretched(&t.raw.borrow(), t.speed.get()));
        t.current.set(None);
        t.view.restart();
        t.delay
            .set_text(&format!("{:+.1}s", t.offset.get() as f64 / 1000.));
        self.tick_lyrics();
    }
    /// The timing was changed by hand: it stays with the song.
    fn timing_changed(&self) {
        self.show_timing();
        let t = &self.timing;
        if let Some(file) = &*t.song.borrow() {
            let mut kept: Kept = std::fs::read(file)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            kept.smart = false;
            kept.offset = t.offset.get();
            kept.speed = t.speed.get();
            keep(file, &kept)
        }
    }
    fn sync_lyrics(&self) {
        let t = &self.timing;
        if t.taps.take().is_some() {
            self.flash("SYNC: DONE", 1200)
        } else if t.raw.borrow().is_empty() {
            self.flash("NO SYNCED LYRICS TO LINE UP", 2000)
        } else {
            t.taps.replace(Some(vec![]));
            self.flash("SYNC: CLICK THE LINE BEING SUNG RIGHT NOW", 4000)
        }
    }
    /// A line was clicked (0: the music before the first one): go there in the song.
    fn line_clicked(self: &Rc<Self>, row: usize) {
        let t = &self.timing;
        if t.taps.borrow().is_some() {
            if let Some(line) = row.checked_sub(1) {
                self.tap_line(line)
            }
            return;
        }
        let (state, len) = {
            let p = self.p.borrow();
            (p.state(), p.time().1)
        };
        if !matches!(state, State::Playing | State::Paused) || len <= 1 {
            return;
        }
        let own = row
            .checked_sub(1)
            .and_then(|i| t.lines.borrow().get(i).map(|l| l.0));
        // (lyrics of a longer version: not past the end, that would start the next song)
        let end = (len / 1_000_000) as i64 - 1000;
        let to = own.map_or(0, |ms| (ms - i64::from(t.offset.get())).min(end).max(0));
        self.seek_to(to as f64 * 1e6 / len as f64);
        t.goal.set(Some((to, Instant::now())));
        self.run_lyrics();
        self.flash(
            &format!("SEEK: {}:{:02}", to / 60_000, to / 1000 % 60),
            1200,
        );
        t.view.follow();
        self.tick_lyrics()
    }
    /// The song was moved in another way than by a line.
    pub(super) fn forget_goal(&self) {
        self.timing.goal.take();
    }
    pub(super) fn lyrics_seek(self: &Rc<Self>, to: i64) {
        if !self.timing.lines.borrow().is_empty() {
            self.timing.goal.set(Some((to, Instant::now())));
            self.run_lyrics();
        }
    }
    /// Where the song is, in milliseconds. After a click on a line it is there at once, also
    /// while the player is still on its way.
    fn lyrics_time(&self) -> i64 {
        let now = (self.p.borrow().time().0 / 1_000_000) as i64;
        let t = &self.timing;
        match t.goal.get() {
            Some((to, since)) => match on_the_way(now, to, since.elapsed()) {
                true => to,
                false => {
                    t.goal.take();
                    now
                }
            },
            None => now,
        }
    }
    fn tap_line(&self, line: usize) {
        let now = (self.p.borrow().time().0 / 1_000_000) as i64;
        let t = &self.timing;
        let (offset, speed, two) = {
            let mut taps = t.taps.borrow_mut();
            let Some(taps) = taps.as_mut() else {
                return;
            };
            taps.retain(|(i, _)| *i != line);
            taps.push((line, now));
            let raw = t.raw.borrow();
            let places: Vec<_> = taps
                .iter()
                .filter_map(|(i, at)| raw.get(*i).map(|r| (r.0, *at)))
                .collect();
            let (offset, speed) = line_up(&places, t.speed.get());
            (offset, speed, taps.len() > 1 && speed != 1.)
        };
        t.offset.set(offset);
        t.speed.set(if speed == 1. { 0. } else { speed });
        self.timing_changed();
        let shift = offset as f64 / 1000.;
        if two {
            t.taps.take();
            self.flash(
                &format!("SYNCED: SHIFT {shift:.1}S, SPEED X{speed:.2}"),
                3000,
            )
        } else {
            self.flash(
                &format!(
                    "SYNCED: {shift:.1}S - CLICK A LATER LINE FOR THE SPEED, OR SYNC TO FINISH"
                ),
                4000,
            )
        }
    }
    pub fn tick_lyrics(&self) {
        let t = &self.timing;
        let lines = t.lines.borrow();
        if lines.is_empty() {
            return;
        }
        let ms = self.lyrics_time().saturating_add(i64::from(t.offset.get()));
        let idx = lines.partition_point(|l| l.0 <= ms);
        let start = idx.checked_sub(1).map_or(0, |i| lines[i].0);
        let gap = lines.get(idx).map(|l| l.0.saturating_sub(start));
        let fill = fill_index(&t.view.text(idx), ms.saturating_sub(start).max(0), gap);
        t.current.set(Some(idx));
        t.view.step(idx, fill, gap)
    }
    fn lyrics_visible(&self) -> bool {
        self.on_show(6) && self.timing.view.is_seen() && !self.timing.lines.borrow().is_empty()
    }
    pub(super) fn run_lyrics(self: &Rc<Self>) {
        let t = &self.timing;
        if !self.lyrics_visible() {
            if let Some(timer) = t.timer.take() {
                timer.remove();
            }
            return;
        }
        self.tick_lyrics();
        let moving = |a: &App| {
            a.p.borrow().state() == State::Playing
                || a.timing.goal.get().is_some()
                || a.timing.view.moving()
        };
        if t.timer.borrow().is_some() || !moving(self) {
            return;
        }
        let weak = Rc::downgrade(self);
        t.timer.replace(Some(t.view.each_frame(move || {
            let Some(a) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if a.lyrics_visible() {
                // Give a paused seek a last update at its actual position before stopping.
                a.tick_lyrics();
                if moving(&a) {
                    return glib::ControlFlow::Continue;
                }
            }
            a.timing.timer.take();
            glib::ControlFlow::Break
        })));
    }
}

/// Is the player still on its way to the line that was clicked?
fn on_the_way(now: i64, to: i64, since: Duration) -> bool {
    let offset = now.saturating_sub(to);
    let there = (0..2500).contains(&offset);
    !there && since < Duration::from_secs(3)
}
#[test]
fn a_clicked_line_is_shown_until_the_song_is_there() {
    let secs = Duration::from_secs;
    // Still at the old place, then a little before the line, then in it.
    assert!(on_the_way(90_000, 12_300, secs(0)));
    assert!(on_the_way(12_280, 12_300, secs(1)));
    assert!(!on_the_way(12_300, 12_300, secs(0)));
    // It never got there.
    assert!(!on_the_way(90_000, 12_300, secs(4)));
    // Extreme timestamps never overflow.
    assert!(!on_the_way(i64::MAX, i64::MAX, secs(0)));
    assert!(!on_the_way(i64::MIN, i64::MIN, secs(4)));
    assert!(!lrc(&[(i64::MAX, "end".into())]).is_empty());
}

#[test]
fn a_seek_that_stops_just_before_a_lyric_line_eventually_shows_the_actual_line() {
    assert!(!on_the_way(12_280, 12_300, Duration::from_secs(3)));
}

impl Timing {
    pub(super) fn active_line(&self) -> Option<String> {
        let i = self.current.get()?.checked_sub(1)?;
        Some(self.lines.borrow().get(i)?.1.clone())
    }
}

// Like the original player, estimate progress within a line without stretching
// short phrases across instrumental gaps. Split only at UTF-8 boundaries.
fn fill_index(text: &str, elapsed: i64, gap: Option<i64>) -> usize {
    let count = text.chars().filter(|c| !c.is_whitespace()).count() as i64;
    let duration = (85 * count).max(1200).min(gap.unwrap_or(i64::MAX)).max(1);
    if elapsed >= duration {
        return text.len();
    }
    text.char_indices()
        .filter(|(_, c)| !c.is_whitespace())
        .nth((elapsed * count / duration) as usize)
        .map_or(text.len(), |(i, _)| i)
}

/// The song in the title of an upload: "Artist - Song (Official Video)" on "ArtistVEVO".
pub(super) fn video_song(title: &str, channel: &str) -> (String, String) {
    const TAGS: [&str; 19] = [
        "official",
        "lyric",
        "lyrics",
        "letra",
        "audio",
        "video",
        "visualizer",
        "visualiser",
        "hd",
        "hq",
        "4k",
        "1080p",
        "mv",
        "explicit",
        "coded",
        "feat",
        "ft",
        "featuring",
        "with",
    ];
    let word = |c: char| !c.is_alphanumeric();
    // Brackets that say something about the upload go; "(Reprise)" stays.
    let (mut t, mut rest) = (String::new(), title);
    while let Some(i) = rest.find(['(', '[', '【']) {
        let open = rest[i..].chars().next().map_or(1, char::len_utf8);
        let Some(j) = rest[i + open..].find([')', ']', '】']) else {
            break;
        };
        let j = i + open + j;
        let close = rest[j..].chars().next().map_or(1, char::len_utf8);
        let inner = rest[i + open..j].to_lowercase();
        let first = inner.split(word).next().unwrap_or("").to_owned();
        let tagged = inner.split(word).any(|w| TAGS[..15].contains(&w))
            || TAGS[15..].contains(&first.as_str());
        t.push_str(if tagged {
            &rest[..i]
        } else {
            &rest[..j + close]
        });
        rest = &rest[j + close..];
    }
    t.push_str(rest);
    for cut in [" | ", " • ", " // "] {
        if let Some(i) = t.find(cut) {
            t.truncate(i)
        }
    }
    t.retain(|c| !matches!(c, '"' | '“' | '”'));
    let mut t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let drop_end = |t: &mut String, end: &str| {
        let at = t.len().saturating_sub(end.len());
        let found = at > 0 && t.is_char_boundary(at) && t[at..].eq_ignore_ascii_case(end);
        if found {
            t.truncate(at);
            let short = t.trim_end_matches([' ', '-']).len();
            t.truncate(short)
        }
        found
    };
    for end in [
        " official music video",
        " official lyric video",
        " official video",
        " official audio",
        " lyric video",
        " lyrics",
        " audio",
    ] {
        if drop_end(&mut t, end) {
            break;
        }
    }
    let mut artist = channel.trim().to_owned();
    drop_end(&mut artist, " - Topic");
    if artist.len() > 4 && artist.ends_with("VEVO") {
        artist.truncate(artist.len() - 4);
        // "RickAstley" is two words
        let mut spaced = String::new();
        for c in artist.chars() {
            if c.is_uppercase() && spaced.ends_with(|p: char| p.is_lowercase()) {
                spaced.push(' ')
            }
            spaced.push(c)
        }
        artist = spaced
    }
    for end in [" official", " music", " tv", " channel"] {
        drop_end(&mut artist, end);
    }
    let dash = [" - ", " – ", " — ", " ~ "]
        .iter()
        .filter_map(|d| t.find(d).map(|i| (i, d.len())))
        .min();
    if let Some((i, n)) = dash.filter(|(i, _)| *i > 0) {
        artist = t[..i].trim().to_owned();
        t = t[i + n..].trim().to_owned()
    }
    // (ASCII letters keep their length, so the places are the same in both)
    let low = t.to_ascii_lowercase();
    if let Some(i) = [" feat. ", " feat ", " ft. ", " ft ", " featuring "]
        .iter()
        .filter_map(|w| low.find(w))
        .min()
    {
        t.truncate(i)
    }
    let low = artist.to_ascii_lowercase();
    if let Some(i) = [",", "&", " x ", " feat", " ft", " vs"]
        .iter()
        .filter_map(|w| low.find(w))
        .min()
        .filter(|i| *i > 0)
    {
        artist.truncate(i)
    }
    let t = if t.is_empty() { title.trim() } else { t.trim() };
    (t.to_owned(), artist.trim().to_owned())
}
/// A title without what differs between releases of the same recording.
fn loose(title: &str) -> String {
    let (mut t, _) = video_song(title, "");
    if let Some((song, rest)) = title.rsplit_once(" - ") {
        if rest.to_lowercase().contains("remaster") {
            t = video_song(song, "").0
        }
    } else if let Some((song, rest)) = title.split_once(['(', '[']) {
        if rest.to_lowercase().contains("remaster") && !song.trim().is_empty() {
            t = song.to_owned()
        }
    }
    let plain: String = t
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    if plain.is_empty() {
        title.trim().to_lowercase()
    } else {
        plain
    }
}

// LRCLIB sometimes lists several studio, live and excerpt versions together.
fn best_match<'a>(rows: &'a [Value], t: &Track, artist_known: bool) -> Option<&'a str> {
    let mut candidate_artist = None;
    let mut best = None;
    for row in rows {
        let eq = |key: &str, value: &str| {
            row[key]
                .as_str()
                .is_some_and(|name| name.trim().eq_ignore_ascii_case(value.trim()))
        };
        if !row["trackName"]
            .as_str()
            .is_some_and(|name| loose(name) == loose(&t.title))
        {
            continue;
        }
        let delta = if t.dur == 0 {
            // Keep provider order instead of treating zero as a target duration.
            0
        } else if let Some(seconds) = row["duration"].as_f64() {
            ((seconds * 1000.) as u64).abs_diff(t.dur)
        } else {
            continue;
        };
        if delta > 5000 {
            continue;
        }
        if !artist_known {
            // Title alone is ambiguous. Require a near-exact length and one artist.
            if t.dur == 0 || delta > 2000 {
                continue;
            }
            let Some(name) = row["artistName"].as_str().filter(|s| !s.trim().is_empty()) else {
                continue;
            };
            if !eq("artistName", candidate_artist.get_or_insert(name)) {
                return None;
            }
        }
        let synced = row["syncedLyrics"]
            .as_str()
            .filter(|s| !parse(s).is_empty());
        let Some(value) = synced
            .or_else(|| row["plainLyrics"].as_str())
            .filter(|s| !s.trim().is_empty())
        else {
            continue;
        };
        let score = (
            synced.is_none(),
            !eq("trackName", &t.title),
            artist_known && !eq("artistName", &t.artist),
            delta,
            !t.album.is_empty() && !eq("albumName", &t.album),
        );
        if best.is_none_or(|(old, _)| score < old) {
            best = Some((score, value));
        }
    }
    best.map(|(_, text)| text)
}

/// Lyrics from the public collections. `smart`: Smart lyrics are on.
pub(super) async fn public_lyrics(client: &reqwest::Client, t: &Track, smart: bool) -> Found {
    if smart {
        let found = smart::find(client, t).await;
        if !found.text.is_empty() {
            return found;
        }
    } else {
        let found = simple_lyrics(client, t).await;
        if !found.is_empty() {
            return found.into();
        }
    }
    if t.service == YT {
        return ytm::lyrics(&t.id).await.unwrap_or_default().into();
    }
    Found::default()
}
async fn simple_lyrics(client: &reqwest::Client, t: &Track) -> String {
    let found = lyrics_of(client, t).await;
    // An upload's title: look for the song in it.
    if found.is_empty() && matches!(t.service, YT | 5) {
        let mut song = t.clone();
        (song.title, song.artist) = video_song(&t.title, &t.artist);
        if song.title != t.title || song.artist != t.artist {
            return lyrics_of(client, &song).await;
        }
    }
    found
}
async fn lyrics_of(client: &reqwest::Client, t: &Track) -> String {
    let artist_known = !t.artist.trim().is_empty() && !(t.service == YT && ytm::missing_artist(t));
    if !t.title.trim().is_empty() && (artist_known || t.dur > 0) {
        let mut request = client
            .get(format!("{LRCLIB}/search"))
            .header("User-Agent", AGENT)
            .timeout(Duration::from_secs(8))
            .query(&[("track_name", t.title.trim())]);
        if artist_known {
            request = request.query(&[("artist_name", t.artist.trim())]);
        }
        if let Ok(Value::Array(rows)) = catalog::request(request).await {
            if let Some(text) = best_match(&rows, t, artist_known) {
                return text.into();
            }
        }
    }
    String::new()
}

#[test]
fn match_versions_without_preferring_a_short_clip() {
    let mut t = Track::empty();
    t.title = "Ball Tongue".into();
    t.artist = "Korn".into();
    let mut rows = vec![
        json!({"trackName":"Ball Tongue","artistName":"Korn","duration":269,"plainLyrics":"plain"}),
        json!({"trackName":"Ball Tongue","artistName":"Korn","duration":269,"syncedLyrics":"[00:42.24] timed"}),
        json!({"trackName":"Ball Tongue","artistName":"Korn","duration":5,"syncedLyrics":"[00:01] clip"}),
    ];
    assert_eq!(best_match(&rows, &t, true), Some("[00:42.24] timed"));
    assert!(best_match(&rows, &t, false).is_none());
    t.dur = 269000;
    assert_eq!(best_match(&rows, &t, false), Some("[00:42.24] timed"));
    rows.push(json!({"trackName":"Ball Tongue","artistName":"Other","duration":269,"syncedLyrics":"[00:00] other"}));
    assert!(best_match(&rows, &t, false).is_none());
    t.dur = 240000;
    assert!(best_match(&rows, &t, true).is_none());
}

#[test]
fn fill_respects_multibyte_text_and_next_line() {
    assert_eq!(fill_index("á bc", 300, Some(900)), 3);
    assert_eq!(fill_index("á bc", 900, Some(900)), 5);
    assert_eq!(fill_index("test", 1200, Some(10000)), 4);
}

#[test]
fn sync_tags_are_sorted_and_fractional_seconds_preserved() {
    assert_eq!(
        parse("[ar:Test]\n[01:02.015][00:01.2] A\n[00:03.45] B\n[99:90] C"),
        vec![(1200, "A".into()), (3450, "B".into()), (62015, "A".into())]
    );
}

#[test]
fn playback_applies_an_lrc_offset_to_every_line() {
    let source = concat!(
        "\u{feff}[00:00.200] First\n[00:01.2][00:02.015] Later\n",
        "[OFFSET:+500]\n[00:03.45] Last",
    );
    assert_eq!(
        parse(source),
        [
            (0, "First".into()),
            (700, "Later".into()),
            (1515, "Later".into()),
            (2950, "Last".into()),
        ]
    );
    assert_eq!(
        parse("[offset:-500]\n[00:01.0] First"),
        [(1500, "First".into())]
    );
    assert_eq!(
        parse("[offset:unknown]\n[00:01.0] First"),
        [(1000, "First".into())]
    );
}

#[test]
fn timing_stays_with_its_lyrics() {
    let found = |text: &str, offset: i32| Found {
        text: text.into(),
        offset,
        speed: 0.,
    };
    let guess = kept_now(&Kept::default(), &found("a", -20_000), None, false);
    assert!(guess.smart && guess.offset == -20_000 && !guess.own_timing());
    // Shown again from the file, where the guess is.
    assert_eq!(kept_now(&guess, &found("a", 0), None, false), guess);
    let own = Kept {
        offset: 500,
        smart: false,
        ..guess
    };
    assert_eq!(
        kept_now(&own, &found("b", -20_000), None, false).offset,
        500
    );
    // Other lyrics are picked: their timing starts anew, and goes on when they are picked again.
    let pick = kept_now(&own, &found("c", 0), Some(7), false);
    assert_eq!((pick.offset, pick.picked, pick.id), (0, true, 7));
    let moved = Kept {
        offset: 300,
        ..pick
    };
    assert_eq!(kept_now(&moved, &found("c", 0), Some(7), false), moved);
    assert_eq!(kept_now(&moved, &found("d", 0), Some(8), false).offset, 0);
    // A file's own lyrics stay in the file.
    assert_eq!(
        kept_now(&Kept::default(), &found("a", 0), None, true).text,
        ""
    );
    assert_eq!(
        lrc(&[
            (83_449, "a".into()),
            (3_600_000, String::new()),
            (-5, "b".into())
        ]),
        "[01:23.45] a\n[60:00.00]\n[00:00.00] b"
    );
}
#[test]
fn songs_in_upload_titles() {
    let is = |title: &str, channel: &str, song: &str, artist: &str| {
        assert_eq!(
            video_song(title, channel),
            (song.into(), artist.into()),
            "{title}"
        )
    };
    is(
        "Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)",
        "RickAstleyVEVO",
        "Never Gonna Give You Up",
        "Rick Astley",
    );
    is("Halo", "BeyonceVEVO", "Halo", "Beyonce");
    is(
        "Yellow [Official Audio]",
        "Coldplay - Topic",
        "Yellow",
        "Coldplay",
    );
    is("A & B - Song ft. Someone | Live 2024", "X", "Song", "A");
    is("Run (Reprise)", "Band", "Run (Reprise)", "Band");
    is("Björk – Jóga (feat. Ünal", "x", "Jóga (feat. Ünal", "Björk");
    is("(Official Video)", "", "(Official Video)", "");
    is("İ - ß feat. é", "É", "ß", "İ");
    assert_eq!(loose("One - Remastered 2011"), loose("One"));
    assert_eq!(loose("One (2011 Remaster)"), loose("ONE"));
    assert_ne!(loose("One (Live)"), loose("One"));
}
#[test]
fn lining_up_by_clicks() {
    // One line: only the shift. It shows when time * speed = place + shift.
    assert_eq!(line_up(&[(10_000, 12_500)], 0.), (-2_500, 1.));
    // Two lines far apart: this version is 10% slower.
    let (shift, speed) = line_up(&[(10_000, 13_000), (110_000, 123_000)], 0.);
    assert_eq!((shift, speed), (-2_000, 1.1));
    // Too close, or no speed a song can have: only the last one counts.
    assert_eq!(
        line_up(&[(10_000, 10_000), (12_000, 13_000)], 0.),
        (-1_000, 1.)
    );
    assert_eq!(
        line_up(&[(10_000, 10_000), (30_000, 100_000)], 0.),
        (-70_000, 1.)
    );
    let raw = [(1_000, "a".into()), (2_000, "b".into())];
    assert_eq!(stretched(&raw, 1.1)[1].0, 2_200);
    assert_eq!(stretched(&raw, 0.)[1].0, 2_000);
}
