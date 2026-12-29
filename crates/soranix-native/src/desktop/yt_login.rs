//! The YouTube Music sign-in: a browser window with Google's own page, and the login it leaves.
//! Only YouTube's own cookies are kept, locked by the system (see `vault`), and they are only
//! ever sent to music.youtube.com and, for the comments, www.youtube.com. Songs are still asked
//! for without them.
use super::sp_browser::{find_chromium_browser, free_local_port, shutdown_browser, CdpWs};
use super::*;
use soranix_core::yt_comments::YtCommentsClient;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::Instant;
type Result<T> = std::result::Result<T, &'static str>;

const HOST: &str = "https://music.youtube.com";
const SIGN_IN: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";
pub const CANCELLED: &str = "YouTube Music sign-in was cancelled.";
const SIGNED_OUT: &str =
    "Google ended this sign-in. Choose Log out in the side bar, then sign in again.";
/// Where the requests go. The tests have a server of their own.
fn address() -> String {
    #[cfg(test)]
    if let Some(at) = AT.lock().unwrap().clone() {
        return at;
    }
    HOST.into()
}
/// The browser's folder while signing in. It is removed again right after.
const FOLDER: &str = "soranix-yt-sign-in-";

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Login {
    cookies: Vec<(String, String)>,
    /// Which of the accounts in the browser, and which channel of it, was chosen.
    #[serde(default)]
    index: u32,
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    pub name: String,
}
static ME: Mutex<Option<Login>> = Mutex::new(None);

fn path() -> PathBuf {
    root().join("youtube_music_session.json")
}
/// Reads the login of an earlier run.
pub fn restore() {
    if let Some(l) = vault::load::<Login>(&path()).filter(|l| l.key().is_some()) {
        *ME.lock().unwrap() = Some(l);
    }
    // What a sign-in left behind that was broken off by closing Soranix.
    std::thread::spawn(|| {
        for f in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
            if f.file_name().to_string_lossy().starts_with(FOLDER) {
                let _ = std::fs::remove_dir_all(f.path());
            }
        }
    });
}
/// The name of the account, if there is one.
pub fn name() -> Option<String> {
    ME.lock().unwrap().as_ref().map(|l| l.name.clone())
}
pub fn keep(login: Login) {
    yt_thumbs::forget();
    vault::save(&path(), &login);
    *ME.lock().unwrap() = Some(login);
}
pub fn forget() {
    yt_thumbs::forget();
    *ME.lock().unwrap() = None;
    let _ = std::fs::remove_file(path());
}

