//! "Download songs": picked songs, or a whole playlist or album, saved as audio files with their
//! title, artist, album and cover. YouTube Music songs come from YouTube Music, Spotify songs from
//! the same song there, songs of one's own server (Navidrome, Plex, Jellyfin) as they are.
//! SoundCloud's rules for apps don't allow downloading, so its songs are left out.
use super::*;
use std::collections::{HashMap, VecDeque};
use tokio::task::AbortHandle;
mod get;
use get::{on_server, Step, Tools};

const NAME: &str = "SORANIX DOWNLOAD SONGS";
/// As many songs at the same time.
const AT_ONCE: usize = 2;
const GREEN: &str = "#00e000";
const YELLOW: &str = "#e8d048";
const RED: &str = "#ff6050";
const GREY: &str = "#9098a8";

/// Can this song be saved as a file?
pub(super) fn can(t: &Track) -> bool {
    let known = t.service == SP || (t.service == YT && catalog::valid_id(YT, &t.id));
    t.kind == "track" && !t.episode() && !t.live() && (on_server(t) || known)
}
/// Does this service have songs that can?
pub(super) fn service_can(svc: usize) -> bool {
    matches!(svc, 1 | 2 | JF | YT | SP)
}

#[derive(Clone, Debug, Default, PartialEq)]
enum State {
    #[default]
    New,
    Next,
    Find,
    Doing(Step),
    Saved(String),
    There,
    NotFound,
    Failed(String),
    Stopped,
}
impl State {
    fn says(&self) -> (String, &'static str) {
        let text = |s: &str| s.to_owned();
        match self {
            State::New => (String::new(), GREY),
            State::Next => (text("waiting"), GREY),
            State::Find => (text("looking up..."), GREY),
            State::Doing(Step::Load(n)) => (format!("{n}%"), YELLOW),
            State::Doing(Step::Slow) => (text("YouTube asked to slow down"), GREY),
            State::Doing(Step::Tags) => (text("tagging..."), YELLOW),
            State::Saved(note) if note.is_empty() => (text("saved"), GREEN),
            State::Saved(note) => (format!("saved ({note})"), GREEN),
            State::There => (text("already there"), GREEN),
            State::NotFound => (text("not on YouTube Music"), RED),
            State::Failed(why) => (format!("failed: {why}"), RED),
            State::Stopped => (text("stopped"), GREY),
        }
    }
}
struct Song {
    t: Track,
    on: bool,
    state: State,
    /// Which of the lists it came with.
    list: usize,
}
struct Window {
    d: gtk::Dialog,
    model: gtk::ListStore,
    songs: RefCell<Vec<Song>>,
    /// The names of the lists; without one the songs go into the folder itself.
    lists: RefCell<Vec<Option<String>>>,
    /// Lists that come after the one that is on its way.
    later: RefCell<VecDeque<usize>>,
    works: Cell<bool>,
    stop: Cell<bool>,
    jobs: RefCell<Vec<AbortHandle>>,
    tools: RefCell<Tools>,
    folder: gtk::Label,
    about_tools: gtk::Label,
    message: gtk::Label,
    all: gtk::CheckButton,
    /// The "all" box is being set by Soranix itself.
    quiet: Cell<bool>,
    go: gtk::Button,
    held: RefCell<Vec<gtk::Widget>>,
}
thread_local! {
    static OPEN: RefCell<Option<Rc<Window>>> = const { RefCell::new(None) };
}
fn songs_word(n: usize) -> String {
    format!("{n} song{}", if n == 1 { "" } else { "s" })
}
/// The playlist file: every song of the list that is in the folder, in the list's order.
fn playlist(songs: &[(&Track, PathBuf)]) -> String {
    let mut out = String::from("#EXTM3U\n");
    let mut seen = std::collections::HashSet::new();
    for (t, file) in songs {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if seen.insert(name.clone()) {
            let label = t.label().replace(['\r', '\n'], " ");
            out += &format!("#EXTINF:{},{label}\n{name}\n", t.dur / 1000)
        }
    }
    out
}
/// The file of a song that is in the folder, of whatever kind.
fn there(dir: &Path, t: &Track) -> Option<PathBuf> {
    let name = get::name_of(t);
    ["m4a", "mp3", "flac", "wav", "aiff", "aif", "ogg", "opus"]
        .iter()
        .map(|kind| dir.join(format!("{name}.{kind}")))
        .find(|f| f.is_file())
}

