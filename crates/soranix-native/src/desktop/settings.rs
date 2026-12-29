//! The Settings window: groups on the left, the settings of one on the right, and a box that finds
//! a setting by its name or description. The window shows settings from the same menus that
//! provide the actions.
use super::{about::Asked, popup::*, *};
use gtk::gdk::keys::constants as key;
use gtk::glib::Propagation;
use gtk::Orientation::{Horizontal, Vertical};
use gtk::{Menu, MenuItem};
use std::collections::HashSet;

const NAME: &str = "SORANIX SETTINGS";
const GROUPS: [&str; 6] = [
    "General",
    "Music services",
    "Sound and playback",
    "Look and windows",
    "Lyrics and visualizers",
    "Advanced and reset",
];
/// A longer list of choices is shown side by side.
const MANY: usize = 14;
/// Where the row of the sound outputs is.
const OUTPUTS: &str = "2/Sound output";

/// "Sound output: Speakers (some more words)": its name, what it is set to, and the note.
fn parts(label: &str, opens: bool) -> [String; 3] {
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    let (mut head, mut note) = (label.as_str(), "");
    if label.ends_with(')') {
        let mut deep = 0;
        let from = label.char_indices().rev().find(|(_, c)| {
            deep += i32::from(*c == ')') - i32::from(*c == '(');
            deep == 0
        });
        if let Some((i, _)) = from.filter(|(i, _)| *i > 0 && label.len() - i > 5) {
            (head, note) = (label[..i].trim_end(), &label[i + 1..label.len() - 1])
        }
    }
    let (name, value) = match head.split_once(": ").filter(|(n, _)| opens && n.chars().count() > 1) {
        Some((name, value)) => (name, value),
        None => (head, ""),
    };
    [name, value, note].map(String::from)
}
/// What names a setting. (What it is set to can be a part of its label.)
fn named(label: &str) -> &str {
    label.split([':', '(']).next().unwrap_or(label).trim()
}
/// A text of a menu in the language. "Music service: Spotify" is known by its parts only.
fn told(language: usize, label: &str) -> String {
    let whole = tr(language, label);
    match label.split_once(": ") {
        Some((a, b)) if whole == label => format!("{}: {}", tr(language, a), tr(language, b)),
        _ => whole,
    }
}

#[derive(Clone, PartialEq)]
enum Row {
    Head(String),
    Line,
    One(Setting),
    /// Many choices side by side.
    Many(Vec<Setting>),
}
#[derive(Clone)]
struct Setting {
    /// The way to it: the group and the names of the rows it is under.
    way: String,
    parts: [String; 3],
    tick: Option<bool>,
    /// It opens more rows: whether they are there now.
    open: Option<bool>,
    live: bool,
    deep: i32,
    letters: Option<gtk::pango::AttrList>,
    item: MenuItem,
    /// The submenus above a search result, from the group down.
    parents: Vec<(String, String)>,
}
impl PartialEq for Setting {
    fn eq(&self, o: &Self) -> bool {
        (&self.way, &self.parts, self.tick, self.open, self.live, self.deep, &self.parents)
            == (&o.way, &o.parts, o.tick, o.open, o.live, o.deep, &o.parents)
    }
}

fn matches_setting(find: &str, english: &str, translated: &str, opens: bool) -> bool {
    [english, translated].iter().any(|label| {
        let [name, _, note] = parts(label, opens);
        format!("{name} {note}").to_lowercase().contains(find)
    })
}

/// The rows of a menu. Search also walks closed submenus.
fn rows(m: &Menu, way: &str, deep: i32, view: &View<'_>, parents: &mut Vec<(String, String)>, out: &mut Vec<Row>) {
    let View { language, open, find } = *view;
    for item in m.children() {
        if item.is::<gtk::SeparatorMenuItem>() {
            if find.is_empty() && matches!(out.last(), Some(Row::One(_) | Row::Many(_))) {
                out.push(Row::Line)
            }
            continue;
        }
        let Ok(item) = item.downcast::<MenuItem>() else { continue };
        let label = item.label().unwrap_or_default();
        let text = told(language, &label);
        let way = format!("{way}/{}", named(&label));
        let inner = item.submenu().and_then(|s| s.downcast::<Menu>().ok());
        let live = item.is_sensitive();
        let shown = find.is_empty() && inner.is_some() && live && open.contains(&way);
        if find.is_empty() || matches_setting(find, &label, &text, inner.is_some()) {
            let letters = item.child().and_then(|l| l.downcast::<gtk::Label>().ok());
            out.push(Row::One(Setting {
                parts: parts(&text, inner.is_some()),
                tick: item.downcast_ref::<gtk::CheckMenuItem>().map(|c| c.is_active()),
                open: inner.is_some().then_some(shown),
                live,
                deep,
                letters: letters.and_then(|l| l.attributes()),
                item,
                way: way.clone(),
                parents: parents.clone(),
            }));
        }
        if let Some(inner) = inner.as_ref().filter(|_| live && !find.is_empty()) {
            let [name, _, _] = parts(&text, true);
            parents.push((way.clone(), name));
            rows(inner, &way, 0, view, parents, out);
            parents.pop();
        } else if let Some(inner) = inner.filter(|_| shown) {
            let from = out.len();
            rows(&inner, &way, deep + 1, view, parents, out);
            let plain = out[from..].iter().all(|r| matches!(r, Row::One(s) if s.open.is_none()));
            if plain && out.len() - from > MANY {
                let all = out.drain(from..).filter_map(|r| match r {
                    Row::One(s) => Some(s),
                    _ => None,
                });
                let all = all.collect();
                out.push(Row::Many(all))
            }
        }
    }
    if out.last() == Some(&Row::Line) {
        out.pop();
    }
}