impl Login {
    fn key(&self) -> Option<&str> {
        ["__Secure-3PAPISID", "SAPISID"].iter().find_map(|want| {
            let (_, v) = self.cookies.iter().find(|(n, _)| n == want)?;
            Some(v.as_str())
        })
    }
    /// Takes over the newer values Google sends along. True if one of them has to be kept.
    fn renew<'a>(&mut self, set: impl Iterator<Item = &'a str>) -> bool {
        let mut worth = false;
        for line in set {
            let Some((name, value)) = line.split(';').next().and_then(|c| c.split_once('=')) else {
                continue;
            };
            let (name, value) = (name.trim(), value.trim());
            if value.is_empty() || value == "EXPIRED" {
                continue;
            }
            if let Some(c) = self.cookies.iter_mut().find(|c| c.0 == name && c.1 != value) {
                c.1 = value.into();
                worth |= !name.contains("SIDCC"); // (that one is new in every answer)
            }
        }
        worth
    }
    /// Says who asks, in the headers.
    fn signed(&self, ask: reqwest::RequestBuilder) -> Result<reqwest::RequestBuilder> {
        let key = self.key().ok_or(SIGNED_OUT)?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let proof = soranix_core::yt_comments::compute_sapisid_hash(key, HOST, now);
        let cookies: Vec<_> = self.cookies.iter().map(|(n, v)| format!("{n}={v}")).collect();
        let mut ask = ask
            .header("Origin", HOST)
            .header("X-Origin", HOST)
            .header("Cookie", cookies.join("; "))
            .header("Authorization", proof)
            .header("X-Goog-AuthUser", self.index.to_string());
        if let Some(c) = &self.channel {
            ask = ask.header("X-Goog-PageId", c);
        }
        Ok(ask)
    }
    /// Sends a playlist's picture, in two steps. Gives YouTube's name for it.
    async fn upload(&self, jpeg: &[u8]) -> Result<String> {
        const BAD: &str = "YouTube Music did not take the picture";
        let at = format!("{}/playlist_image_upload/playlist_custom_thumbnail", address());
        let ask = catalog::client()?
            .post(at)
            .header("X-Goog-Upload-Command", "start")
            .header("X-Goog-Upload-Protocol", "resumable")
            .header("X-Goog-Upload-Header-Content-Length", jpeg.len().to_string())
            .header("Content-Length", 0);
        let resp = self.signed(ask)?.send().await.map_err(|_| "Unable to contact YouTube Music")?;
        let to = resp.headers().get("x-goog-upload-url").and_then(|v| v.to_str().ok());
        let to = to.and_then(|t| url::Url::parse(t).ok()).filter(|_| resp.status().is_success()).ok_or(BAD)?;
        // (the login only goes to YouTube)
        if url::Url::parse(&address()).map(|u| u.origin()) != Ok(to.origin()) {
            return Err(BAD);
        }
        let ask = catalog::client()?
            .post(to)
            .header("X-Goog-Upload-Command", "upload, finalize")
            .header("X-Goog-Upload-Offset", "0")
            .body(jpeg.to_vec());
        let resp = self.signed(ask)?.send().await.map_err(|_| "Unable to contact YouTube Music")?;
        if !resp.status().is_success() || resp.content_length().is_some_and(|n| n > 100_000) {
            return Err(BAD);
        }
        let v: Value = serde_json::from_slice(&resp.bytes().await.map_err(|_| BAD)?).map_err(|_| BAD)?;
        v["encryptedBlobId"].as_str().map(String::from).ok_or(BAD)
    }
    async fn ask(&self, op: &str, body: &Value) -> Result<(Value, Vec<String>)> {
        let ask = catalog::client()?.post(format!("{}/youtubei/v1/{op}?prettyPrint=false", address()));
        let mut resp = self.signed(ask)?
            .json(body)
            .send()
            .await
            .map_err(|_| "Unable to contact YouTube Music")?;
        match resp.status().as_u16() {
            200 => {}
            401 => return Err(SIGNED_OUT),
            429 => return Err("YouTube Music wants a short break. Try again in a minute."),
            _ => return Err("YouTube Music could not open this"),
        }
        let set = resp.headers().get_all("set-cookie").iter();
        let set = set.filter_map(|v| v.to_str().ok().map(String::from)).collect();
        let mut data = vec![];
        while let Some(part) = resp.chunk().await.map_err(|_| "Incomplete reply")? {
            if data.len() + part.len() > 8 * 1024 * 1024 {
                return Err("Response too large");
            }
            data.extend_from_slice(&part);
        }
        let v = serde_json::from_slice(&data).map_err(|_| "Unexpected reply from YouTube Music")?;
        if logged_out(&v) {
            return Err(SIGNED_OUT);
        }
        Ok((v, set))
    }
}
/// YouTube also answers who isn't signed in (any more), and says so in here.
fn logged_out(v: &Value) -> bool {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    list(&v["responseContext"]["serviceTrackingParams"])
        .iter()
        .flat_map(|s| list(&s["params"]))
        .any(|p| p["key"] == "logged_in" && p["value"] == "0")
}
/// Who asks YouTube for comments: the user, or nobody in particular. With the cookies for it.
pub fn commenter(client: reqwest::Client) -> (YtCommentsClient, Option<String>) {
    let youtube = YtCommentsClient::new(client);
    match ME.lock().unwrap().as_ref().filter(|l| l.key().is_some()) {
        Some(l) => {
            let cookies: Vec<_> = l.cookies.iter().map(|(n, v)| format!("{n}={v}")).collect();
            (youtube.as_account(l.index, l.channel.clone()), Some(cookies.join("; ")))
        }
        None => (youtube, None),
    }
}
pub async fn upload_picture(jpeg: &[u8]) -> Result<String> {
    let me = ME.lock().unwrap().clone();
    me.ok_or(SIGNED_OUT)?.upload(jpeg).await
}
/// Asks YouTube Music as the user. None if nobody is signed in.
pub async fn ask(op: &str, body: &Value) -> Option<Result<Value>> {
    let me = ME.lock().unwrap().clone()?;
    let (v, set) = match me.ask(op, body).await {
        Ok(answer) => answer,
        Err(e) => return Some(Err(e)),
    };
    let mut now = ME.lock().unwrap();
    // (not if the user logged out, or in as somebody else, in the meantime)
    if let Some(l) = now.as_mut().filter(|l| l.key() == me.key()) {
        if l.renew(set.iter().map(String::as_str)) {
            vault::save(&path(), l);
        }
    }
    Some(Ok(v))
}

