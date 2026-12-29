//! Jellyfin: your own music server through its REST API (Jellyfin 10.9 or newer).
//! Answers use the same shapes as Navidrome and Plex, so the player treats every service alike.
//! The password is sent once to sign in. Only the address, user and access token are kept.
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use url::Url;

use crate::error::{CoreError, CoreResult};
use crate::models::{
    Account, Album, Artist, LyricsResult, PageResult, Playlist, Shelf, ShelfMore, StreamInfo, Track,
};
use crate::navidrome::FileDownloadInfo;
use crate::storage::{load_locked_json, save_locked_json, SecretLocker};

const PAGE: usize = 40;
const HOME_PAGE: usize = 60;
/// Jellyfin counts time in 100 ns ticks.
const TICKS: u64 = 10_000;
const NOT_CONNECTED: &str = "Connect to your Jellyfin server first (library).";

type Params<'a> = Vec<(&'a str, String)>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JellyfinLogin {
    pub base: String,
    pub device_id: String,
    pub user: String,
    pub user_id: String,
    pub token: String,
    #[serde(default)]
    pub server_version: String,
}

/// Discover's sections: id, title and what each one asks the server for.
const LISTS: [(&str, &str, &[(&str, &str)]); 6] = [
    (
        "newest",
        "Recently added",
        &[
            ("IncludeItemTypes", "MusicAlbum"),
            ("SortBy", "DateCreated"),
            ("SortOrder", "Descending"),
        ],
    ),
    (
        "recent",
        "Recently played",
        &[
            ("IncludeItemTypes", "Audio"),
            ("SortBy", "DatePlayed"),
            ("SortOrder", "Descending"),
            ("Filters", "IsPlayed"),
        ],
    ),
    (
        "randomSongs",
        "Random songs",
        &[("IncludeItemTypes", "Audio"), ("SortBy", "Random")],
    ),
    (
        "frequent",
        "Most played",
        &[
            ("IncludeItemTypes", "Audio"),
            ("SortBy", "PlayCount"),
            ("SortOrder", "Descending"),
            ("Filters", "IsPlayed"),
        ],
    ),
    (
        "starred",
        "Favorite albums",
        &[
            ("IncludeItemTypes", "MusicAlbum"),
            ("Filters", "IsFavorite"),
            ("SortBy", "SortName"),
        ],
    ),
    (
        "random",
        "Random albums",
        &[("IncludeItemTypes", "MusicAlbum"), ("SortBy", "Random")],
    ),
];

pub struct JellyfinClient {
    file_path: PathBuf,
    locker: Arc<dyn SecretLocker>,
    client: reqwest::Client,
    version: String,
    login: Mutex<Option<JellyfinLogin>>,
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(text)
        .filter(|s| !s.is_empty())
        .collect()
}
fn seg(id: &str) -> String {
    urlencoding::encode(id).into_owned()
}

/// The server address as the browser shows it, without its /web page part.
/// A reverse proxy's sub-path stays.
pub fn clean_jellyfin_base(url: &str) -> CoreResult<String> {
    let bad = || CoreError::validation("the server address must start with http:// or https://");
    let raw = url.trim();
    let lower = raw.to_ascii_lowercase();
    let full = if lower.starts_with("http://") || lower.starts_with("https://") {
        raw.to_owned()
    } else {
        format!("http://{raw}")
    };
    let u = Url::parse(&full).map_err(|_| bad())?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() {
        return Err(bad());
    }
    let mut path = u.path().to_owned();
    if let Some(at) = path.find("/web") {
        let rest = &path[at + 4..];
        if rest.is_empty() || rest.starts_with('/') {
            path.truncate(at);
        }
    }
    Ok(format!(
        "{}{}",
        u.origin().ascii_serialization(),
        path.trim_end_matches('/')
    ))
}

/// Where each song ends up. `where_` is "up", "down", "top", "bottom" or {"before": id or null}.
pub fn moved_order(now: &[String], ids: &[String], where_: &Value) -> CoreResult<Vec<String>> {
    let pick: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut order = now.to_vec();
    let (moved, rest): (Vec<_>, Vec<_>) = now
        .iter()
        .cloned()
        .partition(|id| pick.contains(id.as_str()));
    match where_ {
        Value::String(s) => match s.as_str() {
            "top" => order = [moved, rest].concat(),
            "bottom" => order = [rest, moved].concat(),
            "up" => {
                for i in 1..order.len() {
                    if pick.contains(order[i].as_str()) && !pick.contains(order[i - 1].as_str()) {
                        order.swap(i - 1, i);
                    }
                }
            }
            "down" => {
                for i in (0..order.len().saturating_sub(1)).rev() {
                    if pick.contains(order[i].as_str()) && !pick.contains(order[i + 1].as_str()) {
                        order.swap(i, i + 1);
                    }
                }
            }
            _ => return Err(CoreError::validation("bad move")),
        },
        Value::Object(o) => {
            let before = o.get("before").map(text).unwrap_or_default();
            let at = rest
                .iter()
                .position(|id| !before.is_empty() && *id == before)
                .unwrap_or(rest.len());
            order = [&rest[..at], &moved[..], &rest[at..]].concat();
        }
        _ => return Err(CoreError::validation("bad move")),
    }
    Ok(order)
}

