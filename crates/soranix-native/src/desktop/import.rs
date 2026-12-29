//! "Import playlist": a playlist file (CSV from TuneMyMusic, Exportify, Soundiiz and the like).
//! Each song is looked up on YouTube Music; the songs found become one of "My lists".
use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq)]
struct Wanted {
    title: String,
    artist: String,
    album: String,
    dur: u64,
    list: String,
}
/// The cells of a file whose columns are separated by commas, semicolons or tabs.
fn cells(text: &str) -> Vec<Vec<String>> {
    let text = text.trim_start_matches('\u{feff}');
    let (mut commas, mut semis, mut tabs) = (0, 0, 0);
    let mut quoted = false;
    // Count separators in the first record, including when a quoted heading spans lines.
    let header = text.split_inclusive(['\r', '\n'])
        .skip_while(|line| line.trim().is_empty())
        .flat_map(str::chars);
    for c in header {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '\r' | '\n' => break,
            ',' => commas += 1,
            ';' => semis += 1,
            '\t' => tabs += 1,
            _ => {}
        }
    }
    let between = if tabs > commas && tabs > semis {
        '\t'
    } else if semis > commas {
        ';'
    } else {
        ','
    };
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"')
            }
            '"' if quoted => quoted = false,
            _ if quoted => cell.push(c),
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true
            }
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row))
            }
            _ if c == between => row.push(std::mem::take(&mut cell)),
            _ => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row)
    }
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    rows
}
fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}
/// "3:45", "1:02:03", seconds or milliseconds, as milliseconds.
fn length(text: &str) -> u64 {
    let text = text.trim();
    if text.contains(':') {
        let parts = text
            .split(':')
            .map(|p| p.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.));
        let Some(parts) = parts.collect::<Option<Vec<_>>>() else {
            return 0;
        };
        if parts.len() >= 4 {
            return 0;
        }
        let s = parts.iter().fold(0., |s, p| s * 60. + p);
        return if s.is_finite() && s >= 0. {
            (s * 1000.).round() as u64
        } else {
            0
        };
    }
    match text.parse::<f64>() {
        Ok(n) if n.is_finite() && n > 20_000. => n.round() as u64, // (that many are milliseconds already)
        Ok(n) if n.is_finite() && n > 0. => (n * 1000.).round() as u64,
        _ => 0,
    }
}
/// The songs of a file; `name` is the list's name when the file has none.
fn read(text: &str, name: &str) -> Result<Vec<Wanted>, &'static str> {
    let rows = cells(text);
    if rows.len() < 2 {
        return Err("the file has no songs in it");
    }
    let head: Vec<String> = rows[0].iter().map(|c| words(c).join(" ")).collect();
    // (in any order; the names most exports use)
    let column = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n));
    let title = column(&[
        "track name",
        "title",
        "song",
        "song name",
        "track title",
        "name",
        "track",
    ]);
    let artist = column(&[
        "artist name",
        "artist names",
        "artist name s",
        "artist",
        "artists",
        "artist s",
        "creator",
    ]);
    let album = column(&["album", "album name", "album title", "release"]);
    let ms = column(&["duration ms", "track duration ms", "duration in ms"]);
    let time = column(&["duration", "length", "time", "track duration"]);
    let list = column(&["playlist name", "playlist"]);
    let title = title.ok_or(
        "no song title column was found (looked for \"Track name\", \"Title\", \"Song\" or \"Name\")",
    )?;
    let songs: Vec<Wanted> = rows[1..]
        .iter()
        .take(5000)
        .filter_map(|r| {
            let of = |c: Option<usize>| {
                let cell = c.and_then(|c| r.get(c)).map_or("", |c| c.trim());
                cell.to_owned()
            };
            let mut w = Wanted {
                title: of(Some(title)),
                artist: of(artist),
                album: of(album),
                dur: match ms {
                    Some(_) => of(ms)
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite() && *n > 0.)
                        .map_or(0, |n| n as u64),
                    None => length(&of(time)),
                },
                list: of(list),
            };
            if w.list.is_empty() {
                w.list = name.into()
            }
            (!w.title.is_empty()).then_some(w)
        })
        .collect();
    if songs.is_empty() {
        return Err("no songs were found in the file");
    }
    Ok(songs)
}

