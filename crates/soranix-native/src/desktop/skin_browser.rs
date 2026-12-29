//! The Skin browser (main menu, or Alt+S): a picture of the chosen skin on the left, the names of
//! all of them on the right, and Apply to wear it. Looking at one doesn't put it on. Also adding
//! skins: one, several, or a ZIP full of them.
use super::*;
use gtk::{cairo, gdk::keys::constants as key, glib::Propagation, pango, Orientation::*};
use std::time::Instant;
use std::sync::{
    atomic::{AtomicUsize, Ordering::Relaxed},
    Arc, Mutex,
};

const NAME: &str = "SKIN BROWSER";
/// Soranix's own look has this name in the settings.
const NONE: &str = "Soranix";
/// Pictures kept for going back and forth, about 1.6 MB each.
const KEEP: usize = 8;
const NOTHING: &str = "No skin has that in its name.";

fn folder() -> PathBuf {
    root().join("skins")
}
/// Soranix ended twice within seconds of starting with this skin: this time it stays off.
/// (counted in a small file, which goes away once the player has run for a while)
pub(super) fn fell(root: &Path, skin: &str) -> bool {
    let file = root.join(STARTS);
    if skin::kind(skin).is_none() {
        return false;
    }
    let before = std::fs::read_to_string(&file).unwrap_or_default();
    let before = before.split_once(' ').filter(|b| b.1 == skin).and_then(|b| b.0.parse().ok());
    let times: u32 = before.unwrap_or(0);
    if times >= 2 {
        let _ = std::fs::remove_file(&file);
        return true;
    }
    let _ = std::fs::write(&file, format!("{} {skin}", times + 1));
    false
}
const STARTS: &str = "skin-starts";
pub(super) fn stands() {
    glib::timeout_add_local_once(Duration::from_secs(6), ended);
}
/// The player ends as it should, or has run for a while.
pub(super) fn ended() {
    let _ = std::fs::remove_file(root().join(STARTS));
}
/// Can there be a skin in this file?
pub(super) fn may_be(path: &Path) -> bool {
    let end = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
    ["wsz", "wal", "wmz", "zip"].iter().any(|k| end.eq_ignore_ascii_case(k))
}
pub(super) fn title(name: &str) -> String {
    if name == NONE {
        return "Soranix skin".into();
    }
    let end = skin::kind(name).map_or(0, str::len);
    name[..name.len() - end].replace('_', " ")
}
/// The names that have every word in them.
fn find(names: &[String], q: &str) -> Vec<String> {
    let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
    let has = |n: &&String| {
        let t = title(n).to_lowercase();
        words.iter().all(|w| t.contains(w))
    };
    names.iter().filter(has).cloned().collect()
}
/// Where a key goes in a list of `n`. `None`: a key that doesn't move.
fn step(at: Option<usize>, n: usize, k: gtk::gdk::keys::Key) -> Option<usize> {
    let i = at.map_or(-1, |i| i as i64);
    let to = match k {
        key::Down | key::KP_Down => i + 1,
        key::Up | key::KP_Up => i - 1,
        key::Page_Down | key::KP_Page_Down => i + 10,
        key::Page_Up | key::KP_Page_Up => i - 10,
        key::Home | key::KP_Home => 0,
        key::End | key::KP_End => n as i64 - 1,
        _ => return None,
    };
    (n > 0).then(|| to.clamp(0, n as i64 - 1) as usize)
}
/// Which part of the list a skin stands in.
fn part(name: &str) -> usize {
    match skin::kind(name) {
        _ if name == NONE => 0,
        Some(".wal") => 2,
        Some(".wmz") => 3,
        _ => 1,
    }
}
const PARTS: [&str; 4] = [
    "",
    "Classic skins (.wsz)",
    "Modern skins (.wal)",
    "Media Player skins (.wmz)",
];
/// No skin, the ones that come with Soranix, and the ones in the folder, each kind together.
fn all_names(dir: &Path) -> Vec<String> {
    let mut mine: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| skin::kind(n).is_some())
        .collect();
    mine.sort_by_key(|n| (part(n), n.to_lowercase()));
    let own = std::iter::once(NONE).chain(SKINS.iter().map(|s| s.0));
    own.map(str::to_owned).chain(mine).collect()
}