struct View<'a> {
    language: usize,
    open: &'a HashSet<String>,
    find: &'a str,
}

struct Page {
    app: std::rc::Weak<App>,
    d: gtk::Dialog,
    q: gtk::Entry,
    nav: gtk::ListBox,
    list: gtk::ListBox,
    /// What the list shows now.
    rows: RefCell<Vec<Row>>,
    /// The menus it comes from: an item without its menu does nothing any more.
    menus: RefCell<Vec<Menu>>,
    names: RefCell<Vec<String>>,
    open: RefCell<HashSet<String>>,
    found: RefCell<Option<outputs::Found>>,
}
thread_local! {
    static OPEN: RefCell<Option<Rc<Page>>> = const { RefCell::new(None) };
}
fn open() -> Option<Rc<Page>> {
    OPEN.with(|o| o.borrow().clone())
}
fn text(words: &str, id: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(words));
    l.set_widget_name(id);
    l.set_xalign(0.);
    l.set_line_wrap(true);
    l.set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
    l
}
/// Its lamp, its name with the note under it, what it is set to, and the arrow.
fn drawn(s: &Setting) -> gtk::Box {
    let b = gtk::Box::new(Horizontal, 8);
    b.set_margin_start(20 * s.deep);
    let lamp = gtk::Box::new(Horizontal, 0);
    lamp.set_size_request(11, 11);
    lamp.set_valign(gtk::Align::Center);
    if let Some(on) = s.tick {
        lamp.set_widget_name(if on { "set-on" } else { "set-off" })
    }
    b.pack_start(&lamp, false, false, 0);
    let words = gtk::Box::new(Vertical, 0);
    words.set_valign(gtk::Align::Center);
    let [name, value, note] = &s.parts;
    let title = text(name, "set-name");
    title.set_attributes(s.letters.as_ref());
    words.pack_start(&title, false, false, 0);
    if !s.parents.is_empty() {
        let path = s.parents.iter().map(|(_, name)| name.as_str()).collect::<Vec<_>>().join(" › ");
        words.pack_start(&text(&path, "set-note"), false, false, 0);
    }
    if !note.is_empty() {
        words.pack_start(&text(note, "set-note"), false, false, 0)
    }
    b.pack_start(&words, true, true, 0);
    if let Some(on) = s.open {
        b.pack_end(&text(if on { "▼" } else { "▶" }, "set-arrow"), false, false, 0)
    }
    if !value.is_empty() {
        let v = gtk::Label::new(Some(value));
        v.set_widget_name("set-value");
        v.set_ellipsize(gtk::pango::EllipsizeMode::End);
        v.set_max_width_chars(28);
        b.pack_end(&v, false, false, 0)
    }
    b
}
impl Page {
    fn wire(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        let with = move |f: &dyn Fn(&Rc<Page>)| {
            if let Some(p) = me.upgrade() {
                f(&p)
            }
        };
        let w = with.clone();
        self.q.connect_changed(move |_| {
            w(&|p| {
                p.fill();
                p.top();
            })
        });
        let w = with.clone();
        self.nav.connect_row_activated(move |_, row| {
            let i = row.index().max(0) as usize;
            w(&|p| {
                if let Some(a) = p.app.upgrade() {
                    a.cfg.borrow_mut().settings_group = i
                }
                p.q.set_text("");
                p.fill();
                p.top()
            })
        });
        let w = with.clone();
        self.list.connect_row_activated(move |_, row| {
            let i = row.index().max(0) as usize;
            w(&|p| {
                let one = match p.rows.borrow().get(i) {
                    Some(Row::One(s)) => s.clone(),
                    _ => return,
                };
                p.press(&one)
            })
        });
        // Changed from somewhere else (a menu, a key): right again when one comes back to it.
        let w = with.clone();
        self.d.connect_is_active_notify(move |d| {
            if d.is_active() {
                w(&|p| p.fill())
            }
        });
        let w = with.clone();
        self.d.connect_enter_notify_event(move |_, _| {
            w(&|p| p.fill());
            Propagation::Proceed
        });
        let me = Rc::downgrade(self);
        self.d.connect_key_press_event(move |d, e| {
            let Some(p) = me.upgrade() else { return Propagation::Proceed };
            let ctrl = e.state().contains(gtk::gdk::ModifierType::CONTROL_MASK);
            if ctrl && matches!(e.keyval(), key::f | key::F) {
                p.q.grab_focus();
                p.q.select_region(0, -1);
                return Propagation::Stop;
            }
            if e.keyval() == key::Escape && !p.q.text().is_empty() {
                p.q.set_text("");
                return Propagation::Stop;
            }
            if ctrl && matches!(e.keyval(), key::p | key::P) {
                d.close();
                return Propagation::Stop;
            }
            Propagation::Proceed
        });
        self.d.connect_destroy(|_| {
            OPEN.with(|o| o.take());
        });
    }
    fn top(&self) {
        if let Some(v) = self.list.adjustment() {
            v.set_value(0.)
        }
    }
    /// Shows the settings as they are now.
    fn fill(self: &Rc<Self>) {
        let Some(a) = self.app.upgrade() else { return };
        let language = a.language();
        let at = a.cfg.borrow().settings_group.min(GROUPS.len() - 1);
        let find = self.q.text().trim().to_lowercase();
        self.q.set_placeholder_text(Some(&tr(language, "Find a setting")));
        let names: Vec<String> = GROUPS.iter().map(|g| tr(language, g)).collect();
        if *self.names.borrow() != names {
            for old in self.nav.children() {
                self.nav.remove(&old)
            }
            for name in &names {
                self.nav.add(&text(name, "set-group"))
            }
            self.nav.show_all();
            self.names.replace(names.clone());
        }
        let picked = self.nav.row_at_index(at as i32).filter(|_| find.is_empty());
        self.nav.select_row(picked.as_ref());

        let mut now = vec![];
        let groups = a.settings_groups(self.found.borrow().as_ref());
        let open = self.open.borrow();
        let view = View { language, open: &open, find: &find };
        for (i, m) in groups.iter().enumerate() {
            if find.is_empty() && i != at {
                continue;
            }
            let mut own = vec![];
            rows(m, &i.to_string(), 0, &view, &mut Vec::new(), &mut own);
            if !own.is_empty() {
                now.push(Row::Head(names[i].clone()));
                now.append(&mut own)
            }
        }
        if now.is_empty() {
            now.push(Row::Head(tr(language, "No matching settings.")))
        }
        drop(open);
        // (the items are new ones, also when they say the same)
        let same = *self.rows.borrow() == now;
        let old = self.rows.replace(now);
        self.menus.replace(groups.into());
        drop(old);
        if same {
            return;
        }
        let now = self.rows.borrow().clone();
        let focus = self.list.focus_child().and_then(|r| r.downcast::<gtk::ListBoxRow>().ok()).map(|r| r.index());
        for old in self.list.children() {
            self.list.remove(&old)
        }
        for r in &now {
            let row = gtk::ListBoxRow::new();
            row.set_widget_name("set-row");
            let still = !matches!(r, Row::One(s) if s.live);
            row.set_activatable(!still);
            row.set_can_focus(!still);
            row.set_selectable(false);
            match r {
                Row::Head(name) => {
                    row.set_widget_name("set-still");
                    row.add(&text(name, "set-head"))
                }
                Row::Line => {
                    row.set_widget_name("set-still");
                    let line = gtk::Separator::new(Horizontal);
                    line.set_widget_name("set-line");
                    row.add(&line)
                }
                Row::One(s) => {
                    row.set_sensitive(s.live);
                    row.add(&drawn(s));
                    if s.open == Some(true) {
                        row.set_widget_name("set-open")
                    }
                }
                Row::Many(all) => {
                    row.set_widget_name("set-still");
                    row.add(&self.many(all))
                }
            }
            self.list.add(&row)
        }
        self.list.show_all();
        if let Some(row) = focus.and_then(|i| self.list.row_at_index(i)).filter(|r| r.can_focus()) {
            row.grab_focus()
        }
    }
    fn many(self: &Rc<Self>, all: &[Setting]) -> gtk::FlowBox {
        let f = gtk::FlowBox::new();
        f.set_widget_name("set-many");
        f.set_selection_mode(gtk::SelectionMode::None);
        f.set_homogeneous(true);
        f.set_min_children_per_line(3);
        f.set_max_children_per_line(3);
        for s in all {
            let mut s = s.clone();
            s.deep = 0;
            f.add(&drawn(&s))
        }
        let me = Rc::downgrade(self);
        f.connect_child_activated(move |f, child| {
            let Some(p) = me.upgrade() else { return };
            let at = f.parent().and_then(|r| r.downcast::<gtk::ListBoxRow>().ok()).map_or(-1, |r| r.index());
            let one = match p.rows.borrow().get(at.max(0) as usize) {
                Some(Row::Many(all)) => all.get(child.index().max(0) as usize).cloned(),
                _ => None,
            };
            if let Some(one) = one {
                p.press(&one)
            }
        });
        f
    }
    fn press(self: &Rc<Self>, s: &Setting) {
        if !s.live {
            return;
        }
        if s.open.is_some() {
            if !self.q.text().trim().is_empty() {
                let Some(group) = s.way.split('/').next().and_then(|i| i.parse().ok()) else { return };
                if let Some(a) = self.app.upgrade() {
                    a.cfg.borrow_mut().settings_group = group;
                }
                self.open.borrow_mut().extend(s.parents.iter().map(|(way, _)| way.clone()));
                self.open.borrow_mut().insert(s.way.clone());
                let me = Rc::downgrade(self);
                let outputs = s.way == OUTPUTS;
                glib::idle_add_local_once(move || {
                    if let Some(p) = me.upgrade() {
                        p.q.set_text("");
                        if outputs {
                            p.look_for_outputs()
                        }
                    }
                });
                return;
            }
            let opened = {
                let mut open = self.open.borrow_mut();
                !open.remove(&s.way) && open.insert(s.way.clone())
            };
            if opened && s.way == OUTPUTS {
                self.look_for_outputs()
            }
            // (not while the list still tells about the click)
            return self.soon(1);
        }
        s.item.activate();
        // Some answer a moment later.
        self.soon(30);
        self.soon(700)
    }
    fn soon(self: &Rc<Self>, ms: u64) {
        let me = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(ms), move || {
            if let Some(p) = me.upgrade() {
                p.fill()
            }
        });
    }
    fn look_for_outputs(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        if let Some(a) = self.app.upgrade() {
            a.look_for_outputs(move |found| {
                if let Some(p) = me.upgrade() {
                    p.found.replace(Some(found));
                    p.fill()
                }
            })
        }
    }
}
impl App {
    /// Opens the Settings window, or closes it. `None`: whichever it isn't.
    pub(super) fn settings(self: &Rc<Self>, on: Option<bool>) {
        if let Some(p) = open() {
            return match on {
                None | Some(false) => p.d.close(),
                Some(true) => p.d.present(),
            };
        }
        if on == Some(false) {
            return;
        }
        let w = lists::Rows::new(self, NAME, 690, 480);
        let q = gtk::Entry::new();
        q.set_widget_name("set-find");
        let list = |id: &str| {
            let l = gtk::ListBox::new();
            l.set_widget_name(id);
            l.set_activate_on_single_click(true);
            let sc = ui::scroller();
            sc.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
            sc.add(&l);
            (l, sc)
        };
        let ((nav, left), (list, right)) = (list("set-nav"), list("set-list"));
        list.set_selection_mode(gtk::SelectionMode::None);
        left.set_size_request(180, -1);
        let body = gtk::Box::new(Horizontal, 6);
        body.pack_start(&left, false, false, 0);
        body.pack_start(&right, true, true, 0);
        let all = gtk::Box::new(Vertical, 6);
        all.set_margin(4);
        all.pack_start(&q, false, false, 0);
        all.pack_start(&body, true, true, 0);
        w.d.content_area().pack_start(&all, true, true, 0);
        let p = Rc::new(Page {
            app: Rc::downgrade(self),
            d: w.d,
            q,
            nav,
            list,
            rows: Default::default(),
            menus: Default::default(),
            names: Default::default(),
            open: Default::default(),
            found: Default::default(),
        });
        p.wire();
        OPEN.with(|o| o.replace(Some(p.clone())));
        p.fill();
        p.d.show_all();
        match p.nav.selected_row() {
            Some(row) => row.grab_focus(),
            None => p.nav.grab_focus(),
        }
    }