/// YouTube Music itself is open in one of the browser's pages: Google is done.
fn arrived(pages: &Value) -> Option<String> {
    pages.as_array()?.iter().find_map(|p| {
        let url = url::Url::parse(p["url"].as_str()?).ok()?;
        (p["type"] == "page" && url.scheme() == "https" && url.host_str() == Some("music.youtube.com"))
            .then(|| p["webSocketDebuggerUrl"].as_str().map(String::from))?
    })
}
/// YouTube's cookies, out of what the browser says.
fn cookies_of(v: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for c in v["cookies"].as_array().into_iter().flatten() {
        let domain = c["domain"].as_str().unwrap_or("").trim_start_matches('.');
        let (Some(n), Some(v)) = (c["name"].as_str(), c["value"].as_str()) else {
            continue;
        };
        let plain = |s: &str| s.bytes().all(|b| (0x21..0x7f).contains(&b) && b != b';');
        if matches!(domain, "youtube.com" | "music.youtube.com")
            && !v.is_empty()
            && plain(n)
            && plain(v)
            && !out.iter().any(|o| o.0 == n)
        {
            out.push((n.into(), v.into()))
        }
    }
    out
}
async fn read_login(page: &str) -> Result<Login> {
    let mut ws = CdpWs::connect(page).await?;
    let mut quiet = |_: Value| {};
    let cookies = ws
        .call("Network.getCookies", json!({"urls": [format!("{HOST}/")]}), &mut quiet)
        .await?;
    let mut login = Login {
        cookies: cookies_of(&cookies),
        ..Default::default()
    };
    if login.key().is_none() {
        return Ok(login);
    }
    let who = "JSON.stringify([+ytcfg.get('SESSION_INDEX')||0, ytcfg.get('DELEGATED_SESSION_ID')||null])";
    let who = ws
        .call("Runtime.evaluate", json!({"expression": who, "returnByValue": true}), &mut quiet)
        .await
        .unwrap_or_default();
    let who = who.pointer("/result/value").and_then(Value::as_str).unwrap_or("");
    let who: Value = serde_json::from_str(who).unwrap_or_default();
    login.index = who[0].as_u64().unwrap_or(0) as u32;
    let channel = who[1].as_str().filter(|c| c.bytes().all(|b| b.is_ascii_digit()));
    login.channel = channel.map(String::from);
    Ok(login)
}
/// Opens Google's sign-in and waits until the user is through. Soranix only looks at the address
/// of the window until YouTube Music is open: it can't see what is typed.
pub async fn sign_in(cancel: Arc<AtomicBool>) -> Result<Login> {
    let browser = find_chromium_browser()
        .ok_or("Signing in needs Edge, Chrome or Brave on this computer.")?;
    let folder = tempfile::Builder::new()
        .prefix(FOLDER)
        .tempdir()
        .map_err(|_| "Unable to prepare the sign-in window")?
        .keep();
    let result = in_window(browser, &folder, &cancel).await;
    // (the browser lets go of its files a moment after it is closed)
    for _ in 0..20 {
        if std::fs::remove_dir_all(&folder).is_ok() || !folder.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let mut login = result?;
    let (menu, set) = login.ask("account/account_menu", &ytm::as_web(json!({}))).await?;
    login.renew(set.iter().map(String::as_str));
    login.name = ytm::account_name(&menu).unwrap_or_else(|| "your account".into());
    Ok(login)
}
async fn in_window(browser: PathBuf, folder: &std::path::Path, cancel: &AtomicBool) -> Result<Login> {
    let port = free_local_port()?;
    let mut cmd = tokio::process::Command::new(browser);
    package::clean_tokio_env(&mut cmd);
    let mut window = cmd
        .arg(format!("--app={SIGN_IN}"))
        .arg(format!("--user-data-dir={}", folder.display()))
        .arg(format!("--remote-debugging-port={port}"))
        .arg("--window-size=560,800")
        // (Edge would sign in with the Windows account and sync the user's own things into it)
        .arg("--disable-sync")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "Could not open the sign-in window.")?;
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .no_proxy()
        .build()
        .map_err(|_| "Network unavailable")?;
    let began = Instant::now();
    let mut page = None;
    let result = loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if cancel.load(Ordering::Relaxed) || !matches!(window.try_wait(), Ok(None)) {
            break Err(CANCELLED);
        }
        if began.elapsed() > Duration::from_secs(600) {
            break Err("The YouTube Music sign-in took too long. Try again.");
        }
        let Ok(resp) = http.get(format!("http://127.0.0.1:{port}/json/list")).send().await else {
            continue;
        };
        let pages: Value = resp.json().await.unwrap_or_default();
        page = arrived(&pages);
        let Some(at) = &page else { continue };
        // (without the cookies the user is only looking around, not signed in)
        match read_login(at).await {
            Ok(l) if l.key().is_some() => break Ok(l),
            _ => {}
        }
    };
    let mut ws = match &page {
        Some(p) => CdpWs::connect(p).await.ok(),
        None => None,
    };
    shutdown_browser(ws.as_mut(), &mut window).await;
    result
}