type Picture = Result<cairo::ImageSurface, String>;
struct Browser {
    app: std::rc::Weak<App>,
    d: gtk::Dialog,
    list: gtk::TreeView,
    q: gtk::Entry,
    view: gtk::DrawingArea,
    name: gtk::Label,
    note: gtk::Label,
    apply: gtk::Button,
    remove: gtk::Button,
    names: RefCell<Vec<String>>,
    shown: RefCell<Vec<String>>,
    sel: RefCell<String>,
    /// The row in the list of each skin that is shown (the parts have a row for their name).
    rows: RefCell<Vec<i32>>,
    shots: RefCell<Vec<(String, Picture)>>,
    turn: Cell<u32>,
    /// The list is being filled: what GTK picks meanwhile wasn't picked by anybody.
    filling: Cell<bool>,
    wheel: Cell<Option<Instant>>,
}
thread_local! {
    static OPEN: RefCell<Option<Rc<Browser>>> = const { RefCell::new(None) };
}
fn open() -> Option<Rc<Browser>> {
    OPEN.with(|o| o.borrow().clone())
}
/// Another skin was put on, here or somewhere else.
pub(super) fn worn(app: &Rc<App>) {
    let Some(b) = open() else { return };
    let on = app.cfg.borrow().skin.clone();
    let new = !b.names.borrow().contains(&on);
    if new {
        b.load();
        b.pick(&on)
    } else {
        b.fill()
    }
}

