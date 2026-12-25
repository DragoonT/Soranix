//! What Soranix asks Linux itself for: one running copy (Unix socket handoff), `--after` restart
//! wait, `soranix://` links for SoundCloud sign-in, and MPRIS2 media controls on the session D-Bus.
use super::{integration::Orders, *};
use gtk::gio;
use std::{
    collections::HashMap,
    io::{Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    sync::{Arc, Mutex},
    time::Instant,
};

// ---- one running copy ----------------------------------------------------------------------

fn socket_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
        .unwrap_or_else(root)
}

fn socket_path(id: &str) -> PathBuf {
    socket_dir().join(format!("soranix-{id}.sock"))
}

pub(super) struct Inbox {
    listener: UnixListener,
    path: PathBuf,
}

/// Keeps the socket alive until Soranix exits, then removes the stale file.
pub(super) struct SocketGuard(PathBuf);
impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(super) enum CopyRole {
    /// This process is the main instance (with an IPC listener if socket binding succeeded).
    Primary(Option<Inbox>),
    /// Arguments were handed off to an already-running instance.
    HandedOff,
}

/// First copy opens the instance socket; any later copy sends its arguments there and exits.
pub(super) fn first_copy(id: &str, args: &[String]) -> CopyRole {
    let path = socket_path(id);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if send_to_existing(&path, args) {
        return CopyRole::HandedOff;
    }
    // Only remove a dead socket left behind by an earlier crash.
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            // Another instance may have raced us and bound it first.
            if send_to_existing(&path, args) {
                return CopyRole::HandedOff;
            }
            eprintln!("Single-instance socket unavailable ({}): {e}", path.display());
            return CopyRole::Primary(None);
        }
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    CopyRole::Primary(Some(Inbox { listener, path }))
}

fn send_to_existing(path: &Path, args: &[String]) -> bool {
    let Ok(mut stream) = UnixStream::connect(path) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let Ok(payload) = serde_json::to_vec(args) else {
        return false;
    };
    stream.write_all(&payload).is_ok()
}

