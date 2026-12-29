//! With a pretend SoundCloud and a pretend keeper on this computer. The real ones are never asked.
use super::*;
use axum::{extract::State, http::Request, response::IntoResponse, Router};

const BACK: &str = "soranix://soundcloud/callback";

/// "Locks" by turning every byte around.
struct Turned;
impl SecretLocker for Turned {
    fn is_available(&self) -> bool {
        true
    }
    fn encrypt(&self, b: &[u8]) -> CoreResult<Vec<u8>> {
        Ok(b.iter().map(|b| !b).collect())
    }
    fn decrypt(&self, b: &[u8]) -> CoreResult<Vec<u8>> {
        self.encrypt(b)
    }
}

#[derive(Default)]
struct Pretend {
    /// "METHOD path?query body", with who asked: "user" or "-".
    asked: Vec<(String, String)>,
    renewals: usize,
    good_user: String,
    cut_playlist: bool,
    repeat_playlists: bool,
    refuse: Option<(&'static str, u16, &'static str, String)>,
    refuse_renewal: u16,
    cdn: String,
    cdn_saw_login: bool,
}
type Shared = Arc<Mutex<Pretend>>;

fn track(n: u64, more: Value) -> Value {
    let mut t = json!({"kind": "track", "urn": format!("soundcloud:tracks:{n}"), "title": format!("Song {n}"),
        "duration": 1000 * n, "access": "playable", "metadata_artist": "The Artist", "playback_count": n,
        "permalink_url": format!("https://soundcloud.com/jo/song-{n}"), "artwork_url": null,
        "user": {"urn": "soundcloud:users:7", "username": "Uploader", "avatar_url": "https://i1.sndcdn.com/avatars-large.jpg"}});
    for (k, v) in more.as_object().unwrap() {
        t[k] = v.clone();
    }
    t
}
fn list(n: u64, owner: u64, kind: &str) -> Value {
    json!({"kind": "playlist", "urn": format!("soundcloud:playlists:{n}"), "title": format!("List {n}"),
        "playlist_type": kind, "user_urn": format!("soundcloud:users:{owner}"), "track_count": 3,
        "permalink_url": format!("https://soundcloud.com/u{owner}/sets/list-{n}"), "sharing": "private",
        "user": {"urn": format!("soundcloud:users:{owner}"), "username": format!("u{owner}")}})
}
async fn answer(State(s): State<Shared>, r: Request<axum::body::Body>) -> axum::response::Response {
    let (parts, body) = r.into_parts();
    let body = axum::body::to_bytes(body, 1 << 20).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    let (m, path) = (parts.method.to_string(), parts.uri.path().to_owned());
    let query = parts.uri.query().unwrap_or("").to_owned();
    let auth = parts.headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    let mut s = s.lock().unwrap();
    let who = match auth.strip_prefix("OAuth ") {
        Some(t) if t == s.good_user && !t.is_empty() => "user",
        _ => "-",
    };
    s.asked.push((format!("{m} {path}?{query} {body}"), who.into()));
    let json = |v: Value| axum::Json(v).into_response();
    let no = |n: u16| axum::http::StatusCode::from_u16(n).unwrap().into_response();
    if let Some((_, code, head, value)) = s.refuse.clone().filter(|r| path.contains(r.0)) {
        let value = value.parse::<axum::http::HeaderValue>().unwrap();
        return (axum::http::StatusCode::from_u16(code).unwrap(), [(head, value)]).into_response();
    }
    // ---- the keeper: it never gets the user's login, except to renew it
    if matches!(path.as_str(), "/client" | "/ask" | "/login" | "/refresh") {
        assert_eq!(auth, "", "the login isn't for the keeper");
        let b: Value = serde_json::from_str(&body).unwrap_or_default();
        return match path.as_str() {
            "/client" => json(json!({"client_id": "public-id"})),
            "/login" if b["code"] == "good" && b["code_verifier"] == "proof" && b["redirect_uri"] == BACK => {
                s.good_user = "user-0".into();
                json(json!({"access_token": "user-0", "refresh_token": "renew-0", "expires_in": 3600}))
            }
            "/refresh" if s.refuse_renewal > 0 => no(s.refuse_renewal),
            // (every one works once)
            "/refresh" if b["refresh_token"] == format!("renew-{}", s.renewals) => {
                s.renewals += 1;
                s.good_user = format!("user-{}", s.renewals);
                json(json!({"access_token": s.good_user, "refresh_token": format!("renew-{}", s.renewals), "expires_in": 3600}))
            }
            "/ask" => match b["what"].as_str().unwrap() {
                "search-tracks" => json(json!({"collection": [track(1, json!({}))], "more": true})),
                "link" if b["url"] == "https://soundcloud.com/u7/sets/list-11" => json(json!({"kind": "playlist", "id": "11"})),
                "playlist-tracks" if b["id"] == "11" => json(json!({"collection": [track(1, json!({})), track(3, json!({}))], "more": false})),
                "play" if b["id"] == "1" => json(json!({"type": "hls_mp3_128", "url": "https://cf-hls-media.sndcdn.com/playlist.m3u8?x=1"})),
                "play" if b["id"] == "2" => json(json!({"type": "preview_mp3_128", "url": "https://cf-hls-media.sndcdn.com/p"})),
                "play" if b["id"] == "4" => json(json!({"type": "hls_mp3_128", "url": "https://sndcdn.com.evil.test/p"})),
                _ => no(404),
            },
            _ => no(401),
        };
    }
    if who == "-" {
        return no(401);
    }
    let three = || vec![track(1, json!({})), track(2, json!({"access": "blocked"})), track(3, json!({}))];
    let heard = |all: Vec<Value>| -> Vec<Value> {
        let every = query.contains("blocked");
        all.into_iter().filter(|t| every || t["access"] != "blocked").collect()
    };
    match (m.as_str(), path.as_str()) {
        ("GET", "/me") => json(json!({"kind": "user", "urn": "soundcloud:users:7", "username": "Jo", "permalink": "jo"})),
        ("GET", "/me/likes/tracks") => json(json!({"collection": [track(5, json!({"access": "preview"})), track(6, json!({"access": "blocked"}))], "next_href": null})),
        ("GET", "/me/playlists") if query.contains("page=2") => {
            let next = s.repeat_playlists.then(|| {
                let host = parts.headers["host"].to_str().unwrap();
                format!("http://{host}/me/playlists?page=2")
            });
            json(json!({"collection": [list(12, 7, "")], "next_href": next}))
        }
        ("GET", "/me/playlists") => {
            let host = parts.headers["host"].to_str().unwrap();
            json(json!({"collection": [list(11, 7, "")], "next_href": format!("http://{host}/me/playlists?page=2")}))
        }
        ("GET", "/me/likes/playlists") => json(json!({"collection": [list(21, 9, "album")]})),
        ("GET", "/me/feed/tracks") => json(json!({"collection": [{"type": "track", "origin": track(2, json!({}))}]})),
        ("GET", "/resolve") => {
            let to = if query.contains("sets") { "/playlists/soundcloud:playlists:11" } else { "/users/soundcloud:users:9" };
            (axum::http::StatusCode::FOUND, [("location", to)]).into_response()
        }
        ("GET", "/users/soundcloud:users:9") => json(json!({"kind": "user", "urn": "soundcloud:users:9", "username": "Nine"})),
        ("GET", "/users/soundcloud:users:9/tracks") => json(json!({"collection": three()})),
        ("GET", "/playlists/soundcloud:playlists:11/tracks") => json(json!({"collection": heard(three())})),
        ("GET", "/playlists/soundcloud:playlists:11") => {
            let mut l = list(11, 7, "");
            if s.cut_playlist {
                l["track_count"] = json!(4)
            }
            json(l)
        }
        ("GET", "/playlists/soundcloud:playlists:21") => json(list(21, 9, "album")),
        ("GET", "/playlists/soundcloud:playlists:21/tracks") => json(json!({"collection": three()})),
        ("GET", "/tracks") => json(json!({"collection": [track(1, json!({}))], "next_href": "https://evil.test/tracks?page=2"})),
        ("GET", "/users") => json(json!({"collection": [{"kind": "user", "urn": "soundcloud:users:9", "username": "Nine", "permalink_url": "https://soundcloud.com/nine"}]})),
        ("GET", "/playlists") => json(json!({"collection": [list(11, 7, ""), list(21, 9, "album")]})),
        ("GET", "/tracks/soundcloud:tracks:1/streams") => {
            let host = parts.headers["host"].to_str().unwrap();
            json(json!({"hls_mp3_128_url": format!("http://{host}/tracks/soundcloud:tracks:1/streams/abc"), "preview_mp3_128_url": "x"}))
        }
        ("GET", "/tracks/soundcloud:tracks:1/streams/abc") => (axum::http::StatusCode::FOUND, [("location", format!("{}/song.m3u8?signed=1", s.cdn))]).into_response(),
        ("GET", "/tracks/soundcloud:tracks:2/streams") => json(json!({"preview_mp3_128_url": "x"})),
        ("GET", "/tracks/soundcloud:tracks:1/comments") => json(json!({"collection": [
            {"kind": "comment", "urn": "soundcloud:comments:1", "body": " nice ", "timestamp": "1500", "created_at": "2026/01/15 15:40:49 +0000", "user": {"username": "Ann"}},
            {"kind": "comment", "urn": "soundcloud:comments:2", "body": "ok", "timestamp": 2500, "created_at": "2026/01/15 15:40:50 +0000", "user": {"username": "Bo"}}]})),
        ("POST", "/tracks/soundcloud:tracks:1/comments") => json(json!({"urn": "soundcloud:comments:3", "user": {"username": "Jo"}})),
        ("POST", "/playlists") => json(list(13, 7, "")),
        ("PUT", "/playlists/soundcloud:playlists:13") => json(list(13, 7, "")),
        ("PUT", "/playlists/soundcloud:playlists:11") => json(list(11, 7, "")),
        ("POST" | "DELETE", p) if p.starts_with("/likes/") => "\"200 - OK\"".into_response(),
        ("DELETE", "/playlists/soundcloud:playlists:11") => "".into_response(),
        ("POST", "/disconnect") => no(204),
        _ => no(404),
    }
}
struct Bench {
    s: Shared,
    sc: OfficialSoundCloud,
    dir: tempfile::TempDir,
    base: String,
}
impl Bench {
    async fn new() -> Self {
        let s = Shared::default();
        let serve = |app: Router| async move {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", l.local_addr().unwrap());
            tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
            base
        };
        let saw = s.clone();
        let cdn = Router::new().fallback(move |r: Request<axum::body::Body>| async move {
            saw.lock().unwrap().cdn_saw_login |= r.headers().contains_key("authorization");
            "#EXTM3U"
        });
        let cdn = serve(cdn).await;
        s.lock().unwrap().cdn = cdn;
        let base = serve(Router::new().fallback(answer).with_state(s.clone())).await;
        let dir = tempfile::tempdir().unwrap();
        let sc = Self::open(&dir, &base);
        Self { s, sc, dir, base }
    }
    fn open(dir: &tempfile::TempDir, base: &str) -> OfficialSoundCloud {
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        OfficialSoundCloud::at(dir.path().into(), http, Some(Arc::new(Turned)), base, base)
    }
    async fn signed_in() -> Self {
        let b = Self::new().await;
        b.sc.finish("good", "proof", BACK).await.unwrap();
        b.s.lock().unwrap().asked.clear();
        b
    }
    async fn call(&self, op: &str, args: Value) -> CoreResult<Value> {
        self.sc.dispatch(op, args.as_array().unwrap().clone()).await
    }
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.s.lock().unwrap().asked).into_iter().map(|a| a.0).collect()
    }
}

