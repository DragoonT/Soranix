//! What others are told about the song that plays, when the user wants it: Discord shows it on
//! the profile, Last.fm keeps it. And the question whether there is a newer Soranix.
use super::{about::Asked, *};
use std::time::Instant;

pub(super) const RELEASES: &str = "https://github.com/Alanquintana0/SonarixRust/releases";
/// Last.fm takes this many songs at a time, and this many wait at most.
const BATCH: usize = 50;
const WAITING: usize = 500;

/// What Discord shows at the moment.
#[derive(Default)]
pub(super) struct Shown {
    song: String,
    start: i64,
    at: Option<Instant>,
    /// A change is on its way.
    later: bool,
    /// What Discord complained about, said once.
    warned: String,
}
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
/// Discord wants texts of 2 to 128 characters.
fn fitting(text: &str) -> String {
    let mut t: String = text.trim().chars().take(128).collect();
    while !t.is_empty() && t.chars().count() < 2 {
        t.push(' ')
    }
    t
}
/// The activity for a song that started (or would have, without jumps) at `start`.
fn activity(t: &Track, start: i64, length: i64) -> Value {
    let mut a = json!({"type": 2, "details": fitting(&t.title), "assets": {}});
    if !t.artist.trim().is_empty() {
        a["state"] = json!(fitting(&t.artist))
    }
    if length > 0 {
        a["timestamps"] = json!({"start": start, "end": start + length})
    }
    // Never the address of someone's own server.
    let public = !matches!(t.service, 0 | 1 | 2 | JF);
    if public && t.cover.starts_with("https://") && t.cover.len() <= 256 {
        a["assets"]["large_image"] = json!(t.cover);
        if !t.album.trim().is_empty() {
            a["assets"]["large_text"] = json!(fitting(&t.album))
        }
    }
    a
}
impl App {
    /// The application to show the song as, the song, and where it started.
    fn discord_now(&self) -> Option<(String, Track, i64, i64)> {
        let p = self.p.borrow();
        let cfg = self.cfg.borrow();
        let t = p.shown()?;
        // The song's own service first: the library may show another one.
        let id = |svc: usize| cfg.discord_ids.get(&svc).filter(|id| !id.is_empty());
        let id = id(t.service).or_else(|| id(p.service));
        if !cfg.discord || p.state() != State::Playing {
            return None;
        }
        let (pos, len) = p.time();
        let (pos, len) = ((pos / 1_000_000) as i64, (len / 1_000_000) as i64);
        Some((id?.clone(), t.clone(), now_ms() - pos, len))
    }
    /// Asked often. Something is sent only when another song plays, it stops, or it jumps.
    pub fn discord_update(self: &Rc<Self>) {
        let wait = {
            let shown = self.shown.borrow();
            if shown.later || (shown.song.is_empty() && !self.cfg.borrow().discord) {
                return;
            }
            let same = match self.discord_now() {
                None => shown.song.is_empty(),
                Some((id, t, start, len)) => {
                    shown.song == song_key(&id, &t, len) && (start - shown.start).abs() < 4000
                }
            };
            if same {
                return;
            }
            // (Discord takes 5 changes in 20 seconds; when it isn't there, ask less often)
            let pause = if shown.warned.is_empty() { 4000 } else { 15000 };
            let past = shown.at.map_or(pause, |t| t.elapsed().as_millis() as u64);
            pause.saturating_sub(past).max(700)
        };
        self.shown.borrow_mut().later = true;
        let a = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(wait), move || a.discord_send());
    }
    fn discord_send(self: &Rc<Self>) {
        let now = self.discord_now();
        let (id, act) = {
            let mut shown = self.shown.borrow_mut();
            shown.later = false;
            shown.at = Some(Instant::now());
            match &now {
                Some((id, t, start, len)) => {
                    shown.song = song_key(id, t, *len);
                    shown.start = *start;
                    (id.clone(), Some(activity(t, *start, *len)))
                }
                None if shown.song.is_empty() => return,
                None => {
                    shown.song.clear();
                    (String::new(), None)
                }
            }
        };
        let rpc = self.rpc.clone();
        let a = self.clone();
        self.services.task(
            async move { rpc.set_activity(&id, act).await },
            move |answer| {
                let say = match answer.as_str() {
                    "ok" => {
                        a.shown.borrow_mut().warned.clear();
                        return;
                    }
                    "no-discord" => "DISCORD ISN'T RUNNING - OPEN IT TO SHOW YOUR ACTIVITY",
                    "refused" => "DISCORD DIDN'T ACCEPT THE APPLICATION ID",
                    "bad-id" => "THAT DISCORD APPLICATION ID DOESN'T LOOK RIGHT",
                    _ => return,
                };
                let mut shown = a.shown.borrow_mut();
                shown.song = "?".into();
                let new = shown.warned != answer;
                shown.warned = answer;
                drop(shown);
                if new {
                    a.flash(say, 4000)
                }
            },
        );
    }
    pub(super) fn discord_settings(self: &Rc<Self>) -> bool {
        let mut services = vec![YT, 5, SP];
        if !services.contains(&self.svc()) {
            services.insert(0, self.svc())
        }
        let ids: Vec<String> = {
            let cfg = self.cfg.borrow();
            let id = |s: &usize| cfg.discord_ids.get(s).cloned().unwrap_or_default();
            services.iter().map(id).collect()
        };
        let names: Vec<String> = services
            .iter()
            .map(|s| format!("{} application ID", NAMES[*s]))
            .collect();
        let Some(args) = self.ask(
            "Discord activity",
            "Your Discord profile can show \"Listening to ...\" with the song, its cover and how \
             far it is. The title is the name of a Discord application, so make one for each \
             service:\n\n\
             1. Open discord.com/developers/applications and press New Application.\n\
             2. Name it as the title should read, YouTube Music for example.\n\
             3. Copy its Application ID into the box below.\n\n\
             An empty box shows nothing for that service.",
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
            false,
            &ids.iter().map(String::as_str).collect::<Vec<_>>(),
        ) else {
            return false;
        };
        let new: Vec<&str> = args
            .iter()
            .map(|v| v.as_str().unwrap_or("").trim())
            .collect();
        let good = |id: &&str| {
            id.is_empty()
                || ((15..=22).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()))
        };
        if !new.iter().all(good) {
            self.status("An application ID is a number of 15 to 22 digits");
            return false;
        }
        for (s, id) in services.iter().zip(new) {
            let mut cfg = self.cfg.borrow_mut();
            if id.is_empty() {
                cfg.discord_ids.remove(s);
            } else {
                cfg.discord_ids.insert(*s, id.into());
            }
        }
        self.save();
        self.flash("DISCORD APPLICATION IDS SAVED", 1800);
        self.discord_update();
        true
    }
    pub(super) fn toggle_discord(self: &Rc<Self>) {
        let missing = |a: &Self| !a.cfg.borrow().discord_ids.contains_key(&a.svc());
        if !self.cfg.borrow().discord && missing(self) {
            // (still none for this service: there is nothing to turn on)
            if !self.discord_settings() || missing(self) {
                return;
            }
        }
        let on = !self.cfg.borrow().discord;
        self.cfg.borrow_mut().discord = on;
        self.shown.borrow_mut().warned.clear();
        self.save();
        self.flash(
            if on {
                "DISCORD ACTIVITY: ON"
            } else {
                "DISCORD ACTIVITY: OFF"
            },
            1800,
        );
        self.discord_update();
    }
}
fn song_key(id: &str, t: &Track, len: i64) -> String {
    format!("{id}|{}|{}|{}|{}", t.service, t.title, t.artist, len / 1000)
}

