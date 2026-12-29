//! Getting one song as a file. Two free programs do the work: yt-dlp gets the sound from YouTube
//! Music, ffmpeg writes the title, the artist and the cover into it and makes MP3s. Neither comes
//! with Soranix: copies that are already here are used, else they are fetched once from their
//! official releases and checked against the SHA-256 that is published there.
//!
//! Only YouTube's own ids reach yt-dlp, and both programs get their arguments as a list, without
//! a shell: nothing in a song's name can run as a command.
use super::super::{catalog, root, services, Services, Track, YT};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

const YT_DLP: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/";
const YT_DLP_FILE: &str = if cfg!(windows) {
    "yt-dlp.exe"
} else if cfg!(target_os = "macos") {
    "yt-dlp_macos"
} else if cfg!(target_arch = "aarch64") {
    "yt-dlp_linux_aarch64"
} else {
    "yt-dlp_linux"
};
const FFMPEG: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/";
const FFMPEG_FILE: &str = "ffmpeg-master-latest-win64-gpl.zip";
/// No tool is nearly as big as this.
const TOO_BIG: u64 = 600 * 1024 * 1024;

fn file_of(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}
/// Where Soranix keeps its own copy.
fn own(name: &str) -> PathBuf {
    root().join("tools").join(file_of(name))
}
fn find(name: &str) -> Option<PathBuf> {
    let file = file_of(name);
    let beside = std::env::current_exe().ok().map(|e| e.with_file_name(&file));
    // (the ones that the other Soranix fetched)
    let other = std::env::var_os("APPDATA")
        .filter(|_| cfg!(windows))
        .map(|d| Path::new(&d).join("Soranix").join("tools").join(&file));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let more = std::env::split_paths(&path).filter(|d| d.is_absolute()).map(|d| d.join(&file));
    [Some(own(name)), beside, other]
        .into_iter()
        .flatten()
        .chain(more)
        .find(|p| p.is_file())
}
#[derive(Clone, Debug, Default)]
pub struct Tools {
    pub yt_dlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
}
impl Tools {
    pub fn look() -> Self {
        Self { yt_dlp: find("yt-dlp"), ffmpeg: find("ffmpeg") }
    }
    pub fn ready(&self) -> bool {
        self.yt_dlp.is_some() && self.ffmpeg.is_some()
    }
    /// What the first download has to fetch, in words.
    pub fn missing(&self) -> String {
        let mut all = vec![];
        if self.yt_dlp.is_none() {
            all.push("yt-dlp (about 23 MB)")
        }
        if self.ffmpeg.is_none() {
            all.push("ffmpeg (about 200 MB)")
        }
        all.join(" and ")
    }
}
pub async fn version(yt_dlp: PathBuf) -> Option<String> {
    let mut text = String::new();
    let (ok, _) = run(&yt_dlp, &["--version".into()], |l| text = l.to_owned()).await.ok()?;
    let fits = text.len() < 40 && text.starts_with(|c: char| c.is_ascii_digit());
    (ok && fits).then_some(text)
}

