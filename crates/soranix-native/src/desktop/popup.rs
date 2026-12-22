use super::{about::Asked, *};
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
pub fn show(m: Menu) {
    m.show_all();
    m.popup_easy(0, gtk::current_event_time());
}
const LANG: [(&str, &str); 5] = [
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
impl App {
    /// (Safe to ask at any moment, also while the settings are being changed.)
    pub(super) fn language(&self) -> usize {
        self.cfg.try_borrow().map_or(0, |c| c.language)
    }
    pub(super) fn translate_menu(&self, m: &Menu) {
        translate(m, dict(self.language()));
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
            (1, "Up Next window"),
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
        let sizes = popup();
        let width = self.views[0].width_request();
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
        sub(&m, "Size", sizes);
        self.tick(
            &m,
            "Mini mode   (Ctrl+M)",
            self.mini.borrow().is_some(),
            |a| a.mini_mode(),
        );
        sub(&m, "Skins (classic Winamp skins)", self.skin_items());
        sub(&m, "Settings   (Ctrl+P)", self.settings_items());
        sep(&m);
        self.item(&m, "Time: elapsed / remaining", |a| {
            let on = a.p.borrow().remaining;
            a.set_time_mode(!on)
        });
        sub(&m, "Sleep timer", self.sleep_items());
        self.item(&m, "About Soranix", |a| a.about());
        sep(&m);
        self.item(&m, "Exit", |a| a.exit());
        self.translate_menu(&m);
        show(m);
    }
    pub(super) fn toggle_top(&self) {
        let on = !self.cfg.borrow().on_top;
        self.cfg.borrow_mut().on_top = on;
        for w in self.windows.iter().chain(self.now.comments.get()) {
            w.set_keep_above(on)
        }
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
        self.follow(
            &docked,
            v.width_request() - old.0,
            v.height_request() - old.1,
        );
    }
    pub fn mini_mode(&self) {
        let saved = self.mini.take();
        if let Some((visible, rolled)) = saved {
            if !rolled && self.p.borrow().shaded {
                self.shade(0);
            }
            for (w, v) in self.windows.iter().zip(visible) {
                w.set_visible(v);
            }
        } else {
            let rolled = self.p.borrow().shaded;
            self.mini.replace(Some((
                self.windows.iter().map(|w| w.is_visible()).collect(),
                rolled,
            )));
            for w in &self.windows[1..] {
                w.hide();
            }
            if !rolled {
                self.shade(0);
            }
        }
    }
    /// The O on the player's side bar: settings, skins, the time, the window and the order.
    pub(super) fn options_menu(self: &Rc<Self>) {
        let m = popup();
        let (remaining, shuffle, repeat) = {
            let p = self.p.borrow();
            (p.remaining, p.queue.shuffle, p.queue.repeat || p.queue.one)
        };
        sub(&m, "Settings   (Ctrl+P)", self.settings_items());
        sub(&m, "Skins (classic Winamp skins)", self.skin_items());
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
        let double = self.views[0].width_request() >= 550;
        self.tick(&m, "Double size   (Ctrl+D)", double, |a| a.toggle_double());
        sep(&m);
        self.tick(&m, "Repeat   (Ctrl+R)", repeat, |a| a.cycle_repeat());
        self.tick(&m, "Shuffle   (Ctrl+S)", shuffle, move |a| {
            a.set_shuffle(!shuffle)
        });
        self.translate_menu(&m);
        show(m);
    }
    pub fn skin_items(self: &Rc<Self>) -> Menu {
        let m = popup();
        let name = self.cfg.borrow().skin.clone();
        self.tick(&m, "Soranix (no skin)", name == "Soranix", |a| {
            a.change_skin("Soranix")
        });
        for &(skin, _) in SKINS {
            self.tick(&m, skin, name == skin, move |a| a.change_skin(skin));
        }
        let dir = root().join("skins");
        let mut extra = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                let file = path.file_name()?.to_str()?;
                (file.to_lowercase().ends_with(".wsz") && path.is_file()).then(|| file.to_owned())
            })
            .collect::<Vec<_>>();
        extra.sort();
        if !extra.is_empty() {
            sep(&m);
        }
        for file in extra {
            let label = file[..file.len() - 4].to_owned();
            self.tick(&m, &label, name == file, move |a| a.change_skin(&file));
        }
        sep(&m);
        add(&m, "Get skins (Winamp Skin Museum)...", || {
            catalog::open("https://skins.webamp.org/");
        });
        self.item(&m, "Load a skin file (.wsz)...", |a| a.pick_skin());
        self.item(&m, "Open skins folder", move |a| {
            if std::fs::create_dir_all(&dir).is_err()
                || !url::Url::from_directory_path(&dir).is_ok_and(|u| catalog::open(u.as_str()))
            {
                a.status("Cannot open the skins folder")
            }
        });
        if name.to_lowercase().ends_with(".wsz") {
            let label = format!("Remove \"{}\"...", &name[..name.len() - 4]);
            self.item(&m, &label, |a| a.remove_skin());
        }
        m
    }
    pub fn settings_menu(self: &Rc<Self>) {
        let m = self.settings_items();
        self.translate_menu(&m);
        show(m);
    }
    fn settings_items(self: &Rc<Self>) -> Menu {
        let m = popup();
        let cfg = self.cfg.borrow();
        let languages = popup();
        for (i, (name, _)) in LANG.iter().enumerate() {
            self.tick(&languages, name, cfg.language == i, move |a| {
                a.cfg.borrow_mut().language = i
            });
        }
        sub(
            &m,
            &format!("Language: {}", LANG[cfg.language.min(4)].0),
            languages,
        );
        let svc = popup();
        for i in ORDER {
            if cfg.allowed.is_empty() || cfg.allowed.contains(&i) {
                self.tick(&svc, NAMES[i], self.svc() == i, move |a| a.service(i));
            }
        }
        sep(&svc);
        self.item(&svc, "Music services...", |a| a.choose(true));
        sub(&m, &format!("Music service: {}", NAMES[self.svc()]), svc);
        sub(&m, "Favorites", self.favorites_menu());
        self.item(&m, "Discord activity...", |a| {
            a.discord_settings();
        });
        sub(&m, "Last.fm", self.lastfm_menu());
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
                "Spotify Premium (your Client ID)",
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
                &m,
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
            unavailable(&m, "Spotify mode: Premium (Client ID)");
        }
        unavailable(&m, "Spotify web session");
        unavailable(&m, "Hardware acceleration: off (native Cairo)");
        sep(&m);
        self.tick(
            &m,
            "Close to tray (X keeps Soranix playing; right-click its icon to quit)",
            cfg.tray,
            |a| {
                let enable = !a.cfg.borrow().tray;
                a.set_tray(enable)
            },
        );
        #[cfg(target_os = "linux")]
        self.tick(
            &m,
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
                unavailable(&m, label)
            } else {
                self.tick(&m, label, win::starts_with_windows(), |a| {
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
            &m,
            "Links (play Spotify, YouTube Music and SoundCloud links)",
            links,
        );
        self.tick(&m, "Always on top", cfg.on_top, |a| a.toggle_top());
        self.tick(
            &m,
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
            &m,
            "Song popup (cover and name in the screen corner when the song changes)",
            cfg.notify,
            |a| {
                let mut c = a.cfg.borrow_mut();
                c.notify = !c.notify;
            },
        );
        self.tick(
            &m,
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
        self.item(
            &m,
            &format!("Sound output: {}…", outputs::label(&cfg.sink)),
            |a| a.output_menu(),
        );
        self.jingle_menu(&m);
        self.tick(
            &m,
            "Global hotkeys (Ctrl+Alt+Space, Ctrl+Alt+arrows), also in games",
            cfg.hotkeys,
            |a| {
                let enable = !a.cfg.borrow().hotkeys;
                a.set_keys(enable, false)
            },
        );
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
        sub(&m, "Local API (for scripts and home automation)", api);
        sep(&m);
        self.tick(&m, "Song covers in the library lists", cfg.covers, |a| {
            let mut c = a.cfg.borrow_mut();
            c.covers = !c.covers;
            drop(c);
            a.lib.refresh_covers();
        });
        self.tick(
            &m,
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
        self.tick(
            &m,
            "Soranix's logo on skins (off: the skin's own logo)",
            self.p.borrow().logo,
            |a| {
                let mut p = a.p.borrow_mut();
                p.logo = !p.logo;
                a.redraw();
            },
        );
        self.tick(&m, "Lyrics on the visualizer", cfg.overlay_lyrics, |a| {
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
            &m,
            "Comments on the visualizer",
            cfg.overlay_comments,
            |a| {
                let on = !a.cfg.borrow().overlay_comments;
                a.cfg.borrow_mut().overlay_comments = on;
                if on {
                    a.comments(true)
                } else {
                    a.comments_feed.borrow_mut().clear()
                }
            },
        );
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
            &m,
            "Lower music while someone talks (Discord, TeamSpeak...)",
            duck,
        );
        self.tick(
            &m,
            "After a searched song, play similar music",
            cfg.radio,
            |a| {
                let mut c = a.cfg.borrow_mut();
                c.radio = !c.radio;
            },
        );
        sep(&m);
        self.item(&m, "Reset windows to default (positions and sizes)", |a| {
            a.layout(false)
        });
        self.item(&m, "Reset table column widths", |a| a.reset_columns());
        self.item(&m, "Reset library sidebar width", |a| a.reset_sidebar());
        sep(&m);
        self.item(&m, "Reset everything above", |a| {
            a.layout(false);
            a.reset_columns();
            a.reset_sidebar();
        });
        sep(&m);
        self.item(&m, "Clear saved playlists and songs (cache)", |a| {
            a.clear_library_cache()
        });
        sep(&m);
        if self.spotify_connected() {
            self.item(&m, "Log out of Spotify", |a| {
                if a.confirm("Log out of Spotify in Soranix?") {
                    a.to_service(SP);
                    a.browse("Disconnect")
                }
            });
        }
        self.item(&m, "What's new in this version", |a| a.whats_new());
        self.item(
            &m,
            concat!(
                "Check for updates (you have ",
                env!("CARGO_PKG_VERSION"),
                ")"
            ),
            |a| a.updates(Asked::ByHand),
        );
        m
    }
    #[cfg(target_os = "linux")]
    fn set_autostart(&self) {
        let path = autostart();
        let result = if path.exists() {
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
            soranix_core::storage::write_private_file(
                &path,
                format!("[Desktop Entry]\nName=Soranix Native\nType=Application\nExec=\"{exe}\"\n")
                    .as_bytes(),
            )
            .map_err(std::io::Error::other)
        };
        if result.is_err() {
            self.status("Could not change startup settings");
        }
    }
}
#[cfg(target_os = "linux")]
fn autostart() -> PathBuf {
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
    fn reset_columns(&self) {
        for (c, width) in self
            .lib
            .table
            .tree
            .columns()
            .iter()
            .zip([72, 110, 112, 110, 65])
        {
            c.set_fixed_width(width);
        }
    }
    fn reset_sidebar(&self) {
        self.resize_panel(3, self.library_width, self.views[3].height_request());
    }
    fn clear_library_cache(&self) {
        if self.confirm(
            "Clear cached results and recent songs? Your files and favorites will be kept.",
        ) {
            self.lib.clear_cache();
            lyrics::forget_found();
            self.services.covers.clear();
            for svc in 0..NAMES.len() {
                self.services.lists.forget(svc);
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
}