    /// Every setting, sorted into the groups of `GROUPS`. `found`: the sound outputs, once they
    /// were looked for.
    fn settings_groups(self: &Rc<Self>, found: Option<&outputs::Found>) -> [Menu; GROUPS.len()] {
        let [general, service, sound, look, lyrics, more] = std::array::from_fn(|_| popup());
        let cfg = self.cfg.borrow();

        // ---- general
        let languages = popup();
        for (i, (name, _)) in LANG.iter().enumerate() {
            self.tick(&languages, name, cfg.language == i, move |a| {
                a.cfg.borrow_mut().language = i;
                a.library_language();
                a.render_library_sidebar();
            });
        }
        sub(
            &general,
            &format!("Language: {}", LANG[cfg.language.min(4)].0),
            languages,
        );
        self.tick(
            &general,
            "Close to tray (X keeps Soranix playing; right-click its icon to quit)",
            cfg.tray,
            |a| {
                let enable = !a.cfg.borrow().tray;
                a.set_tray(enable)
            },
        );
        #[cfg(target_os = "linux")]
        self.tick(
            &general,
            "Open Soranix when your computer starts",
            autostart().exists(),
            |a| a.set_autostart(),
        );
        #[cfg(windows)]
        {
            let label = if cfg.tray {
                "Open Soranix when Windows starts (waits in the tray)"
            } else {
                "Open Soranix when Windows starts"
            };
            if portable().is_some() {
                unavailable(&general, label)
            } else {
                self.tick(&general, label, win::starts_with_windows(), |a| {
                    let on = !win::starts_with_windows();
                    match win::start_with_windows(on) {
                        Ok(()) if on => a.flash("SORANIX OPENS WHEN WINDOWS STARTS", 2500),
                        Ok(()) => a.flash("SORANIX NO LONGER OPENS WITH WINDOWS", 2500),
                        Err(e) => a.info("Open Soranix when Windows starts", &e),
                    }
                });
            }
        }
        let links = popup();
        self.item(&links, "Open a Spotify or YouTube Music link…", |a| {
            a.prompt_link()
        });
        self.item(&links, "Open stream…", |a| a.open_stream());
        sep(&links);
        self.tick(
            &links,
            "Ask to play music links I copy (Discord, Telegram, browser...)",
            cfg.link_copy,
            |a| {
                let on = !a.cfg.borrow().link_copy;
                a.cfg.borrow_mut().link_copy = on;
                a.flash(
                    if on {
                        "COPIED MUSIC LINKS: ASK TO PLAY"
                    } else {
                        "COPIED MUSIC LINKS: IGNORED"
                    },
                    2500,
                )
            },
        );
        #[cfg(windows)]
        if portable().is_none() {
            self.tick(
                &links,
                "Open spotify: links in Soranix (instead of the Spotify app)",
                cfg.spotify_links,
                |a| {
                    let on = !a.cfg.borrow().spotify_links;
                    let done = win::spotify_links(on);
                    a.cfg.borrow_mut().spotify_links = done == Ok(true);
                    match done {
                        Ok(true) => a.flash("SPOTIFY LINKS OPEN IN SORANIX", 3000),
                        Ok(false) if !on => {
                            a.flash("SPOTIFY LINKS OPEN IN THE SPOTIFY APP AGAIN", 3000)
                        }
                        Ok(false) => a.info("Links", "Soranix could not take spotify: links."),
                        Err(e) => a.info(
                            "Links",
                            &format!("Soranix could not take spotify: links: {e}"),
                        ),
                    }
                },
            );
        }
        sep(&links);
        unavailable(
            &links,
            "Paste a link (Ctrl+V) or drag one onto Soranix to play it",
        );
        sub(
            &general,
            "Links (play Spotify, YouTube Music and SoundCloud links)",
            links,
        );
        self.tick(
            &general,
            "Song on the taskbar button (its name, and how far it has played)",
            cfg.taskbar,
            |a| {
                let mut c = a.cfg.borrow_mut();
                c.taskbar = !c.taskbar;
                drop(c);
                a.update_title();
            },
        );
        self.tick(
            &general,
            "Song popup (cover and name in the screen corner when the song changes)",
            cfg.notify,
            |a| {
                let mut c = a.cfg.borrow_mut();
                c.notify = !c.notify;
            },
        );
        self.tick(
            &general,
            "Global hotkeys (Ctrl+Alt+Space, Ctrl+Alt+arrows), also in games",
            cfg.hotkeys,
            |a| {
                let enable = !a.cfg.borrow().hotkeys;
                a.set_keys(enable, false)
            },
        );
        self.item(&general, "What's new in this version", |a| a.whats_new());
        self.item(
            &general,
            concat!(
                "Check for updates (you have ",
                env!("CARGO_PKG_VERSION"),
                ")"
            ),
            |a| a.updates(Asked::ByHand),
        );
        self.item(&general, crash::OPEN, |a| a.open_crash_logs());

        // ---- service
        let svc = popup();
        for i in ORDER {
            if cfg.allowed.is_empty() || cfg.allowed.contains(&i) {
                self.tick(&svc, NAMES[i], self.svc() == i, move |a| a.service(i));
            }
        }
        sep(&svc);
        self.item(&svc, "Music services...", |a| a.choose(true));
        self.tick(&svc, "Ask every time Soranix starts", cfg.ask_service, |a| {
            let mut c = a.cfg.borrow_mut();
            c.ask_service = !c.ask_service;
        });
        sub(&service, &format!("Music service: {}", NAMES[self.svc()]), svc);
        sub(&service, "Favorites", self.favorites_menu());
        self.item(&service, "Discord activity...", |a| {
            a.discord_settings();
        });
        sub(&service, "Last.fm", self.lastfm_menu());
        if self.svc() == SP {
            let is_free = self.spotify_is_free_mode();
            let sp_mode = popup();
            self.tick(
                &sp_mode,
                "Spotify Free (no Premium, no Client ID — sound from YouTube Music)",
                is_free,
                |a| {
                    a.cfg.borrow_mut().spotify_free = true;
                    if a.spotify_connected() && !a.spotify_is_free_mode() {
                        a.disconnect_catalog();
                    }
                    if !a.spotify_connected() {
                        a.show_sp_login(None);
                        a.set_sp_login_tab(true);
                    }
                    a.windows[3].present();
                },
            );
            self.tick(
                &sp_mode,
                "Spotify Premium (320 kbps, from Spotify)",
                !is_free,
                |a| {
                    a.cfg.borrow_mut().spotify_free = false;
                    if a.spotify_connected() && a.spotify_is_free_mode() {
                        a.disconnect_catalog();
                    }
                    if !a.spotify_connected() {
                        a.show_sp_login(None);
                        a.set_sp_login_tab(false);
                    }
                    a.windows[3].present();
                },
            );
            sep(&sp_mode);
            self.item(&sp_mode, "Connect / switch Spotify account…", |a| {
                a.show_sp_login(None);
                a.windows[3].present();
            });
            sub(
                &service,
                &format!(
                    "Spotify mode: {}",
                    if is_free {
                        "Free (YouTube Music audio)"
                    } else {
                        "Premium (Client ID)"
                    }
                ),
                sp_mode,
            );
        } else {
            unavailable(&service, "Spotify mode: Premium (Client ID)");
        }
        if self.spotify_connected() {
            self.item(&service, "Log out of Spotify", |a| {
                if a.confirm("Log out of Spotify in Soranix?") {
                    a.to_service(SP);
                    a.browse("Disconnect")
                }
            });
        }

        // ---- sound
        self.tick(&sound, "Equalizer window   (Alt+G)", self.windows[4].is_visible(), |a| a.toggle(4));
        #[cfg(windows)]
        {
            let label = "Player & equalizer for Spotify (play Spotify here, with the equalizer and visualizer)";
            if self.svc() == SP && self.spotify_connected() && !self.spotify_is_free_mode() {
                self.item(&sound, label, |a| {
                    a.windows[3].present();
                    a.show_soloist_setup()
                })
            } else {
                unavailable(&sound, label)
            }
        }
        self.tick(
            &sound,
            "Resume where you left off (Play picks up the last song at the same second)",
            cfg.resume,
            |a| {
                let mut c = a.cfg.borrow_mut();
                c.resume = !c.resume;
                if !c.resume {
                    c.cue = None;
                }
            },
        );
        let label = format!("Sound output: {}", outputs::label(&cfg.sink));
        sub(&sound, &label, self.output_items(found));
        self.jingle_menu(&sound);
        let duck = popup();
        for (label, level) in [
            ("Off", 0),
            ("25%", 25),
            ("A little (50%)", 50),
            ("A lot (80%)", 80),
            ("Silent", 100),
        ] {
            self.tick(&duck, label, cfg.duck == level, move |a| a.set_duck(level));
        }
        sub(
            &sound,
            "Lower music while someone talks (Discord, TeamSpeak...)",
            duck,
        );
        self.tick(
            &sound,
            "After a searched song, play similar music",
            cfg.radio,
            |a| {
                let mut c = a.cfg.borrow_mut();
                c.radio = !c.radio;
            },
        );
        self.tick(
            &sound,
            "After your own YouTube Music songs, play similar music",
            cfg.yt_goes_on,
            |a| {
                let mut c = a.cfg.borrow_mut();
                c.yt_goes_on = !c.yt_goes_on;
            },
        );
        self.tick(
            &sound,
            "Keep played songs on this computer (up to 1 GB)",
            cfg.keep_songs,
            |a| {
                let mut c = a.cfg.borrow_mut();
                c.keep_songs = !c.keep_songs;
            },
        );

        // ---- look
        sub(&look, "Size", self.size_items());
        self.tick(&look, "Mini mode   (Ctrl+M)", self.mini.borrow().is_some(), |a| a.mini_mode());
        self.item(&look, "Skin browser...   (Alt+S)", |a| a.skin_browser(Some(true)));
        if let Some(themes) = self.modern_themes() {
            sub(&look, "Colours of this skin", themes)
        }
        sub(&look, "Text font", self.font_items());
        let remaining = self.p.borrow().remaining;
        self.tick(&look, "Show the time left instead of the time played", remaining, move |a| {
            a.set_time_mode(!remaining)
        });
        self.tick(&look, "Now Playing with the cover on top and the lyrics below (off: side by side)", !self.now.beside.get(), |a| {
            a.turn_now()
        });
        self.tick(&look, "Always on top", cfg.on_top, |a| a.toggle_top());
        self.tick(&look, "Song covers in the library lists", cfg.covers, |a| {
            let mut c = a.cfg.borrow_mut();
            c.covers = !c.covers;
            drop(c);
            a.lib.refresh_covers();
        });
        self.tick(
            &look,
            "Frame the other windows like the playlist (skins without their own)",
            !cfg.plain_frames,
            |a| {
                let name = {
                    let mut c = a.cfg.borrow_mut();
                    c.plain_frames = !c.plain_frames;
                    c.skin.clone()
                };
                a.change_skin(&name)
            },
        );
        self.tick(&look, "The skin's mouse cursors (when the skin has its own)", cfg.skin_cursors, |a| {
            a.turn_cursors()
        });
        self.tick(
            &look,
            "Soranix's logo on skins (off: the skin's own logo)",
            self.p.borrow().logo,
            |a| {
                let mut p = a.p.borrow_mut();
                p.logo = !p.logo;
                a.redraw();
            },
        );

        // ---- lyrics
        self.item(&lyrics, "Customize lyrics...", |a| a.customize_lyrics());
        sub(&lyrics, "Lyrics theme", self.lyrics_themes());
        sub(&lyrics, "Comments theme", self.comments_themes());
        self.tick(&lyrics, "Visualizer window", self.windows[5].is_visible(), |a| a.toggle(5));
        let milk = self.milk_window().is_some_and(|w| w.is_visible());
        self.tick(&lyrics, "MilkDrop window", milk, |a| a.milkdrop());
        sub(&lyrics, "Visualizer look", self.visual_looks());
        self.tick(&lyrics, "New look with every song", cfg.visual_auto, |a| {
            let mut c = a.cfg.borrow_mut();
            c.visual_auto = !c.visual_auto
        });
        if !self.p.borrow().classic {
            self.tick(&lyrics, "The skin's colours", cfg.visual_skin, |a| {
                let mut c = a.cfg.borrow_mut();
                c.visual_skin = !c.visual_skin;
                drop(c);
                a.views[5].queue_draw()
            })
        }
        self.tick(&lyrics, "Lyrics on the visualizer", cfg.overlay_lyrics, |a| {
            let on = !a.cfg.borrow().overlay_lyrics;
            a.cfg.borrow_mut().overlay_lyrics = on;
            if on {
                let track = a.p.borrow().queue.current().cloned();
                if let Some(t) = track {
                    a.update_song(&t)
                }
            }
        });
        self.tick(
            &lyrics,
            "Comments on the visualizer",
            cfg.overlay_comments,
            |a| {
                let on = !a.cfg.borrow().overlay_comments;
                a.cfg.borrow_mut().overlay_comments = on;
                if on {
                    a.comments(true)
                } else {
                    a.comments_feed.borrow_mut().clear();
                    a.milk_comments()
                }
            },
        );

        // ---- more
        let api = popup();
        let state = self.desktop.api.state();
        self.tick(&api, "Enable local API", state.on, move |a| {
            a.api_op(if state.on { "off" } else { "on" })
        });
        sep(&api);
        self.tick(
            &api,
            "Allow local network (for Home Assistant on another machine)",
            state.lan,
            move |a| a.api_op(if state.lan { "lan-off" } else { "lan-on" }),
        );
        sep(&api);
        if state.running {
            let address = if state.lan {
                &state.lan_url
            } else {
                &state.url
            }
            .clone();
            self.item(&api, "Copy the address", move |a| {
                controls::copy(&address);
                a.flash("ADDRESS COPIED", 1500)
            });
            self.item(&api, "Copy the token", |a| a.api_op("copy-token"));
        } else {
            unavailable(&api, "Copy the address");
            unavailable(&api, "Copy the token");
        }
        self.item(&api, "Make a new token (the old one stops working)", |a| {
            a.api_op("new-token")
        });
        sep(&api);
        if state.running {
            let agents = popup();
            for (label, op) in [
                ("Copy the command for Claude Code", "copy-mcp:claude"),
                (
                    "Copy the command for GitHub Copilot CLI",
                    "copy-mcp:copilot",
                ),
                ("Copy the command for Gemini CLI", "copy-mcp:gemini"),
                (
                    "Copy the lines for Codex (in ~/.codex/config.toml)",
                    "copy-mcp:codex",
                ),
                (
                    "Copy the JSON for VS Code, Cursor and others",
                    "copy-mcp:json",
                ),
            ] {
                self.item(&agents, label, move |a| a.api_op(op));
            }
            sep(&agents);
            let address = state.mcp.clone();
            self.item(&agents, "Copy the MCP address", move |a| {
                controls::copy(&address);
                a.flash("ADDRESS COPIED", 1500)
            });
            sub(
                &api,
                "MCP, for AI agents (Claude Code, Codex, Copilot...)",
                agents,
            );
        } else {
            unavailable(&api, "MCP, for AI agents (Claude Code, Codex, Copilot...)");
        }
        sub(&more, "Local API (for scripts and home automation)", api);
        sep(&more);
        self.item(&more, "Reset windows to default (positions and sizes)", |a| {
            a.layout(false)
        });
        self.item(&more, "Reset table column widths", |a| a.reset_columns());
        self.item(&more, "Reset library sidebar width", |a| a.reset_sidebar());
        sep(&more);
        self.item(&more, "Reset everything above", |a| {
            a.layout(false);
            a.reset_columns();
            a.reset_sidebar();
        });
        sep(&more);
        self.item(&more, "Clear saved playlists and songs (cache)", |a| {
            a.clear_library_cache()
        });
        [general, service, sound, look, lyrics, more]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_says_the_name_the_value_and_the_note() {
        let is = |label, opens, want: [&str; 3]| assert_eq!(parts(label, opens), want.map(String::from), "{label}");
        is("Always on top", false, ["Always on top", "", ""]);
        is("Mini mode   (Ctrl+M)", false, ["Mini mode", "", "Ctrl+M"]);
        is("Sound output: Speakers (Realtek(R) Audio)", true, ["Sound output", "Speakers", "Realtek(R) Audio"]);
        is("Global hotkeys (Ctrl+Alt+Space), also in games", false, ["Global hotkeys (Ctrl+Alt+Space), also in games", "", ""]);
        is("A lot (80%)", false, ["A lot (80%)", "", ""]);
        is("On: song.mp3", false, ["On: song.mp3", "", ""]);
        is("(empty)", false, ["(empty)", "", ""]);
        is("Близко (очень близко)", false, ["Близко", "", "очень близко"]);
        assert_eq!(named("Sound output: Speakers (x)"), OUTPUTS.split_once('/').unwrap().1);
    }

    #[test]
    fn search_matches_the_name_and_description_in_both_languages() {
        let english = "Close to tray (X keeps Soranix playing; right-click its icon to quit)";
        let russian = told(3, english);
        assert!(matches_setting("close to tray", english, &russian, false));
        assert!(matches_setting("right-click", english, &russian, false));
        assert!(matches_setting("области уведомлений", english, &russian, false));
        assert!(matches_setting("правой кнопкой", english, &russian, false));
        assert!(!matches_setting("equalizer", english, &russian, false));
        assert!(!matches_setting("speakers", "Sound output: Speakers", "Sound output: Speakers", true));
    }
    #[test]
    #[ignore = "needs a screen"]
    fn a_row_presses_the_item_it_shows() {
        gtk::init().unwrap();
        let (m, inner, told) = (popup(), popup(), Rc::new(Cell::new(0)));
        let count = |by: i32| {
            let told = told.clone();
            move || told.set(told.get() + by)
        };
        check(&m, "On top (x of it)", true, count(1));
        sep(&m);
        add(&inner, "Speakers", count(10));
        sub(&m, "Sound output: none", inner);
        sep(&m);
        let mut open = HashSet::new();
        let all = |open: &HashSet<String>, find: &str| {
            let mut out = vec![];
            rows(&m, "2", 0, &View { language: 0, open, find }, &mut Vec::new(), &mut out);
            out
        };
        assert_eq!(all(&open, "").len(), 3);
        assert_eq!(all(&open, "sound").len(), 1);
        let found = all(&open, "speakers");
        assert!(matches!(found.as_slice(), [Row::One(s)] if s.parents[0].0 == OUTPUTS && s.parts[0] == "Speakers"));
        open.insert(OUTPUTS.into());
        let now = all(&open, "");
        for r in &now {
            if let Row::One(s) = r {
                assert_eq!(s.open.is_some(), s.way == OUTPUTS);
                if s.open.is_none() {
                    s.item.activate();
                }
            }
        }
        assert_eq!((now.len(), told.get()), (4, 11));
    }
    #[test]
    fn the_window_speaks_every_language() {
        for language in 1..LANG.len() {
            for text in GROUPS.iter().chain(&[
                "Find a setting",
                "No matching settings.",
                "Sound output",
                crash::OPEN,
                crash::NOTICE,
                crash::FAILED,
            ]) {
                assert_ne!(tr(language, text), *text, "{language}")
            }
        }
        assert_eq!(told(0, "Language: English"), "Language: English");
        assert!(told(3, "Language: Русский").ends_with(": Русский"));
    }
}
