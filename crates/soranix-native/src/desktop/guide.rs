//! The Guide window: every feature and how to use it, with a search box and "Show me" buttons that
//! open what is meant. The text is docs/GUIDE.md, the same file that people read on GitHub.
use super::*;
use gtk::gdk::keys::constants as key;
use gtk::glib::Propagation;
use gtk::Orientation::{Horizontal, Vertical};

const NAME: &str = "SORANIX GUIDE";
const TEXT: &str = include_str!("../../../../docs/GUIDE.md");
const TIPS: &str = "Did you know?";
const NOTHING: &str = "Nothing about that in the guide. Try another word.";
const ASK: &str = "What do you want to do? Try: skin, lyrics, download";
/// What "Show me" can open. ("set:" and the name of a group is a page of the settings.)
#[cfg(test)]
const PLACES: [&str; 15] = [
    "about", "comments", "eq", "library", "menu", "milkdrop", "mini", "mylists", "now", "playlist", "presets",
    "queue", "services", "skins", "viz",
];
const SETTINGS: [&str; 6] = ["general", "service", "sound", "look", "lyrics", "more"];

struct Entry {
    topic: usize,
    name: &'static str,
    text: String,
    go: &'static str,
    tip: bool,
    translate: bool,
    /// Its name, and all its words, as the search reads them.
    find: [String; 2],
}
struct Guide {
    topics: Vec<&'static str>,
    entries: Vec<Entry>,
}
/// The guide as it is written, read once.
fn guide() -> &'static Guide {
    static GUIDE: std::sync::OnceLock<Guide> = std::sync::OnceLock::new();
    GUIDE.get_or_init(|| {
        let mut g = Guide { topics: vec![], entries: vec![] };
        let mut skip = true;
        for line in TEXT.lines() {
            if let Some(topic) = line.strip_prefix("## ") {
                skip = topic == "Contents";
                if !skip {
                    g.topics.push(topic)
                }
            } else if skip {
                continue;
            } else if let Some(name) = line.strip_prefix("### ") {
                let topic = g.topics.len() - 1;
                g.entries.push(Entry {
                    topic, name, text: String::new(), go: "", tip: false, translate: false, find: Default::default(),
                })
            } else if let Some(e) = g.entries.last_mut() {
                match line.strip_prefix("<!-- ").and_then(|l| l.strip_suffix(" -->")) {
                    Some(about) => {
                        for part in about.split("; ") {
                            match part.split_once(": ") {
                                Some(("go", to)) => e.go = to,
                                Some(("words", more)) => e.find[1].push_str(more),
                                None if part == "tip" => e.tip = true,
                                None if part == "translate" => e.translate = true,
                                _ => {}
                            }
                        }
                    }
                    None => {
                        e.text.push_str(line);
                        e.text.push('\n')
                    }
                }
            }
        }
        for e in &mut g.entries {
            e.text = e.text.trim().into();
            e.find = [plain(e.name), plain(&format!("{} {}", e.text, e.find[1]))]
        }
        g
    })
}
/// Small letters, without accents and signs.
fn plain(text: &str) -> String {
    let bare = glib::normalize(text, glib::NormalizeMode::Default);
    let kept = bare.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c) && !matches!(c, '`' | '*' | '"'));
    kept.flat_map(char::to_lowercase).collect()
}
/// Words that say nothing about what is looked for.
const SMALL: &str = " oh didn didnt t know app soranix please want a an and are can do does for how i in is it my of on \
                     or the there this to what where which with ";