impl Window {
    fn draw_row(&self, i: usize) {
        let songs = self.songs.borrow();
        let (Some(s), Some(row)) = (songs.get(i), self.model.iter_nth_child(None, i as i32)) else {
            return;
        };
        let (says, color) = s.state.says();
        self.model.set(&row, &[(0, &s.on), (3, &says), (4, &color)])
    }
    fn set(&self, i: usize, state: State) {
        if let Some(s) = self.songs.borrow_mut().get_mut(i) {
            s.state = state
        }
        self.draw_row(i)
    }
    fn sum(&self) {
        let songs = self.songs.borrow();
        let on = songs.iter().filter(|s| s.on).count();
        self.quiet.set(true);
        self.all.set_active(on > 0 && on == songs.len());
        self.all.set_inconsistent(on > 0 && on < songs.len());
        self.quiet.set(false);
        self.all.set_label(&format!("All ({on} of {} ticked)", songs.len()));
        self.all.set_visible(!songs.is_empty());
        let works = self.works.get();
        self.go.set_label(&match (works, on == songs.len()) {
            (true, _) => "STOP".into(),
            (_, true) => "DOWNLOAD".into(),
            _ => format!("DOWNLOAD {on}"),
        });
        self.go.set_sensitive(works || on > 0);
        for w in self.held.borrow().iter() {
            w.set_sensitive(!works)
        }
    }
    /// How many ended how, in words.
    fn result(&self, list: usize) -> String {
        let songs = self.songs.borrow();
        let n = |f: fn(&State) -> bool| songs.iter().filter(|s| s.list == list && f(&s.state)).count();
        let parts = [
            (n(|s| matches!(s, State::Saved(_))), "saved"),
            (n(|s| *s == State::There), "already there"),
            (n(|s| *s == State::NotFound), "not found"),
            (n(|s| matches!(s, State::Failed(_))), "failed"),
        ];
        let parts = parts.iter().filter(|p| p.0 > 0).map(|(n, what)| format!("{n} {what}"));
        let text = parts.collect::<Vec<_>>().join(", ");
        if text.is_empty() {
            return "nothing saved".into();
        }
        text
    }
    /// More songs at the end of the list. Returns which list they are, when there are new ones.
    fn add(&self, songs: Vec<Track>, name: Option<String>) -> Option<usize> {
        let list = self.lists.borrow().len();
        let first = self.songs.borrow().len();
        {
            let mut all = self.songs.borrow_mut();
            for t in songs {
                let same = |s: &Song| s.t.service == t.service && s.t.id == t.id;
                if !all.iter().any(same) {
                    all.push(Song { t, on: true, state: State::New, list })
                }
            }
            for (i, s) in all.iter().enumerate().skip(first) {
                let row = self.model.append();
                let (n, name) = (format!("{}.", i + 1), s.t.label());
                self.model.set(&row, &[(0, &true), (1, &n), (2, &name), (3, &""), (4, &GREY)])
            }
        }
        if self.songs.borrow().len() == first {
            return None;
        }
        self.lists.borrow_mut().push(name);
        self.sum();
        Some(list)
    }
    fn show_tools(&self) {
        let tools = self.tools.borrow();
        self.about_tools.set_text(&match tools.ready() {
            true => "Ready: yt-dlp and ffmpeg are on this computer.".to_owned(),
            false => format!(
                "The first download gets {} once, from their official GitHub releases, checked \
                 against their published fingerprints.",
                tools.missing()
            ),
        })
    }
    fn dir(&self, app: &App, list: usize) -> PathBuf {
        let dir = app.download_folder();
        match self.lists.borrow().get(list) {
            Some(Some(name)) => dir.join(services::file_name(name)),
            _ => dir,
        }
    }
    fn show_folder(&self, app: &App) {
        let dir = app.download_folder();
        self.folder.set_text(&format!("Save to: {}", dir.display()));
    }
    /// Waits for something that is done beside the window, and can be stopped.
    async fn wait<T: Send + 'static>(
        &self,
        app: &App,
        work: impl std::future::Future<Output = T> + Send + 'static,
    ) -> Option<T> {
        let job = app.services.rt.spawn(work);
        {
            let mut jobs = self.jobs.borrow_mut();
            jobs.retain(|j| !j.is_finished());
            jobs.push(job.abort_handle())
        }
        job.await.ok()
    }
    fn stop(&self) {
        self.stop.set(true);
        self.later.borrow_mut().clear();
        for j in self.jobs.borrow_mut().drain(..) {
            j.abort()
        }
    }
    /// Downloads the ticked songs of this list, after what is on its way.
    fn start(self: &Rc<Self>, app: &Rc<App>, list: usize) {
        if self.works.get() {
            self.later.borrow_mut().push_back(list);
            return self.message.set_text("Added: next, after this download.");
        }
        self.works.set(true);
        self.stop.set(false);
        let (me, a) = (self.clone(), app.clone());
        glib::MainContext::default().spawn_local(async move {
            let mut next = Some(list);
            let mut end = String::new();
            while let Some(list) = next {
                end = match me.whole(&a, list).await {
                    Ok(()) if me.stop.get() => format!("Stopped: {}.", me.result(list)),
                    Ok(()) => format!("Finished: {}.", me.result(list)),
                    Err(e) => e,
                };
                next = me.later.borrow_mut().pop_front().filter(|_| !me.stop.get())
            }
            me.works.set(false);
            me.jobs.borrow_mut().clear();
            me.message.set_text(&end);
            me.sum();
            if !me.d.is_visible() {
                a.flash(&format!("DOWNLOAD: {}", end.to_uppercase()), 4000);
                me.d.close()
            }
        });
        self.sum()
    }
    async fn whole(self: &Rc<Self>, app: &Rc<App>, list: usize) -> Result<(), String> {
        let mine: Vec<usize> = {
            let songs = self.songs.borrow();
            let mine = songs.iter().enumerate().filter(|(_, s)| s.on && s.list == list);
            // (what is saved already is not done twice)
            mine.filter(|(_, s)| !matches!(s.state, State::Saved(_))).map(|(i, _)| i).collect()
        };
        for &i in &mine {
            self.set(i, State::Next)
        }
        let done = self.each(app, list, &mine).await;
        import::write_kept();
        for i in mine {
            let waits = |s: &State| matches!(s, State::Next | State::Find | State::Doing(_));
            let left = waits(&self.songs.borrow()[i].state);
            if left {
                self.set(i, if done.is_err() { State::New } else { State::Stopped })
            }
        }
        done
    }
    async fn each(self: &Rc<Self>, app: &Rc<App>, list: usize, mine: &[usize]) -> Result<(), String> {
        let needs = mine.iter().any(|&i| !on_server(&self.songs.borrow()[i].t));
        if needs && !self.tools.borrow().ready() {
            self.message.set_text("Getting the download tools (once)...");
            self.get_tools(app, false).await?;
            if self.stop.get() {
                return Ok(());
            }
        }
        let dir = self.dir(app, list);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Could not make the folder: {}", e.kind()))?;
        self.message.set_text(&format!("Downloading to {}", dir.display()));
        let (mp3, m3u) = {
            let c = app.cfg.borrow();
            (c.download_mp3, c.download_m3u)
        };
        let plan = Arc::new(get::Plan { tools: self.tools.borrow().clone(), dir: dir.clone(), mp3 });
        let files: Rc<RefCell<HashMap<usize, PathBuf>>> = Default::default();
        let next = Rc::new(Cell::new(0));
        let workers = (0..AT_ONCE).map(|_| async {
            while let Some(&i) = mine.get(next.replace(next.get() + 1)).filter(|_| !self.stop.get()) {
                if let Some(f) = self.one(app, list, i, &plan).await {
                    files.borrow_mut().insert(i, f);
                }
            }
        });
        futures_util::future::join_all(workers).await;
        let name = self.lists.borrow()[list].clone();
        if let Some(name) = name.filter(|_| m3u && !self.stop.get()) {
            let (songs, files) = (self.songs.borrow(), files.borrow());
            let of = songs.iter().enumerate().filter(|(_, s)| s.list == list);
            let have: Vec<_> = of
                .filter_map(|(i, s)| {
                    let file = files.get(&i).cloned().or_else(|| there(&dir, &s.t));
                    Some((&s.t, file?))
                })
                .collect();
            if !have.is_empty() {
                let file = dir.join(format!("{}.m3u8", services::file_name(&name)));
                let _ = std::fs::write(file, playlist(&have));
            }
        }
        Ok(())
    }
    async fn one(
        self: &Rc<Self>,
        app: &Rc<App>,
        list: usize,
        i: usize,
        plan: &Arc<get::Plan>,
    ) -> Option<PathBuf> {
        let song = self.songs.borrow()[i].t.clone();
        // (a song that is there needs nobody to be asked)
        let kind = if plan.mp3 { "mp3" } else { "m4a" };
        let file = plan.dir.join(format!("{}.{kind}", get::name_of(&song)));
        if !on_server(&song) && file.is_file() {
            self.set(i, State::There);
            return Some(file);
        }
        let video = match song.service {
            YT => song.id.clone(),
            SP => {
                self.set(i, State::Find);
                let (me, a) = (self.clone(), app.clone());
                let found = app.on_youtube(&song, |work| async move { me.wait(&a, work).await }).await;
                match found {
                    Ok(Some(id)) => id,
                    Ok(None) => {
                        self.set(i, State::NotFound);
                        return None;
                    }
                    Err(_) if self.stop.get() => return None,
                    Err(e) => {
                        self.set(i, State::Failed(e.into()));
                        return None;
                    }
                }
            }
            _ => String::new(),
        };
        if self.stop.get() {
            return None;
        }
        self.set(i, State::Doing(Step::Load(0)));
        let first = self.songs.borrow().iter().position(|s| s.list == list).unwrap_or(0);
        let named = self.lists.borrow()[list].clone();
        let wish = get::Wish { song, video, place: i - first + 1, list: named.unwrap_or_default() };
        let (tell, mut told) = tokio::sync::mpsc::unbounded_channel();
        let me = Rc::downgrade(self);
        let hears = glib::MainContext::default().spawn_local(async move {
            while let Some(step) = told.recv().await {
                if let Some(me) = me.upgrade() {
                    me.set(i, State::Doing(step))
                }
            }
        });
        let (s, plan) = (app.services.clone(), plan.clone());
        let done = self
            .wait(app, async move {
                let say = move |step| {
                    let _ = tell.send(step);
                };
                get::song(&s, &plan, &wish, &say).await
            })
            .await;
        // (nothing said on the way may come after the end)
        let _ = hears.await;
        match done? {
            Ok(f) => {
                self.set(i, if f.new { State::Saved(f.note) } else { State::There });
                Some(f.file)
            }
            Err(e) => {
                self.set(i, State::Failed(e));
                None
            }
        }
    }
    async fn get_tools(self: &Rc<Self>, app: &Rc<App>, renew: bool) -> Result<(), String> {
        let (tell, mut told) = tokio::sync::mpsc::unbounded_channel::<String>();
        let me = Rc::downgrade(self);
        let hears = glib::MainContext::default().spawn_local(async move {
            while let Some(text) = told.recv().await {
                if let Some(me) = me.upgrade() {
                    me.about_tools.set_text(&text)
                }
            }
        });
        let done = self
            .wait(app, async move {
                let say = move |text| {
                    let _ = tell.send(text);
                };
                get::install(renew, &say).await
            })
            .await;
        let _ = hears.await;
        let out = match done {
            Some(Ok(tools)) => {
                self.tools.replace(tools);
                Ok(())
            }
            Some(Err(e)) => Err(e),
            None => Ok(()), // (stopped)
        };
        self.show_tools();
        out
    }
}

