//! Spotify lists page by page, and changes to the library and its playlists. Requests go to
//! the Web API with a Client ID (Premium), or the way the web player asks (free).
use super::{
    catalog::{decode, decode_sp_album, decode_sp_episode, decode_sp_track, Token},
    *,
};
use reqwest::Method;
use std::{collections::HashMap, sync::Mutex, time::Instant};
use url::Url;

const API: &str = "https://api.spotify.com/v1";
/// Results of one search page.
const SEARCH_PAGE: usize = 25;
type Fresh = Option<Token>;
const COLLAB_REFUSED: &str = "Spotify refused to change this playlist's collaboration setting.";

pub(super) fn owns_playlist(playlist: &Value, user: Option<&str>) -> bool {
    user.filter(|id| !id.is_empty())
        .is_some_and(|id| playlist["owner"]["id"].as_str() == Some(id))
}

pub(super) async fn set_collaboration_with(
    tok: &Token,
    id: &str,
    on: bool,
    kept: &limit::Answers,
    gate: &spotify_auth::RefreshGate,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<Fresh, &'static str> {
    if !catalog::valid_id(SP, id) {
        return Err(COLLAB_REFUSED);
    }
    let url = format!("{}/playlists/{id}", endpoints.api_base.trim_end_matches('/'));
    let body = if on {
        json!({"collaborative": true, "public": false})
    } else {
        json!({"collaborative": false})
    };
    let (code, _, fresh) = catalog::spotify_api_send_with(
        tok, Method::PUT, &url, &[], Some(body), kept, gate, endpoints, persist,
    ).await?;
    if matches!(code, 400 | 403 | 404) {
        return Err(COLLAB_REFUSED);
    }
    accepted(code)?;
    Ok(fresh)
}

/// The songs that are, or aren't, in the user's Liked songs, and since when that is known.
static LIKED: Mutex<Option<HashMap<String, (bool, Instant)>>> = Mutex::new(None);
/// It can be changed in Spotify's own app too.
const LIKED_FOR: Duration = Duration::from_secs(600);
/// Spotify tells it for so many at once.
const LIKED_AT_ONCE: usize = 40;
const LIKE: &str = "Add to Liked songs";
const UNLIKE: &str = "Remove from Liked songs";

/// Somebody else may be connected now.
pub(super) fn forget_liked() {
    LIKED.lock().unwrap().take();
}
/// What was known before `asked` is replaced; what the user did since then stays.
fn learn_liked(uris: &[String], liked: impl Fn(usize) -> bool, asked: Instant) {
    let mut all = LIKED.lock().unwrap();
    let all = all.get_or_insert_with(HashMap::new);
    let now = Instant::now();
    for (i, uri) in uris.iter().enumerate() {
        if all.get(uri).is_none_or(|(_, since)| *since <= asked) {
            all.insert(uri.clone(), (liked(i), now));
        }
    }
}
/// Whether all of these are liked; `None` when that isn't known of every one.
fn all_liked(uris: &[String]) -> Option<bool> {
    let all = LIKED.lock().unwrap();
    let all = all.as_ref()?;
    let each = uris.iter().map(|u| all.get(u).map(|(liked, _)| *liked));
    each.collect::<Option<Vec<_>>>().map(|v| v.into_iter().all(|liked| liked))
}
/// Spotify's answer for so many songs, from the Web API or the web player.
fn liked_in(v: &Value, count: usize) -> Option<Vec<bool>> {
    let list = v.as_array().or_else(|| v["lookup"].as_array())?;
    let each = list.iter().map(|x| x.as_bool().or_else(|| x.pointer("/data/saved")?.as_bool()));
    each.collect::<Option<Vec<_>>>().filter(|v| v.len() == count)
}
async fn ask_liked(tok: Token, uris: &[String]) -> Result<(Vec<bool>, Fresh), &'static str> {
    const FAILED: &str = "Spotify did not say whether it is liked";
    let (v, fresh) = if tok.is_web() {
        catalog::pathfinder_query(&tok, "areEntitiesInLibrary", json!({"uris": uris})).await?
    } else {
        let (url, uris) = (format!("{API}/me/library/contains"), uris.join(","));
        let (code, v, fresh) =
            catalog::spotify_api_send(&tok, Method::GET, &url, &[("uris", &uris)], None).await?;
        if code != 200 {
            diary(&format!("Spotify answered {code} to: is it liked"));
            return Err(FAILED);
        }
        (v.unwrap_or_default(), fresh)
    };
    Ok((liked_in(&v, uris.len()).ok_or(FAILED)?, fresh))
}
#[test]
fn a_song_is_liked_when_spotify_or_the_user_said_so() {
    assert_eq!(liked_in(&json!([true, false]), 2), Some(vec![true, false]));
    let web = json!({"lookup": [{"data": {"saved": true}}, {"data": {"saved": false}}]});
    assert_eq!(liked_in(&web, 2), Some(vec![true, false]));
    // An answer for other songs than the ones asked about says nothing.
    assert_eq!(liked_in(&json!([true]), 2), None);
    assert_eq!(liked_in(&json!({"error": {}}), 1), None);

    let (one, two) = (["spotify:track:one".to_string()], ["spotify:track:two".to_string()]);
    let both = [one[0].clone(), two[0].clone()];
    let before = Instant::now();
    assert_eq!(all_liked(&one), None);
    learn_liked(&one, |_| true, before);
    assert_eq!((all_liked(&one), all_liked(&both)), (Some(true), None));
    learn_liked(&two, |_| false, before);
    assert_eq!(all_liked(&both), Some(false), "some still can be added");
    // The user took it off while Spotify's older answer was on its way.
    std::thread::sleep(Duration::from_millis(20));
    let asked = Instant::now();
    std::thread::sleep(Duration::from_millis(20));
    learn_liked(&one, |_| false, Instant::now());
    learn_liked(&one, |_| true, asked);
    assert_eq!(all_liked(&one), Some(false));
}

/// What can be changed.
#[derive(Clone)]
pub(super) enum Change {
    /// Songs, albums, podcasts, artists and playlists, by their `spotify:` addresses.
    Library(Vec<String>, bool),
    Add(String, Vec<String>),
    Remove(String, Vec<String>),
    /// A new playlist and its first songs.
    Create(make_list::NewList, Vec<String>),
    Rename(String, String),
}

