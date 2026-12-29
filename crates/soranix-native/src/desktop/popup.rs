use super::*;
use gtk::{Menu, MenuItem};

pub fn popup() -> Menu {
    let m = Menu::new();
    m.set_widget_name("classic-popup");
    m
}
pub fn add(m: &Menu, label: &str, f: impl Fn() + 'static) {
    let b = MenuItem::with_label(label);
    b.connect_activate(move |_| f());
    m.append(&b);
}
pub(super) fn check(m: &Menu, label: &str, on: bool, f: impl Fn() + 'static) {
    let b = gtk::CheckMenuItem::with_label(label);
    b.set_active(on);
    b.connect_activate(move |_| f());
    m.append(&b);
}
/// Appends these. Those called "One\tother" that follow each other come into a menu "One".
pub(super) fn fill(m: &Menu, actions: super::ui::Actions) {
    let mut open: Option<(String, Menu)> = None;
    for (name, f) in actions {
        let Some((group, own)) = name.split_once('\t') else {
            open = None;
            add(m, &name, f);
            continue;
        };
        if open.as_ref().is_none_or(|o| o.0 != group) {
            let new = popup();
            sub(m, group, new.clone());
            open = Some((group.into(), new))
        }
        if let Some((_, inner)) = &open {
            add(inner, own, f)
        }
    }
}
pub(super) fn sep(m: &Menu) {
    m.append(&gtk::SeparatorMenuItem::new());
}
pub(super) fn sub(m: &Menu, label: &str, other: Menu) {
    let b = MenuItem::with_label(label);
    b.set_submenu(Some(&other));
    m.append(&b);
}
pub(super) fn unavailable(m: &Menu, label: &str) {
    let b = MenuItem::with_label(label);
    b.set_sensitive(false);
    m.append(&b);
}
/// Which entries of a song's menu come first for these songs, and in which order: play it, like
/// it, put it in a list of its service or in Soranix's own. For Spotify, YouTube Music and
/// SoundCloud.
fn best(labels: &[String], songs: &[Track]) -> Vec<usize> {
    let svc = songs.first().map_or(0, |t| t.service);
    if !matches!(svc, SP | YT | 5) || songs.iter().any(|t| t.service != svc) {
        return vec![];
    }
    let own = format!("Add to {} playlist…", NAMES[svc]);
    let wanted: [&[&str]; 4] = [
        &["Play"],
        // (without an account on YouTube Music: Soranix's own favorites)
        &["Add to Liked songs", "Remove from Liked songs", "Add to favorites", "Remove from favorites"],
        &[&own, "Add to playlist…"],
        &["Add to Soranix playlist"],
    ];
    let find = |label: &&str| labels.iter().position(|l| l == label);
    wanted.iter().filter_map(|names| names.iter().find_map(find)).collect()
}
pub(super) fn best_first(m: &Menu, songs: &[Track]) {
    let items = m.children();
    let label = |w: &gtk::Widget| w.downcast_ref::<MenuItem>().and_then(|i| i.label()).unwrap_or_default().to_string();
    let first = best(&items.iter().map(label).collect::<Vec<_>>(), songs);
    for (to, from) in first.iter().enumerate() {
        if let Some(item) = items[*from].downcast_ref::<MenuItem>() {
            m.reorder_child(item, to as i32)
        }
    }
    if first.len() > 1 {
        m.insert(&gtk::SeparatorMenuItem::new(), first.len() as i32)
    }
}
#[test]
fn a_song_menu_begins_with_what_is_used_most() {
    let of = |svc: usize, labels: &[&str]| -> Vec<String> {
        let id = if svc == SP { "1111111111111111111111" } else if svc == YT { "aaaaaaaaaaa" } else { "1" };
        let song = Track { service: svc, ..catalog::track(if svc == 5 { SP } else { svc }, if svc == 5 { "1111111111111111111111" } else { id }).unwrap() };
        let labels: Vec<String> = labels.iter().map(|l| l.to_string()).collect();
        best(&labels, &[song]).into_iter().map(|i| labels[i].clone()).collect()
    };
    let common = ["Load more", "Play", "Add to queue", "Add to Soranix playlist"];
    let with = |more: &[&'static str]| [&common[..], more].concat();
    assert_eq!(of(SP, &with(&["Add to Liked songs", "Remove from Liked songs", "Add to Spotify playlist…"])),
        ["Play", "Add to Liked songs", "Add to Spotify playlist…", "Add to Soranix playlist"]);
    assert_eq!(of(YT, &with(&["Add to Liked songs", "Thumbs down", "Add to YouTube Music playlist…", "Add to favorites"])),
        ["Play", "Add to Liked songs", "Add to YouTube Music playlist…", "Add to Soranix playlist"]);
    assert_eq!(of(5, &with(&["Remove from Liked songs", "Add to playlist…"])),
        ["Play", "Remove from Liked songs", "Add to playlist…", "Add to Soranix playlist"]);
    assert_eq!(of(YT, &with(&["Add to favorites"])), ["Play", "Add to favorites", "Add to Soranix playlist"]);
}
/// A long menu side by side, from the top down.
pub(super) fn columns(m: &Menu, wide: u32) {
    let items = m.children();
    let high = (items.len() as u32).div_ceil(wide.max(1)).max(1);
    for (i, item) in items.iter().enumerate() {
        m.remove(item);
        let (x, y) = (i as u32 / high, i as u32 % high);
        m.attach(item, x, x + 1, y, y + 1)
    }
}
pub fn show(m: Menu) {
    m.show_all();
    m.popup_easy(0, gtk::current_event_time());
}
pub(super) const LANG: [(&str, &str); 5] = [
    ("English", "{}"),
    (
        "Bahasa Melayu",
        include_str!("../../assets/locales/ms.json"),
    ),
    (
        "Português (Brasil)",
        include_str!("../../assets/locales/pt-br.json"),
    ),
    ("Русский", include_str!("../../assets/locales/ru.json")),
    ("Svenska", include_str!("../../assets/locales/sv.json")),
];
fn translate(m: &Menu, dict: &Value) {
    for item in m.children() {
        if let Ok(b) = item.downcast::<MenuItem>() {
            if let Some(label) = b.label() {
                if let Some(text) = dict[label.as_str()].as_str() {
                    b.set_label(text);
                }
            }
            if let Some(child) = b.submenu().and_then(|s| s.downcast::<Menu>().ok()) {
                translate(&child, dict);
            }
        }
    }
}
/// The dictionary of a language, read once.
fn dict(language: usize) -> &'static Value {
    static DICTS: [std::sync::OnceLock<Value>; LANG.len()] =
        [const { std::sync::OnceLock::new() }; LANG.len()];
    let i = language.min(LANG.len() - 1);
    DICTS[i].get_or_init(|| serde_json::from_str(LANG[i].1).unwrap_or_default())
}
/// The language a new Soranix starts in: the system's, when there is a translation.
pub(super) fn system_language() -> usize {
    glib::language_names()
        .first()
        .map_or(0, |name| language_of(name))
}
/// The place in `LANG` of a system's name for a language, like "pt_BR.UTF-8".
fn language_of(name: &str) -> usize {
    let name = name.split(['.', '@']).next().unwrap_or("").to_lowercase();
    let name = name.replace('_', "-");
    match (name.as_str(), name.split('-').next().unwrap_or("")) {
        ("pt-br", _) => 2,
        (_, "ms") => 1,
        (_, "ru") => 3,
        (_, "sv") => 4,
        _ => 0,
    }
}
/// A text of Soranix's own in the language picked in Settings.
pub(super) fn tr(language: usize, text: &str) -> String {
    dict(language)[text].as_str().unwrap_or(text).to_owned()
}
fn song_mnemonic_label(language: usize, action: &str) -> Option<String> {
    let key = match action {
        "Add to queue" => 'Q',
        "Add to mixed playlist…" => 'M',
        "Add to Soranix playlist" => 'E',
        "Share" => 'S',
        "Sleep timer" => 'T',
        "Add to playlist…"
        | "Add to Spotify playlist…"
        | "Add to YouTube Music playlist…"
        | "Add to Navidrome playlist…"
        | "Add to Plex playlist…"
        | "Add to SoundCloud playlist…"
        | "Add to Jellyfin playlist…" => 'P',
        _ => return None,
    };
    Some(format!("{} (_{key})", tr(language, action).replace('_', "__")))
}

