use super::*;

#[derive(Default)]
pub struct Timing {
    lines: RefCell<Vec<(i64, String)>>,
    /// The lines with the times they came with; `lines` has them stretched by `speed`.
    raw: RefCell<Vec<(i64, String)>>,
    /// How much longer this version of the song is than the one the lyrics are for (0: the same).
    speed: Cell<f64>,
    /// "Sync" is on: the lines clicked so far, and where the song was then.
    taps: RefCell<Option<Vec<(usize, i64)>>>,
    /// Where this song's timing and lyrics are kept.
    song: RefCell<Option<PathBuf>>,
    current: Cell<Option<usize>>,
    offset: Cell<i32>,
    fill: Cell<usize>,
    transition: Cell<u8>,
    center: Cell<i32>,
    previous: Cell<i32>,
    pub(super) revision: Cell<u64>,
    pub(super) scroll: RefCell<Option<gtk::Adjustment>>,
    timer: RefCell<Option<gtk::TickCallbackId>>,

    badge: gtk::Label,
    delay: gtk::Label,
}
/// Lines shown above and below the one being sung, and what stands between two of them.
const ROWS: isize = 6;
const GAP: &str = "\n \n";
/// The text of a row: row 0 is the music before the first line.
fn row_text(lines: &[(i64, String)], row: isize) -> &str {
    match row {
        0 => "● ● ●",
        _ => usize::try_from(row - 1)
            .ok()
            .and_then(|i| lines.get(i))
            .map_or("", |l| l.1.as_str()),
    }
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
    for line in raw.lines() {
        let mut text = line.trim();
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
    offset: i32,
    speed: f64,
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
            .is_some_and(|k| k.picked || k.offset != 0 || k.speed != 0.);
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

const THEMES: [&str; 11] = [
    "Default", "Player", "Sunset", "Neon", "Paper", "Ocean", "Amber", "Karaoke", "Clean", "Fire",
    "Skin",
];
impl App {
    fn lyrics_theme(&self) -> &'static str {
        let cfg = self.cfg.borrow();
        THEMES
            .into_iter()
            .find(|name| *name == cfg.lyrics_theme && (*name != "Skin" || !self.p.borrow().classic))
            .unwrap_or("Default")
    }
    pub(super) fn apply_lyrics_theme(&self) {
        let name = self.lyrics_theme();
        self.timing.fill.set(usize::MAX);
        self.lyrics_text
            .set_widget_name(if name == "Default" { "lyrics" } else { name });
    }

    pub fn timing_controls(self: &Rc<Self>, f: &gtk::Fixed) {
        let t = &self.timing;
        for l in [&t.badge, &t.delay] {
            l.set_widget_name("timer")
        }
        put(f, &t.badge, 404, 31, 68, 24);
        put(f, &t.delay, 41, 468, 55, 24);
        for (name, x, delta) in [("◀", 6, -100), ("▶", 160, 100)] {
            let a = self.clone();
            let b = button(name, move || {
                let t = &a.timing;
                t.offset
                    .set((t.offset.get() + delta).clamp(-600_000, 600_000));
                a.timing_changed();
            });
            b.set_tooltip_text(Some("Shift lyrics by 0.1 seconds (kept for this song)"));
            put(f, &b, x, 468, 30, 24);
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
        put(f, &sync, 101, 468, 54, 24);
        let a = Rc::downgrade(self);
        self.lyrics_text.connect_button_press_event(move |_, e| {
            let Some(a) = a.upgrade().filter(|a| a.timing.taps.borrow().is_some()) else {
                return glib::Propagation::Proceed;
            };
            if e.button() == 1 {
                let (x, y) = e.position();
                a.tap_line(x, y)
            }
            glib::Propagation::Stop
        });
        let a = self.clone();
        put(
            f,
            &button("Theme", move || {
                let menu = popup::popup();
                let selected = a.lyrics_theme();
                for name in THEMES {
                    if name == "Skin" && a.p.borrow().classic {
                        continue;
                    }
                    let app = a.clone();
                    popup::check(&menu, name, selected == name, move || {
                        app.cfg.borrow_mut().lyrics_theme = name.into();
                        app.apply_lyrics_theme();
                        app.save();
                    });
                }
                popup::show(menu);
            }),
            196,
            468,
            68,
            24,
        );
        let a = self.clone();
        put(
            f,
            &button("Search", move || a.search_lyrics()),
            270,
            468,
            70,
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
        t.taps.take();
        t.song.take();
        t.offset.set(0);
        t.speed.set(0.);
        t.delay.set_text("0.0s");
        t.raw.replace(lines.clone());
        if lines.is_empty() {
            t.badge.set_text(if raw.is_empty() { "—" } else { "PLAIN" });
            self.lyrics_text.set_text(if raw.is_empty() {
                "No lyrics found"
            } else {
                raw
            });
        } else {
            t.badge.set_text("SYNCED");
            let weak = Rc::downgrade(self);
            t.timer
                .replace(Some(self.lyrics_text.add_tick_callback(move |_, _| {
                    let Some(app) = weak.upgrade() else {
                        return glib::ControlFlow::Break;
                    };
                    if app.lyrics_text.is_mapped() && app.p.borrow().state() == State::Playing {
                        app.tick_lyrics();
                    }
                    glib::ControlFlow::Continue
                })));
        }
        t.lines.replace(lines);
        self.tick_lyrics();
    }
    /// Show a song's lyrics with its own timing, and keep them with it.
    pub(super) fn song_lyrics(self: &Rc<Self>, t: &Track, text: &str, picked: bool) {
        let old = kept(t);
        self.set_lyrics(text);
        let time = &self.timing;
        if !picked && old != Kept::default() {
            time.offset.set(old.offset);
            time.speed.set(old.speed);
        }
        time.song.replace(Some(file_of(t)));
        let new = Kept {
            // (a file's own lyrics are with the file already)
            text: if picked || t.service != 0 {
                text.into()
            } else {
                old.text.clone()
            },
            picked: picked || old.picked,
            offset: time.offset.get(),
            speed: time.speed.get(),
        };
        if new != old && !new.text.is_empty() {
            keep(&file_of(t), &new)
        }
        self.show_timing()
    }
    fn show_timing(&self) {
        let t = &self.timing;
        t.lines.replace(stretched(&t.raw.borrow(), t.speed.get()));
        t.current.set(None);
        t.fill.set(usize::MAX);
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
    /// The line at a place of the lyrics window.
    fn line_at(&self, x: f64, y: f64) -> Option<usize> {
        let layout = self.lyrics_text.layout()?;
        let (dx, dy) = self.lyrics_text.layout_offsets();
        let scale = gtk::pango::SCALE as f64;
        let (_, at, _) = layout.xy_to_index(
            ((x - dx as f64) * scale) as i32,
            ((y - dy as f64) * scale) as i32,
        );
        let (now, lines) = (
            self.timing.current.get()? as isize,
            self.timing.lines.borrow(),
        );
        let mut end = 0;
        for line in now - ROWS..=now + ROWS {
            end += row_text(&lines, line).len() as i32 + GAP.len() as i32;
            if at < end {
                return usize::try_from(line - 1).ok().filter(|i| *i < lines.len());
            }
        }
        None
    }
    fn tap_line(&self, x: f64, y: f64) {
        let Some(line) = self.line_at(x, y) else {
            return;
        };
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
            let places: Vec<_> = taps.iter().map(|(i, at)| (raw[*i].0, *at)).collect();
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
        let ms = (self.p.borrow().time().0 / 1_000_000) as i64 + i64::from(t.offset.get());
        let idx = lines.partition_point(|l| l.0 <= ms);
        let (start, text) = idx
            .checked_sub(1)
            .map(|i| (lines[i].0, lines[i].1.as_str()))
            .unwrap_or((0, "● ● ●"));
        let elapsed = (ms - start).max(0);
        let gap = lines.get(idx).map(|l| l.0 - start);
        let fill = fill_index(text, elapsed, gap);
        let changed = t.current.replace(Some(idx)) != Some(idx);
        let phase = if idx == 0 {
            1.0
        } else {
            transition(elapsed, gap)
        };
        let fade = (phase * 100.).round() as u8;
        let fading = t.transition.replace(fade) != fade;
        if t.fill.replace(fill) != fill || changed || fading {
            let ink = self
                .lyrics_text
                .style_context()
                .color(gtk::StateFlags::NORMAL);
            let paper = self.lyrics_theme() == "Paper";
            let highlight = |amount: f64| {
                let channel = |v: f64| {
                    let target = if paper { 0.0 } else { 1.0 };
                    ((v + (target - v) * amount * 0.4) * 255.).round() as u8
                };
                format!(
                    "#{:02x}{:02x}{:02x}",
                    channel(ink.red()),
                    channel(ink.green()),
                    channel(ink.blue())
                )
            };
            let lit_color = highlight(1.);
            let previous_color = highlight(1. - phase);
            // Keep a bounded window of lines, including padding at both ends.
            let mut markup = String::new();
            let mut bytes = 0;
            for row in -ROWS..=ROWS {
                let value = row_text(&lines, idx as isize + row);
                if row == -1 {
                    t.previous.set(bytes);
                }
                if row == 0 {
                    t.center.set(bytes);
                }
                // Cross-fade both lines while the viewport travels between them.
                let (alpha, emphasis) = match row {
                    -1 => (100 - (fade * 2 / 5) * 2, 100 - fade),
                    0 => (90 + fade / 10, fade),
                    1 => (50 + fade * 2 / 5, 0),
                    n if n < 0 => (18, 0),
                    _ => (48, 0),
                };
                let size = 100 + emphasis / 7;
                let weight = 400 + u16::from(emphasis) * 3;
                let split = if row == 0 {
                    fill
                } else if row == -1 && fade < 100 {
                    value.len()
                } else {
                    0
                };
                let lit_color = if row == -1 {
                    &previous_color
                } else {
                    &lit_color
                };
                let (lit, rest) = value.split_at(split);
                markup.push_str(&format!(
                    r#"<span size="{size}%" weight="{weight}" alpha="{alpha}%"><span foreground="{lit_color}">{}</span>{}</span>"#,
                    glib::markup_escape_text(lit), glib::markup_escape_text(rest)
                ));
                // A shorter spacer keeps the line pitch near the original 28px.
                markup.push_str("\n<span size=\"65%\"> </span>\n");
                bytes += value.len() as i32 + GAP.len() as i32;
            }
            self.lyrics_text.set_markup(&markup);
        }
        if let (Some(adj), Some(layout)) = (t.scroll.borrow().as_ref(), self.lyrics_text.layout()) {
            let middle = |index| {
                let pos = layout.index_to_pos(index);
                (pos.y() + pos.height() / 2) as f64 / gtk::pango::SCALE as f64
            };
            // The text window shifts by one row at each timestamp. Start at the
            // previous line's new location and ease to the current line.
            let mut y = middle(t.center.get());
            if phase < 1.0 {
                y += (middle(t.previous.get()) - y) * (1.0 - phase);
            }
            let target = y + self.lyrics_text.layout_offsets().1 as f64 - adj.page_size() / 2.;
            if (target - adj.value()).abs() > 0.5 {
                adj.set_value(target);
            }
        }
    }
}

impl Timing {
    pub(super) fn active_line(&self) -> Option<String> {
        let i = self.current.get()?.checked_sub(1)?;
        Some(self.lines.borrow().get(i)?.1.clone())
    }
}

// Ease in and out, finishing before the next timestamp even in fast passages.
fn transition(elapsed: i64, gap: Option<i64>) -> f64 {
    let duration = gap.unwrap_or(560).clamp(1, 560);
    let x = (elapsed as f64 / duration as f64).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

#[test]
fn transition_is_gentle_and_finishes_before_the_next_line() {
    assert_eq!(transition(0, None), 0.);
    assert!(transition(40, None) < 0.02);
    assert_eq!(transition(280, None), 0.5);
    assert_eq!(transition(200, Some(200)), 1.);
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

pub(super) async fn public_lyrics(client: &reqwest::Client, t: &Track) -> String {
    let found = lyrics_of(client, t).await;
    if !found.is_empty() {
        return found;
    }
    // An upload's title: look for the song in it.
    if matches!(t.service, YT | 5) {
        let mut song = t.clone();
        (song.title, song.artist) = video_song(&t.title, &t.artist);
        if song.title != t.title || song.artist != t.artist {
            let found = lyrics_of(client, &song).await;
            if !found.is_empty() {
                return found;
            }
        }
    }
    if t.service == YT {
        return ytm::lyrics(&t.id).await.unwrap_or_default();
    }
    String::new()
}
async fn lyrics_of(client: &reqwest::Client, t: &Track) -> String {
    let artist_known = !t.artist.trim().is_empty() && !(t.service == YT && ytm::missing_artist(t));
    if !t.title.trim().is_empty() && (artist_known || t.dur > 0) {
        let mut request = client
            .get("https://lrclib.net/api/search")
            .header("User-Agent", concat!("Soranix/", env!("CARGO_PKG_VERSION")))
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

impl App {
    fn search_lyrics(self: &Rc<Self>) {
        let Some(t) = self.p.borrow().queue.current().cloned() else {
            return;
        };
        let id = self.play_id.get();
        let (title, artist) = if matches!(t.service, YT | 5) {
            video_song(&t.title, &t.artist)
        } else {
            (t.title.clone(), t.artist.clone())
        };
        let Some(args) = self.prompt_with_values(
            "Search LRCLIB",
            &["Song title", "Artist"],
            false,
            &[&title, &artist],
        ) else {
            return;
        };
        if id != self.play_id.get() {
            return;
        }
        let a = self.clone();
        let client = self.services.client.clone();
        self.status("Searching LRCLIB…");
        self.services.task(
            async move {
                super::catalog::request(
                    client
                        .get("https://lrclib.net/api/search")
                        .timeout(Duration::from_secs(12))
                        .query(&[("track_name", &args[0]), ("artist_name", &args[1])]),
                )
                .await
            },
            move |result| {
                if id != a.play_id.get() {
                    return;
                }
                let Ok(v) = result else {
                    a.status("Could not reach LRCLIB");
                    return;
                };
                let mut found: Vec<(u64, bool, String, String)> = v
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| {
                        let text = ["syncedLyrics", "plainLyrics"]
                            .iter()
                            .filter_map(|key| r[key].as_str())
                            .find(|s| !s.trim().is_empty())?;
                        let ms = (r["duration"].as_f64().unwrap_or_default() * 1000.0) as u64;
                        let far = if t.dur == 0 { 0 } else { ms.abs_diff(t.dur) };
                        let plain = parse(text).is_empty();
                        let name = |k: &str| r[k].as_str().unwrap_or("").to_owned();
                        let mut label = format!(
                            "{} – {}   {}",
                            name("artistName"),
                            name("trackName"),
                            duration(ms)
                        );
                        if !name("albumName").is_empty() {
                            label.push_str(&format!("   ({})", name("albumName")))
                        }
                        label.push_str(if plain { "   plain" } else { "   synced" });
                        Some((far, plain, label, text.to_owned()))
                    })
                    .collect();
                if found.is_empty() {
                    a.status("No lyrics found on LRCLIB");
                    return;
                }
                // The right length first, and synced ones before plain ones.
                found.sort_by_key(|(far, plain, ..)| (*far > 5000, *plain, *far));
                a.status("Pick the lyrics for this song");
                let mut items: Actions = vec![];
                for (_, _, label, text) in found.into_iter().take(15) {
                    let (b, t) = (a.clone(), t.clone());
                    items.push((
                        label,
                        Box::new(move || {
                            if id == b.play_id.get() {
                                b.song_lyrics(&t, &text, true);
                                b.status("These lyrics are kept for this song")
                            }
                        }),
                    ))
                }
                menu(items)
            },
        );
    }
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