/// The `spotify:` address of a row.
pub(super) fn address(t: &Track) -> String {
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
    page_with(
        tok,
        item,
        next,
        limit::answers(),
        spotify_auth::RefreshGate::global(),
        spotify_auth::InFlightGets::global(),
        &spotify_auth::SpotifyEndpoints::production(),
        &catalog::keep_token,
    )
    .await
}

/// What is asked for the first page of a list.
fn first_page(api: &str, tok: &Token, item: &Track) -> String {
    let id = &item.id;
    match item.kind.as_str() {
        "album" => format!("{api}/albums/{id}/tracks?limit=50"),
        "artist" => {
            // (Spotify gives an app of one's own ten at a time)
            let own = !tok.is_web() && tok.app_id() != spotify_auth::LIBRESPOT_CLIENT_ID;
            let lim = if own { 10 } else { 50 };
            format!("{api}/artists/{id}/albums?limit={lim}")
        }
        "show" => format!("{api}/shows/{id}/episodes?limit=50"),
        "liked" => format!("{api}/me/tracks?limit=50"),
        _ => format!("{api}/playlists/{id}/items?limit=50"),
    }
}
/// Keeps only pagination links that stay on the active Spotify API origin.
pub(super) fn trusted_next_url(raw: &str, api_base: &str) -> Option<String> {
    let base = Url::parse(api_base).ok()?;
    let next = Url::parse(raw).ok()?;
    if !next.username().is_empty() || next.password().is_some() {
        return None;
    }
    if next.scheme() != base.scheme()
        || next.host_str().map(str::to_ascii_lowercase)
            != base.host_str().map(str::to_ascii_lowercase)
        || next.port_or_known_default() != base.port_or_known_default()
    {
        return None;
    }
    let prefix = base.path().trim_end_matches('/');
    let path = next.path();
    if !prefix.is_empty()
        && path != prefix
        && !path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
    {
        return None;
    }
    Some(next.into())
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn page_with(
    tok: &Token,
    item: &Track,
    next: Option<&str>,
    kept: &limit::Answers,
    gate: &spotify_auth::RefreshGate,
    in_flight: &spotify_auth::InFlightGets,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<(Vec<Track>, Option<String>, Fresh), &'static str> {
    let api = endpoints.api_base.trim_end_matches('/');
    let id = &item.id;
    let url = match next {
        Some(u) => trusted_next_url(u, api).ok_or("Spotify doesn't share this list")?,
        None => first_page(api, tok, item),
    };
    // Asked for the albums of many artists lately: a search finds them, too.
    if next.is_none()
        && item.kind == "artist"
        && !item.title.trim().is_empty()
        && kept.needs_another_way(tok.app_id(), &url)
    {
        let q = format!("artist:\"{}\"", item.title.replace('"', " "));
        let (v, fresh) = search_with(
            tok, &q, "album", None, 10, kept, gate, in_flight, endpoints, persist,
        )
        .await?;
        let theirs = |a: &&Value| {
            let mut by = a["artists"].as_array().into_iter().flatten();
            by.any(|x| x["id"] == id.as_str())
        };
        let found = v["items"].as_array().into_iter().flatten();
        let rows = found.filter(theirs).filter_map(decode_sp_album).collect();
        return Ok((rows, None, fresh));
    }
    let (v, fresh) =
        catalog::spotify_get_with(tok, &url, &[], kept, gate, in_flight, endpoints, persist)
            .await?;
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
        // Where each song is, so it can be moved: a free account's entries have names.
        let list = !matches!(item.kind.as_str(), "album" | "artist" | "show");
        let from = v["offset"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0);
        let spot = |i: usize, row: &Value| match row["uid"].as_str() {
            Some(uid) => reorder::Spot::Name(uid.into()),
            None => reorder::Spot::At(from.saturating_add(i)),
        };
        let all = items.iter().enumerate();
        all.filter_map(|(i, x)| {
            let mut t = row(x)?;
            t.added = catalog::added_at(x);
            t.spot = list.then(|| spot(i, x));
            Some(t)
        })
        .collect()
    };
    let next = v["next"].as_str().and_then(|u| trusted_next_url(u, api));
    Ok((rows, next, fresh))
}
/// Every page of a list, for the side bar and for whole playlists.
pub(super) async fn all(
    tok: &Token,
    url: &str,
    section: Option<&str>,
) -> Result<(Vec<Value>, Fresh), &'static str> {
    all_with(
        tok,
        url,
        section,
        limit::answers(),
        spotify_auth::RefreshGate::global(),
        spotify_auth::InFlightGets::global(),
        &spotify_auth::SpotifyEndpoints::production(),
        &catalog::keep_token,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn all_with(
    tok: &Token,
    url: &str,
    section: Option<&str>,
    kept: &limit::Answers,
    gate: &spotify_auth::RefreshGate,
    in_flight: &spotify_auth::InFlightGets,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<(Vec<Value>, Fresh), &'static str> {
    let (mut tok, mut fresh) = (tok.clone(), None);
    let (mut out, mut url) = (vec![], url.to_owned());
    let mut seen = std::collections::HashSet::from([url.clone()]);
    for n in 0..40 {
        let ask = catalog::spotify_get_with(
            &tok,
            &url,
            &[],
            kept,
            gate,
            in_flight,
            endpoints,
            persist,
        );
        let (v, t) = match limit::bulk(n > 0, ask).await
        {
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
        match v["next"]
            .as_str()
            .and_then(|next| trusted_next_url(next, &endpoints.api_base))
            .filter(|next| seen.insert(next.clone()))
        {
            Some(next) => url = next,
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
    search_with(
        tok,
        q,
        kind,
        next,
        SEARCH_PAGE,
        limit::answers(),
        spotify_auth::RefreshGate::global(),
        spotify_auth::InFlightGets::global(),
        &spotify_auth::SpotifyEndpoints::production(),
        &catalog::keep_token,
    )
    .await
}

/// The next results for the Library, in one request. More follow when the list is scrolled.
pub(super) async fn search_page(
    tok: &Token,
    q: &str,
    kind: &str,
    next: Option<&str>,
) -> Result<(Value, Fresh), &'static str> {
    search_with(
        tok,
        q,
        kind,
        next,
        if tok.is_web() { SEARCH_PAGE } else { 10 },
        limit::answers(),
        spotify_auth::RefreshGate::global(),
        spotify_auth::InFlightGets::global(),
        &spotify_auth::SpotifyEndpoints::production(),
        &catalog::keep_token,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn search_with(
    tok: &Token,
    q: &str,
    kind: &str,
    next: Option<&str>,
    want: usize,
    kept: &limit::Answers,
    gate: &spotify_auth::RefreshGate,
    in_flight: &spotify_auth::InFlightGets,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<(Value, Fresh), &'static str> {
    let api = endpoints.api_base.trim_end_matches('/');
    let section = format!("{kind}s");
    let from: usize = next.and_then(|n| n.parse().ok()).unwrap_or(0);
    // (signed in with an app, Spotify gives ten at a time)
    let step = if tok.is_web() { SEARCH_PAGE } else { 10 };
    let (mut tok, mut fresh) = (tok.clone(), None);
    let end = from.saturating_add(want);
    let (mut out, mut at, mut more) = (vec![], from, from < end);
    while more && at < end {
        let n = step.min(end - at);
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
        match catalog::spotify_get_with(
            &tok,
            &format!("{api}/search"),
            &ask,
            kept,
            gate,
            in_flight,
            endpoints,
            persist,
        )
        .await
        {
            Ok((v, t)) => {
                if let Some(t) = t {
                    tok = t.clone();
                    fresh = Some(t);
                }
                let part = &v[&section];
                out.extend(part["items"].as_array().into_iter().flatten().cloned());
                more = part["next"].is_string();
                at = at.saturating_add(n);
            }
            Err(e) if out.is_empty() => return Err(e),
            Err(_) => break,
        }
    }
    let next = (more && at < usize::MAX).then(|| at.to_string());
    Ok((json!({"items": out, "next": next}), fresh))
}
/// What Spotify shows everyone on its public page: a song, an album, an artist's top songs or
/// up to 100 songs of a playlist. Works without signing in.
async fn public_at(
    embed_base: &str,
    kind: &str,
    id: &str,
    kept: &limit::Answers,
    in_flight: &spotify_auth::InFlightGets,
) -> Result<(Track, Vec<Track>), &'static str> {
    const FAILED: &str = "Spotify didn't share this";
    let base = embed_base.trim_end_matches('/');
    let session = kept.session();
    let url = format!("{base}/embed/{kind}/{id}");
    let key = limit::key(&url, &[("view", "item")]).ok_or(FAILED)?;
    let fetch = async {
        if let Some(v) = kept.fresh(&key) {
            return Ok((v, None));
        }
        let resp = catalog::client()?
            .get(&url)
            .header("User-Agent", catalog::SP_WEB_UA)
            .header("Accept-Language", "en")
            .send()
            .await
            .map_err(|_| "Unable to contact Spotify")?;
        let bytes = catalog::read_bounded(resp, 4 * 1024 * 1024)
            .await
            .ok_or(FAILED)?;
        let (item, rows) = read_public(&String::from_utf8_lossy(&bytes)).ok_or(FAILED)?;
        let rows: Vec<_> = rows.iter().map(SavedTrack::from_track).collect();
        let v = json!((SavedTrack::from_track(&item), rows));
        kept.put_if(&key, &v, session);
        Ok((v, None))
    };
    let (v, _) = in_flight.run("public", &key, fetch).await?;
    let (item, rows): (SavedTrack, Vec<SavedTrack>) = serde_json::from_value(v).map_err(|_| FAILED)?;
    Ok((item.to_track().ok_or(FAILED)?, rows.iter().filter_map(SavedTrack::to_track).collect()))
}
fn entity(html: &str) -> Option<Value> {
    let start = html.find("id=\"__NEXT_DATA__\"")?;
    let start = start + html[start..].find('>')? + 1;
    let end = start + html[start..].find("</script>")?;
    let mut v: Value = serde_json::from_str(&html[start..end]).ok()?;
    v.pointer_mut("/props/pageProps/state/data/entity").map(Value::take)
}
fn read_public(html: &str) -> Option<(Track, Vec<Track>)> {
    let e = &entity(html)?;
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
    open_with(
        tok,
        kind,
        id,
        "https://open.spotify.com",
        limit::answers(),
        spotify_auth::RefreshGate::global(),
        spotify_auth::InFlightGets::global(),
        &spotify_auth::SpotifyEndpoints::production(),
        &catalog::keep_token,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn open_with(
    tok: Option<Token>,
    kind: &str,
    id: &str,
    embed_base: &str,
    kept: &limit::Answers,
    gate: &spotify_auth::RefreshGate,
    in_flight: &spotify_auth::InFlightGets,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<(Track, Vec<Track>, Option<String>), &'static str> {
    let api = endpoints.api_base.trim_end_matches('/');
    let signed = tok.as_ref();
    if kind == "track" {
        if let Some(tok) = signed.filter(|t| !t.is_web()) {
            if let Ok((v, _)) = catalog::spotify_get_with(
                tok,
                &format!("{api}/tracks/{id}"),
                &[],
                kept,
                gate,
                in_flight,
                endpoints,
                persist,
            )
            .await
            {
                if let Some(t) = decode_sp_track(&v, "", "") {
                    return Ok((t.clone(), vec![t], None));
                }
            }
        }
    }
    let shown = public_at(embed_base, kind, id, kept, in_flight).await;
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
    // The public page has all songs of a short album: that saves a request.
    let album_complete = kind == "album" && !rows.is_empty() && rows.len() < 50;
    // (many playlists were opened lately: what everyone sees has to do)
    let spare = kind == "playlist"
        && !rows.is_empty()
        && signed.is_some_and(|t| kept.needs_another_way(t.app_id(), &first_page(api, t, &item)));
    // Signed in, the whole list can be had. (An artist's link plays their top songs.)
    if !album_complete && !spare {
        if let Some(tok) = signed.filter(|_| kind != "artist") {
            if let Ok((all, next, _)) =
                page_with(tok, &item, None, kept, gate, in_flight, endpoints, persist).await
            {
                if !all.is_empty() {
                    return Ok((item, all, next));
                }
            }
        }
    }
    shown.map(|_| (item, rows, None))
}

fn public_fallback_key(embed_base: &str, kind: &str, id: &str) -> Option<String> {
    let base = embed_base.trim_end_matches('/');
    limit::key(&format!("{base}/embed/{kind}/{id}"), &[])
}

/// Opens a library item page, caching successful public embed fallbacks (e.g. non-owned
/// playlists that return 403 on Personal Tier) in `limit::Answers` for `FRESH`.
#[allow(clippy::too_many_arguments)]
pub(super) async fn open_item_page_with(
    tok: Option<&Token>,
    ask: &Track,
    next: Option<&str>,
    embed_base: &str,
    kept: &limit::Answers,
    gate: &spotify_auth::RefreshGate,
    in_flight: &spotify_auth::InFlightGets,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<(Vec<Track>, Option<String>, Fresh, bool), &'static str> {
    let session = kept.session();
    let append = next.is_some();
    let pub_key = (!append).then(|| public_fallback_key(embed_base, &ask.kind, &ask.id)).flatten();
    if let Some(cached) = pub_key.as_deref().and_then(|k| kept.fresh(k)) {
        if let Ok(saved) = serde_json::from_value::<Vec<SavedTrack>>(cached) {
            let rows: Vec<Track> = saved.iter().filter_map(SavedTrack::to_track).collect();
            if !rows.is_empty() {
                return Ok((rows, None, None, true));
            }
        }
    }
    let keep_public = |rows: &[Track]| {
        let saved: Vec<SavedTrack> = rows.iter().map(SavedTrack::from_track).collect();
        if let (Some(k), Ok(v)) = (pub_key.as_deref(), serde_json::to_value(&saved)) {
            kept.put_if(k, &v, session);
        }
    };
    // Many playlists were opened lately: this one comes from its public page, if it has one.
    let api = endpoints.api_base.trim_end_matches('/');
    let spare = !append
        && ask.kind == "playlist"
        && tok.is_some_and(|t| kept.needs_another_way(t.app_id(), &first_page(api, t, ask)));
    if spare {
        if let Ok((_, rows)) = public_at(embed_base, &ask.kind, &ask.id, kept, in_flight).await {
            if !rows.is_empty() {
                keep_public(&rows);
                return Ok((rows, None, None, true));
            }
        }
    }
    let first = match tok {
        Some(tok) => page_with(tok, ask, next, kept, gate, in_flight, endpoints, persist).await,
        None => Err("Connect to Spotify first"),
    };
    match first {
        Ok((rows, next, fresh)) => Ok((rows, next, fresh, false)),
        // Someone else's list: Spotify shows part of it to everyone.
        Err(e) if !append && !spare => match public_at(embed_base, &ask.kind, &ask.id, kept, in_flight).await {
            Ok((_, rows)) if !rows.is_empty() => {
                keep_public(&rows);
                Ok((rows, None, None, true))
            }
            _ => Err(e),
        },
        Err(e) => Err(e),
    }
}
/// All songs of an album, a playlist, a podcast or an artist, to add them unopened.
pub(super) async fn songs(tok: Option<Token>, item: &Track) -> Result<Vec<Track>, &'static str> {
    songs_with(tok, item, page).await
}

async fn songs_with(
    tok: Option<Token>,
    item: &Track,
    mut fetch: impl AsyncFnMut(
        &Token,
        &Track,
        Option<&str>,
    ) -> Result<(Vec<Track>, Option<String>, Fresh), &'static str>,
) -> Result<Vec<Track>, &'static str> {
    let Some(mut tok) = tok.filter(|_| item.kind != "artist") else {
        return open(None, &item.kind, &item.id)
            .await
            .map(|(_, rows, _)| rows);
    };
    let (mut out, mut next) = (vec![], None::<String>);
    let mut seen = std::collections::HashSet::new();
    loop {
        match limit::bulk(next.is_some(), fetch(&tok, item, next.as_deref())).await {
            Ok((rows, n, t)) => {
                out.extend(rows);
                tok = t.unwrap_or(tok);
                next = n.filter(|cursor| seen.insert(cursor.clone()));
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
/// The artist with this name; else one whose name has it in it, else the first.
fn which<'a>(all: &'a [Track], name: &str) -> Option<&'a Track> {
    let name = name.to_lowercase();
    let same = all.iter().find(|a| a.title.to_lowercase() == name);
    let part = || all.iter().find(|a| !name.is_empty() && a.title.to_lowercase().contains(&name));
    same.or_else(part).or(all.first())
}
/// Where a song's album and artist are.
async fn places(
    tok: Option<Token>,
    t: &Track,
) -> Result<(Option<Track>, Option<Track>), &'static str> {
    // (of several, the one that was asked for)
    let one = |all: Vec<Track>| which(&all, &t.artist).cloned();
    if let Some(tok) = &tok {
        if let Ok((v, _)) = catalog::spotify_get(tok, &format!("{API}/tracks/{}", t.id), &[]).await
        {
            let all = v["artists"].as_array().into_iter().flatten();
            let artist = one(all.filter_map(catalog::decode_sp_artist).collect());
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
    let all = entity(&html).map(|e| e["artists"].as_array().cloned().unwrap_or_default());
    let page = |a: &Value| {
        catalog::sp_artist(a["uri"].as_str()?.strip_prefix("spotify:artist:")?, a["name"].as_str()?)
    };
    if let Some(artist) = one(all.unwrap_or_default().iter().filter_map(page).collect()) {
        return Ok((None, Some(artist)));
    }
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
        _ => {
            diary(&format!("Spotify answered {code} to a change"));
            Err("Spotify could not save the change")
        }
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
    limit::answers().edited();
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
        Change::Create(list, uris) => {
            let name = list.name;
            // (one line: Spotify takes no others)
            let about = list.about.split_whitespace().collect::<Vec<_>>().join(" ");
            if web {
                let mut values = json!({"name": name, "formatAttributes": [], "pictureSize": []});
                if !about.is_empty() {
                    values["description"] = json!(about)
                }
                let body = json!({"ops": [{"kind": 6, "updateListAttributes": {"newAttributes": {
                    "values": values, "noValue": []}}}]});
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
                let about = if about.is_empty() { "Made with Soranix".into() } else { about };
                let body = json!({"name": name, "public": list.public, "description": about});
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
            let (mut left, mut uids, mut from) = (uris, vec![], 0usize);
            while !left.is_empty() && from < 10_000 {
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

/// Puts songs of a playlist in another place.
pub(super) async fn rearrange(tok: &Token, id: &str, way: reorder::Way, sure: bool) -> Result<Fresh, &'static str> {
    rearrange_with(
        tok,
        id,
        way,
        sure,
        limit::answers(),
        spotify_auth::RefreshGate::global(),
        &spotify_auth::SpotifyEndpoints::production(),
        &catalog::keep_token,
    )
    .await
}
#[allow(clippy::too_many_arguments)]
pub(super) async fn rearrange_with(
    tok: &Token,
    id: &str,
    way: reorder::Way,
    sure: bool,
    kept: &limit::Answers,
    gate: &spotify_auth::RefreshGate,
    endpoints: &spotify_auth::SpotifyEndpoints,
    persist: &(dyn Fn(&Token) + Send + Sync),
) -> Result<Fresh, &'static str> {
    use reorder::Way;
    let (mut tok, mut fresh) = (tok.clone(), None);
    let to = |kind: &str, uid: Option<&String>| json!({"moveType": kind, "fromUid": uid});
    let (steps, (first, song)) = match way {
        Way::Places(steps, check) => (steps, check),
        Way::Songs(_) => return Err("Spotify could not save the change"),
        Way::Names(..) | Way::Behind(..) => {
            let list = format!("spotify:playlist:{id}");
            let asks = match &way {
                Way::Names(uids, Some(next)) => vec![(uids.clone(), to("BEFORE_UID", Some(next)))],
                // (in front of the last one that is known, then that one in front of them)
                Way::Behind(uids, last) => vec![
                    (uids.clone(), to("BEFORE_UID", Some(last))),
                    (vec![last.clone()], to("BEFORE_UID", uids.first())),
                ],
                Way::Names(uids, None) => vec![(uids.clone(), to("BOTTOM_OF_PLAYLIST", None))],
                _ => vec![],
            };
            for (uids, place) in asks {
                let vars = json!({"playlistUri": list, "uids": uids, "newPosition": place});
                if let Some(t) = mutate(&tok, "moveItemsInPlaylist", vars).await? {
                    tok = t.clone();
                    fresh = Some(t)
                }
            }
            return Ok(fresh);
        }
    };
    let url = format!("{}/playlists/{id}/items", endpoints.api_base.trim_end_matches('/'));
    if !sure {
        // Changed on the phone meanwhile? Then these places are other songs.
        let q = [("limit", "1"), ("offset", &first.to_string())];
        let (code, v, t) =
            catalog::spotify_api_send_with(&tok, Method::GET, &url, &q, None, kept, gate, endpoints, persist).await?;
        accepted(code)?;
        if let Some(t) = t {
            tok = t.clone();
            fresh = Some(t)
        }
        if let Err(e) = reorder::still_there(&v.unwrap_or_default(), &song) {
            kept.edited();
            return Err(e);
        }
    }
    let mut version = Value::Null;
    for (from, before, n) in steps {
        let mut body = json!({"range_start": from, "insert_before": before, "range_length": n});
        if version.is_string() {
            body["snapshot_id"] = version
        }
        let (code, v, t) =
            catalog::spotify_api_send_with(&tok, Method::PUT, &url, &[], Some(body), kept, gate, endpoints, persist)
                .await?;
        accepted(code)?;
        version = v.unwrap_or_default()["snapshot_id"].take();
        if let Some(t) = t {
            tok = t.clone();
            fresh = Some(t)
        }
    }
    Ok(fresh)
}

impl App {
    fn spotify_collaborate(self: &Rc<Self>, id: &str, on: bool) {
        let Some(tok) = self.sp_creds() else { return };
        if !self.lib.sp_collaboration.borrow().get(id).is_some_and(|old| *old != on)
            || !self.lib.sp_collaboration_pending.borrow_mut().insert(id.into())
        {
            return;
        }
        let (a, id, target) = (self.clone(), id.to_owned(), id.to_owned());
        let login = self.catalog.login.get();
        self.status(&popup::tr(self.language(), "Saving…"));
        self.services.task(
            async move {
                set_collaboration_with(
                    &tok, &target, on, limit::answers(), spotify_auth::RefreshGate::global(),
                    &spotify_auth::SpotifyEndpoints::production(), &catalog::keep_token,
                ).await
            },
            move |res| {
                if a.catalog.login.get() != login {
                    return;
                }
                a.lib.sp_collaboration_pending.borrow_mut().remove(&id);
                let message = match res {
                    Ok(fresh) => {
                        a.fresh_token(fresh);
                        a.lib.sp_collaboration_version.set(a.lib.sp_collaboration_version.get().wrapping_add(1));
                        a.lib.sp_collaboration.borrow_mut().insert(id, on);
                        if on { "Playlist is now collaborative." } else { "Playlist is no longer collaborative." }
                    }
                    Err(e) => e,
                };
                a.status(&popup::tr(a.language(), message));
            },
        );
    }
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
                open_item_page_with(
                    tok.as_ref(),
                    &ask,
                    next.as_deref(),
                    "https://open.spotify.com",
                    limit::answers(),
                    spotify_auth::RefreshGate::global(),
                    spotify_auth::InFlightGets::global(),
                    &spotify_auth::SpotifyEndpoints::production(),
                    &catalog::keep_token,
                )
                .await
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
                        let grew = !new.is_empty();
                        rows.extend(new);
                        let n = rows.len();
                        if item.kind == "artist" && !part {
                            app.show_cards(rows, &item.title, "Spotify");
                        } else {
                            match append {
                                true => app.lib.show_longer(rows, &item.title),
                                false => app.lib.show(rows, &item.title),
                            }
                        }
                        app.lib.count.set_text("Spotify");
                        app.lib.came_from(&item, next);
                        if part && n >= 100 {
                            app.status("Spotify shows only the first 100 songs of this playlist")
                        } else {
                            app.status(&format!("{n} items"))
                        }
                        if grew {
                            app.fill_window(app.lib.look())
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
        let stamp = self.p.borrow().queue.stamp();
        match (from, next) {
            (Some(item), Some(next)) => {
                let seen = std::collections::HashSet::from([next.clone()]);
                self.load_rest(item, next, stamp, seen)
            }
            (None, Some(next)) if self.lib.shows_all_songs() => {
                let seen = std::collections::HashSet::from([next.clone()]);
                self.load_all_songs(self.svc(), next, stamp, seen)
            }
            _ => {}
        }
    }
    /// "All songs" of the user's own server come in pages as well.
    fn load_all_songs(
        self: &Rc<Self>,
        svc: usize,
        next: String,
        stamp: u64,
        mut seen: std::collections::HashSet<String>,
    ) {
        let (a, s) = (self.clone(), self.services.clone());
        self.services.task(
            async move { s.dispatch(svc, "allSongs", vec![json!(next)]).await },
            move |res| {
                // (another list plays by now)
                if a.p.borrow().queue.stamp() != stamp {
                    return;
                }
                match res {
                    Ok(v) => {
                        a.p.borrow_mut().queue.append(services::items(svc, &v));
                        a.refresh_queue();
                        let full = a.p.borrow().queue.tracks.len() >= 10_000;
                        if let Some(next) = v["next"]
                            .as_str()
                            .filter(|n| !full && seen.insert((*n).to_owned()))
                        {
                            a.load_all_songs(svc, next.into(), stamp, seen)
                        }
                    }
                    Err(e) => a.status(&services::explain(&e)),
                }
            },
        );
    }
    fn load_rest(
        self: &Rc<Self>,
        item: Track,
        next: String,
        stamp: u64,
        mut seen: std::collections::HashSet<String>,
    ) {
        let (a, tok, ask, login) = (
            self.clone(),
            self.sp_creds(),
            item.clone(),
            self.catalog.login.get(),
        );
        self.services.task(
            async move {
                if ask.service == YT {
                    let p = ytm::open(&ask.id, Some(&next)).await?;
                    return Ok((p.rows, p.next, None));
                }
                // (one page after the other, so Spotify doesn't ask to slow down)
                let tok = tok.ok_or("Connect to Spotify first")?;
                limit::bulk(true, page(&tok, &ask, Some(&next))).await
            },
            move |res: Result<_, &'static str>| {
                // (another list plays by now)
                if a.p.borrow().queue.stamp() != stamp {
                    return;
                }
                if item.service == SP && a.catalog.login.get() != login {
                    return;
                }
                match res {
                    Ok((mut rows, next, fresh)) => {
                        if a.catalog.login.get() == login {
                            a.fresh_token(fresh);
                        }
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
                        if let Some(next) = next.filter(|n| !full && seen.insert(n.clone())) {
                            a.load_rest(item, next, stamp, seen)
                        }
                    }
                    Err(e) => a.status(&format!("Not the whole list plays: {e}")),
                }
            },
        );
    }
    /// Make a change to the Spotify library and show it.
    /// A new playlist with a text and a picture. `then` hears whether the picture was taken.
    pub(super) fn make_on_spotify(
        self: &Rc<Self>,
        list: make_list::NewList,
        then: impl FnOnce(Result<bool, String>) + 'static,
    ) {
        let Some(tok) = self.sp_creds() else {
            return then(Err("Connect to Spotify first".into()));
        };
        let user = self.lib.sp_user.borrow().clone().unwrap_or_default();
        let (a, login) = (self.clone(), self.catalog.login.get());
        self.services.task(
            async move {
                let picture = list.picture.clone();
                let (id, mut fresh) = change(tok.clone(), &user, Change::Create(list, vec![])).await?;
                let Some(picture) = picture else { return Ok((true, fresh)) };
                let tok = fresh.clone().unwrap_or(tok);
                // (only Spotify's official way for apps takes one)
                let mut taken = false;
                if !tok.is_web() {
                    use base64::Engine;
                    let picture = base64::engine::general_purpose::STANDARD.encode(picture);
                    let url = format!("{API}/playlists/{id}/images");
                    let sent = catalog::spotify_api_send(&tok, Method::PUT, &url, &[], Some(json!(picture))).await;
                    if let Ok((code, _, t)) = sent {
                        taken = accepted(code).is_ok();
                        fresh = t.or(fresh)
                    }
                }
                Ok((taken, fresh))
            },
            move |done: Result<(bool, Fresh), &'static str>| {
                if a.catalog.login.get() != login {
                    return then(Err("You signed in or out in the meantime".into()));
                }
                then(match done {
                    Ok((taken, fresh)) => {
                        a.fresh_token(fresh);
                        Ok(taken)
                    }
                    Err(e) => Err(e.into()),
                })
            },
        )
    }
    pub(super) fn spotify_change(self: &Rc<Self>, what: Change, done: String) {
        self.spotify_change_then(what, done, |_| ())
    }
    /// `then` hears whether Spotify took the change.
    pub(super) fn spotify_change_then(
        self: &Rc<Self>,
        what: Change,
        done: String,
        then: impl FnOnce(bool) + 'static,
    ) {
        let Some(tok) = self.sp_creds() else {
            self.status("Connect to Spotify first");
            return then(false);
        };
        let user = self.lib.sp_user.borrow().clone().unwrap_or_default();
        let (a, ask, login) = (self.clone(), what.clone(), self.catalog.login.get());
        self.status("Saving…");
        self.services.task(
            async move { change(tok, &user, ask).await },
            move |res| {
                if a.catalog.login.get() != login {
                    return then(false);
                }
                match res {
                Ok((_, fresh)) => {
                    a.fresh_token(fresh);
                    a.status(&popup::tr(a.language(), &done));
                    then(true);
                    let open = a.lib.opened().filter(|t| t.service == SP);
                    let shown =
                        |id: &str| a.svc() == SP && open.as_ref().is_some_and(|t| t.id == id);
                    match &what {
                        Change::Library(uris, on) => {
                            learn_liked(uris, |_| *on, Instant::now());
                            let liked = open.as_ref().is_some_and(|t| t.kind == "liked");
                            if liked && a.svc() == SP {
                                if *on {
                                    a.spotify_liked(None)
                                } else {
                                    a.drop_rows(uris)
                                }
                            }
                            let chip = *a.lib.sp_filter.borrow();
                            if uris.iter().all(|u| u.starts_with("spotify:artist:")) {
                                a.lib.sp_artists.take();
                                if a.svc() == SP && chip == Some("artists") {
                                    a.spotify_load_chip("artists");
                                }
                            } else if uris.iter().any(|u| !u.starts_with("spotify:track:")) {
                                a.lib.sp_albums.take();
                                a.lib.sp_artists.take();
                                a.lib.sp_shows.take();
                                a.spotify_bootstrap();
                                if let Some(chip) = chip {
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
                Err(e) => {
                    a.status(e);
                    then(false)
                }
                }
            },
        );
    }
    /// Whether the user follows this artist, as far as the list in the library says it.
    pub(super) fn follows_artist(&self, id: &str) -> bool {
        let list = self.lib.sp_artists.borrow();
        list.iter().flatten().any(|a| a.id == id)
    }
    fn drop_rows(&self, uris: &[String]) {
        let (next, from) = (self.lib.next.borrow().clone(), self.lib.opened());
        let mut rows = self.lib.rows.borrow().clone();
        rows.retain(|t| !uris.contains(&address(t)));
        let title = self.lib.title().to_string();
        self.lib.show_longer(rows, &title);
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
                    Change::Create(make_list::NewList { name: name.clone(), ..Default::default() }, uris),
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
        let artists = picked.iter().all(|t| t.kind == "artist");
        if songs {
            if let Some(liked) = LIKED.lock().unwrap().as_mut() {
                liked.retain(|_, (_, since)| since.elapsed() < LIKED_FOR)
            }
            // (everything in the opened Liked songs is liked)
            let liked = |t: &Track| t.service == SP && t.kind == "liked";
            if here && self.lib.opened().is_some_and(|t| liked(&t)) {
                let now = Instant::now();
                learn_liked(&uris, |_| true, now)
            }
        }
        // One of the two for songs, when it is known or can be asked (`watch_liked`).
        let one = songs && uris.len() <= LIKED_AT_ONCE || songs && all_liked(&uris).is_some();
        if one {
            let (a, uris) = (self.clone(), uris.clone());
            let label = if all_liked(&uris) == Some(true) { UNLIKE } else { LIKE };
            let act = move || {
                // (as the menu says it now)
                let on = all_liked(&uris) != Some(true);
                let done = if on { "Added to Liked songs" } else { "Removed from Liked songs" };
                a.spotify_change(Change::Library(uris.clone(), on), done.into())
            };
            items.push((label.into(), Box::new(act)));
        }
        for on in [true, false].into_iter().filter(|_| !one) {
            let label = match (songs, on) {
                (false, true) if artists => "Follow",
                (false, false) if artists => "Unfollow",
                (true, true) => LIKE,
                (true, false) => UNLIKE,
                (false, true) => "Save to your library",
                (false, false) => "Remove from your library",
            };
            let done = match (artists, on) {
                (true, true) => "You follow them now",
                (true, false) => "You don't follow them any more",
                (false, true) => "Saved",
                (false, false) => "Removed",
            };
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
    /// Asks Spotify whether the songs of this menu are liked, when that isn't known yet, and
    /// changes its entry when they are. One request, and the answer is kept for a while.
    pub(super) fn watch_liked(self: &Rc<Self>, m: &gtk::Menu, songs: &[Track]) {
        if songs.is_empty() || songs.iter().any(|t| t.service != SP || t.kind != "track") {
            return;
        }
        let uris: Vec<String> = songs.iter().map(address).collect();
        if uris.len() > LIKED_AT_ONCE || all_liked(&uris).is_some() {
            return;
        }
        let entries = m.children().into_iter().filter_map(|w| w.downcast::<gtk::MenuItem>().ok());
        let Some(entry) = entries.into_iter().find(|i| i.label().is_some_and(|l| l == LIKE)) else {
            return;
        };
        let Some(tok) = self.sp_creds() else { return };
        let (a, entry, login) = (self.clone(), entry.downgrade(), self.catalog.login.get());
        let (asked, ask) = (Instant::now(), uris.clone());
        self.services.task(async move { ask_liked(tok, &ask).await }, move |res| {
            let Ok((liked, fresh)) = res else { return };
            if a.catalog.login.get() != login {
                return;
            }
            a.fresh_token(fresh);
            learn_liked(&uris, |i| liked[i], asked);
            if let Some(entry) = entry.upgrade().filter(|_| all_liked(&uris) == Some(true)) {
                // (in the language the menu is in)
                let plain = entry.label().is_some_and(|l| l == LIKE);
                entry.set_label(&if plain { UNLIKE.into() } else { popup::tr(a.language(), UNLIKE) })
            }
        })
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
        self.pin_item(&mut items, SP, &p.id, &p.title);
        if let Some(on) = self.lib.sp_collaboration.borrow().get(&p.id).copied() {
            let (a, id) = (self.clone(), p.id.clone());
            let label = if on { "Stop collaborating" } else { "Make collaborative" };
            items.push((popup::tr(self.language(), label), Box::new(move || a.spotify_collaborate(&id, !on))));
        }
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
        self.item_links(&mut items, p);
        self.show_spotify_playlist_menu(items)
    }
    pub(super) fn show_spotify_playlist_menu(&self, items: Actions) {
        let m = built(items);
        self.menu_mnemonics(&m, |label| label == "Share");
        popup::show(m)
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

    #[tokio::test]
    async fn a_repeated_playlist_cursor_adds_only_the_pages_already_seen() {
        let tok = Token::new_oauth(String::new(), String::new(), String::new(), 3600);
        let item = Track { kind: "playlist".into(), ..Track::empty() };
        let mut asks = Vec::new();
        let rows = songs_with(Some(tok), &item, async |_, _, next| {
            asks.push(next.map(str::to_owned));
            let id = asks.len().to_string();
            let row = Track { id, ..Track::empty() };
            // Stop the pretend server after three replies even if the caller keeps asking.
            let cursor = (asks.len() < 3).then(|| "second page".to_owned());
            Ok((vec![row], cursor, None))
        }).await.unwrap();
        assert_eq!(asks, [None, Some("second page".into())]);
        assert_eq!(rows.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["1", "2"]);
    }

    #[tokio::test]
    async fn a_large_playlist_keeps_all_five_thousand_songs_in_order() {
        let tok = Token::new_oauth(String::new(), String::new(), String::new(), 3600);
        let item = Track { kind: "playlist".into(), ..Track::empty() };
        let mut asks = 0;
        let rows = songs_with(Some(tok), &item, async |_, _, next| {
            asks += 1;
            let first = next.map_or(0, |cursor| cursor.parse::<usize>().unwrap());
            let end = first + 50;
            let rows = (first..end).map(|i| Track { id: i.to_string(), ..Track::empty() }).collect();
            Ok((rows, (end < 5000).then(|| end.to_string()), None))
        }).await.unwrap();
        assert_eq!(asks, 100);
        assert!(rows.iter().map(|t| t.id.parse::<usize>().unwrap()).eq(0..5000));
    }
    #[test]
    fn every_artist_of_a_song_can_be_picked() {
        let ids = ["4uLU6hMCjMI75M1A2tKUQC", "0TnOYISbd1XYRBk9myaseg"];
        let song = |artists: Value| {
            let v = json!({"id": ids[0], "name": "Song", "artists": artists, "album": {"name": "A"}});
            catalog::decode_sp_track(&v, "", "").unwrap()
        };
        let both = json!([{"id": ids[0], "name": "Tyler, The Creator"}, {"id": ids[1], "name": "Pitbull"}]);
        let t = song(both.clone());
        assert_eq!(t.artist, "Tyler, The Creator, Pitbull");
        let want = vec![(ids[0].to_string(), "Tyler, The Creator".to_string()), (ids[1].into(), "Pitbull".into())];
        assert_eq!(t.singers(), want);
        // It is still so after the next start.
        let kept = serde_json::to_string(&SavedTrack::from_track(&t)).unwrap();
        let back: SavedTrack = serde_json::from_str(&kept).unwrap();
        assert_eq!(back.to_track().unwrap().singers(), want);
        // One artist: no choice, and nothing new on the disk.
        let one = song(json!([{"id": ids[0], "name": "Tyler, The Creator"}]));
        assert!(one.artists.is_empty());
        assert!(!serde_json::to_string(&SavedTrack::from_track(&one)).unwrap().contains("artists"));
        // A song that an older Soranix kept has names only: the right page is found by name.
        let old = Track { artist: "A, B".into(), artists: vec![], ..t.clone() };
        assert_eq!(old.singers(), [(String::new(), "A".into()), (String::new(), "B".into())]);
        assert!(Track { service: YT, ..old }.singers().is_empty());
        let all: Vec<Track> = both.as_array().unwrap().iter().filter_map(catalog::decode_sp_artist).collect();
        for (name, right) in [("pitbull", 1), ("The Creator", 0), ("Somebody", 0), ("", 0)] {
            assert_eq!(which(&all, name).unwrap().id, ids[right], "{name}")
        }
        // The page for everybody tells them too.
        let page = json!({"props": {"pageProps": {"state": {"data": {"entity": {"artists": [
            {"name": "B", "uri": format!("spotify:artist:{}", ids[1])}]}}}}}});
        let e = entity(&format!("<script id=\"__NEXT_DATA__\" type=\"x\">{page}</script>")).unwrap();
        assert_eq!(e["artists"][0]["name"], "B")
    }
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

    #[test]
    fn trusted_next_url_stays_on_the_api_origin() {
        let prod = "https://api.spotify.com/v1";
        assert_eq!(
            trusted_next_url("https://api.spotify.com/v1/me/tracks?offset=50", prod).as_deref(),
            Some("https://api.spotify.com/v1/me/tracks?offset=50")
        );
        assert_eq!(
            trusted_next_url("https://API.SPOTIFY.COM:443/v1/me/albums?offset=50", prod).as_deref(),
            Some("https://api.spotify.com/v1/me/albums?offset=50")
        );
        for bad in [
            "http://127.0.0.1:8080/v1/me/tracks",
            "https://evil.example/v1/me/tracks",
            "https://api.spotify.com:8443/v1/me/tracks",
            "https://user@api.spotify.com/v1/me/tracks",
            "https://api.spotify.com/v1evil/me/tracks",
            "http://api.spotify.com/v1/me/tracks",
            "not-a-url",
        ] {
            assert!(trusted_next_url(bad, prod).is_none(), "{bad}");
        }
    }

    #[tokio::test]
    async fn all_with_stops_on_repeated_or_untrusted_next_and_handles_large_offsets() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let api_door = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let trap_door = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let api_port = api_door.local_addr().unwrap().port();
        let trap_port = trap_door.local_addr().unwrap().port();
        let api_origin = format!("http://127.0.0.1:{api_port}");
        let trap_url = format!("http://127.0.0.1:{trap_port}/v1/steal");

        let playlist_hits = Arc::new(AtomicUsize::new(0));
        let trap_hits = Arc::new(AtomicUsize::new(0));
        let pl_hits_bg = playlist_hits.clone();
        let trap_hits_bg = trap_hits.clone();
        let api_origin_bg = api_origin.clone();
        let trap_url_bg = trap_url.clone();

        let api_task = tokio::spawn(async move {
            while let Ok((mut sock, _)) = api_door.accept().await {
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let body = if path.starts_with("/v1/me/playlists") {
                    pl_hits_bg.fetch_add(1, Ordering::SeqCst);
                    json!({
                        "items": [{"id": "4444444444444444444444"}],
                        "next": format!("{api_origin_bg}/v1/me/playlists?limit=50")
                    })
                } else if path.starts_with("/v1/me/albums") {
                    json!({
                        "items": [{"id": "2222222222222222222222"}],
                        "next": trap_url_bg
                    })
                } else {
                    json!({
                        "offset": u64::MAX,
                        "items": [
                            {"track": {"id": "5555555555555555555551", "name": "One", "artists": [{"name": "A"}], "duration_ms": 1000}},
                            {"track": {"id": "5555555555555555555552", "name": "Two", "artists": [{"name": "A"}], "duration_ms": 1000}}
                        ],
                        "next": trap_url_bg
                    })
                }
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.shutdown().await;
            }
        });

        let trap_task = tokio::spawn(async move {
            while let Ok((mut sock, _)) = trap_door.accept().await {
                trap_hits_bg.fetch_add(1, Ordering::SeqCst);
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
                    .await;
                let _ = sock.shutdown().await;
            }
        });

        let endpoints = spotify_auth::SpotifyEndpoints::local(&api_origin);
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));
        let gate = spotify_auth::RefreshGate::new();
        let in_flight = spotify_auth::InFlightGets::new();
        let noop = |_: &Token| {};
        let tok = Token::new_oauth("tok-test".into(), "1".repeat(32), String::new(), 3600);

        let pl_url = format!("{}/me/playlists?limit=50", endpoints.api_base);
        let (lists, _) =
            all_with(&tok, &pl_url, None, &kept, &gate, &in_flight, &endpoints, &noop)
                .await
                .unwrap();
        assert_eq!(lists.len(), 1);
        assert_eq!(playlist_hits.load(Ordering::SeqCst), 1);

        let al_url = format!("{}/me/albums?limit=50", endpoints.api_base);
        let (albums, _) =
            all_with(&tok, &al_url, None, &kept, &gate, &in_flight, &endpoints, &noop)
                .await
                .unwrap();
        assert_eq!(albums.len(), 1);

        let item = Track {
            service: SP,
            kind: "playlist".into(),
            id: "4444444444444444444444".into(),
            ..Track::empty()
        };
        let (rows, next, _) =
            page_with(&tok, &item, None, &kept, &gate, &in_flight, &endpoints, &noop)
                .await
                .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(next, None);
        assert!(page_with(
            &tok,
            &item,
            Some(&trap_url),
            &kept,
            &gate,
            &in_flight,
            &endpoints,
            &noop,
        )
        .await
        .is_err());

        let max_offset = usize::MAX.to_string();
        let (found, _) = search_with(
            &tok,
            "song",
            "track",
            Some(&max_offset),
            10,
            &kept,
            &gate,
            &in_flight,
            &endpoints,
            &noop,
        )
        .await
        .unwrap();
        assert_eq!(found["items"], json!([]));
        assert!(found["next"].is_null());
        assert_eq!(trap_hits.load(Ordering::SeqCst), 0);

        api_task.abort();
        trap_task.abort();
    }
}
