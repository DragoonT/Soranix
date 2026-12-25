//! A short local record of unexpected exits, with no text from playback or the system.
use super::{popup::tr, *};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    panic::PanicHookInfo,
};

pub(super) const OPEN: &str = "Open the log folder";
pub(super) const NOTICE: &str =
    "Soranix didn't close properly last time. What happened is in soranix.log.";
pub(super) const FAILED: &str = "Could not open the log folder.";
const LOG: &str = "soranix.log";
const MAX: usize = 256 * 1024;
const RUNNING: &str = "running";

pub(super) struct Session {
    path: PathBuf,
    file: Arc<File>,
}

impl Session {
    fn new(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let pending = tempfile::Builder::new()
            .prefix("player-")
            .suffix(".tmp")
            .tempfile_in(dir)?;
        pending.as_file().try_lock()?;
        let path = pending.path().with_extension(RUNNING);
        // Publish the marker only once it is locked so another player cannot mistake it for a crash.
        let file = pending.persist_noclobber(&path).map_err(|e| e.error)?;
        Ok(Self {
            path,
            file: Arc::new(file),
        })
    }

    pub(super) fn finish(&self) {
        let _ = fs::remove_file(&self.path);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.finish();
        }
    }
}

/// Leave a marker for native crashes that cannot call the Rust panic hook.
pub(super) fn watch(dir: &Path) -> Option<Session> {
    let session = Session::new(dir).ok();
    let marker = session.as_ref().map(|s| s.file.clone());
    hook(dir.to_path_buf(), "Soranix", marker);
    session
}

#[cfg(windows)]
pub(super) fn watch_milkdrop() {
    hook(root(), "MilkDrop renderer", None);
}

fn hook(dir: PathBuf, process: &'static str, marker: Option<Arc<File>>) {
    std::panic::set_hook(Box::new(move |info| {
        let (why, site) = panic_details(info);
        if append(&dir, process, why, &site) {
            if let Some(marker) = &marker {
                let _ = marker.set_len(1);
            }
        }
        let _ = writeln!(io::stderr(), "{process}: {why} at {site}");
    }));
}

fn panic_details(info: &PanicHookInfo<'_>) -> (&'static str, String) {
    let message = info
        .payload()
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| info.payload().downcast_ref::<&str>().copied())
        .unwrap_or_default();
    let why = match message {
        "already borrowed: BorrowMutError" | "already mutably borrowed: BorrowError" => {
            "Conflicting borrow"
        }
        s if s.starts_with("index out of bounds:") => "Index out of bounds",
        s if s.starts_with("called `Option::unwrap()`") => "Missing value",
        s if s.starts_with("called `Result::unwrap()`") => "Unexpected error",
        _ => "Rust panic",
    };
    let site = info.location().map_or_else(
        || "unknown source".into(),
        |at| {
            let original = at.file().replace('\\', "/");
            let path = original
                .strip_prefix("crates/")
                .or_else(|| original.rsplit_once("/crates/").map(|(_, path)| path));
            let source = path
                .filter(|p| {
                    p.starts_with("soranix-native/src/") || p.starts_with("soranix-core/src/")
                })
                .unwrap_or("external code");
            format!("{source}:{}:{}", at.line(), at.column())
        },
    );
    (why, site)
}

#[cfg(windows)]
pub(super) fn milkdrop_ended() {
    append(
        &root(),
        "MilkDrop renderer",
        "Renderer connection closed unexpectedly",
        "drawing process",
    );
}

/// Reads only the last part of a file and starts at a full line.
fn recent(path: &Path) -> io::Result<Vec<u8>> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let start = file.metadata()?.len().saturating_sub(MAX as u64 + 1);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(MAX as u64 + 1).read_to_end(&mut bytes)?;
    if start > 0 {
        let first = bytes
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |n| n + 1);
        bytes.drain(..first);
    }
    Ok(bytes)
}

fn append(dir: &Path, process: &str, why: &str, site: &str) -> bool {
    let write = || -> Option<()> {
        fs::create_dir_all(dir).ok()?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("crash-log.lock"))
            .ok()?;
        // The player and the renderer can fail at the same time. A panic must never wait on them.
        lock.try_lock().ok()?;
        let path = dir.join(LOG);
        let mut bytes = recent(&path).ok()?;
        let now = glib::DateTime::now_utc()
            .and_then(|t| t.format("%FT%TZ"))
            .ok();
        let line = format!(
            "{} Soranix {} {} {} | {process} | {why} | {site}\n",
            now.as_deref().unwrap_or("unknown time"),
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
        );
        bytes.extend_from_slice(line.as_bytes());
        let excess = bytes.len().saturating_sub(MAX);
        if excess != 0 {
            let end = bytes[excess - 1..]
                .iter()
                .position(|b| *b == b'\n')
                .map_or(bytes.len(), |n| excess + n);
            bytes.drain(..end);
        }
        soranix_core::storage::write_private_file(&path, &bytes).ok()
    };
    write().is_some()
}