#[test]
fn song_menu_mnemonics_use_the_same_keys_in_every_language() {
    for language in 0..LANG.len() {
        for (action, expected_key) in [
            ("Add to queue", 'Q'),
            ("Add to mixed playlist…", 'M'),
            ("Add to Soranix playlist", 'E'),
            ("Share", 'S'),
            ("Sleep timer", 'T'),
        ] {
            let translated = tr(language, action);
            if action == "Sleep timer" && language != 0 {
                assert_ne!(translated, action, "language {language}");
            }
            let label = song_mnemonic_label(language, action).unwrap();
            let (_, text, key) = gtk::pango::parse_markup(&label, '_').unwrap();
            assert_eq!(key, expected_key);
            assert_eq!(text, format!("{translated} ({key})"));
        }
        assert!(song_mnemonic_label(language, "Play").is_none());
    }
}

#[test]
fn service_playlist_mnemonics_use_p_with_translated_labels() {
    let service_labels = [SP, YT, 1, 2, 5, JF].map(|svc| format!("Add to {} playlist…", NAMES[svc]));
    for language in 0..LANG.len() {
        for action in std::iter::once("Add to playlist…").chain(service_labels.iter().map(String::as_str)) {
            let translated = tr(language, action);
            if language != 0 {
                assert_ne!(translated, action, "{action}, language {language}");
            }
            let label = song_mnemonic_label(language, action).unwrap();
            let (_, text, key) = gtk::pango::parse_markup(&label, '_').unwrap();
            assert_eq!(key, 'P');
            assert_eq!(text, format!("{translated} (P)"));
        }
    }
}