impl App {
    pub(super) fn yt_sign_in(self: &Rc<Self>) {
        let cancel = Arc::new(AtomicBool::new(false));
        if let Some(old) = self.lib.yt_signing_in.replace(Some(cancel.clone())) {
            old.store(true, Ordering::Relaxed);
        }
        self.status("Sign in on Google's page in the window that opens. It closes by itself.");
        let (a, mine) = (self.clone(), cancel.clone());
        self.services.task(sign_in(cancel), move |r| {
            let current = a.lib.yt_signing_in.borrow().as_ref().is_some_and(|c| Arc::ptr_eq(c, &mine));
            if !current {
                return;
            }
            a.lib.yt_signing_in.take();
            match r {
                Ok(login) => {
                    let name = login.name.clone();
                    keep(login);
                    a.lib.yt_playlists.take();
                    a.forget_tube();
                    a.services.forget_lists(YT);
                    if a.svc() == YT {
                        a.service(YT);
                    }
                    a.flash("SIGNED IN TO YOUTUBE MUSIC", 3000);
                    a.status(&format!("Signed in to YouTube Music as {name}"));
                }
                Err(e) => a.status(e),
            }
        });
    }
    pub(super) fn yt_log_out(self: &Rc<Self>) {
        if !self.confirm("Log out of YouTube Music? Soranix forgets the login on this computer.") {
            return;
        }
        forget();
        self.lib.yt_playlists.take();
        self.lib.by_you.take();
        self.forget_tube();
        self.services.forget_lists(YT);
        self.service(YT);
        self.status("Logged out of YouTube Music");
    }
    /// The account's playlists, in the side bar.
    pub(super) fn yt_playlists(self: &Rc<Self>) {
        if name().is_none() {
            return;
        }
        self.show_yt_playlists();
        let (a, version) = (self.clone(), self.lib.playlist_version.get());
        self.services.task(ytm::library(ytm::PLAYLISTS), move |r| {
            if a.svc() != YT || a.lib.playlist_version.get() != version {
                return;
            }
            match r {
                Ok(list) => {
                    a.lib.yt_playlists.replace(list);
                    a.show_yt_playlists();
                }
                Err(e) => a.status(e),
            }
        });
    }
    pub(super) fn show_yt_playlists(self: &Rc<Self>) {
        let l = &self.lib;
        for old in l.playlist_box.children() {
            l.playlist_box.remove(&old);
        }
        let mut lists = l.yt_playlists.borrow().clone();
        if l.by_you.get() == Some(YT) {
            // (a list without a way to delete it still says who made it)
            let me = name().unwrap_or_default();
            lists.retain(|p| p.mine || (!me.is_empty() && p.artist == me))
        }
        let lists = self.pinned_first(YT, lists, |p| p.id.clone());
        self.name_playlists(lists.len());
        for p in lists {
            let (a, item) = (self.clone(), p.clone());
            let b = ui::plain_button(&self.pin_name(YT, &p.id, &p.title), move || a.open_item(&item));
            let (a, item) = (Rc::downgrade(self), p.clone());
            b.connect_button_press_event(move |_, e| match a.upgrade() {
                Some(a) if e.button() == 3 => {
                    let mut items: ui::Actions = vec![];
                    a.whole_items(&mut items, &item);
                    a.pin_item(&mut items, YT, &item.id, &item.title);
                    ui::menu(items);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            });
            b.set_halign(gtk::Align::Fill);
            b.set_margin_start(15);
            if let Some(label) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
                label.set_xalign(0.);
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                label.set_max_width_chars(1);
            }
            let a = self.clone();
            b.connect_clicked(move |b| a.mark_active(b));
            l.playlist_box.pack_start(&b, false, false, 0);
        }
        l.playlist_box.show_all();
        self.show_by_you();
    }
    pub(super) fn yt_albums(self: &Rc<Self>) {
        let id = self.lib.request_id();
        self.lib.show_page(vec![], "Saved albums");
        self.status("Loading your albums…");
        let a = self.clone();
        self.services.task(ytm::library(ytm::ALBUMS), move |r| {
            if !a.lib.is_current(id) {
                return;
            }
            match r {
                Ok(list) => a.show_cards_page(list, "Saved albums", "YouTube Music"),
                Err(e) => a.status(e),
            }
        });
    }
}

