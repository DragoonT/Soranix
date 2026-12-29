//! The package that Soranix came in: the AppImage and the Mac app bring GTK, GStreamer and what
//! these need along, and here they are told where it is. (The Windows folder: see main.rs.)
//! `--check-package` says whether everything is there; the builds on GitHub run it.
use super::*;
use gtk::{gio, prelude::*};

type Failure = Box<dyn std::error::Error>;

/// The files of the package. A program that was built from the source has none.
#[cfg(unix)]
fn files() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let above = exe.parent()?.parent()?;
    let dir = match cfg!(target_os = "macos") {
        true => above.join("Resources"),
        false => above.to_owned(),
    };
    // (scripts/build-appimage.sh and build-mac.sh leave this mark)
    dir.join("share/soranix/package").is_file().then_some(dir)
}
/// An AppImage is somewhere else at every start. GStreamer would look through all its plugins
/// again then, so the package gets one address that stays.
#[cfg(target_os = "linux")]
fn settled(dir: PathBuf, cache: &Path) -> PathBuf {
    let (link, new) = (cache.join("package"), cache.join(format!("package-{}", std::process::id())));
    let made = std::os::unix::fs::symlink(&dir, &new).and_then(|()| std::fs::rename(&new, &link));
    if made.is_err() {
        let _ = std::fs::remove_file(&new);
        return dir;
    }
    link
}
/// The `XDG_DATA_DIRS` the system had before `prepare()` added our AppImage's `share/` folder.
#[cfg(unix)]
static ORIGINAL_XDG_DATA_DIRS: std::sync::OnceLock<Option<std::ffi::OsString>> =
    std::sync::OnceLock::new();

/// Tells the libraries where their files are. Before anything else: no other thread runs yet.
#[cfg(unix)]
pub fn prepare() {
    let Some(dir) = files() else { return };
    let _ = ORIGINAL_XDG_DATA_DIRS.set(std::env::var_os("XDG_DATA_DIRS"));
    let cache = glib::user_cache_dir().join("soranix-native");
    let _ = std::fs::create_dir_all(&cache);
    #[cfg(target_os = "linux")]
    let dir = settled(dir, &cache);
    let set = |name: &str, value: PathBuf| std::env::set_var(name, value);
    set("GST_PLUGIN_SYSTEM_PATH_1_0", dir.join("lib/gstreamer-1.0"));
    set("GST_PLUGIN_SCANNER_1_0", dir.join("libexec/gstreamer-1.0/gst-plugin-scanner"));
    set("GST_REGISTRY_1_0", cache.join("gstreamer-registry.bin"));
    set("GIO_MODULE_DIR", dir.join("lib/gio/modules"));
    set("GSETTINGS_SCHEMA_DIR", dir.join("share/glib-2.0/schemas"));
    // The list of picture formats names each file in full.
    let list = std::fs::read_to_string(dir.join("lib/gdk-pixbuf-2.0/loaders.cache"));
    if let Ok(list) = list {
        let list = list.replace("@PACKAGE@", &dir.to_string_lossy());
        let file = cache.join("loaders.cache");
        let known = std::fs::read_to_string(&file).is_ok_and(|old| old == list);
        if known || std::fs::write(&file, list).is_ok() {
            set("GDK_PIXBUF_MODULE_FILE", file)
        }
    }
    // The desktop's own icons first.
    let shared = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty());
    let shared = shared.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    std::env::set_var("XDG_DATA_DIRS", format!("{shared}:{}", dir.join("share").display()));
    if cfg!(target_os = "macos") {
        set("FONTCONFIG_PATH", dir.join("etc/fonts"));
        // (with the Mac's own text, Pango doesn't see the fonts that Soranix adds)
        if std::env::var_os("PANGOCAIRO_BACKEND").is_none() {
            std::env::set_var("PANGOCAIRO_BACKEND", "fc")
        }
    }
}