/// The entries with most of the words that were typed. Those with them in their name come first.
fn find(typed: &str, language: usize) -> Vec<&'static Entry> {
    let typed = plain(typed);
    let split = typed.split(|c: char| !c.is_alphanumeric() && !matches!(c, '+' | '.'));
    let all: Vec<&str> = split.filter(|w| !w.is_empty()).collect();
    let mut words = all.clone();
    words.retain(|w| !SMALL.contains(&format!(" {w} ")));
    if words.is_empty() {
        words = all
    }
    if words.is_empty() {
        return vec![];
    }
    // ("skins" finds "skin" as well)
    let has = |text: &str, w: &str| {
        text.contains(w) || w.chars().count() > 3 && w.strip_suffix('s').is_some_and(|one| text.contains(one))
    };
    let whole = typed.trim();
    let mut found: Vec<(usize, (usize, bool), &Entry)> = vec![];
    for e in &guide().entries {
        let mut name = String::new();
        let mut text = String::new();
        if language != 0 {
            name = plain(&popup::tr(language, e.name));
            if e.translate {
                for line in e.text.lines().filter(|l| !l.is_empty()) {
                    text.push_str(&plain(&popup::tr(language, line)));
                    text.push(' ');
                }
            }
        }
        let in_name = |w: &str| has(&e.find[0], w) || has(&name, w);
        let hits = words.iter().filter(|w| in_name(w) || has(&e.find[1], w) || has(&text, w)).count();
        if hits > 0 && hits * 2 >= words.len() {
            let named = words.iter().filter(|w| in_name(w)).count();
            found.push((hits, (named, e.find[0].contains(whole) || name.contains(whole)), e))
        }
    }
    let most = found.iter().map(|f| f.0).max().unwrap_or(0);
    found.retain(|f| f.0 == most);
    found.sort_by_key(|f| std::cmp::Reverse(f.1));
    found.into_iter().map(|f| f.2).collect()
}
/// `**bold**`, `` `keys` `` and links, as Pango writes them.
fn markup(text: &str) -> String {
    let mut out = String::new();
    for (i, part) in text.split('`').enumerate() {
        let part = glib::markup_escape_text(part);
        if i % 2 == 1 {
            out += &format!(
                "<span font_family=\"monospace\" background=\"#808898\" background_alpha=\"28%\">\u{2009}{part}\u{2009}</span>"
            );
            continue;
        }
        for (i, part) in part.split("**").enumerate() {
            if i % 2 == 1 {
                out += &format!("<b>{part}</b>");
                continue;
            }
            match part.find("https://") {
                Some(at) => {
                    let (before, link) = part.split_at(at);
                    let end = link.find(char::is_whitespace).unwrap_or(link.len());
                    let (link, after) = link.split_at(end);
                    out += &format!("{before}<a href=\"{link}\">{link}</a>{after}")
                }
                None => out += part,
            }
        }
    }
    out
}
/// A line of a list: its sign ("•", "1.") and the rest.
fn listed(line: &str) -> Option<(&str, &str)> {
    if let Some(rest) = line.strip_prefix("- ") {
        return Some(("•", rest));
    }
    let (number, rest) = line.split_once(". ")?;
    let is = !number.is_empty() && number.len() < 3 && number.bytes().all(|b| b.is_ascii_digit());
    is.then(|| (&line[..=number.len()], rest))
}
fn words(text: &str) -> gtk::Label {
    let l = gtk::Label::new(None);
    l.set_markup(&markup(text));
    l.set_widget_name("guide-text");
    l.set_xalign(0.);
    l.set_yalign(0.);
    l.set_line_wrap(true);
    l.set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
    l.set_max_width_chars(62);
    l.set_selectable(true);
    // (the keyboard goes from button to button)
    l.set_can_focus(false);
    l.connect_activate_link(|_, link| {
        catalog::open(link);
        Propagation::Stop
    });
    l
}