#[test]
fn only_youtubes_own_login_is_taken() {
    let c = |n: &str, v: &str, d: &str| json!({"name": n, "value": v, "domain": d});
    let got = cookies_of(&json!({"cookies": [
        c("SAPISID", "yes", ".youtube.com"), c("SAPISID", "no", ".google.com"),
        c("SID", "no", "accounts.google.com"), c("X", "no", "notyoutube.com"),
        c("BAD", "a\r\nb", ".youtube.com"), c("LOGIN_INFO", "in", ".youtube.com"),
    ]}));
    assert_eq!(got, [("SAPISID", "yes"), ("LOGIN_INFO", "in")].map(|(n, v)| (n.into(), v.into())));
    let mut l = Login { cookies: got, ..Default::default() };
    assert_eq!(l.key(), Some("yes"));
    assert!(!l.renew(["LOGIN_INFO=; Max-Age=0", "OTHER=1; Path=/", "SAPISID=yes"].into_iter()));
    assert!(l.renew(["LOGIN_INFO=new; Path=/; Secure"].into_iter()));
    assert_eq!(l.cookies[1].1, "new");
    let page = |u: &str| json!([{"type": "page", "url": u, "webSocketDebuggerUrl": "ws://127.0.0.1/x"}]);
    assert!(arrived(&page("https://music.youtube.com/")).is_some());
    for no in ["https://accounts.google.com/x?continue=https://music.youtube.com/", "http://music.youtube.com/", "https://music.youtube.com.evil.test/"] {
        assert!(arrived(&page(no)).is_none(), "{no}");
    }
}
#[test]
#[ignore = "network; a made-up login"]
fn a_wrong_login_is_told_apart() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let l = Login { cookies: vec![("SAPISID".into(), "made/up".into()), ("SID".into(), "x".into())], ..Default::default() };
    let body = ytm::as_web(json!({"browseId": "FEmusic_liked_playlists"}));
    assert_eq!(rt.block_on(l.ask("browse", &body)).err(), Some(SIGNED_OUT));
}
/// Opens the real window for a few seconds, without signing in.
#[test]
#[ignore = "opens a window"]
fn the_window_opens_and_leaves_nothing() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let end = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(9));
        end.store(true, Ordering::Relaxed)
    });
    assert_eq!(rt.block_on(sign_in(stop)).err(), Some(CANCELLED));
    let left = std::fs::read_dir(std::env::temp_dir()).unwrap().flatten();
    assert_eq!(left.filter(|f| f.file_name().to_string_lossy().starts_with(FOLDER)).count(), 0);
}