impl Browser {
    fn on(&self) -> String {
        let name = self.app.upgrade().map(|a| a.cfg.borrow().skin.clone());
        name.unwrap_or_default()
    }
    fn bad(&self, name: &str) -> Option<String> {
        let shots = self.shots.borrow();
        shots.iter().find(|s| s.0 == name)?.1.as_ref().err().cloned()
    }
    /// Look which skins there are.
    fn load(self: &Rc<Self>) {
        let names = all_names(&folder());
        if *self.names.borrow() == names {
            return;
        }
        if !names.contains(&self.sel.borrow()) {
            let on = self.on();
            let on = if names.contains(&on) { on } else { NONE.into() };
            self.sel.replace(on);
        }
        self.names.replace(names);
        self.fill()
    }
    fn fill(self: &Rc<Self>) {
        let shown = find(&self.names.borrow(), &self.q.text());
        let on = self.on();
        let (ink, ground) = self
            .app
            .upgrade()
            .map(|a| {
                let p = a.p.borrow();
                let c = skin::palette(&p.art);
                match p.classic {
                    true => ("#a4a8c2".to_owned(), "#23253a".to_owned()),
                    false => (skin::hex(c.label), skin::hex(c.panel)),
                }
            })
            .unwrap_or_default();
        self.filling.set(true);
        let bar = self.list.vadjustment();
        let at = bar.as_ref().map(|b| b.value());
        // (the light, the name, how many, is it a heading, its colours)
        let kinds = [glib::Type::STRING, glib::Type::STRING, glib::Type::STRING, glib::Type::BOOL];
        let store = gtk::ListStore::new(&kinds);
        let mut rows = vec![];
        let (mut n, mut was) = (0, 0);
        for name in &shown {
            let part = part(name);
            if part != was {
                was = part;
                let many = shown.iter().filter(|n| self::part(n) == part).count();
                store.insert_with_values(None, &[(1, &PARTS[part]), (2, &many.to_string()), (3, &true)]);
                n += 1
            }
            let light = if *name == on { "●" } else { "" };
            store.insert_with_values(None, &[(0, &light), (1, &title(name)), (2, &""), (3, &false)]);
            rows.push(n);
            n += 1
        }
        if shown.is_empty() {
            store.insert_with_values(None, &[(1, &NOTHING), (3, &true)]);
        }
        for c in self.list.columns() {
            for r in c.cells() {
                r.set_property("cell-background", &ground);
                r.set_property("foreground", &ink)
            }
        }
        self.list.set_model(Some(&store));
        self.rows.replace(rows);
        self.shown.replace(shown);
        self.show_row(false);
        if let (Some(b), Some(at)) = (bar, at) {
            b.set_value(at)
        }
        self.filling.set(false);
        self.info()
    }
    fn at(&self) -> Option<usize> {
        let sel = self.sel.borrow();
        self.shown.borrow().iter().position(|n| *n == *sel)
    }
    /// The chosen one's row is lit, and with `scroll` it is where it can be seen.
    fn show_row(&self, scroll: bool) {
        let was = self.filling.replace(true);
        let row = self.at().and_then(|i| self.rows.borrow().get(i).copied());
        let picked = self.list.selection();
        match row {
            Some(row) => {
                let path = gtk::TreePath::from_indicesv(&[row]);
                picked.select_path(&path);
                if scroll {
                    self.scroll(row, &path)
                }
            }
            None => picked.unselect_all(),
        }
        self.filling.set(was)
    }
    /// Only as far as needed, and with the first one of a part also the part's name.
    fn scroll(&self, row: i32, path: &gtk::TreePath) {
        let area = self.list.background_area(Some(path), gtk::TreeViewColumn::NONE);
        let bar = self.list.vadjustment().filter(|b| area.height() > 0 && b.page_size() > 1.);
        let Some(bar) = bar else {
            return self.list.scroll_to_cell(Some(path), gtk::TreeViewColumn::NONE, true, 0.5, 0.);
        };
        let high = area.height();
        // (every row is as high as this one)
        let below_heading = row > 0 && !self.rows.borrow().contains(&(row - 1));
        let first = (row - i32::from(below_heading)) * high;
        let (at, end) = (bar.value(), ((row + 1) * high) as f64 - bar.page_size());
        bar.set_value(at.max(end).min(first as f64))
    }
    fn info(&self) {
        let n = self.sel.borrow().clone();
        let (on, bad) = (n == self.on(), self.bad(&n));
        let own = SKINS.iter().any(|s| s.0 == n);
        let tr = |t: &str| match self.app.upgrade() {
            Some(a) => popup::tr(a.language(), t).to_string(),
            None => t.to_owned(),
        };
        self.name.set_text(&title(&n));
        self.note.set_text(&match &bad {
            Some(why) => format!("{} {why}", tr("This skin can't be shown:")),
            None if on => tr("This is the one you have on."),
            None if n == NONE => tr("Soranix's own look."),
            None if own => tr("Comes with Soranix."),
            None => tr("Added by you."),
        });
        self.apply.set_label(&tr(if on { "In use" } else { "Apply" }));
        self.apply.set_sensitive(!on && bad.is_none());
        self.remove.set_sensitive(n != NONE && !own)
    }
    fn pick(self: &Rc<Self>, name: &str) {
        self.sel.replace(name.to_owned());
        self.show_row(true);
        self.info();
        self.look()
    }
    /// The picture: a kept one at once, others when you stay on one. (holding an arrow key
    /// doesn't read every skin on the way)
    fn look(self: &Rc<Self>) {
        let turn = self.turn.get().wrapping_add(1);
        self.turn.set(turn);
        let name = self.sel.borrow().clone();
        {
            let mut shots = self.shots.borrow_mut();
            if let Some(i) = shots.iter().position(|s| s.0 == name) {
                // (the one looked at last is dropped last)
                let s = shots.remove(i);
                shots.push(s);
                self.view.queue_draw();
                return;
            }
        }
        let b = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(70), move || {
            let Some(me) = b.upgrade().filter(|b| b.turn.get() == turn) else { return };
            let Some(app) = me.app.upgrade() else { return };
            let of = name.clone();
            let read = async move { tokio::task::spawn_blocking(move || skin::shot(&of)).await };
            app.services.task(read, move |shot| {
                let Some(b) = b.upgrade() else { return };
                let shot = shot.unwrap_or_else(|_| Err("Cannot read skin".into()));
                let shot = shot.and_then(|s| s.surface().ok_or_else(|| "Cannot read skin".into()));
                let mut shots = b.shots.borrow_mut();
                shots.retain(|s| s.0 != name);
                if shots.len() >= KEEP {
                    drop(shots.remove(0))
                }
                shots.push((name, shot));
                drop(shots);
                if b.turn.get() == turn {
                    b.view.queue_draw();
                    b.info()
                }
            })
        });
    }
    fn draw(&self, c: &cairo::Context) {
        const EDGE: f64 = 6.;
        let (w, h) = (self.view.allocated_width() as f64, self.view.allocated_height() as f64);
        let shots = self.shots.borrow();
        let sel = self.sel.borrow();
        // (the last picture stays until the next one is there)
        let now = shots.iter().find(|s| s.0 == *sel).or(shots.last());
        let Some((_, Ok(pic))) = now else { return };
        let (pw, ph) = (pic.width() as f64, pic.height() as f64);
        let k = ((w - 2. * EDGE) / pw).min((h - 2. * EDGE) / ph);
        if k <= 0. {
            return;
        }
        c.translate((w - pw * k) / 2., (h - ph * k) / 2.);
        c.scale(k, k);
        if c.set_source_surface(pic, 0., 0.).is_ok() {
            c.source().set_filter(cairo::Filter::Good);
            let _ = c.paint();
        }
    }
    fn wear(self: &Rc<Self>) {
        let name = self.sel.borrow().clone();
        if name == self.on() || self.bad(&name).is_some() {
            return;
        }
        if let Some(a) = self.app.upgrade() {
            a.put_on(&name)
        }
    }
    fn go(self: &Rc<Self>, k: gtk::gdk::keys::Key) -> bool {
        let to = step(self.at(), self.shown.borrow().len(), k);
        let name = to.and_then(|i| self.shown.borrow().get(i).cloned());
        if let Some(name) = &name {
            self.pick(name)
        }
        name.is_some()
    }
    fn typed(self: &Rc<Self>) {
        self.fill();
        let first = self.shown.borrow().first().cloned();
        if let Some(first) = first.filter(|_| self.at().is_none()) {
            self.pick(&first)
        }
    }
    fn key(self: &Rc<Self>, e: &gtk::gdk::EventKey) -> Propagation {
        use gtk::gdk::ModifierType as M;
        let (code, held) = (e.keyval(), e.state());
        let (ctrl, alt) = (held.contains(M::CONTROL_MASK), held.contains(M::MOD1_MASK));
        let typing = self.q.is_focus();
        if alt && !ctrl && matches!(code, key::s | key::S) {
            self.d.close();
            return Propagation::Stop;
        }
        if ctrl || alt {
            return Propagation::Proceed;
        }
        let on_button = gtk::prelude::GtkWindowExt::focused_widget(&self.d).is_some_and(|w| w.is::<gtk::Button>());
        match code {
            key::Escape if typing && !self.q.text().is_empty() => self.q.set_text(""),
            key::Escape => self.d.close(),
            key::Return | key::KP_Enter if !on_button => self.wear(),
            // (in the search box these two belong to what is written)
            key::Home | key::End | key::KP_Home | key::KP_End if typing => return Propagation::Proceed,
            _ if self.go(code) => {}
            _ => return Propagation::Proceed,
        }
        Propagation::Stop
    }
    fn take_out(self: &Rc<Self>) {
        let name = self.sel.borrow().clone();
        let Some(a) = self.app.upgrade() else { return };
        if part(&name) == 0 || SKINS.iter().any(|s| s.0 == name) {
            return;
        }
        let ask = format!("Remove the skin \"{}\" from Soranix's skins folder?", title(&name));
        if !extras::yes_or_no(self.d.upcast_ref(), &ask) {
            return;
        }
        let at = self.at().unwrap_or(0);
        if a.cfg.borrow().skin == name {
            a.change_skin(NONE)
        }
        if std::fs::remove_file(folder().join(&name)).is_err() {
            return a.status("Cannot remove this skin's file");
        }
        a.cfg.borrow_mut().modern_kept.retain(|k| k.0 != name);
        a.save();
        a.flash("SKIN REMOVED", 1500);
        self.shots.borrow_mut().retain(|s| s.0 != name);
        self.load();
        let next = {
            let shown = self.shown.borrow();
            shown.get(at.min(shown.len().saturating_sub(1))).cloned()
        };
        if let Some(next) = next {
            self.pick(&next)
        }
    }
}

