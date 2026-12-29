//! The windows for lists of songs: "Queue" (what plays next) and "My lists" (the lists the user
//! made, with songs of every service).
use super::*;
use gtk::glib::Propagation;

thread_local! {
    static OPEN: RefCell<Vec<(&'static str, glib::WeakRef<gtk::Dialog>)>> = Default::default();
}
/// The one window of its kind that is open, if there is one.
pub(super) fn shown(name: &str) -> Option<gtk::Dialog> {
    OPEN.with(|o| {
        let o = o.borrow();
        let found = o.iter().find(|(n, _)| *n == name)?;
        found.1.upgrade().filter(|d| d.is_visible())
    })
}
pub(super) struct Rows {
    pub buttons: gtk::Box,
    pub d: gtk::Dialog,
}
impl Rows {
    pub fn new(app: &App, name: &'static str, w: i32, h: i32) -> Self {
        let d = gtk::Dialog::with_buttons(
            Some(name),
            Some(&app.windows[0]),
            gtk::DialogFlags::empty(),
            &[],
        );
        bars::wear(&d);
        d.set_default_size(w + 16, h + 32);
        let weak = d.downgrade();
        OPEN.with(|o| {
            let mut o = o.borrow_mut();
            o.retain(|(n, _)| *n != name);
            o.push((name, weak))
        });
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        buttons.set_margin(6);
        Self { buttons, d }
    }
    pub fn button(&self, label: &str, tip: &str, f: impl Fn() + 'static) -> gtk::Button {
        let b = button(label, f);
        b.set_tooltip_text(Some(tip));
        self.buttons.pack_start(&b, false, false, 0);
        b
    }
}
/// Calls `f` a few times a second while the window is there.
fn while_open(d: &gtk::Dialog, f: impl Fn() + 'static) {
    let f = Rc::new(f);
    let timer = Rc::new(RefCell::new(None::<glib::SourceId>));
    let stop = {
        let timer = timer.clone();
        move || {
            if let Some(id) = timer.take() {
                id.remove();
            }
        }
    };
    f();
    let sync = {
        let stop = stop.clone();
        move |d: &gtk::Dialog| {
            let minimized = d.window().is_some_and(|w| w.state().contains(gtk::gdk::WindowState::ICONIFIED));
            if !d.is_mapped() || minimized {
                stop();
            } else if timer.borrow().is_none() {
                let tick = f.clone();
                timer.replace(Some(glib::timeout_add_local(Duration::from_millis(300), move || {
                    tick();
                    glib::ControlFlow::Continue
                })));
                f();
            }
        }
    };
    sync(d);
    let mapped = sync.clone();
    d.connect_map(move |d| mapped(d));
    let unmap = stop.clone();
    d.connect_unmap(move |_| unmap());
    d.connect_destroy(move |_| stop());
    d.connect_window_state_event(move |d, e| {
        if e.changed_mask().contains(gtk::gdk::WindowState::ICONIFIED) {
            sync(d);
        }
        glib::Propagation::Proceed
    });
}
/// The row under the pointer.
pub(super) fn row_under(tree: &gtk::TreeView, (x, y): (f64, f64)) -> Option<usize> {
    let path = tree.path_at_pos(x as i32, y as i32)?.0?;
    path.indices()
        .first()
        .copied()
        .and_then(|i| usize::try_from(i).ok())
}

pub(super) struct Upcoming {
    pub table: Table,
    panel: gtk::Box,
    heading: gtk::Label,
    shown: RefCell<UpcomingRows>,
}

#[derive(Default)]
struct UpcomingRows {
    version: Option<u64>,
    rows: Vec<usize>,
    total: u64,
}

#[derive(Clone, Copy)]
enum UpcomingMove {
    Earlier,
    Later,
    First,
    Last,
}

impl UpcomingRows {
    fn matches(&self, q: &Queue) -> bool {
        self.version == Some(q.version) && self.rows == q.upcoming()
    }

    fn read(&mut self, q: &Queue) {
        self.version = Some(q.version);
        self.rows.clear();
        self.rows.extend_from_slice(q.upcoming());
        self.total = self.rows.iter().map(|&i| q.tracks[i].dur).fold(0, u64::saturating_add);
    }

    fn row(&self, q: &Queue, at: usize) -> Option<usize> {
        self.current_rows(q).get(at).copied()
    }

    fn current_rows(&self, q: &Queue) -> &[usize] {
        if self.matches(q) {
            &self.rows
        } else {
            &[]
        }
    }

    fn move_song(&self, q: &mut Queue, at: usize, how: UpcomingMove) -> Option<usize> {
        let len = self.current_rows(q).len();
        if at >= len {
            return None;
        }
        let to = match how {
            UpcomingMove::Earlier => at.checked_sub(1)?,
            UpcomingMove::Later => at + 1,
            UpcomingMove::First => 0,
            UpcomingMove::Last => len - 1,
        };
        if to >= len || at == to {
            return None;
        }
        q.move_next(at, to);
        Some(to)
    }
}

impl Upcoming {
    fn new(app: &Rc<App>) -> Self {
        let table = Table::new(false);
        table.scroll.set_widget_name("list-scroll");
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let heading = gtk::Label::new(None);
        heading.set_ellipsize(gtk::pango::EllipsizeMode::End);
        panel.pack_start(&heading, false, false, 3);
        panel.pack_start(&table.scroll, true, true, 0);
        let view = app.views[2].clone();
        table.tree.selection().connect_changed(move |_| view.queue_draw());
        let a = Rc::downgrade(app);
        panel.connect_map(move |_| {
            if let Some(a) = a.upgrade() {
                a.refresh_up_next(&a.p.borrow().queue)
            }
        });
        let a = Rc::downgrade(app);
        table.tree.connect_row_activated(move |_, path, _| {
            if let (Some(a), [i, ..]) = (a.upgrade(), path.indices().as_slice()) {
                let row = a.up_next_row(*i as usize);
                if let Some(row) = row {
                    a.play_row(row, true)
                }
            }
        });
        let a = Rc::downgrade(app);
        table.tree.connect_button_press_event(move |tree, e| {
            if e.button() != 3 {
                return Propagation::Proceed;
            }
            let Some((a, i)) = a.upgrade().zip(row_under(tree, e.position())) else {
                return Propagation::Proceed;
            };
            let selection = tree.selection();
            let path = gtk::TreePath::from_indicesv(&[i as i32]);
            if !selection.path_is_selected(&path) {
                selection.unselect_all();
                selection.select_path(&path);
            }
            let rows = a.playlist_picks(&a.p.borrow().queue);
            a.song_menu(rows, true);
            Propagation::Stop
        });
        Self { table, panel, heading, shown: Default::default() }
    }

    pub(super) fn caption(&self, language: usize) {
        let title = if self.shown.borrow().rows.is_empty() { "Up Next is empty" } else { "Up Next" };
        self.heading.set_text(&popup::tr(language, title));
    }
}

impl App {
    pub(super) fn up_next_on(&self) -> bool {
        self.cfg.borrow().playlist_up_next
    }

    pub(super) fn set_playlist_view(self: &Rc<Self>, up_next: bool) {
        self.cfg.borrow_mut().playlist_up_next = up_next;
        self.show_playlist_view();
        self.playlist_table().tree.grab_focus();
        self.save();
    }

    pub(super) fn show_playlist_view(self: &Rc<Self>) {
        if self.up_next_on() {
            let up = self.up_next.get_or_init(|| {
                let up = Upcoming::new(self);
                self.playlist_view.add(&up.panel);
                up.panel.show_all();
                up
            });
            up.table.wear_like(&self.playlist);
            self.playlist_view.set_visible_child(&up.panel);
        } else {
            self.playlist_view.set_visible_child(&self.playlist.scroll);
        }
        self.views[2].queue_draw();
    }

    pub(super) fn show_current_song(self: &Rc<Self>) {
        let row = self.p.borrow().queue.index();
        let Some(row) = row else { return };
        if self.up_next_on() {
            self.set_playlist_view(false);
        }
        self.playlist.select(row);
    }

    pub(super) fn playlist_table(&self) -> &Table {
        self.up_next.get().filter(|_| self.up_next_on()).map_or(&self.playlist, |up| &up.table)
    }

    fn up_next_row(&self, at: usize) -> Option<usize> {
        let p = self.p.borrow();
        self.up_next.get()?.shown.borrow().row(&p.queue, at)
    }

    pub(super) fn playlist_picks(&self, q: &Queue) -> Vec<usize> {
        let picked = self.playlist_table().selected();
        if let Some(up) = self.up_next.get().filter(|_| self.up_next_on()) {
            let shown = up.shown.borrow();
            if picked.is_empty() {
                return vec![];
            }
            let rows = shown.current_rows(q);
            return picked.into_iter().filter_map(|i| rows.get(i).copied()).collect();
        }
        picked
    }

    pub(super) fn up_next_duration(&self) -> Option<u64> {
        self.up_next.get().filter(|_| self.up_next_on()).map(|up| up.shown.borrow().total)
    }

    pub(super) fn refresh_up_next(&self, q: &Queue) {
        let Some(up) = self.up_next.get().filter(|up| up.panel.is_mapped()) else {
            return;
        };
        let mut shown = up.shown.borrow_mut();
        if shown.matches(q) {
            return;
        }
        shown.read(q);
        up.table.tree.selection().unselect_all();
        up.table.fill_indices(&q.tracks, &shown.rows);
        drop(shown);
        up.caption(self.language());
    }
}

#[test]
fn playlist_up_next_addresses_occurrences_in_the_play_order() {
    let mut q = Queue::default();
    let earlier = Track { title: "Earlier".into(), dur: 10, ..Track::empty() };
    let cover = Track { service: YT, title: "Same recording".into(), dur: 20, ..Track::empty() };
    let later = Track { title: "Later".into(), dur: 30, ..Track::empty() };
    q.replace(vec![earlier, later, cover.clone()]);
    q.toggle_shuffle();
    q.play_next(vec![cover]);
    let mut shown = UpcomingRows::default();
    shown.read(&q);
    assert_eq!(shown.rows, q.upcoming());
    let first = shown.row(&q, 0).unwrap();
    assert_eq!(q.queued(), 1);
    let other = shown.rows.iter().copied().find(|&i| i != first && q.tracks[i].service == YT).unwrap();
    assert_eq!(q.tracks[first].title, q.tracks[other].title);
    let after = shown.rows[1..].to_vec();
    assert_eq!(shown.total, 70);
    q.jump(first);
    assert_eq!(q.upcoming(), after);
    assert_eq!(shown.row(&q, 0), None);
    shown.read(&q);
    assert_eq!(shown.total, 50);
    q.move_next(0, 1);
    assert_eq!(shown.row(&q, 0), None);
    shown.read(&q);
    assert_eq!(shown.rows, q.upcoming());
}

#[test]
fn queue_window_rejects_rows_from_before_a_track_advanced() {
    let song = |title: &str| Track { title: title.into(), ..Track::empty() };
    let mut q = Queue::default();
    q.replace(vec![song("First"), song("Second"), song("Third")]);
    let mut shown = UpcomingRows::default();
    shown.read(&q);
    assert_eq!(shown.current_rows(&q), &[1, 2]);
    let version = q.version;
    assert!(q.advance(false, true));
    assert_eq!(q.version, version, "cursor changes do not change the stored playlist");
    assert!(shown.current_rows(&q).is_empty());
    assert_eq!(shown.move_song(&mut q, 0, UpcomingMove::Last), None);
    assert_eq!(q.version, version);
    shown.read(&q);
    assert_eq!(shown.current_rows(&q), &[2]);
    q.replace(vec![song("New first"), song("New second"), song("New third")]);
    q.select(1);
    assert_eq!(q.upcoming(), &[2]);
    assert!(shown.current_rows(&q).is_empty());
}

#[test]
fn queue_window_moves_a_song_to_either_end() {
    let song = |title: &str| Track { title: title.into(), ..Track::empty() };
    let titles = |q: &Queue| {
        q.upcoming().iter().map(|&i| q.tracks[i].title.clone()).collect::<Vec<_>>()
    };
    for shuffle in [false, true] {
        let mut q = Queue::default();
        q.replace(vec![song("Playing"), song("Second"), song("Third"), song("Fourth")]);
        if shuffle {
            q.toggle_shuffle();
        }
        let mut shown = UpcomingRows::default();
        shown.read(&q);
        let order = titles(&q);
        assert_eq!(shown.move_song(&mut q, 1, UpcomingMove::First), Some(0));
        assert_eq!(titles(&q), [order[1].as_str(), order[0].as_str(), order[2].as_str()]);
        shown.read(&q);
        assert_eq!(shown.move_song(&mut q, 0, UpcomingMove::Last), Some(2));
        assert_eq!(titles(&q), [order[0].as_str(), order[2].as_str(), order[1].as_str()]);
        shown.read(&q);
        let version = q.version;
        assert_eq!(shown.move_song(&mut q, 2, UpcomingMove::Last), None);
        assert_eq!(shown.move_song(&mut q, 0, UpcomingMove::First), None);
        assert_eq!(shown.move_song(&mut q, 3, UpcomingMove::First), None);
        assert_eq!(q.version, version);
        assert_eq!(q.current().unwrap().title, "Playing");
        assert!(q.advance(false, true));
        assert_eq!(q.current().unwrap().title, order[0]);
    }
}

#[test]
fn playlist_up_next_is_opt_in_and_restored_from_settings() {
    let load = |data| serde_json::from_value::<Settings>(data).unwrap();
    assert!(!load(json!({})).playlist_up_next);
    let cfg = load(json!({ "playlist_up_next": true }));
    assert!(load(serde_json::to_value(cfg).unwrap()).playlist_up_next);
}

impl App {
    /// What plays next: first the songs that were added to the queue, then the rest of the list.
    pub(super) fn queue_window(self: &Rc<Self>) {
        const NAME: &str = "SORANIX QUEUE";
        if let Some(d) = shown(NAME) {
            return d.present();
        }
        let w = Rows::new(self, NAME, 540, 360);
        let t = Rc::new(Table::new(false));
        // The rows of the list that are shown.
        let rows: Rc<RefCell<UpcomingRows>> = Default::default();
        let head = gtk::Label::new(None);
        head.set_xalign(0.);
        head.set_margin(6);
        w.d.content_area().pack_start(&head, false, false, 0);
        let clear = {
            let a = self.clone();
            w.button(
                "CLEAR",
                "Take out the songs you added to the queue",
                move || {
                    let n = a.p.borrow_mut().queue.clear_queued();
                    a.refresh_queue();
                    a.flash(&format!("{n} TAKEN OUT OF THE QUEUE"), 1800)
                },
            )
        };
        let refresh = {
            let (a, table, list) = (Rc::downgrade(self), t.clone(), rows.clone());
            let counted = Cell::new(None);
            Rc::new(move || {
                let Some(a) = a.upgrade() else {
                    return;
                };
                let p = a.p.borrow();
                let next = p.queue.upcoming();
                let own = p.queue.queued();
                let changed = !list.borrow().matches(&p.queue);
                if counted.replace(Some(own)) == Some(own) && !changed {
                    return;
                }
                if changed {
                    list.borrow_mut().read(&p.queue);
                    table.tree.selection().unselect_all();
                    table.fill_indices(&p.queue.tracks, next);
                }
                clear.set_sensitive(own > 0);
                let rest = next.len() - own;
                head.set_text(&match (own, rest) {
                    (0, 0) => "Nothing comes next. Right-click a song, then Add to queue.".into(),
                    (0, n) => format!("{n} to come from the list that plays"),
                    (q, 0) => format!("{q} added to the queue"),
                    (q, n) => format!("{q} added to the queue, then {n} from the list that plays"),
                });
            })
        };
        let picked = {
            let (a, table, rows) = (self.clone(), t.clone(), rows.clone());
            Rc::new(move || -> Vec<usize> {
                let rows = rows.borrow();
                let p = a.p.borrow();
                let rows = rows.current_rows(&p.queue);
                let all = table.selected().into_iter();
                all.filter_map(|i| rows.get(i).copied()).collect()
            })
        };
        let remove = {
            let (a, table, picked) = (self.clone(), t.clone(), picked.clone());
            Rc::new(move || {
                a.remove_rows(&picked());
                table.tree.selection().unselect_all()
            })
        };
        let go = remove.clone();
        w.button("REMOVE", "Take out the picked songs   (Del)", move || go());
        let reorder = {
            let (a, table, rows, refresh) = (self.clone(), t.clone(), rows.clone(), refresh.clone());
            Rc::new(move |how| {
                let [at] = table.selected()[..] else {
                    a.flash("PICK ONE SONG", 1500);
                    return;
                };
                let moved = rows.borrow().move_song(&mut a.p.borrow_mut().queue, at, how);
                if let Some(to) = moved {
                    a.refresh_queue();
                    refresh();
                    table.select(to)
                }
            })
        };
        for (label, tip, how) in [
            ("UP", "Move up one place (Alt+Up). Move to the top with Alt+Home.", UpcomingMove::Earlier),
            ("DOWN", "Move down one place (Alt+Down). Move to the bottom with Alt+End.", UpcomingMove::Later),
        ] {
            let go = reorder.clone();
            w.button(label, &popup::tr(self.language(), tip), move || go(how));
        }
        while_open(&w.d, move || refresh());
        let (a, list) = (self.clone(), rows.clone());
        t.tree.connect_row_activated(move |_, path, _| {
            let row = path
                .indices()
                .first()
                .copied()
                .and_then(|i| usize::try_from(i).ok())
                .and_then(|i| list.borrow().row(&a.p.borrow().queue, i));
            if let Some(row) = row {
                a.play_row(row, true)
            }
        });
        let (a, list) = (self.clone(), rows);
        t.tree.connect_button_press_event(move |tree, e| {
            let row = row_under(tree, e.position())
                .and_then(|i| list.borrow().row(&a.p.borrow().queue, i));
            match row {
                Some(row) if e.button() == 3 => {
                    a.song_menu(vec![row], true);
                    Propagation::Stop
                }
                _ => Propagation::Proceed,
            }
        });
        t.tree.connect_key_press_event(move |_, e| {
            use gtk::gdk::keys::constants as key;
            let alt = gtk::gdk::ModifierType::MOD1_MASK;
            let alt_only = e.state() & gtk::accelerator_get_default_mod_mask() == alt;
            match e.keyval() {
                k if k == key::Delete => remove(),
                k if k == key::Up && e.state().contains(alt) => reorder(UpcomingMove::Earlier),
                k if k == key::Down && e.state().contains(alt) => reorder(UpcomingMove::Later),
                key::Home | key::KP_Home if alt_only => reorder(UpcomingMove::First),
                key::End | key::KP_End if alt_only => reorder(UpcomingMove::Last),
                _ => return Propagation::Proceed,
            }
            Propagation::Stop
        });
        w.d.content_area().pack_start(&t.scroll, true, true, 0);
        w.d.content_area().pack_start(&w.buttons, false, false, 0);
        w.d.show_all();
    }

    /// The lists the user made: songs of every service together, kept on this computer.
    pub(super) fn my_lists(self: &Rc<Self>) {
        const NAME: &str = "SORANIX MY LISTS";
        if let Some(d) = shown(NAME) {
            return d.present();
        }
        let w = Rows::new(self, NAME, 660, 380);
        let (lists, songs) = (Rc::new(Table::new(false)), Rc::new(Table::new(false)));
        lists.tree.selection().set_mode(gtk::SelectionMode::Browse);
        for (t, width) in [(&lists, 130), (&songs, 200)] {
            if let Some(names) = t.tree.column(1) {
                names.set_fixed_width(width)
            }
        }
        let head = gtk::Label::new(None);
        head.set_xalign(0.);
        head.set_margin(6);
        // The list that is picked, by its name.
        let now: Rc<RefCell<Option<String>>> = Default::default();
        {
            let c = self.cfg.borrow();
            let open = self.lib.open_mix();
            let mut all = c.mixed_playlists.iter().map(|m| &m.name);
            let first = c.mixed_playlists.first().map(|m| &m.name);
            now.replace(all.find(|n| Some(*n) == open.as_ref()).or(first).cloned());
        }
        let need: Rc<RefCell<Vec<gtk::Button>>> = Default::default();
        // Written again whenever a list changes, from here or from the library.
        let (a, l, s, name) = (
            Rc::downgrade(self),
            lists.clone(),
            songs.clone(),
            now.clone(),
        );
        let (title, buttons) = (head.clone(), need.clone());
        let filling = Rc::new(Cell::new(false));
        let quiet = filling.clone();
        let draw = Rc::new(move || {
            let Some(a) = a.upgrade() else {
                return;
            };
            let c = a.cfg.borrow();
            let all = &c.mixed_playlists;
            let mut name = name.borrow_mut();
            let mut at = all.iter().position(|m| Some(&m.name) == name.as_ref());
            if at.is_none() {
                at = (!all.is_empty()).then_some(0);
                *name = all.first().map(|m| m.name.clone())
            }
            let rows: Vec<Track> = all
                .iter()
                .map(|m| {
                    let one = m.tracks.first().map(|t| t.service);
                    let mixed = m.tracks.iter().any(|t| Some(t.service) != one);
                    Track {
                        title: m.name.clone(),
                        dur: m.tracks.iter().map(|t| t.dur).fold(0, u64::saturating_add),
                        service: one.filter(|_| !mixed).unwrap_or(SP),
                        ..Track::empty()
                    }
                })
                .collect();
            quiet.set(true);
            l.fill(&rows);
            if let Some(i) = at.filter(|i| l.selected() != [*i]) {
                l.select(i)
            }
            quiet.set(false);
            let list = at.map(|i| &all[i]);
            let rows: Vec<Track> = list
                .iter()
                .flat_map(|m| m.tracks.iter().filter_map(SavedTrack::to_track))
                .collect();
            title.set_text(&match (list, rows.len()) {
                (None, _) => "No lists yet. Press NEW, or SAVE PLAYLIST.".into(),
                (Some(m), 0) => format!(
                    "{}  ·  Empty. Right-click any song, then Add to mixed playlist.",
                    m.name
                ),
                (Some(m), 1) => format!("{}  ·  1 song", m.name),
                (Some(m), n) => format!("{}  ·  {n} songs", m.name),
            });
            s.fill(&rows);
            for b in &*buttons.borrow() {
                b.set_sensitive(list.is_some())
            }
        });
        let (name, again) = (now.clone(), draw.clone());
        lists.tree.selection().connect_changed({
            let (a, l) = (self.clone(), lists.clone());
            move |_| {
                if filling.get() {
                    return;
                }
                let Some(i) = l.selected().first().copied() else {
                    return;
                };
                let picked = a
                    .cfg
                    .borrow()
                    .mixed_playlists
                    .get(i)
                    .map(|m| m.name.clone());
                if picked.is_some() && picked != *name.borrow() {
                    name.replace(picked);
                    again()
                }
            }
        });
        // PLAY and ADD: the playlist window takes the songs, as with a list from a file.
        let play = {
            let (a, name) = (self.clone(), now.clone());
            Rc::new(move |from: Option<usize>| {
                let songs = name.borrow().as_ref().map(|n| a.mix_songs(n));
                let songs = songs.unwrap_or_default();
                match from {
                    _ if songs.is_empty() => a.flash("THIS LIST IS EMPTY", 1500),
                    Some(i) => a.replace(songs, Some(i)),
                    None => a.add_to_list(songs),
                }
            })
        };
        let go = play.clone();
        need.borrow_mut()
            .push(w.button("PLAY", "Play this list as the playlist", move || {
                go(Some(0))
            }));
        let go = play.clone();
        need.borrow_mut()
            .push(w.button("ADD", "Add its songs to the playlist", move || go(None)));
        let (a, name, again) = (self.clone(), now.clone(), draw.clone());
        w.button("NEW", "A new, empty list", move || {
            if let Some(new) = a.ask_mix(&[]) {
                name.replace(Some(new));
                again()
            }
        });
        let (a, name, again) = (self.clone(), now.clone(), draw.clone());
        w.button("SAVE PLAYLIST", "Keep the playlist as a list", move || {
            let songs = a.p.borrow().queue.tracks.clone();
            if songs.is_empty() {
                return a.flash("THE PLAYLIST IS EMPTY", 1500);
            }
            if let Some(new) = a.ask_mix(&songs) {
                name.replace(Some(new));
                again()
            }
        });
        let a = self.clone();
        w.button(
            "IMPORT",
            "A playlist file from another program (CSV)",
            move || a.import_list(None),
        );
        let (a, name) = (self.clone(), now.clone());
        let b = w.button("DOWNLOAD", "Save the songs of the list as files", move || {
            let list = name.borrow().clone();
            if let Some(n) = list {
                a.download_songs(a.mix_songs(&n), Some(n))
            }
        });
        need.borrow_mut().push(b);
        let (a, name, again) = (self.clone(), now.clone(), draw.clone());
        let b = w.button("RENAME", "Give the list another name", move || {
            let old = name.borrow().clone();
            if let Some(new) = old.and_then(|n| a.rename_mix(&n)) {
                name.replace(Some(new));
                again()
            }
        });
        need.borrow_mut().push(b);
        let (a, name, again) = (self.clone(), now.clone(), draw.clone());
        let b = w.button("DELETE", "Delete the list", move || {
            let old = name.borrow().clone();
            if let Some(n) = old {
                a.delete_mix(&n);
                again()
            }
        });
        need.borrow_mut().push(b);
        let a = self.clone();
        lists.tree.connect_button_press_event(move |tree, e| {
            let row = row_under(tree, e.position()).filter(|_| e.button() == 3);
            let list = &a.cfg.borrow().mixed_playlists;
            let Some(name) = row.and_then(|i| list.get(i)).map(|m| m.name.clone()) else {
                return Propagation::Proceed;
            };
            let a = a.clone();
            glib::idle_add_local_once(move || a.mix_menu(&name));
            Propagation::Proceed // (it gets picked as well)
        });
        let go = play.clone();
        lists.tree.connect_row_activated(move |_, _, _| go(Some(0)));
        let go = play.clone();
        songs.tree.connect_row_activated(move |_, path, _| {
            if let Some(i) = path
                .indices()
                .first()
                .copied()
                .and_then(|i| usize::try_from(i).ok())
            {
                go(Some(i))
            }
        });
        // Changes to the songs of the list, from the menu and the keyboard.
        let change = {
            let (a, name, again, s) = (self.clone(), now.clone(), draw.clone(), songs.clone());
            Rc::new(move |row: usize, by: Option<isize>| {
                let Some(n) = name.borrow().clone() else {
                    return;
                };
                let to = a.change_song(&n, row, by);
                again();
                if let Some(to) = to {
                    s.select(to)
                }
            })
        };
        let (a, go, edit) = (self.clone(), play, change.clone());
        songs.tree.connect_button_press_event(move |tree, e| {
            let Some(row) = row_under(tree, e.position()).filter(|_| e.button() == 3) else {
                return Propagation::Proceed;
            };
            let selection = tree.selection();
            selection.unselect_all();
            selection.select_path(&gtk::TreePath::from_indicesv(&[row as i32]));
            let mut items: Actions = vec![];
            let go = go.clone();
            items.push(("Play from here".into(), Box::new(move || go(Some(row)))));
            for (label, by) in [
                ("Move up", Some(-1)),
                ("Move down", Some(1)),
                ("Remove from this list", None),
            ] {
                let edit = edit.clone();
                items.push((label.into(), Box::new(move || edit(row, by))))
            }
            let m = built(items);
            a.translate_menu(&m);
            popup::show(m);
            Propagation::Stop
        });
        let s = songs.clone();
        songs.tree.connect_key_press_event(move |_, e| {
            use gtk::gdk::keys::constants as key;
            let alt = e.state().contains(gtk::gdk::ModifierType::MOD1_MASK);
            let [row] = s.selected()[..] else {
                return Propagation::Proceed;
            };
            match e.keyval() {
                k if k == key::Delete => change(row, None),
                k if k == key::Up && alt => change(row, Some(-1)),
                k if k == key::Down && alt => change(row, Some(1)),
                _ => return Propagation::Proceed,
            }
            Propagation::Stop
        });
        let both = gtk::Paned::new(gtk::Orientation::Horizontal);
        both.pack1(&lists.scroll, false, false);
        both.pack2(&songs.scroll, true, false);
        both.set_position(230);
        let area = w.d.content_area();
        area.pack_start(&head, false, false, 0);
        area.pack_start(&both, true, true, 0);
        area.pack_start(&w.buttons, false, false, 0);
        // (lists can also change in the library)
        let (a, seen) = (Rc::downgrade(self), RefCell::new(None));
        while_open(&w.d, move || {
            let Some(a) = a.upgrade() else {
                return;
            };
            let c = a.cfg.borrow();
            let is: Vec<(String, usize)> = c
                .mixed_playlists
                .iter()
                .map(|m| (m.name.clone(), m.tracks.len()))
                .collect();
            drop(c);
            let is = Some(is);
            if *seen.borrow() != is {
                seen.replace(is);
                draw()
            }
        });
        w.d.show_all();
    }
}