impl Inbox {
    pub fn listen(self, orders: Orders) -> SocketGuard {
        let Self { listener, path } = self;
        std::thread::spawn(move || {
            for incoming in listener.incoming() {
                let Ok(stream) = incoming else {
                    break;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = Vec::new();
                if stream.take(64 * 1024).read_to_end(&mut buf).is_ok() {
                    if let Ok(args) = serde_json::from_slice::<Vec<String>>(&buf) {
                        if orders
                            .blocking_send((None, "open".into(), Some(json!(args))))
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            }
        });
        SocketGuard(path)
    }
}

/// Waits up to 5 seconds for an exiting Soranix process (`--after=<pid>`) to finish.
pub(super) fn wait_for(pid: u32) {
    if pid == 0 || pid == std::process::id() {
        return;
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    let Ok(raw) = i32::try_from(pid) else {
        return;
    };
    for _ in 0..50 {
        let rc = unsafe { kill(raw, 0) };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() != Some(1) {
                // ESRCH (process gone) or other non-EPERM error.
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

// ---- soranix:// links (SoundCloud sign-in) -------------------------------------------------

const HANDLER_DESKTOP: &str = "soranix-native-handler.desktop";

fn handler_path() -> PathBuf {
    glib::user_data_dir()
        .join("applications")
        .join(HANDLER_DESKTOP)
}

pub(super) fn soranix_links(on: bool) -> Result<(), String> {
    let path = handler_path();
    if !on {
        let _ = std::fs::remove_file(&path);
        return Ok(());
    }
    let exe = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .map(Ok)
        .unwrap_or_else(std::env::current_exe)
        .map_err(|_| "Could not locate Soranix executable.".to_owned())?;
    let exe = exe.to_string_lossy();
    if exe.contains(['\n', '\r', '"', '`', '$', '\\', '%']) {
        return Err("Unsupported application path for soranix:// links.".into());
    }
    let content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Soranix\n\
         Exec=\"{exe}\" %u\n\
         NoDisplay=true\n\
         Terminal=false\n\
         MimeType=x-scheme-handler/soranix;\n"
    );
    soranix_core::storage::write_private_file(&path, content.as_bytes())
        .map_err(|e| format!("Could not register soranix:// handler: {e}"))?;
    let mut cmd = std::process::Command::new("xdg-mime");
    cmd.args(["default", HANDLER_DESKTOP, "x-scheme-handler/soranix"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    package::clean_env(&mut cmd);
    let ok = cmd.status().is_ok_and(|s| s.success());
    if !ok {
        return Err(
            "Could not register soranix:// links (xdg-mime is required for SoundCloud sign-in)."
                .into(),
        );
    }
    Ok(())
}

// ---- MPRIS2 media controls -----------------------------------------------------------------

const MPRIS_BUS: &str = "org.mpris.MediaPlayer2.soranix";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT_IFACE: &str = "org.mpris.MediaPlayer2";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";
const PROPS_IFACE: &str = "org.freedesktop.DBus.Properties";

const MPRIS_XML: &str = r#"
<node>
  <interface name="org.mpris.MediaPlayer2">
    <method name="Raise"/>
    <method name="Quit"/>
    <property name="CanQuit" type="b" access="read"/>
    <property name="CanRaise" type="b" access="read"/>
    <property name="HasTrackList" type="b" access="read"/>
    <property name="Identity" type="s" access="read"/>
    <property name="DesktopEntry" type="s" access="read"/>
    <property name="SupportedUriSchemes" type="as" access="read"/>
    <property name="SupportedMimeTypes" type="as" access="read"/>
  </interface>
  <interface name="org.mpris.MediaPlayer2.Player">
    <method name="Next"/>
    <method name="Previous"/>
    <method name="Pause"/>
    <method name="PlayPause"/>
    <method name="Stop"/>
    <method name="Play"/>
    <method name="Seek">
      <arg name="Offset" type="x" direction="in"/>
    </method>
    <method name="SetPosition">
      <arg name="TrackId" type="o" direction="in"/>
      <arg name="Position" type="x" direction="in"/>
    </method>
    <method name="OpenUri">
      <arg name="Uri" type="s" direction="in"/>
    </method>
    <signal name="Seeked">
      <arg name="Position" type="x"/>
    </signal>
    <property name="PlaybackStatus" type="s" access="read"/>
    <property name="LoopStatus" type="s" access="readwrite"/>
    <property name="Rate" type="d" access="readwrite"/>
    <property name="Shuffle" type="b" access="readwrite"/>
    <property name="Metadata" type="a{sv}" access="read"/>
    <property name="Volume" type="d" access="readwrite"/>
    <property name="Position" type="x" access="read"/>
    <property name="MinimumRate" type="d" access="read"/>
    <property name="MaximumRate" type="d" access="read"/>
    <property name="CanGoNext" type="b" access="read"/>
    <property name="CanGoPrevious" type="b" access="read"/>
    <property name="CanPlay" type="b" access="read"/>
    <property name="CanPause" type="b" access="read"/>
    <property name="CanSeek" type="b" access="read"/>
    <property name="CanControl" type="b" access="read"/>
  </interface>
</node>
"#;

#[derive(Clone, PartialEq)]
struct TrackMeta {
    track_id: String,
    title: String,
    artist: String,
    album: String,
    length_us: i64,
    art_url: String,
}

#[derive(Clone)]
struct MprisState {
    status: &'static str,
    loop_status: &'static str,
    shuffle: bool,
    volume: f64,
    position_us: i64,
    updated_at: Instant,
    meta: Option<TrackMeta>,
    track_serial: u64,
}

impl Default for MprisState {
    fn default() -> Self {
        Self {
            status: "Stopped",
            loop_status: "None",
            shuffle: false,
            volume: 1.0,
            position_us: 0,
            updated_at: Instant::now(),
            meta: None,
            track_serial: 0,
        }
    }
}

impl MprisState {
    fn current_position_us(&self) -> i64 {
        if self.status == "Playing" {
            let elapsed = self.updated_at.elapsed().as_micros() as i64;
            let pos = self.position_us.saturating_add(elapsed);
            if let Some(m) = &self.meta {
                if m.length_us > 0 {
                    return pos.min(m.length_us);
                }
            }
            pos
        } else {
            self.position_us
        }
    }

    fn metadata_variant(&self) -> glib::Variant {
        let mut dict: HashMap<String, glib::Variant> = HashMap::new();
        if let Some(m) = &self.meta {
            if let Ok(path) = glib::variant::ObjectPath::try_from(m.track_id.as_str()) {
                dict.insert("mpris:trackid".into(), path.to_variant());
            }
            if m.length_us > 0 {
                dict.insert("mpris:length".into(), m.length_us.to_variant());
            }
            if !m.title.is_empty() {
                dict.insert("xesam:title".into(), m.title.to_variant());
            }
            if !m.artist.is_empty() {
                let artists: Vec<String> = m
                    .artist
                    .split(", ")
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect();
                if !artists.is_empty() {
                    dict.insert("xesam:artist".into(), artists.to_variant());
                }
            }
            if !m.album.is_empty() {
                dict.insert("xesam:album".into(), m.album.to_variant());
            }
            if !m.art_url.is_empty() {
                dict.insert("mpris:artUrl".into(), m.art_url.to_variant());
            }
        }
        dict.to_variant()
    }
}

pub(super) struct Mpris {
    state: Arc<Mutex<MprisState>>,
    conn: Rc<RefCell<Option<gio::DBusConnection>>>,
    _owner: gio::OwnerId,
    _regs: Rc<RefCell<Vec<gio::RegistrationId>>>,
    art_path: PathBuf,
    last_art_len: Cell<usize>,
}

impl Mpris {
    pub fn start(orders: Orders) -> Option<Self> {
        let node = gio::DBusNodeInfo::for_xml(MPRIS_XML).ok()?;
        let root_info = node.lookup_interface(ROOT_IFACE)?;
        let player_info = node.lookup_interface(PLAYER_IFACE)?;
        let state = Arc::new(Mutex::new(MprisState::default()));
        let conn_slot: Rc<RefCell<Option<gio::DBusConnection>>> = Rc::new(RefCell::new(None));
        let regs_slot: Rc<RefCell<Vec<gio::RegistrationId>>> = Rc::new(RefCell::new(Vec::new()));

        let state_bus = state.clone();
        let conn_bus = conn_slot.clone();
        let regs_bus = regs_slot.clone();
        let orders_bus = orders.clone();

        let owner = gio::bus_own_name(
            gio::BusType::Session,
            MPRIS_BUS,
            gio::BusNameOwnerFlags::NONE,
            move |conn, _| {
                conn_bus.replace(Some(conn.clone()));
                if !regs_bus.borrow().is_empty() {
                    return;
                }
                let orders_root = orders_bus.clone();
                let root_reg = conn
                    .register_object(MPRIS_PATH, &root_info)
                    .method_call(move |_, _, _, _, method, _, inv| {
                        match method {
                            "Raise" => {
                                let _ = orders_root.try_send((None, "raise".into(), None));
                            }
                            "Quit" => {
                                let _ = orders_root.try_send((None, "quit".into(), None));
                            }
                            _ => {}
                        }
                        inv.return_value(None);
                    })
                    .property(|_, _, _, _, prop| match prop {
                        "CanQuit" | "CanRaise" => true.to_variant(),
                        "HasTrackList" => false.to_variant(),
                        "Identity" => "Soranix".to_variant(),
                        "DesktopEntry" => "soranix".to_variant(),
                        "SupportedUriSchemes" => {
                            vec!["file", "http", "https"].to_variant()
                        }
                        "SupportedMimeTypes" => vec![
                            "audio/mpeg",
                            "audio/flac",
                            "audio/ogg",
                            "audio/x-wav",
                            "audio/mp4",
                        ]
                        .to_variant(),
                        _ => "".to_variant(),
                    })
                    .build();

                let orders_call = orders_bus.clone();
                let state_call = state_bus.clone();
                let state_get = state_bus.clone();
                let orders_set = orders_bus.clone();
                let player_reg = conn
                    .register_object(MPRIS_PATH, &player_info)
                    .method_call(move |_, _, _, _, method, params, inv| {
                        match method {
                            "Play" => {
                                let _ = orders_call.try_send((None, "play".into(), None));
                            }
                            "Pause" => {
                                let _ = orders_call.try_send((None, "pause".into(), None));
                            }
                            "PlayPause" => {
                                let _ = orders_call.try_send((None, "toggle".into(), None));
                            }
                            "Stop" => {
                                let _ = orders_call.try_send((None, "stop".into(), None));
                            }
                            "Next" => {
                                let _ = orders_call.try_send((None, "next".into(), None));
                            }
                            "Previous" => {
                                let _ = orders_call.try_send((None, "prev".into(), None));
                            }
                            "Seek" => {
                                if let Some(offset_us) = params.child_value(0).get::<i64>() {
                                    let target_ms = state_call
                                        .lock()
                                        .ok()
                                        .map(|st| {
                                            st.current_position_us()
                                                .saturating_add(offset_us)
                                                .max(0)
                                                / 1000
                                        })
                                        .unwrap_or(0);
                                    let _ = orders_call.try_send((
                                        None,
                                        "seek".into(),
                                        Some(json!(target_ms)),
                                    ));
                                }
                            }
                            "SetPosition" => {
                                if let Some(pos_us) = params.child_value(1).get::<i64>() {
                                    let target_ms = pos_us.max(0) / 1000;
                                    let _ = orders_call.try_send((
                                        None,
                                        "seek".into(),
                                        Some(json!(target_ms)),
                                    ));
                                }
                            }
                            "OpenUri" => {
                                if let Some(uri) = params.child_value(0).get::<String>() {
                                    let _ = orders_call.try_send((
                                        None,
                                        "open".into(),
                                        Some(json!([uri])),
                                    ));
                                }
                            }
                            _ => {}
                        }
                        inv.return_value(None);
                    })
                    .property(move |_, _, _, _, prop| {
                        let st = state_get.lock().ok();
                        match prop {
                            "PlaybackStatus" => st
                                .as_ref()
                                .map_or("Stopped", |s| s.status)
                                .to_variant(),
                            "LoopStatus" => st
                                .as_ref()
                                .map_or("None", |s| s.loop_status)
                                .to_variant(),
                            "Rate" | "MinimumRate" | "MaximumRate" => 1.0f64.to_variant(),
                            "Shuffle" => st.as_ref().is_some_and(|s| s.shuffle).to_variant(),
                            "Metadata" => st
                                .as_ref()
                                .map_or_else(
                                    || MprisState::default().metadata_variant(),
                                    |s| s.metadata_variant(),
                                ),
                            "Volume" => st.as_ref().map_or(1.0f64, |s| s.volume).to_variant(),
                            "Position" => st
                                .as_ref()
                                .map_or(0i64, |s| s.current_position_us())
                                .to_variant(),
                            "CanGoNext" | "CanGoPrevious" | "CanPlay" | "CanPause" | "CanSeek"
                            | "CanControl" => true.to_variant(),
                            _ => "".to_variant(),
                        }
                    })
                    .set_property(move |_, _, _, _, prop, val| match prop {
                        "Volume" => {
                            if let Some(v) = val.get::<f64>() {
                                let pct = (v.clamp(0.0, 1.0) * 100.0).round();
                                let _ = orders_set.try_send((
                                    None,
                                    "volume".into(),
                                    Some(json!(pct)),
                                ));
                                return true;
                            }
                            false
                        }
                        "Shuffle" => {
                            if let Some(on) = val.get::<bool>() {
                                let _ = orders_set.try_send((
                                    None,
                                    "shuffle".into(),
                                    Some(json!(on)),
                                ));
                                return true;
                            }
                            false
                        }
                        "LoopStatus" => {
                            if let Some(mode) = val.get::<String>() {
                                let how = match mode.as_str() {
                                    "Track" => "one",
                                    "Playlist" => "all",
                                    _ => "off",
                                };
                                let _ = orders_set.try_send((
                                    None,
                                    "repeat".into(),
                                    Some(json!(how)),
                                ));
                                return true;
                            }
                            false
                        }
                        "Rate" => true,
                        _ => false,
                    })
                    .build();

                let mut regs = regs_bus.borrow_mut();
                if let Ok(r) = root_reg {
                    regs.push(r);
                }
                if let Ok(r) = player_reg {
                    regs.push(r);
                }
            },
            |_, _| {},
            |_, _| {},
        );

        let art_path = cache_place("mpris-cover.img");
        Some(Self {
            state,
            conn: conn_slot,
            _owner: owner,
            _regs: regs_slot,
            art_path,
            last_art_len: Cell::new(0),
        })
    }

    pub fn update(
        &self,
        track: Option<&Track>,
        cover: Option<&[u8]>,
        state: State,
        pos_ns: u64,
        len_ns: u64,
        volume: f64,
        shuffle: bool,
        repeat: bool,
        repeat_one: bool,
    ) {
        let status = match state {
            State::Playing => "Playing",
            State::Paused => "Paused",
            _ => "Stopped",
        };
        let loop_status = match (repeat, repeat_one) {
            (_, true) => "Track",
            (true, _) => "Playlist",
            _ => "None",
        };
        let volume = volume.clamp(0.0, 1.0);
        let pos_us = (pos_ns / 1000) as i64;
        let len_us = (len_ns / 1000) as i64;

        let art_url = match cover {
            Some(bytes) if !bytes.is_empty() => {
                if self.last_art_len.get() != bytes.len() || !self.art_path.is_file() {
                    if let Some(parent) = self.art_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if std::fs::write(&self.art_path, bytes).is_ok() {
                        self.last_art_len.set(bytes.len());
                    }
                }
                url::Url::from_file_path(&self.art_path)
                    .map(|u| u.to_string())
                    .unwrap_or_default()
            }
            _ => track
                .map(|t| t.cover.as_str())
                .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
                .unwrap_or_default()
                .to_owned(),
        };

        let mut changed: HashMap<String, glib::Variant> = HashMap::new();
        let mut seeked = None;

        if let Ok(mut st) = self.state.lock() {
            let expected_pos = st.current_position_us();
            let track_changed = match (&st.meta, track) {
                (None, None) => false,
                (Some(m), Some(t)) => {
                    m.title != t.title
                        || m.artist != t.artist
                        || m.album != t.album
                        || m.length_us != len_us
                        || m.art_url != art_url
                }
                _ => true,
            };
            if track_changed {
                if let Some(t) = track {
                    let keep_id = st
                        .meta
                        .as_ref()
                        .filter(|m| m.title == t.title && m.artist == t.artist && m.album == t.album)
                        .map(|m| m.track_id.clone());
                    let track_id = keep_id.unwrap_or_else(|| {
                        st.track_serial += 1;
                        format!("/org/mpris/MediaPlayer2/Track/{}", st.track_serial)
                    });
                    st.meta = Some(TrackMeta {
                        track_id,
                        title: t.title.clone(),
                        artist: t.artist.clone(),
                        album: t.album.clone(),
                        length_us: len_us,
                        art_url,
                    });
                } else {
                    st.meta = None;
                }
                changed.insert("Metadata".into(), st.metadata_variant());
            }
            if st.status != status {
                st.status = status;
                changed.insert("PlaybackStatus".into(), status.to_variant());
            }
            if st.loop_status != loop_status {
                st.loop_status = loop_status;
                changed.insert("LoopStatus".into(), loop_status.to_variant());
            }
            if st.shuffle != shuffle {
                st.shuffle = shuffle;
                changed.insert("Shuffle".into(), shuffle.to_variant());
            }
            if (st.volume - volume).abs() >= 0.005 {
                st.volume = volume;
                changed.insert("Volume".into(), volume.to_variant());
            }
            if !track_changed && status == "Playing" && (expected_pos - pos_us).abs() > 1_500_000 {
                seeked = Some(pos_us);
            }
            st.position_us = pos_us;
            st.updated_at = Instant::now();
        }

        if let Some(conn) = self.conn.borrow().as_ref() {
            if !changed.is_empty() {
                let invalidated: Vec<&str> = Vec::new();
                let body = (PLAYER_IFACE, changed, invalidated).to_variant();
                let _ = conn.emit_signal(
                    None,
                    MPRIS_PATH,
                    PROPS_IFACE,
                    "PropertiesChanged",
                    Some(&body),
                );
            }
            if let Some(pos) = seeked {
                let _ = conn.emit_signal(
                    None,
                    MPRIS_PATH,
                    PLAYER_IFACE,
                    "Seeked",
                    Some(&(pos,).to_variant()),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_socket_forwards_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("test-instance.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let inbox = Inbox {
            listener,
            path: sock.clone(),
        };
        let _guard = inbox.listen(tx);
        let args = vec!["--cmd=toggle".to_owned(), "/tmp/song.mp3".to_owned()];
        assert!(send_to_existing(&sock, &args));
        let (_, cmd, val) = rx.blocking_recv().expect("forwarded args");
        assert_eq!(cmd, "open");
        assert_eq!(val, Some(json!(args)));
    }
}