/// Env vars set for the bundled runtime that must not leak into external programs (browsers,
/// file managers, `xdg-open`, `pactl`, or a restarted/updated Soranix).
const BUNDLED_ENV: [&str; 12] = [
    "PANGOCAIRO_BACKEND",
    "FONTCONFIG_PATH",
    "GST_PLUGIN_PATH_1_0",
    "GST_PLUGIN_SYSTEM_PATH_1_0",
    "GST_PLUGIN_SCANNER_1_0",
    "GST_REGISTRY_1_0",
    "GIO_EXTRA_MODULES",
    "GIO_MODULE_DIR",
    "GSETTINGS_SCHEMA_DIR",
    "GDK_PIXBUF_MODULE_FILE",
    "SSL_CERT_FILE",
    "LD_LIBRARY_PATH",
];

/// Removes bundled runtime env vars from a child `std::process::Command` so external programs
/// use the host system's own libraries and schemas.
pub fn clean_env(cmd: &mut std::process::Command) {
    for name in BUNDLED_ENV {
        cmd.env_remove(name);
    }
    #[cfg(unix)]
    if let Some(orig) = ORIGINAL_XDG_DATA_DIRS.get() {
        match orig {
            Some(val) => {
                cmd.env("XDG_DATA_DIRS", val);
            }
            None => {
                cmd.env_remove("XDG_DATA_DIRS");
            }
        }
    }
}

/// Same as `clean_env`, for `tokio::process::Command`.
pub fn clean_tokio_env(cmd: &mut tokio::process::Command) {
    for name in BUNDLED_ENV {
        cmd.env_remove(name);
    }
    #[cfg(unix)]
    if let Some(orig) = ORIGINAL_XDG_DATA_DIRS.get() {
        match orig {
            Some(val) => {
                cmd.env("XDG_DATA_DIRS", val);
            }
            None => {
                cmd.env_remove("XDG_DATA_DIRS");
            }
        }
    }
}
/// Which authorities secure streams trust. The library in the package looks where the system it
/// was built on keeps them, and that is not the same place everywhere.
#[cfg(unix)]
pub fn trust() {
    let Some(dir) = files() else { return };
    let system = [
        "/etc/ssl/certs/ca-certificates.crt",
        "/etc/pki/tls/certs/ca-bundle.crt",
        "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
        "/etc/ssl/ca-bundle.pem",
        "/etc/ssl/cert.pem",
    ];
    let own = dir.join("etc/ssl/certs/ca-bundle.crt");
    let file = std::iter::once(own).chain(system.map(PathBuf::from)).find(|f| f.is_file());
    let Some(file) = file else { return };
    match gio::TlsFileDatabase::new(&file) {
        Ok(known) => {
            use glib::translate::ToGlibPtr;
            // (the bindings only have it for programs that give up on older systems)
            extern "C" {
                fn g_tls_backend_set_default_database(
                    backend: *mut gio::ffi::GTlsBackend,
                    known: *mut gio::ffi::GTlsDatabase,
                );
            }
            let backend = gio::TlsBackend::default();
            let known: &gio::TlsDatabase = known.upcast_ref();
            // SAFETY: both live through the call, and the backend keeps its own hold on the list.
            unsafe {
                g_tls_backend_set_default_database(backend.to_glib_none().0, known.to_glib_none().0)
            }
        }
        Err(e) => eprintln!("{}: {e}", file.display()),
    }
}