struct Page {
    app: std::rc::Weak<App>,
    d: gtk::Dialog,
    q: gtk::Entry,
    nav: gtk::ListBox,
    page: gtk::Box,
    view: gtk::ScrolledWindow,
}
thread_local! {
    static OPEN: RefCell<Option<Rc<Page>>> = const { RefCell::new(None) };
    /// The topic that was open last; 0 is "Did you know?".
    static TOPIC: Cell<usize> = const { Cell::new(0) };
}
impl Page {
    fn head(&self, text: &str) {
        let l = gtk::Label::new(Some(text));
        l.set_widget_name("set-head");
        l.set_xalign(0.);
        l.set_line_wrap(true);
        self.page.pack_start(&l, false, false, 0)
    }
    fn entry(&self, a: &Rc<App>, e: &'static Entry) {
        let all = gtk::Box::new(Vertical, 4);
        all.set_widget_name("guide-entry");
        let top = gtk::Box::new(Horizontal, 8);
        let name = gtk::Label::new(Some(&popup::tr(a.language(), e.name)));
        name.set_widget_name("guide-name");
        name.set_xalign(0.);
        name.set_line_wrap(true);
        top.pack_start(&name, true, true, 0);
        if !e.go.is_empty() {
            let app = self.app.clone();
            let show = button(&popup::tr(a.language(), "Show me").to_uppercase(), move || {
                if let Some(a) = app.upgrade() {
                    a.guide_go(e.go)
                }
            });
            show.set_valign(gtk::Align::Start);
            top.pack_end(&show, false, false, 0)
        }
        all.pack_start(&top, false, false, 0);
        for line in e.text.lines().filter(|l| !l.is_empty()) {
            match listed(line) {
                Some((sign, rest)) => {
                    let row = gtk::Box::new(Horizontal, 6);
                    row.set_margin_start(6);
                    let sign = words(sign);
                    sign.set_size_request(14, -1);
                    row.pack_start(&sign, false, false, 0);
                    row.pack_start(&words(rest), true, true, 0);
                    all.pack_start(&row, false, false, 0)
                }
                None if e.translate => all.pack_start(&words(&popup::tr(a.language(), line)), false, false, 0),
                None => all.pack_start(&words(line), false, false, 0),
            }
        }
        self.page.pack_start(&all, false, false, 0);
        let line = gtk::Separator::new(Horizontal);
        line.set_widget_name("set-line");
        self.page.pack_start(&line, false, false, 0)
    }
    /// Shows the topic that is picked, or what was looked for.
    fn fill(&self) {
        let Some(a) = self.app.upgrade() else { return };
        let g = guide();
        let typed = self.q.text();
        let look = !typed.trim().is_empty();
        let at = TOPIC.with(Cell::get).min(g.topics.len());
        let picked = self.nav.row_at_index(at as i32).filter(|_| !look);
        self.nav.select_row(picked.as_ref());
        for old in self.page.children() {
            self.page.remove(&old)
        }
        let tr = |text: &str| popup::tr(a.language(), text);
        if look {
            let found = find(&typed, a.language());
            if found.is_empty() {
                self.head(&tr(NOTHING))
            }
            let mut topic = None;
            for e in found {
                if topic.replace(e.topic) != Some(e.topic) {
                    self.head(&tr(g.topics[e.topic]))
                }
                self.entry(&a, e)
            }
        } else {
            self.head(&tr(if at == 0 { TIPS } else { g.topics[at - 1] }));
            for e in &g.entries {
                if if at == 0 { e.tip } else { e.topic + 1 == at } {
                    self.entry(&a, e)
                }
            }
        }
        self.page.show_all();
        self.view.vadjustment().set_value(0.)
    }
}
impl App {
    /// Opens the guide, or closes it. `None`: whichever it isn't.
    pub(super) fn guide(self: &Rc<Self>, on: Option<bool>) {
        if let Some(p) = OPEN.with(|o| o.borrow().clone()) {
            return match on {
                Some(true) => p.d.present(),
                _ => p.d.close(),
            };
        }
        if on == Some(false) {
            return;
        }
        let w = lists::Rows::new(self, NAME, 700, 500);
        let tr = |text: &str| popup::tr(self.language(), text);
        let q = gtk::Entry::new();
        q.set_widget_name("set-find");
        q.set_placeholder_text(Some(&tr(ASK)));
        let nav = gtk::ListBox::new();
        nav.set_widget_name("set-nav");
        nav.set_activate_on_single_click(true);
        for name in std::iter::once(&TIPS).chain(&guide().topics) {
            let l = gtk::Label::new(Some(&tr(name)));
            l.set_widget_name("set-group");
            l.set_xalign(0.);
            l.set_line_wrap(true);
            nav.add(&l)
        }
        let page = gtk::Box::new(Vertical, 0);
        page.set_widget_name("guide-page");
        let view = |inside: &gtk::Widget| {
            let sc = ui::scroller();
            sc.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
            sc.add(inside);
            sc
        };
        let (left, right) = (view(nav.upcast_ref()), view(page.upcast_ref()));
        left.set_size_request(190, -1);
        let body = gtk::Box::new(Horizontal, 6);
        body.pack_start(&left, false, false, 0);
        body.pack_start(&right, true, true, 0);
        let all = gtk::Box::new(Vertical, 6);
        all.set_margin(4);
        all.pack_start(&q, false, false, 0);
        all.pack_start(&body, true, true, 0);
        w.d.content_area().pack_start(&all, true, true, 0);

        let p = Rc::new(Page { app: Rc::downgrade(self), d: w.d, q, nav, page, view: right });
        let me = Rc::downgrade(&p);
        p.q.connect_changed(move |_| {
            if let Some(p) = me.upgrade() {
                p.fill()
            }
        });
        p.q.connect_key_press_event(|q, e| {
            if e.keyval() == key::Escape && !q.text().is_empty() {
                q.set_text("");
                return Propagation::Stop;
            }
            Propagation::Proceed
        });
        let me = Rc::downgrade(&p);
        p.nav.connect_row_activated(move |_, row| {
            if let Some(p) = me.upgrade() {
                TOPIC.with(|t| t.set(row.index().max(0) as usize));
                // (an empty box shows the topic by itself)
                match p.q.text().is_empty() {
                    true => p.fill(),
                    false => p.q.set_text(""),
                }
            }
        });
        // Typing goes to the box, wherever the keyboard is.
        let me = Rc::downgrade(&p);
        p.d.connect_key_press_event(move |_, e| {
            use gtk::gdk::ModifierType as Mod;
            let held = e.state().intersects(Mod::CONTROL_MASK | Mod::MOD1_MASK | Mod::SUPER_MASK);
            let letter = e.keyval().to_unicode().is_some_and(char::is_alphanumeric);
            if let Some(p) = me.upgrade().filter(|p| letter && !held && !p.q.has_focus()) {
                p.q.grab_focus_without_selecting()
            }
            Propagation::Proceed
        });
        p.d.connect_destroy(|_| {
            OPEN.with(|o| o.take());
        });
        OPEN.with(|o| o.replace(Some(p.clone())));
        p.fill();
        p.d.show_all();
        // (the box says what it is for while the keyboard is somewhere else)
        match p.nav.selected_row() {
            Some(row) => row.grab_focus(),
            None => p.nav.grab_focus(),
        }
    }
    /// "Show me": opens it, and never closes what is open already.
    fn guide_go(self: &Rc<Self>, go: &str) {
        let shown = |i: usize| {
            if !self.windows[i].is_visible() {
                self.toggle(i)
            }
            self.windows[i].present()
        };
        if let Some(group) = go.strip_prefix("set:") {
            if let Some(i) = SETTINGS.iter().position(|g| *g == group) {
                self.cfg.borrow_mut().settings_group = i
            }
            return self.settings(Some(true));
        }
        match go {
            "about" => self.about(),
            "comments" if matches!(self.svc(), 5 | YT) => self.comments(false),
            "comments" => self.flash("COMMENTS: YOUTUBE MUSIC OR SOUNDCLOUD", 2500),
            "eq" => shown(4),
            "library" => shown(3),
            "menu" => self.menu(),
            "milkdrop" => match self.milk_window().filter(|w| w.is_visible()) {
                Some(w) => w.present(),
                None => self.milkdrop(),
            },
            "mini" if self.mini.borrow().is_none() => self.mini_mode(),
            "mylists" => self.my_lists(),
            "now" => self.lyrics(),
            "playlist" => shown(2),
            "presets" => self.milk_more(),
            "queue" => self.queue_window(),
            "services" => self.services_menu(),
            "skins" => self.skin_browser(Some(true)),
            "viz" => shown(5),
            _ => {}
        }
    }
}