#[tokio::test]
async fn signed_out_everything_goes_through_the_keeper() {
    let b = Bench::new().await;
    let found = b.call("findPage", json!(["x", "songs"])).await.unwrap();
    assert_eq!((&found["items"][0]["videoId"], &found["next"]), (&json!("1"), &json!("50")));
    let songs = b.call("playlist", json!(["/u7/sets/list-11"])).await.unwrap();
    assert_eq!(songs.as_array().unwrap().len(), 2);
    let v = b.call("stream", json!(["1"])).await.unwrap();
    assert!(v["url"].as_str().unwrap().starts_with("https://cf-hls-media.sndcdn.com/") && v["hls"] == true);
    assert!(b.call("stream", json!(["2"])).await.unwrap_err().to_string().contains("Go+"));
    assert!(b.call("stream", json!(["3"])).await.unwrap_err().to_string().contains("no stream"));
    assert!(b.call("stream", json!(["4"])).await.is_err(), "only from SoundCloud's own servers");
    // Discover: one question, the other genres wait until they are looked at.
    b.asked();
    let home = b.call("home", json!([])).await.unwrap();
    assert_eq!((home.as_array().unwrap().len(), b.asked().len()), (GENRES.len(), 1));
    assert!(!home[0]["items"].as_array().unwrap().is_empty() && home[1]["items"].as_array().unwrap().is_empty());
    let more = b.call("shelfMore", json!([home[1]["more"]["id"], null, null])).await.unwrap();
    assert_eq!((more["items"].as_array().unwrap().len(), &more["next"]), (1, &json!("50")));
    assert!(b.asked().iter().all(|a| a.starts_with("POST /ask")));
    // The same again isn't asked again.
    b.call("home", json!([])).await.unwrap();
    assert!(b.asked().is_empty());
    // What needs a login says so without asking.
    for (op, args) in [("liked", json!([])), ("playlists", json!([])), ("like", json!([["1"]])),
        ("newPlaylist", json!(["x", []])), ("addToPlaylist", json!(["11", ["1"]])), ("postComment", json!(["1", "x", 0]))] {
        let e = b.call(op, args).await.unwrap_err().to_string();
        assert!(e.contains("Sign in"), "{op}: {e}");
    }
    assert!(b.asked().is_empty());
    assert_eq!(std::fs::read_dir(b.dir.path()).unwrap().count(), 0, "nothing is written");
}
#[tokio::test]
async fn without_a_place_to_lock_it_no_login_is_written() {
    let b = Bench::new().await;
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let sc = OfficialSoundCloud::at(b.dir.path().into(), http, None, &b.base, &b.base);
    sc.finish("good", "proof", BACK).await.unwrap();
    assert!(sc.signed_in());
    assert_eq!(std::fs::read_dir(b.dir.path()).unwrap().count(), 0);
}
#[tokio::test]
async fn signing_in_renewing_and_logging_out() {
    let b = Bench::new().await;
    let page = b.sc.sign_in_page(BACK, "challenge", "state").await.unwrap().to_string();
    assert!(page.starts_with("https://secure.soundcloud.com/authorize?client_id=public-id&redirect_uri=soranix%3A%2F%2Fsoundcloud%2Fcallback"), "{page}");
    assert!(page.contains("code_challenge_method=S256") && page.ends_with("state=state"));
    assert!(b.sc.finish("bad", "proof", BACK).await.is_err() && !b.sc.signed_in());
    assert_eq!(b.sc.finish("good", "proof", BACK).await.unwrap(), "Jo");
    let kept = std::fs::read_to_string(b.dir.path().join("soundcloud-login.json")).unwrap();
    assert!(kept.contains(r#""locked":true"#) && !kept.contains("renew-0") && !kept.contains("user-0"), "{kept}");
    let old = || b.sc.user.lock().unwrap().as_mut().unwrap().until = 0;
    // It ran out: many questions at once renew it once, as each renewal works only once.
    old();
    b.sc.forget();
    let (a, c, d) = tokio::join!(b.call("liked", json!([])), b.call("account", json!([])), b.call("playlists", json!([])));
    assert!(a.is_ok() && c.is_ok() && d.is_ok());
    assert_eq!(b.s.lock().unwrap().renewals, 1);
    // SoundCloud ended it early: renewed and asked again. After a restart it still works.
    b.s.lock().unwrap().good_user = "somebody else".into();
    b.sc.forget();
    assert!(b.call("liked", json!([])).await.is_ok());
    assert_eq!(b.s.lock().unwrap().renewals, 2);
    let again = Bench::open(&b.dir, &b.base);
    assert!(again.signed_in() && again.account().await.unwrap().is_some());
    // The keeper is down or has a wrong key for a moment: that doesn't log out. A refusal does.
    for down in [500, 502, 429] {
        old();
        b.sc.forget();
        b.sc.waits.lock().unwrap().clear();
        b.s.lock().unwrap().refuse_renewal = down;
        assert!(b.call("liked", json!([])).await.is_err() && b.sc.signed_in(), "{down}");
    }
    b.sc.waits.lock().unwrap().clear();
    b.s.lock().unwrap().refuse_renewal = 401;
    assert!(b.call("liked", json!([])).await.unwrap_err().to_string().contains("ran out"));
    assert!(!b.sc.signed_in() && !b.dir.path().join("soundcloud-login.json").exists());

    let b = Bench::signed_in().await;
    b.sc.log_out().await;
    assert!(b.asked()[0].starts_with("POST /disconnect"));
    assert!(!b.sc.signed_in() && !Bench::open(&b.dir, &b.base).signed_in());
}
#[tokio::test]
async fn lists_look_as_before() {
    let b = Bench::signed_in().await;
    let liked = b.call("liked", json!([])).await.unwrap();
    // (a blocked song can't be played anywhere but there)
    assert_eq!(liked.as_array().unwrap().len(), 1);
    assert_eq!((&liked[0]["videoId"], &liked[0]["type"], &liked[0]["artists"][0]), (&json!("5"), &json!("SNIP"), &json!("The Artist")));
    let lists = b.call("playlists", json!([])).await.unwrap();
    let names: Vec<_> = lists.as_array().unwrap().iter().map(|l| (l["name"].as_str().unwrap(), l["own"] == true)).collect();
    assert_eq!(names, [("List 11", true), ("List 12", true), ("List 21", false)]);
    b.asked();
    let songs = b.call("playlist", json!([lists[0]["id"]])).await.unwrap();
    assert_eq!(songs.as_array().unwrap().len(), 2);
    assert_eq!(b.asked().len(), 1, "its number was in the list");
    // From a link, it has to be looked up first.
    let fresh = Bench::signed_in().await;
    assert_eq!(fresh.call("playlist", json!(["/u7/sets/list-11"])).await.unwrap().as_array().unwrap().len(), 2);
    assert!(fresh.call("playlist", json!(["urn:soundcloud:system-playlists:x"])).await.unwrap_err().to_string().contains("no longer"));
    assert_eq!(b.call("artist", json!(["/nine"])).await.unwrap().as_array().unwrap().len(), 2);
    let home = b.call("home", json!([])).await.unwrap();
    assert_eq!((&home[0]["title"], home[0]["items"].as_array().unwrap().len()), (&json!("From people you follow"), 1));
    let link = b.call("link", json!(["https://soundcloud.com/u7/sets/list-11?si=x"])).await.unwrap();
    assert_eq!((&link["kind"], link["songs"].as_array().unwrap().len()), (&json!("playlist"), 2));
    assert!(b.call("link", json!(["https://soundcloud.com.evil.test/x"])).await.is_err());
}
#[tokio::test]
async fn searching() {
    let b = Bench::signed_in().await;
    let kinds = |v: &Value| -> Vec<String> { v["items"].as_array().unwrap().iter().map(|i| i["type"].as_str().unwrap_or("").into()).collect() };
    assert_eq!(kinds(&b.call("findPage", json!(["x", "albums"])).await.unwrap()), ["album"]);
    assert_eq!(kinds(&b.call("findPage", json!(["x", "playlists"])).await.unwrap()), ["playlist"]);
    assert_eq!(kinds(&b.call("findPage", json!(["x", "artists"])).await.unwrap()), ["artist"]);
    let songs = b.call("findPage", json!(["a&b", "songs"])).await.unwrap();
    assert!(b.asked().last().unwrap().contains("q=a%26b"));
    assert_eq!(songs["next"], "50");
    b.call("findPage", json!(["a&b", "songs", "50"])).await.unwrap();
    assert!(b.asked().last().unwrap().contains("offset=50"));
    // The login is never sent to another place, even if an answer says so.
    assert!(b.sc.send("GET", "https://evil.test/tracks", None).await.is_err());
    assert!(b.asked().is_empty());
}
#[tokio::test]
async fn a_song_plays_from_an_address_without_the_login() {
    let b = Bench::signed_in().await;
    let v = b.call("stream", json!(["1"])).await.unwrap();
    assert!(v["url"].as_str().unwrap().ends_with("/song.m3u8?signed=1"), "{v}");
    assert_eq!(b.asked().len(), 2);
    assert!(!b.s.lock().unwrap().cdn_saw_login);
    assert!(b.call("stream", json!(["2"])).await.unwrap_err().to_string().contains("Go+"));
    b.asked();
    assert!(b.call("dlLink", json!(["1"])).await.is_err());
}
#[tokio::test]
async fn changing_a_playlist_never_loses_songs() {
    let b = Bench::signed_in().await;
    let put = |b: &Bench| b.asked().into_iter().find(|a| a.starts_with("PUT"));
    let id = "/u7/sets/list-11";
    // The blocked song (2) isn't shown, but it stays in the playlist.
    b.call("addToPlaylist", json!([id, ["9", "1"]])).await.unwrap();
    let sent = put(&b).unwrap();
    let order: Vec<_> = sent.match_indices("tracks:").map(|(i, _)| &sent[i + 7..i + 8]).collect();
    assert_eq!(order, ["1", "2", "3", "9"], "{sent}");
    assert_eq!(b.call("removeFromPlaylist", json!([id, ["3"]])).await.unwrap(), json!(1));
    assert!(put(&b).unwrap().contains("tracks:2"));
    b.call("editPlaylist", json!([id, {"title": " New "}])).await.unwrap();
    let sent = put(&b).unwrap();
    assert!(sent.contains(r#"{"playlist":{"title":"New"}}"#), "{sent}");
    // Not every song came: nothing is changed.
    b.s.lock().unwrap().cut_playlist = true;
    let e = b.call("addToPlaylist", json!([id, ["9"]])).await.unwrap_err().to_string();
    assert!(e.contains("nothing was changed") && put(&b).is_none(), "{e}");
    // Somebody else's.
    assert!(b.call("addToPlaylist", json!(["21", ["9"]])).await.unwrap_err().to_string().contains("isn't your"));
    assert!(put(&b).is_none());
    b.call("like", json!([["1"]])).await.unwrap();
    b.call("unlike", json!([["1"]])).await.unwrap();
    b.call("likePlaylist", json!(["21", true])).await.unwrap();
    let made = b.call("newPlaylist", json!(["Mine", ["1"]])).await.unwrap();
    assert_eq!(made["name"], "List 13");
    assert!(made["picture_refused"].is_null());
    let more = json!({"description": "About it", "sharing": "public", "picture": "UElDVFVSRQ=="});
    let made = b.call("newPlaylist", json!(["Mine", [], more])).await.unwrap();
    assert_eq!(made["picture_refused"], false);
    let picture = put(&b).unwrap();
    assert!(picture.contains("name=\"playlist[artwork_data]\"") && picture.contains("\r\n\r\nPICTURE\r\n--"), "{picture}");
    b.call("newPlaylist", json!(["Mine", [], {"description": "About it", "sharing": "public"}])).await.unwrap();
    let sent = b.asked().pop().unwrap();
    assert!(sent.contains("About it") && sent.contains(r#""sharing":"public""#), "{sent}");
    b.call("like", json!([["1"]])).await.unwrap();
    b.call("unlike", json!([["1"]])).await.unwrap();
    b.call("likePlaylist", json!(["21", true])).await.unwrap();
    b.call("newPlaylist", json!(["Mine", ["1"]])).await.unwrap();
    b.call("deletePlaylist", json!([id])).await.unwrap();
    let asked = b.asked();
    let begins: Vec<_> = asked.iter().map(|a| a.split('?').next().unwrap()).collect();
    assert_eq!(begins, ["POST /likes/tracks/soundcloud:tracks:1", "DELETE /likes/tracks/soundcloud:tracks:1",
        "POST /likes/playlists/soundcloud:playlists:21", "POST /playlists", "DELETE /playlists/soundcloud:playlists:11"]);
}
#[tokio::test]
async fn comments_are_read_and_written() {
    let b = Bench::signed_in().await;
    let v = b.call("comments", json!(["1"])).await.unwrap();
    assert_eq!(v["items"][0], json!({"id": "1", "ts": 1500, "user": "Ann", "text": "nice", "at": "2026-01-15T15:40:49Z"}));
    assert_eq!(v["items"][1]["ts"], 2500);
    let mine = b.call("postComment", json!(["1", "hi", 1234.4])).await.unwrap();
    assert_eq!(mine, json!({"id": "3", "ts": 1234, "user": "Jo", "text": "hi"}));
    assert!(b.asked().last().unwrap().contains(r#"{"comment":{"body":"hi","timestamp":1234}}"#));
}
#[tokio::test]
async fn a_wait_sends_nothing_and_is_only_for_its_kind() {
    let b = Bench::signed_in().await;
    b.s.lock().unwrap().refuse = Some(("/likes/", 429, "retry-after", "600".into()));
    let e = b.call("liked", json!([])).await.unwrap_err().to_string();
    assert!(e.contains("again in 10 minutes"), "{e}");
    b.asked();
    for _ in 0..3 {
        assert!(b.call("liked", json!([])).await.is_err());
    }
    assert!(b.asked().is_empty());
    assert!(b.call("find", json!(["x", "songs"])).await.is_ok());
    // Without that header, the other one says when.
    b.s.lock().unwrap().refuse = Some(("/streams", 429, "x-ratelimit-reset", (now() + 45).to_string()));
    let e = b.call("stream", json!(["1"])).await.unwrap_err().to_string();
    assert!(e.contains("seconds"), "{e}");
}
#[tokio::test]
async fn search_offset_overflow_repeated_pages_and_stale_cache_are_handled() {
    let b = Bench::signed_in().await;
    let huge = (u64::MAX - 10).to_string();
    let page = b.call("findPage", json!(["x", "songs", huge])).await.unwrap();
    assert!(page["next"].is_null());

    b.s.lock().unwrap().repeat_playlists = true;
    b.asked();
    let lists = b.call("playlists", json!([])).await.unwrap();
    assert_eq!(lists.as_array().unwrap().len(), 3);
    let playlist_calls = b.asked().into_iter().filter(|a| a.starts_with("GET /me/playlists")).count();
    assert_eq!(playlist_calls, 2);

    let old_era = b.sc.era.load(Ordering::SeqCst);
    b.sc.log_out().await;
    b.sc.remember_answer(old_era, format!("{old_era} me"), &json!({"id": 7}));
    assert!(b.sc.answers.lock().unwrap().is_empty());
}