type Tell<'a> = &'a (dyn Fn(String) + Send + Sync);
/// The fingerprint of `file` in a release's list of them.
fn fingerprint(list: &str, file: &str) -> Option<String> {
    let line = list.lines().find(|l| {
        l.split_whitespace().last().map(|n| n.trim_start_matches('*')) == Some(file)
    })?;
    let hash = line.split_whitespace().next()?.to_ascii_lowercase();
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
}
/// A file of a release, kept only when its fingerprint is the published one.
async fn fetch(
    (base, file, sums): (&str, &str, &str),
    name: &str,
    dir: &Path,
    tell: Tell<'_>,
) -> Result<tempfile::NamedTempFile, String> {
    let lost = |_| format!("Could not download {name}. Check your connection.");
    let client = reqwest::Client::builder()
        .user_agent("Soranix-Downloads")
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(lost)?;
    let get = |file: &str| client.get(format!("{base}{file}")).send();
    let list = get(sums).await.and_then(|r| r.error_for_status()).map_err(lost)?;
    let list = catalog::read_bounded(list, 1024 * 1024).await.unwrap_or_default();
    let expect = fingerprint(&String::from_utf8_lossy(&list), file)
        .ok_or_else(|| format!("The release of {name} lists no fingerprint for it."))?;
    let mut r = get(file).await.and_then(|r| r.error_for_status()).map_err(lost)?;
    let all = r.content_length().unwrap_or(0);
    let write = |e: std::io::Error| format!("Could not save {name}: {}", e.kind());
    let mut to = tempfile::NamedTempFile::new_in(dir).map_err(write)?;
    let (mut hash, mut got, mut last) = (Sha256::new(), 0u64, u64::MAX);
    while let Some(part) = r.chunk().await.map_err(lost)? {
        got += part.len() as u64;
        if got > TOO_BIG {
            return Err(format!("{name} is much bigger than it should be."));
        }
        hash.update(&part);
        std::io::Write::write_all(&mut to, &part).map_err(write)?;
        let percent = (got * 100).checked_div(all).unwrap_or(0);
        if percent != last {
            last = percent;
            tell(format!("Getting {name}: {percent}% ({} MB)", got / 1_048_576))
        }
    }
    if format!("{:x}", hash.finalize()) != expect {
        return Err(format!("{name} is not what its release says, so it was not kept."));
    }
    Ok(to)
}
/// Puts a new program in its place.
fn keep(file: tempfile::NamedTempFile, name: &str) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(file.path(), PermissionsExt::from_mode(0o755));
    }
    file.persist(own(name))
        .map(|_| ())
        .map_err(|e| format!("Could not save {name}: {}", e.error.kind()))
}
/// `ffmpeg.exe` out of the archive it comes in.
fn unpack(archive: std::fs::File, dir: &Path) -> Result<tempfile::NamedTempFile, String> {
    const BAD: &str = "The ffmpeg that was downloaded could not be unpacked.";
    let mut zip = zip::ZipArchive::new(archive).map_err(|_| BAD)?;
    let at = (0..zip.len())
        .find(|&i| zip.by_index(i).is_ok_and(|f| f.name().ends_with("/bin/ffmpeg.exe")))
        .ok_or(BAD)?;
    let mut to = tempfile::NamedTempFile::new_in(dir).map_err(|_| BAD)?;
    let from = zip.by_index(at).map_err(|_| BAD)?;
    std::io::copy(&mut std::io::Read::take(from, TOO_BIG), &mut to).map_err(|_| BAD)?;
    Ok(to)
}
/// Fetches what is missing; `renew`: yt-dlp also when it is there.
pub async fn install(renew: bool, tell: Tell<'_>) -> Result<Tools, String> {
    let dir = root().join("tools");
    std::fs::create_dir_all(&dir).map_err(|_| "Could not make the folder for the tools.")?;
    let now = Tools::look();
    if renew || now.yt_dlp.is_none() {
        let from = (YT_DLP, YT_DLP_FILE, "SHA2-256SUMS");
        keep(fetch(from, "yt-dlp", &dir, tell).await?, "yt-dlp")?
    }
    if now.ffmpeg.is_none() {
        if !cfg!(windows) {
            return Err("ffmpeg is needed: install it with your system's package manager (on a \
                        Mac: brew install ffmpeg), then try again."
                .into());
        }
        let archive = fetch((FFMPEG, FFMPEG_FILE, "checksums.sha256"), "ffmpeg", &dir, tell).await?;
        tell("Unpacking ffmpeg...".into());
        let file = archive.reopen().map_err(|_| "Could not open ffmpeg's archive.")?;
        let out = tokio::task::spawn_blocking(move || unpack(file, &dir))
            .await
            .map_err(|_| "Could not unpack ffmpeg.")??;
        keep(out, "ffmpeg")?
    }
    Ok(Tools::look())
}