/// A title without the parts that don't change the recording: "(feat. X)", "Remastered 2011".
fn plain_title(title: &str) -> String {
    let after_year = |s: &str| {
        let s = s.trim_start();
        let digits = s.chars().take_while(char::is_ascii_digit).count();
        match (digits, s.get(4..5)) {
            (4, Some(" ")) => s[5..].trim_start().to_owned(),
            _ => s.to_owned(),
        }
    };
    let mut out = String::new();
    let mut rest = title;
    while let Some(i) = rest.find(['(', '[']) {
        let (before, group) = rest.split_at(i);
        let Some(end) = group.find([')', ']']) else {
            break;
        };
        let inside = group[1..end].to_lowercase();
        let first = inside.split([' ', '.']).next().unwrap_or("");
        let guest = matches!(first, "feat" | "ft" | "with") && inside.contains(' ');
        if guest || after_year(&inside).starts_with("remaster") {
            out.push_str(before.trim_end())
        } else {
            out.push_str(before);
            out.push_str(&group[..=end])
        }
        rest = &group[end + 1..]
    }
    out.push_str(rest);
    let dash = out.match_indices(" - ").map(|(i, _)| i).find(|&i| {
        let tail = words(&after_year(&out[i + 3..].to_lowercase())).join(" ") + " ";
        [
            "remaster ",
            "remastered ",
            "radio edit ",
            "single version ",
            "mono ",
            "stereo ",
        ]
        .iter()
        .any(|w| tail.starts_with(w))
    });
    if let Some(i) = dash {
        out.truncate(i)
    }
    out.trim().to_owned()
}
fn first_artist(names: &str) -> String {
    let low = names.to_lowercase();
    // (lower case can be longer in some scripts: then the places in it mean nothing)
    let ends = [" x ", " feat", " ft ", " ft."];
    let cut = ends
        .iter()
        .filter_map(|w| low.find(w))
        .filter(|_| low.len() == names.len())
        .chain(names.find([',', ';', '&']))
        .min()
        .unwrap_or(names.len());
    names.get(..cut).unwrap_or(names).trim().to_owned()
}
/// Versions that are another recording: only right when the song asked for one.
fn versions(text: &str) -> HashSet<&'static str> {
    let said = format!(" {} ", words(text).join(" "));
    let kinds: [(&str, &[&str]); 9] = [
        ("live", &["live"]),
        ("acoustic", &["acoustic"]),
        ("remix", &["remix", "remixed"]),
        ("instrumental", &["instrumental"]),
        ("karaoke", &["karaoke"]),
        (
            "speed",
            &["slowed", "sped up", "speed up", "nightcore", "reverb", "8d"],
        ),
        ("cover", &["cover", "tribute"]),
        ("extended", &["extended"]),
        ("demo", &["demo"]),
    ];
    let mut out: HashSet<&'static str> = kinds
        .into_iter()
        .filter(|(_, all)| all.iter().any(|w| said.contains(&format!(" {w} "))))
        .map(|(k, _)| k)
        .collect();
    if text.to_lowercase().contains("mix)") {
        out.insert("remix");
    }
    out
}
/// How much of `a` is in `b`, from 0 to 1.
fn share(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    a.intersection(b).count() as f64 / a.len().max(1) as f64
}
/// How well a result fits, from 0 to 1. `song`: it is the song itself, not a video.
fn score(want: &Wanted, t: &Track, song: bool) -> f64 {
    let set = |s: &str| words(s).into_iter().collect::<HashSet<_>>();
    let (wanted, got) = (set(&plain_title(&want.title)), set(&t.title));
    let title = share(&wanted, &got).max(share(&got, &wanted) * 0.9);
    let own = set(&t.artist);
    let (first, all) = (set(&first_artist(&want.artist)), set(&want.artist));
    let by = share(&first, &own).max(share(&all, &own));
    let in_title = share(&first, &got).max(share(&all, &got));
    let dash = [" - ", " – ", " — "].iter().any(|d| t.title.contains(d));
    let artist = match want.artist.is_empty() {
        true => 0.6,
        // "Artist - Song" videos count a little less, "Song (Artist)" covers much less.
        false => by.max(in_title * if dash { 0.9 } else { 0.4 }),
    };
    let long = match want.dur.abs_diff(t.dur) {
        _ if want.dur == 0 || t.dur == 0 => 0.6,
        0..=3_000 => 1.,
        ..=8_000 => 0.85,
        ..=15_000 => 0.6,
        ..=30_000 => 0.3,
        _ => 0.,
    };
    let mut sum = title * 0.4 + artist * 0.3 + long * 0.3;
    let asked = versions(&format!("{} {}", want.title, want.album));
    let given = versions(&format!("{} {}", t.title, t.album));
    sum -= 0.35 * given.difference(&asked).count() as f64;
    sum -= 0.2 * asked.difference(&given).count() as f64;
    if song {
        sum += 0.05;
        // A song that is credited to someone else entirely: a cover.
        if !want.artist.is_empty() && !own.is_empty() && by == 0. {
            sum -= 0.3
        }
    } else if by == 0. {
        sum -= 0.1
    }
    sum.clamp(0., 1.)
}
pub(super) type Found = Vec<(Track, f64)>;
const SURE: f64 = 0.6;
async fn find(want: Wanted) -> Result<Found, &'static str> {
    let q = format!(
        "{} {}",
        plain_title(&want.title),
        first_artist(&want.artist)
    );
    let q = q.trim().to_owned();
    let rank = |all: &mut Found, rows: Vec<Track>, song: bool| {
        for t in rows.into_iter().filter(|t| t.kind == "track") {
            if all.iter().all(|(o, _)| o.id != t.id) {
                let s = score(&want, &t, song);
                all.push((t, s))
            }
        }
        all.sort_by(|a, b| b.1.total_cmp(&a.1))
    };
    let mut all = vec![];
    rank(&mut all, ytm::search(q.clone(), 1, None).await?.0, true);
    // Nothing sure among the songs: many are only there as a video.
    if all.first().is_none_or(|(_, s)| *s < SURE) {
        if let Ok((rows, _)) = ytm::search(q, 2, None).await {
            rank(&mut all, rows, false)
        }
    }
    all.truncate(8);
    Ok(all)
}

