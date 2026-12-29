use super::*;

fn file_action(args: &[String]) -> Option<local::Take> {
    args.iter().rev().find_map(|arg| match arg.as_str() {
        "--play" => Some(local::Take::Play),
        "--enqueue" => Some(local::Take::Append),
        _ => None,
    })
}

#[test]
fn file_manager_commands_choose_between_enqueue_and_play() {
    let action = |args: &[&str]| file_action(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>());
    assert!(action(&["--enqueue", "a folder", "ü ñ.flac"]) == Some(local::Take::Append));
    assert!(action(&["--play", "a folder"]) == Some(local::Take::Play));
    assert!(action(&["--play", "--enqueue", "a folder"]) == Some(local::Take::Append));
    assert!(action(&["music.flac", "--cmd=next"]) == None);
}
use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
};
#[cfg(target_os = "linux")]
use libappindicator::{AppIndicator, AppIndicatorStatus};
use soranix_core::api_server::{ChannelPageAsker, LocalApiManager, API_PORT};

/// A command for the player: who waits for the answer, its name, its value.
pub(super) type Order = (Option<u64>, String, Option<Value>);
pub(super) type Orders = tokio::sync::mpsc::Sender<Order>;

/// Each command takes the first of its keys that no other program uses yet.
type Choice = (Code, &'static str);
const HOTKEYS: [(&str, &str, &[Choice]); 5] = [
    (
        "toggle",
        "Play / pause",
        &[
            (Code::Space, "Space"),
            (Code::KeyP, "P"),
            (Code::Home, "Home"),
        ],
    ),
    ("next", "Next", &[(Code::ArrowRight, "Right")]),
    ("prev", "Previous", &[(Code::ArrowLeft, "Left")]),
    ("up", "Volume up", &[(Code::ArrowUp, "Up")]),
    ("down", "Volume down", &[(Code::ArrowDown, "Down")]),
];
struct Keys {
    manager: GlobalHotKeyManager,
    /// The command's place in HOTKEYS, its key and the key's name.
    got: Vec<(usize, HotKey, &'static str)>,
}
pub(super) struct Desktop {
    pub orders: RefCell<Option<Orders>>,
    /// Which command each registered key belongs to; its events come from another thread.
    pressed: Arc<std::sync::Mutex<Vec<(u32, &'static str)>>>,
    /// Start again after closing.
    pub restart: Cell<bool>,
    /// A sound output that waits for the next song.
    pub sink: RefCell<Option<Option<gst::Element>>>,
    /// The song Windows was told about.
    #[cfg(windows)]
    song: RefCell<Option<[String; 3]>>,
    #[cfg(windows)]
    pub shell: RefCell<Option<win::Shell>>,
    #[cfg(windows)]
    pub inbox: RefCell<Option<win::Inbox>>,
    #[cfg(windows)]
    duck: win::Duck,
    #[cfg(target_os = "linux")]
    pub linux_inbox: RefCell<Option<linux::Inbox>>,
    #[cfg(target_os = "linux")]
    _socket_guard: RefCell<Option<linux::SocketGuard>>,
    #[cfg(target_os = "linux")]
    mpris: RefCell<Option<linux::Mpris>>,
    #[cfg(target_os = "linux")]
    tray: RefCell<Option<AppIndicator>>,
    legacy_icon: RefCell<Option<glib::Object>>,
    #[cfg(target_os = "linux")]
    watcher: Cell<bool>,
    keys: RefCell<Option<Keys>>,
    pub api: Arc<LocalApiManager>,
    ask: Arc<ChannelPageAsker>,
}
impl Desktop {
    pub fn new() -> Self {
        let ask = ChannelPageAsker::new(Duration::from_secs(5));
        let api = LocalApiManager::new(
            root(),
            env!("CARGO_PKG_VERSION"),
            API_PORT,
            ask.clone(),
            Arc::new(|s| {
                let s = s.to_owned();
                glib::idle_add_once(move || {
                    gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).set_text(&s)
                });
            }),
        );
        Self {
            orders: Default::default(),
            pressed: Default::default(),
            restart: Default::default(),
            sink: Default::default(),
            #[cfg(windows)]
            song: Default::default(),
            #[cfg(windows)]
            shell: Default::default(),
            #[cfg(windows)]
            inbox: Default::default(),
            #[cfg(windows)]
            duck: Default::default(),
            #[cfg(target_os = "linux")]
            linux_inbox: Default::default(),
            #[cfg(target_os = "linux")]
            _socket_guard: Default::default(),
            #[cfg(target_os = "linux")]
            mpris: Default::default(),
            #[cfg(target_os = "linux")]
            tray: Default::default(),
            legacy_icon: Default::default(),
            #[cfg(target_os = "linux")]
            watcher: Cell::new(false),
            keys: Default::default(),
            api,
            ask,
        }
    }
}
impl App {
    pub(super) fn connect_desktop(self: &Rc<Self>) {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<Order>(32);
        self.desktop.orders.replace(Some(tx.clone()));
        self.monitor_calls();
        let sender = tx.clone();
        self.desktop.ask.set_sender(Arc::new(move |id, cmd, value| {
            let _ = sender.try_send((Some(id), cmd, value));
        }));
        #[cfg(target_os = "linux")]
        {
            if let Some(inbox) = self.desktop.linux_inbox.take() {
                let guard = inbox.listen(tx.clone());
                self.desktop._socket_guard.replace(Some(guard));
            }
            self.desktop
                .mpris
                .replace(linux::Mpris::start(tx.clone()));
        }
        #[cfg(windows)]
        {
            let tips = ["Previous", "Play", "Pause", "Stop", "Next"]
                .map(|t| popup::tr(self.language(), t));
            self.desktop
                .shell
                .replace(win::Shell::new(self, tx.clone(), tips.into()));
            if let Some(inbox) = self.desktop.inbox.take() {
                inbox.listen(tx.clone())
            }
            if self.cfg.borrow().spotify_links {
                // The Spotify app takes them back each time it starts.
                let _ = win::spotify_links(true);
            }
        }
        let pressed = self.desktop.pressed.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state() != HotKeyState::Pressed {
                return;
            }
            let command = pressed.lock().ok().and_then(|p| {
                p.iter()
                    .find(|(id, _)| *id == event.id())
                    .map(|(_, command)| *command)
            });
            if let Some(command) = command {
                let _ = tx.try_send((None, command.into(), None));
            }
        }));
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            while let Some((id, cmd, value)) = rx.recv().await {
                let Some(a) = weak.upgrade() else { break };
                let reply = a.command(&cmd, value);
                if let Some(id) = id {
                    a.desktop.ask.answer(id, reply);
                }
            }
        });
        let api = self.desktop.api.clone();
        self.services.rt.spawn(async move {
            api.start_if_enabled().await;
        });
        self.watch_tray();
        self.watch_copies();
        self.restore_output();
        if self.cfg.borrow().hotkeys {
            self.set_keys(true, true)
        }
    }
    /// Files, links and commands, from this copy's command line or from a later one.
    pub(super) fn open_args(self: &Rc<Self>, args: &[String]) -> bool {
        if let Some(link) = args.iter().find(|a| a.starts_with(sc_login::LINKS)) {
            self.sc_came_back(link);
            return true;
        }
        if let Some(cmd) = args.iter().find_map(|a| a.strip_prefix("--cmd=")) {
            if matches!(cmd, "toggle" | "next" | "prev") {
                self.command(cmd, None);
                return true;
            }
        }
        let action = file_action(args);
        if action.is_none() {
            if let Some(t) = args.iter().find_map(|a| links::parse(a)) {
                self.play_link(t);
                return true;
            }
        }
        let files: Vec<PathBuf> = args
            .iter()
            .filter(|a| !a.starts_with("--"))
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .collect();
        if files.is_empty() {
            if action.is_some() {
                self.status(&popup::tr(self.language(), "No supported audio files selected"));
                return true;
            }
            return false;
        }
        if action.is_none() && matches!(&files[..], [one] if import::is_list(one)) {
            self.import_list(files.first().map(PathBuf::as_path));
            return true;
        }
        self.take_local(files, action.unwrap_or(local::Take::Play));
        true
    }
    /// Offer to play a music link that was copied in another program.
    fn watch_copies(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        #[cfg(windows)]
        {
            if self.desktop.shell.borrow().as_ref().is_some_and(|s| s.clipboard_events) {
                return;
            }
            let last = Cell::new(win::copies());
            glib::timeout_add_seconds_local(1, move || {
                let Some(a) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if last.replace(win::copies()) != last.get() && a.cfg.borrow().link_copy {
                    a.copied()
                }
                glib::ControlFlow::Continue
            });
        }
        #[cfg(not(windows))]
        gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).connect_owner_change(move |_, _| {
            if let Some(a) = weak.upgrade().filter(|a| a.cfg.borrow().link_copy) {
                a.copied()
            }
        });
    }
    pub(super) fn copied(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).request_text(move |_, text| {
            let Some(text) = text.map(str::trim).filter(|t| t.len() <= 500) else {
                return;
            };
            if controls::copied_here(text) {
                return;
            }
            let (Some(a), Some(t)) = (weak.upgrade(), links::parse(text)) else {
                return;
            };
            let b = Rc::downgrade(&a);
            a.corner(
                "Play in Soranix?",
                &format!("{} copied - click here to play it", t.label()),
                8,
                Some(Rc::new(move || {
                    if let Some(a) = b.upgrade() {
                        a.play_link(t.clone())
                    }
                })),
            );
        });
    }
    /// What the system shows of the song: its name, its progress, the media keys' display.
    /// Runs four times a second while something plays, so it only passes on what changed.
    pub(super) fn tell_system(&self) {
        #[cfg(target_os = "linux")]
        {
            if let Some(mpris) = self.desktop.mpris.borrow().as_ref() {
                let p = self.p.borrow();
                let (at, len) = p.time();
                let cover = self.now.raw.borrow();
                mpris.update(
                    p.shown(),
                    cover.as_deref(),
                    p.state(),
                    at,
                    len,
                    p.vol,
                    p.queue.shuffle,
                    p.queue.repeat,
                    p.queue.one,
                );
            }
        }
        #[cfg(windows)]
        {
            let shell = self.desktop.shell.borrow();
            let Some(shell) = shell.as_ref() else { return };
            let p = self.p.borrow();
            let now = p.shown();
            let key = now.map(|t| [t.title.clone(), t.artist.clone(), t.album.clone()]);
            if *self.desktop.song.borrow() != key {
                shell.song(now);
                if let Some(picture) = self.now.raw.borrow().as_ref() {
                    shell.cover(picture)
                }
                self.desktop.song.replace(key);
            }
            let (at, len) = p.time();
            let state = p.state();
            shell.state(state, at / 1_000_000, len / 1_000_000);
            shell.taskbar(
                (self.cfg.borrow().taskbar && state != State::Null && len > 0)
                    .then(|| (at as f64 / len as f64, state == State::Paused)),
            );
        }
    }
    /// How much quieter the music gets while someone talks in a voice chat app, in percent.
    pub(super) fn set_duck(&self, percent: u8) {
        self.cfg.borrow_mut().duck = percent;
        #[cfg(windows)]
        if let Some(orders) = self.desktop.orders.borrow().as_ref() {
            self.desktop.duck.set(percent, orders)
        }
        if percent == 0 {
            let mut p = self.p.borrow_mut();
            p.attenuation = 1.;
            p.apply()
        }
        let text = match percent {
            0 => "VOICE CHAT DUCKING: OFF".into(),
            100 => "VOICE CHAT: MUSIC SILENT WHILE SOMEONE TALKS".into(),
            n => format!("VOICE CHAT: MUSIC {n}% QUIETER WHILE SOMEONE TALKS"),
        };
        self.flash(&text, 2500);
    }
    pub(super) fn api_op(self: &Rc<Self>, op: &'static str) {
        let api = self.desktop.api.clone();
        let a = self.clone();
        self.services.task(
            async move { api.handle(op).await },
            move |result| match result {
                Ok(v) if v.error == "port" => a.info(
                    "Local API",
                    "The local API could not start: another program already uses its port (8889).",
                ),
                Ok(v) if !v.error.is_empty() => {
                    a.info("Local API", "The local API could not start.")
                }
                Ok(v) => a.flash(
                    match op {
                        "copy-token" => "API TOKEN COPIED",
                        "new-token" => "NEW API TOKEN - THE OLD ONE NO LONGER WORKS",
                        "lan-on" => "LOCAL API: LAN ACCESS ON",
                        "lan-off" => "LOCAL API: THIS COMPUTER ONLY",
                        _ if op.starts_with("copy-mcp:") => {
                            "COPIED, WITH THE TOKEN: PASTE IT IN YOUR AGENT"
                        }
                        _ if v.running => "LOCAL API ON",
                        _ => "LOCAL API OFF",
                    },
                    2500,
                ),
                Err(e) => a.info("Local API", &e.to_string()),
            },
        );
    }
    fn command(self: &Rc<Self>, cmd: &str, value: Option<Value>) -> Value {
        let p = self.p.borrow();
        let state = p.state();
        let vol = p.vol;
        let (pos, len) = p.time();
        if cmd == "status" {
            let q = &p.queue;
            let reply = json!({"status": {
                "version": env!("CARGO_PKG_VERSION"),
                "ready": self.svc() != SP || self.spotify_connected(),
                "state": match state {
                    State::Playing => "playing",
                    State::Paused => "paused",
                    _ => "stopped",
                },
                "service": SHORT_NAMES
                    .get(q.current().map_or(self.svc(), |t| t.service))
                    .copied()
                    .unwrap_or("local"),
                "track": p.shown().map(|t| self.describe(t)),
                "position_ms": pos / 1_000_000,
                "duration_ms": len / 1_000_000,
                "volume": (vol * 100.).round(),
                "shuffle": q.shuffle,
                "repeat": match (q.repeat, q.one) {
                    (_, true) => "one",
                    (true, _) => "all",
                    _ => "off",
                },
            }});
            return reply;
        }
        let empty = p.queue.tracks.is_empty();
        let (none, shuffle) = (p.queue.current().is_none(), p.queue.shuffle);
        drop(p);
        match cmd {
            "open" => {
                let args = value
                    .and_then(|v| serde_json::from_value::<Vec<String>>(v).ok())
                    .unwrap_or_default();
                if file_action(&args) != Some(local::Take::Append)
                    && !args.iter().any(|a| a.starts_with("--cmd="))
                {
                    self.restore_group();
                }
                self.open_args(&args);
            }
            "raise" => self.restore_group(),
            "quit" => self.exit(),
            "duck" => {
                let mut p = self.p.borrow_mut();
                p.attenuation = value.and_then(|v| v.as_f64()).unwrap_or(1.).clamp(0., 1.);
                p.apply()
            }
            "cover" => {
                use base64::Engine;
                let raw = self.now.raw.borrow();
                let picture = raw.as_ref().filter(|_| !none);
                return json!({"cover": picture.map(|b| {
                    base64::engine::general_purpose::STANDARD.encode(b)
                })});
            }
            "seek" => {
                if none {
                    return json!({"error":"nothing_to_play"});
                }
                if let Some(ms) = value.and_then(|v| v.as_f64()).filter(|_| len > 0) {
                    self.seek_to(ms * 1e6 / len as f64)
                }
            }
            "shuffle" => {
                let on = value.and_then(|v| v.as_bool()).unwrap_or(!shuffle);
                if on != shuffle {
                    self.set_shuffle(on)
                }
            }
            "repeat" => {
                let how = value.as_ref().and_then(|v| v.as_str()).unwrap_or("off");
                let q = &mut self.p.borrow_mut().queue;
                (q.repeat, q.one) = (how != "off", how == "one");
                self.views[0].queue_draw()
            }
            "up" => self.set_volume(vol + 0.05),
            "down" => self.set_volume(vol - 0.05),
            "volume" => {
                if let Some(v) = value.and_then(|v| v.as_f64()) {
                    self.set_volume(v / 100.)
                } else {
                    return json!({"error":"bad_volume"});
                }
            }
            // (the player's own button: it also stops Spotify Connect and other programs)
            "stop" => self.transport(3),
            "pause" => {
                if state == State::Playing {
                    self.pause()
                }
            }
            "play" if state == State::Playing => (),
            "toggle" if state == State::Playing => self.pause(),
            "toggle" | "play" if empty => return json!({"error":"nothing_to_play"}),
            "toggle" | "play" if none => self.play_row(0, true),
            "prev" | "next" if none => return json!({"error":"nothing_to_play"}),
            "toggle" | "play" => self.transport(1),
            "prev" => self.transport(0),
            "next" => self.transport(4),
            _ => return json!({"error":"unsupported"}),
        }
        json!({})
    }
    /// The song for the local API.
    fn describe(&self, t: &Track) -> Value {
        let radio = matches!(t.service, 3 | 4);
        let public = t.cover.starts_with("http") && !matches!(t.service, 0 | 1 | 2 | JF);
        let cover = if public {
            Some(t.cover.clone())
        } else {
            // The service wants a login for it, or it is inside the file: ask the API for it.
            let api = self.desktop.api.state();
            self.now
                .raw
                .borrow()
                .is_some()
                .then(|| format!("{}/cover", if api.lan { api.lan_url } else { api.url }))
        };
        json!({
            "uri": if t.service == 0 { nameless(t.uri.as_str()) } else { t.id.clone() },
            "title": t.title,
            "artists": t.artist.split(", ").filter(|a| !a.is_empty()).collect::<Vec<_>>(),
            "album": t.album,
            "type": if radio { "Live radio" } else { "Song" },
            "link": controls::page_of(t),
            "cover": cover,
        })
    }
    pub(super) fn set_keys(&self, on: bool, quiet: bool) {
        self.cfg.borrow_mut().hotkeys = false;
        if let Ok(mut p) = self.desktop.pressed.lock() {
            p.clear()
        }
        if let Some(old) = self.desktop.keys.take() {
            for (_, key, _) in old.got {
                let _ = old.manager.unregister(key);
            }
        }
        if !on {
            self.flash("GLOBAL HOTKEYS OFF", 2000);
            return;
        }
        #[cfg(target_os = "linux")]
        if std::env::var_os("DISPLAY").is_none() {
            self.info("Global hotkeys", "Requires X11");
            return;
        }
        let manager = match GlobalHotKeyManager::new() {
            Ok(m) => m,
            Err(e) => return self.info("Global hotkeys", &e.to_string()),
        };
        let mut got = vec![];
        for (i, (_, _, choices)) in HOTKEYS.iter().enumerate() {
            for (code, name) in *choices {
                let key = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), *code);
                if manager.register(key).is_ok() {
                    got.push((i, key, *name));
                    break;
                }
            }
        }
        if let Ok(mut p) = self.desktop.pressed.lock() {
            *p = got
                .iter()
                .map(|(i, k, _)| (k.id(), HOTKEYS[*i].0))
                .collect();
        }
        self.cfg.borrow_mut().hotkeys = true;
        if !quiet {
            let lines: Vec<String> = HOTKEYS
                .iter()
                .enumerate()
                .map(|(i, (_, what, _))| match got.iter().find(|g| g.0 == i) {
                    Some((_, _, key)) => format!("{what}: Ctrl+Alt+{key}"),
                    None => format!("{what}: (taken by another program)"),
                })
                .collect();
            #[cfg(target_os = "linux")]
            let extra_note = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                "\n\nNote: On Wayland, X11 global hotkeys only fire while an X11/XWayland window is focused. Media keys work everywhere via MPRIS."
            } else {
                ""
            };
            #[cfg(not(target_os = "linux"))]
            let extra_note = "";
            self.info(
                "Global hotkeys",
                &format!(
                    "Global hotkeys are on. They work even while a game or another app is in \
                     front:\n\n{}{}",
                    lines.join("\n"),
                    extra_note
                ),
            );
        }
        self.desktop.keys.replace(Some(Keys { manager, got }));
    }
    fn watch_tray(self: &Rc<Self>) {
        #[cfg(target_os = "linux")]
        {
            let weak = Rc::downgrade(self);
            let gone = weak.clone();
            gtk::gio::bus_watch_name(
                gtk::gio::BusType::Session,
                "org.kde.StatusNotifierWatcher",
                gtk::gio::BusNameWatcherFlags::NONE,
                move |_, _, _| {
                    if let Some(a) = weak.upgrade() {
                        a.desktop.watcher.set(true);
                        a.refresh_icon()
                    }
                },
                move |_, _| {
                    if let Some(a) = gone.upgrade() {
                        a.desktop.watcher.set(false);
                        a.refresh_icon();
                        if !a.icon_available() {
                            a.tray_lost()
                        }
                    }
                },
            );
        }
        self.refresh_icon();
    }
    fn tray_menu(self: &Rc<Self>) -> gtk::Menu {
        let m = popup::popup();
        for label in [
            "Show Soranix",
            "Play / Pause",
            "Previous",
            "Next",
            "Stop",
            "Restart Soranix",
            "Quit Soranix",
        ] {
            let weak = Rc::downgrade(self);
            popup::add(&m, &popup::tr(self.language(), label), move || {
                let Some(a) = weak.upgrade() else { return };
                match label {
                    "Show Soranix" => a.restore_group(),
                    "Restart Soranix" => {
                        a.desktop.restart.set(true);
                        a.exit()
                    }
                    "Quit Soranix" => a.exit(),
                    "Previous" => a.transport(0),
                    "Next" => a.transport(4),
                    "Stop" => a.transport(3),
                    _ => {
                        a.command("toggle", None);
                    }
                }
            });
        }
        m.show_all();
        m
    }
    fn refresh_icon(self: &Rc<Self>) {
        let on = self.cfg.borrow().tray;
        let d = &self.desktop;
        #[cfg(target_os = "linux")]
        let modern = {
            if on && d.watcher.get() && d.tray.borrow().is_none() {
                if std::panic::catch_unwind(|| std::sync::LazyLock::force(&libappindicator::LIB))
                    .is_ok()
                {
                    let mut i = AppIndicator::new("soranix-native", "audio-x-generic");
                    let dir = root();
                    let icon = dir.join("soranix.png");
                    if soranix_core::storage::write_private_file(
                        &icon,
                        include_bytes!("../../assets/icons/icon-64.png"),
                    )
                    .is_ok()
                    {
                        i.set_icon_theme_path(&dir.to_string_lossy());
                        i.set_icon_full("soranix", "Soranix");
                    }
                    i.set_title("Soranix");
                    i.set_menu(&mut self.tray_menu());
                    d.tray.replace(Some(i));
                }
            }
            let modern = on && d.watcher.get() && d.tray.borrow().is_some();
            if let Some(i) = d.tray.borrow_mut().as_mut() {
                i.set_status(if modern {
                    AppIndicatorStatus::Active
                } else {
                    AppIndicatorStatus::Passive
                })
            }
            modern
        };
        #[cfg(not(target_os = "linux"))]
        let modern = false;
        let legacy = on
            && !modern
            && gtk::gdk::Display::default().is_some_and(|d| {
                let name = d.type_().name();
                name.contains("X11") || name.contains("Win32")
            });
        if legacy && d.legacy_icon.borrow().is_none() {
            if let Some(pix) = skin::icon() {
                // GtkStatusIcon was omitted from gtk-rs. Register its GTK3 type on
                // the GTK main thread and use GObject properties and signals.
                let ty: glib::Type =
                    unsafe { glib::translate::from_glib(gtk::ffi::gtk_status_icon_get_type()) };
                let icon = glib::Object::builder_with_type(ty)
                    .property("pixbuf", pix)
                    .property("title", "Soranix")
                    .property("tooltip-text", "Soranix")
                    .build();
                let weak = Rc::downgrade(self);
                icon.connect_local("activate", false, move |_| {
                    if let Some(a) = weak.upgrade() {
                        let main = &a.windows[0];
                        let small = main
                            .window()
                            .is_some_and(|w| w.state().contains(gtk::gdk::WindowState::ICONIFIED));
                        if main.is_visible() && !small {
                            a.background()
                        } else {
                            a.restore_group()
                        }
                    }
                    None
                });
                let menu = self.tray_menu();
                icon.connect_local("popup-menu", false, move |args| {
                    menu.popup_easy(
                        args[1].get::<u32>().unwrap_or(3),
                        args[2].get::<u32>().unwrap_or_default(),
                    );
                    None
                });
                let weak = Rc::downgrade(self);
                icon.connect_notify_local(Some("embedded"), move |i, _| {
                    if !i.property::<bool>("embedded") {
                        if let Some(a) = weak.upgrade() {
                            #[cfg(target_os = "linux")]
                            let has_watcher = a.desktop.watcher.get();
                            #[cfg(not(target_os = "linux"))]
                            let has_watcher = false;
                            if !has_watcher {
                                a.tray_lost()
                            }
                        }
                    }
                });
                d.legacy_icon.replace(Some(icon));
            }
        }
        if let Some(icon) = d.legacy_icon.borrow().as_ref() {
            icon.set_property("visible", legacy)
        }
    }
    pub(super) fn icon_available(&self) -> bool {
        #[cfg(target_os = "linux")]
        if self.desktop.watcher.get() && self.desktop.tray.borrow().is_some() {
            return true;
        }
        self.desktop
            .legacy_icon
            .borrow()
            .as_ref()
            .is_some_and(|i| i.property::<bool>("embedded"))
    }
    pub(super) fn set_tray(self: &Rc<Self>, on: bool) {
        self.cfg.borrow_mut().tray = on;
        self.refresh_icon();
    }
    pub(super) fn close_player(self: &Rc<Self>) {
        if !self.cfg.borrow().tray {
            self.exit()
        } else if self.icon_available() {
            self.background()
        } else {
            self.minimize_group()
        }
    }
}