/// A name that a file can have everywhere.
fn file_name(name: &str) -> String {
    let odd = |c: char| c.is_control() || "<>:\"/\\|?*".contains(c);
    let name: String = name.chars().map(|c| if odd(c) { '_' } else { c }).take(120).collect();
    let name = name
        .trim()
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace())
        .to_owned();
    if name.is_empty() {
        return "Skin".into();
    }
    let base = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || matches!(base.as_bytes(), [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9']);
    if reserved { format!("_{name}") } else { name }
}
/// Puts a skin into the folder; one that can't be worn isn't added. Gives its name there.
fn keep(dir: &Path, name: &str, bytes: &[u8]) -> Result<String, String> {
    // (a skin may come as a .zip: it is kept as what it is)
    let end = skin::check(bytes)?;
    let stem = Path::new(name).file_stem().unwrap_or_default().to_string_lossy();
    let stem = file_name(&stem);
    std::fs::create_dir_all(dir).map_err(|_| "Cannot create skin folder")?;
    // (two at once don't take the same name)
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for i in 1..10000 {
        let name = match i {
            1 => format!("{stem}{end}"),
            _ => format!("{stem} ({i}){end}"),
        };
        let path = dir.join(&name);
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                soranix_core::storage::write_private_file(&path, bytes).map_err(|_| "Unable to save skin")?;
                return Ok(name);
            }
            // The same skin again.
            Ok(m) if m.is_file() && m.len() == bytes.len() as u64 && std::fs::read(&path).is_ok_and(|b| b == bytes) => {
                return Ok(name)
            }
            _ => {}
        }
    }
    Err("Choose a different skin name".into())
}
/// Several files to choose, with the endings of skins.
fn choose(parent: &gtk::Window) -> Vec<PathBuf> {
    let d = gtk::FileChooserDialog::new(Some("Load a skin file"), Some(parent), gtk::FileChooserAction::Open);
    d.set_select_multiple(true);
    let some = gtk::FileFilter::new();
    some.set_name(Some("Skins (.wsz, .wal, .wmz, .zip)"));
    some.add_custom(gtk::FileFilterFlags::FILENAME, |f| f.filename().is_some_and(|f| may_be(Path::new(&f))));
    d.add_filter(some);
    d.add_buttons(&[("Cancel", gtk::ResponseType::Cancel), ("Open", gtk::ResponseType::Accept)]);
    extras::dress_files(&d);
    let files = match d.run() {
        gtk::ResponseType::Accept => d.filenames(),
        _ => vec![],
    };
    d.close();
    files
}