/// What YouTube Music answered, kept for 30 days: a list is only looked up once.
#[derive(Default, Serialize, Deserialize)]
struct Kept(HashMap<String, (u64, Vec<(SavedTrack, f64)>)>);
const KEEP: u64 = 30 * 86_400;
const KEPT_SONGS: usize = 5000;
thread_local! {
    static KEPT: RefCell<Option<Kept>> = const { RefCell::new(None) };
}
fn now() -> u64 {
    items::now_ms() as u64 / 1000
}
fn kept_path() -> PathBuf {
    root().join("imports.json")
}
impl Kept {
    fn key(w: &Wanted) -> String {
        format!("{}|{}|{}", w.title, w.artist, w.dur / 1000).to_lowercase()
    }
    fn get(&self, w: &Wanted, now: u64) -> Option<Found> {
        let (at, all) = self.0.get(&Self::key(w))?;
        let all = all.iter().map(|(t, s)| Some((t.to_track()?, *s)));
        all.collect::<Option<Found>>()
            .filter(|_| now.saturating_sub(*at) < KEEP)
    }
    fn put(&mut self, w: &Wanted, all: &Found, now: u64) {
        if !all.is_empty() {
            let all = all.iter().map(|(t, s)| (SavedTrack::from_track(t), *s));
            self.0.insert(Self::key(w), (now, all.collect()));
        }
    }
    /// Without what is too old, and without the oldest when there are too many.
    fn tidy(&mut self, now: u64) {
        self.0.retain(|_, (at, _)| now.saturating_sub(*at) < KEEP);
        if self.0.len() > KEPT_SONGS {
            let mut ages: Vec<u64> = self.0.values().map(|(at, _)| *at).collect();
            ages.sort_unstable_by(|a, b| b.cmp(a));
            let oldest = ages[KEPT_SONGS - 1];
            self.0.retain(|_, (at, _)| *at >= oldest)
        }
    }
}
fn kept<T>(f: impl FnOnce(&mut Kept) -> T) -> T {
    KEPT.with(|k| {
        f(k.borrow_mut().get_or_insert_with(|| {
            let read = std::fs::read(kept_path()).ok();
            read.and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default()
        }))
    })
}
pub(super) fn write_kept() {
    kept(|k| {
        k.tidy(now());
        if let Ok(text) = serde_json::to_vec(k) {
            let _ = std::fs::write(kept_path(), text);
        }
    })
}