// Reads playback roles only. Never opens the microphone or changes other apps' gains.
impl App {
    fn monitor_calls(self: &Rc<Self>) {
        #[cfg(target_os = "linux")]
        {
            let weak = Rc::downgrade(self);
            glib::timeout_add_local(Duration::from_secs(2), move || {
                let Some(a) = weak.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if a.cfg.borrow().duck != 0
                    && a.p.borrow().a.state == State::Playing
                    && !a.duck_check.replace(true)
                {
                    let b = a.clone();
                    a.services.task(tokio::task::spawn_blocking(||{
 let mut cmd = std::process::Command::new("pactl");
 cmd.args(["-f","json","list","sink-inputs"]);
 package::clean_env(&mut cmd);
 let output = cmd.output().or_else(|_| {
     let mut fallback = std::process::Command::new("/usr/bin/pactl");
     fallback.args(["-f","json","list","sink-inputs"]);
     package::clean_env(&mut fallback);
     fallback.output()
 }).ok()?;
 let rows:Value=serde_json::from_slice(&output.stdout).ok()?;
 Some(rows.as_array()?.iter().any(|v|v["properties"]["media.role"]=="phone"&&v["corked"]==false&&v["mute"]==false))
 }),move|result|{
 b.duck_check.set(false);
 let level=match result{
 Ok(Some(true))=>b.cfg.borrow().duck.min(100),
 Ok(Some(false))=>0,
 _=>{b.cfg.borrow_mut().duck=0;b.status("Call detection requires pactl and a PulseAudio-compatible server");0}
 };
 let mut p=b.p.borrow_mut();let gain=1.-f64::from(level)/100.;
 if p.attenuation!=gain{p.attenuation=gain;p.apply()}
 });
                }
                glib::ControlFlow::Continue
            });
        }
        #[cfg(windows)]
        if let Some(orders) = self.desktop.orders.borrow().as_ref() {
            self.desktop.duck.set(self.cfg.borrow().duck, orders)
        }
    }
}
/// A name for a file that is always the same but does not tell where the file is: other devices
/// may ask the local API.
fn nameless(file: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(file.as_bytes());
    let short: String = hash.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("file:{short}")
}
#[test]
fn the_api_does_not_tell_where_a_file_is() {
    let a = nameless("file:///C:/Users/somebody/Music/a.mp3");
    assert_eq!(a, nameless("file:///C:/Users/somebody/Music/a.mp3"));
    assert_ne!(a, nameless("file:///C:/Users/somebody/Music/b.mp3"));
    assert!(a.starts_with("file:") && a.len() == 21, "{a}");
}