impl App {
    /// (Safe to ask at any moment, also while the settings are being changed.)
    pub(super) fn language(&self) -> usize {
        self.cfg.try_borrow().map_or(0, |c| c.language)
    }
    pub(super) fn translate_menu(&self, m: &Menu) {
        translate(m, dict(self.language()));
    }
    /// The menu owns the key, so it activates the same item as a click.
    pub(super) fn song_mnemonics(&self, m: &Menu) {
        self.menu_mnemonics(m, |_| true);
    }
    pub(super) fn menu_mnemonics(&self, m: &Menu, enabled: impl Fn(&str) -> bool) {
        let language = self.language();
        for item in m.children().into_iter().filter_map(|w| w.downcast::<MenuItem>().ok()) {
            let label = item.label();
            let mnemonic = label.as_deref().filter(|s| enabled(s))
                .and_then(|s| song_mnemonic_label(language, s));
            if let Some(label) = mnemonic {
                item.set_label(&label);
                item.set_use_underline(true);
            }
        }
    }
    pub(super) fn item(self: &Rc<Self>, m: &Menu, label: &str, f: impl Fn(&Rc<App>) + 'static) {
        let a = self.clone();
        add(m, label, move || f(&a));
    }
    pub(super) fn tick(
        self: &Rc<Self>,
        m: &Menu,
        label: &str,
        active: bool,
        f: impl Fn(&Rc<App>) + 'static,
    ) {
        let a = self.clone();
        check(m, label, active, move || f(&a));
    }
    pub fn menu(self: &Rc<Self>) {
        let m = popup();
        for (i, name) in [
            (3, "Library window   (L)"),
            (2, "Playlist window"),
            (5, "Visualizer window"),
            (4, "Equalizer window   (Alt+G)"),
            (6, "Now Playing window"),
        ] {
            if i == 5 {
                self.item(&m, "Queue window", |a| a.queue_window());
                self.item(&m, "My lists", |a| a.my_lists());
            }
            self.item(&m, name, move |a| {
                if i == 3 {
                    a.windows[3].present()
                } else if i == 6 && !a.windows[6].is_visible() {
                    a.lyrics()
                } else {
                    a.toggle(i)
                }
            });
            if i == 5 {
                self.item(&m, "MilkDrop window", |a| a.milkdrop());
            }
        }
        if matches!(self.svc(), 5 | YT) {
            self.item(&m, "Song comments", |a| a.comments(false));
        }
        sep(&m);
        self.item(&m, "Open file(s)...", |a| a.files(false));
        self.item(&m, "Open playlist...", |a| a.open_list());
        self.item(&m, "Save playlist...", |a| a.save_list());
        self.item(&m, "Add folder...", |a| a.files(true));
        self.tick(
            &m,
            "Discord: show what I am listening to",
            self.cfg.borrow().discord,
            |a| a.toggle_discord(),
        );
        sep(&m);
        sub(&m, "Size", self.size_items());
        self.tick(
            &m,
            "Mini mode   (Ctrl+M)",
            self.mini.borrow().is_some(),
            |a| a.mini_mode(),
        );
        self.item(&m, "Skin browser...   (Alt+S)", |a| a.skin_browser(Some(true)));
        if let Some(themes) = self.modern_themes() {
            sub(&m, "Colours of this skin", themes)
        }
        sub(&m, "Text font", self.font_items());
        self.item(&m, "Settings   (Ctrl+P)", |a| a.settings(Some(true)));
        sep(&m);
        self.item(&m, "Time: elapsed / remaining", |a| {
            let on = a.p.borrow().remaining;
            a.set_time_mode(!on)
        });
        sub(&m, "Sleep timer", self.sleep_items());
        self.item(&m, "Guide   (F1)", |a| a.guide(Some(true)));
        self.item(&m, "About Soranix", |a| a.about());
        sep(&m);
        self.item(&m, "Exit", |a| a.exit());
        self.translate_menu(&m);
        show(m);
    }
    /// How big the player is.
    pub(super) fn size_items(self: &Rc<Self>) -> Menu {
        let sizes = popup();
        let width = self.player_width();
        for (label, w) in [("Normal", 275), ("Medium", 550), ("Large", 825)] {
            self.tick(&sizes, label, width == w, move |a| {
                a.size(w);
                a.flash(&format!("SIZE: {label}"), 1200)
            });
        }
        self.item(
            &sizes,
            &format!("Custom ({}%)…", width * 100 / 275),
            |a| {
                if let Some(n) = a
                    .prompt("Player size", &["Percentage (100–500)"], false)
                    .and_then(|v| v[0].as_str()?.parse::<i32>().ok())
                {
                    a.size(n.clamp(100, 500) * 275 / 100);
                }
            },
        );
        sizes
    }
    pub(super) fn toggle_top(&self) {
        let on = !self.cfg.borrow().on_top;
        self.cfg.borrow_mut().on_top = on;
        for w in self.windows.iter().chain(self.now.comments.get()).chain(self.milk_window()).chain(self.small_window()) {
            w.set_keep_above(on)
        }
        self.milk_seen_through();
        self.views[0].queue_draw()
    }
    pub(super) fn size(&self, w: i32) {
        // A size is for the whole player: the small mode ends.
        if self.mini.borrow().is_some() {
            self.mini_mode()
        }
        if self.rolls.borrow().contains_key(&0) {
            self.shade(0);
        }
        let v = &self.views[0];
        let old = (v.width_request(), v.height_request());
        let docked = self.docked(0);
        self.resize_panel(0, w, 232);
        if self.is_modern() {
            return; // (they were moved already)
        }
        self.follow(
            &docked,
            v.width_request() - old.0,
            v.height_request() - old.1,
        );
    }
    pub fn mini_mode(&self) {
        let saved = self.mini.take();
        self.p.borrow_mut().small = saved.is_none();
        if let Some((visible, rolled)) = saved {
            let (by, stuck) = self.mini_moved();
            if !rolled && self.p.borrow().shaded {
                self.shade(0);
            } else {
                self.fit_strip()
            }
            if by != (0, 0) {
                let mut kept = self.hidden_pos.borrow_mut();
                for i in stuck {
                    let (x, y) = kept.get(&i).copied().unwrap_or_else(|| self.windows[i].position());
                    kept.insert(i, (x + by.0, y + by.1));
                }
            }
            for (w, v) in self.windows.iter().zip(visible) {
                w.set_visible(v);
            }
            self.park_small(false);
        } else {
            let rolled = self.p.borrow().shaded;
            self.mini_from.replace((self.windows[0].position(), self.stuck_to_player()));
            self.mini.replace(Some((
                self.windows.iter().map(|w| w.is_visible()).collect(),
                rolled,
            )));
            for w in &self.windows[1..] {
                w.hide();
            }
            self.park_small(true);
            if !rolled {
                self.shade(0);
            } else {
                self.fit_strip()
            }
            if self.p.borrow().mini_bar() {
                self.flash("MINI MODE  -  CTRL+M OR DOUBLE-CLICK FOR THE FULL PLAYER", 2500)
            }
        }
    }
    /// How far the player was moved in mini mode, and the windows that go there too.
    pub(super) fn mini_moved(&self) -> ((i32, i32), Vec<usize>) {
        let (from, stuck) = self.mini_from.borrow().clone();
        let at = self.windows[0].position();
        ((at.0 - from.0, at.1 - from.1), stuck)
    }
    /// The O on the player's side bar: settings, skins, the time, the window and the order.
    pub(super) fn options_menu(self: &Rc<Self>) {
        let m = popup();
        let (remaining, shuffle, repeat) = {
            let p = self.p.borrow();
            (p.remaining, p.queue.shuffle, p.queue.repeat || p.queue.one)
        };
        self.item(&m, "Settings   (Ctrl+P)", |a| a.settings(Some(true)));
        self.item(&m, "Skin browser...   (Alt+S)", |a| a.skin_browser(Some(true)));
        sep(&m);
        self.tick(&m, "Time elapsed   (Ctrl+T toggles)", !remaining, |a| {
            a.set_time_mode(false)
        });
        self.tick(&m, "Time remaining   (Ctrl+T toggles)", remaining, |a| {
            a.set_time_mode(true)
        });
        sep(&m);
        let on_top = self.cfg.borrow().on_top;
        self.tick(&m, "Always on top", on_top, |a| a.toggle_top());
        let double = self.player_width() >= 550;
        self.tick(&m, "Double size   (Ctrl+D)", double, |a| a.toggle_double());
        sep(&m);
        self.tick(&m, "Repeat   (Ctrl+R)", repeat, |a| a.cycle_repeat());
        self.tick(&m, "Shuffle   (Ctrl+S)", shuffle, move |a| {
            a.set_shuffle(!shuffle)
        });
        self.translate_menu(&m);
        show(m);
    }
    /// The text fonts, each written in itself.
    pub(super) fn font_items(self: &Rc<Self>) -> Menu {
        let m = popup();
        let now = font::text_font().map_or("Classic", |f| f.name);
        for f in &font::TEXT_FONTS {
            let item = gtk::CheckMenuItem::with_label(f.name);
            item.set_active(f.name == now);
            if let Some(label) = item.child().and_then(|l| l.downcast::<gtk::Label>().ok()) {
                let list = gtk::pango::AttrList::new();
                if f.name != "Classic" {
                    list.insert(gtk::pango::AttrFontDesc::new(&f.at(11.)))
                }
                label.set_attributes(Some(&list))
            }
            let a = self.clone();
            item.connect_activate(move |_| a.set_text_font(f.name));
            m.append(&item)
        }
        m
    }
    pub(super) fn set_text_font(self: &Rc<Self>, name: &str) {
        let f = font::choose_text_font(name);
        self.cfg.borrow_mut().text_font = f.name.into();
        self.save();
        self.theme();
        self.comments_font();
        self.redraw();
        self.flash(&format!("TEXT FONT: {}", f.name.to_uppercase()), 1800)
    }
    #[cfg(target_os = "linux")]
    pub(super) fn set_autostart(&self) {
        let path = autostart();
        let enable = !path.exists();
        let result = if !enable {
            std::fs::remove_file(path)
        } else {
            let Ok(exe) = std::env::var_os("APPIMAGE")
                .map(PathBuf::from)
                .map(Ok)
                .unwrap_or_else(std::env::current_exe)
            else {
                return;
            };
            let exe = exe.to_string_lossy();
            if exe.contains(['\n', '\r', '"', '`', '$', '\\', '%']) {
                self.status("Unsupported application path");
                return;
            }
            let tray_flag = if self.cfg.borrow().tray { " --tray" } else { "" };
            soranix_core::storage::write_private_file(
                &path,
                format!(
                    "[Desktop Entry]\n\
                     Name=Soranix\n\
                     Type=Application\n\
                     Exec=\"{exe}\"{tray_flag}\n\
                     Icon=soranix\n\
                     StartupWMClass=soranix-native\n\
                     Terminal=false\n"
                )
                .as_bytes(),
            )
            .map_err(std::io::Error::other)
        };
        match result {
            Ok(()) if enable => self.flash("SORANIX OPENS WHEN YOUR COMPUTER STARTS", 2500),
            Ok(()) => self.flash("SORANIX NO LONGER OPENS AT STARTUP", 2500),
            Err(_) => self.status("Could not change startup settings"),
        }
    }
}
#[cfg(target_os = "linux")]
pub(super) fn autostart() -> PathBuf {
    glib::user_config_dir().join("autostart/soranix-native.desktop")
}

