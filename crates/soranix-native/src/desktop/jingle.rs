//! The start-up sound: a short sound file of the user's own, played once when Soranix opens.
//! It has a player of its own, so the playlist does not notice it.
use super::*;

const KINDS: [&str; 8] = ["mp3", "wav", "ogg", "oga", "opus", "m4a", "aac", "flac"];
const MOST: u64 = 20 * 1024 * 1024;

/// Copies the picked file into the settings folder, so it still plays when the original moves.
fn keep(file: &Path, dir: &Path) -> std::result::Result<PathBuf, &'static str> {
    let kind = file.extension().and_then(|e| e.to_str()).unwrap_or("");
    let kind = kind.to_ascii_lowercase();
    if !KINDS.contains(&kind.as_str()) {
        return Err("not a sound file Soranix can play");
    }
    let size = file.metadata().map_err(|_| "cannot read that file")?.len();
    if size > MOST {
        return Err("that file is over 20 MB: pick a short sound");
    }
    let to = dir.join(format!("startup-sound.{kind}"));
    if to != file {
        std::fs::copy(file, &to).map_err(|_| "cannot copy that file")?;
    }
    Ok(to)
}
impl Settings {
    /// The name of the picked sound, or nothing.
    pub(super) fn jingle(&self) -> Option<String> {
        let file = self.startup.as_ref()?;
        if !self.startup_name.is_empty() {
            return Some(self.startup_name.clone());
        }
        Some(file.file_name()?.to_string_lossy().into_owned())
    }
}
impl App {
    pub(super) fn jingle_menu(self: &Rc<Self>, m: &gtk::Menu) {
        let (name, on) = {
            let c = self.cfg.borrow();
            (c.jingle(), !c.startup_off)
        };
        let menu = popup::popup();
        self.tick(&menu, "Off", name.is_none() || !on, |a| {
            a.cfg.borrow_mut().startup_off = true;
            a.flash("STARTUP SOUND OFF", 2000)
        });
        if let Some(n) = &name {
            self.tick(&menu, &format!("On: {n}"), on, |a| {
                a.cfg.borrow_mut().startup_off = false;
                a.flash("STARTUP SOUND ON", 2000)
            })
        }
        popup::sep(&menu);
        self.item(&menu, "Pick a sound file...", |a| a.startup_file());
        if name.is_some() {
            self.item(&menu, "Listen to it", |a| a.play_jingle());
            self.item(&menu, "Remove the sound file", |a| {
                let old = a.cfg.borrow_mut().startup.take();
                a.cfg.borrow_mut().startup_name.clear();
                // Only the copy: versions before this one kept the user's own file here.
                if let Some(f) = old.filter(|f| f.starts_with(root())) {
                    let _ = std::fs::remove_file(f);
                }
                a.flash("STARTUP SOUND REMOVED", 2000)
            });
        }
        let label = match name.filter(|_| on) {
            Some(n) => format!("Startup sound: {n}"),
            None => "Startup sound: off".into(),
        };
        popup::sub(m, &label, menu)
    }
    pub(super) fn use_jingle(self: &Rc<Self>, file: &Path) {
        match keep(file, &root()) {
            Ok(copy) => {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                {
                    let mut c = self.cfg.borrow_mut();
                    c.startup = Some(copy);
                    c.startup_name = name.to_string();
                    c.startup_off = false;
                }
                self.flash(&format!("STARTUP SOUND: {name}"), 2500);
                self.play_jingle()
            }
            Err(why) => self.flash(&format!("STARTUP SOUND: {why}"), 4000),
        }
    }
    /// At the player's volume and on the chosen sound output.
    pub(super) fn play_jingle(self: &Rc<Self>) {
        self.stop_jingle();
        let Some(file) = self.cfg.borrow().startup.clone().filter(|f| f.is_file()) else {
            return;
        };
        let Ok(uri) = url::Url::from_file_path(&file) else {
            return;
        };
        let a = self.clone();
        self.chosen_sink(move |sink| {
            let Ok(player) = gst::ElementFactory::make("playbin").build() else {
                return;
            };
            player.set_property_from_str("flags", "audio+soft-volume");
            if let Some(sink) = sink {
                player.set_property("audio-sink", sink)
            }
            let volume: f64 = a.p.borrow().a.player.property("volume");
            player.set_property("volume", volume);
            player.set_property("uri", uri.as_str());
            if player.set_state(State::Playing).is_err() {
                let _ = player.set_state(State::Null);
                return;
            }
            let bus = player.bus();
            a.jingle.replace(Some(player));
            glib::timeout_add_local(Duration::from_millis(300), move || {
                let ended = bus.as_ref().is_none_or(|b| {
                    let end = [gst::MessageType::Eos, gst::MessageType::Error];
                    b.pop_filtered(&end).is_some()
                });
                if ended || a.jingle.borrow().as_ref().and_then(|p| p.bus()) != bus {
                    if ended {
                        a.stop_jingle()
                    }
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        })
    }
    pub(super) fn stop_jingle(&self) {
        if let Some(p) = self.jingle.take() {
            let _ = p.set_state(State::Null);
        }
    }
}
#[test]
fn a_startup_sound_is_copied_and_checked() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let sound = from.path().join("Hello.WAV");
    std::fs::write(&sound, b"RIFF").unwrap();
    let copy = keep(&sound, to.path()).unwrap();
    assert_eq!(copy, to.path().join("startup-sound.wav"));
    // Picking the copy itself must not empty it.
    assert_eq!(keep(&copy, to.path()).unwrap(), copy);
    assert_eq!(std::fs::read(&copy).unwrap(), b"RIFF");
    let text = from.path().join("notes.txt");
    std::fs::write(&text, b"x").unwrap();
    assert!(keep(&text, to.path()).is_err());
    let big = from.path().join("big.mp3");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(MOST + 1)
        .unwrap();
    assert!(keep(&big, to.path()).unwrap_err().contains("20 MB"));
    assert!(keep(&from.path().join("none.mp3"), to.path()).is_err());
}