/// Runs a program without a window. `line` gets each line it says. Returns whether it went well,
/// and its complaints. It ends with everything it started when this is dropped.
async fn run(
    exe: &Path,
    args: &[OsString],
    mut line: impl FnMut(&str),
) -> Result<(bool, String), String> {
    let mut c = tokio::process::Command::new(exe);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    super::super::package::clean_tokio_env(&mut c);
    c.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let name = exe.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut child = c.spawn().map_err(|_| format!("{name} could not be started."))?;
    #[cfg(windows)]
    let _job = child.raw_handle().map(super::super::tap::Job::of);
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let (tell, mut told) = tokio::sync::mpsc::unbounded_channel::<(bool, String)>();
    async fn read(
        from: Option<impl AsyncRead + Unpin>,
        bad: bool,
        tell: tokio::sync::mpsc::UnboundedSender<(bool, String)>,
    ) {
        let Some(from) = from else { return };
        let (mut from, mut text) = (BufReader::new(from), vec![]);
        while from.read_until(b'\n', &mut text).await.is_ok_and(|n| n > 0) {
            let _ = tell.send((bad, String::from_utf8_lossy(&text).trim().to_owned()));
            text.clear()
        }
    }
    let mut complaints = String::new();
    let hear = async {
        while let Some((bad, text)) = told.recv().await {
            if bad && complaints.len() < 20_000 {
                complaints.push_str(&text);
                complaints.push('\n')
            }
            line(&text)
        }
    };
    tokio::join!(read(out, false, tell.clone()), read(err, true, tell), hear);
    let end = child.wait().await.map_err(|_| format!("{name} did not finish."))?;
    Ok((end.success(), complaints))
}
/// What a program complained about, in one line.
fn complaint(text: &str) -> String {
    let lines = || text.lines().map(str::trim).filter(|l| !l.is_empty());
    let last = lines().rfind(|l| l.starts_with("ERROR:")).or(lines().next_back());
    let mut l = last.unwrap_or("it did not work").trim_start_matches("ERROR:").trim();
    // "[youtube] dQw4w9WgXcQ: Video unavailable"
    if let Some(rest) = l.strip_prefix('[').and_then(|l| l.split_once("] ")) {
        l = rest.1;
        if let Some((id, rest)) = l.split_once(": ") {
            if catalog::valid_id(YT, id) {
                l = rest
            }
        }
    }
    l.chars().take(200).collect()
}

/// A folder for the pieces of one song. When a download is stopped its programs need a moment to
/// let go of their files: they are cleared away as soon as that is possible.
struct Work(PathBuf);
impl Work {
    const NAME: &str = "soranix-dl-";
    fn new() -> std::io::Result<Self> {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(Self::sweep);
        let dir = tempfile::Builder::new().prefix(Self::NAME).tempdir()?;
        Ok(Self(dir.keep()))
    }
    /// Clears away what a Soranix that ended in the middle of a download left, a day later.
    fn sweep() {
        let old = |f: &std::fs::DirEntry| {
            let at = f.metadata().ok().filter(|m| m.is_dir()).and_then(|m| m.modified().ok());
            at.and_then(|at| at.elapsed().ok()).is_some_and(|t| t.as_secs() > 86_400)
        };
        for f in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
            if f.file_name().to_string_lossy().starts_with(Self::NAME) && old(&f) {
                let _ = std::fs::remove_dir_all(f.path());
            }
        }
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        let dir = std::mem::take(&mut self.0);
        if std::fs::remove_dir_all(&dir).is_err() {
            std::thread::spawn(move || {
                for _ in 0..20 {
                    std::thread::sleep(Duration::from_millis(250));
                    if std::fs::remove_dir_all(&dir).is_ok() || !dir.exists() {
                        return;
                    }
                }
            });
        }
    }
}