impl JellyfinClient {
    pub fn new(
        user_data: PathBuf,
        locker: Arc<dyn SecretLocker>,
        client: reqwest::Client,
        version: impl Into<String>,
    ) -> Arc<Self> {
        let file_path = user_data.join("jellyfin.json");
        let login = load_locked_json(&file_path, &locker);
        Arc::new(Self {
            file_path,
            locker,
            client,
            version: version.into(),
            login: Mutex::new(login),
        })
    }
    fn load(&self) -> Option<JellyfinLogin> {
        self.login.lock().unwrap().clone()
    }
    fn need(&self) -> CoreResult<JellyfinLogin> {
        self.load().ok_or_else(|| CoreError::auth(NOT_CONNECTED))
    }
    pub fn signed_in(&self) -> bool {
        self.load().is_some()
    }
    pub fn base(&self) -> String {
        self.load().map(|l| l.base).unwrap_or_default()
    }
    pub fn account(&self) -> Option<Account> {
        self.load().map(|l| account_of(&l))
    }
    fn auth_header(&self, device: &str, token: &str) -> String {
        let q = |s: &str| {
            s.chars()
                .filter(|c| !matches!(c, '"' | '\\') && !c.is_control())
                .collect::<String>()
        };
        let mut h = format!(
            "MediaBrowser Client=\"Soranix\", Device=\"Soranix Desktop\", DeviceId=\"{}\", Version=\"{}\"",
            q(device),
            q(&self.version)
        );
        if !token.is_empty() {
            h.push_str(&format!(", Token=\"{}\"", q(token)));
        }
        h
    }
    async fn call_as(
        &self,
        l: &JellyfinLogin,
        method: Method,
        path: &str,
        params: Params<'_>,
        body: Option<Value>,
    ) -> CoreResult<Value> {
        let params: Params = params.into_iter().filter(|(_, v)| !v.is_empty()).collect();
        let mut req = self
            .client
            .request(method, format!("{}{path}", l.base))
            .header("Authorization", self.auth_header(&l.device_id, &l.token))
            .timeout(Duration::from_secs(30));
        if !params.is_empty() {
            req = req.query(&params);
        }
        if let Some(b) = body {
            req = req.json(&b);
        }
        let resp = req.send().await.map_err(|_| {
            CoreError::upstream(format!("Could not reach the server at {}.", l.base))
        })?;
        match resp.status().as_u16() {
            401 if l.token.is_empty() => {
                return Err(CoreError::auth("Wrong user name or password."))
            }
            401 => {
                return Err(CoreError::auth(
                    "Your Jellyfin login is no longer valid: connect again.",
                ))
            }
            403 => {
                return Err(CoreError::upstream(
                    "Your Jellyfin user is not allowed to do this.",
                ))
            }
            404 => return Err(CoreError::not_found("The server could not find this.")),
            n if !resp.status().is_success() => {
                return Err(CoreError::upstream(format!("The server answered {n}.")))
            }
            _ => {}
        }
        let raw = resp.text().await.unwrap_or_default();
        Ok(serde_json::from_str(&raw).unwrap_or(Value::Null))
    }
    async fn call(
        &self,
        method: Method,
        path: &str,
        params: Params<'_>,
        body: Option<Value>,
    ) -> CoreResult<Value> {
        self.call_as(&self.need()?, method, path, params, body)
            .await
    }
    async fn get(&self, path: &str, params: Params<'_>) -> CoreResult<Value> {
        self.call(Method::GET, path, params, None).await
    }
    async fn items(&self, l: &JellyfinLogin, params: Params<'_>) -> CoreResult<Vec<Value>> {
        let mut all: Params = vec![("userId", l.user_id.clone()), ("Recursive", "true".into())];
        if params.iter().any(|(key, value)| *key == "IncludeItemTypes" && value == "Audio") {
            all.push(("Fields", "DateCreated".into()));
        }
        all.extend(params);
        Ok(rows(self.get("/Items", all).await?))
    }
    async fn entries(&self, l: &JellyfinLogin, id: &str) -> CoreResult<Vec<Value>> {
        let path = format!("/Playlists/{}/Items", seg(id));
        Ok(rows(
            self.get(&path, vec![("userId", l.user_id.clone()), ("Fields", "DateCreated".into())]).await?,
        ))
    }
    fn link(&self, l: &JellyfinLogin, path: &str, params: &[(&str, &str)]) -> CoreResult<String> {
        // Media elements cannot send headers, so the token travels in the address.
        let mut u = Url::parse(&format!("{}{path}", l.base))
            .map_err(|_| CoreError::internal("Bad server address"))?;
        u.query_pairs_mut()
            .extend_pairs(params)
            .append_pair("ApiKey", &l.token);
        Ok(u.into())
    }

