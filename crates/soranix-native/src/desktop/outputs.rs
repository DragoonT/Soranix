//! The sound outputs of this computer, by the name the system gives them.
use super::*;
use gst::prelude::DeviceExt;

const PREFIX: &str = "device:";
/// Also accepted in the settings, from versions that offered these instead of the devices.
const DRIVERS: [&str; 7] = [
    "autoaudiosink",
    "alsasink",
    "pipewiresink",
    "pulsesink",
    "wasapi2sink",
    "wasapisink",
    "directsoundsink",
];
pub(super) type Found = Vec<(String, gst::Device)>;
/// Asks the system, which can take a moment: not for the UI thread.
fn list() -> Found {
    let monitor = gst::DeviceMonitor::new();
    monitor.add_filter(Some("Audio/Sink"), None);
    let _ = monitor.start();
    let mut found: Found = vec![];
    for d in monitor.devices() {
        // The entry that follows the system's own choice is "System default" here.
        let follows = d
            .properties()
            .is_some_and(|p| p.has_field("device.actual-id"));
        let name = d.display_name().to_string();
        if !follows && !name.is_empty() && !found.iter().any(|(n, _)| *n == name) {
            found.push((name, d));
        }
    }
    monitor.stop();
    found
}
/// The name in Settings.
pub(super) fn label(sink: &str) -> String {
    match sink.strip_prefix(PREFIX) {
        Some(name) => name.into(),
        None if sink.is_empty() => "system default".into(),
        None => sink.into(),
    }
}
impl App {
    pub(super) fn look_for_outputs(&self, then: impl FnOnce(Found) + 'static) {
        self.services
            .task(async { tokio::task::spawn_blocking(list).await.unwrap_or_default() }, then);
    }
    /// The outputs to choose from. `None`: they are being looked for.
    pub(super) fn output_items(self: &Rc<Self>, found: Option<&Found>) -> gtk::Menu {
        let m = popup::popup();
        let now = self.cfg.borrow().sink.clone();
        self.tick(&m, "System default", now.is_empty(), |a| a.set_output(String::new(), None));
        for (name, device) in found.into_iter().flatten() {
            let (id, device) = (format!("{PREFIX}{name}"), device.clone());
            self.tick(&m, name, now == id, move |a| a.set_output(id.clone(), Some(device.clone())));
        }
        m
    }
    /// At the start: find the chosen device again.
    pub(super) fn restore_output(self: &Rc<Self>) {
        let sink = self.cfg.borrow().sink.clone();
        if DRIVERS.contains(&sink.as_str()) {
            let element = gst::ElementFactory::make(&sink).build().ok();
            self.p.borrow_mut().a.choose_sink(element);
            return;
        }
        let Some(name) = sink.strip_prefix(PREFIX).map(String::from) else {
            return;
        };
        let a = self.clone();
        self.services.task(
            async { tokio::task::spawn_blocking(list).await.unwrap_or_default() },
            move |devices| {
                if a.cfg.borrow().sink != sink {
                    return;
                }
                match devices.into_iter().find(|(n, _)| *n == name) {
                    Some((_, device)) => a.use_output(Some(&device)),
                    // It stays chosen for when it's plugged in again.
                    None => a.status(&format!(
                        "{name} is not connected: using the system default"
                    )),
                }
            },
        );
    }
    fn set_output(self: &Rc<Self>, sink: String, device: Option<gst::Device>) {
        self.cfg.borrow_mut().sink = sink;
        self.use_output(device.as_ref());
        self.flash(
            &match device {
                Some(d) => format!("Sound: {}", d.display_name()),
                None => "Sound: system default".into(),
            },
            2000,
        )
    }
    /// The chosen sound output for a second player, or nothing for the system's own choice.
    pub(super) fn chosen_sink(self: &Rc<Self>, then: impl FnOnce(Option<gst::Element>) + 'static) {
        let sink = self.cfg.borrow().sink.clone();
        if DRIVERS.contains(&sink.as_str()) {
            return then(gst::ElementFactory::make(&sink).build().ok());
        }
        let Some(name) = sink.strip_prefix(PREFIX).map(String::from) else {
            return then(None);
        };
        self.services.task(
            async { tokio::task::spawn_blocking(list).await.unwrap_or_default() },
            move |devices| {
                let device = devices.into_iter().find(|(n, _)| *n == name);
                then(device.and_then(|(_, d)| d.create_element(None).ok()))
            },
        )
    }
    /// The song goes on from the same second on the new output.
    fn use_output(self: &Rc<Self>, device: Option<&gst::Device>) {
        let element = device.and_then(|d| d.create_element(None).ok());
        let mut p = self.p.borrow_mut();
        if let Some(mut r) = self.yt_recovery.get() {
            // The replacement is either stopped or waiting at preroll. Keep it silent.
            if r.phase == RecoveryPhase::Resolving {
                p.a.choose_sink(element);
                return;
            }
            let uri = p.a.player.property::<Option<String>>("uri");
            p.a.wait_for_stream(r.to, r.len);
            p.a.choose_sink(element);
            r.phase = RecoveryPhase::Preroll;
            self.yt_recovery.set(Some(r));
            let loaded = uri.is_some_and(|uri| p.a.load_at(&uri, r.to, r.len).is_ok());
            drop(p);
            if !loaded {
                self.recover_youtube(r.to, r.len);
            }
            return;
        }
        #[cfg(windows)]
        if p.a.is_live() {
            let state = p.a.state;
            let _ = p.a.set(State::Null);
            p.a.choose_sink(element);
            if p.a.load_live().is_err() || p.a.set(state).is_err() {
                drop(p);
                self.song_failed("Cannot open the sound output.")
            }
            return;
        }
        if p.librespot_clock.is_some() && p.a.state != State::Null {
            // Spotify's own stream can't be started again from the middle.
            self.desktop.sink.replace(Some(element));
            drop(p);
            self.status("Sound output changes with the next song");
            return;
        }
        let live = p
            .queue
            .current()
            .is_some_and(|t| t.dur == 0 && t.service != 0);
        p.a.use_sink(element, !live);
    }
}

#[test]
fn outputs_have_readable_names() {
    assert_eq!(label(""), "system default");
    assert_eq!(label("device:Speakers (USB)"), "Speakers (USB)");
    assert_eq!(label("wasapi2sink"), "wasapi2sink");
}
