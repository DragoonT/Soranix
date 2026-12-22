//! Spotify lists page by page, and changes to the library and its playlists. Requests go to
//! the Web API with a Client ID (Premium), or the way the web player asks (free).
use super::{
    catalog::{decode, decode_sp_album, decode_sp_episode, decode_sp_track, Token},
    *,
};
use reqwest::Method;
use url::Url;

const API: &str = "https://api.spotify.com/v1";
/// Results of one search page.
const SEARCH_PAGE: usize = 25;
type Fresh = Option<Token>;

/// What can be changed.
#[derive(Clone)]
pub(super) enum Change {
    /// Songs, albums, podcasts, artists and playlists, by their `spotify:` addresses.
    Library(Vec<String>, bool),
    Add(String, Vec<String>),
    Remove(String, Vec<String>),
    /// A new playlist and its first songs.
    Create(String, Vec<String>),
    Rename(String, String),
}

/// The `spotify:` address of a row.
fn address(t: &Track) -> String {
    let kind = match t.kind.as_str() {
        "track" if t.uri.path().starts_with("/episode/") => "episode",
        kind => kind,
    };
    format!("spotify:{kind}:{}", t.id)
}
/// One page of an album, a playlist, a podcast, an artist's albums or the liked songs.
async fn page(
    tok: &Token,
    item: &Track,
    next: Option<&str>,
) -> Result<(Vec<Track>, Option<String>, Fresh), &'static str> {
    let id = &item.id;
    let url = match (next, item.kind.as_str()) {
        (Some(next), _) => next.to_owned(),
        (_, "album") => format!("{API}/albums/{id}/tracks?limit=50"),
        (_, "artist") => format!("{API}/artists/{id}/albums?limit=50"),
        (_, "show") => format!("{API}/shows/{id}/episodes?limit=50"),
        (_, "liked") => format!("{API}/me/tracks?limit=50"),
        _ => format!("{API}/playlists/{id}/items?limit=50"),
    };
    let (v, fresh) = catalog::spotify_get(tok, &url, &[]).await?;
    let Some(items) = v["items"].as_array() else {
        return Err("Spotify doesn't share this list");
    };
    let rows = if item.kind == "liked" {
        decode(SP, &v)
    } else {
        let row = |row: &Value| match item.kind.as_str() {
            "album" => decode_sp_track(row, &item.title, &item.cover),
            "artist" => decode_sp_album(row),
            "show" => decode_sp_episode(row, &item.title, &item.cover),
            _ => {
                let song = row.get("item").filter(|v| v.is_object());
                decode_sp_track(song.or_else(|| row.get("track")).unwrap_or(row), "", "")
            }
        };
        items.iter().filter_map(row).collect()
    };
    Ok((rows, v["next"].as_str().map(String::from), fresh))
}
/// Every page of a list, for the side bar and for whole playlists.
pub(super) async fn all(
    tok: &Token,
    url: &str,
    section: Option<&str>,
) -> Result<(Vec<Value>, Fresh), &'static str> {
    let (mut tok, mut fresh) = (tok.clone(), None);
    let (mut out, mut url) = (vec![], url.to_owned());
    for _ in 0..40 {
        let (v, t) = match catalog::spotify_get(&tok, &url, &[]).await {
            Ok(r) => r,
            Err(e) if out.is_empty() => return Err(e),
            Err(_) => break, // what came so far is better than nothing
        };
        if let Some(t) = t {
            tok = t.clone();
            fresh = Some(t);
        }
        let v = section.map_or(&v, |s| &v[s]);
        out.extend(v["items"].as_array().into_iter().flatten().cloned());
        match v["next"].as_str() {
            Some(next) => url = next.into(),
            None => break,
        }
    }
    Ok((out, fresh))
}
/// A page of search results. With a Client ID, Spotify gives ten at a time.
pub(super) async fn search(
    tok: &Token,
    q: &str,
    kind: &str,
    next: Option<&str>,
) -> Result<(Value, Fresh), &'static str> {
    let section = format!("{kind}s");
    let from: usize = next.and_then(|n| n.parse().ok()).unwrap_or(0);
    let step = if tok.is_web() { SEARCH_PAGE } else { 10 };
    let (mut tok, mut fresh) = (tok.clone(), None);
    let (mut out, mut at, mut more) = (vec![], from, true);
    while more && at < from + SEARCH_PAGE {
        let n = step.min(from + SEARCH_PAGE - at);
        let (limit, offset) = (n.to_string(), at.to_string());
        let mut ask = vec![
            ("q", q),
            ("type", kind),
            ("limit", limit.as_str()),
            ("offset", offset.as_str()),
        ];
        if kind == "show" {
            ask.push(("market", "from_token"))
        }
        match catalog::spotify_get(&tok, &format!("{API}/search"), &ask).await {
            Ok((v, t)) => {
                if let Some(t) = t {
                    tok = t.clone();
                    fresh = Some(t);
                }
                let part = &v[&section];
                out.extend(part["items"].as_array().into_iter().flatten().cloned());
                more = part["next"].is_string();
                at += n;
            }
            Err(e) if out.is_empty() => return Err(e),
            Err(_) => break,
        }
    }
    let next = more.then(|| at.to_string());
    Ok((json!({"items": out, "next": next}), fresh))
}
/// What Spotify shows everyone on its public page: a song, an album, an artist's top songs or
/// up to 100 songs of a playlist. Works without signing in.
async fn public(kind: &str, id: &str) -> Result<(Track, Vec<Track>), &'static str> {
    const FAILED: &str = "Spotify didn't share this";
    let resp = catalog::client()?
        .get(format!("https://open.spotify.com/embed/{kind}/{id}"))
        .header("User-Agent", catalog::SP_WEB_UA)
        .header("Accept-Language", "en")
        .send()
        .await
        .map_err(|_| "Unable to contact Spotify")?;
    let bytes = catalog::read_bounded(resp, 4 * 1024 * 1024)
        .await
        .ok_or(FAILED)?;
    read_public(&String::from_utf8_lossy(&bytes)).ok_or(FAILED)
}
fn read_public(html: &str) -> Option<(Track, Vec<Track>)> {
    let start = html.find("id=\"__NEXT_DATA__\"")?;
    let start = start + html[start..].find('>')? + 1;
    let end = start + html[start..].find("</script>")?;
    let v: Value = serde_json::from_str(&html[start..end]).ok()?;
    let e = v.pointer("/props/pageProps/state/data/entity")?;
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").replace('\u{a0}', " ");
    let pictures = e
        .pointer("/visualIdentity/image")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
        .or_else(|| e.pointer("/coverArt/sources"))
        .and_then(Value::as_array);
    let side = |p: &Value| p["maxWidth"].as_u64().or(p["width"].as_u64()).unwrap_or(0);
    let cover = pictures
        .into_iter()
        .flatten()
        .filter(|p| side(p) <= 640)
        .max_by_key(|p| side(p))
        .and_then(|p| p["url"].as_str())
        .filter(|u| u.starts_with("https://"))
        .unwrap_or("")
        .to_owned();
    let row = |uri: &str| {
        let mut parts = uri.rsplit(':');
        let (id, kind) = (parts.next()?, parts.next()?);
        let mut t = catalog::track(SP, id)?;
        t.uri = Url::parse(&format!("https://open.spotify.com/{kind}/{id}")).ok()?;
        t.kind = if kind == "episode" { "track" } else { kind }.into();
        Some(t)
    };
    let mut item = row(e["uri"].as_str()?)?;
    item.title = text(e, "name");
    item.artist = match e["artists"].as_array() {
        Some(a) => a
            .iter()
            .map(|a| text(a, "name"))
            .collect::<Vec<_>>()
            .join(", "),
        None => text(e, "subtitle"),
    };
    item.dur = e["duration"].as_u64().unwrap_or(0);
    item.cover = cover;
    let rows = e["trackList"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let mut song = row(t["uri"].as_str()?).filter(|t| t.kind == "track")?;
            song.title = text(t, "title");
            song.artist = text(t, "subtitle");
            song.dur = t["duration"].as_u64().unwrap_or(0);
            if item.kind == "album" {
                song.album = item.title.clone();
                song.cover = item.cover.clone();
            }
            Some(song)
        })
        .collect();
    Some((item, rows))
}
/// What a link to Spotify opens: the thing itself, its songs and where they go on.
pub(super) async fn open(
    tok: Option<Token>,
    kind: &str,
    id: &str,
) -> Result<(Track, Vec<Track>, Option<String>), &'static str> {
    let signed = tok.as_ref();
    if kind == "track" {
        if let Some(tok) = signed.filter(|t| !t.is_web()) {
            if let Ok((v, _)) = catalog::spotify_get(tok, &format!("{API}/tracks/{id}"), &[]).await
            {
                if let Some(t) = decode_sp_track(&v, "", "") {
                    return Ok((t.clone(), vec![t], None));
                }
            }
        }
    }
    let shown = public(kind, id).await;
    if matches!(kind, "track" | "episode") {
        let (t, _) = shown?;
        return Ok((t.clone(), vec![t], None));
    }
    let mut item = Track {
        service: SP,
        id: id.into(),
        kind: kind.into(),
        title: "Spotify".into(),
        ..Track::empty()
    };
    let mut rows = vec![];
    if let Ok((t, r)) = &shown {
        if t.kind == "track" {
            // (a podcast's page shows its newest episode)
            item.title = t.artist.clone();
            item.cover = t.cover.clone();
            rows = vec![t.clone()];
        } else {
            item = t.clone();
            rows = r.clone();
        }
    }
    // Signed in, the whole list can be had. (An artist's link plays their top songs.)
    if let Some(tok) = signed.filter(|_| kind != "artist") {
        if let Ok((all, next, _)) = page(tok, &item, None).await {
            if !all.is_empty() {
                return Ok((item, all, next));
            }
        }
    }
    shown.map(|_| (item, rows, None))
}
/// All songs of an album, a playlist, a podcast or an artist, to add them unopened.
pub(super) async fn songs(tok: Option<Token>, item: &Track) -> Result<Vec<Track>, &'static str> {
    let Some(mut tok) = tok.filter(|_| item.kind != "artist") else {
        return open(None, &item.kind, &item.id)
            .await
            .map(|(_, rows, _)| rows);
    };
    let (mut out, mut next) = (vec![], None::<String>);
    loop {
        match page(&tok, item, next.as_deref()).await {
            Ok((rows, n, t)) => {
                out.extend(rows);
                tok = t.unwrap_or(tok);
                next = n;
            }
            Err(_) if out.is_empty() => {
                return open(None, &item.kind, &item.id)
                    .await
                    .map(|(_, rows, _)| rows)
            }
            Err(e) => return Err(e),
        }
        if next.is_none() || out.len() >= 5000 {
            return Ok(out);
        }
    }
}
/// Where a song's album and artist are.
async fn places(
    tok: Option<Token>,
    t: &Track,
) -> Result<(Option<Track>, Option<Track>), &'static str> {
    if let Some(tok) = &tok {
        if let Ok((v, _)) = catalog::spotify_get(tok, &format!("{API}/tracks/{}", t.id), &[]).await
        {
            let artist = v.pointer("/artists/0").and_then(catalog::decode_sp_artist);
            return Ok((decode_sp_album(&v["album"]), artist));
        }
    }
    let html = catalog::client()?
        .get(format!("https://open.spotify.com/embed/track/{}", t.id))
        .header("User-Agent", catalog::SP_WEB_UA)
        .send()
        .await
        .map_err(|_| "Unable to contact Spotify")?;
    let bytes = catalog::read_bounded(html, 4 * 1024 * 1024)
        .await
        .unwrap_or_default();
    let html = String::from_utf8_lossy(&bytes);
    let artist = html.find("spotify:artist:").and_then(|i| {
        let id = html.get(i + 15..i + 37)?;
        catalog::decode_sp_artist(&json!({
            "id": id, "name": t.artist.split(", ").next().unwrap_or(&t.artist)
        }))
    });
    Ok((None, artist))
}