    pub async fn set_login(&self, url: &str, user: &str, pass: &str) -> CoreResult<Account> {
        let base = clean_jellyfin_base(url)?;
        let user = user.trim();
        if user.is_empty() {
            return Err(CoreError::validation("give the user name"));
        }
        let device_id = self
            .load()
            .map(|l| l.device_id)
            .unwrap_or_else(|| hex::encode(rand::random::<[u8; 16]>()));
        let mut l = JellyfinLogin {
            base,
            device_id,
            user: user.into(),
            user_id: String::new(),
            token: String::new(),
            server_version: String::new(),
        };
        let info = self
            .call_as(&l, Method::GET, "/System/Info/Public", vec![], None)
            .await
            .unwrap_or(Value::Null);
        if text(&info["Id"]).is_empty() {
            return Err(CoreError::validation(
                "That address has no Jellyfin server (is it the address you open Jellyfin with?)",
            ));
        }
        let j = self
            .call_as(
                &l,
                Method::POST,
                "/Users/AuthenticateByName",
                vec![],
                Some(json!({"Username": user, "Pw": pass})),
            )
            .await?;
        l.token = text(&j["AccessToken"]);
        l.user_id = text(&j["User"]["Id"]);
        if l.token.is_empty() || l.user_id.is_empty() {
            return Err(CoreError::upstream("The server did not log you in."));
        }
        if let Some(name) = j["User"]["Name"].as_str().filter(|s| !s.is_empty()) {
            l.user = name.into();
        }
        l.server_version = text(&info["Version"]);
        save_locked_json(&self.file_path, &l, &self.locker, false)?;
        let account = account_of(&l);
        *self.login.lock().unwrap() = Some(l);
        Ok(account)
    }
    pub async fn logout(&self) -> bool {
        if self.signed_in() {
            let _ = self
                .call(Method::POST, "/Sessions/Logout", vec![], None)
                .await;
        }
        *self.login.lock().unwrap() = None;
        let _ = std::fs::remove_file(&self.file_path);
        true
    }
    pub async fn ping(&self) -> CoreResult<bool> {
        let l = self.need()?;
        self.get(&format!("/Users/{}", seg(&l.user_id)), vec![])
            .await?;
        Ok(true)
    }

