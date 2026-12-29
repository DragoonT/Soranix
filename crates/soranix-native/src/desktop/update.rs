//! New versions. A small signed list, `latest.json`, always lies at the same address and says which
//! version is the newest and where its packages are (the way Tauri's updater does it). Soranix reads
//! it, and after a yes gets the package, checks its signature, puts it in its own place and starts
//! again. Settings, logins and everything else that isn't part of the package stay as they are, and
//! when something goes wrong the old version stays, too. `scripts/sign-update` writes the list.
use super::{about::Asked, *};
use base64::{prelude::BASE64_STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

type Failure = Box<dyn std::error::Error + Send + Sync>;

/// Where new versions come from, nothing else.
/// (Another place only for a build that is made to test this: `SORANIX_TEST_UPDATES=owner/name`)
const REPO: &str = match option_env!("SORANIX_TEST_UPDATES") {
    Some(test) => test,
    None => "mixooo/Soranix",
};
/// The release that holds nothing but the list. It is a pre-release and stays one: the Electron
/// version looks at the release that is marked as the latest, and must not find ours there.
const POINTER: &str = "rust-updates";
/// Only packages signed with the other half of this key are ever installed.
const KEY: &str = "RWTcmJjPng99f+WAPUFLDm2sBXgrvLa6L7VdVNM+x6AdVGpHisCQIeT7";
const FILE: &str = "Soranix-Rust-";
/// What the list calls the package for this system, and how its name ends. (Windows: see `kind`.)
type Kind = (&'static str, &'static str);
const KIND: Kind = if cfg!(windows) {
    ("windows-x86_64-zip", "-windows-x64.zip")
} else if cfg!(target_os = "macos") {
    ("darwin-aarch64", "-macOS-arm64.dmg")
} else {
    ("linux-x86_64", "-linux-x86_64.AppImage")
};
const HAVE: &str = env!("CARGO_PKG_VERSION");
/// More than any package of ours.
const MOST: u64 = 1 << 30;

const INSTALLER: Kind = ("windows-x86_64-msi", "-windows-x64.msi");
/// Put here by the Windows installer, which then has to bring the new version, too: it keeps a list of
/// its files.
fn by_installer(place: &Path) -> bool {
    cfg!(windows) && place.join("share/soranix/installed").is_file()
}
fn kind() -> Kind {
    match own_place() {
        Some(place) if by_installer(&place) => INSTALLER,
        _ => KIND,
    }
}

/// (GitHub's servers may go on giving out the old list for up to an hour: the time makes every
/// question a new one.)
fn list_address() -> String {
    let now = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs());
    format!("https://github.com/{REPO}/releases/download/{POINTER}/latest.json?t={now}")
}
fn page_address() -> String {
    format!("https://github.com/{REPO}/releases")
}
/// Only files of our own releases: the name of the release, and that of the file.
fn ours(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://github.com/")?.strip_prefix(REPO)?;
    let (release, file) = rest.strip_prefix("/releases/download/")?.split_once('/')?;
    let plain = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    (plain(release) && plain(file) && !rest.contains("..")).then_some((release, file))
}
/// Whether a postponed update notice is still within its 24-hour quiet window.
fn is_quiet(later: Option<&(String, u64)>, name: &str, now: u64) -> bool {
    later.is_some_and(|(v, at)| v == name && now >= *at && now < at.saturating_add(86_400))
}