impl App {
    /// Where downloads go: the folder that was picked, else "Soranix Downloads" in the music folder.
    pub(super) fn download_folder(&self) -> PathBuf {
        let picked = self.cfg.borrow().download_folder.clone();
        picked.unwrap_or_else(library::download_dir)
    }
    /// The entry of a menu for these songs, when some of them can be saved.
    pub(super) fn download_item(self: &Rc<Self>, items: &mut Actions, songs: &[Track]) {
        let songs: Vec<Track> = songs.iter().filter(|t| can(t)).cloned().collect();
        if songs.is_empty() {
            return;
        }
        let label = match songs.len() {
            1 => "Download…".into(),
            n => format!("Download {n} songs…"),
        };
        let a = self.clone();
        items.push((label, Box::new(move || a.download_songs(songs.clone(), None))))
    }
    /// The list that the library shows: all of it, also what was not loaded yet.
    pub(super) fn download_view(self: &Rc<Self>) {
        let songs = |rows: Vec<Track>| -> Vec<Track> {
            rows.into_iter().filter(|t| t.kind == "track").collect()
        };
        // (several picked songs are what is meant; one is only the one that was clicked last)
        let picked = songs(self.lib.selected());
        if picked.len() > 1 {
            return self.download_songs(picked, None);
        }
        let name = self.lib.heading.text().trim().to_owned();
        let more = self.lib.next.borrow().is_some();
        match self.lib.shown_list().filter(|t| more && t.kind != "artist") {
            Some(t) => self.with_songs(&t, move |a, rows| a.download_songs(rows, Some(name))),
            None => self.download_songs(songs(self.lib.rows.borrow().clone()), Some(name)),
        }
    }
    /// Opens the window with these songs. `whole`: the name of the playlist or album they are.
    pub(super) fn download_songs(self: &Rc<Self>, tracks: Vec<Track>, whole: Option<String>) {
        let had = tracks.len();
        let from_sc = tracks.iter().any(|t| t.service == 5);
        let songs: Vec<Track> = tracks.into_iter().filter(can).collect();
        if songs.is_empty() {
            return self.status(match (had, from_sc) {
                (0, _) => "No songs to download",
                (_, true) => "SoundCloud songs can't be downloaded: SoundCloud's rules for apps don't allow it.",
                _ => "These songs can't be downloaded",
            });
        }
        if songs.len() < had && from_sc {
            self.flash("SOUNDCLOUD SONGS LEFT OUT: THEY CAN'T BE DOWNLOADED", 3000)
        }
        let whole = whole.filter(|n| !n.trim().is_empty());
        let old = OPEN.with(|o| o.borrow().clone());
        if let Some(w) = old {
            if w.works.get() {
                match w.add(songs, whole) {
                    Some(list) => w.start(self, list),
                    None => w.message.set_text("These songs are in the list already."),
                }
                w.d.show();
                return w.d.present();
            }
            w.d.close()
        }
        self.download_window(songs, whole)
    }
    /// The same window without songs: for a link.
    pub(super) fn download_link(self: &Rc<Self>) {
        let old = OPEN.with(|o| o.borrow().clone());
        match old {
            Some(w) => {
                w.d.show();
                w.d.present()
            }
            None => self.download_window(vec![], None),
        }
    }
    fn download_window(self: &Rc<Self>, songs: Vec<Track>, whole: Option<String>) {
        let w = lists::Rows::new(self, NAME, 700, 470);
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
        let model = gtk::ListStore::new(&[
            bool::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
            String::static_type(),
        ]);
        let tree = gtk::TreeView::with_model(&model);
        let tick = gtk::TreeViewColumn::new();
        let cell = gtk::CellRendererToggle::new();
        gtk::prelude::TreeViewColumnExt::pack_start(&tick, &cell, true);
        gtk::prelude::TreeViewColumnExt::add_attribute(&tick, &cell, "active", 0);
        tick.set_sizing(gtk::TreeViewColumnSizing::Fixed);
        tick.set_fixed_width(30);
        tree.append_column(&tick);
        for (i, (title, width)) in [("#", 44), ("Song", 360), ("", 240)].into_iter().enumerate() {
            let col = gtk::TreeViewColumn::new();
            let cell = gtk::CellRendererText::new();
            cell.set_ellipsize(gtk::pango::EllipsizeMode::End);
            gtk::prelude::TreeViewColumnExt::pack_start(&col, &cell, true);
            gtk::prelude::TreeViewColumnExt::add_attribute(&col, &cell, "text", i as i32 + 1);
            if i == 2 {
                gtk::prelude::TreeViewColumnExt::add_attribute(&col, &cell, "foreground", 4)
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

        let state: Rc<std::cell::OnceCell<std::rc::Weak<Window>>> = Default::default();
        let me = |s: &Rc<std::cell::OnceCell<std::rc::Weak<Window>>>| s.get().and_then(|w| w.upgrade());
        let link = gtk::Entry::new();
        link.set_placeholder_text(Some(
            "Paste a YouTube or YouTube Music link: a song, video, album or playlist",
        ));
        let (a, s, entry) = (self.clone(), state.clone(), link.clone());
        let read: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(me) = me(&s) {
                a.read_link(&me, &entry)
            }
        });
        let go = read.clone();
        link.connect_activate(move |_| go());
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        row.set_margin(6);
        row.pack_start(&link, true, true, 0);
        row.pack_start(&button("DOWNLOAD LINK", move || read()), false, false, 0);

        let (mp3, m3u) = {
            let c = self.cfg.borrow();
            (c.download_mp3, c.download_m3u)
        };
        let kinds = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        kinds.set_margin_start(6);
        kinds.set_margin_top(4);
        let m4a = gtk::RadioButton::with_label("M4A (best, as YouTube Music sends it)");
        let as_mp3 = gtk::RadioButton::with_label_from_widget(&m4a, "MP3 (plays everywhere)");
        as_mp3.set_active(mp3);
        let list = gtk::CheckButton::with_label("Make a .m3u8 playlist");
        list.set_active(m3u);
        list.set_widget_name("tick");
        let a = self.clone();
        as_mp3.connect_toggled(move |b| {
            a.cfg.borrow_mut().download_mp3 = b.is_active();
            a.save()
        });
        let a = self.clone();
        list.connect_toggled(move |b| {
            a.cfg.borrow_mut().download_m3u = b.is_active();
            a.save()
        });
        kinds.add(&m4a);
        kinds.add(&as_mp3);
        kinds.add(&list);

        let (a, s) = (self.clone(), state.clone());
        let go = w.button("DOWNLOAD", "Save the ticked songs", move || {
            let Some(me) = me(&s) else { return };
            if me.works.get() {
                me.message.set_text("Stopping...");
                return me.stop();
            }
            let lists: Vec<usize> = (0..me.lists.borrow().len())
                .filter(|l| me.songs.borrow().iter().any(|s| s.on && s.list == *l))
                .collect();
            for l in lists {
                me.start(&a, l)
            }
        });
        let (a, s) = (self.clone(), state.clone());
        let change = w.button("CHANGE FOLDER", "Save the songs somewhere else", move || {
            let Some(me) = me(&s) else { return };
            if let Some(dir) = a.pick_folder(&me.d) {
                a.cfg.borrow_mut().download_folder = Some(dir);
                a.save();
                me.show_folder(&a)
            }
        });
        let (a, s) = (self.clone(), state.clone());
        w.button("OPEN FOLDER", "Show the downloaded songs", move || {
            let Some(me) = me(&s) else { return };
            // (the folder of the list, once it is there)
            let dir = me.dir(&a, 0);
            let dir = if dir.is_dir() { dir } else { a.download_folder() };
            let _ = std::fs::create_dir_all(&dir);
            if !open_folder(&dir) {
                me.message.set_text("Cannot open the folder")
            }
        });
        let (a, s) = (self.clone(), state.clone());
        let renew = w.button(
            "UPDATE YT-DLP",
            "Get the newest yt-dlp: it needs that when YouTube changes something",
            move || {
                let Some(me) = me(&s).filter(|me| !me.works.replace(true)) else { return };
                me.stop.set(false);
                me.message.set_text("Updating yt-dlp...");
                me.sum();
                let a = a.clone();
                glib::MainContext::default().spawn_local(async move {
                    let mut end = me.get_tools(&a, true).await.err();
                    let exe = me.tools.borrow().yt_dlp.clone();
                    if let Some(exe) = exe.filter(|_| end.is_none() && !me.stop.get()) {
                        let v = me.wait(&a, get::version(exe)).await.flatten();
                        end = v.map(|v| format!("yt-dlp is up to date: {v}"))
                    }
                    me.works.set(false);
                    me.message.set_text(&end.unwrap_or("Stopped.".into()));
                    me.sum()
                });
            },
        );

        let me = Rc::new(Window {
            d: d.clone(),
            model,
            songs: Default::default(),
            lists: Default::default(),
            later: Default::default(),
            works: Default::default(),
            stop: Default::default(),
            jobs: Default::default(),
            tools: RefCell::new(Tools::look()),
            folder: label(""),
            about_tools: label(""),
            message: label(""),
            all: gtk::CheckButton::with_label("All"),
            quiet: Default::default(),
            go,
            held: RefCell::new(vec![
                change.upcast(),
                renew.upcast(),
                m4a.upcast(),
                as_mp3.upcast(),
                list.upcast(),
            ]),
        });
        let _ = state.set(Rc::downgrade(&me));
        me.held.borrow_mut().push(me.all.clone().upcast());
        let s = Rc::downgrade(&me);
        me.all.connect_toggled(move |b| {
            let Some(me) = s.upgrade().filter(|me| !me.quiet.get()) else { return };
            for s in me.songs.borrow_mut().iter_mut() {
                s.on = b.is_active()
            }
            for i in 0..me.songs.borrow().len() {
                me.draw_row(i)
            }
            me.sum()
        });
        me.all.set_widget_name("tick");
        me.all.set_margin_start(6);
        me.all.set_margin_top(6);
        let s = Rc::downgrade(&me);
        tree.connect_button_press_event(move |tree, e| {
            let row = lists::row_under(tree, e.position()).filter(|_| e.button() == 1);
            let me = s.upgrade().filter(|me| !me.works.get());
            if let (Some(i), Some(me)) = (row, me) {
                if let Some(s) = me.songs.borrow_mut().get_mut(i) {
                    s.on = !s.on
                }
                me.draw_row(i);
                me.sum()
            }
            glib::Propagation::Proceed
        });
        me.folder.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        area.pack_start(&row, false, false, 0);
        area.pack_start(&me.folder, false, false, 0);
        area.pack_start(&kinds, false, false, 0);
        area.pack_start(&me.about_tools, false, false, 0);
        area.pack_start(&me.all, false, false, 0);
        area.pack_start(&view, true, true, 4);
        area.pack_start(&me.message, false, false, 0);
        let note = label(
            "For your own personal use. You're responsible for following YouTube's terms and the \
             copyright law where you live.",
        );
        area.pack_start(&note, false, false, 0);
        area.pack_start(&w.buttons, false, false, 0);
        // Closing the window doesn't stop a download: it goes on, and says when it is finished.
        let (a, s) = (self.clone(), Rc::downgrade(&me));
        d.connect_delete_event(move |d, _| {
            if s.upgrade().is_some_and(|me| me.works.get()) {
                d.hide();
                a.flash("DOWNLOADING IN THE BACKGROUND...", 2000);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        d.connect_destroy(|d| {
            OPEN.with(|o| {
                let mine = o.borrow().as_ref().is_some_and(|w| w.d == *d);
                if mine {
                    o.take();
                }
            })
        });
        OPEN.with(|o| o.replace(Some(me.clone())));
        me.show_folder(self);
        me.show_tools();
        let some = !songs.is_empty();
        if some {
            let of = whole.as_ref().map_or(String::new(), |n| format!(" from {n}"));
            me.message.set_text(&format!("{}{of}: untick what you don't want.", songs_word(songs.len())));
            me.add(songs, whole);
        }
        d.show_all();
        me.sum();
        if some {
            me.go.grab_focus()
        } else {
            me.message.set_text("Paste a link above and press Enter: it downloads right away.");
            link.grab_focus()
        }
    }
    fn pick_folder(&self, parent: &gtk::Dialog) -> Option<PathBuf> {
        let d = gtk::FileChooserDialog::new(
            Some("Download to folder"),
            Some(parent),
            gtk::FileChooserAction::SelectFolder,
        );
        d.add_buttons(&[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Choose", gtk::ResponseType::Accept),
        ]);
        extras::dress_files(&d);
        let now = self.download_folder();
        if std::fs::create_dir_all(&now).is_ok() {
            d.set_current_folder(&now);
        }
        let dir = (d.run() == gtk::ResponseType::Accept).then(|| d.filename()).flatten();
        d.close();
        dir
    }
    /// The songs behind a link join the list and download right away.
    fn read_link(self: &Rc<Self>, w: &Rc<Window>, entry: &gtk::Entry) {
        let text = entry.text().trim().to_owned();
        if text.is_empty() || !entry.is_sensitive() {
            return;
        }
        let link = match links::parse(&text).filter(|l| l.svc == YT) {
            None => return w.message.set_text("That isn't a YouTube or YouTube Music link."),
            Some(l) if l.what == links::What::Artist => {
                return w.message.set_text(
                    "Paste a link to a song, video, album or playlist (not an artist or channel).",
                )
            }
            Some(l) => l,
        };
        entry.set_sensitive(false);
        w.message.set_text("Reading the link...");
        let (a, me, entry) = (self.clone(), w.clone(), entry.clone());
        self.services.task(links::youtube_songs(link), move |res| {
            entry.set_sensitive(true);
            let (name, songs) = match res {
                Ok(r) => r,
                Err(e) => return me.message.set_text(&e),
            };
            let songs: Vec<Track> = songs.into_iter().filter(can).collect();
            if songs.is_empty() {
                return me.message.set_text(
                    "No songs there: it is private, empty, removed or not available here.",
                );
            }
            entry.set_text("");
            match me.add(songs, name) {
                Some(list) => me.start(&a, list),
                None => me.message.set_text("That is already in the list."),
            }
        })
    }
}
pub(super) fn open_folder(dir: &Path) -> bool {
    #[cfg(windows)]
    return std::process::Command::new("explorer.exe").arg(dir).spawn().is_ok();
    #[cfg(not(windows))]
    url::Url::from_directory_path(dir).is_ok_and(|u| catalog::open(u.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(service: usize, id: &str) -> Track {
        Track { service, id: id.into(), title: id.into(), ..Track::empty() }
    }
    #[test]
    fn which_songs_can_be_saved() {
        assert!(can(&song(YT, "dQw4w9WgXcQ")) && can(&song(SP, "4uLU6hMCjMI75M1A2tKUQC")));
        assert!(can(&song(1, "a")) && can(&song(2, "a")) && can(&song(JF, "a")));
        // SoundCloud's rules, radio, Pandora, and what is a file already.
        assert!([0, 3, 4, 5, 6].iter().all(|&s| !can(&song(s, "a")) && !service_can(s)));
        assert!(!can(&song(YT, "--exec x")));
        assert!(!can(&Track { kind: "album".into(), ..song(YT, "dQw4w9WgXcQ") }))
    }
    #[test]
    fn the_playlist_file_keeps_the_order_of_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, gone) = (song(YT, "a"), song(YT, "b"), song(YT, "c"));
        std::fs::write(dir.path().join("b.flac"), "").unwrap();
        assert_eq!(there(dir.path(), &gone), None);
        let b_file = there(dir.path(), &b).unwrap();
        let text = playlist(&[(&b, b_file.clone()), (&a, dir.path().join("a.m4a")), (&b, b_file)]);
        assert_eq!(text, "#EXTM3U\n#EXTINF:0,b\nb.flac\n#EXTINF:0,a\na.m4a\n")
    }
}
