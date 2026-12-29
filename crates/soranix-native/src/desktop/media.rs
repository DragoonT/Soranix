// Match by the canonical track link, never by an arbitrary active browser.
use super::*;
use gtk::{gio, glib::Variant};
use std::collections::HashMap;
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
type Dict = HashMap<String, Variant>;
#[derive(Clone)]
pub struct External {
    track: Track,
    bus: String,
    state: State,
    pos: u64,
    len: u64,
}
/// What a button just asked another program to do. It shows right away, and what the program
/// still says from before doesn't turn it back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Asked {
    state: State,
    pos: u64,
    at: std::time::Instant,
}
impl Asked {
    /// Longer than the way there and back, short enough for a change made over there.
    const HOLD: Duration = Duration::from_millis(2500);
    fn new(action: &str, seek: Option<f64>, now: &External, at: std::time::Instant) -> Option<Self> {
        let (state, pos) = match action {
            "PlayPause" if now.state == State::Playing => (State::Paused, now.pos),
            "PlayPause" | "Play" => (State::Playing, now.pos),
            "Pause" => (State::Paused, now.pos),
            "Seek" => (now.state, (now.len as f64 * seek?.clamp(0., 1.)) as u64),
            _ => return None,
        };
        Some(Self { state, pos, at })
    }
    /// What to show while the program says `state` and `pos`. None: it agrees, or had its time.
    fn over(&self, state: State, pos: u64, now: std::time::Instant) -> Option<(State, u64)> {
        let since = now.saturating_duration_since(self.at);
        let here = if self.state == State::Playing {
            let delta = u64::try_from(since.as_nanos()).unwrap_or(u64::MAX);
            self.pos.saturating_add(delta)
        } else {
            self.pos
        };
        let agrees = state == self.state && pos.abs_diff(here) < 2_000_000_000;
        (since < Self::HOLD && !agrees).then_some((self.state, here))
    }
}
#[test]
fn a_button_shows_at_once_and_an_old_report_does_not_undo_it() {
    let start = std::time::Instant::now();
    let after = |ms| start + Duration::from_millis(ms);
    let now = External {
        track: Track::empty(),
        bus: String::new(),
        state: State::Playing,
        pos: 10_000_000_000,
        len: 100_000_000_000,
    };
    let pause = Asked::new("PlayPause", None, &now, start).unwrap();
    let held = pause.over(State::Playing, 10_700_000_000, after(700));
    assert_eq!(held, Some((State::Paused, 10_000_000_000)));
    assert_eq!(pause.over(State::Paused, 10_100_000_000, after(900)), None);
    // Nobody followed: what is really so shows again.
    assert_eq!(pause.over(State::Playing, 12_600_000_000, after(2600)), None);
    let seek = Asked::new("Seek", Some(0.5), &now, start).unwrap();
    let held = seek.over(State::Playing, 11_000_000_000, after(1000));
    assert_eq!(held, Some((State::Playing, 51_000_000_000)));
    assert_eq!(seek.over(State::Playing, 51_100_000_000, after(1100)), None);
    assert_eq!(Asked::new("Next", None, &now, start), None);
    let extreme = Asked { state: State::Playing, pos: u64::MAX, at: start };
    assert_eq!(extreme.over(State::Paused, 0, after(500)), Some((State::Playing, u64::MAX)));
}
impl Player {
    pub fn time(&self) -> (u64, u64) {
        if let Some(clock) = &self.librespot_clock {
            let c = clock.lock().unwrap();
            if c.active {
                return c.current_time_ns();
            }
        }
        self.external
            .as_ref()
            .map(|e| (e.pos, e.len.max(1)))
            .unwrap_or_else(|| self.a.time())
    }
    /// The clock is lit: there is a song, unless it is paused and in the dark half of its
    /// blinking.
    pub fn shows_time(&self) -> bool {
        match self.state() {
            State::Null => self.queue.current().is_some(),
            State::Paused => self.scroll_start.elapsed().as_millis() / 500 % 2 == 0,
            _ => true,
        }
    }
    pub fn state(&self) -> State {
        self.external
            .as_ref()
            .map(|e| e.state)
            .unwrap_or(self.a.state)
    }
}
async fn call(
    c: &gio::DBusConnection,
    bus: &str,
    interface: &str,
    method: &str,
    args: Option<&Variant>,
) -> Option<Variant> {
    let path = if interface == "org.freedesktop.DBus" {
        "/org/freedesktop/DBus"
    } else {
        PATH
    };
    c.call_future(
        Some(bus),
        path,
        interface,
        method,
        args,
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        1200,
    )
    .await
    .ok()
}
fn metadata(track: &Track, bus: &str, props: &Dict) -> Option<External> {
    let tags = props.get("Metadata")?.get::<Dict>()?;
    let mut found = catalog::link(tags.get("xesam:url")?.str()?)?;
    if track.key() != found.key() {
        return None;
    }
    found.title = tags
        .get("xesam:title")
        .and_then(|v| v.str())
        .unwrap_or(&track.title)
        .to_owned();
    found.artist = tags
        .get("xesam:artist")
        .and_then(|v| v.get::<Vec<String>>())
        .map(|a| a.join(", "))
        .unwrap_or_else(|| track.artist.clone());
    let state = match props.get("PlaybackStatus")?.str()? {
        "Playing" => State::Playing,
        "Paused" => State::Paused,
        _ => State::Null,
    };
    let nanos = |v: Option<&Variant>| {
        v.and_then(|v| v.get::<i64>())
            .map(|v| (v.max(0) as u64).saturating_mul(1000))
    };
    let pos = nanos(props.get("Position")).unwrap_or(0);
    let len =
        nanos(tags.get("mpris:length")).unwrap_or_else(|| track.dur.saturating_mul(1_000_000));
    found.dur = len / 1_000_000;
    Some(External {
        track: found,
        bus: bus.into(),
        state,
        pos,
        len,
    })
}
async fn read(c: &gio::DBusConnection, bus: &str, track: &Track) -> Option<External> {
    let r = call(
        c,
        bus,
        "org.freedesktop.DBus.Properties",
        "GetAll",
        Some(&(PLAYER,).to_variant()),
    )
    .await?;
    metadata(track, bus, &r.try_child_value(0)?.get::<Dict>()?)
}
async fn find(c: &gio::DBusConnection, track: &Track) -> Option<External> {
    let names = call(
        c,
        "org.freedesktop.DBus",
        "org.freedesktop.DBus",
        "ListNames",
        None,
    )
    .await?
    .try_child_value(0)?
    .get::<Vec<String>>()?;
    for name in names
        .into_iter()
        .filter(|s| s.starts_with("org.mpris.MediaPlayer2."))
        .take(24)
    {
        if let Some(player) = read(c, &name, track).await {
            return Some(player);
        }
    }
    None
}
async fn send(player: External, action: &str, seek: Option<f64>) -> bool {
    let Ok(c) = gio::bus_get_future(gio::BusType::Session).await else {
        return false;
    };
    let Some(current) = read(&c, &player.bus, &player.track).await else {
        return false;
    };
    if action == "Volume" {
        let args = (
            PLAYER,
            "Volume",
            seek.unwrap_or_default().clamp(0., 1.).to_variant(),
        )
            .to_variant();
        return call(
            &c,
            &player.bus,
            "org.freedesktop.DBus.Properties",
            "Set",
            Some(&args),
        )
        .await
        .is_some();
    }
    let args = if let Some(f) = seek {
        if current.len == 0 {
            return false;
        }
        let offset = ((current.len as f64 * f.clamp(0., 1.) - current.pos as f64) / 1000.) as i64;
        Some((offset,).to_variant())
    } else {
        None
    };
    call(&c, &player.bus, PLAYER, action, args.as_ref())
        .await
        .is_some()
}
pub async fn has_mpris_spotify() -> bool {
    let Ok(c) = gio::bus_get_future(gio::BusType::Session).await else {
        return false;
    };
    let Some(r) = call(
        &c,
        "org.freedesktop.DBus",
        "org.freedesktop.DBus",
        "ListNames",
        None,
    )
    .await
    else {
        return false;
    };
    r.try_child_value(0)
        .and_then(|v| v.get::<Vec<String>>())
        .is_some_and(|names| {
            names
                .iter()
                .any(|s| s.starts_with("org.mpris.MediaPlayer2.spotify"))
        })
}
impl App {
    pub fn external_command(self: &Rc<Self>, action: &'static str, seek: Option<f64>) -> bool {
        let Some(player) = self.p.borrow().external.clone() else {
            return false;
        };
        // (Windows can't change how loud another app is: that one goes through Spotify)
        if cfg!(windows) && action == "Volume" {
            return false;
        }
        if let Some(asked) = Asked::new(action, seek, &player, std::time::Instant::now()) {
            self.media_asked.set(Some(asked));
            if let Some(e) = self.p.borrow_mut().external.as_mut() {
                (e.state, e.pos) = (asked.state, asked.pos)
            }
            self.redraw()
        }
        let a = self.clone();
        let id = self.play_id.get();
        let serial = seek.map(|_| {
            let n = a.media_serial.get().wrapping_add(1);
            a.media_serial.set(n);
            n
        });
        glib::MainContext::default().spawn_local(async move {
            if let Some(n) = serial {
                glib::timeout_future(Duration::from_millis(85)).await;
                if id != a.play_id.get() || n != a.media_serial.get() {
                    return;
                }
            }
            #[cfg(windows)]
            let done = {
                let job = a
                    .services
                    .rt
                    .spawn_blocking(move || win::tell_spotify(&player.track, action, seek));
                job.await.unwrap_or(false)
            };
            #[cfg(not(windows))]
            let done = send(player, action, seek).await;
            if !done && a.play_id.get() == id {
                a.media_asked.take();
                a.status("Control unavailable in the external player");
            }
        });
        true
    }
    /// Follows the song in the Spotify app through what Windows knows about it (the same as in
    /// its volume flyout), so it takes no requests to Spotify. Goes on with the next song at
    /// the end.
    #[cfg(windows)]
    pub fn attach_external_mpris(self: &Rc<Self>, track: Track) {
        let (a, id) = (self.clone(), self.play_id.get());
        glib::MainContext::default().spawn_local(async move {
            let (mut seen, mut ending, mut missed) = (false, false, 0);
            a.media_asked.take();
            loop {
                let now = a.services.rt.spawn_blocking(win::spotify_plays).await;
                if a.play_id.get() != id {
                    return;
                }
                let now = now.ok().flatten().filter(|n| n.is(&track));
                // Over: another song, nothing, or this one from its start again.
                if ending && now.as_ref().is_none_or(|n| n.pos < 5_000_000_000) {
                    a.p.borrow_mut().external = None;
                    a.advance(false, true);
                    return;
                }
                if let Some(n) = now {
                    (seen, missed) = (true, 0);
                    ending = n.ends();
                    let asked = a.media_asked.get();
                    let over = asked.and_then(|h| h.over(n.state, n.pos, std::time::Instant::now()));
                    if over.is_none() {
                        a.media_asked.take();
                    }
                    let (state, pos) = over.unwrap_or((n.state, n.pos));
                    a.p.borrow_mut().external = Some(External {
                        track: track.clone(),
                        bus: String::new(),
                        state,
                        pos,
                        len: n.len,
                    });
                    a.tick_lyrics();
                    a.views[0].queue_draw();
                    a.views[2].queue_draw();
                } else {
                    missed += 1;
                    // Taken, but not heard: an app that just started may lose the first one.
                    if !seen && missed == 10 && a.catalog.send_again(id) {
                        a.play_in_spotify_app(track, None);
                        return;
                    }
                    // Somebody chose another song in the Spotify app, or closed it.
                    if missed >= if seen { 4 } else { 20 } {
                        // Without this, play would go on talking to an app that is gone.
                        a.p.borrow_mut().external = None;
                        a.catalog.clear_connect_device();
                        a.say(
                            if seen {
                                "The Spotify app stopped playing this song. Press play to start it again."
                            } else {
                                "The Spotify app doesn't play this song. Press play to try again."
                            },
                            8000,
                        );
                        a.redraw();
                        return;
                    }
                }
                glib::timeout_future(Duration::from_millis(700)).await;
            }
        });
    }
    #[cfg(not(windows))]
    pub fn attach_external_mpris(self: &Rc<Self>, track: Track) {
        let a = self.clone();
        let id = self.play_id.get();
        glib::MainContext::default().spawn_local(async move {
            let Ok(c) = gio::bus_get_future(gio::BusType::Session).await else {
                return;
            };
            let mut player = None;
            for _ in 0..10 {
                if a.play_id.get() != id {
                    return;
                }
                player = find(&c, &track).await;
                if player.is_some() {
                    break;
                }
                glib::timeout_future(Duration::from_secs(1)).await;
            }
            if a.play_id.get() != id {
                return;
            }
            let Some(mut current) = player else {
                return;
            };
            let bus = current.bus.clone();
            a.song.set_text(&current.track.title);
            a.artist.set_text(&current.track.artist);
            while a.play_id.get() == id {
                a.p.borrow_mut().external = Some(current);
                a.views[0].queue_draw();
                a.views[2].queue_draw();
                glib::timeout_future(Duration::from_secs(1)).await;
                if a.play_id.get() != id {
                    return;
                }
                let Some(next) = read(&c, &bus, &track).await else {
                    if a.play_id.get() == id {
                        a.p.borrow_mut().external = None;
                        a.redraw();
                    }
                    return;
                };
                current = next;
            }
        });
    }
    pub fn open_external(self: &Rc<Self>, track: Track) {
        let a = self.clone();
        let id = self.play_id.get();
        self.status("Looking for the track in your desktop players…");
        glib::MainContext::default().spawn_local(async move {
            let bus = gio::bus_get_future(gio::BusType::Session).await.ok();
            let mut player = if let Some(c) = &bus {
                find(c, &track).await
            } else {
                None
            };
            if a.play_id.get() != id {
                return;
            }
            if let Some(e) = player.as_ref() {
                if e.state != State::Playing {
                    let _ = send(e.clone(), "Play", None).await;
                }
            } else {
                let link = if track.service == SP
                    && gio::AppInfo::default_for_uri_scheme("spotify").is_some()
                {
                    format!("spotify:track:{}", track.id)
                } else {
                    track.uri.to_string()
                };
                if !catalog::open(&link) {
                    a.status("Unable to launch the external player");
                    return;
                }
                a.status("Start playback in the external player");
            }
            let Some(c) = bus else { return };
            for _ in 0..12 {
                if player.is_some() {
                    break;
                }
                glib::timeout_future(Duration::from_secs(1)).await;
                if a.play_id.get() != id {
                    return;
                }
                player = find(&c, &track).await;
            }
            if a.play_id.get() != id {
                return;
            }
            let Some(mut current) = player else {
                a.status("External player did not expose this track to Linux media controls");
                return;
            };
            let bus = current.bus.clone();
            a.song.set_text(&current.track.title);
            a.artist.set_text(&current.track.artist);
            a.status("Connected to external player");
            {
                let mut p = a.p.borrow_mut();
                if let Some(cur) = p.queue.current_mut() {
                    *cur = current.track.clone();
                }
            }
            a.lib.replace_link_metadata(&current.track);
            a.refresh_queue();
            while a.play_id.get() == id {
                a.p.borrow_mut().external = Some(current);
                a.views[0].queue_draw();
                a.views[2].queue_draw();
                glib::timeout_future(Duration::from_secs(1)).await;
                if a.play_id.get() != id {
                    return;
                }
                let Some(next) = read(&c, &bus, &track).await else {
                    if a.play_id.get() == id {
                        a.p.borrow_mut().external = None;
                        a.status("External track changed or player closed");
                        a.redraw();
                    }
                    return;
                };
                current = next;
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_controls_matching_track() {
        let t = catalog::link("https://youtu.be/abcdefghijk").unwrap();
        let tags = Dict::from([
            ("xesam:url".into(), t.uri.as_str().to_variant()),
            ("mpris:length".into(), 12345i64.to_variant()),
        ]);
        let props = Dict::from([
            ("Metadata".into(), tags.to_variant()),
            ("PlaybackStatus".into(), "Playing".to_variant()),
        ]);
        assert_eq!(metadata(&t, "test", &props).unwrap().len, 12345000);
        let different = catalog::link("https://youtu.be/ABCDEFGHIJK").unwrap();
        assert!(metadata(&different, "test", &props).is_none());
    }
}