pub(super) fn fm_file() -> PathBuf {
    root().join("lastfm.json")
}
fn fm_queue() -> PathBuf {
    root().join("lastfm-waiting.json")
}
/// Songs that Last.fm has not taken yet, from the last time too.
pub(super) fn fm_waiting() -> Vec<Value> {
    std::fs::read(fm_queue())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
/// The song as Last.fm knows it. None for what isn't one: a radio station or a podcast.
fn scrobble(t: &Track) -> Option<(String, String, String)> {
    if matches!(t.service, 3 | 4) || t.kind != "track" || t.episode() {
        return None;
    }
    let (mut title, mut artist) = (t.title.trim().to_owned(), t.artist.trim().to_owned());
    if t.service == YT && ytm::missing_artist(t) {
        artist.clear()
    }
    // An upload is often "Artist - Song (Official Video)" under the channel's name.
    let upload = match t.service {
        YT => t.album.is_empty(),
        5 => [" - ", " – ", " — "].iter().any(|d| title.contains(d)),
        _ => false,
    };
    if upload {
        (title, artist) = lyrics::video_song(&title, &artist)
    }
    (!title.is_empty() && !artist.is_empty()).then(|| (title, artist, t.album.trim().to_owned()))
}
/// How long to wait before the songs are sent again after an error: soon when Last.fm or the
/// line is down, later when somebody has to do something about it first.
fn pause_after(error: &Value) -> Duration {
    let soon = error == "net" || matches!(error.as_i64(), Some(8 | 11 | 16 | 29));
    Duration::from_secs(if soon { 120 } else { 900 })
}
fn fm_error(error: &Value) -> Option<&'static str> {
    if error == "bad-key" {
        return Some("LAST.FM: THE API KEY OR SECRET ISN'T RIGHT");
    }
    Some(match error.as_i64()? {
        9 => "LAST.FM SIGNED YOU OUT - CONNECT AGAIN IN SETTINGS",
        10 => "LAST.FM DIDN'T ACCEPT THE API KEY",
        13 => "LAST.FM DIDN'T ACCEPT THE SHARED SECRET",
        14 => "LAST.FM: ACCESS WASN'T ALLOWED YET - TRY AGAIN",
        26 => "LAST.FM SUSPENDED THIS API KEY - MAKE A NEW ONE",
        _ => return None,
    })
}
impl App {
    fn fm_on(&self) -> bool {
        let fm = self.fm.borrow();
        fm.get("sk").is_some() && fm["off"] != true
    }
    pub(super) fn lastfm_menu(self: &Rc<Self>) -> gtk::Menu {
        let m = popup::popup();
        let fm = self.fm.borrow();
        if fm.get("sk").is_some() {
            self.tick(&m, "Scrobble my songs to Last.fm", self.fm_on(), |a| {
                let on = !a.fm_on();
                a.fm.borrow_mut()["off"] = json!(!on);
                vault::save(&fm_file(), &*a.fm.borrow());
                a.fm_retry.take();
                a.fm_flush();
                a.flash(
                    if on {
                        "LAST.FM SCROBBLING: ON"
                    } else {
                        "LAST.FM SCROBBLING: OFF"
                    },
                    1800,
                )
            });
            let user = fm["user"].as_str().unwrap_or("").to_owned();
            let label = match user.as_str() {
                "" => "Disconnect".to_string(),
                name => format!("Connected as {name}: disconnect"),
            };
            self.item(&m, &label, |a| {
                a.fm.replace(Value::Null);
                let _ = std::fs::remove_file(fm_file());
                a.flash("LAST.FM DISCONNECTED", 1800)
            });
            if !user.is_empty() {
                self.item(&m, "Open my Last.fm profile", move |_| {
                    if let Ok(mut url) = url::Url::parse("https://www.last.fm/user") {
                        if let Ok(mut path) = url.path_segments_mut() {
                            path.push(&user);
                        }
                        catalog::open(url.as_str());
                    }
                });
            }
        } else if fm.get("token").is_some() {
            self.item(&m, "Finish authorization", |a| a.authorize_fm(true));
            self.item(&m, "Cancel", |a| {
                a.fm.replace(Value::Null);
            });
        } else {
            self.item(&m, "Connect for scrobbling…", |a| a.authorize_fm(false));
        }
        let waiting = self.fm_left.borrow().len();
        if waiting > 0 {
            let s = if waiting > 1 { "s" } else { "" };
            if self.fm_on() {
                let label = format!("{waiting} scrobble{s} waiting: send now");
                self.item(&m, &label, |a| {
                    a.fm_retry.take();
                    a.fm_flush()
                });
            }
            self.item(
                &m,
                &format!("Forget {waiting} waiting scrobble{s}…"),
                |a| {
                    if a.confirm("Forget the songs that Last.fm has not taken yet?") {
                        a.fm_left.borrow_mut().clear();
                        a.fm_keep()
                    }
                },
            );
        }
        m
    }
    fn fm_client(&self) -> soranix_core::lastfm::LastFmClient {
        soranix_core::lastfm::LastFmClient::new(
            self.services.client.clone(),
            env!("CARGO_PKG_VERSION"),
            Arc::new(|url| {
                let url = url.to_owned();
                glib::idle_add_once(move || {
                    catalog::open(&url);
                });
            }),
        )
    }
    fn authorize_fm(self: &Rc<Self>, finish: bool) {
        let mut data = if finish {
            self.fm.borrow().clone()
        } else {
            let Some(args) = self.ask(
                "Last.fm",
                "Soranix can add the songs you play to your Last.fm profile (scrobbling). It \
                 needs a Last.fm API account, made once:\n\n\
                 1. Sign in on last.fm, then open last.fm/api/account/create.\n\
                 2. Application name: Soranix. Leave the callback URL empty, then Submit.\n\
                 3. Copy the API key and the shared secret into the boxes below.\n\n\
                 Last.fm then opens in your browser: press \"Yes, allow access\" there.",
                &["API key", "API secret"],
                false,
                &[],
            ) else {
                return;
            };
            let clean = |v: &Value| v.as_str().unwrap_or("").trim().to_lowercase();
            json!({"key": clean(&args[0]), "secret": clean(&args[1])})
        };
        let client = self.fm_client();
        let a = self.clone();
        let args = data.clone();
        self.services.task(
            async move {
                client
                    .handle(if finish { "finish" } else { "start" }, &args)
                    .await
            },
            move |v| {
                let field = if finish { "sk" } else { "token" };
                let Some(got) = v[field].as_str().filter(|s| !s.is_empty()) else {
                    let why = fm_error(&v["error"]).unwrap_or("COULD NOT CONNECT TO LAST.FM");
                    a.flash(why, 5000);
                    return;
                };
                data[field] = json!(got);
                if !finish {
                    a.fm.replace(data);
                    if a.confirm(
                        "Last.fm opened in your browser. Press \"Yes, allow access\" there.\n\n\
                         Done? (No: finish it later from Settings > Last.fm)",
                    ) {
                        a.authorize_fm(true)
                    }
                    return;
                }
                data["user"] = v["user"].clone();
                if let Some(d) = data.as_object_mut() {
                    d.remove("token");
                }
                vault::save(&fm_file(), &data);
                let user = data["user"].as_str().unwrap_or("").to_uppercase();
                a.fm.replace(data);
                a.fm_now.set(false);
                a.fm_retry.take();
                a.flash(
                    &format!("LAST.FM: CONNECTED AS {user} - SCROBBLING ON"),
                    3500,
                );
                a.fm_flush()
            },
        );
    }
    /// Four times a second while a song plays.
    pub fn fm_update(self: &Rc<Self>) {
        let (song, dur) = {
            let p = self.p.borrow();
            if p.state() != State::Playing {
                return;
            }
            // Counts what was really heard: jumping to the end is not listening to it.
            let heard = self.fm_heard.get() + 250;
            self.fm_heard.set(heard);
            if !self.fm_on() || (self.fm_now.get() && self.fm_sent.get()) {
                return;
            }
            let dur = p.time().1 / 1_000_000;
            let due = dur > 30_000 && heard >= (dur / 2).min(240_000);
            if self.fm_now.get() && !due {
                return;
            }
            let Some(song) = p.queue.current().and_then(scrobble) else {
                return;
            };
            (song, dur)
        };
        let (title, artist, album) = song;
        let mut song = json!({"track": title, "artist": artist, "album": album, "dur": dur});
        if !self.fm_now.replace(true) {
            self.fm_start.set(now_ms() / 1000);
            let mut data = self.fm.borrow().clone();
            data["song"] = song;
            let (a, client) = (self.clone(), self.fm_client());
            self.services.task(
                async move { client.handle("nowplaying", &data).await },
                move |v| {
                    a.fm_answer(&v);
                },
            );
            return;
        }
        self.fm_sent.set(true);
        song["timestamp"] = json!(self.fm_start.get());
        {
            let mut left = self.fm_left.borrow_mut();
            left.push(song);
            let extra = left.len().saturating_sub(WAITING);
            left.drain(..extra);
        }
        self.fm_keep();
        self.fm_retry.take();
        self.fm_flush()
    }
    fn fm_keep(&self) {
        let left = self.fm_left.borrow();
        let _ = if left.is_empty() {
            std::fs::remove_file(fm_queue())
        } else {
            soranix_core::storage::write_private_file(
                &fm_queue(),
                json!(*left).to_string().as_bytes(),
            )
            .map_err(std::io::Error::other)
        };
    }
    /// Say what is wrong, once; and forget a login that Last.fm no longer takes.
    fn fm_answer(&self, v: &Value) -> bool {
        let error = &v["error"];
        if error.is_null() {
            self.fm_warned.borrow_mut().clear();
            return true;
        }
        if error.as_i64() == Some(9) {
            self.fm.replace(Value::Null);
            let _ = std::fs::remove_file(fm_file());
        }
        if let Some(say) = fm_error(error) {
            if self.fm_warned.replace(error.to_string()) != error.to_string() {
                self.flash(say, 5000)
            }
        }
        false
    }
    /// Send the songs that wait, some at a time.
    pub(super) fn fm_flush(self: &Rc<Self>) {
        let soon = self.fm_retry.get().is_some_and(|t| Instant::now() < t);
        if soon || self.fm_busy.get() || !self.fm_on() || self.fm_left.borrow().is_empty() {
            return;
        }
        self.fm_busy.set(true);
        let mut data = self.fm.borrow().clone();
        let batch: Vec<Value> = self.fm_left.borrow().iter().take(BATCH).cloned().collect();
        data["items"] = json!(batch);
        let (a, client) = (self.clone(), self.fm_client());
        self.services.task(
            async move { client.handle("scrobble", &data).await },
            move |v| {
                a.fm_busy.set(false);
                if !a.fm_answer(&v) {
                    a.fm_retry
                        .set(Some(Instant::now() + pause_after(&v["error"])));
                    return;
                }
                // (songs may have come in meanwhile, or the oldest have gone)
                a.fm_left.borrow_mut().retain(|s| !batch.contains(s));
                a.fm_keep();
                if !a.fm_left.borrow().is_empty() {
                    let a = a.clone();
                    glib::timeout_add_local_once(Duration::from_secs(2), move || a.fm_flush());
                }
            },
        );
    }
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
/// The newest version among the releases, and its page. The names of the files say which version
/// it is; a release can be called anything.
fn newest(releases: &Value) -> Option<(Version, String)> {
    let one = |r: &Value| {
        if r["draft"] == true || r["prerelease"] == true {
            return None;
        }
        let files = r["assets"].as_array().into_iter().flatten();
        let in_files = files
            .filter_map(|f| f["name"].as_str())
            .flat_map(|n| n.split(['-', '_']))
            .filter_map(version)
            .max();
        let v = in_files.or_else(|| version(r["tag_name"].as_str()?))?;
        let page = r["html_url"].as_str()?;
        page.starts_with("https://github.com/")
            .then(|| (v, page.to_owned()))
    };
    releases
        .as_array()?
        .iter()
        .filter_map(one)
        .max_by_key(|(v, _)| *v)
}
/// The first lines of what a release says about itself, without the Markdown.
fn notes(releases: &Value, page: &str) -> String {
    let mut all = releases.as_array().into_iter().flatten();
    let release = all.find(|r| r["html_url"] == page);
    let text = release.and_then(|r| r["body"].as_str()).unwrap_or_default();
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
impl App {
    pub(super) fn updates(self: &Rc<Self>, asked: Asked) {
        let by_hand = asked == Asked::ByHand;
        if by_hand {
            self.flash("CHECKING FOR UPDATES...", 1500)
        }
        let client = self.services.client.clone();
        let a = self.clone();
        self.services.task(
            async move {
                client
                    .get("https://api.github.com/repos/Alanquintana0/SonarixRust/releases?per_page=20")
                    .header("User-Agent", "Soranix")
                    .header("Accept", "application/vnd.github+json")
                    .timeout(Duration::from_secs(10))
                    .send()
                    .await
                    .and_then(|r| r.error_for_status())
                    .ok()?
                    .json::<Value>()
                    .await
                    .ok()
            },
            move |list| {
                const HAVE: &str = env!("CARGO_PKG_VERSION");
                let open = |text: &str, page: &str| {
                    if a.confirm(text) {
                        catalog::open(page);
                    }
                };
                let Some((new, page)) = list.as_ref().and_then(newest) else {
                    if !by_hand {
                        return;
                    }
                    return open(
                        "GitHub could not be asked for the newest version.\n\n\
                         Open the page with the releases?",
                        RELEASES,
                    );
                };
                if version(HAVE).is_some_and(|have| new > have) {
                    let [x, y, z] = new;
                    let name = format!("{x}.{y}.{z}");
                    let now = now_ms() as u64 / 1000;
                    // ("No" quiets the check during the day; at every start it's asked again)
                    let later = a.cfg.borrow().update_later.clone();
                    let quiet = later.is_some_and(|(v, at)| v == name && now < at + 86_400);
                    let seen = a.windows[0].is_visible();
                    if !by_hand && (!seen || asked == Asked::ByClock && quiet) {
                        return;
                    }
                    let mut news = list.as_ref().map_or(String::new(), |l| notes(l, &page));
                    if !news.is_empty() {
                        news.push_str("\n\n")
                    }
                    let text = format!(
                        "Soranix {name} is available. You have {HAVE}.\n\n{news}\
                         Open its page to download it?"
                    );
                    if a.confirm(&text) {
                        catalog::open(&page);
                    } else {
                        a.cfg.borrow_mut().update_later = Some((name, now))
                    }
                    return;
                }
                if !by_hand {
                    return;
                }
                a.info(
                    "No updates",
                    &format!("You have the newest version of Soranix ({HAVE})."),
                )
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn song(service: usize, title: &str, artist: &str, album: &str) -> Track {
        Track {
            service,
            kind: "track".into(),
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            ..Track::empty()
        }
    }
    #[test]
    fn what_discord_shows() {
        let mut t = song(YT, "X", &"é".repeat(200), "Album");
        t.cover = "https://example.com/c.jpg".into();
        let a = activity(&t, 1_000, 5_000);
        assert_eq!(a["details"], "X ");
        assert_eq!(a["state"].as_str().unwrap().chars().count(), 128);
        assert_eq!(a["timestamps"], json!({"start": 1_000, "end": 6_000}));
        assert_eq!(a["assets"]["large_image"], "https://example.com/c.jpg");
        assert_eq!(a["assets"]["large_text"], "Album");
        // A cover on somebody's own server stays there; a radio has no end.
        t.service = JF;
        t.artist.clear();
        let a = activity(&t, 1_000, 0);
        assert_eq!(a["assets"], json!({}));
        assert!(a.get("timestamps").is_none() && a.get("state").is_none());
    }
    #[test]
    fn what_lastfm_gets() {
        let s = |t: &Track| scrobble(t).map(|(title, artist, _)| format!("{artist}: {title}"));
        assert_eq!(s(&song(3, "Station", "Radio", "")), None);
        assert_eq!(s(&song(0, "Song", "", "")), None);
        let mut episode = song(SP, "Part 1", "Show", "");
        episode.kind = "episode".into();
        assert_eq!(s(&episode), None);
        let video = song(YT, "Band - Song (Official Video)", "BandVEVO", "");
        assert_eq!(s(&video).unwrap(), "Band: Song");
        // An album's song keeps its own title.
        let album = song(YT, "Song - Live", "Band", "Live");
        assert_eq!(s(&album).unwrap(), "Band: Song - Live");
        assert_eq!(
            s(&song(5, "Song (Audio)", "User", "")).unwrap(),
            "User: Song (Audio)"
        );
        assert_eq!(
            s(&song(5, "Band - Song", "User", "")).unwrap(),
            "Band: Song"
        );
        assert_eq!(pause_after(&json!("net")).as_secs(), 120);
        assert_eq!(pause_after(&json!(9)).as_secs(), 900);
    }
    #[test]
    fn newest_release() {
        let file = |name: &str| json!([{ "name": name }]);
        let page = |n: u8| format!("https://github.com/a/b/releases/tag/{n}");
        let list = json!([
            {"tag_name": "v1.0.400", "html_url": page(1), "assets": file("Soranix-1.0.349-windows.zip")},
            {"tag_name": "best", "html_url": page(2), "assets": file("Soranix-Native_1.0.351_x86_64.AppImage")},
            {"tag_name": "v9.0.0", "html_url": page(3), "assets": [], "prerelease": true},
            {"tag_name": "v1.0.350", "html_url": page(4), "assets": []},
        ]);
        assert_eq!(newest(&list), Some(([1, 0, 351], page(2))));
        assert_eq!(newest(&json!({"message": "rate limit"})), None);
        assert_eq!(version("x86"), None);
        let text = "## News\n\n- **One** `thing`\n| a | b |\n<img src=x>\n";
        let list = json!([{"html_url": page(1)}, {"html_url": page(2), "body": text}]);
        assert_eq!(notes(&list, &page(2)), "News\n- One thing");
        assert_eq!(notes(&list, &page(1)), "");
    }
}
