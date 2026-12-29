//! SoundCloud's official API (developers.soundcloud.com), the way the Electron version uses it.
//!
//! The API wants the app's own secret, which can't be in a program everybody can open. A small
//! server of Soranix's, the "key keeper", has it:
//! - not signed in: Soranix asks the keeper, which only answers public questions
//! - signed in: Soranix asks SoundCloud itself with the user's own login; the keeper only finishes
//!   the sign-in and renews it, and keeps nothing
//!
//! The login is only written to disk locked, and is never part of an error. Nothing SoundCloud
//! sends is written to disk: its rules for the API don't allow that. Its limits count for all
//! users of Soranix together, so what was asked once is remembered while Soranix runs.
use crate::error::{CoreError, CoreResult};
use crate::models::{
    reorder_ids, Account, MoveTarget, PageResult, Shelf, ShelfMore, StreamInfo, Track,
};
use crate::soundcloud::{sc_card, sc_list, sc_song, val_str, val_to_string};
use crate::storage::{load_locked_json, save_locked_json, SecretLocker};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use url::Url;

const API: &str = "https://api.soundcloud.com";
const KEEPER: &str = "https://soranix-soundcloud.soranixamp.workers.dev";
const AUTHORIZE: &str = "https://secure.soundcloud.com/authorize";
const WEB: &str = "https://soundcloud.com";
const SIGN_IN: &str = "Sign in to SoundCloud to do this.";
const RAN_OUT: &str = "Your SoundCloud login ran out: sign in again from the library.";
const FAR: &str = "Could not connect to SoundCloud. Please retry.";
const BUSY: &str = "SoundCloud is not answering right now. Try again later.";
const GONE: &str = "SoundCloud could not find this.";
const NO_STREAM: &str = "SoundCloud gave no stream for this song";
const HEARD: &str = "access=playable,preview";
const EVERY: &str = "access=playable,preview,blocked";
const PAGED: &str = "linked_partitioning=true";
const GENRES: [&str; 8] =
    ["Electronic", "Hip-hop", "House", "Lo-fi", "Indie", "Ambient", "Pop", "Rock"];

#[derive(Clone, Serialize, Deserialize)]
struct Tokens {
    access: String,
    refresh: String,
    until: i64,
}
enum Refused {
    /// The code or the login isn't good (any more).
    No,
    Other(CoreError),
}

pub struct OfficialSoundCloud {
    path: PathBuf,
    client: reqwest::Client,
    locker: Option<Arc<dyn SecretLocker>>,
    api: String,
    keeper: String,
    user: Mutex<Option<Tokens>>,
    /// Counts the logins: an answer to the one before isn't used for the next.
    era: AtomicU64,
    /// The app's public name at SoundCloud, from the keeper.
    client_id: Mutex<String>,
    /// A login can only be renewed once: one at a time.
    renewing: tokio::sync::Mutex<()>,
    /// Until when SoundCloud wants to be left alone, by what was asked for.
    waits: Mutex<HashMap<&'static str, i64>>,
    /// The numbers of the playlists and people that were seen, by the address they have in lists.
    numbers: Mutex<HashMap<String, String>>,
    answers: Mutex<HashMap<String, (Instant, Value)>>,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
/// SoundCloud counts these apart from each other.
fn group(path: &str) -> &'static str {
    match path {
        p if p.contains("/streams") => "stream",
        p if p.contains("/likes/") => "likes",
        p if p.contains("?q=") => "search",
        _ => "api",
    }
}
fn urn(kind: &str, id: &str) -> CoreResult<String> {
    if id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(CoreError::not_found("SoundCloud could not find this."));
    }
    Ok(format!("soundcloud:{kind}:{id}"))
}
fn number(urn: &str) -> Option<u64> {
    urn.rsplit(':').next()?.parse().ok()
}
/// The official answers name some things differently; the rest of Soranix knows the website's names.
fn same_names(v: &Value) -> Value {
    let mut v = v.clone();
    let Some(o) = v.as_object_mut() else { return v };
    let text = |o: &serde_json::Map<String, Value>, k: &str| o.get(k)?.as_str().map(String::from);
    if o.get("id").is_none_or(Value::is_null) {
        if let Some(n) = text(o, "urn").as_deref().and_then(number) {
            o.insert("id".into(), json!(n));
        }
    }
    if let Some(n) = text(o, "user_urn").as_deref().and_then(number) {
        o.insert("user_id".into(), json!(n));
    }
    if let Some(a) = text(o, "metadata_artist").filter(|a| !a.is_empty()) {
        o.insert("publisher_metadata".into(), json!({ "artist": a }));
    }
    match text(o, "access").as_deref() {
        Some("blocked") => o.insert("policy".into(), json!("BLOCK")),
        Some("preview") => o.insert("policy".into(), json!("SNIP")),
        _ => None,
    };
    if let Some(t) = text(o, "playlist_type") {
        o.insert("set_type".into(), json!(t));
    }
    if let Some(at) = text(o, "created_at") {
        if let Ok(t) = chrono::DateTime::parse_from_str(&at, "%Y/%m/%d %H:%M:%S %z") {
            let t = t.to_utc().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
            o.insert("created_at".into(), json!(t));
        }
    }
    if let Some(u) = o.get("user").map(same_names) {
        o.insert("user".into(), u);
    }
    if let Some(t) = o.get("tracks").and_then(Value::as_array) {
        let t: Vec<_> = t.iter().map(same_names).collect();
        o.insert("tracks".into(), json!(t));
    }
    v
}
fn rows(v: &Value) -> Vec<Value> {
    sc_list(v).iter().map(same_names).collect()
}
fn songs(v: &Value) -> Vec<Track> {
    rows(v).iter().filter_map(sc_song).collect()
}
fn next_of(v: &Value) -> Option<String> {
    v["next_href"].as_str().filter(|n| !n.is_empty()).map(String::from)
}
fn is_album(card: &Value) -> bool {
    card["type"] == "album"
}
fn account_of(me: &Value) -> Account {
    let text = |k: &str| me[k].as_str().filter(|s| !s.is_empty());
    Account {
        name: text("username").or(text("full_name")).unwrap_or("").into(),
        handle: text("permalink").map(|p| format!("@{p}")).unwrap_or_default(),
        base: None,
        server_name: None,
        kept: None,
    }
}
fn list_name(title: &str) -> CoreResult<String> {
    let name: String = title.trim().chars().take(100).collect();
    match name.is_empty() {
        true => Err(CoreError::validation("give the playlist a name")),
        false => Ok(name),
    }
}
/// How long an answer is good while Soranix runs.
fn good_for(what: &str) -> Duration {
    Duration::from_secs(60 * match what {
        "search-tracks" | "search-playlists" | "search-users" => 60,
        "track" | "link" => 6 * 60,
        _ => 30,
    })
}
/// What the keeper is asked, as SoundCloud's API has it.
fn direct(what: &str, b: &Value) -> CoreResult<String> {
    let id = val_str(b.get("id"));
    let q = urlencoding::encode(b["q"].as_str().unwrap_or("")).into_owned();
    let page = format!(
        "{PAGED}&limit={}&offset={}",
        b["limit"].as_u64().unwrap_or(50),
        b["offset"].as_u64().unwrap_or(0)
    );
    Ok(match what {
        "search-tracks" => format!("/tracks?q={q}&{EVERY}&{page}"),
        "search-playlists" => format!("/playlists?q={q}&show_tracks=false&{page}"),
        "search-users" => format!("/users?q={q}&{page}"),
        "track" => format!("/tracks/{}", urn("tracks", &id)?),
        "comments" => format!("/tracks/{}/comments?{page}", urn("tracks", &id)?),
        "playlist" => format!("/playlists/{}?show_tracks=false", urn("playlists", &id)?),
        "playlist-tracks" => format!("/playlists/{}/tracks?{EVERY}&{page}", urn("playlists", &id)?),
        "user-tracks" => format!("/users/{}/tracks?{EVERY}&{page}", urn("users", &id)?),
        _ => return Err(CoreError::validation("unknown SoundCloud question")),
    })
}
/// Where SoundCloud's songs come from.
fn music(url: &Url) -> bool {
    let from = |h: &str| {
        ["sndcdn.com", "soundcloud.cloud"]
            .iter()
            .any(|d| h.strip_suffix(d).is_some_and(|rest| rest.is_empty() || rest.ends_with('.')))
    };
    url.scheme() == "https" && url.host_str().is_some_and(from)
        || cfg!(test) && url.path().starts_with("/song.m3u8")
}