    pub async fn find_page(
        &self,
        query: &str,
        filter: &str,
        next: Option<&str>,
    ) -> CoreResult<PageResult> {
        let l = self.need()?;
        let off: usize = next.and_then(|n| n.parse().ok()).unwrap_or(0);
        let page = || {
            vec![
                ("searchTerm", query.to_owned()),
                ("StartIndex", off.to_string()),
                ("Limit", PAGE.to_string()),
            ]
        };
        let found: Vec<Value> = match filter {
            "artists" => {
                let mut p = page();
                p.push(("userId", l.user_id.clone()));
                rows(self.get("/Artists", p).await?)
                    .iter()
                    .map(|a| json!(artist(&l, a)))
                    .collect()
            }
            "albums" => {
                let mut p = page();
                p.push(("IncludeItemTypes", "MusicAlbum".into()));
                self.items(&l, p)
                    .await?
                    .iter()
                    .map(|a| json!(album(&l, a)))
                    .collect()
            }
            _ => {
                let mut p = page();
                p.push(("IncludeItemTypes", "Audio".into()));
                songs(&l, &self.items(&l, p).await?)
                    .iter()
                    .map(|s| json!(s))
                    .collect()
            }
        };
        let next = (found.len() >= PAGE)
            .then(|| off.checked_add(PAGE))
            .flatten()
            .map(|n| n.to_string());
        Ok(PageResult { items: found, next })
    }
    async fn section(
        &self,
        l: &JellyfinLogin,
        params: &[(&'static str, &str)],
        off: usize,
    ) -> CoreResult<Vec<Value>> {
        let mut p: Params = params.iter().map(|(k, v)| (*k, v.to_string())).collect();
        p.push(("Limit", HOME_PAGE.to_string()));
        if off > 0 {
            p.push(("StartIndex", off.to_string()));
        }
        Ok(self
            .items(l, p)
            .await?
            .iter()
            .filter_map(|x| {
                if x["Type"] == "Audio" {
                    song(l, x).map(|s| json!(s))
                } else {
                    Some(json!(album(l, x)))
                }
            })
            .collect())
    }
    /// A section the server cannot answer is left out instead of emptying the page.
    pub async fn home(&self) -> CoreResult<Vec<Shelf>> {
        let l = self.need()?;
        let l = &l;
        let all =
            futures_util::future::join_all(LISTS.iter().map(|(id, title, params)| async move {
                (id, title, self.section(l, params, 0).await)
            }))
            .await;
        if all.iter().all(|(_, _, r)| r.is_err()) {
            if let Some((_, _, Err(e))) = all.into_iter().next() {
                return Err(e);
            }
            return Ok(vec![]);
        }
        Ok(all
            .into_iter()
            .filter_map(|(id, title, r)| {
                let items = r.ok().filter(|v| !v.is_empty())?;
                Some(Shelf {
                    title: title.to_string(),
                    items,
                    more: Some(ShelfMore {
                        id: id.to_string(),
                        params: None,
                    }),
                })
            })
            .collect())
    }
    pub async fn shelf_more(&self, id: &str, next: Option<&str>) -> CoreResult<PageResult> {
        let (kind, at) = match next.filter(|n| !n.is_empty()) {
            Some(n) => n.split_once(':').unwrap_or((n, "")),
            None => (id, "60"),
        };
        let Some((_, _, params)) = LISTS.iter().find(|(i, _, _)| *i == kind) else {
            return Err(CoreError::validation("unknown section"));
        };
        let random = params.contains(&("SortBy", "Random"));
        let off = if random { 0 } else { at.parse().unwrap_or(0) };
        let items = self.section(&self.need()?, params, off).await?;
        let next = if random {
            Some(format!("{kind}:0"))
        } else {
            (items.len() >= HOME_PAGE)
                .then(|| off.checked_add(HOME_PAGE))
                .flatten()
                .map(|n| format!("{kind}:{n}"))
        };
        Ok(PageResult { items, next })
    }
    pub async fn album(&self, id: &str) -> CoreResult<Vec<Track>> {
        let l = self.need()?;
        let list = self
            .items(
                &l,
                vec![
                    ("ParentId", id.into()),
                    ("IncludeItemTypes", "Audio".into()),
                    ("SortBy", "ParentIndexNumber,IndexNumber,SortName".into()),
                ],
            )
            .await?;
        Ok(songs(&l, &list))
    }
    /// Every song of an artist, album by album, newest album first.
    pub async fn artist(&self, id: &str) -> CoreResult<Vec<Track>> {
        let l = self.need()?;
        let mut list = self
            .items(
                &l,
                vec![
                    ("ArtistIds", id.into()),
                    ("IncludeItemTypes", "Audio".into()),
                    ("SortBy", "SortName".into()),
                    ("Limit", "2000".into()),
                ],
            )
            .await?;
        let n = |v: &Value| v.as_i64().unwrap_or(0);
        list.sort_by_cached_key(|s| {
            (
                n(&s["ProductionYear"]).saturating_neg(),
                text(&s["Album"]).to_lowercase(),
                n(&s["ParentIndexNumber"]),
                n(&s["IndexNumber"]),
            )
        });
        Ok(songs(&l, &list))
    }
    pub async fn playlist(&self, id: &str) -> CoreResult<Vec<Track>> {
        let l = self.need()?;
        Ok(songs(&l, &self.entries(&l, id).await?))
    }
    pub async fn liked(&self) -> CoreResult<Vec<Track>> {
        let l = self.need()?;
        let list = self
            .items(
                &l,
                vec![
                    ("IncludeItemTypes", "Audio".into()),
                    ("Filters", "IsFavorite".into()),
                    (
                        "SortBy",
                        "AlbumArtist,Album,ParentIndexNumber,IndexNumber".into(),
                    ),
                ],
            )
            .await?;
        Ok(songs(&l, &list))
    }
    pub async fn all_songs(&self, next: Option<&str>) -> CoreResult<PageResult> {
        const MANY: usize = 200;
        let l = self.need()?;
        let off: usize = next.and_then(|n| n.parse().ok()).unwrap_or(0);
        let list = self
            .items(
                &l,
                vec![
                    ("IncludeItemTypes", "Audio".into()),
                    ("SortBy", "SortName".into()),
                    ("StartIndex", off.to_string()),
                    ("Limit", MANY.to_string()),
                ],
            )
            .await?;
        Ok(PageResult {
            next: (list.len() >= MANY)
                .then(|| off.checked_add(MANY))
                .flatten()
                .map(|n| n.to_string()),
            items: songs(&l, &list).iter().map(|s| json!(s)).collect(),
        })
    }
    pub async fn playlists(&self) -> CoreResult<Vec<Playlist>> {
        let l = self.need()?;
        Ok(self
            .items(
                &l,
                vec![
                    ("IncludeItemTypes", "Playlist".into()),
                    ("MediaTypes", "Audio".into()),
                    ("Fields", "ChildCount".into()),
                    ("SortBy", "SortName".into()),
                ],
            )
            .await?
            .iter()
            .map(|p| playlist(&l, p))
            .collect())
    }
    pub async fn starred_more(&self) -> CoreResult<Value> {
        let l = self.need()?;
        let (albums, artists) = tokio::try_join!(
            self.items(
                &l,
                vec![
                    ("IncludeItemTypes", "MusicAlbum".into()),
                    ("Filters", "IsFavorite".into()),
                    ("SortBy", "SortName".into()),
                ],
            ),
            self.get(
                "/Artists",
                vec![
                    ("userId", l.user_id.clone()),
                    ("isFavorite", "true".into()),
                    ("SortBy", "SortName".into()),
                ],
            )
        )?;
        Ok(json!({
            "albums": albums.iter().map(|a| album(&l, a)).collect::<Vec<_>>(),
            "artists": rows(artists).iter().map(|a| artist(&l, a)).collect::<Vec<_>>(),
        }))
    }
    async fn favorite(&self, id: &str, on: bool) -> CoreResult<()> {
        let l = self.need()?;
        self.call(
            if on { Method::POST } else { Method::DELETE },
            &format!("/UserFavoriteItems/{}", seg(id)),
            vec![("userId", l.user_id)],
            None,
        )
        .await?;
        Ok(())
    }
    pub async fn star_item(&self, kind: &str, id: &str, on: bool) -> CoreResult<bool> {
        if !matches!(kind, "album" | "artist") || id.is_empty() {
            return Err(CoreError::validation("only albums and artists"));
        }
        self.favorite(id, on).await?;
        Ok(true)
    }
    pub async fn like(&self, ids: &[String], on: bool) -> CoreResult<bool> {
        for id in ids {
            self.favorite(id, on).await?;
        }
        Ok(true)
    }
    pub async fn new_playlist(&self, title: &str, ids: &[String]) -> CoreResult<Playlist> {
        let name: String = title.trim().chars().take(200).collect();
        if name.is_empty() {
            return Err(CoreError::validation("give the playlist a name"));
        }
        let l = self.need()?;
        let j = self
            .call(
                Method::POST,
                "/Playlists",
                vec![],
                Some(json!({"Name": name, "Ids": ids, "UserId": l.user_id, "MediaType": "Audio"})),
            )
            .await?;
        let id = text(&j["Id"]);
        if id.is_empty() {
            return Err(CoreError::upstream("the server did not make the playlist"));
        }
        let mut p = playlist(
            &l,
            &json!({"Id": id, "Name": name, "ChildCount": ids.len()}),
        );
        p.item_type = Some("playlist".into());
        Ok(p)
    }
    pub async fn add_to_playlist(&self, id: &str, ids: &[String]) -> CoreResult<bool> {
        let l = self.need()?;
        let have: HashSet<String> = self
            .entries(&l, id)
            .await?
            .iter()
            .map(|s| text(&s["Id"]))
            .collect();
        let add: Vec<&str> = ids
            .iter()
            .filter(|x| !have.contains(*x))
            .map(String::as_str)
            .collect();
        if !add.is_empty() {
            self.call(
                Method::POST,
                &format!("/Playlists/{}/Items", seg(id)),
                vec![("ids", add.join(",")), ("userId", l.user_id)],
                None,
            )
            .await?;
        }
        Ok(true)
    }
    pub async fn edit_playlist(&self, id: &str, change: &Value) -> CoreResult<Playlist> {
        let l = self.need()?;
        let mut p = self
            .get(
                &format!("/Items/{}", seg(id)),
                vec![("userId", l.user_id.clone())],
            )
            .await?;
        let mut body = serde_json::Map::new();
        if let Some(t) = change["title"].as_str() {
            if t.trim().is_empty() {
                return Err(CoreError::validation("give the playlist a name"));
            }
            body.insert("Name".into(), json!(t.trim()));
            p["Name"] = json!(t.trim());
        }
        if let Some(s) = change["sharing"].as_str() {
            body.insert("IsPublic".into(), json!(s == "public"));
            p["OpenAccess"] = json!(s == "public");
        }
        if !body.is_empty() {
            self.call(
                Method::POST,
                &format!("/Playlists/{}", seg(id)),
                vec![],
                Some(Value::Object(body)),
            )
            .await?;
        }
        let mut p = playlist(&l, &p);
        p.item_type = Some("playlist".into());
        Ok(p)
    }
    pub async fn delete_playlist(&self, id: &str) -> CoreResult<bool> {
        self.call(Method::DELETE, &format!("/Items/{}", seg(id)), vec![], None)
            .await?;
        Ok(true)
    }
    /// Takes out every copy of the picked songs and says how many entries went.
    pub async fn remove_from_playlist(&self, id: &str, ids: &[String]) -> CoreResult<usize> {
        let l = self.need()?;
        let gone: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let at: Vec<String> = self
            .entries(&l, id)
            .await?
            .iter()
            .filter(|s| gone.contains(text(&s["Id"]).as_str()))
            .map(|s| text(&s["PlaylistItemId"]))
            .filter(|s| !s.is_empty())
            .collect();
        if !at.is_empty() {
            self.call(
                Method::DELETE,
                &format!("/Playlists/{}/Items", seg(id)),
                vec![("entryIds", at.join(","))],
                None,
            )
            .await?;
        }
        Ok(at.len())
    }
    /// Jellyfin moves one entry at a time: each one out of place goes to where it should be.
    pub async fn move_in_playlist(
        &self,
        id: &str,
        ids: &[String],
        where_: &Value,
    ) -> CoreResult<Vec<String>> {
        let l = self.need()?;
        let mut cur: Vec<(String, String)> = self
            .entries(&l, id)
            .await?
            .iter()
            .map(|s| (text(&s["Id"]), text(&s["PlaylistItemId"])))
            .collect();
        let now: Vec<String> = cur.iter().map(|c| c.0.clone()).collect();
        let order = moved_order(&now, ids, where_)?;
        for i in 0..order.len() {
            if cur[i].0 == order[i] {
                continue;
            }
            let Some(j) = (i + 1..cur.len()).find(|&j| cur[j].0 == order[i]) else {
                continue;
            };
            let entry = cur.remove(j);
            let path = format!("/Playlists/{}/Items/{}/Move/{i}", seg(id), seg(&entry.1));
            self.call(Method::POST, &path, vec![], None).await?;
            cur.insert(i, entry);
        }
        Ok(order)
    }
    /// The original file when it can be played, otherwise the server converts it to mp3.
    pub async fn stream(&self, id: &str) -> CoreResult<StreamInfo> {
        let l = self.need()?;
        let item = self
            .get(
                &format!("/Items/{}", seg(id)),
                vec![("userId", l.user_id.clone())],
            )
            .await?;
        let track = song(&l, &item)
            .ok_or_else(|| CoreError::not_found("the server could not find this song"))?;
        let url = self.link(
            &l,
            &format!("/Audio/{}/universal", seg(id)),
            &[
                ("UserId", &l.user_id),
                ("DeviceId", &l.device_id),
                ("MaxStreamingBitrate", "140000000"),
                (
                    "Container",
                    "opus,webm|opus,mp3,aac,m4a|aac,m4b|aac,flac,webma,webm|webma,wav,ogg",
                ),
                ("TranscodingContainer", "mp3"),
                ("TranscodingProtocol", "http"),
                ("AudioCodec", "mp3"),
            ],
        )?;
        Ok(StreamInfo {
            url,
            hls: false,
            kbps: None,
            mime: None,
            track,
        })
    }
    pub async fn lyrics(&self, id: &str) -> Option<LyricsResult> {
        let j = self
            .get(&format!("/Audio/{}/Lyrics", seg(id)), vec![])
            .await
            .ok()?;
        let lines = j["Lyrics"].as_array().filter(|l| !l.is_empty())?;
        let stamp = |ticks: u64| {
            let ms = ticks / TICKS;
            format!("[{:02}:{:05.2}]", ms / 60000, (ms % 60000) as f64 / 1000.)
        };
        let join =
            |f: &dyn Fn(&Value) -> String| lines.iter().map(f).collect::<Vec<_>>().join("\n");
        Some(LyricsResult {
            source: "jellyfin".into(),
            track_name: text(&j["Metadata"]["Title"]),
            artist_name: text(&j["Metadata"]["Artist"]),
            instrumental: false,
            plain_lyrics: join(&|x| text(&x["Text"])),
            synced_lyrics: if lines.iter().any(|x| !x["Start"].is_null()) {
                join(&|x| stamp(x["Start"].as_u64().unwrap_or(0)) + &text(&x["Text"]))
            } else {
                String::new()
            },
        })
    }
    /// "Now playing" (`played` false) or a finished play, for the server's play counts.
    pub async fn scrobble(&self, id: &str, played: bool) -> CoreResult<bool> {
        let l = self.need()?;
        if played {
            self.call(
                Method::POST,
                &format!("/UserPlayedItems/{}", seg(id)),
                vec![("userId", l.user_id)],
                None,
            )
            .await?;
        } else {
            self.call(
                Method::POST,
                "/Sessions/Playing",
                vec![],
                Some(json!({"ItemId": id, "PositionTicks": 0, "CanSeek": true, "PlayMethod": "DirectStream"})),
            )
            .await?;
        }
        Ok(true)
    }
    /// The song's original file, for Download.
    pub async fn file_for(&self, id: &str) -> CoreResult<FileDownloadInfo> {
        let l = self.need()?;
        let item = self
            .get(
                &format!("/Items/{}", seg(id)),
                vec![
                    ("userId", l.user_id.clone()),
                    ("Fields", "MediaSources".into()),
                ],
            )
            .await?;
        let src = &item["MediaSources"][0];
        let mut suffix = text(&src["Container"]);
        if suffix.is_empty() {
            let file = text(&src["Path"]);
            suffix = file
                .rsplit(['/', '\\'])
                .next()
                .and_then(|n| n.rsplit_once('.'))
                .map(|(_, e)| e.to_owned())
                .unwrap_or_default();
        }
        Ok(FileDownloadInfo {
            url: self.link(&l, &format!("/Items/{}/Download", seg(id)), &[])?,
            suffix: suffix.split(',').next().unwrap_or("").to_ascii_lowercase(),
            size: src["Size"].as_u64().unwrap_or(0),
        })
    }
    /// The server's own web page for an album, artist or playlist.
    pub fn web_link(&self, id: &str) -> Option<String> {
        let base = self.base();
        (!base.is_empty() && !id.is_empty()).then(|| format!("{base}/web/#/details?id={}", seg(id)))
    }

    pub async fn dispatch(&self, fn_name: &str, args: Vec<Value>) -> CoreResult<Value> {
        let s = |i: usize| args.get(i).map(text).unwrap_or_default();
        let list = |i: usize| args.get(i).map(strings).unwrap_or_default();
        let on = |i: usize| args.get(i).and_then(Value::as_bool).unwrap_or(false);
        let next = args.get(2).and_then(Value::as_str);
        Ok(match fn_name {
            "signedIn" => json!(self.signed_in()),
            "base" => json!(self.base()),
            "setLogin" => json!(self.set_login(&s(0), &s(1), &s(2)).await?),
            "logout" => json!(self.logout().await),
            "account" => json!(self.account()),
            "ping" => json!(self.ping().await?),
            "findPage" => json!(self.find_page(&s(0), &s(1), next).await?),
            "home" => json!(self.home().await?),
            "shelfMore" => json!(self.shelf_more(&s(0), next).await?),
            "allSongs" => json!(self.all_songs(args.first().and_then(Value::as_str)).await?),
            "album" => json!(self.album(&s(0)).await?),
            "artist" => json!(self.artist(&s(0)).await?),
            "playlist" => json!(self.playlist(&s(0)).await?),
            "liked" => json!(self.liked().await?),
            "playlists" => json!(self.playlists().await?),
            "starredMore" => self.starred_more().await?,
            "starItem" => json!(self.star_item(&s(0), &s(1), on(2)).await?),
            "like" => json!(self.like(&list(0), true).await?),
            "unlike" => json!(self.like(&list(0), false).await?),
            "newPlaylist" => json!(self.new_playlist(&s(0), &list(1)).await?),
            "addToPlaylist" => json!(self.add_to_playlist(&s(0), &list(1)).await?),
            "editPlaylist" => {
                let change = args.get(1).cloned().unwrap_or(Value::Null);
                json!(self.edit_playlist(&s(0), &change).await?)
            }
            "deletePlaylist" => json!(self.delete_playlist(&s(0)).await?),
            "removeFromPlaylist" => json!(self.remove_from_playlist(&s(0), &list(1)).await?),
            "moveInPlaylist" => {
                let where_ = args.get(2).cloned().unwrap_or(Value::Null);
                json!(self.move_in_playlist(&s(0), &list(1), &where_).await?)
            }
            "stream" => json!(self.stream(&s(0)).await?),
            "lyrics" => json!(self.lyrics(&s(0)).await),
            "scrobble" => json!(self.scrobble(&s(0), on(1)).await?),
            _ => return Err(CoreError::validation("unknown Jellyfin call")),
        })
    }
}

fn account_of(l: &JellyfinLogin) -> Account {
    let host = Url::parse(&l.base)
        .ok()
        .and_then(|u| {
            let host = u.host_str()?.to_owned();
            Some(u.port().map_or(host.clone(), |p| format!("{host}:{p}")))
        })
        .unwrap_or_default();
    Account {
        name: l.user.clone(),
        handle: format!("{}@{host}", l.user),
        base: Some(l.base.clone()),
        server_name: None,
        kept: None,
    }
}
fn rows(mut v: Value) -> Vec<Value> {
    match v["Items"].take() {
        Value::Array(a) => a,
        _ => vec![],
    }
}
fn image(l: &JellyfinLogin, id: &str, tag: &str, size: u32) -> String {
    if id.is_empty() || tag.is_empty() {
        return String::new();
    }
    format!(
        "{}/Items/{}/Images/Primary?maxWidth={size}&maxHeight={size}&quality=90&tag={}",
        l.base,
        seg(id),
        seg(tag)
    )
}
fn song(l: &JellyfinLogin, s: &Value) -> Option<Track> {
    if s["Type"] != "Audio" {
        return None;
    }
    let own = text(&s["ImageTags"]["Primary"]);
    let (at, tag) = if own.is_empty() {
        (text(&s["AlbumId"]), text(&s["AlbumPrimaryImageTag"]))
    } else {
        (text(&s["Id"]), own)
    };
    let mut t = Track::new(text(&s["Id"]), text(&s["Name"]));
    t.artists = strings(&s["Artists"]);
    if t.artists.is_empty() {
        t.artists
            .extend(Some(text(&s["AlbumArtist"])).filter(|a| !a.is_empty()));
    }
    t.album = text(&s["Album"]);
    t.dur = s["RunTimeTicks"].as_u64().unwrap_or(0).saturating_add(TICKS / 2) / TICKS;
    t.img = image(l, &at, &tag, 64);
    t.img_large = image(l, &at, &tag, 600);
    t.album_id = Some(text(&s["AlbumId"]));
    t.artist_id = Some(text(&s["ArtistItems"][0]["Id"]));
    t.starred = Some(s["UserData"]["IsFavorite"].as_bool().unwrap_or(false));
    t.added = crate::models::date_added(&s["DateCreated"]);
    t.playlist_item_id = Some(text(&s["PlaylistItemId"])).filter(|p| !p.is_empty());
    Some(t)
}
fn songs(l: &JellyfinLogin, list: &[Value]) -> Vec<Track> {
    list.iter().filter_map(|s| song(l, s)).collect()
}
fn album(l: &JellyfinLogin, a: &Value) -> Album {
    let id = text(&a["Id"]);
    let tag = text(&a["ImageTags"]["Primary"]);
    let mut by = text(&a["AlbumArtist"]);
    if by.is_empty() {
        by = text(&a["Artists"][0]);
    }
    Album {
        item_type: "album".into(),
        name: text(&a["Name"]),
        sub: ["Album".to_owned(), by, text(&a["ProductionYear"])]
            .into_iter()
            .filter(|s| !s.is_empty() && s != "0")
            .collect::<Vec<_>>()
            .join(" • "),
        img: image(l, &id, &tag, 200),
        img_large: image(l, &id, &tag, 600),
        id,
    }
}
fn artist(l: &JellyfinLogin, a: &Value) -> Artist {
    let id = text(&a["Id"]);
    let tag = text(&a["ImageTags"]["Primary"]);
    Artist {
        item_type: "artist".into(),
        name: text(&a["Name"]),
        sub: match a["AlbumCount"].as_u64().unwrap_or(0) {
            0 => String::new(),
            1 => "1 album".into(),
            n => format!("{n} albums"),
        },
        img: image(l, &id, &tag, 200),
        img_large: image(l, &id, &tag, 600),
        id,
    }
}
fn playlist(l: &JellyfinLogin, p: &Value) -> Playlist {
    let id = text(&p["Id"]);
    let count = p["ChildCount"].as_u64().unwrap_or(0);
    let public = p["OpenAccess"].as_bool().unwrap_or(false);
    Playlist {
        name: text(&p["Name"]),
        sub: if count == 1 {
            "Playlist • 1 song".into()
        } else {
            format!("Playlist • {count} songs")
        },
        img: image(l, &id, &text(&p["ImageTags"]["Primary"]), 200),
        own: true,
        item_type: None,
        sharing: Some(if public { "public" } else { "private" }.into()),
        description: Some(text(&p["Overview"])),
        quick_mix: None,
        kind: None,
        num: None,
        owner_id: None,
        link: None,
        id,
    }
}