type Version = [u64; 3];
fn version(text: &str) -> Option<Version> {
    let mut parts = text.trim_start_matches('v').split('.').map(str::parse);
    let v = [
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    ];
    parts.next().is_none().then_some(v)
}
/// A new version, and the package for this system.
#[derive(Clone, Debug, PartialEq)]
struct Offer {
    version: Version,
    page: String,
    news: String,
    url: String,
    size: u64,
    /// The name of its file, which is part of what is signed.
    file: String,
    signature: String,
}
impl Offer {
    fn name(&self) -> String {
        self.version.map(|n| n.to_string()).join(".")
    }
}
/// What the list has for this system.
fn offered(list: &Value, (system, ending): Kind) -> Option<Offer> {
    let (name, package) = (list["version"].as_str()?, &list["platforms"][system]);
    let url = package["url"].as_str()?;
    let (release, file) = ours(url).filter(|(_, file)| *file == format!("{FILE}{name}{ending}"))?;
    Some(Offer {
        version: version(name)?,
        page: format!("{}/tag/{release}", page_address()),
        news: notes(list["notes"].as_str().unwrap_or_default()),
        url: url.into(),
        size: package["size"].as_u64().filter(|n| (1..MOST).contains(n))?,
        file: file.into(),
        signature: package["signature"].as_str()?.into(),
    })
}
fn is_newer(v: Version) -> bool {
    version(HAVE).is_some_and(|have| v > have)
}
async fn ask(client: &reqwest::Client) -> Option<Value> {
    let ask = client.get(list_address()).header("User-Agent", "Soranix").timeout(Duration::from_secs(15));
    ask.send().await.ok()?.error_for_status().ok()?.json().await.ok()
}
/// The first lines of what a release says about itself, without the Markdown.
fn notes(text: &str) -> String {
    let plain = text.replace("**", "").replace("__", "").replace('`', "");
    plain
        .lines()
        .map(|l| l.trim().trim_start_matches('#').trim())
        .filter(|l| !l.is_empty() && !l.starts_with(['|', '<', '!', '>']))
        .take(10)
        .map(|l| match l.char_indices().nth(160) {
            Some((end, _)) => format!("{}…", &l[..end]),
            None => l.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// ---- getting it ----------------------------------------------------------------------------

/// What this copy of Soranix is, when it can be replaced: the folder of the Windows package, the
/// AppImage, the Mac app. None for one that was built from the source.
fn own_place() -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        return std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file());
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    if cfg!(target_os = "macos") {
        // (macOS runs an app that was never moved from another place, which can't be changed)
        let app = dir.parent()?.parent()?;
        let real = app.extension().is_some_and(|e| e == "app");
        return (real && !app.to_string_lossy().contains("/AppTranslocation/")).then(|| app.into());
    }
    let place = dir.parent()?;
    let whole = dir.ends_with("bin")
        && ["lib/gstreamer-1.0", "etc/fonts", "share"].iter().all(|d| place.join(d).is_dir());
    whole.then(|| place.into())
}
/// Next to what it replaces, so that putting it there is only a change of names.
fn workshop(place: &Path) -> PathBuf {
    match cfg!(windows) {
        true if by_installer(place) => std::env::temp_dir().join("Soranix Rust Update"),
        true => place.join("Soranix Update"),
        false => place.with_file_name(".soranix-update"),
    }
}
/// Gets the file, and keeps it only when it was signed with our key, under this very name: so an old
/// package can't come as a new one either.
async fn fetch(
    client: &reqwest::Client,
    offer: &Offer,
    key: &str,
    to: &Path,
    got: &AtomicU64,
) -> Result<(), Failure> {
    use tokio::io::AsyncWriteExt;
    const STUCK: Duration = Duration::from_secs(45);
    let not_signed = |_| "The download isn't signed by Soranix, so it was not used.";
    let text = String::from_utf8(BASE64_STANDARD.decode(&offer.signature)?)?;
    let (key, signature) = (PublicKey::from_base64(key)?, Signature::decode(&text)?);
    if signature.trusted_comment() != format!("file:{}", offer.file) {
        return Err("The signature belongs to another file.".into());
    }
    let mut check = key.verify_stream(&signature).map_err(not_signed)?;
    let ask = client
        .get(&offer.url)
        .header("User-Agent", "Soranix")
        .timeout(Duration::from_secs(2 * 3600));
    let mut answer = tokio::time::timeout(STUCK, ask.send()).await??.error_for_status()?;
    let mut file = tokio::fs::File::create(to).await?;
    let mut size = 0;
    while let Some(part) = tokio::time::timeout(STUCK, answer.chunk()).await?? {
        size += part.len() as u64;
        if size > offer.size {
            return Err("The download is larger than it should be.".into());
        }
        check.update(&part);
        file.write_all(&part).await?;
        got.store(size, Relaxed)
    }
    file.sync_all().await?;
    check.finalize().map_err(not_signed)?;
    Ok(())
}
/// A program that ends by itself, without a window.
fn quietly(program: impl AsRef<std::ffi::OsStr>, args: &[&std::ffi::OsStr], home: &Path) -> Result<(), Failure> {
    let mut c = std::process::Command::new(program);
    c.args(args).stdin(std::process::Stdio::null());
    c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    c.env("SORANIX_PORTABLE_DIR", home);
    without_our_paths(&mut c);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let mut child = c.spawn()?;
    for _ in 0..1200 {
        if let Some(end) = child.try_wait()? {
            return end.success().then_some(()).ok_or_else(|| "The new version doesn't work on this computer.".into());
        }
        std::thread::sleep(Duration::from_millis(100))
    }
    let _ = child.kill();
    let _ = child.wait();
    Err("The new version didn't answer.".into())
}
/// The new version finds its own files, not those of this one.
fn without_our_paths(c: &mut std::process::Command) {
    for name in [
        "PANGOCAIRO_BACKEND",
        "GST_PLUGIN_PATH_1_0",
        "GST_PLUGIN_SYSTEM_PATH_1_0",
        "GST_PLUGIN_SCANNER_1_0",
        "GST_REGISTRY_1_0",
        "GIO_EXTRA_MODULES",
        "GIO_MODULE_DIR",
        "GSETTINGS_SCHEMA_DIR",
        "GDK_PIXBUF_MODULE_FILE",
        "SSL_CERT_FILE",
    ] {
        c.env_remove(name);
    }
}
/// Unpacks the Windows package. Nothing gets out of `to`, whatever the names in it say.
fn unpack(zip: &Path, to: &Path) -> Result<(), Failure> {
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(zip)?))?;
    let mut left = 4 * MOST;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let name = f.enclosed_name().ok_or("The package has a wrong name in it.")?;
        // (everything is in one folder, "Soranix-Rust")
        let inner: PathBuf = name.components().skip(1).collect();
        if inner.as_os_str().is_empty() {
            continue;
        }
        let path = to.join(inner);
        if f.is_dir() {
            std::fs::create_dir_all(path)?;
            continue;
        }
        if f.is_symlink() {
            return Err("The package has a link in it.".into());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?
        }
        let size = std::io::copy(&mut std::io::Read::take(&mut f, left), &mut std::fs::File::create(path)?)?;
        left = left.checked_sub(size).filter(|n| *n > 0).ok_or("The package is too large.")?;
    }
    Ok(())
}
/// Makes the new version ready, and tries whether it runs here. Nothing of the old one changes.
fn prepare(file: &Path, shop: &Path) -> Result<(), Failure> {
    let check = shop.join("check");
    let look = |program: PathBuf| quietly(program, &["--check-package".as_ref(), "--offline".as_ref()], &check);
    #[cfg(windows)]
    {
        if file.extension().is_some_and(|e| e == "msi") {
            // (the installer puts everything back by itself when something goes wrong)
            return Ok(());
        }
        let new = shop.join("new");
        unpack(file, &new)?;
        std::fs::remove_file(file)?;
        look(new.join("bin").join("Soranix.exe"))
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))?;
        look(file.into())
    }
    #[cfg(target_os = "macos")]
    {
        let (disk, app) = (shop.join("disk"), shop.join("Soranix.app"));
        std::fs::create_dir_all(&disk)?;
        let run = |program: &str, args: &[&std::ffi::OsStr]| quietly(program, args, &check);
        run("/usr/bin/hdiutil", &["attach".as_ref(), "-nobrowse".as_ref(), "-readonly".as_ref(), "-mountpoint".as_ref(), disk.as_ref(), file.as_ref()])?;
        let copied = run("/usr/bin/ditto", &[disk.join("Soranix.app").as_ref(), app.as_ref()]);
        let _ = run("/usr/bin/hdiutil", &["detach".as_ref(), "-force".as_ref(), disk.as_ref()]);
        copied?;
        run("/usr/bin/codesign", &["--verify".as_ref(), "--deep".as_ref(), "--strict".as_ref(), app.as_ref()])?;
        look(app.join("Contents/MacOS/soranix-native"))
    }
}