#[cfg(test)]
static AT: Mutex<Option<String>> = Mutex::new(None);
/// Signs a made-up user in or out, at a pretend server. Nothing is written down.
#[cfg(test)]
pub fn pretend(at: &str, signed_in: bool) {
    let login = || Login {
        cookies: vec![("SAPISID".into(), "made-up".into())],
        name: "Nobody".into(),
        ..Login::default()
    };
    AT.lock().unwrap().replace(at.into());
    *ME.lock().unwrap() = signed_in.then(login);
}
#[cfg(test)]
type Heard = Arc<Mutex<Vec<(String, Value)>>>;
/// A YouTube Music that notes what it is asked, and has a thumbs down on every song.
#[cfg(test)]
pub fn pretend_server() -> (String, Heard) {
    use std::io::{Read, Write};
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", door.local_addr().unwrap());
    let heard = Heard::default();
    let (notes, address) = (heard.clone(), at.clone());
    std::thread::spawn(move || {
        for mut guest in door.incoming().flatten() {
            let (mut all, mut some) = (vec![], [0; 4096]);
            let mut upload = None;
            let (op, body) = loop {
                let n = guest.read(&mut some).unwrap();
                all.extend(&some[..n]);
                let text = String::from_utf8_lossy(&all);
                let body = text.split_once("\r\n\r\n").map(|t| t.1);
                if body.is_some_and(|b| text.contains("/playlist_image_upload/") && (b.is_empty() || b == "PICTURE")) {
                    let sent = body == Some("PICTURE");
                    // (its body may come a little later)
                    if sent || text.to_ascii_lowercase().contains("command: start") {
                        upload = Some(sent);
                        break ("upload".to_owned(), json!(sent));
                    }
                }
                if let Some(v) = body.and_then(|b| serde_json::from_str::<Value>(b).ok()) {
                    let op = text.split("/youtubei/v1/").nth(1).unwrap();
                    break (op.split('?').next().unwrap().to_owned(), v);
                }
                assert!(n > 0, "half a request");
            };
            let id = &body["videoId"];
            let answer = match op.as_str() {
                "next" => json!({"x": [{"likeButtonRenderer": {"target": {"videoId": "other"}, "likeStatus": "LIKE"}},
                    {"likeButtonRenderer": {"target": {"videoId": id}, "likeStatus": "DISLIKE"}}]}),
                "upload" if upload == Some(true) => json!({"encryptedBlobId": "blob"}),
                "playlist/create" => json!({"playlistId": "PLnew"}),
                _ if body["playlistId"] == "notmine" => json!({"status": "STATUS_FAILED"}),
                _ => json!({"status": "STATUS_SUCCEEDED"}),
            }
            .to_string();
            notes.lock().unwrap().push((op, body));
            let len = answer.len();
            let _ = write!(guest, "HTTP/1.1 200 OK\r\nX-Goog-Upload-URL: {address}/playlist_image_upload/x?upload_id=1\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{answer}");
        }
    });
    (at, heard)
}