#[derive(Default)]
struct Line {
    want: Wanted,
    found: Option<(Track, f64)>,
    others: Found,
    picked: bool,
    skip: bool,
    done: bool,
    busy: bool,
    failed: bool,
}
impl Line {
    fn new(want: Wanted) -> Self {
        Self {
            want,
            ..Default::default()
        }
    }
    fn answer(&mut self, all: Found) {
        self.done = true;
        self.found = all.first().filter(|(_, s)| *s >= SURE).cloned();
        self.others = all
    }
    fn wanted(&self) -> String {
        match (self.want.artist.as_str(), self.want.dur) {
            ("", 0) => self.want.title.clone(),
            ("", d) => format!("{} ({})", self.want.title, duration(d)),
            (a, 0) => format!("{a} - {}", self.want.title),
            (a, d) => format!("{a} - {} ({})", self.want.title, duration(d)),
        }
    }
    /// What the row says, and its colour: green sure, yellow to be checked, red not found.
    fn says(&self) -> (String, &'static str) {
        const GREEN: &str = "#00e000";
        const YELLOW: &str = "#e8d048";
        const RED: &str = "#ff6050";
        const GREY: &str = "#9098a8";
        match &self.found {
            _ if self.skip => ("skipped".into(), GREY),
            _ if self.busy => ("looking...".into(), GREY),
            _ if self.failed => ("could not be looked up".into(), RED),
            _ if !self.done => (String::new(), GREY),
            None => ("not found".into(), RED),
            Some((t, s)) => {
                let part = match self.picked {
                    true => String::new(),
                    false => format!("  {:.0}%", s * 100.),
                };
                let sure = self.picked || *s >= 0.8;
                let text = format!("{} ({}){part}", t.label(), duration(t.dur));
                (text, if sure { GREEN } else { YELLOW })
            }
        }
    }
}
struct Import {
    d: glib::WeakRef<gtk::Dialog>,
    model: gtk::ListStore,
    count: gtk::Label,
    message: gtk::Label,
    names: gtk::ComboBoxText,
    go: gtk::Button,
    save: gtk::Button,
    all: RefCell<Vec<Wanted>>,
    lines: RefCell<Vec<Line>>,
    /// How many songs are being looked up right now.
    asking: Cell<usize>,
    stop: Cell<bool>,
    failed: Cell<usize>,
    /// There are answers that are not in the file yet.
    new: Cell<bool>,
    /// Counts the lists that were opened: answers for an earlier one are ignored.
    turn: Cell<usize>,
}
impl Import {
    fn draw_row(&self, i: usize) {
        let lines = self.lines.borrow();
        let (Some(l), Some(row)) = (lines.get(i), self.model.iter_nth_child(None, i as i32)) else {
            return;
        };
        let (says, color) = l.says();
        self.model
            .set(&row, &[(1, &l.wanted()), (2, &says), (3, &color)])
    }
    fn draw(&self) {
        self.model.clear();
        for i in 0..self.lines.borrow().len() {
            let row = self.model.append();
            self.model.set(&row, &[(0, &format!("{}.", i + 1))]);
            self.draw_row(i)
        }
        self.sum()
    }
    fn sum(&self) {
        let lines = self.lines.borrow();
        let found = lines
            .iter()
            .filter(|l| l.found.is_some() && !l.skip)
            .count();
        let left = lines.iter().filter(|l| !l.done && !l.skip).count();
        let songs = if lines.len() == 1 { "song" } else { "songs" };
        let mut text = format!("{} {songs}, {found} found", lines.len());
        if left > 0 {
            text.push_str(&format!(", {left} to look up"))
        }
        self.count.set_text(match lines.is_empty() {
            true => "Open a playlist file, or drop one here.",
            false => &text,
        });
        let runs = self.asking.get() > 0;
        self.go.set_label(match (runs, left) {
            (true, _) => "STOP",
            (_, 0) if !lines.is_empty() => "LOOK UP AGAIN",
            _ => "FIND ON YOUTUBE MUSIC",
        });
        self.go.set_sensitive(!lines.is_empty());
        self.save.set_sensitive(!runs && found > 0)
    }
    fn choose(self: &Rc<Self>, app: &Rc<App>, list: &str) {
        self.turn.set(self.turn.get() + 1);
        self.asking.set(0);
        let all = self.all.borrow();
        let mine = all.iter().filter(|w| w.list == list).cloned();
        self.lines.replace(mine.map(Line::new).collect());
        drop(all);
        for l in self.lines.borrow_mut().iter_mut() {
            if let Some(all) = kept(|k| k.get(&l.want, now())) {
                l.answer(all)
            }
        }
        self.draw();
        self.find_all(app)
    }
    fn open(self: &Rc<Self>, app: &Rc<App>, file: &Path) {
        let name = file.file_stem().map(|n| n.to_string_lossy().into_owned());
        let size = std::fs::metadata(file).map_or(0, |m| m.len());
        let read = match size {
            0..=20_971_520 => std::fs::read(file).map_err(|e| e.to_string()),
            _ => Err("it is too big for a playlist".into()),
        };
        let songs = read.and_then(|bytes| {
            let name = name.unwrap_or("Imported playlist".into());
            self::read(&String::from_utf8_lossy(&bytes), &name).map_err(String::from)
        });
        match songs {
            Err(e) => self
                .message
                .set_text(&format!("Could not read the file: {e}")),
            Ok(songs) => {
                let mut lists: Vec<String> = vec![];
                for s in &songs {
                    if !lists.contains(&s.list) {
                        lists.push(s.list.clone())
                    }
                }
                self.all.replace(songs);
                self.names.remove_all();
                for l in &lists {
                    self.names.append_text(l)
                }
                self.names.set_visible(lists.len() > 1);
                self.names.set_active(Some(0)); // (this also shows it)
                let _ = app;
            }
        }
    }
    fn find_all(self: &Rc<Self>, app: &Rc<App>) {
        self.stop.set(false);
        self.failed.set(0);
        self.message
            .set_text("Looking up the songs on YouTube Music...");
        for _ in 0..2 {
            self.next(app)
        }
        self.sum()
    }
    /// Looks up the next song that has no answer yet.
    fn next(self: &Rc<Self>, app: &Rc<App>) {
        let open = self.d.upgrade().is_some_and(|d| d.is_visible());
        let next = {
            let mut lines = self.lines.borrow_mut();
            let mut left = lines.iter_mut().enumerate();
            let next = left.find(|(_, l)| !(l.done || l.busy || l.skip || l.failed));
            next.filter(|_| open && !self.stop.get()).map(|(i, l)| {
                l.busy = true;
                (i, l.want.clone())
            })
        };
        let Some((i, want)) = next else {
            if self.asking.get() == 0 {
                if self.new.take() {
                    write_kept()
                }
                self.message.set_text(match self.failed.get() {
                    0 => "Click a song to pick another result or skip it.",
                    _ => "Some songs could not be looked up. Press the button to try them again.",
                });
            }
            return self.sum();
        };
        self.draw_row(i);
        self.asking.set(self.asking.get() + 1);
        let (me, a, turn) = (self.clone(), app.clone(), self.turn.get());
        app.services.task(find(want), move |res| {
            if me.turn.get() != turn {
                return;
            }
            me.asking.set(me.asking.get() - 1);
            if let Some(l) = me.lines.borrow_mut().get_mut(i) {
                l.busy = false;
                match res {
                    Ok(all) => {
                        kept(|k| k.put(&l.want, &all, now()));
                        me.new.set(true);
                        l.answer(all)
                    }
                    Err(_) => {
                        l.failed = true;
                        me.failed.set(me.failed.get() + 1)
                    }
                }
            }
            me.draw_row(i);
            // YouTube doesn't answer any more: asking on and on would not help.
            if me.failed.get() >= 3 {
                me.stop.set(true)
            }
            me.next(&a)
        })
    }
    fn row_menu(self: &Rc<Self>, i: usize) {
        let lines = self.lines.borrow();
        let Some(l) = lines.get(i) else { return };
        let mut items: Actions = vec![];
        for (t, s) in &l.others {
            let now = !l.skip && l.found.as_ref().is_some_and(|(f, _)| f.id == t.id);
            let mark = if now { "● " } else { "" };
            // (some names there are very long, or full of spaces)
            let label = t.label();
            let mut label = label.split_whitespace().collect::<Vec<_>>().join(" ");
            if label.chars().count() > 80 {
                label = label.chars().take(79).chain(['…']).collect()
            }
            let name = format!("{mark}{label} ({})  {:.0}%", duration(t.dur), s * 100.);
            let (me, pick) = (self.clone(), (t.clone(), *s));
            items.push((
                name,
                Box::new(move || {
                    me.change(i, |l| {
                        l.found = Some(pick.clone());
                        (l.picked, l.skip, l.done, l.failed) = (true, false, true, false)
                    })
                }),
            ))
        }
        let me = self.clone();
        let skip = !l.skip;
        let name = if skip {
            "Skip this song"
        } else {
            "Use this song again"
        };
        items.push((
            name.into(),
            Box::new(move || me.change(i, |l| l.skip = skip)),
        ));
        drop(lines);
        menu(items)
    }
    fn change(&self, i: usize, f: impl FnOnce(&mut Line)) {
        if let Some(l) = self.lines.borrow_mut().get_mut(i) {
            f(l)
        }
        self.draw_row(i);
        self.sum()
    }
}
impl App {
    /// The YouTube Music song that is the same as this one: the user's pick, the one that plays for
    /// it, or the best one there. `wait` runs what has to be asked.
    pub(super) async fn on_youtube<F>(
        &self,
        t: &Track,
        wait: impl FnOnce(futures_util::future::BoxFuture<'static, Result<Found, &'static str>>) -> F,
    ) -> Result<Option<String>, &'static str>
    where
        F: std::future::Future<Output = Option<Result<Found, &'static str>>>,
    {
        if let Some(id) = self.matched(&t.id).filter(|_| t.service == SP) {
            return Ok(Some(id));
        }
        let want = Wanted {
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            dur: t.dur,
            list: String::new(),
        };
        let all = match kept(|k| k.get(&want, now())) {
            Some(all) => all,
            None => {
                let all = wait(Box::pin(find(want.clone()))).await.ok_or("Stopped")??;
                kept(|k| k.put(&want, &all, now()));
                all
            }
        };
        Ok(all.first().filter(|(_, s)| *s >= SURE).map(|(t, _)| t.id.clone()))
    }
}
/// A file this window reads.
pub(super) fn is_list(file: &Path) -> bool {
    let end = file.extension().map(|e| e.to_string_lossy().to_lowercase());
    matches!(end.as_deref(), Some("csv" | "tsv"))
}
impl App {
    pub(super) fn import_list(self: &Rc<Self>, file: Option<&Path>) {
        const NAME: &str = "SORANIX IMPORT PLAYLIST";
        if let Some(d) = lists::shown(NAME) {
            d.close()
        }
        let w = lists::Rows::new(self, NAME, 760, 460);
        let text = String::static_type();
        let model = gtk::ListStore::new(&[text; 4]);
        let tree = gtk::TreeView::with_model(&model);
        for (i, (title, width)) in [("#", 44), ("In the file", 320), ("On YouTube Music", 360)]
            .into_iter()
            .enumerate()
        {
            let col = gtk::TreeViewColumn::new();
            let cell = gtk::CellRendererText::new();
            cell.set_ellipsize(gtk::pango::EllipsizeMode::End);
            gtk::prelude::TreeViewColumnExt::pack_start(&col, &cell, true);
            gtk::prelude::TreeViewColumnExt::add_attribute(&col, &cell, "text", i as i32);
            if i == 2 {
                gtk::prelude::TreeViewColumnExt::add_attribute(&col, &cell, "foreground", 3)
            }
            col.set_title(title);
            col.set_sizing(gtk::TreeViewColumnSizing::Fixed);
            col.set_fixed_width(width);
            col.set_resizable(true);
            col.set_expand(i > 0);
            tree.append_column(&col);
        }
        tree.set_fixed_height_mode(true);
        tree.set_enable_search(false);
        let view = ui::scroller();
        view.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        view.add(&tree);
        let state: Rc<std::cell::OnceCell<Rc<Import>>> = Default::default();
        let (a, s) = (self.clone(), state.clone());
        w.button("OPEN FILE", "Open a playlist file (CSV)", move || {
            let Some(me) = s.get() else { return };
            let Some(d) = me.d.upgrade() else { return };
            if let Some(f) = extras::pick(d.upcast_ref(), "Open playlist file", None) {
                me.open(&a, &f)
            }
        });
        let (a, s) = (self.clone(), state.clone());
        let go = w.button("FIND ON YOUTUBE MUSIC", "Look up the songs", move || {
            let Some(me) = s.get() else { return };
            if me.asking.get() > 0 {
                return me.stop.set(true);
            }
            let again = me.lines.borrow().iter().all(|l| l.done || l.skip);
            for l in me.lines.borrow_mut().iter_mut() {
                l.failed = false;
                l.done &= !again || l.picked
            }
            me.find_all(&a)
        });
        let (a, s) = (self.clone(), state.clone());
        let save = w.button(
            "SAVE AS MY LIST",
            "Keep the songs that were found",
            move || {
                let Some(me) = s.get() else { return };
                let lines = me.lines.borrow();
                let used = lines.iter().filter(|l| !l.skip);
                let songs: Vec<Track> = used
                    .filter_map(|l| l.found.as_ref().map(|(t, _)| t.clone()))
                    .collect();
                let name = lines.first().map(|l| l.want.list.clone());
                drop(lines);
                let name = a.new_mix(&name.unwrap_or_default(), &songs);
                a.status(&format!("Created mixed playlist: {name}"));
                if let Some(d) = me.d.upgrade() {
                    d.close()
                }
                a.my_lists()
            },
        );
        let (d, area) = (w.d.clone(), w.d.content_area());
        let label = |text: &str| {
            let l = gtk::Label::new(Some(text));
            l.set_xalign(0.);
            l.set_line_wrap(true);
            l.set_margin_start(6);
            l.set_margin_end(6);
            l.set_margin_top(4);
            l
        };
        let note = label(
            "A playlist file (CSV) from TuneMyMusic, Exportify, Soundiiz and the like. Each song is \
             looked up on YouTube Music: green is a sure match, yellow a likely one to check, red \
             not found.",
        );
        let me = Rc::new(Import {
            d: d.downgrade(),
            model,
            count: label(""),
            message: label(""),
            names: gtk::ComboBoxText::new(),
            go,
            save,
            all: Default::default(),
            lines: Default::default(),
            asking: Default::default(),
            stop: Default::default(),
            failed: Default::default(),
            new: Default::default(),
            turn: Default::default(),
        });
        let _ = state.set(me.clone());
        area.pack_start(&note, false, false, 0);
        area.pack_start(&me.names, false, false, 4);
        area.pack_start(&me.count, false, false, 0);
        area.pack_start(&view, true, true, 4);
        area.pack_start(&me.message, false, false, 0);
        area.pack_start(&w.buttons, false, false, 0);
        let (a, s) = (self.clone(), me.clone());
        me.names.connect_changed(move |names| {
            if let Some(list) = names.active_text() {
                s.choose(&a, &list)
            }
        });
        let s = me.clone();
        // (the row that was pressed: where the button is let go comes shifted in some windows)
        let pressed = Rc::new(Cell::new(None));
        let row = pressed.clone();
        tree.connect_button_press_event(move |tree, e| {
            row.set(lists::row_under(tree, e.position()));
            glib::Propagation::Proceed
        });
        tree.connect_button_release_event(move |_, _| {
            if let Some(i) = pressed.take() {
                s.row_menu(i)
            }
            glib::Propagation::Proceed
        });
        let targets = [gtk::TargetEntry::new(
            "text/uri-list",
            gtk::TargetFlags::OTHER_APP,
            0,
        )];
        d.drag_dest_set(gtk::DestDefaults::ALL, &targets, gtk::gdk::DragAction::COPY);
        let (a, s) = (self.clone(), me.clone());
        d.connect_drag_data_received(move |_, _, _, _, data, _, _| {
            let files = data.uris().into_iter();
            let mut files = files.filter_map(|u| url::Url::parse(&u).ok()?.to_file_path().ok());
            if let Some(f) = files.next() {
                s.open(&a, &f)
            }
        });
        d.connect_destroy(move |_| {
            // (the buttons know the state and the state knows the buttons: let go of the songs)
            me.stop.set(true);
            if me.new.take() {
                write_kept()
            }
            me.turn.set(me.turn.get() + 1);
            me.lines.take();
            me.all.take();
        });
        let me = state.get().cloned();
        d.show_all();
        if let Some(me) = me {
            me.names.hide();
            me.sum();
            if let Some(f) = file {
                me.open(self, f)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_import_accepts_carriage_return_record_endings() {
        let csv = "\u{feff}\r \rTitle;Artist;Notes\rOne;Band;\"with\ra break\"\rTwo;Other;final\r";
        let tracks = read(csv, "Playlist").unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].title, "One");
        assert_eq!(tracks[0].artist, "Band");
        assert_eq!(tracks[1].title, "Two");
        assert_eq!(tracks[1].artist, "Other");
        assert_eq!(cells(csv)[1][2], "with\ra break");
    }

    #[test]
    fn playlist_import_finds_its_header_after_whitespace_only_lines() {
        for (separator, blank) in [(';', " \t "), ('\t', "  ")] {
            let csv = format!(
                "\u{feff}\r\n{blank}\r\nTrack Name{separator}Artist\r\nSong{separator}Band\r\n"
            );
            let tracks = read(&csv, "Playlist").unwrap();
            assert_eq!(tracks.len(), 1);
            assert_eq!(tracks[0].title, "Song");
            assert_eq!(tracks[0].artist, "Band");
        }
    }

    #[test]
    fn playlist_import_ignores_delimiters_inside_quoted_headers() {
        let comma = concat!(
            "title,artist,\"Notes; with; separators; and \"\"quotes\"\"\"\r\n",
            "One,Two,\"three; four\"",
        );
        let rows = read(comma, "Test").unwrap();
        assert_eq!((rows[0].title.as_str(), rows[0].artist.as_str()), ("One", "Two"));

        let tab = "title\tartist\t\"Notes; with; separators;\n and, commas, too,\"\nOne\tTwo\tThree";
        let rows = read(tab, "Test").unwrap();
        assert_eq!((rows[0].title.as_str(), rows[0].artist.as_str()), ("One", "Two"));
    }

    #[test]
    fn playlist_import_keeps_fractional_seconds_in_clock_times() {
        let csv = "title,time\nShort,0:00.850\nSong,3:05.125\nLong,1:02:03.250\nSeconds,185.125";
        let rows = read(csv, "f").unwrap();
        let durations: Vec<_> = rows.iter().map(|row| row.dur).collect();
        assert_eq!(durations, [850, 185_125, 3_723_250, 185_125]);
    }

    #[test]
    fn playlist_files() {
        let exportify = "\u{feff}\"Track URI\",\"Track Name\",\"Album Name\",\"Artist Name(s)\",\"Track Duration (ms)\"\r\n\
            \"spotify:track:1\",\"Say \"\"Hi\"\", Bob\",\"A\nB\",\"X,Y\",\"215000\"\r\n";
        let all = read(exportify, "road trip").unwrap();
        let want = Wanted {
            title: "Say \"Hi\", Bob".into(),
            artist: "X,Y".into(),
            album: "A\nB".into(),
            dur: 215_000,
            list: "road trip".into(),
        };
        assert_eq!(all, [want]);
        let two = read(
            "title;artist;time;playlist name\nA;B;3:05;One\n\nC;D;61;Two\n;x;1;Two",
            "f",
        );
        let two = two.unwrap();
        let short: Vec<_> = two.iter().map(|w| (&*w.title, w.dur, &*w.list)).collect();
        assert_eq!(short, [("A", 185_000, "One"), ("C", 61_000, "Two")]);
        assert!(read("title,artist", "f").is_err() && read("a,b\n1,2", "f").is_err());
        assert_eq!(
            (length("1:00:01"), length("240000"), length("x")),
            (3_601_000, 240_000, 0)
        );
        assert_eq!(
            (
                length("inf:00"),
                length("-1:30"),
                length("1:-30"),
                length("inf"),
                length("99999999999999999:00"),
            ),
            (0, 0, 0, 0, u64::MAX)
        );
    }
    #[test]
    fn answers_are_kept_for_a_month() {
        let song = |n: usize| Wanted {
            title: format!("Song {n}"),
            dur: 61_400,
            ..Default::default()
        };
        let mut t = Track::empty();
        t.id = "abc".into();
        t.service = YT;
        let mut k = Kept::default();
        k.put(&song(1), &vec![(t, 0.9)], 1000);
        k.put(&song(2), &vec![], 1000);
        let text = serde_json::to_vec(&k).unwrap();
        let mut k: Kept = serde_json::from_slice(&text).unwrap();
        let found = k.get(&song(1), 1000 + KEEP - 1).unwrap();
        assert_eq!((found[0].0.id.as_str(), found[0].1), ("abc", 0.9));
        assert!(k.get(&song(2), 1000).is_none() && k.get(&song(1), 1000 + KEEP).is_none());
        for n in 0..KEPT_SONGS as u64 + 5 {
            let one = k.0["song 1||61"].clone();
            k.0.insert(format!("{n}"), (2000 + n, one.1));
        }
        k.tidy(3000);
        assert_eq!(k.0.len(), KEPT_SONGS);
        assert!(k.get(&song(1), 3000).is_none(), "the oldest goes first");
        k.tidy(2000 + KEEP * 2);
        assert!(k.0.is_empty());
    }
    #[test]
    fn titles_and_artists() {
        assert_eq!(plain_title("Song (feat. Someone) [2011 Remaster]"), "Song");
        assert_eq!(plain_title("Song - 2009 Remastered Version"), "Song");
        assert_eq!(
            plain_title("Without You (Live) - Radio Edit"),
            "Without You (Live)"
        );
        assert_eq!(
            plain_title("Song - Part Two (Withering)"),
            "Song - Part Two (Withering)"
        );
        assert_eq!(plain_title("Broken ("), "Broken (");
        assert_eq!(first_artist("A feat. B, C"), "A");
        assert_eq!(first_artist("Simon & Garfunkel"), "Simon");
        assert_eq!(first_artist("Malcolm X"), "Malcolm X");
    }
    #[test]
    fn the_right_song_wins() {
        let track = |title: &str, artist: &str, dur: u64| Track {
            title: title.into(),
            artist: artist.into(),
            dur,
            ..Track::empty()
        };
        let want = Wanted {
            title: "Dancing Queen - Remastered 2001".into(),
            artist: "ABBA".into(),
            dur: 231_000,
            ..Default::default()
        };
        let s = |t: &str, a: &str, d: u64, song: bool| score(&want, &track(t, a, d), song);
        let right = s("Dancing Queen", "ABBA", 232_000, true);
        assert!(right > 0.95, "{right}");
        for other in [
            s("Dancing Queen (Live)", "ABBA", 240_000, true),
            s("Dancing Queen", "The Cover Girls", 230_000, true),
            s("Dancing Queen (Slowed)", "Somebody", 280_000, false),
            s("Waterloo", "ABBA", 165_000, true),
        ] {
            assert!(other < right - 0.2, "{other}")
        }
        assert!(s("Waterloo", "ABBA", 165_000, true) < SURE);
        assert!(
            s(
                "ABBA - Dancing Queen (Official Video)",
                "AbbaVEVO",
                233_000,
                false
            ) >= SURE
        );
    }
}