impl App {
    /// Wears a skin somebody picked, and says so.
    fn put_on(self: &Rc<Self>, name: &str) {
        self.change_skin(name);
        if self.cfg.borrow().skin == name {
            self.save();
            let what = if name == NONE { NONE.into() } else { title(name) };
            self.flash(&format!("SKIN: {}", what.to_uppercase()), 2000)
        } else {
            self.flash("THIS SKIN COULD NOT BE USED", 4000)
        }
    }
    /// Adds skins, from files or ZIPs of them. One alone is worn at once.
    pub(super) fn add_skins(self: &Rc<Self>, files: Vec<PathBuf>) {
        let files: Vec<PathBuf> = files.into_iter().filter(|f| may_be(f)).collect();
        if files.is_empty() {
            return self.flash("NOT A SKIN (.WSZ, .WAL OR .WMZ) FILE", 2500);
        }
        let look = move || {
            let mut all = vec![];
            for f in files {
                let of = skin::skins_in(&f)?;
                all.extend(of.into_iter().map(|s| (f.clone(), s)))
            }
            if let [(f, s)] = &all[..] {
                return Ok((Some(keep(&folder(), &s.name, &s.read(f)?)?), all));
            }
            Ok((None, all))
        };
        let a = Rc::downgrade(self);
        let work = async move { tokio::task::spawn_blocking(look).await };
        self.services.task(work, move |done: Result<Result<_, String>, _>| {
            let Some(a) = a.upgrade() else { return };
            let done = done.unwrap_or_else(|_| Err("Cannot read skin".into()));
            match done {
                Ok((Some(name), _)) => a.put_on(&name),
                Ok((None, all)) => a.add_many(all),
                Err(why) => {
                    a.status(&format!("This skin could not be added: {why}"));
                    a.flash(&format!("SKIN NOT ADDED: {why}"), 5000)
                }
            }
        })
    }
    fn add_many(self: &Rc<Self>, all: Vec<(PathBuf, skin::Found)>) {
        let total = all.len();
        let ask = format!("Add these {total} skins to Soranix?");
        let parent = open().map(|b| b.d.clone().upcast::<gtk::Window>());
        if !extras::yes_or_no(parent.as_ref().unwrap_or(self.front()), &ask) {
            return;
        }
        // [the next one, added, not added]
        let count: Arc<[AtomicUsize; 3]> = Default::default();
        let c = count.clone();
        let work = move || {
            // (the music goes on: half of the processor is enough)
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4);
            std::thread::scope(|s| {
                for _ in 0..threads {
                    s.spawn(|| {
                        while let Some((f, one)) = all.get(c[0].fetch_add(1, Relaxed)) {
                            let add = || keep(&folder(), &one.name, &one.read(f)?);
                            let add = std::panic::catch_unwind(std::panic::AssertUnwindSafe(add));
                            c[if matches!(add, Ok(Ok(_))) { 1 } else { 2 }].fetch_add(1, Relaxed);
                        }
                    });
                }
            })
        };
        let (a, c) = (Rc::downgrade(self), count.clone());
        let say = glib::timeout_add_local(Duration::from_millis(400), move || {
            let Some(a) = a.upgrade() else { return glib::ControlFlow::Break };
            let n = c[1].load(Relaxed) + c[2].load(Relaxed);
            if n == total {
                return glib::ControlFlow::Break;
            }
            a.flash(&format!("ADDING SKINS: {n} / {total}"), 3000);
            glib::ControlFlow::Continue
        });
        let _ = say;
        let a = Rc::downgrade(self);
        let work = async move { tokio::task::spawn_blocking(work).await };
        self.services.task(work, move |_| {
            let Some(a) = a.upgrade() else { return };
            let (n, bad) = (count[1].load(Relaxed), count[2].load(Relaxed));
            let not = if bad > 0 { format!(" ({bad} NOT)") } else { String::new() };
            a.flash(&format!("SKINS ADDED: {n}{not}"), 4000);
            if n > 0 {
                a.skin_browser(Some(true));
                if let Some(b) = open() {
                    b.load()
                }
            }
        })
    }
    /// Opens the Skin browser, or closes it. `None`: whichever it isn't.
    pub(super) fn skin_browser(self: &Rc<Self>, on: Option<bool>) {
        if let Some(b) = open() {
            return match on {
                None | Some(false) => b.d.close(),
                Some(true) => b.d.present(),
            };
        }
        if on == Some(false) {
            return;
        }
        let w = lists::Rows::new(self, NAME, 660, 520);
        let label = |id: &str| {
            let l = gtk::Label::new(None);
            l.set_widget_name(id);
            l.set_xalign(0.);
            l
        };
        let view = gtk::DrawingArea::new();
        view.add_events(gtk::gdk::EventMask::SCROLL_MASK | gtk::gdk::EventMask::SMOOTH_SCROLL_MASK);
        let well = gtk::Frame::new(None);
        well.set_widget_name("skin-view");
        well.add(&view);
        let (name, note) = (label("skin-name"), label("skin-note"));
        name.set_ellipsize(pango::EllipsizeMode::End);
        note.set_line_wrap(true);
        note.set_lines(2);
        note.set_ellipsize(pango::EllipsizeMode::End);
        note.set_width_chars(1);
        let apply = button("Apply", || {});
        let row = gtk::Box::new(Horizontal, 8);
        row.set_size_request(-1, 30);
        apply.set_valign(gtk::Align::Center);
        row.pack_start(&note, true, true, 0);
        row.pack_end(&apply, false, false, 0);
        let left = gtk::Box::new(Vertical, 6);
        left.pack_start(&well, true, true, 0);
        left.pack_start(&name, false, false, 0);
        left.pack_start(&row, false, false, 0);

        let q = gtk::Entry::new();
        q.set_placeholder_text(Some(&popup::tr(self.language(), "Find a skin")));
        let list = gtk::TreeView::new();
        list.set_widget_name("skin-list");
        list.set_headers_visible(false);
        list.set_enable_search(false);
        list.set_fixed_height_mode(true);
        let column = |at: i32, wide: i32, wider: bool| {
            let (c, r) = (gtk::TreeViewColumn::new(), gtk::CellRendererText::new());
            if wider {
                r.set_ellipsize(pango::EllipsizeMode::End)
            } else if at == 2 {
                r.set_xalign(1.)
            } else {
                r.set_property("scale", 0.7)
            }
            r.set_ypad(2);
            gtk::prelude::TreeViewColumnExt::pack_start(&c, &r, true);
            // (the names of the parts have colours of their own)
            for (what, from) in [("text", at), ("cell-background-set", 3), ("foreground-set", 3)] {
                gtk::prelude::TreeViewColumnExt::add_attribute(&c, &r, what, from)
            }
            c.set_sizing(gtk::TreeViewColumnSizing::Fixed);
            c.set_fixed_width(wide);
            c.set_expand(wider);
            list.append_column(&c)
        };
        column(0, 16, false);
        column(1, 120, true);
        column(2, 34, false);
        list.set_tooltip_column(1);
        let sc = ui::scroller();
        sc.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        sc.add(&list);
        let right = gtk::Box::new(Vertical, 6);
        right.set_size_request(244, -1);
        right.pack_start(&q, false, false, 0);
        right.pack_start(&sc, true, true, 0);

        let a = Rc::downgrade(self);
        w.button("LOAD A SKIN FILE", "Load skin files (.wsz, .wal, .wmz), or a ZIP full of them", move || {
            if let (Some(a), Some(b)) = (a.upgrade(), open()) {
                let files = choose(b.d.upcast_ref());
                if !files.is_empty() {
                    a.add_skins(files)
                }
            }
        });
        w.button("GET SKINS", "Get skins (Winamp Skin Museum)", || {
            catalog::open("https://skins.webamp.org/");
        });
        let a = Rc::downgrade(self);
        w.button("SKINS FOLDER", "Open the skins folder", move || {
            let dir = folder();
            let there = std::fs::create_dir_all(&dir).is_ok();
            if !there || !url::Url::from_directory_path(&dir).is_ok_and(|u| catalog::open(u.as_str())) {
                if let Some(a) = a.upgrade() {
                    a.status("Cannot open the skins folder")
                }
            }
        });
        let remove = w.button("REMOVE", "Remove this skin from the skins folder", || {
            if let Some(b) = open() {
                b.take_out()
            }
        });
        let body = gtk::Box::new(Horizontal, 8);
        body.set_margin(6);
        body.pack_start(&left, true, true, 0);
        body.pack_start(&right, false, false, 0);
        let area = w.d.content_area();
        area.pack_start(&body, true, true, 0);
        area.pack_start(&w.buttons, false, false, 0);

        let b = Rc::new(Browser {
            app: Rc::downgrade(self),
            d: w.d,
            list,
            q,
            view,
            name,
            note,
            apply,
            remove,
            names: Default::default(),
            shown: Default::default(),
            sel: RefCell::new(self.cfg.borrow().skin.clone()),
            rows: Default::default(),
            shots: Default::default(),
            turn: Cell::new(0),
            filling: Cell::new(false),
            wheel: Cell::new(None),
        });
        b.wire();
        // (it lives until the window goes; everything in the window only knows where it is)
        OPEN.with(|o| o.replace(Some(b.clone())));
        b.load();
        b.d.show_all();
        let sel = b.sel.borrow().clone();
        b.pick(&sel);
        b.list.grab_focus()
    }
}
impl Browser {
    fn wire(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        let with = move |f: &dyn Fn(&Rc<Browser>)| {
            if let Some(b) = me.upgrade() {
                f(&b)
            }
        };
        let w = with.clone();
        self.apply.connect_clicked(move |_| w(&|b| b.wear()));
        let w = with.clone();
        self.q.connect_changed(move |_| w(&|b| b.typed()));
        let w = with.clone();
        self.view.connect_draw(move |_, c| {
            w(&|b| b.draw(c));
            Propagation::Stop
        });
        // The mouse wheel over the picture goes through the skins too.
        let w = with.clone();
        self.view.connect_scroll_event(move |_, e| {
            use gtk::gdk::ScrollDirection::*;
            let down = match e.direction() {
                Down => true,
                Up => false,
                Smooth if e.delta().1 != 0. => e.delta().1 > 0.,
                _ => return Propagation::Stop,
            };
            w(&|b| {
                if b.wheel.get().is_none_or(|t| t.elapsed() >= Duration::from_millis(90)) {
                    b.wheel.set(Some(Instant::now()));
                    b.go(if down { key::Down } else { key::Up });
                }
            });
            Propagation::Stop
        });
        let w = with.clone();
        self.list.selection().connect_changed(move |picked| {
            w(&|b| {
                if b.filling.get() {
                    return;
                }
                let row = picked.selected().and_then(|(m, i)| m.path(&i)).and_then(|p| p.indices().first().copied());
                let at = row.and_then(|row| b.rows.borrow().iter().position(|r| *r == row));
                let name = at.and_then(|i| b.shown.borrow().get(i).cloned());
                match name {
                    Some(name) if name != *b.sel.borrow() => {
                        b.sel.replace(name);
                        b.info();
                        b.look()
                    }
                    Some(_) => {}
                    // (the name of a part can't be chosen)
                    None => b.show_row(false),
                }
            })
        });
        let w = with.clone();
        self.list.connect_row_activated(move |_, path, _| {
            let row = path.indices().first().copied();
            w(&|b| {
                if row.is_some_and(|r| b.rows.borrow().contains(&r)) {
                    b.wear()
                }
            })
        });
        let me = Rc::downgrade(self);
        self.d.connect_key_press_event(move |_, e| me.upgrade().map_or(Propagation::Proceed, |b| b.key(e)));
        // Skins copied into the folder meanwhile.
        let w = with.clone();
        self.d.connect_is_active_notify(move |d| {
            if d.is_active() {
                w(&|b| b.load())
            }
        });
        self.d.drag_dest_set(
            gtk::DestDefaults::ALL,
            &[gtk::TargetEntry::new("text/uri-list", gtk::TargetFlags::OTHER_APP, 0)],
            gtk::gdk::DragAction::COPY,
        );
        let app = self.app.clone();
        self.d.connect_drag_data_received(move |_, _, _, _, data, _, _| {
            let path = |u: gtk::glib::GString| url::Url::parse(&u).ok()?.to_file_path().ok();
            let files: Vec<PathBuf> = data.uris().into_iter().filter_map(path).collect();
            if let Some(a) = app.upgrade().filter(|_| !files.is_empty()) {
                a.add_skins(files)
            }
        });
        self.d.connect_destroy(|_| {
            OPEN.with(|o| o.take());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somebody_new_starts_with_soranixs_own_skin() {
        let read = |s: &str| serde_json::from_str::<super::super::Settings>(s).unwrap().skin;
        assert_eq!(read("{}"), NONE);
        // Whoever picked another one keeps it.
        assert_eq!(read(r#"{"skin":"Classic"}"#), "Classic");
    }
    #[test]
    fn order_search_and_keys() {
        let dir = std::env::temp_dir().join(format!("soranix-skb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["b_Two.wmz", "Zed.wsz", "apple_pie.WAL", "alpha.wsz", "notes.txt"] {
            std::fs::write(dir.join(n), b"x").unwrap()
        }
        let names = all_names(&dir);
        assert_eq!(names[..2], [NONE.to_owned(), "Classic".into()]);
        assert_eq!(names[1 + SKINS.len()..], ["alpha.wsz", "Zed.wsz", "apple_pie.WAL", "b_Two.wmz"].map(String::from));
        assert_eq!(title("apple_pie.WAL"), "apple pie");
        assert_eq!(find(&names, "PIE app"), ["apple_pie.WAL"]);
        assert_eq!(find(&names, "wsz"), Vec::<String>::new());
        assert_eq!(find(&names, " ").len(), names.len());
        assert_eq!(step(Some(0), 5, key::Up), Some(0));
        assert_eq!(step(Some(3), 5, key::Page_Down), Some(4));
        assert_eq!(step(None, 5, key::Down), Some(0));
        assert_eq!(step(Some(1), 0, key::Down), None);
        assert_eq!(step(Some(1), 5, key::a), None);
        std::fs::remove_dir_all(&dir).unwrap()
    }
    #[test]
    fn a_skin_that_ends_the_player_twice_stays_off() {
        let dir = tempfile::tempdir().unwrap();
        let start = |skin: &str| fell(dir.path(), skin);
        assert_eq!([start("a b.wal"), start("a b.wal"), start("a b.wal")], [false, false, true]);
        assert_eq!([start("a b.wal"), start("c.wmz"), start("a b.wal")], [false; 3]);
        assert!(!start("Classic") && !start("Classic"));
    }
    #[test]
    fn a_skin_is_kept_once_and_a_broken_one_never() {
        let dir = std::env::temp_dir().join(format!("soranix-keep-{}", std::process::id()));
        let (one, two) = (SKINS[0].1, SKINS[1].1);
        assert_eq!(keep(&dir, "My: skin?.zip", one).unwrap(), "My_ skin_.wsz");
        assert_eq!(keep(&dir, "My: skin?.zip", one).unwrap(), "My_ skin_.wsz");
        assert_eq!(keep(&dir, "My: skin?.wsz", two).unwrap(), "My_ skin_ (2).wsz");
        assert!(keep(&dir, "bad.wsz", b"no skin").is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap()
    }
    #[test]
    fn reserved_and_trailing_skin_names_are_made_safe() {
        assert_eq!(file_name("CON"), "_CON");
        assert_eq!(file_name("nul .extra"), "_nul .extra");
        assert_eq!(file_name("com1 "), "_com1");
        assert_eq!(file_name("cool . ."), "cool");
        assert_eq!(file_name(" . . "), "Skin");
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(keep(dir.path(), "CON.wsz", SKINS[0].1).unwrap(), "_CON.wsz");
    }
}