// ---- putting it in its place ---------------------------------------------------------------

/// What is part of the Windows package, next to `bin`. All else in the folder is the user's.
#[cfg(any(windows, test))]
const PARTS: [&str; 6] = ["lib", "libexec", "etc", "share", "licenses", "Start Soranix.cmd"];

/// Changes of names that can be taken back.
#[cfg(any(windows, test))]
#[derive(Default)]
struct Moves(Vec<(PathBuf, PathBuf)>);
#[cfg(any(windows, test))]
impl Moves {
    fn go(&mut self, from: PathBuf, to: PathBuf) -> std::io::Result<()> {
        patiently(&from, &to)?;
        self.0.push((from, to));
        Ok(())
    }
    fn back(&mut self) {
        while let Some((from, to)) = self.0.pop() {
            let _ = patiently(&to, &from);
        }
    }
}
/// Something may still hold on to a file for a moment: the old version, a virus scanner.
#[cfg(any(windows, test))]
fn patiently(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = if cfg!(test) { 2 } else { 40 };
    loop {
        match std::fs::rename(from, to) {
            Err(e) if tries > 1 && e.kind() != std::io::ErrorKind::NotFound => tries -= 1,
            end => return end,
        }
        std::thread::sleep(Duration::from_millis(250))
    }
}
/// The old version out, the new one in. When one step fails, all others are taken back.
#[cfg(any(windows, test))]
fn swap(place: &Path) -> std::io::Result<()> {
    let shop = place.join("Soranix Update");
    let (new, old) = (shop.join("new"), shop.join("old"));
    std::fs::create_dir_all(old.join("bin"))?;
    let mut moves = Moves::default();
    let mut all = || {
        for part in PARTS {
            if place.join(part).exists() {
                moves.go(place.join(part), old.join(part))?
            }
            if new.join(part).exists() {
                moves.go(new.join(part), place.join(part))?
            }
        }
        // In `bin` may be programs that somebody put there: only our own files go.
        let names = |dir: &Path| -> std::io::Result<Vec<std::ffi::OsString>> {
            std::fs::read_dir(dir)?.map(|f| f.map(|f| f.file_name())).collect()
        };
        let ours = names(&new.join("bin"))?;
        for name in names(&place.join("bin"))? {
            let library = Path::new(&name).extension().is_some_and(|e| e.eq_ignore_ascii_case("dll"));
            if library || ours.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                moves.go(place.join("bin").join(&name), old.join("bin").join(&name))?
            }
        }
        for name in ours {
            moves.go(new.join("bin").join(&name), place.join("bin").join(&name))?
        }
        Ok(())
    };
    let done = all();
    if done.is_err() {
        moves.back()
    }
    done
}
#[cfg(windows)]
const FINISH: &str = "--finish-update=";
const FAILED: &str = "--update-failed";
/// The new version, started by the old one from the workshop: waits for its end, takes its place and
/// starts from there. True when that was it.
#[cfg(windows)]
pub(super) fn finish(args: &[String]) -> bool {
    let Some(old) = args.iter().find_map(|a| a.strip_prefix(FINISH)) else {
        return false;
    };
    let exe = std::env::current_exe().unwrap_or_default();
    // (.../Soranix Update/new/bin/Soranix.exe)
    let Some(place) = exe.ancestors().nth(4).filter(|p| exe.starts_with(workshop(p).join("new"))) else {
        return true;
    };
    let pid = old.parse().unwrap_or(0);
    // (at once when it has ended)
    (0..6).for_each(|_| win::wait_for(pid));
    let done = swap(place);
    let mut c = std::process::Command::new(place.join("bin").join("Soranix.exe"));
    without_our_paths(&mut c);
    match done {
        Ok(()) => drop(std::fs::write(workshop(place).join("done"), "")),
        Err(e) => {
            c.arg(format!("{FAILED}={e}"));
        }
    }
    let _ = c.current_dir(place).spawn();
    true
}