impl OfficialSoundCloud {
    pub fn new(dir: PathBuf, client: reqwest::Client, locker: Option<Arc<dyn SecretLocker>>) -> Self {
        Self::at(dir, client, locker, API, KEEPER)
    }
    fn at(
        dir: PathBuf,
        client: reqwest::Client,
        locker: Option<Arc<dyn SecretLocker>>,
        api: &str,
        keeper: &str,
    ) -> Self {
        let path = dir.join("soundcloud-login.json");
        let user = locker.as_ref().and_then(|l| load_locked_json(&path, l));
        Self {
            path,
            client,
            locker,
            api: api.into(),
            keeper: keeper.into(),
            user: Mutex::new(user),
            era: Default::default(),
            client_id: Default::default(),
            renewing: Default::default(),
            waits: Default::default(),
            numbers: Default::default(),
            answers: Default::default(),
        }
    }
    pub fn signed_in(&self) -> bool {
        self.user.lock().unwrap().is_some()
    }
    fn keep(&self, user: &mut Option<Tokens>, next: Option<Tokens>) {
        *user = next;
        match (&*user, &self.locker) {
            // (where nothing can lock it, it lasts until Soranix is closed)
            (Some(t), Some(l)) => {
                let _ = save_locked_json(&self.path, t, l, true);
            }
            _ => {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }
    /// Another login, or none.
    fn change(&self, next: Option<Tokens>) {
        let mut user = self.user.lock().unwrap();
        self.keep(&mut user, next);
        self.era.fetch_add(1, Ordering::SeqCst);
        self.forget();
    }
    /// Asks anew from now on.
    pub fn forget(&self) {
        self.answers.lock().unwrap().clear();
    }

    // ---- Signing in

    /// SoundCloud's own page for it. It comes back to `redirect`.
    pub async fn sign_in_page(&self, redirect: &str, challenge: &str, state: &str) -> CoreResult<Url> {
        let mut id = self.client_id.lock().unwrap().clone();
        if id.is_empty() {
            let v = self.keeper("/client", None, "k-api").await?;
            id = val_str(v.get("client_id"));
            if id.is_empty() {
                return Err(CoreError::upstream(BUSY));
            }
            *self.client_id.lock().unwrap() = id.clone();
        }
        let mut u = Url::parse(AUTHORIZE).map_err(|_| CoreError::validation("bad address"))?;
        u.query_pairs_mut()
            .append_pair("client_id", &id)
            .append_pair("redirect_uri", redirect)
            .append_pair("response_type", "code")
            .append_pair("code_challenge", challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", state);
        Ok(u)
    }
    /// Turns the code of the sign-in page into a login. The name of the account.
    pub async fn finish(&self, code: &str, verifier: &str, redirect: &str) -> CoreResult<String> {
        let body = json!({"code": code, "code_verifier": verifier, "redirect_uri": redirect});
        let t = match self.token("/login", body).await {
            Ok(t) => t,
            Err(Refused::No) => return Err(CoreError::auth("SoundCloud did not accept the sign-in.")),
            Err(Refused::Other(e)) => return Err(e),
        };
        self.change(Some(t));
        // (signed in is signed in, also when the name doesn't come)
        let me = self.account().await.ok().flatten();
        Ok(me.map(|a| a.name).filter(|n| !n.is_empty()).unwrap_or("your account".into()))
    }
    /// Logs out, also at SoundCloud.
    pub async fn log_out(&self) {
        if self.signed_in() {
            let bye = self.send("POST", "/disconnect", None);
            let _ = tokio::time::timeout(Duration::from_secs(8), bye).await;
        }
        self.change(None);
        self.numbers.lock().unwrap().clear();
    }
    async fn token(&self, path: &str, body: Value) -> Result<Tokens, Refused> {
        let v = match self.keeper(path, Some(body), "k-sign").await {
            Ok(v) => v,
            Err(CoreError::Auth(_)) => return Err(Refused::No),
            Err(e) => return Err(Refused::Other(e)),
        };
        let text = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(String::from);
        let (Some(access), Some(refresh)) = (text("access_token"), text("refresh_token")) else {
            return Err(Refused::Other(CoreError::upstream(BUSY)));
        };
        Ok(Tokens {
            access,
            refresh,
            until: now() + v["expires_in"].as_i64().unwrap_or(3600),
        })
    }
    /// The user's login. `old` was just refused.
    async fn access(&self, old: Option<&str>) -> CoreResult<String> {
        let _one = self.renewing.lock().await;
        let Some(u) = self.user.lock().unwrap().clone() else {
            return Err(CoreError::auth(SIGN_IN));
        };
        if u.until - now() > 60 && old != Some(u.access.as_str()) {
            return Ok(u.access);
        }
        let next = self.token("/refresh", json!({"refresh_token": u.refresh})).await;
        let mut user = self.user.lock().unwrap();
        // (logged out, or signed in as somebody else, meanwhile)
        let same = user.as_ref().is_some_and(|n| n.refresh == u.refresh);
        match next {
            Ok(t) => {
                let access = t.access.clone();
                if same {
                    self.keep(&mut user, Some(t))
                }
                Ok(access)
            }
            Err(Refused::No) => {
                drop(user);
                if same {
                    self.change(None)
                }
                Err(CoreError::auth(RAN_OUT))
            }
            Err(Refused::Other(e)) => Err(e),
        }
    }

    // ---- Asking

    fn may(&self, group: &'static str) -> CoreResult<()> {
        let until = self.waits.lock().unwrap().get(group).copied();
        let text = match until.map_or(0, |u| u - now()) {
            left if left <= 0 => return Ok(()),
            left if left < 90 => format!("{left} seconds"),
            left if left < 5400 => format!("{} minutes", (left + 59) / 60),
            left => format!("{} hours", (left + 1800) / 3600),
        };
        Err(CoreError::upstream(format!("SoundCloud asks to wait: try again in {text}.")))
    }
    fn told_to_wait(&self, group: &'static str, resp: &reqwest::Response) -> CoreError {
        let head = |k: &str| resp.headers().get(k)?.to_str().ok()?.trim().parse::<i64>().ok();
        let wait = head("retry-after").or_else(|| Some(head("x-ratelimit-reset")? - now()));
        let wait = wait.unwrap_or(60).clamp(1, 86_400);
        self.waits.lock().unwrap().insert(group, now() + wait);
        self.may(group).err().unwrap_or_else(|| CoreError::upstream(BUSY))
    }
    async fn keeper(&self, path: &str, body: Option<Value>, group: &'static str) -> CoreResult<Value> {
        self.may(group)?;
        let at = format!("{}{path}", self.keeper);
        let ask = match &body {
            Some(b) => self.client.post(at).json(b),
            None => self.client.get(at),
        };
        let far = |_| CoreError::upstream(FAR);
        let resp = ask.timeout(Duration::from_secs(25)).send().await.map_err(far)?;
        let status = resp.status().as_u16();
        let wait = matches!(status, 429 | 503).then(|| self.told_to_wait(group, &resp));
        let v: Value = resp.json().await.unwrap_or_default();
        match status {
            200 if v.is_object() => Ok(v),
            503 if v["error"] == "off" => Err(CoreError::upstream(
                "SoundCloud is switched off in Soranix for now. Try again later.",
            )),
            401 => Err(CoreError::auth("SoundCloud did not accept the sign-in.")),
            404 if group == "k-play" => Err(CoreError::not_found(NO_STREAM)),
            404 => Err(CoreError::not_found(GONE)),
            _ => Err(wait.unwrap_or_else(|| CoreError::upstream(BUSY))),
        }
    }
    /// SoundCloud itself, with the user's login.
    async fn send(&self, method: &str, path: &str, body: Option<&Value>) -> CoreResult<reqwest::Response> {
        self.send_as(method, path, body, None).await
    }
    /// `form`: the parts of a form with a file, and what is between them.
    async fn send_as(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        form: Option<(&str, &[u8])>,
    ) -> CoreResult<reqwest::Response> {
        let full = match path.starts_with('/') {
            true => format!("{}{path}", self.api),
            false => path.to_owned(),
        };
        // (the next page's address comes from an answer: the login only goes to SoundCloud)
        let own = |a: &str| Url::parse(a).map(|u| u.origin());
        if !matches!((own(&full), own(&self.api)), (Ok(a), Ok(b)) if a == b) {
            return Err(CoreError::validation("not a SoundCloud address"));
        }
        let kind = group(&full);
        self.may(kind)?;
        let m = reqwest::Method::from_bytes(method.as_bytes())
            .map_err(|_| CoreError::validation("bad method"))?;
        let mut old: Option<String> = None;
        loop {
            let access = self.access(old.as_deref()).await?;
            let mut ask = self
                .client
                .request(m.clone(), &full)
                .header("Accept", "application/json; charset=utf-8")
                .header("Authorization", format!("OAuth {access}"))
                .timeout(Duration::from_secs(30));
            if let Some(b) = body {
                ask = ask.json(b)
            }
            if let Some((between, parts)) = form {
                let kind = format!("multipart/form-data; boundary={between}");
                ask = ask.header("Content-Type", kind).body(parts.to_vec())
            }
            let resp = ask.send().await.map_err(|_| CoreError::upstream(FAR))?;
            return match resp.status().as_u16() {
                200..=299 => Ok(resp),
                401 if old.is_none() => {
                    old = Some(access);
                    continue;
                }
                401 | 403 => Err(CoreError::auth("SoundCloud did not allow this.")),
                404 => Err(CoreError::not_found(GONE)),
                429 => Err(self.told_to_wait(kind, &resp)),
                n @ 400..=499 => {
                    Err(CoreError::validation(format!("SoundCloud did not accept this ({n}).")))
                }
                _ => Err(CoreError::upstream(BUSY)),
            };
        }
    }
    async fn mine(&self, method: &str, path: &str, body: Option<Value>) -> CoreResult<Value> {
        let resp = self.send(method, path, body.as_ref()).await?;
        let text = resp.text().await.map_err(|_| CoreError::upstream(FAR))?;
        if text.trim().is_empty() || method != "GET" && !text.trim_start().starts_with('{') {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_str(&text)?)
    }
    fn answer(&self, key: &str, good: Duration) -> Option<Value> {
        let all = self.answers.lock().unwrap();
        all.get(key).filter(|(at, _)| at.elapsed() < good).map(|(_, v)| v.clone())
    }
    fn remember_answer(&self, era: u64, key: String, v: &Value) {
        let mut all = self.answers.lock().unwrap();
        if self.era.load(Ordering::SeqCst) != era {
            return;
        }
        if all.len() >= 400 {
            all.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(600));
            if all.len() >= 400 {
                all.clear()
            }
        }
        all.insert(key, (Instant::now(), v.clone()));
    }
    /// A question that needs no login. `more` in the answer: there is another page.
    async fn ask(&self, what: &str, b: Value) -> CoreResult<Value> {
        let era = self.era.load(Ordering::SeqCst);
        let key = format!("{era} {what} {b}");
        if let Some(v) = self.answer(&key, good_for(what)) {
            return Ok(v);
        }
        let v = if self.signed_in() {
            let mut v = self.mine("GET", &direct(what, &b)?, None).await?;
            if let Some(next) = v.get("next_href").map(|n| n.is_string()) {
                v["more"] = json!(next)
            }
            v
        } else {
            let mut b = b;
            b["what"] = json!(what);
            let group = if what.starts_with("search") { "k-search" } else { "k-api" };
            self.keeper("/ask", Some(b), group).await?
        };
        self.remember_answer(era, key, &v);
        Ok(v)
    }
    /// One of the user's own lists, with its next pages.
    async fn own_list(&self, first: String, most: usize) -> CoreResult<Vec<Value>> {
        if !self.signed_in() {
            return Err(CoreError::auth(SIGN_IN));
        }
        let era = self.era.load(Ordering::SeqCst);
        let key = format!("{era} mine {first}");
        if let Some(v) = self.answer(&key, good_for("")) {
            return Ok(rows(&v));
        }
        let (mut out, mut next) = (vec![], Some(first));
        let mut seen = HashSet::new();
        for _ in 0..most {
            let Some(at) = next.take() else { break };
            if !seen.insert(at.clone()) {
                break;
            }
            let v = self.mine("GET", &at, None).await?;
            out.extend(rows(&v));
            next = next_of(&v);
        }
        self.remember_answer(era, key, &json!(out));
        Ok(out)
    }
    /// The songs of a playlist, blocked ones too, and whether these are all of them.
    async fn list_songs(&self, number: &str) -> CoreResult<(Vec<Value>, bool)> {
        let mut out = vec![];
        for page in 0..5 {
            let b = json!({"id": number, "limit": 200, "offset": page * 200});
            let v = self.ask("playlist-tracks", b).await?;
            let got = rows(&v);
            let end = got.is_empty() || v["more"] != true;
            out.extend(got);
            if end {
                return Ok((out, true));
            }
        }
        Ok((out, false))
    }
    /// What a SoundCloud address stands for: its kind and number.
    async fn resolve(&self, address: &str) -> CoreResult<(String, String)> {
        let era = self.era.load(Ordering::SeqCst);
        let key = format!("{era} link {address}");
        let v = match self.answer(&key, good_for("link")) {
            Some(v) => v,
            None => {
                let v = if self.signed_in() {
                    let path = format!("/resolve?url={}", urlencoding::encode(address));
                    same_names(&self.mine("GET", &path, None).await?)
                } else {
                    self.keeper("/ask", Some(json!({"what": "link", "url": address})), "k-api").await?
                };
                let v = json!({"kind": v["kind"], "id": val_str(v.get("id"))});
                self.remember_answer(era, key, &v);
                v
            }
        };
        let (kind, id) = (val_str(v.get("kind")), val_str(v.get("id")));
        match id.is_empty() {
            true => Err(CoreError::not_found(GONE)),
            false => Ok((kind, id)),
        }
    }
    /// Lists know people and playlists by their page ("/name/sets/x"); the API wants the number.
    async fn number(&self, id: &str, kind: &str) -> CoreResult<String> {
        if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(id.into());
        }
        if let Some(n) = self.numbers.lock().unwrap().get(id) {
            return Ok(n.clone());
        }
        if !id.starts_with('/') {
            // (its own mixes: not in the API)
            return Err(CoreError::not_found("This list is no longer available from SoundCloud."));
        }
        let (is, n) = self.resolve(&format!("{WEB}{id}")).await?;
        if is != kind {
            return Err(CoreError::not_found(GONE));
        }
        self.numbers.lock().unwrap().insert(id.into(), n.clone());
        Ok(n)
    }

    // ---- What Soranix shows

    pub async fn account(&self) -> CoreResult<Option<Account>> {
        if !self.signed_in() {
            return Ok(None);
        }
        Ok(Some(account_of(&self.me().await?)))
    }
    async fn me(&self) -> CoreResult<Value> {
        let era = self.era.load(Ordering::SeqCst);
        let key = format!("{era} me");
        if let Some(v) = self.answer(&key, good_for("")) {
            return Ok(v);
        }
        let v = same_names(&self.mine("GET", "/me", None).await?);
        self.remember_answer(era, key, &v);
        Ok(v)
    }
    async fn find_page(&self, q: &str, filter: &str, next: Option<&str>) -> CoreResult<PageResult> {
        let q: String = q.trim().chars().take(200).collect();
        let mut offset: u64 = next.and_then(|n| n.parse().ok()).unwrap_or(0);
        if q.is_empty() {
            return Ok(PageResult { items: vec![], next: None });
        }
        let what = match filter {
            "artists" => "search-users",
            "albums" | "playlists" => "search-playlists",
            _ => "search-tracks",
        };
        // Albums and playlists come mixed: a page may have none of what is wanted.
        for n in 0.. {
            let v = self.ask(what, json!({"q": q, "limit": 50, "offset": offset})).await?;
            let mut items = self.remember(&v);
            if what == "search-playlists" {
                items.retain(|c| is_album(c) == (filter == "albums"))
            }
            let next_offset = offset.checked_add(50);
            let more = v["more"] == true && next_offset.is_some();
            if !more || !items.is_empty() || n == 2 {
                return Ok(PageResult {
                    items,
                    next: next_offset.filter(|_| more).map(|o| o.to_string()),
                });
            }
            let Some(next_offset) = next_offset else {
                return Ok(PageResult { items, next: None });
            };
            offset = next_offset;
        }
        unreachable!()
    }
    /// What an answer has. The numbers are kept, so that opening one takes one request.
    fn remember(&self, v: &Value) -> Vec<Value> {
        let mut known = self.numbers.lock().unwrap();
        let card = |p: &Value| {
            let c = sc_card(p)?;
            if let (Some("playlist" | "user"), Some(at)) = (p["kind"].as_str(), c["id"].as_str()) {
                known.insert(at.into(), val_str(p.get("id")));
            }
            Some(c)
        };
        rows(v).iter().filter_map(card).collect()
    }
    /// Discover: songs of the people the user follows, and some genres. Only the first one is
    /// asked for; the others come empty and are asked for when they are looked at.
    async fn home(&self) -> CoreResult<Vec<Shelf>> {
        let shelf = |title: &str, id: String| Shelf {
            title: title.into(),
            items: vec![],
            more: Some(ShelfMore { id, params: None }),
        };
        let mut out: Vec<_> = GENRES.iter().map(|g| shelf(g, format!("genre:{g}"))).collect();
        if self.signed_in() {
            let new = format!("/me/feed/tracks?{HEARD}&limit=50");
            // (the genres are still good without it; nobody may be followed yet)
            let new = self.own_list(new, 1).await.unwrap_or_default();
            let new: Vec<_> = new.iter().map(|x| x.get("origin").unwrap_or(x)).map(same_names).collect();
            let items: Vec<_> = new.iter().filter_map(sc_card).collect();
            if !items.is_empty() {
                let title = "From people you follow".into();
                out.insert(0, Shelf { title, items, more: None });
                return Ok(out);
            }
        }
        let first = self.find_page(GENRES[0], "songs", None).await?;
        out[0].items = first.items;
        out[0].more = first.next.map(|_| ShelfMore { id: format!("genre:{}", GENRES[0]), params: None });
        Ok(out)
    }
    /// More of a genre of Discover, or its beginning.
    async fn section(&self, id: &str, next: Option<&str>) -> CoreResult<PageResult> {
        let genre = GENRES.iter().find(|g| id.strip_prefix("genre:") == Some(**g));
        let genre = genre.ok_or_else(|| CoreError::validation("unknown section"))?;
        self.find_page(genre, "songs", next).await
    }
    async fn playlist(&self, id: &str) -> CoreResult<Vec<Track>> {
        let n = self.number(id, "playlist").await?;
        Ok(self.list_songs(&n).await?.0.iter().filter_map(sc_song).collect())
    }
    async fn artist(&self, id: &str) -> CoreResult<Vec<Track>> {
        let n = self.number(id, "user").await?;
        Ok(songs(&self.ask("user-tracks", json!({"id": n, "limit": 50})).await?))
    }
    async fn liked(&self) -> CoreResult<Vec<Track>> {
        let v = self.own_list(format!("/me/likes/tracks?{HEARD}&{PAGED}&limit=200"), 1).await?;
        Ok(v.iter().filter_map(crate::soundcloud::sc_liked_song).collect())
    }
    async fn playlists(&self) -> CoreResult<Vec<Value>> {
        let own = self.own_list(format!("/me/playlists?show_tracks=false&{PAGED}&limit=200"), 3);
        let liked = self.own_list(format!("/me/likes/playlists?{PAGED}&limit=200"), 2);
        let (own, liked) = tokio::join!(own, liked);
        let (mut out, mut seen) = (vec![], HashSet::new());
        for (list, own) in [(own?, true), (liked?, false)] {
            for c in self.remember(&json!(list)) {
                if !seen.insert(val_str(c.get("id"))) {
                    continue;
                }
                let mut row = json!({ "own": own, "kind": if own { "playlist" } else { "playlist-like" } });
                for k in ["id", "name", "sub", "img", "num", "sharing", "description", "link"] {
                    row[k] = c[k].clone();
                }
                out.push(row)
            }
        }
        Ok(out)
    }
    async fn track(&self, id: &str) -> CoreResult<Value> {
        urn("tracks", id)?;
        Ok(same_names(&self.ask("track", json!({ "id": id })).await?))
    }
    async fn link(&self, address: &str) -> CoreResult<Value> {
        let bad = || CoreError::validation("not a SoundCloud link");
        let u = Url::parse(address).map_err(|_| bad())?;
        let host = u.host_str().unwrap_or("").to_ascii_lowercase();
        let own = ["soundcloud.com", "www.soundcloud.com", "m.soundcloud.com", "on.soundcloud.com"];
        if u.scheme() != "https" || !own.contains(&host.as_str()) {
            return Err(bad());
        }
        let (kind, n) = self.resolve(&format!("https://{host}{}", u.path())).await?;
        match kind.as_str() {
            "track" => {
                let gone = || CoreError::not_found("SoundCloud doesn't play this song here");
                let s = sc_song(&self.track(&n).await?).ok_or_else(gone)?;
                Ok(json!({"kind": "song", "title": s.title, "sub": s.artists.join(", "), "songs": [s]}))
            }
            "playlist" => {
                let v = same_names(&self.ask("playlist", json!({ "id": n })).await?);
                let by = v["user"]["username"].as_str().unwrap_or("SoundCloud");
                let img = crate::soundcloud::sc_art(v["artwork_url"].as_str().unwrap_or(""), "t67x67");
                Ok(json!({"kind": "playlist", "title": v["title"], "sub": by, "img": img,
                    "songs": self.playlist(&n).await?}))
            }
            "user" => {
                let v = self.ask("user-tracks", json!({"id": n, "limit": 50})).await?;
                let who = rows(&v).into_iter().next().map(|t| t["user"].clone()).unwrap_or_default();
                let img = crate::soundcloud::sc_art(who["avatar_url"].as_str().unwrap_or(""), "t67x67");
                Ok(json!({"kind": "artist", "title": who["username"].as_str().unwrap_or("SoundCloud"),
                    "sub": "Songs", "img": img, "songs": songs(&v)}))
            }
            _ => Err(CoreError::validation("Soranix can't play this kind of SoundCloud link")),
        }
    }
    /// The music server's address of a song. It runs out by itself; the music comes from there.
    async fn stream(&self, id: &str) -> CoreResult<StreamInfo> {
        let track = urn("tracks", id)?;
        let paid = || CoreError::auth("Go+ only - skipped");
        let none = || CoreError::upstream(NO_STREAM);
        let (url, hls) = if self.signed_in() {
            let v = self.mine("GET", &format!("/tracks/{track}/streams"), None).await?;
            let have = |k: &str| v[k].as_str().filter(|u| !u.is_empty());
            let all = ["hls_mp3_128_url", "hls_aac_160_url", "http_mp3_128_url"];
            let Some((kind, at)) = all.iter().find_map(|k| Some((k, have(k)?))) else {
                return Err(if have("preview_mp3_128_url").is_some() { paid() } else { none() });
            };
            // (this address wants the login, and leads to one that doesn't)
            (self.send("GET", at, None).await?.url().clone(), kind.starts_with("hls"))
        } else {
            let v = self.keeper("/ask", Some(json!({"what": "play", "id": id})), "k-play").await?;
            let kind = v["type"].as_str().unwrap_or("");
            if kind.starts_with("preview") {
                return Err(paid());
            }
            let url = v["url"].as_str().and_then(|u| Url::parse(u).ok()).ok_or_else(none)?;
            (url, kind.starts_with("hls"))
        };
        if !music(&url) {
            return Err(none());
        }
        Ok(StreamInfo { url: url.into(), hls, kbps: None, mime: None, track: Track::new(id, "") })
    }

    // ---- Changes

    async fn like(&self, ids: &[String], on: bool) -> CoreResult<bool> {
        for id in ids {
            let path = format!("/likes/tracks/{}", urn("tracks", id)?);
            let done = self.mine(if on { "POST" } else { "DELETE" }, &path, None).await;
            self.forget();
            done?;
        }
        Ok(true)
    }
    async fn like_playlist(&self, id: &str, on: bool) -> CoreResult<bool> {
        let path = format!("/likes/playlists/{}", self.list_urn(id).await?);
        self.mine(if on { "POST" } else { "DELETE" }, &path, None).await?;
        self.forget();
        Ok(true)
    }
    async fn list_urn(&self, id: &str) -> CoreResult<String> {
        if !self.signed_in() {
            return Err(CoreError::auth(SIGN_IN));
        }
        urn("playlists", &self.number(id, "playlist").await?)
    }
    /// Gives a playlist its picture.
    async fn set_picture(&self, urn: &str, jpeg: &[u8]) -> CoreResult<()> {
        const BETWEEN: &str = "soranix-playlist-picture-5d1c0c0b7a";
        let mut parts = format!(
            "--{BETWEEN}\r\nContent-Disposition: form-data; name=\"playlist[artwork_data]\"; \
             filename=\"cover.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n"
        )
        .into_bytes();
        parts.extend_from_slice(jpeg);
        parts.extend_from_slice(format!("\r\n--{BETWEEN}--\r\n").as_bytes());
        self.send_as("PUT", &format!("/playlists/{urn}"), None, Some((BETWEEN, &parts))).await?;
        Ok(())
    }
    /// `more`: a `description`, the `sharing` and a `picture` (JPEG, in base64) if there are any.
    async fn new_playlist(&self, title: &str, ids: &[String], more: &Value) -> CoreResult<Value> {
        let tracks: Vec<_> = ids.iter().filter_map(|i| urn("tracks", i).ok()).collect();
        let tracks: Vec<_> = tracks.iter().map(|u| json!({ "urn": u })).collect();
        let sharing = if more["sharing"] == "public" { "public" } else { "private" };
        let mut body = json!({"playlist": {"title": list_name(title)?, "sharing": sharing, "tracks": tracks}});
        if let Some(about) = more["description"].as_str().filter(|d| !d.is_empty()) {
            body["playlist"]["description"] = json!(about.chars().take(4000).collect::<String>())
        }
        let v = self.mine("POST", "/playlists", Some(body)).await?;
        self.forget();
        let made = self.remember(&json!([&v])).pop();
        let mut made = made.ok_or_else(|| CoreError::upstream("SoundCloud did not make the playlist"))?;
        if let Some(picture) = more["picture"].as_str() {
            use base64::Engine;
            let jpeg = base64::engine::general_purpose::STANDARD.decode(picture);
            let id = match v["urn"].as_str().and_then(|u| u.rsplit(':').next()) {
                Some(id) => id.to_owned(),
                None => val_str(v.get("id")),
            };
            let taken = match (jpeg, urn("playlists", &id)) {
                (Ok(jpeg), Ok(urn)) => self.set_picture(&urn, &jpeg).await.is_ok(),
                _ => false,
            };
            // (the playlist is there all the same)
            made["picture_refused"] = json!(!taken);
            self.forget()
        }
        Ok(made)
    }
    /// One of the user's own playlists, with the numbers of all its songs.
    async fn own(&self, id: &str) -> CoreResult<(String, Vec<u64>)> {
        let urn = self.list_urn(id).await?;
        // (as it is now, not as it was remembered)
        self.forget();
        let number = urn.rsplit(':').next().unwrap_or("");
        let about = self.ask("playlist", json!({ "id": number }));
        let (list, songs, me) = tokio::join!(about, self.list_songs(number), self.me());
        let (list, (songs, whole), me) = (same_names(&list?), songs?, val_str(me?.get("id")));
        let owner = match val_str(list.get("user_id")) {
            o if o.is_empty() => val_str(list["user"].get("id")),
            o => o,
        };
        if me.is_empty() || owner != me {
            return Err(CoreError::auth("this isn't your playlist"));
        }
        let now: Vec<u64> = songs.iter().filter_map(|t| t["id"].as_u64()).collect();
        let count = list["track_count"].as_u64().unwrap_or(now.len() as u64);
        // A change sends the whole list: what is missing here would be gone.
        if !whole || now.len() < songs.len() || count != now.len() as u64 {
            return Err(CoreError::upstream(
                "SoundCloud didn't send every song of this playlist, so nothing was changed.",
            ));
        }
        Ok((urn, now))
    }
    async fn set_songs(&self, urn: &str, ids: &[u64]) -> CoreResult<()> {
        let tracks: Vec<_> = ids.iter().map(|n| json!({ "urn": format!("soundcloud:tracks:{n}") })).collect();
        let body = json!({ "playlist": { "tracks": tracks } });
        let done = self.mine("PUT", &format!("/playlists/{urn}"), Some(body)).await;
        self.forget();
        done.map(|_| ())
    }
    async fn add_to_playlist(&self, id: &str, ids: &[String]) -> CoreResult<bool> {
        let (urn, mut now) = self.own(id).await?;
        let before = now.len();
        for n in ids.iter().filter_map(|i| i.parse().ok()) {
            if !now.contains(&n) {
                now.push(n)
            }
        }
        if now.len() > before {
            self.set_songs(&urn, &now).await?
        }
        Ok(true)
    }
    async fn remove_from_playlist(&self, id: &str, ids: &[String]) -> CoreResult<usize> {
        let (urn, now) = self.own(id).await?;
        let gone: HashSet<u64> = ids.iter().filter_map(|i| i.parse().ok()).collect();
        let keep: Vec<u64> = now.iter().copied().filter(|n| !gone.contains(n)).collect();
        if keep.len() < now.len() {
            self.set_songs(&urn, &keep).await?
        }
        Ok(now.len() - keep.len())
    }
    async fn move_in_playlist(&self, id: &str, ids: &[String], to: Value) -> CoreResult<Vec<String>> {
        let to: MoveTarget = serde_json::from_value(to).map_err(|_| CoreError::validation("bad move"))?;
        let (urn, now) = self.own(id).await?;
        let now: Vec<String> = now.iter().map(u64::to_string).collect();
        let order = reorder_ids(&now, ids, &to).map_err(CoreError::validation)?;
        if order != now {
            let order: Vec<u64> = order.iter().filter_map(|s| s.parse().ok()).collect();
            self.set_songs(&urn, &order).await?
        }
        Ok(order)
    }
    async fn edit_playlist(&self, id: &str, change: &Value) -> CoreResult<Value> {
        let mut body = json!({});
        if let Some(t) = change["title"].as_str() {
            body["title"] = json!(list_name(t)?)
        }
        if let Some(d) = change["description"].as_str() {
            body["description"] = json!(d.chars().take(4000).collect::<String>())
        }
        if let Some(s) = change["sharing"].as_str() {
            if !matches!(s, "public" | "private") {
                return Err(CoreError::validation("bad sharing"));
            }
            body["sharing"] = json!(s)
        }
        // (SoundCloud itself refuses changes to somebody else's)
        let path = format!("/playlists/{}", self.list_urn(id).await?);
        let v = self.mine("PUT", &path, Some(json!({ "playlist": body }))).await?;
        self.forget();
        Ok(self.remember(&json!([v])).pop().unwrap_or(Value::Null))
    }
    async fn delete_playlist(&self, id: &str) -> CoreResult<bool> {
        let path = format!("/playlists/{}", self.list_urn(id).await?);
        self.mine("DELETE", &path, None).await?;
        self.forget();
        self.numbers.lock().unwrap().remove(id);
        Ok(true)
    }

    // ---- Comments

    async fn comments(&self, id: &str) -> CoreResult<Value> {
        let answer = |off: bool, items: Vec<Value>| json!({"disabled": off, "timed": true, "items": items});
        if urn("tracks", id.trim()).is_err() {
            return Ok(answer(false, vec![]));
        }
        let v = match self.ask("comments", json!({"id": id.trim(), "limit": 200})).await {
            Ok(v) => v,
            Err(CoreError::NotFound(_)) => return Ok(answer(true, vec![])),
            Err(CoreError::Auth(m)) if m.contains("not allow") => return Ok(answer(true, vec![])),
            Err(e) => return Err(e),
        };
        let (mut items, mut seen) = (vec![], HashSet::new());
        for c in rows(&v) {
            let (id, text) = (val_str(c.get("id")), c["body"].as_str().unwrap_or("").trim());
            if text.is_empty() || !id.is_empty() && !seen.insert(id.clone()) {
                continue;
            }
            // (the time in the song comes as a number or as text)
            let ts = c["timestamp"].as_f64().or_else(|| c["timestamp"].as_str()?.trim().parse().ok());
            let ts = ts.filter(|n: &f64| n.is_finite()).map(|n| n.round().max(0.) as i64);
            items.push(json!({
                "id": if id.is_empty() { items.len().to_string() } else { id },
                "ts": ts,
                "user": c["user"]["username"].as_str().unwrap_or("listener").trim(),
                "text": text,
                "at": c["created_at"].as_str().unwrap_or(""),
            }));
        }
        Ok(answer(false, items))
    }
    async fn post_comment(&self, id: &str, body: &str, at: f64) -> CoreResult<Value> {
        let text: String = body.trim().chars().take(500).collect();
        if text.is_empty() {
            return Err(CoreError::validation("empty comment"));
        }
        let at = at.round().max(0.) as i64;
        let path = format!("/tracks/{}/comments", urn("tracks", id.trim())?);
        let body = json!({ "comment": { "body": text, "timestamp": at } });
        let v = same_names(&self.mine("POST", &path, Some(body)).await?);
        self.forget();
        let id = match val_str(v.get("id")) {
            i if i.is_empty() => chrono::Utc::now().timestamp_millis().to_string(),
            i => i,
        };
        let user = v["user"]["username"].as_str().unwrap_or("you");
        Ok(json!({ "id": id, "ts": at, "user": user, "text": text }))
    }

    pub async fn dispatch(&self, op: &str, args: Vec<Value>) -> CoreResult<Value> {
        let text = |i: usize| args.get(i).map(val_to_string).unwrap_or_default();
        let list = |i: usize| -> Vec<String> {
            let l = args.get(i).and_then(Value::as_array).into_iter().flatten();
            l.map(val_to_string).collect()
        };
        Ok(match op {
            "signedIn" => json!(self.signed_in()),
            "ping" => json!(true),
            "account" => serde_json::to_value(self.account().await?)?,
            "find" => json!(self.find_page(&text(0), &text(1), None).await?.items),
            "findPage" => {
                let next = args.get(2).and_then(Value::as_str);
                serde_json::to_value(self.find_page(&text(0), &text(1), next).await?)?
            }
            "home" => serde_json::to_value(self.home().await?)?,
            "shelfMore" => {
                let next = args.get(2).and_then(Value::as_str);
                serde_json::to_value(self.section(&text(0), next).await?)?
            }
            "playlist" | "album" => serde_json::to_value(self.playlist(&text(0)).await?)?,
            "artist" => serde_json::to_value(self.artist(&text(0)).await?)?,
            "liked" => serde_json::to_value(self.liked().await?)?,
            "playlists" => json!(self.playlists().await?),
            "link" => self.link(&text(0)).await?,
            "trackLink" => {
                let v = self.track(&text(0)).await?;
                json!(v["permalink_url"].as_str().unwrap_or(""))
            }
            "stream" => serde_json::to_value(self.stream(&text(0)).await?)?,
            "like" => json!(self.like(&list(0), true).await?),
            "unlike" => json!(self.like(&list(0), false).await?),
            "likePlaylist" => {
                let on = args.get(1).and_then(Value::as_bool).unwrap_or(false);
                json!(self.like_playlist(&text(0), on).await?)
            }
            "newPlaylist" => {
                let more = args.get(2).cloned().unwrap_or(Value::Null);
                self.new_playlist(&text(0), &list(1), &more).await?
            }
            "addToPlaylist" => json!(self.add_to_playlist(&text(0), &list(1)).await?),
            "removeFromPlaylist" => json!(self.remove_from_playlist(&text(0), &list(1)).await?),
            "moveInPlaylist" => {
                let to = args.get(2).cloned().unwrap_or(Value::Null);
                json!(self.move_in_playlist(&text(0), &list(1), to).await?)
            }
            "editPlaylist" => {
                let change = args.get(1).cloned().unwrap_or(Value::Null);
                self.edit_playlist(&text(0), &change).await?
            }
            "deletePlaylist" => json!(self.delete_playlist(&text(0)).await?),
            "comments" => self.comments(&text(0)).await?,
            "postComment" => {
                let at = args.get(2).and_then(Value::as_f64).unwrap_or(0.);
                self.post_comment(&text(0), &text(1), at).await?
            }
            "dlLink" => {
                return Err(CoreError::validation(
                    "SoundCloud doesn't allow saving its songs",
                ))
            }
            _ => return Err(CoreError::validation("unknown SoundCloud call")),
        })
    }
}

#[cfg(test)]
#[path = "soundcloud_official_tests.rs"]
mod tests;