/// How a song is doing.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Load(u8),
    /// YouTube asked to slow down.
    Slow,
    Tags,
}
pub type Say<'a> = &'a (dyn Fn(Step) + Send + Sync);
pub struct Plan {
    pub tools: Tools,
    pub dir: PathBuf,
    pub mp3: bool,
}
/// A song with its video on YouTube Music (nothing for songs of one's own server).
pub struct Wish {
    pub song: Track,
    pub video: String,
    /// Its place in the list, from 1.
    pub place: usize,
    /// The list's name, for songs that don't say their album.
    pub list: String,
}
pub struct Saved {
    pub file: PathBuf,
    /// It was not there before.
    pub new: bool,
    /// "129 kbps"
    pub note: String,
}
pub fn on_server(t: &Track) -> bool {
    matches!(t.service, 1 | 2 | services::JF)
}
fn how_much(line: &str) -> Option<u8> {
    let mut n = line.strip_prefix("SXP ")?.split(' ').map(|n| n.parse::<f64>().ok());
    let got = n.next()??;
    let all = n.flatten().find(|n| *n > 0.)?;
    Some((got * 100. / all).clamp(0., 99.) as u8)
}
/// What yt-dlp is told, to put the sound of a video in `dir` as "a.<kind>".
fn ask(video: &str, mp3: bool, dir: &Path, ffmpeg: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "--ignore-config",
        "--no-plugin-dirs",
        "--no-playlist",
        "--no-warnings",
        "--no-mtime",
        "--no-part",
        "--socket-timeout",
        "20",
        "--no-simulate",
        "--print",
        "after_move:SXJ %(.{abr,ext,genre,upload_date})j",
        "--progress",
        "--newline",
        "--progress-template",
        "download:SXP %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s",
        "-f",
        if mp3 { "bestaudio" } else { "bestaudio[ext=m4a]/bestaudio" },
    ]
    .map(OsString::from)
    .into();
    args.extend(["--ffmpeg-location".into(), ffmpeg.into()]);
    args.extend(["-o".into(), dir.join("a.%(ext)s").into(), "--".into()]);
    args.push(format!("https://www.youtube.com/watch?v={video}").into());
    args
}
/// What ffmpeg is told: the sound as it is when it is of the kind that is wanted, the middle
/// square of the picture, and what the song is called.
fn dress(from: &Path, cover: Option<&Path>, about: &[(&str, String)], to: &Path) -> Vec<OsString> {
    let end = |p: &Path| p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let (was, mp3) = (end(from), end(to) == "mp3");
    let mut args: Vec<OsString> = vec![];
    let mut add = |all: &[&str]| args.extend(all.iter().map(OsString::from));
    add(&["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"]);
    args.push(from.into());
    if let Some(cover) = cover {
        args.extend(["-i".into(), cover.into()])
    }
    let mut add = |all: &[&str]| args.extend(all.iter().map(OsString::from));
    add(&["-map", "0:a:0"]);
    if cover.is_some() {
        let square = "crop='min(iw,ih)':'min(iw,ih)',scale=600:600";
        add(&["-map", "1:v:0", "-c:v", "mjpeg", "-q:v", "3", "-filter:v", square]);
        add(&["-disposition:v:0", "attached_pic"])
    }
    match (mp3, was.as_str()) {
        (true, "mp3") | (false, "m4a" | "mp4") => add(&["-c:a", "copy"]),
        (true, _) => add(&["-c:a", "libmp3lame", "-q:a", "0"]),
        _ => add(&["-c:a", "aac", "-b:a", "256k"]),
    }
    add(if mp3 { &["-id3v2_version", "3"] } else { &["-movflags", "+faststart"] });
    for (name, value) in about.iter().filter(|(_, v)| !v.trim().is_empty()) {
        let value: String = value.chars().filter(|c| !c.is_control()).take(500).collect();
        add(&["-metadata", &format!("{name}={value}")])
    }
    args.push(to.into());
    args
}
async fn picture(s: &Services, w: &Wish) -> Option<Vec<u8>> {
    let good = |b: &[u8]| b.len() > 500;
    let of_video = w.song.cover.is_empty() || w.song.cover.contains("ytimg.com/vi");
    if !of_video {
        if let Some(b) = s.cover(&w.song).await.filter(|b| good(b)) {
            return Some(b.to_vec());
        }
    }
    // (the big ones have no black bars, but not every video has them)
    for size in ["maxresdefault", "hq720", "hqdefault"] {
        let link = format!("https://i.ytimg.com/vi/{}/{size}.jpg", w.video);
        if let Some(b) = s.face(&link).await.filter(|b| good(b)) {
            return Some(b);
        }
    }
    None
}
/// The name of a song's file, without its kind.
pub fn name_of(t: &Track) -> String {
    services::file_name(&t.label())
}
/// Saves one song, unless it is there already.
pub async fn song(s: &Services, plan: &Plan, w: &Wish, say: Say<'_>) -> Result<Saved, String> {
    if on_server(&w.song) {
        let load = |n| say(Step::Load(n));
        let (file, new) = s.download(&w.song, plan.dir.clone(), &load).await?;
        return Ok(Saved { file, new, note: String::new() });
    }
    let kind = if plan.mp3 { "mp3" } else { "m4a" };
    let file = plan.dir.join(format!("{}.{kind}", name_of(&w.song)));
    if file.exists() {
        return Ok(Saved { file, new: false, note: String::new() });
    }
    let (Some(yt_dlp), Some(ffmpeg)) = (&plan.tools.yt_dlp, &plan.tools.ffmpeg) else {
        return Err("yt-dlp and ffmpeg are not there yet.".into());
    };
    if !catalog::valid_id(YT, &w.video) {
        return Err("This song has no video on YouTube Music.".into());
    }
    let write = |e: std::io::Error| format!("Could not write the file: {}", e.kind());
    let work = Work::new().map_err(write)?;
    let args = ask(&w.video, plan.mp3, work.path(), ffmpeg);
    let (mut slowed, mut refused) = (false, 0);
    let info = loop {
        say(Step::Load(0));
        let (mut info, mut last) = (Value::Null, 0);
        let (ok, complaints) = run(yt_dlp, &args, |l| {
            if let Some(v) = l.strip_prefix("SXJ ") {
                info = serde_json::from_str(v).unwrap_or_default()
            } else if let Some(n) = how_much(l).filter(|n| *n != last) {
                last = n;
                say(Step::Load(n))
            }
        })
        .await?;
        if ok {
            break info;
        }
        let text = complaints.to_lowercase();
        let slow = text.contains("http error 429") || text.contains("too many requests");
        // (YouTube refuses a song now and then that it gives a moment later)
        if text.contains("http error 403") {
            if refused == 3 {
                return Err("YouTube refused it, try it again later".into());
            }
            refused += 1;
            tokio::time::sleep(Duration::from_secs(refused)).await;
            continue;
        }
        if !slow || std::mem::replace(&mut slowed, true) {
            return Err(complaint(&complaints));
        }
        // (one wait and one more try: YouTube is not hammered)
        say(Step::Slow);
        tokio::time::sleep(Duration::from_secs(30)).await
    };
    let sound = std::fs::read_dir(work.path())
        .map_err(write)?
        .flatten()
        .map(|f| f.path())
        .find(|p| p.file_stem().is_some_and(|n| n == "a"))
        .ok_or("yt-dlp saved nothing.")?;
    say(Step::Tags);
    let cover = match picture(s, w).await {
        Some(b) => {
            let to = work.path().join("cover");
            std::fs::write(&to, b).ok().map(|_| to)
        }
        None => None,
    };
    let text = |k: &str| info[k].as_str().unwrap_or("").to_owned();
    let t = &w.song;
    let album = if t.album.is_empty() { &w.list } else { &t.album };
    let about = [
        ("title", t.title.clone()),
        ("artist", t.artist.clone()),
        ("album_artist", t.artist.clone()),
        ("album", album.clone()),
        ("track", w.place.to_string()),
        ("genre", text("genre")),
        ("date", text("upload_date").chars().take(4).collect()),
        ("comment", format!("https://music.youtube.com/watch?v={}", w.video)),
    ];
    let out = work.path().join(format!("out.{kind}"));
    let (mut ok, mut why) = run(ffmpeg, &dress(&sound, cover.as_deref(), &about, &out), |_| ()).await?;
    if !ok && cover.is_some() {
        // (a picture it can't read is no reason to lose the song)
        (ok, why) = run(ffmpeg, &dress(&sound, None, &about, &out), |_| ()).await?
    }
    if !ok {
        return Err(format!("ffmpeg: {}", complaint(&why)));
    }
    let to = tempfile::NamedTempFile::new_in(&plan.dir).map_err(write)?;
    tokio::fs::copy(&out, to.path()).await.map_err(write)?;
    let new = match to.persist_noclobber(&file) {
        Ok(_) => true,
        Err(_) if file.exists() => false,
        Err(e) => return Err(write(e.error)),
    };
    let same = sound.extension().is_some_and(|e| e == kind || (e == "mp4" && kind == "m4a"));
    let note = info["abr"].as_f64().map_or(String::new(), |n| {
        format!("{n:.0} kbps{}", if same { "" } else { ", converted" })
    });
    Ok(Saved { file, new, note })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tool_is_only_kept_when_its_fingerprint_is_right() {
        let hash = "a".repeat(64);
        let list = format!("{hash}  yt-dlp\n{}  yt-dlp.exe\nshort *zip\n", "B".repeat(64));
        assert_eq!(fingerprint(&list, "yt-dlp").as_deref(), Some(&*hash));
        assert_eq!(fingerprint(&list, "yt-dlp.exe"), Some("b".repeat(64)));
        assert_eq!(fingerprint(&list, "zip"), None);
        assert_eq!(fingerprint(&list, "yt-dlp.ex"), None);
        // A pretend release: one file as published, one that was changed on its way.
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let got = rt.block_on(async {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}/", l.local_addr().unwrap());
            tokio::spawn(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                loop {
                    let (mut c, _) = l.accept().await.unwrap();
                    let mut b = [0; 2048];
                    let n = c.read(&mut b).await.unwrap();
                    let asked = String::from_utf8_lossy(&b[..n]).into_owned();
                    let body = if asked.starts_with("GET /sums ") {
                        let h = format!("{:x}", Sha256::digest(b"a tool"));
                        format!("{h}  good\n{h} *bad\n")
                    } else if asked.starts_with("GET /good ") {
                        "a tool".into()
                    } else {
                        "a t00l".into()
                    };
                    let head = "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length:";
                    let answer = format!("{head} {}\r\n\r\n{body}", body.len());
                    c.write_all(answer.as_bytes()).await.unwrap()
                }
            });
            let quiet = |_| ();
            let good = fetch((&base, "good", "sums"), "it", dir.path(), &quiet).await;
            let bad = fetch((&base, "bad", "sums"), "it", dir.path(), &quiet).await;
            (std::fs::read(good.unwrap().path()).unwrap(), bad.is_err())
        });
        assert_eq!(got, (b"a tool".to_vec(), true));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "nothing is left behind");
    }
    #[test]
    fn ffmpeg_comes_out_of_its_archive() {
        use std::io::{Read, Write};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, text) in [("x/bin/ffplay.exe", "no"), ("x/bin/ffmpeg.exe", "yes")] {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(text.as_bytes()).unwrap()
        }
        z.finish().unwrap();
        let mut text = String::new();
        let out = unpack(std::fs::File::open(&path).unwrap(), dir.path()).unwrap();
        out.reopen().unwrap().read_to_string(&mut text).unwrap();
        assert_eq!(text, "yes");
        std::fs::write(&path, "no archive").unwrap();
        assert!(unpack(std::fs::File::open(&path).unwrap(), dir.path()).is_err())
    }
    #[test]
    fn the_pieces_of_a_song_are_cleared_away_later_when_they_are_in_use() {
        let work = Work::new().unwrap();
        let dir = work.path().to_owned();
        std::fs::write(dir.join("a.m4a"), "x").unwrap();
        #[cfg(windows)]
        let held = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new().read(true).share_mode(0).open(dir.join("a.m4a")).unwrap()
        };
        drop(work);
        #[cfg(windows)]
        {
            assert!(dir.exists());
            drop(held)
        }
        let gone = (0..40).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            !dir.exists()
        });
        assert!(gone)
    }
    #[test]
    fn what_the_tools_are_told_and_say() {
        let said = |a: Vec<OsString>| -> Vec<String> {
            a.into_iter().map(|a| a.to_string_lossy().into_owned()).collect()
        };
        let args = said(ask("dQw4w9WgXcQ", false, Path::new("d"), Path::new("f")));
        assert_eq!(args[args.len() - 2..], ["--", "https://www.youtube.com/watch?v=dQw4w9WgXcQ"]);
        let about = [("title", "-y \"x\" & del\n".to_owned()), ("album", " ".into())];
        let copy = said(dress(Path::new("a.m4a"), None, &about, Path::new("o.m4a")));
        assert!(copy.windows(2).any(|w| w == ["-c:a", "copy"]));
        assert!(copy.contains(&"title=-y \"x\" & del".into()) && !copy.iter().any(|a| a.starts_with("album")));
        let mp3 = said(dress(Path::new("a.webm"), Some(Path::new("c")), &about, Path::new("o.mp3")));
        assert!(mp3.contains(&"libmp3lame".into()) && mp3.contains(&"attached_pic".into()));
        assert_eq!(how_much("SXP 50 200 NA"), Some(25));
        assert_eq!(how_much("SXP 50 NA 100.5"), Some(49));
        assert_eq!(how_much("SXP 50 NA NA"), None);
        let text = "WARNING: x\nERROR: [youtube] dQw4w9WgXcQ: Video unavailable\n";
        assert_eq!(complaint(text), "Video unavailable");
        assert_eq!(complaint(""), "it did not work")
    }
}