/// The new version waits in the workshop for the end of this one.
static READY: AtomicBool = AtomicBool::new(false);
/// One at a time.
static BUSY: AtomicBool = AtomicBool::new(false);

/// The installer shows only how far it is. Whatever comes of it, Soranix starts again.
#[cfg(any(windows, test))]
fn install_line(shop: &Path, place: &Path) -> String {
    let (msi, log) = (shop.join("package.msi"), shop.join("install.log"));
    let exe = place.join("bin").join("Soranix.exe");
    let (msi, log, exe) = (msi.display(), log.display(), exe.display());
    // (a moment for this copy to end)
    format!(
        "/d /s /c \"ping -n 3 127.0.0.1 >nul & (msiexec /i \"{msi}\" /passive /norestart /le \"{log}\" \
         && start \"\" \"{exe}\" || start \"\" \"{exe}\" \"{FAILED}=The installer did not finish.\")\""
    )
}

/// After the last window has closed: lets the new version take over.
pub(super) fn hand_over() {
    let Some(place) = own_place().filter(|_| READY.load(Relaxed)) else { return };
    let shop = workshop(&place);
    #[cfg(windows)]
    if by_installer(&place) {
        use std::os::windows::process::CommandExt;
        let _ = std::fs::write(shop.join("done"), "");
        let mut c = std::process::Command::new("cmd.exe");
        c.raw_arg(install_line(&shop, &place)).creation_flags(0x0800_0000);
        without_our_paths(&mut c);
        let _ = c.spawn();
    } else {
        let mut c = std::process::Command::new(shop.join("new").join("bin").join("Soranix.exe"));
        c.arg(format!("{FINISH}{}", std::process::id()));
        without_our_paths(&mut c);
        let _ = c.spawn();
    }
    #[cfg(unix)]
    {
        // These systems let a program that runs be renamed.
        let mac = cfg!(target_os = "macos");
        let (new, old) = (shop.join(if mac { "Soranix.app" } else { "package" }), shop.join("old"));
        if std::fs::rename(&place, &old).is_ok() && std::fs::rename(&new, &place).is_err() {
            let _ = std::fs::rename(&old, &place);
        }
        let _ = std::fs::write(shop.join("done"), "");
        let start = if mac { "exec /usr/bin/open \"$1\"" } else { "exec \"$1\"" };
        let wait = format!("while kill -0 {} 2>/dev/null; do sleep 0.2; done; {start}", std::process::id());
        let mut c = std::process::Command::new("/bin/sh");
        c.args(["-c", &wait, "sh"]).arg(&place);
        without_our_paths(&mut c);
        let _ = c.spawn();
    }
}