pub(super) fn take_notice(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut found = false;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != RUNNING)
            || !entry.file_name().to_string_lossy().starts_with("player-")
            || !entry.file_type().is_ok_and(|kind| kind.is_file())
        {
            continue;
        }
        let Ok(file) = OpenOptions::new().read(true).write(true).open(&path) else {
            continue;
        };
        if file.try_lock().is_err() {
            continue; // Another player is still running, or a start is already handling this file.
        }
        if !file.metadata().is_ok_and(|m| m.len() > 0) {
            if !append(
                dir,
                "Soranix",
                "Unclean exit detected at startup",
                "player process",
            ) {
                continue;
            }
            let _ = file.set_len(1);
        }
        found |= fs::remove_file(&path).is_ok();
    }
    found
}

impl App {
    pub(super) fn open_crash_logs(&self) {
        let path = root();
        if fs::create_dir_all(&path).is_err() || !download::open_folder(&path) {
            self.status(&tr(self.language(), FAILED));
        }
    }

    pub(super) fn crash_notice(self: &Rc<Self>) {
        let d = gtk::Dialog::with_buttons(
            Some("Soranix"),
            Some(self.front()),
            gtk::DialogFlags::empty(),
            &[
                (&tr(self.language(), OPEN), gtk::ResponseType::Accept),
                (&tr(self.language(), "Close"), gtk::ResponseType::Close),
            ],
        );
        let words = gtk::Label::new(Some(&tr(self.language(), NOTICE)));
        words.set_margin(12);
        words.set_line_wrap(true);
        words.set_max_width_chars(52);
        d.content_area().add(&words);
        let weak = Rc::downgrade(self);
        d.connect_response(move |d, response| {
            if response == gtk::ResponseType::Accept {
                if let Some(app) = weak.upgrade() {
                    app.open_crash_logs();
                }
            }
            d.close();
        });
        bars::wear(&d);
        ui::classic_responses(&d);
        d.show_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_lines_make_room_for_new_reports() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LOG);
        let recent = "recent report\n";
        let mut old = "old report\n".repeat(MAX / 10);
        old.push_str(recent);
        fs::write(&path, old).unwrap();
        assert!(append(
            dir.path(),
            "Soranix",
            "Rust panic",
            "player process"
        ));
        let log = fs::read_to_string(path).unwrap();
        assert!(log.len() <= MAX);
        assert!(log.starts_with("old report\n"));
        assert!(log.contains(recent));
        assert!(log.ends_with("| Soranix | Rust panic | player process\n"));
    }

    #[test]
    fn a_stale_player_is_reported_once_and_live_players_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let live = Session::new(dir.path()).unwrap();
        assert!(!take_notice(dir.path()));
        assert!(live.path.is_file());
        let stale = dir.path().join("player-stale.running");
        fs::write(&stale, "").unwrap();
        assert!(take_notice(dir.path()));
        assert!(!take_notice(dir.path()));
        let log = fs::read_to_string(dir.path().join(LOG)).unwrap();
        assert_eq!(log.lines().count(), 1);
        assert!(log.contains("Unclean exit detected at startup"));
        let path = live.path.clone();
        drop(live);
        assert!(!path.exists());
    }

    #[test]
    fn a_recorded_panic_still_gets_one_notice() {
        let dir = tempfile::tempdir().unwrap();
        assert!(append(
            dir.path(),
            "Soranix",
            "Rust panic",
            "player process"
        ));
        let marker = dir.path().join("player-crashed.running");
        fs::write(marker, [0]).unwrap();
        assert!(take_notice(dir.path()));
        assert!(!take_notice(dir.path()));
        assert_eq!(
            fs::read_to_string(dir.path().join(LOG))
                .unwrap()
                .lines()
                .count(),
            1
        );
    }

    #[test]
    fn a_clean_shutdown_removes_the_marker_before_the_player_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let player = Session::new(dir.path()).unwrap();
        player.finish();
        player.finish();
        assert!(!player.path.exists());
        assert!(!take_notice(dir.path()));
        assert!(!dir.path().join(LOG).exists());
    }

    #[test]
    fn a_panic_payload_is_not_written() {
        const CHILD: &str = "SORANIX_CRASH_LOG_TEST_DIR";
        if let Some(dir) = std::env::var_os(CHILD).map(PathBuf::from) {
            let _session = watch(&dir);
            panic!(
                "song title with a URL https://example.invalid/ and file C:/Users/Example/song.wav"
            );
        }
        let dir = tempfile::tempdir().unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "desktop::crash::tests::a_panic_payload_is_not_written",
            ])
            .env(CHILD, dir.path())
            .output()
            .unwrap();
        assert!(!child.status.success());
        let log = fs::read_to_string(dir.path().join(LOG)).unwrap();
        assert!(log.contains("| Soranix | Rust panic | soranix-native/src/desktop/crash.rs:"));
        for private in ["song title", "example.invalid", "Users", "song.wav"] {
            assert!(!log.contains(private));
        }
        assert!(take_notice(dir.path()));
        assert!(!take_notice(dir.path()));
    }
}