impl App {
    pub fn update_title(&self) {
        let title = {
            let p = self.p.borrow();
            let shown = self.cfg.borrow().taskbar && p.state() != State::Null;
            match p.shown().filter(|_| shown) {
                // (the taskbar button itself shows how far it is)
                Some(t) if cfg!(windows) => format!("{} - Soranix", t.label()),
                Some(t) => {
                    let s = p.time().0 / 1_000_000_000;
                    format!("{} · {}:{:02} · Soranix", t.label(), s / 60, s % 60)
                }
                None => "Soranix".into(),
            }
        };
        if self.windows[0].title().as_deref() != Some(title.as_str()) {
            self.windows[0].set_title(&title)
        }
        self.tell_system()
    }
    pub fn notify_song(self: &Rc<Self>, t: &Track) {
        if !self.cfg.borrow().notify {
            return;
        }
        #[cfg(target_os = "linux")]
        {
            let (artist, title) = (t.artist.clone(), t.title.clone());
            glib::MainContext::default().spawn_local(async move {
                if let Ok(c) = gtk::gio::bus_get_future(gtk::gio::BusType::Session).await {
                    let args = (
                        "Soranix",
                        0u32,
                        "audio-x-generic",
                        title,
                        glib::markup_escape_text(&artist).to_string(),
                        Vec::<String>::new(),
                        std::collections::HashMap::<String, glib::Variant>::new(),
                        3500i32,
                    )
                        .to_variant();
                    let _ = c
                        .call_future(
                            Some("org.freedesktop.Notifications"),
                            "/org/freedesktop/Notifications",
                            "org.freedesktop.Notifications",
                            "Notify",
                            Some(&args),
                            None,
                            gtk::gio::DBusCallFlags::NO_AUTO_START,
                            1500,
                        )
                        .await;
                }
            });
        }
        #[cfg(not(target_os = "linux"))]
        self.corner(&t.title, &t.artist, 4, None);
    }
    pub(super) fn reset_columns(&self) {
        for (c, width) in self
            .lib
            .table
            .tree
            .columns()
            .iter()
            .zip(ui::Table::COLUMNS)
        {
            c.set_fixed_width(width);
        }
    }
    pub(super) fn reset_sidebar(&self) {
        self.resize_panel(3, self.library_width, self.views[3].height_request());
    }
    pub(super) fn clear_library_cache(&self) {
        if self.confirm(
            "Clear cached results, saved songs and recent songs? Your files and favorites will be kept.",
        ) {
            self.lib.clear_cache();
            lyrics::forget_found();
            self.services.covers.clear();
            self.services.songs.clear();
            librespot_player::clear_songs(&catalog::librespot_cache_dir());
            limit::answers().clear();
            for svc in 0..NAMES.len() {
                self.services.forget_lists(svc);
            }
            self.cfg.borrow_mut().recent.clear();
            self.cfg.borrow_mut().yt_recent.clear();
            self.cfg.borrow_mut().kept_recent.clear();
            self.status("Cache cleared");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, path::Path};
    #[test]
    fn languages_of_the_system() {
        for (name, index) in [
            ("pt_BR.UTF-8", 2),
            ("pt_PT", 0),
            ("ru_RU", 3),
            ("sv", 4),
            ("ms-MY", 1),
            ("C", 0),
        ] {
            assert_eq!(language_of(name), index, "{name}")
        }
        // (each of them has texts, in the script one expects)
        assert!(tr(3, "Settings").chars().any(|c| c > 'Ѐ'));
        assert_eq!(tr(0, "Settings"), "Settings");
    }

    #[test]
    fn desktop_labels_have_translations() {
        // Literal labels, tooltips, menu entries and calls to tr. Formatted messages and
        // names coming from the user or from a music service are outside this check.
        let calls = regex::Regex::new(concat!(
            r#"\b(?:tr|label_page|with_label|set_placeholder_text|set_tooltip_text)\(\s*(?:Some\(\s*)?(?:[^"\n,]+,\s*)?"(?P<a>(?:[^"\\]|\\.)+)""#,
            r#"|\b(?:item|tick|sub|plain_button|button)\(\s*(?:&[\w.]+,\s*)?"(?P<b>(?:[^"\\]|\\.)+)""#,
        )).unwrap();
        fn read_labels(dir: &Path, calls: &regex::Regex, keys: &mut BTreeSet<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                if entry.file_type().unwrap().is_dir() {
                    read_labels(&path, calls, keys);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let source = std::fs::read_to_string(path).unwrap();
                    for capture in calls.captures_iter(&source) {
                        let literal = capture.name("a").or_else(|| capture.name("b")).unwrap();
                        if let Ok(text) = serde_json::from_str::<String>(&format!("\"{}\"", literal.as_str())) {
                            if text.chars().any(char::is_alphabetic) {
                                keys.insert(text);
                            }
                        }
                    }
                }
            }
        }
        let mut keys = BTreeSet::new();
        read_labels(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src/desktop"), &calls, &mut keys);

        // The sidebar dispatches to actions by their original names.
        let sidebar = include_str!("library.rs").split_once("let entries: Vec<&'static str> = match svc")
            .unwrap().1.split_once("let dl_dir =").unwrap().0;
        let words = regex::Regex::new(r#""([^"\\]+)""#).unwrap();
        keys.extend(words.captures_iter(sidebar).filter(|m| &m[1] != "linux").map(|m| m[1].to_owned()));
        keys.extend(Table::HEADERS.into_iter().filter(|name| *name != "#").map(String::from));
        keys.extend(include_str!("../../assets/version-history.txt").lines()
            .filter(|line| line.chars().any(char::is_lowercase)).map(String::from));
        keys.extend([
            "Across your services", "Favorites", "Recent", "Search or paste a track link…",
            "Connect Yandex Music from the Account section to see Discover.",
            "Version history", "Make collaborative", "Stop collaborating",
            "Playlist is now collaborative.", "Playlist is no longer collaborative.",
            "Spotify refused to change this playlist's collaboration setting.",
        ].into_iter().map(String::from));
        let mut missing = Vec::new();
        for (i, (language, _)) in LANG.iter().enumerate().skip(1) {
            for key in &keys {
                if !dict(i)[key].as_str().is_some_and(|text| !text.trim().is_empty()) {
                    missing.push(format!("{language}: {key}"));
                }
            }
        }
        assert!(missing.is_empty(), "Missing desktop translations:\n{}", missing.join("\n"));
    }
}