impl App {
    /// What an update left behind: the old version, or the news that the new one didn't fit.
    pub(super) fn after_update(self: &Rc<Self>, args: &mut Vec<String>) {
        let mut why = None;
        args.retain(|a| {
            let failed = a.strip_prefix(FAILED);
            why = why.take().or(failed.map(|w| w.trim_start_matches('=').to_owned()));
            failed.is_none()
        });
        if let Some(why) = why {
            let a = self.clone();
            glib::timeout_add_local_once(Duration::from_secs(1), move || a.no_update(&why));
        }
        // A while after the start: this one runs, so the old one isn't needed any more.
        glib::timeout_add_local_once(Duration::from_secs(20), || {
            let Some(shop) = own_place().map(|p| workshop(&p)) else { return };
            if !BUSY.load(Relaxed) && shop.join("done").is_file() {
                std::thread::spawn(move || std::fs::remove_dir_all(shop));
            }
        });
    }
    fn no_update(&self, why: &str) {
        let text = format!(
            "Soranix could not be updated, so you still have {HAVE}.\n\n{why}\n\n\
             Open the page with the download?"
        );
        if self.confirm(&text) {
            catalog::open(&page_address());
        }
    }
    pub(super) fn updates(self: &Rc<Self>, asked: Asked) {
        let by_hand = asked == Asked::ByHand;
        if BUSY.load(Relaxed) {
            return;
        }
        if by_hand {
            self.flash("CHECKING FOR UPDATES...", 1500)
        }
        let client = self.services.client.clone();
        let a = self.clone();
        self.services.task(async move { ask(&client).await }, move |list| {
            let Some((list, newest)) = list.and_then(|l| version(l["version"].as_str()?).map(|v| (l, v))) else {
                let ask = "GitHub could not be asked for the newest version.\n\n\
                           Open the page with the releases?";
                if by_hand && a.confirm(ask) {
                    catalog::open(&page_address());
                }
                return;
            };
            if !is_newer(newest) {
                if by_hand {
                    a.info("No updates", &format!("You have the newest version of Soranix ({HAVE})."))
                }
                return;
            }
            match offered(&list, kind()) {
                Some(offer) => a.offer(offer, asked),
                None if by_hand => {
                    let ask = "There is a new version of Soranix, but its package for this system can't be \
                               installed from here.\n\nOpen the page with the releases?";
                    if a.confirm(ask) {
                        catalog::open(&page_address());
                    }
                }
                None => {}
            }
        });
    }
    fn offer(self: &Rc<Self>, offer: Offer, asked: Asked) {
        let name = offer.name();
        let now = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs());
        // ("No" quiets the check during the day; at every start it's asked again)
        let later = self.cfg.borrow().update_later.clone();
        let quiet = is_quiet(later.as_ref(), &name, now);
        let seen = self.windows[0].is_visible();
        if asked != Asked::ByHand && (!seen || asked == Asked::ByClock && quiet) {
            return;
        }
        let mut news = offer.news.clone();
        if !news.is_empty() {
            news.push_str("\n\n")
        }
        let place = own_place();
        let what = match place {
            Some(_) => format!(
                "Install it now? Soranix downloads it ({} MB), closes for a moment and opens again. \
                 Your settings and logins stay.",
                offer.size.div_ceil(1 << 20)
            ),
            None => "Open its page to download it?".into(),
        };
        let text = format!("Soranix {name} is available. You have {HAVE}.\n\n{news}{what}");
        if !self.confirm(&text) {
            self.cfg.borrow_mut().update_later = Some((name, now));
            return;
        }
        match place {
            Some(place) => self.install(offer, place),
            None => {
                catalog::open(&offer.page);
            }
        }
    }
    fn install(self: &Rc<Self>, offer: Offer, place: PathBuf) {
        if BUSY.swap(true, Relaxed) {
            return;
        }
        let (got, size) = (Arc::new(AtomicU64::new(0)), offer.size);
        // The player says how far it is.
        let (a, so_far) = (Rc::downgrade(self), got.clone());
        glib::timeout_add_local(Duration::from_millis(500), move || {
            let Some(a) = a.upgrade().filter(|_| BUSY.load(Relaxed)) else {
                return glib::ControlFlow::Break;
            };
            match so_far.load(Relaxed) {
                n if n < size => a.flash(&format!("DOWNLOADING UPDATE: {}%", n * 100 / size), 700),
                _ => a.flash("CHECKING THE UPDATE...", 700),
            }
            glib::ControlFlow::Continue
        });
        let client = self.services.client.clone();
        let a = self.clone();
        self.services.task(
            async move {
                let shop = workshop(&place);
                let work = async {
                    // The question may have been open for hours: what does the list say now?
                    let now = ask(&client).await.ok_or("GitHub could not be asked for the newest version.")?;
                    let offer = offered(&now, kind())
                        .filter(|o| is_newer(o.version))
                        .ok_or("This version is not offered any more.")?;
                    if shop.exists() {
                        tokio::fs::remove_dir_all(&shop).await?
                    }
                    tokio::fs::create_dir_all(&shop).await?;
                    let file = shop.join(if by_installer(&place) { "package.msi" } else { "package" });
                    fetch(&client, &offer, KEY, &file, &got).await?;
                    let to = shop.clone();
                    tokio::task::spawn_blocking(move || prepare(&file, &to)).await?
                };
                let done: Result<(), Failure> = work.await;
                if done.is_err() {
                    let _ = tokio::fs::remove_dir_all(&shop).await;
                }
                done.map_err(|e| e.to_string())
            },
            move |done| match done {
                Ok(()) => {
                    READY.store(true, Relaxed);
                    a.exit()
                }
                Err(why) => {
                    BUSY.store(false, Relaxed);
                    a.no_update(&why)
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(version: &str, (system, ending): Kind, release: &str) -> Value {
        let url = format!("https://github.com/{REPO}/releases/download/{release}/{FILE}{version}{ending}");
        json!({"version": version, "notes": "## News\n\n- **One** `thing`\n| a |\n",
               "platforms": {system: {"url": url, "size": 9, "signature": "x"}}})
    }
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("soranix-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn write(dir: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap()
        }
    }
    fn read(dir: &Path, name: &str) -> String {
        std::fs::read_to_string(dir.join(name)).unwrap_or_else(|_| "-".into())
    }
    #[test]
    fn what_the_list_offers() {
        let good = list("9.0.400", KIND, "rust-v9.0.400");
        let found = offered(&good, KIND).unwrap();
        assert_eq!((found.name().as_str(), found.news.as_str()), ("9.0.400", "News\n- One thing"));
        assert_eq!(found.file, format!("{FILE}9.0.400{}", KIND.1));
        assert!(found.page.ends_with("/releases/tag/rust-v9.0.400") && is_newer(found.version));
        assert!(!is_newer(version(HAVE).unwrap()));
        // Nothing for this system, from somebody else, under another name or version, or no list at all.
        assert_eq!(offered(&good, INSTALLER), None);
        let but = |url: &str| {
            let mut l = good.clone();
            l["platforms"][KIND.0]["url"] = json!(url);
            offered(&l, KIND)
        };
        let file = &found.file;
        assert_eq!(but(&format!("https://github.com/someone/else/releases/download/x/{file}")), None);
        assert_eq!(but(&format!("https://github.com/{REPO}/releases/download/../../../x/{file}")), None);
        assert_eq!(but(&format!("https://github.com/{REPO}/releases/download//{file}")), None);
        assert_eq!(but(&found.url.replace("https", "http")), None);
        assert_eq!(but(&found.url.replace("9.0.400", "9.0.399")), None);
        assert!(is_quiet(Some(&("9.0.400".into(), 1_000)), "9.0.400", 1_000));
        assert!(!is_quiet(Some(&("9.0.400".into(), 1_000)), "9.0.400", 87_400));
        assert!(!is_quiet(Some(&("9.0.400".into(), u64::MAX)), "9.0.400", 1_000));
        assert_eq!(offered(&json!({"message": "rate limit"}), KIND), None);
        assert_eq!(version("x86"), None);
        // The key is one.
        PublicKey::from_base64(KEY).unwrap();
        // What writes the list calls the packages the same.
        let signer = include_str!("../../../../scripts/sign-update/src/main.rs");
        for (system, ending) in [KIND, INSTALLER] {
            assert!(signer.contains(&format!("(\"{ending}\", \"{system}\")")), "{system}")
        }
        // The packages are really called that.
        let scripts = [
            include_str!("../../../../.github/workflows/build-rust.yml"),
            include_str!("../../../../scripts/build-appimage.sh"),
            include_str!("../../../../scripts/build-mac.sh"),
            include_str!("../../../../scripts/build-msi.ps1"),
        ];
        assert!(scripts[3].contains("Soranix-Rust-$version-windows-x64.msi") && scripts[3].contains("share\\soranix\\installed"));
        assert!(scripts[0].contains("Soranix-Rust-$version-windows-x64.zip"));
        assert!(scripts[1].contains("Soranix-Rust-${VERSION}-linux-x86_64.AppImage"));
        assert!(scripts[2].contains("Soranix-Rust-${VERSION}-macOS-${ARCH}.dmg"));
    }
    #[tokio::test]
    async fn only_with_our_signature() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/x", server.local_addr().unwrap());
        let says = Arc::new(AtomicBool::new(false));
        let other = says.clone();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = server.accept().await.unwrap();
                let _ = s.read(&mut [0; 2048]).await;
                let text = if other.load(Relaxed) { "jello" } else { "hello" };
                let head = "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\n";
                let _ = s.write_all(format!("{head}{text}").as_bytes()).await;
            }
        });
        let dir = folder("fetch");
        // (made with scripts/sign-update and a key that is used nowhere else, for a file with "hello")
        const TEST_KEY: &str = "RWQOi7p0L8/3T4SfpTHZfNDaKB9jhR6OTYd7CIi6pUs6n4gh3IT5lJbe";
        const HELLO: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IFNvcmFuaXggdXBkYXRlClJVUU9pN3AwTDgvM1Q4eGcwSEZzb0ZlcUNxZytiTEUwUW9DZlpBeGk4cHNyVVhEdC8zVzk1YkxaeGllNEZNR2IyNFdkbDBOcGlBbkVyOEJUU2Y0NHczL1FjWG1xbU5rSUNRcz0KdHJ1c3RlZCBjb21tZW50OiBmaWxlOlNvcmFuaXgtUnVzdC0yLjAuMC13aW5kb3dzLXg2NC56aXAKdS84aW5BRmJ4WlBDd1hqNkxFdTJHQ09lRTIvVGtzUWZ0ckpqMm1qcWdKVnNPSWw4UkJCSUV6cTVCamZPRHJTUVRqU3R3WTAvTWk3VHFpOGxqNFd3REE9PQo=";
        let offer = |file: &str, size| Offer {
            version: [2, 0, 0],
            page: String::new(),
            news: String::new(),
            url: url.clone(),
            size,
            file: file.into(),
            signature: HELLO.into(),
        };
        let name = "Soranix-Rust-2.0.0-windows-x64.zip";
        let (client, got) = (reqwest::Client::new(), AtomicU64::new(0));
        fetch(&client, &offer(name, 5), TEST_KEY, &dir.join("a"), &got).await.unwrap();
        assert_eq!((read(&dir, "a").as_str(), got.load(Relaxed)), ("hello", 5));
        // Another key, another name, another size, another content.
        assert!(fetch(&client, &offer(name, 5), KEY, &dir.join("b"), &got).await.is_err());
        let renamed = offer(&name.replace("2.0.0", "3.0.0"), 5);
        assert!(fetch(&client, &renamed, TEST_KEY, &dir.join("c"), &got).await.is_err());
        assert!(fetch(&client, &offer(name, 4), TEST_KEY, &dir.join("d"), &got).await.is_err());
        says.store(true, Relaxed);
        let changed = fetch(&client, &offer(name, 5), TEST_KEY, &dir.join("e"), &got).await;
        assert!(changed.unwrap_err().to_string().contains("isn't signed"));
        std::fs::remove_dir_all(dir).unwrap()
    }
    #[test]
    fn unpacks_inside_its_folder() {
        use std::io::Write;
        let dir = folder("unpack");
        let pack = |names: &[&str]| {
            let mut z = zip::ZipWriter::new(std::fs::File::create(dir.join("z")).unwrap());
            for n in names {
                z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(b"x").unwrap()
            }
            z.finish().unwrap();
        };
        pack(&["Soranix-Rust/bin/Soranix.exe", "Soranix-Rust/lib/a/b.dll"]);
        unpack(&dir.join("z"), &dir.join("new")).unwrap();
        assert_eq!((read(&dir, "new/bin/Soranix.exe"), read(&dir, "new/lib/a/b.dll")), ("x".into(), "x".into()));
        pack(&["Soranix-Rust/../../../out"]);
        assert!(unpack(&dir.join("z"), &dir.join("new")).is_err());
        std::fs::remove_dir_all(dir).unwrap()
    }
    #[test]
    fn swaps_all_or_nothing() {
        let dir = folder("swap");
        let old = [
            ("bin/Soranix.exe", "old"),
            ("bin/gone.dll", "old"),
            ("bin/yt-dlp.exe", "mine"),
            ("lib/a.dll", "old"),
            ("lib/stale.dll", "old"),
            ("share/x", "old"),
            ("Start Soranix.cmd", "old"),
            ("Soranix Data/settings.json", "mine"),
            ("my notes.txt", "mine"),
        ];
        let new = [
            ("Soranix Update/new/bin/Soranix.exe", "new"),
            ("Soranix Update/new/bin/more.dll", "new"),
            ("Soranix Update/new/lib/a.dll", "new"),
            ("Soranix Update/new/share/x", "new"),
            ("Soranix Update/new/Start Soranix.cmd", "new"),
            ("Soranix Update/new/Soranix Data/settings.json", "not this"),
        ];
        write(&dir, &old);
        write(&dir, &new);
        // Something is in the way of the last step: all is as it was.
        write(&dir, &[("Soranix Update/old/bin/Soranix.exe/in the way", "")]);
        assert!(swap(&dir).is_err());
        for (name, text) in old.iter().chain(&new) {
            assert_eq!(read(&dir, name), *text, "{name}")
        }
        std::fs::remove_dir_all(dir.join("Soranix Update/old")).unwrap();
        swap(&dir).unwrap();
        for (name, text) in [
            ("bin/Soranix.exe", "new"),
            ("bin/more.dll", "new"),
            ("bin/gone.dll", "-"),
            ("bin/yt-dlp.exe", "mine"),
            ("lib/a.dll", "new"),
            ("lib/stale.dll", "-"),
            ("share/x", "new"),
            ("Start Soranix.cmd", "new"),
            ("Soranix Data/settings.json", "mine"),
            ("my notes.txt", "mine"),
        ] {
            assert_eq!(read(&dir, name), text, "{name}")
        }
        std::fs::remove_dir_all(dir).unwrap()
    }
}