/// Everything that Soranix needs from its package. The first of each line that is there is enough.
const PARTS: [(&str, &[&str]); 22] = [
    ("playing", &["playbin"]),
    ("sound conversion", &["audioconvert"]),
    ("sample rates", &["audioresample"]),
    ("volume", &["volume"]),
    ("equalizer", &["equalizer-nbands"]),
    ("visualizer", &["spectrum"]),
    ("streams", &["souphttpsrc"]),
    ("Spotify's sound", &["appsrc"]),
    ("pictures of videos", &["appsink"]),
    ("video conversion", &["videoconvert"]),
    ("Opus", &["opusdec"]),
    ("Vorbis", &["vorbisdec"]),
    ("MP3", &["mpg123audiodec", "avdec_mp3"]),
    ("FLAC", &["flacdec"]),
    ("AAC", &["faad", "fdkaacdec", "avdec_aac", "atdec", "mfaacdec"]),
    ("WebM", &["matroskademux"]),
    ("M4A", &["qtdemux"]),
    ("WAV", &["wavparse"]),
    ("live streams", &["hlsdemux2", "hlsdemux"]),
    ("VP9 video", &["vp9dec", "avdec_vp9"]),
    ("H.264 video", &["openh264dec", "avdec_h264", "vtdec", "mfh264dec"]),
    (
        "speakers",
        &["wasapi2sink", "wasapisink", "directsoundsink", "pulsesink", "alsasink", "osxaudiosink"],
    ),
];
/// Reads the start of a page over a secure connection, as a stream is read.
fn secure_stream() -> Result<(), Failure> {
    let line = "souphttpsrc location=https://www.youtube.com/robots.txt num-buffers=1 ! fakesink";
    let line = gst::parse::launch(line)?;
    let bus = line.bus().ok_or("no bus")?;
    line.set_state(State::Playing)?;
    let ends = [gst::MessageType::Eos, gst::MessageType::Error];
    let end = bus.timed_pop_filtered(gst::ClockTime::from_seconds(20), &ends);
    let _ = line.set_state(State::Null);
    match end.as_ref().map(|m| m.view()) {
        Some(gst::MessageView::Error(e)) => Err(format!("{} {:?}", e.error(), e.debug()).into()),
        Some(_) => Ok(()),
        None => Err("no answer".into()),
    }
}
fn svg() -> Result<(), Failure> {
    use gtk::gdk_pixbuf::prelude::PixbufLoaderExt;
    let loader = gtk::gdk_pixbuf::PixbufLoader::new();
    let written = loader.write(
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"><rect width=\"8\" height=\"8\"/></svg>",
    );
    // (it has to be closed either way)
    let closed = loader.close();
    written?;
    closed?;
    loader.pixbuf().map(drop).ok_or_else(|| "no picture".into())
}
/// `--check-package`: says what is there and what is missing; an error when something is. An update
/// adds `--offline`: a site that can't be reached says nothing about the package.
pub fn check(offline: bool) -> Result<(), Failure> {
    let mut missing = 0;
    let mut tell = |what: &str, found: Result<String, String>| match found {
        Ok(how) => println!("ok       {what} {how}"),
        Err(why) => {
            missing += 1;
            println!("MISSING  {what}: {why}")
        }
    };
    for (what, names) in PARTS {
        // (made, not only listed: some plugins look for their library as late as that)
        let found = names.iter().find(|n| gst::ElementFactory::make(n).build().is_ok());
        tell(what, found.map(|n| format!("({n})")).ok_or_else(|| names.join(", ")));
    }
    let plain = |r: Result<(), Failure>| r.map(|()| String::new()).map_err(|e| e.to_string());
    let there = |yes: bool, why: &str| if yes { Ok(String::new()) } else { Err(why.to_owned()) };
    let secure = || match offline {
        true if gio::TlsBackend::default().supports_tls() => Ok(()),
        true => Err("no TLS".into()),
        false => secure_stream(),
    };
    tell("secure streams", plain(secure()));
    tell("SVG pictures", plain(svg()));
    let icons = gtk::IconTheme::default();
    let icon = icons.as_ref().and_then(|t| t.lookup_icon("folder-symbolic", 16, gtk::IconLookupFlags::empty()));
    tell("icons", there(icon.is_some(), "folder-symbolic"));
    // Without these GTK ends the program as soon as somebody opens a file.
    let schema = gio::SettingsSchemaSource::default()
        .and_then(|s| s.lookup("org.gtk.Settings.FileChooser", true));
    tell("file dialogs", there(schema.is_some(), "org.gtk.Settings.FileChooser"));
    let fonts = gtk::gdk::pango_context_get().map(|c| c.list_families()).unwrap_or_default();
    let own = fonts.iter().any(|f| f.name() == "Soranix Pixel");
    tell("fonts", there(own, "Soranix Pixel"));
    match missing {
        0 => {
            println!("The package is complete.");
            Ok(())
        }
        n => Err(format!("{n} parts are missing").into()),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    #[test]
    fn the_package_keeps_its_address() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["one", "two"] {
            let place = dir.path().join(name);
            std::fs::create_dir(&place).unwrap();
            let link = settled(place.clone(), dir.path());
            assert_eq!(link, dir.path().join("package"));
            assert_eq!(link.canonicalize().unwrap(), place.canonicalize().unwrap());
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
    }
}