#[test]
fn the_guide_is_whole_and_leads_somewhere() {
    let g = guide();
    assert_eq!(g.topics.len(), 12);
    assert!(g.entries.len() > 90, "{}", g.entries.len());
    assert!(g.entries.iter().filter(|e| e.tip).count() > 20);
    for (i, _) in g.topics.iter().enumerate() {
        assert!(g.entries.iter().any(|e| e.topic == i), "{}", g.topics[i])
    }
    for e in &g.entries {
        assert!(!e.text.is_empty() && !e.text.contains("<!--") && !e.text.contains("]("), "{}", e.name);
        assert!(e.text.matches("**").count() % 2 == 0 && e.text.matches('`').count() % 2 == 0, "{}", e.name);
        // (links are the label's own, Pango doesn't know them)
        let text = regex::Regex::new("</?a[^>]*>").unwrap().replace_all(&markup(&e.text), "").into_owned();
        gtk::pango::parse_markup(&text, '\0').unwrap_or_else(|x| panic!("{}: {x}", e.name));
        if e.translate {
            for line in e.text.lines().filter(|l| !l.is_empty()) {
                for language in 1..5 {
                    let translated = popup::tr(language, line);
                    assert_ne!(translated, line, "{}: {language}", e.name);
                    gtk::pango::parse_markup(&markup(&translated), '\0')
                        .unwrap_or_else(|x| panic!("{}: {language}: {x}", e.name));
                }
            }
        }
        match e.go.strip_prefix("set:") {
            Some(group) => assert!(group.is_empty() || SETTINGS.contains(&group), "{}: {}", e.name, e.go),
            None => assert!(e.go.is_empty() || PLACES.contains(&e.go), "{}: {}", e.name, e.go),
        }
    }
    let mut names: Vec<_> = g.entries.iter().map(|e| e.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), g.entries.len(), "two entries have the same name");
    // (the contents on GitHub)
    for t in &g.topics {
        assert!(TEXT.contains(&format!("- [{t}](#{})", t.to_lowercase().replace(' ', "-"))), "{t}")
    }
}
#[test]
fn the_guide_finds_what_people_type() {
    let first = |q: &str| find(q, 0).first().map_or("", |e| e.name);
    for (typed, wanted) in [
        ("sleep timer", "Stop by itself: sleep timer"),
        ("how do i use the equalizer", "Use the equalizer"),
        ("MilkDrop presets", "Get more MilkDrop presets"),
        ("choose two displays", "Choose two displays"),
        ("add to queue with q", "Add to queue with Q"),
        ("add to front of queue", "Add to front of queue"),
        ("alt+home", "Move a song in the queue"),
        ("selection length", "Selection length"),
        ("open share with s", "Open Share with S"),
        ("copy file path", "Copy file path"),
        ("open the playlist picker with p", "Open the playlist picker with P"),
        ("add to soranix playlist with e", "Add to the Soranix playlist with E"),
        ("mixed playlist with m", "Add to a mixed playlist with M"),
        ("up next in the playlist", "Show Up Next in the Playlist window"),
        ("show current song", "Show current song"),
        ("previous match", "Search inside a playlist"),
        ("mini mode", "Mini mode"),
        ("no sound", "No sound"),
        ("PÓRTABLE", "Take it on a USB stick (portable)"),
        ("spotify premium", "Spotify Premium"),
        ("last.fm", "Scrobble to Last.fm"),
        ("client id", "Spotify Premium"),
    ] {
        assert_eq!(first(typed), wanted, "{typed}")
    }
    for typed in ["skin", "skins", "lyrics", "download"] {
        let found = find(typed, 0);
        assert!(found.len() > 3, "{typed}");
        assert!(found[0].find[0].contains(typed.trim_end_matches('s')), "{typed}")
    }
    assert!(find("xyzzy", 0).is_empty() && find("  ", 0).is_empty());
    assert_eq!(listed("12. Go"), Some(("12.", "Go")));
    assert_eq!(listed("In Soranix. Go"), None);
}
#[test]
fn the_guide_finds_translated_menu_names() {
    let title = "Stop by itself: sleep timer";
    for language in 1..5 {
        let label = popup::tr(language, "Sleep timer");
        assert_eq!(find(&label, language).first().map(|e| e.name), Some(title), "{label}");
        let heading = popup::tr(language, title);
        assert_eq!(find(&heading, language).first().map(|e| e.name), Some(title), "{heading}");
        assert_eq!(find("sleep timer", language).first().map(|e| e.name), Some(title));

        let title = "Search inside a playlist";
        let heading = popup::tr(language, title);
        assert_ne!(heading, title);
        assert_eq!(find(&heading, language).first().map(|e| e.name), Some(title), "{heading}");

        let title = "Add to front of queue";
        let label = popup::tr(language, title);
        assert_ne!(label, title);
        assert_eq!(find(&label, language).first().map(|e| e.name), Some(title), "{label}");

        let title = "Copy file path";
        let label = popup::tr(language, title);
        assert_ne!(label, title);
        assert_eq!(find(&label, language).first().map(|e| e.name), Some(title), "{label}");
        assert_ne!(popup::tr(language, "File path copied"), "File path copied");

        let title = "Selection length";
        let label = popup::tr(language, title);
        assert_ne!(label, title);
        assert_eq!(find(&label, language).first().map(|e| e.name), Some(title), "{label}");
    }
}
/// The settings, menu items and buttons that the guide names are really called that.
#[test]
fn the_guide_uses_the_real_names() {
    let sources = [
        include_str!("settings.rs"), include_str!("popup.rs"), include_str!("controls.rs"), include_str!("library.rs"),
        include_str!("skin_browser.rs"), include_str!("lists.rs"), include_str!("import.rs"), include_str!("download.rs"),
        include_str!("items.rs"), include_str!("lyrics.rs"), include_str!("lyrics/window.rs"), include_str!("now.rs"),
        include_str!("milk/window.rs"), include_str!("milk/more.rs"), include_str!("visual.rs"), include_str!("extras.rs"),
        include_str!("jingle.rs"), include_str!("integration.rs"), include_str!("social.rs"), include_str!("classic.rs"),
        include_str!("about.rs"), include_str!("soloist.rs"), include_str!("kept.rs"), include_str!("logo.rs"),
        include_str!("mod.rs"), include_str!("ui.rs"), include_str!("now_button.rs"), include_str!("equalizer.rs"),
        include_str!("ym_login.rs"), include_str!("ym_wave.rs"), include_str!("yt_thumbs.rs"), include_str!("crash.rs"),
        include_str!("spotify.rs"), include_str!("make_list.rs"), include_str!("lyrics/customize.rs"),
    ];
    let code = sources.concat().to_lowercase().replace('…', "...");
    // Not a name of anything, or of something on a web page.
    let own = ["show me", "create app", "web api", "user management", "arrow down", "spotify free", "radio", "local"];
    let mut wrong = vec![];
    for e in &guide().entries {
        for name in e.text.split("**").skip(1).step_by(2) {
            let name = name.to_lowercase().replace('…', "...");
            if !own.contains(&name.as_str()) && !code.contains(&name) {
                wrong.push(format!("{}: {name}", e.name))
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}")
}