/// Say what Spotify answered to a change.
fn accepted(code: u16) -> Result<(), &'static str> {
    match code {
        200..=299 => Ok(()),
        401 => Err("Your sign-in has expired. Please sign in again."),
        403 => {
            Err("Spotify refused. Sign in again so Soranix gets permission to change your library.")
        }
        429 => Err("Spotify asks to wait a little. Please try again later."),
        _ => Err("Spotify could not save the change"),
    }
}
/// A change the way the web player makes it.
async fn mutate(tok: &Token, op: &str, vars: Value) -> Result<Fresh, &'static str> {
    let (v, fresh) = catalog::pathfinder_query(tok, op, vars).await?;
    let refused = v.as_object().is_some_and(|o| {
        o.values().any(|x| {
            x["__typename"]
                .as_str()
                .is_some_and(|n| n.to_ascii_lowercase().contains("error"))
        })
    });
    if refused {
        return Err("Spotify refused the change");
    }
    Ok(fresh)
}
/// Put a playlist in the account's list, or take it off.
async fn listed(tok: &Token, user: &str, uri: &str, on: bool) -> Result<(), &'static str> {
    let mut base = Url::parse("https://spclient.wg.spotify.com/playlist/v2/user/")
        .map_err(|_| "Not signed in")?;
    base.path_segments_mut()
        .map_err(|_| "Not signed in")?
        .pop_if_empty()
        .extend([user, "rootlist"]);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
        .to_string();
    let op = if on {
        json!({"kind": 2, "add": {"addFirst": true, "items": [{"uri": uri, "attributes": {
            "timestamp": now, "formatAttributes": [], "availableSignals": []}}]}})
    } else {
        let ask = format!("{base}?decorate=revision&bustCache={now}");
        let (code, v, _) = catalog::spotify_api_send(tok, Method::GET, &ask, &[], None).await?;
        accepted(code)?;
        let v = v.unwrap_or_default();
        let at = v
            .pointer("/contents/items")
            .and_then(Value::as_array)
            .and_then(|a| a.iter().position(|x| x["uri"] == uri));
        let Some(at) = at else { return Ok(()) };
        json!({"kind": 3, "rem": {"fromIndex": at, "length": 1, "items": [{"uri": uri}],
            "itemsAsKey": true}})
    };
    let body = json!({
        "deltas": [{"ops": [op], "info": {"source": {"client": 5}}}],
        "wantResultingRevisions": false, "wantSyncResult": false, "nonces": []
    });
    let url = format!("{base}/changes");
    let (code, ..) = catalog::spotify_api_send(tok, Method::POST, &url, &[], Some(body)).await?;
    accepted(code)
}
/// Make a change. Gives the id of a new playlist.
async fn change(tok: Token, user: &str, what: Change) -> Result<(String, Fresh), &'static str> {
    let web = tok.is_web();
    let mut tok = tok;
    let mut fresh = None;
    let mut keep = |t: Fresh, tok: &mut Token| {
        if let Some(t) = t {
            *tok = t.clone();
            fresh = Some(t);
        }
    };
    let mut made = String::new();
    let send = |tok: Token,
                method: Method,
                path: String,
                query: Vec<(&'static str, String)>,
                body: Option<Value>| async move {
        let q: Vec<(&str, &str)> = query.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let (code, v, t) =
            catalog::spotify_api_send(&tok, method, &format!("{API}{path}"), &q, body).await?;
        accepted(code)?;
        Ok::<_, &'static str>((v.unwrap_or_default(), t))
    };
    match what {
        Change::Library(uris, on) => {
            let (lists, rest): (Vec<String>, Vec<String>) = uris
                .into_iter()
                .partition(|u| web && u.starts_with("spotify:playlist:"));
            for uri in lists {
                listed(&tok, user, &uri, on).await?;
            }
            for part in rest.chunks(40) {
                let t = if web {
                    let (op, mut vars) = if on {
                        ("addToLibrary", json!({"interactionId": null}))
                    } else {
                        ("removeFromLibrary", json!({}))
                    };
                    vars["libraryItemUris"] = json!(part);
                    mutate(&tok, op, vars).await?
                } else {
                    let method = if on { Method::PUT } else { Method::DELETE };
                    let q = vec![("uris", part.join(","))];
                    send(tok.clone(), method, "/me/library".into(), q, None)
                        .await?
                        .1
                };
                keep(t, &mut tok);
            }
        }
        Change::Create(name, uris) => {
            if web {
                let body = json!({"ops": [{"kind": 6, "updateListAttributes": {"newAttributes": {
                    "values": {"name": name, "formatAttributes": [], "pictureSize": []},
                    "noValue": []}}}]});
                let url = "https://spclient.wg.spotify.com/playlist/v2/playlist";
                let (code, v, t) =
                    catalog::spotify_api_send(&tok, Method::POST, url, &[], Some(body)).await?;
                accepted(code)?;
                keep(t, &mut tok);
                let uri = v.unwrap_or_default()["uri"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned();
                listed(&tok, user, &uri, true).await?;
                made = uri.rsplit(':').next().unwrap_or("").into();
            } else {
                let body = json!({"name": name, "public": false,
                    "description": "Made with Soranix"});
                let (v, t) = send(
                    tok.clone(),
                    Method::POST,
                    "/me/playlists".into(),
                    vec![],
                    Some(body),
                )
                .await?;
                keep(t, &mut tok);
                made = v["id"].as_str().unwrap_or("").into();
            }
            if !catalog::valid_id(SP, &made) {
                return Err("Spotify did not make the playlist");
            }
            let t = Box::pin(change(tok.clone(), user, Change::Add(made.clone(), uris)))
                .await?
                .1;
            keep(t, &mut tok);
        }
        Change::Add(id, uris) => {
            for part in uris.chunks(100) {
                let t = if web {
                    let vars = json!({
                        "playlistUri": format!("spotify:playlist:{id}"),
                        "playlistItemUris": part, "interactionId": null,
                        "newPosition": {"moveType": "BOTTOM_OF_PLAYLIST", "fromUid": null}
                    });
                    mutate(&tok, "addToPlaylist", vars).await?
                } else {
                    let path = format!("/playlists/{id}/items");
                    let body = Some(json!({"uris": part}));
                    send(tok.clone(), Method::POST, path, vec![], body).await?.1
                };
                keep(t, &mut tok);
            }
        }
        Change::Remove(id, uris) if web => {
            // The web player removes songs by their place in the playlist.
            let list = format!("spotify:playlist:{id}");
            let (mut left, mut uids, mut from) = (uris, vec![], 0);
            while !left.is_empty() {
                let vars = json!({"uri": list, "offset": from, "limit": 100,
                    "enableWatchFeedEntrypoint": false});
                let (v, t) = catalog::pathfinder_query(&tok, "fetchPlaylist", vars).await?;
                keep(t, &mut tok);
                let items = v
                    .pointer("/playlistV2/content/items")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for x in &items {
                    let uri = x.pointer("/itemV2/data/uri").and_then(Value::as_str);
                    if let (Some(uid), Some(uri)) = (x["uid"].as_str(), uri) {
                        if let Some(i) = left.iter().position(|u| u == uri) {
                            left.swap_remove(i);
                            uids.push(uid.to_owned());
                        }
                    }
                }
                from += 100;
                if items.len() < 100 {
                    break;
                }
            }
            if uids.is_empty() {
                return Err("These songs are no longer in the playlist");
            }
            let vars = json!({"playlistUri": list, "uids": uids});
            let t = mutate(&tok, "removeFromPlaylist", vars).await?;
            keep(t, &mut tok);
        }
        Change::Remove(id, uris) => {
            for part in uris.chunks(100) {
                let items: Vec<Value> = part.iter().map(|u| json!({"uri": u})).collect();
                let path = format!("/playlists/{id}/items");
                let body = Some(json!({"items": items}));
                let t = send(tok.clone(), Method::DELETE, path, vec![], body)
                    .await?
                    .1;
                keep(t, &mut tok);
            }
        }
        Change::Rename(id, name) => {
            let body = Some(json!({"name": name}));
            let path = format!("/playlists/{id}");
            let t = send(tok.clone(), Method::PUT, path, vec![], body).await?.1;
            keep(t, &mut tok);
        }
    }
    Ok((made, fresh))
}

impl App {
    /// Open an album, a playlist, a podcast or an artist in the library, or its next page.
    pub(super) fn spotify_open(self: &Rc<Self>, item: Track, next: Option<String>) {
        let tok = self.sp_creds();
        if tok.is_none() && item.kind == "liked" {
            self.status("Connect to Spotify first");
            return;
        }
        let (app, login) = (self.clone(), self.catalog.login.get());
        let serial = self.lib.request_id();
        let (append, before) = (next.is_some(), next.clone());
        if append {
            self.lib.next.take();
        } else {
            self.lib.show(vec![], &item.title);
        }
        self.lib.count.set_text("Spotify");
        self.status("Loading…");
        let ask = item.clone();
        self.services.task(
            async move {
                let first = match &tok {
                    Some(tok) => page(tok, &ask, next.as_deref()).await,
                    None => Err("Connect to Spotify first"),
                };
                match first {
                    Ok((rows, next, fresh)) if append || !rows.is_empty() => {
                        Ok((rows, next, fresh, false))
                    }
                    // Someone else's list: Spotify shows part of it to everyone.
                    other if !append => match public(&ask.kind, &ask.id).await {
                        Ok((_, rows)) if !rows.is_empty() => Ok((rows, None, None, true)),
                        _ => other.map(|(rows, next, fresh)| (rows, next, fresh, false)),
                    },
                    Err(e) => Err(e),
                    Ok((rows, next, fresh)) => Ok((rows, next, fresh, false)),
                }
            },
            move |res| {
                if !app.lib.is_current(serial)
                    || app.svc() != SP
                    || app.catalog.login.get() != login
                {
                    return;
                }
                match res {
                    Ok((new, next, fresh, part)) => {
                        app.fresh_token(fresh);
                        let mut rows = if append { app.lib.rows.take() } else { vec![] };
                        rows.extend(new);
                        let n = rows.len();
                        if item.kind == "artist" && !part {
                            app.show_cards(rows, &item.title, "Spotify");
                        } else {
                            app.lib.show(rows, &item.title);
                        }
                        app.lib.count.set_text("Spotify");
                        app.lib.came_from(&item, next);
                        if part && n >= 100 {
                            app.status("Spotify shows only the first 100 songs of this playlist")
                        } else {
                            app.status(&format!("{n} items"))
                        }
                    }
                    Err(e) => {
                        app.lib.next.replace(before);
                        app.status(e)
                    }
                }
            },
        );
    }
    /// A renewed sign-in takes the place of the old one.
    pub(super) fn fresh_token(&self, tok: Option<Token>) {
        if tok.is_some() && self.spotify_connected() {
            self.catalog.spotify.replace(tok);
        }
    }
    /// The songs of the opened list that were not loaded yet follow in the playlist.
    pub(super) fn play_rest(self: &Rc<Self>) {
        let from = self.lib.opened();
        let next = self.lib.next.borrow().clone();
        if let (Some(item), Some(next)) = (from, next) {
            self.load_rest(item, next, self.p.borrow().queue.stamp())
        }
    }
    fn load_rest(self: &Rc<Self>, item: Track, next: String, stamp: u64) {
        let (a, tok, ask) = (self.clone(), self.sp_creds(), item.clone());
        self.services.task(
            async move {
                if ask.service == YT {
                    let p = ytm::open(&ask.id, Some(&next)).await?;
                    return Ok((p.rows, p.next, None));
                }
                // (one page after the other, so Spotify doesn't ask to slow down)
                tokio::time::sleep(Duration::from_millis(250)).await;
                page(&tok.ok_or("Connect to Spotify first")?, &ask, Some(&next)).await
            },
            move |res: Result<_, &'static str>| {
                // (another list plays by now)
                if a.p.borrow().queue.stamp() != stamp {
                    return;
                }
                match res {
                    Ok((mut rows, next, fresh)) => {
                        a.fresh_token(fresh);
                        rows.retain(|t| t.kind == "track");
                        for t in &mut rows {
                            if t.album.is_empty() && item.kind == "album" {
                                t.album = item.title.clone()
                            }
                            if t.cover.is_empty() {
                                t.cover = item.cover.clone()
                            }
                        }
                        a.p.borrow_mut().queue.append(rows);
                        a.refresh_queue();
                        let full = a.p.borrow().queue.tracks.len() >= 10_000;
                        if let Some(next) = next.filter(|_| !full) {
                            a.load_rest(item, next, stamp)
                        }
                    }
                    Err(e) => a.status(&format!("Not the whole list plays: {e}")),
                }
            },
        );
    }
    /// Make a change to the Spotify library and show it.
    pub(super) fn spotify_change(self: &Rc<Self>, what: Change, done: String) {
        let Some(tok) = self.sp_creds() else {
            self.status("Connect to Spotify first");
            return;
        };
        let user = self.lib.sp_user.borrow().clone().unwrap_or_default();
        let (a, ask) = (self.clone(), what.clone());
        self.status("Saving…");
        self.services.task(
            async move { change(tok, &user, ask).await },
            move |res| match res {
                Ok((_, fresh)) => {
                    a.fresh_token(fresh);
                    a.status(&done);
                    let open = a.lib.opened().filter(|t| t.service == SP);
                    let shown =
                        |id: &str| a.svc() == SP && open.as_ref().is_some_and(|t| t.id == id);
                    match &what {
                        Change::Library(uris, on) => {
                            let liked = open.as_ref().is_some_and(|t| t.kind == "liked");
                            if liked && a.svc() == SP {
                                if *on {
                                    a.spotify_liked(None)
                                } else {
                                    a.drop_rows(uris)
                                }
                            }
                            if uris.iter().any(|u| !u.starts_with("spotify:track:")) {
                                a.lib.sp_albums.take();
                                a.lib.sp_artists.take();
                                a.lib.sp_shows.take();
                                a.spotify_bootstrap();
                                if let Some(chip) = *a.lib.sp_filter.borrow() {
                                    a.spotify_load_chip(chip)
                                }
                            }
                        }
                        Change::Remove(id, uris) if shown(id) => a.drop_rows(uris),
                        Change::Add(id, _) if shown(id) => {
                            if let Some(item) = open {
                                a.spotify_open(item, None)
                            }
                        }
                        Change::Create(..) | Change::Rename(..) => a.spotify_bootstrap(),
                        _ => {}
                    }
                }
                Err(e) => a.status(e),
            },
        );
    }
    fn drop_rows(&self, uris: &[String]) {
        let (next, from) = (self.lib.next.borrow().clone(), self.lib.opened());
        let mut rows = self.lib.rows.borrow().clone();
        rows.retain(|t| !uris.contains(&address(t)));
        let title = self.lib.heading.text().to_string();
        self.lib.show(rows, &title);
        self.lib.count.set_text("Spotify");
        if let Some(item) = from {
            self.lib.came_from(&item, next)
        }
    }
    fn new_spotify_playlist(self: &Rc<Self>, uris: Vec<String>) {
        let title = match uris.len() {
            0 => "New Spotify playlist".to_owned(),
            1 => "New Spotify playlist with this song".to_owned(),
            n => format!("New Spotify playlist with {n} songs"),
        };
        if let Some(v) = self.prompt(&title, &["Playlist name"], false) {
            let name = v[0].as_str().unwrap_or("").trim().to_owned();
            if !name.is_empty() {
                self.spotify_change(
                    Change::Create(name.clone(), uris),
                    format!("Created {name}"),
                )
            }
        }
    }
    /// The entries for the selected Spotify rows.
    /// What Spotify offers for songs and lists; `here`: they stand in the opened list.
    pub(super) fn spotify_items(
        self: &Rc<Self>,
        items: &mut Actions,
        picked: &[Track],
        here: bool,
    ) {
        let picked: Vec<Track> = picked.iter().filter(|t| t.service == SP).cloned().collect();
        if picked.is_empty() || !self.spotify_connected() {
            return;
        }
        let uris: Vec<String> = picked.iter().map(address).collect();
        let songs = picked.iter().all(|t| t.kind == "track");
        for on in [true, false] {
            let label = match (songs, on) {
                (true, true) => "Save to Liked Songs",
                (true, false) => "Remove from Liked Songs",
                (false, true) => "Save to your library",
                (false, false) => "Remove from your library",
            };
            let done = if on { "Saved" } else { "Removed" };
            let (a, uris) = (self.clone(), uris.clone());
            items.push((
                label.into(),
                Box::new(move || a.spotify_change(Change::Library(uris.clone(), on), done.into())),
            ));
        }
        if !songs {
            return;
        }
        let (a, u) = (self.clone(), uris.clone());
        items.push((
            "Add to Spotify playlist…".into(),
            Box::new(move || {
                let mut list: Actions = vec![];
                let (b, u2) = (a.clone(), u.clone());
                list.push((
                    "New playlist…".into(),
                    Box::new(move || b.new_spotify_playlist(u2.clone())),
                ));
                let own = a.lib.sp_own.borrow();
                for p in a.lib.sp_playlists.borrow().iter() {
                    if !own.contains(&p.id) {
                        continue;
                    }
                    let (b, u, p2) = (a.clone(), u.clone(), p.clone());
                    list.push((
                        p.title.clone(),
                        Box::new(move || {
                            b.spotify_change(
                                Change::Add(p2.id.clone(), u.clone()),
                                format!("Added to {}", p2.title),
                            )
                        }),
                    ));
                }
                drop(own);
                menu(list)
            }),
        ));
        let open = self.lib.opened().filter(|t| here && t.kind == "playlist");
        if let Some(p) = open.filter(|p| self.lib.sp_own.borrow().contains(&p.id)) {
            let a = self.clone();
            items.push((
                "Remove from this playlist".into(),
                Box::new(move || {
                    a.spotify_change(
                        Change::Remove(p.id.clone(), uris.clone()),
                        format!("Removed from {}", p.title),
                    )
                }),
            ));
        }
    }
    /// Right-click on a playlist in the side bar.
    pub(super) fn spotify_playlist_menu(self: &Rc<Self>, p: &Track) {
        let mut items: Actions = vec![];
        let (a, t) = (self.clone(), p.clone());
        items.push(("Open".into(), Box::new(move || a.spotify_browse(&t))));
        let (a, t) = (self.clone(), p.clone());
        items.push((
            "Play".into(),
            Box::new(move || {
                let list = t.clone();
                a.with_songs(&t, move |a, rows| {
                    a.note_played(&list, 0, &rows);
                    a.play_apart(rows, None)
                })
            }),
        ));
        let (a, t) = (self.clone(), p.clone());
        items.push((
            "Add to queue".into(),
            Box::new(move || a.with_all(vec![t.clone()], |a, rows| a.queue_tracks(rows))),
        ));
        let (a, t) = (self.clone(), p.clone());
        items.push((
            "Add to Soranix playlist".into(),
            Box::new(move || a.enqueue(vec![t.clone()])),
        ));
        self.favorite_item(&mut items, kept::Kept::of(p));
        let own = self.lib.sp_own.borrow().contains(&p.id);
        if own {
            let (a, t) = (self.clone(), p.clone());
            items.push((
                "Rename playlist…".into(),
                Box::new(move || {
                    let title = format!("Rename {}", t.title);
                    if let Some(v) = a.prompt(&title, &["New name"], false) {
                        let name = v[0].as_str().unwrap_or("").trim().to_owned();
                        if !name.is_empty() {
                            let done = format!("Renamed to {name}");
                            a.spotify_change(Change::Rename(t.id.clone(), name), done)
                        }
                    }
                }),
            ));
        }
        let (a, t) = (self.clone(), p.clone());
        let label = if own {
            "Delete playlist…"
        } else {
            "Remove from your library…"
        };
        items.push((
            label.into(),
            Box::new(move || {
                let ask = format!("Take \"{}\" off your Spotify library?", t.title);
                if a.confirm(&ask) {
                    a.spotify_change(
                        Change::Library(vec![address(&t)], false),
                        format!("Removed {}", t.title),
                    )
                }
            }),
        ));
        let a = self.clone();
        items.push((
            "New playlist…".into(),
            Box::new(move || a.new_spotify_playlist(vec![])),
        ));
        menu(items)
    }
    /// Open the album or the artist of a song in the library.
    pub(super) fn go_to(self: &Rc<Self>, t: &Track, album: bool) {
        let what = if album { "album" } else { "artist" };
        let none = format!("No {what} found for this song");
        if t.service == 0 {
            return self.go_to_local(t, album);
        }
        let (a, s, tok, song) = (
            self.clone(),
            self.services.clone(),
            self.sp_creds(),
            t.clone(),
        );
        self.status("Loading…");
        self.services.task(
            async move {
                match song.service {
                    SP => places(tok, &song)
                        .await
                        .map(|(al, ar)| if album { al } else { ar })
                        .map_err(String::from),
                    YT => ytm::places(&song.id)
                        .await
                        .map(|(al, ar)| if album { al } else { ar })
                        .map_err(String::from),
                    svc => {
                        // The service's own search finds it by name.
                        let name = if album { &song.album } else { &song.artist };
                        let args = vec![json!(name), json!(format!("{what}s")), Value::Null];
                        let v = s
                            .dispatch(svc, "findPage", args)
                            .await
                            .map_err(|e| services::explain(&e))?;
                        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
                        let found: Vec<Track> = services::items(svc, &v)
                            .into_iter()
                            .filter(|x| x.kind == what && same(&x.title, name))
                            .collect();
                        let by = found.iter().find(|x| {
                            x.artist
                                .to_lowercase()
                                .contains(&song.artist.to_lowercase())
                        });
                        Ok(by.or(found.first()).cloned())
                    }
                }
            },
            move |res: Result<Option<Track>, String>| match res {
                Ok(Some(item)) => {
                    a.to_service(item.service);
                    a.open_item(&item)
                }
                Ok(None) => a.status(&none),
                Err(e) => a.status(&e),
            },
        );
    }
    /// Show the library with this service.
    pub(super) fn to_service(self: &Rc<Self>, svc: usize) {
        if self.svc() == svc {
            self.remember_view()
        } else {
            self.service(svc)
        }
        self.windows[3].present()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_pages() {
        let page = |e: Value| {
            let v = json!({"props": {"pageProps": {"state": {"data": {"entity": e}}}}});
            format!("<html><script id=\"__NEXT_DATA__\" type=\"application/json\">{v}</script>")
        };
        let song = "4uLU6hMCjMI75M1A2tKUQC";
        let cover = json!({"image": [
            {"url": "https://i.scdn.co/small", "maxWidth": 64},
            {"url": "https://i.scdn.co/big", "maxWidth": 640},
            {"url": "https://i.scdn.co/huge", "maxWidth": 2000}]});
        let (t, rows) = read_public(&page(json!({
            "uri": format!("spotify:track:{song}"), "name": "Song", "duration": 1000,
            "artists": [{"name": "A"}, {"name": "B"}], "visualIdentity": cover
        })))
        .unwrap();
        assert_eq!((t.label().as_str(), t.dur), ("A, B – Song", 1000));
        assert_eq!(t.cover, "https://i.scdn.co/big");
        assert!(rows.is_empty() && address(&t) == format!("spotify:track:{song}"));
        let (t, rows) = read_public(&page(json!({
            "uri": format!("spotify:album:{song}"), "name": "Album", "subtitle": "A",
            "visualIdentity": cover,
            "trackList": [
                {"uri": format!("spotify:track:{song}"), "title": "One", "subtitle": "A,\u{a0}B"},
                {"uri": "spotify:local:x", "title": "No"}]
        })))
        .unwrap();
        assert_eq!((t.kind.as_str(), rows.len()), ("album", 1));
        assert_eq!(
            (rows[0].artist.as_str(), rows[0].album.as_str()),
            ("A, B", "Album")
        );
        let (t, _) = read_public(&page(json!({
            "uri": format!("spotify:episode:{song}"), "name": "E", "subtitle": "Show"
        })))
        .unwrap();
        assert_eq!(
            (t.kind.as_str(), address(&t).starts_with("spotify:episode:")),
            ("track", true)
        );
        assert!(read_public("<html></html>").is_none());
    }
}
