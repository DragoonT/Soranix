use super::*;
use gtk::{FileChooserAction as FileAction, ResponseType as Response};

/// Ask for a file: to open, or to save under a name.
pub(super) fn pick(parent: &gtk::Window, title: &str, save_as: Option<&str>) -> Option<PathBuf> {
    let save = save_as.is_some();
    let dialog = gtk::FileChooserDialog::new(
        Some(title),
        Some(parent),
        if save {
            FileAction::Save
        } else {
            FileAction::Open
        },
    );
    dialog.set_do_overwrite_confirmation(save);
    if let Some(name) = save_as {
        dialog.set_current_name(name)
    }
    dialog.add_buttons(&[
        ("Cancel", Response::Cancel),
        (if save { "Save" } else { "Open" }, Response::Accept),
    ]);
    let result = if dialog.run() == Response::Accept {
        dialog.filename()
    } else {
        None
    };
    dialog.close();
    result
}
/// The player's look for a message box.
pub(super) fn dress(d: &gtk::MessageDialog) {
    d.set_widget_name("native");
    classic_responses(d.upcast_ref());
    if let Some(row) = d
        .widget_for_response(Response::Close)
        .or_else(|| d.widget_for_response(Response::No))
        .and_then(|b| b.parent())
    {
        // (GTK glues the buttons of a message box together)
        row.style_context().remove_class("linked");
        row.set_margin(8);
        if let Some(row) = row.downcast_ref::<gtk::ButtonBox>() {
            row.set_layout(gtk::ButtonBoxStyle::End);
            row.set_spacing(6);
        }
    }
}
impl App {
    pub fn info(&self, title: &str, text: &str) {
        let d = gtk::MessageDialog::new(
            Some(self.front()),
            gtk::DialogFlags::MODAL,
            gtk::MessageType::Info,
            gtk::ButtonsType::Close,
            text,
        );
        d.set_title(title);
        dress(&d);
        d.run();
        d.close()
    }
    pub fn confirm(&self, text: &str) -> bool {
        let d = gtk::MessageDialog::new(
            Some(self.front()),
            gtk::DialogFlags::MODAL,
            gtk::MessageType::Question,
            gtk::ButtonsType::YesNo,
            text,
        );
        d.set_title("Soranix");
        dress(&d);
        let yes = d.run() == Response::Yes;
        d.hide();
        d.close();
        yes
    }
    pub fn prompt(&self, title: &str, fields: &[&str], cert: bool) -> Option<Vec<Value>> {
        self.prompt_with_values(title, fields, cert, &[])
    }
    pub(super) fn prompt_with_values(
        &self,
        title: &str,
        fields: &[&str],
        cert: bool,
        values: &[&str],
    ) -> Option<Vec<Value>> {
        self.ask(title, "", fields, cert, values)
    }
    /// A small form, with `about` above its boxes.
    pub(super) fn ask(
        &self,
        title: &str,
        about: &str,
        fields: &[&str],
        cert: bool,
        values: &[&str],
    ) -> Option<Vec<Value>> {
        let d = gtk::Dialog::with_buttons(
            Some(title),
            Some(self.front()),
            gtk::DialogFlags::MODAL,
            &[("Cancel", Response::Cancel), ("Continue", Response::Accept)],
        );
        let body = d.content_area();
        body.set_border_width(14);
        body.set_spacing(7);
        if !about.is_empty() {
            let text = gtk::Label::new(Some(about));
            text.set_line_wrap(true);
            text.set_max_width_chars(60);
            text.set_xalign(0.);
            text.set_selectable(true);
            body.add(&text);
        }
        let mut entries = vec![];
        for name in fields {
            let e = gtk::Entry::new();
            e.set_width_chars(46);
            if let Some(text) = values.get(entries.len()) {
                e.set_text(text)
            }
            e.set_placeholder_text(Some(name));
            e.set_visibility(!matches!(
                *name,
                "Password" | "Plex token" | "OAuth token" | "API key" | "API secret"
            ));
            e.set_activates_default(true);
            if fields.len() > 1 {
                // (the text inside a box is gone once something is in it)
                let label = gtk::Label::new(Some(name));
                label.set_xalign(0.);
                body.add(&label);
            }
            body.add(&e);
            entries.push(e)
        }
        let file = gtk::FileChooserButton::new("Trusted PEM certificate", FileAction::Open);
        if cert {
            body.add(&gtk::Label::new(Some(
                "Optional trusted certificate for this HTTPS server",
            )));
            body.add(&file)
        }
        d.set_widget_name("native");
        classic_responses(&d);
        d.set_default_response(Response::Accept);
        d.show_all();
        let ok = d.run() == Response::Accept;
        let mut args: Vec<_> = entries.iter().map(|e| json!(e.text().as_str())).collect();
        let path = file.filename();
        d.hide();
        d.close();
        if !ok {
            return None;
        }
        if cert {
            let pem = if let Some(path) = path {
                if !path
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= 65536)
                {
                    self.status("Choose one PEM file up to 64 KB");
                    return None;
                }
                match std::fs::read_to_string(path) {
                    Ok(p) => p,
                    Err(_) => {
                        self.status("Cannot read PEM file");
                        return None;
                    }
                }
            } else {
                String::new()
            };
            args.push(json!(pem))
        }
        Some(args)
    }
    /// Asks how to sign in to Plex. Not true: with the server's address and a token.
    fn plex_tv(self: &Rc<Self>) -> bool {
        let d = gtk::MessageDialog::new(
            Some(self.front()),
            gtk::DialogFlags::MODAL,
            gtk::MessageType::Question,
            gtk::ButtonsType::None,
            "Sign in to Plex in your browser: Soranix opens plex.tv and finds your server when \
             you're done. Or enter the server's address and a token yourself.",
        );
        d.set_title("Connect to Plex");
        d.add_button("Cancel", Response::No);
        d.add_button("Server URL & Token…", Response::Other(1));
        d.add_button("Sign in with Plex.tv", Response::Yes);
        dress(&d);
        let answer = d.run();
        d.hide();
        d.close();
        match answer {
            Response::Yes => self.plex_browser(),
            Response::Other(1) => return false,
            _ => {}
        }
        true
    }
    pub(super) fn plex_browser(self: &Rc<Self>) {
        // (asking again ends an earlier wait)
        let turn = self.sign_in.get() + 1;
        self.sign_in.set(turn);
        self.status("Opening Plex.tv sign-in in your browser...");
        let (a, s) = (self.clone(), self.services.clone());
        let ask = async move { s.dispatch(2, "startPinAuth", vec![]).await };
        self.services.task(ask, move |pin| match pin {
            Ok(pin) => {
                let page = pin["authUrl"].as_str().unwrap_or_default();
                if !catalog::open(page) {
                    a.info(
                        "Plex",
                        &format!("Open this page in your browser:\n\n{page}"),
                    )
                }
                a.flash("COMPLETE PLEX SIGN-IN IN YOUR BROWSER", 5000);
                a.status("Waiting for your sign-in at plex.tv…");
                a.plex_wait(pin, turn, 90)
            }
            Err(e) => a.info(
                "Plex",
                &format!("Could not start Plex sign-in: {}", services::explain(&e)),
            ),
        });
    }
    /// Looks every two seconds whether the sign-in is done, for three minutes.
    fn plex_wait(self: &Rc<Self>, pin: Value, turn: u32, left: u32) {
        if self.sign_in.get() != turn {
            return;
        }
        if left == 0 {
            self.status("Plex sign-in timed out. Try again.");
            return;
        }
        let (a, s) = (self.clone(), self.services.clone());
        let id = pin["pinId"].to_string();
        let args = vec![json!(id.trim_matches('"')), pin["clientId"].clone()];
        self.services.task(
            async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                s.dispatch(2, "pollPinAuth", args).await
            },
            move |v| match v {
                _ if a.sign_in.get() != turn => {}
                Ok(v) if v["done"] == true => {
                    let name = v["account"]["name"].as_str().unwrap_or("Plex");
                    a.flash(&format!("PLEX CONNECTED AS {}", name.to_uppercase()), 3000);
                    if a.svc() == 2 {
                        a.service(2)
                    }
                }
                Ok(_) => a.plex_wait(pin, turn, left - 1),
                Err(e) => a.info(
                    "Plex",
                    &format!("Could not connect: {}", services::explain(&e)),
                ),
            },
        );
    }
    pub fn login(self: &Rc<Self>) {
        let svc = self.svc();
        if matches!(svc, YT | SP) {
            self.connect_catalog();
            return;
        }
        if svc != 2 || !self.plex_tv() {
            self.connect_form()
        }
    }
    /// The form for a server's address and a login.
    pub(super) fn connect_form(self: &Rc<Self>) {
        let svc = self.svc();
        let fields: &[&str] = match svc {
            1 | JF => &["Server URL", "Username", "Password"],
            2 => &["Server URL", "Plex token"],
            5 => &["OAuth token"],
            6 => &["Email", "Password"],
            _ => return,
        };
        // The address and the name from the last time are filled in, never a password.
        let known = self.cfg.borrow().logins.get(&svc).cloned();
        let known = known.unwrap_or_default();
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        if let Some(args) = self.prompt_with_values(
            &if vault::PERSISTENT {
                format!("Connect to {}", NAMES[svc])
            } else {
                format!("Connect to {} · This session", NAMES[svc])
            },
            fields,
            svc == 1,
            &known,
        ) {
            if matches!(svc, 1 | 2 | JF)
                && args[0]
                    .as_str()
                    .is_some_and(|s| s.to_lowercase().starts_with("http://"))
                && !self.confirm("This server uses unencrypted HTTP. Continue?")
            {
                return;
            }
            let named = fields
                .iter()
                .zip(&args)
                .filter(|(f, _)| matches!(**f, "Server URL" | "Username" | "Email"));
            let named: Vec<String> = named
                .filter_map(|(_, v)| v.as_str().map(|s| s.trim().to_owned()))
                .collect();
            self.cfg.borrow_mut().logins.insert(svc, named);
            self.remote("setLogin", args, "Connecting…", false)
        }
    }
    pub fn open_stream(self: &Rc<Self>) {
        if let Some(v) = self.prompt("Open stream", &["Direct HTTP or HTTPS audio URL"], false) {
            if let Some(t) = Track::stream(v[0].as_str().unwrap_or("")) {
                self.replace(vec![t], None)
            } else {
                self.status("Invalid stream address")
            }
        }
    }
    pub fn save_list(self: &Rc<Self>) {
        let tracks = self.p.borrow().list().tracks.clone();
        if tracks.is_empty() {
            self.status("The playlist is empty");
            return;
        }
        if tracks.iter().any(|t| t.uri.scheme() != "file") {
            if let Some(input) = self.prompt("Save mixed playlist", &["Playlist name"], false) {
                let name = input[0].as_str().unwrap_or("").trim().to_string();
                if name.is_empty() {
                    return;
                }
                let name = self.new_mix(&name, &tracks);
                self.status(&format!("Saved mixed playlist: {name}"));
            }
            return;
        }
        let Some(path) = pick(
            &self.windows[2],
            "Save local playlist (.m3u8)",
            Some("playlist.m3u8"),
        ) else {
            return;
        };
        let mut lines = String::from("#EXTM3U\n");
        for t in &tracks {
            let secs = if t.dur == 0 {
                -1
            } else {
                (t.dur / 1000) as i64
            };
            let name = t.label().replace(['\r', '\n'], " ");
            lines.push_str(&format!("#EXTINF:{secs},{name}\n{}\n", t.uri));
        }
        if std::fs::write(path, lines).is_err() {
            self.status("Could not save playlist")
        } else {
            self.status("Playlist saved")
        }
    }
    pub fn open_list(self: &Rc<Self>) {
        let Some(path) = pick(&self.windows[2], "Open local playlist", None) else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.status("Cannot read playlist");
            return;
        };
        let lines = local::text_of(&bytes);
        let rows = lines
            .lines()
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
            .filter_map(|s| {
                let f = if s.starts_with("file:") {
                    url::Url::parse(s).ok()?.to_file_path().ok()?
                } else {
                    path.parent()?.join(s)
                };
                if f.is_file() {
                    Track::file(&f)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        if rows.is_empty() {
            self.status("No local tracks found");
            return;
        }
        self.replace(rows, None)
    }
    /// Take the skin that is worn out of the skins folder.
    pub(super) fn remove_skin(&self) {
        let file = self.cfg.borrow().skin.clone();
        let name = file.strip_suffix(".wsz").unwrap_or(&file);
        if !self.confirm(&format!(
            "Remove the skin \"{name}\" from Soranix's skins folder?"
        )) {
            return;
        }
        self.change_skin("Soranix");
        match std::fs::remove_file(root().join("skins").join(&file)) {
            Ok(()) => self.flash("SKIN REMOVED", 1500),
            Err(_) => self.status("Cannot remove this skin's file"),
        }
    }
    pub(super) fn change_skin(&self, name: &str) {
        let framed = !self.cfg.borrow().plain_frames;
        match skin::wear(name, framed) {
            Ok(art) => {
                let regions = skin::load_regions(name);
                {
                    let mut p = self.p.borrow_mut();
                    p.classic = name == "Soranix";
                    p.art = art;
                    p.look += 1;
                    p.regions = regions;
                }
                self.cfg.borrow_mut().skin = name.to_owned();
                self.theme()
            }
            Err(msg) => self.status(&msg),
        }
    }
    pub fn skins_menu(self: &Rc<Self>) {
        popup::show(self.skin_items());
    }
    pub fn pick_skin(self: &Rc<Self>) {
        if let Some(path) = pick(&self.windows[0], "Import Winamp skin", None) {
            self.import_skin(&path);
        }
    }
    pub fn startup_file(self: &Rc<Self>) {
        if let Some(path) = pick(&self.windows[0], "Pick a startup sound", None) {
            self.use_jingle(&path)
        }
    }
    /// The window a message or a question belongs to: the one that is used, or the player.
    pub(super) fn front(&self) -> &gtk::Window {
        let used = self
            .windows
            .iter()
            .find(|w| w.is_active() && w.is_visible());
        used.unwrap_or(&self.windows[0])
    }
    pub fn import_skin(&self, path: &Path) {
        let a = self;
        let dir = root().join("skins");
        let result = (|| -> Result<(), String> {
            if !path
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 20_000_000)
            {
                return Err("Choose a skin up to 20 MB".into());
            }
            let bytes = std::fs::read(&path).map_err(|_| "Cannot read skin")?;
            skin(&bytes)?;
            let name = format!(
                "{}.wsz",
                path.file_stem().unwrap_or_default().to_string_lossy()
            );
            std::fs::create_dir_all(&dir).map_err(|_| "Cannot create skin folder")?;
            let stem = name.trim_end_matches(".wsz");
            let name = (1..10000)
                .map(|i| {
                    if i == 1 {
                        name.clone()
                    } else {
                        format!("{stem} ({i}).wsz")
                    }
                })
                .find(|n| {
                    dir.join(n)
                        .symlink_metadata()
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                })
                .ok_or("Choose a different skin name")?;
            soranix_core::storage::write_private_file(&dir.join(&name), &bytes)
                .map_err(|_| "Unable to save skin")?;
            a.change_skin(&name);
            Ok(())
        })();
        if let Err(msg) = result {
            a.status(&msg)
        }
    }
    pub fn presets(self: &Rc<Self>) {
        let m = popup::popup();
        let now = self.p.borrow().gains;
        let entry = |m: &gtk::Menu, name: &str, bands: &[f64], pre: Option<f64>| {
            let same = bands
                .iter()
                .zip(&now[1..])
                .all(|(a, b)| (a - b).abs() < 0.05);
            let (label, bands) = (name.to_owned(), bands.to_vec());
            self.tick(m, name, same, move |a| {
                let mut p = a.p.borrow_mut();
                // The preamp stays where it is, unless it was saved along.
                p.gains[0] = pre.unwrap_or(p.gains[0]);
                p.gains[1..].copy_from_slice(&bands);
                p.enabled = true;
                p.apply();
                a.remember_eq(&p);
                drop(p);
                a.flash(&format!("EQ: {label}"), 1200);
                a.redraw()
            });
        };
        entry(&m, "Flat", &[0.; 10], None);
        let (winamp, more) = equalizer::PRESETS.split_at(17);
        for (name, bands) in winamp {
            entry(&m, name, bands, None)
        }
        let others = popup::popup();
        for (name, bands) in more {
            entry(&others, name, bands, None)
        }
        popup::sub(&m, "More", others);
        popup::sep(&m);
        let mine = self.cfg.borrow().my_eq.clone();
        if mine.is_empty() {
            popup::unavailable(&m, "(none of your own yet)")
        }
        for (name, gains) in &mine {
            entry(&m, name, &gains[1..], Some(gains[0]))
        }
        self.item(&m, "Save as preset...", |a| {
            let Some(v) = a.prompt("Save preset", &["Name for these settings"], false) else {
                return;
            };
            let name = v[0].as_str().unwrap_or("").trim().to_owned();
            if !name.is_empty() {
                let gains = a.p.borrow().gains;
                a.cfg.borrow_mut().my_eq.insert(name.clone(), gains);
                a.flash(&format!("EQ PRESET SAVED: {name}"), 1500)
            }
        });
        if !mine.is_empty() {
            let gone = popup::popup();
            for name in mine.into_keys() {
                let n = name.clone();
                self.item(&gone, &name, move |a| {
                    a.cfg.borrow_mut().my_eq.remove(&n);
                });
            }
            popup::sub(&m, "Delete one of yours", gone);
        }
        self.translate_menu(&m);
        popup::show(m)
    }
    pub fn song_layout(self: &Rc<Self>, f: &gtk::Fixed) {
        f.set_widget_name("now-panel");
        self.build_now(f);
        let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        self.lyrics_text.set_line_wrap(true);
        self.lyrics_text
            .set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
        self.lyrics_text.set_max_width_chars(1);
        self.lyrics_text.set_selectable(true);
        self.lyrics_text.set_justify(gtk::Justification::Center);
        self.lyrics_text.set_widget_name("lyrics");
        scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Automatic);
        self.timing.scroll.replace(Some(scroll.vadjustment()));
        scroll.add(&self.lyrics_text);
        put(f, &scroll, 6, 320, 468, 142);
        self.timing_controls(f);
        for (label, name, y) in [(&self.song, "song", 269), (&self.artist, "artist", 295)] {
            label.set_max_width_chars(1);
            label.set_widget_name(name);
            label.set_xalign(0.);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            if name == "song" {
                put(f, label, 9, y, 457, 24)
            } else {
                put(f, &self.artist_name(), 9, y, 457, 24)
            }
        }
    }
    pub fn lyrics(self: &Rc<Self>) {
        self.windows[6].show();
        self.windows[6].present();
        self.sync_now();

        let track = self.p.borrow().queue.current().cloned();
        if let Some(t) = track {
            self.update_song(&t);
        }
    }
    /// Get the song's picture: for the Now Playing window, the song popup, the system's media
    /// display and the local API. It doesn't wait for the lyrics.
    pub(super) fn song_cover(self: &Rc<Self>, t: &Track) {
        let id = self.play_id.get();
        let which = if t.service == 0 {
            t.uri.as_str()
        } else {
            &t.id
        };
        let key = format!("{id} {} {which} {}", t.service, t.cover);
        if self.now.cover_of.borrow().0 == key {
            if self.now.cover_of.borrow().1 && self.now.picture.borrow().is_none() {
                self.missing_cover(t.clone())
            }
            return;
        }
        self.now.cover_of.replace((key.clone(), false));
        self.now.picture.take();
        self.now.raw.take();
        self.cover.queue_draw();
        let (a, s, mut t) = (self.clone(), self.services.clone(), t.clone());
        self.services.task(
            async move {
                if t.service == 0 {
                    let Ok(file) = t.uri.to_file_path() else {
                        return (None, t);
                    };
                    return tokio::task::spawn_blocking(move || {
                        let Ok(m) = soranix_core::local_tags::read_tags(&file, true) else {
                            return (None, t);
                        };
                        t.artist = if m.artist.is_empty() {
                            m.album_artist
                        } else {
                            m.artist
                        };
                        (t.album, t.title, t.dur) = (m.album, m.title, m.dur);
                        let picture = m
                            .cover
                            .map(|c| c.data)
                            .or_else(|| std::fs::read(&m.folder_cover).ok());
                        (picture, t)
                    })
                    .await
                    .unwrap_or_else(|_| (None, Track::empty()));
                }
                let picture = if t.cover.is_empty() {
                    None
                } else {
                    s.cover(&t).await.map(|b| b.to_vec())
                };
                (picture, t)
            },
            move |(picture, t)| {
                if a.now.cover_of.borrow().0 != key {
                    return;
                }
                a.now.cover_of.borrow_mut().1 = true;
                a.set_cover(picture);
                if a.now.picture.borrow().is_none() {
                    a.missing_cover(t)
                }
            },
        );
    }
    pub(super) fn set_cover(&self, picture: Option<Vec<u8>>) {
        let small = picture.as_deref().and_then(|b| skin::decode(b, 2048));
        let raw = picture.filter(|b| small.is_some() && b.len() <= 5 * 1024 * 1024);
        #[cfg(windows)]
        if let (Some(raw), Some(shell)) = (&raw, self.desktop.shell.borrow().as_ref()) {
            shell.cover(raw)
        }
        self.now.picture.replace(small);
        self.now.raw.replace(raw);
        self.cover.queue_draw();
        self.corner_cover()
    }
    pub fn update_song(self: &Rc<Self>, track: &Track) {
        let mut t = track.clone();
        self.song.set_text(&t.title);
        self.artist
            .set_text(if t.service == YT && ytm::missing_artist(&t) {
                ""
            } else {
                &t.artist
            });
        self.song_cover(&t);
        self.set_lyrics("Loading…");
        let revision = self.timing.revision.get();
        let weak = Rc::downgrade(self);
        let id = self.play_id.get();
        let s = self.services.clone();
        let whose = track.clone();
        self.services.task(
            async move {
                let kept = lyrics::kept(&t);
                if let Ok(file) = t.uri.to_file_path() {
                    if kept.picked {
                        return (kept.text, None);
                    }
                    let (own, tags) = tokio::task::spawn_blocking(move || {
                        let tags = soranix_core::local_tags::read_tags(&file, false).ok();
                        let own = std::fs::read(file.with_extension("lrc"))
                            .ok()
                            .map(|b| local::text_of(&b))
                            .filter(|s| !s.trim().is_empty())
                            .or_else(|| tags.as_ref().map(|m| m.lyrics.clone()))
                            .unwrap_or_default();
                        (own, tags)
                    })
                    .await
                    .unwrap_or_default();
                    // None with the file: look for it by its tags.
                    let known = tags.filter(|m| !m.title.is_empty() && !m.artist.is_empty());
                    return match known.filter(|_| own.trim().is_empty()) {
                        Some(tags) => {
                            t.title = tags.title;
                            t.artist = tags.artist;
                            t.album = tags.album;
                            (lyrics::public_lyrics(&s.client, &t).await, None)
                        }
                        None => (own, None),
                    };
                }
                if !kept.text.is_empty()
                    && !(t.service == YT && (ytm::missing_artist(&t) || t.dur == 0))
                {
                    return (kept.text, None);
                }
                if matches!(t.service, YT | SP | 5) {
                    // Older bookmarks may have a play count instead of the artist.
                    let repaired = if t.service == YT && (ytm::missing_artist(&t) || t.dur == 0) {
                        ytm::enrich(std::slice::from_mut(&mut t)).await;
                        (!ytm::missing_artist(&t)).then(|| t.clone())
                    } else {
                        None
                    };
                    let text = lyrics::public_lyrics(&s.client, &t).await;
                    return (text, repaired);
                }
                if matches!(t.service, 1 | 2 | 6 | JF) {
                    // The server's own timed lyrics, then the public ones, then its plain text.
                    let own = if t.service == 6 {
                        None
                    } else {
                        s.dispatch(t.service, "lyrics", vec![json!(t.id)])
                            .await
                            .ok()
                    };
                    let own = |k: &str| {
                        let text = own.as_ref().and_then(|v| v[k].as_str());
                        text.filter(|s| !s.trim().is_empty()).map(String::from)
                    };
                    let text = match (own("syncedLyrics"), own("plainLyrics")) {
                        (Some(timed), _) => timed,
                        (None, None) => lyrics::public_lyrics(&s.client, &t).await,
                        (None, Some(plain)) => {
                            let public = lyrics::public_lyrics(&s.client, &t).await;
                            if lyrics::is_timed(&public) {
                                public
                            } else {
                                plain
                            }
                        }
                    };
                    return (text, None);
                }
                (String::new(), None)
            },
            move |(lyrics, repaired)| {
                if weak.upgrade().is_none_or(|a| a.play_id.get() != id) {
                    return;
                }
                if let Some(a) = weak.upgrade() {
                    if let Some(track) = repaired {
                        a.song.set_text(&track.title);
                        a.artist.set_text(&track.artist);
                        {
                            let mut cfg = a.cfg.borrow_mut();
                            ytm::Bookmark::repair(&mut cfg.yt_recent, &track);
                            ytm::Bookmark::repair(&mut cfg.yt_favorites, &track);
                        }
                        let mut p = a.p.borrow_mut();
                        if let Some(current) = p.queue.current_mut() {
                            if current.service == YT && current.id == track.id {
                                current.title = track.title;
                                current.artist = track.artist;
                                current.dur = track.dur;
                                current.album = track.album;
                            }
                        }
                    }
                    // (its artist is known only now)
                    if a.now.cover_of.borrow().1 && a.now.picture.borrow().is_none() {
                        let t = a.p.borrow().queue.current().cloned();
                        if let Some(t) = t {
                            a.missing_cover(t)
                        }
                    }
                    if a.timing.revision.get() == revision {
                        a.song_lyrics(&whose, &lyrics, false);
                    }
                }
            },
        )
    }
}
