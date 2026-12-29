//! The original's jellyfin-main.test.js, case by case, against the same stand-in server.
use std::sync::{Arc, Mutex};

use axum::{
    body::Bytes,
    http::{HeaderMap, Method, StatusCode, Uri},
    Router,
};
use serde_json::{json, Value};
use soranix_core::{
    error::CoreError,
    jellyfin::{clean_jellyfin_base, JellyfinClient},
    storage::NoopLocker,
};

#[derive(Clone, Debug)]
struct Asked {
    at: String,
    q: std::collections::HashMap<String, String>,
    body: Value,
}
struct Server {
    base: String,
    asked: Arc<Mutex<Vec<Asked>>>,
    order: Arc<Mutex<Vec<String>>>,
    dir: tempfile::TempDir,
    jf: Arc<JellyfinClient>,
}
fn audio(id: &str) -> Value {
    json!({"Id":id,"Type":"Audio","Name":format!("Song {id}"),"Artists":["Artist"],"Album":"Album",
        "AlbumId":"al1","AlbumPrimaryImageTag":"tag","RunTimeTicks":1800000000u64,
        "DateCreated":"2026-01-02T00:00:00.1234567Z",
        "UserData":{"IsFavorite":id=="s1"},"PlaylistItemId":format!("entry-{id}"),
        "MediaSources":[{"Container":"flac","Size":42}]})
}
fn answer(
    at: &str,
    path: &str,
    a: &Asked,
    authed: bool,
    order: &Mutex<Vec<String>>,
) -> (u16, Value) {
    match at {
        "GET /System/Info/Public" => return (200, json!({"Id":"srv","Version":"10.10.0"})),
        "POST /Users/AuthenticateByName" => {
            return if a.body["Pw"] == "good" {
                (
                    200,
                    json!({"AccessToken":"tok","User":{"Id":"u1","Name":"Jo"}}),
                )
            } else {
                (401, json!({}))
            }
        }
        _ if !authed => return (401, json!({})),
        _ => {}
    }
    if let Some((entry, to)) = path
        .strip_prefix("/Playlists/p1/Items/entry-")
        .and_then(|r| r.split_once("/Move/"))
    {
        let mut o = order.lock().unwrap();
        o.retain(|x| x != entry);
        o.insert(to.parse().unwrap(), entry.into());
        return (204, Value::Null);
    }
    let album = json!({"Id":"al1","Type":"MusicAlbum","Name":"Album","AlbumArtist":"Artist",
        "ProductionYear":1999,"ImageTags":{"Primary":"tag"}});
    let mix = json!({"Id":"p1","Name":"Mix","ChildCount":3});
    match at {
        "GET /Playlists/p1/Items" => {
            let list: Vec<_> = order.lock().unwrap().iter().map(|i| audio(i)).collect();
            (200, json!({"Items":list}))
        }
        "POST /Playlists" => (200, json!({"Id":"p2"})),
        "GET /Audio/s1/Lyrics" => (
            200,
            json!({"Metadata":{"Title":"Song s1"},"Lyrics":[{"Text":"one","Start":0},{"Text":"two","Start":615000000}]}),
        ),
        "GET /Audio/s2/Lyrics" => (404, json!({})),
        "GET /Artists" => (
            200,
            json!({"Items":[{"Id":"ar1","Name":"Artist","AlbumCount":1}]}),
        ),
        "GET /Items/p1" => (200, mix),
        "GET /Items" => match a.q.get("IncludeItemTypes").map(String::as_str) {
            Some("MusicAlbum") => (200, json!({"Items":[album]})),
            Some("Playlist") => (200, json!({"Items":[mix]})),
            _ => {
                let n =
                    a.q.get("Limit")
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(2usize)
                        .min(60);
                let list: Vec<_> = (1..=n).map(|i| audio(&format!("s{i}"))).collect();
                (200, json!({"Items":list}))
            }
        },
        _ if at.starts_with("GET /Items/") => (200, audio(path.rsplit('/').next().unwrap())),
        _ => (204, Value::Null),
    }
}
impl Server {
    async fn new() -> Self {
        let asked: Arc<Mutex<Vec<Asked>>> = Default::default();
        let order = Arc::new(Mutex::new(vec!["s1".to_string(), "s2".into(), "s3".into()]));
        let (log, list) = (asked.clone(), order.clone());
        let app = Router::new().fallback(
            move |method: Method, uri: Uri, headers: HeaderMap, body: Bytes| async move {
                let path = uri.path().to_owned();
                let a = Asked {
                    at: format!("{method} {path}"),
                    q: url::form_urlencoded::parse(uri.query().unwrap_or("").as_bytes())
                        .into_owned()
                        .collect(),
                    body: serde_json::from_slice(&body).unwrap_or(Value::Null),
                };
                let authed = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| v.contains("Token=\"tok\""));
                let (code, v) = answer(&a.at, &path, &a, authed, &list);
                log.lock().unwrap().push(a);
                let text = if v.is_null() {
                    String::new()
                } else {
                    v.to_string()
                };
                (StatusCode::from_u16(code).unwrap(), text)
            },
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let dir = tempfile::tempdir().unwrap();
        let jf = JellyfinClient::new(
            dir.path().into(),
            Arc::new(NoopLocker),
            reqwest::Client::new(),
            "1.0",
        );
        Self {
            base,
            asked,
            order,
            dir,
            jf,
        }
    }
    async fn call(&self, f: &str, args: Value) -> Result<Value, CoreError> {
        self.jf.dispatch(f, args.as_array().unwrap().clone()).await
    }
    async fn login(&self) -> Value {
        self.call(
            "setLogin",
            json!([format!("{}/web/#/home", self.base), "jo", "good"]),
        )
        .await
        .unwrap()
    }
    async fn fails(&self, f: &str, args: Value, with: &str) {
        let e = self.call(f, args).await.unwrap_err().to_string();
        assert!(e.contains(with), "{f}: {e}");
    }
    fn did(&self, at: &str) -> Vec<Asked> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.at == at)
            .cloned()
            .collect()
    }
}

#[tokio::test]
async fn login_keeps_the_token_and_not_the_password() {
    let s = Server::new().await;
    assert_eq!(s.call("signedIn", json!([])).await.unwrap(), false);
    let a = s.login().await;
    assert_eq!(a["base"], s.base.as_str());
    assert_eq!(a["name"], "Jo");
    let file = s.dir.path().join("jellyfin.json");
    let kept = std::fs::read_to_string(&file).unwrap();
    assert!(kept.contains("tok") && !kept.contains("good"));
    // The next start finds the same login.
    let again = JellyfinClient::new(
        s.dir.path().into(),
        Arc::new(NoopLocker),
        reqwest::Client::new(),
        "1.0",
    );
    assert!(again.signed_in());
    s.call("logout", json!([])).await.unwrap();
    assert_eq!(s.call("signedIn", json!([])).await.unwrap(), false);
    assert!(!file.exists());
}
#[tokio::test]
async fn a_failed_login_says_why_and_keeps_nothing() {
    let s = Server::new().await;
    s.fails(
        "setLogin",
        json!([s.base, "jo", "bad"]),
        "Wrong user name or password",
    )
    .await;
    s.fails("setLogin", json!([s.base, " ", "x"]), "give the user name")
        .await;
    s.fails(
        "setLogin",
        json!(["http://127.0.0.1:1", "jo", "good"]),
        "no Jellyfin server",
    )
    .await;
    assert_eq!(s.call("signedIn", json!([])).await.unwrap(), false);
    s.fails("liked", json!([]), "Connect to your Jellyfin server first")
        .await;
    s.fails("constructor", json!([]), "unknown Jellyfin call")
        .await;
}
#[tokio::test]
async fn search_discover_and_lists_use_the_players_shapes() {
    let s = Server::new().await;
    s.login().await;
    let r = s.call("findPage", json!(["song", "", null])).await.unwrap();
    assert_eq!(r["items"].as_array().unwrap().len(), 40);
    assert_eq!(r["next"], "40");
    let t = &r["items"][0];
    assert_eq!(
        json!([
            t["kind"],
            t["videoId"],
            t["title"],
            t["artists"],
            t["dur"],
            t["albumId"],
            t["starred"]
        ]),
        json!(["track", "s1", "Song s1", ["Artist"], 180000, "al1", true])
    );
    assert!(t["img"]
        .as_str()
        .unwrap()
        .contains("/Items/al1/Images/Primary?"));
    let al = s
        .call("findPage", json!(["a", "albums", null]))
        .await
        .unwrap();
    assert_eq!(al["items"][0]["sub"], "Album • Artist • 1999");
    let ar = s
        .call("findPage", json!(["a", "artists", null]))
        .await
        .unwrap();
    assert_eq!(ar["items"][0]["type"], "artist");
    assert_eq!(
        s.call("home", json!([]))
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        6
    );
    let more = s
        .call("shelfMore", json!(["recent", null, null]))
        .await
        .unwrap();
    assert_eq!(more["next"], "recent:120");
    let more = s
        .call("shelfMore", json!(["recent", null, "recent:120"]))
        .await
        .unwrap();
    assert_eq!(more["next"], "recent:180");
    s.fails("shelfMore", json!(["nope"]), "unknown section")
        .await;
    for (f, id) in [
        ("album", "al1"),
        ("artist", "ar1"),
        ("liked", ""),
        ("playlist", "p1"),
    ] {
        let v = s.call(f, json!([id])).await.unwrap();
        assert!(!v.as_array().unwrap().is_empty(), "{f}");
        assert_eq!(v[0]["added"], 1_767_312_000, "{f}");
    }
    assert_eq!(
        s.call("playlists", json!([])).await.unwrap()[0]["name"],
        "Mix"
    );
    let m = s.call("starredMore", json!([])).await.unwrap();
    assert_eq!(
        (
            m["albums"].as_array().unwrap().len(),
            m["artists"].as_array().unwrap().len()
        ),
        (1, 1)
    );
}
#[tokio::test]
async fn playlists_can_be_made_changed_and_reordered() {
    let s = Server::new().await;
    s.login().await;
    assert_eq!(
        s.call("newPlaylist", json!(["New", ["s1"]])).await.unwrap()["id"],
        "p2"
    );
    s.fails("newPlaylist", json!([" ", []]), "a name").await;
    s.call("addToPlaylist", json!(["p1", ["s1", "s9"]]))
        .await
        .unwrap();
    assert_eq!(s.did("POST /Playlists/p1/Items")[0].q["ids"], "s9");
    let p = s
        .call(
            "editPlaylist",
            json!(["p1", {"title":"Renamed","sharing":"public"}]),
        )
        .await
        .unwrap();
    assert_eq!(p["name"], "Renamed");
    assert_eq!(
        s.did("POST /Playlists/p1")[0].body,
        json!({"Name":"Renamed","IsPublic":true})
    );
    for (to, want) in [
        (json!("top"), "s3 s1 s2"),
        (json!("down"), "s1 s3 s2"),
        (json!("bottom"), "s1 s2 s3"),
        (json!("up"), "s1 s3 s2"),
        (json!({"before":"s1"}), "s3 s1 s2"),
    ] {
        let got = s
            .call("moveInPlaylist", json!(["p1", ["s3"], to]))
            .await
            .unwrap();
        let got: Vec<_> = got
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(got.join(" "), want);
        assert_eq!(s.order.lock().unwrap().join(" "), want, "on the server");
    }
    s.fails("moveInPlaylist", json!(["p1", ["s3"], "x"]), "bad move")
        .await;
    assert_eq!(
        s.call("removeFromPlaylist", json!(["p1", ["s2"]]))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        s.did("DELETE /Playlists/p1/Items")[0].q["entryIds"],
        "entry-s2"
    );
    s.call("deletePlaylist", json!(["p1"])).await.unwrap();
    assert_eq!(s.did("DELETE /Items/p1").len(), 1);
}
#[tokio::test]
async fn playing_favorites_lyrics_and_the_original_file() {
    let s = Server::new().await;
    s.login().await;
    let v = s.call("stream", json!(["s1"])).await.unwrap();
    let u = url::Url::parse(v["url"].as_str().unwrap()).unwrap();
    assert_eq!(u.path(), "/Audio/s1/universal");
    assert!(u.query_pairs().any(|(k, v)| k == "ApiKey" && v == "tok"));
    assert_eq!(v["track"]["title"], "Song s1");
    s.call("like", json!([["s1"]])).await.unwrap();
    s.call("unlike", json!([["s1"]])).await.unwrap();
    s.call("starItem", json!(["album", "al1", true]))
        .await
        .unwrap();
    for at in [
        "POST /UserFavoriteItems/s1",
        "DELETE /UserFavoriteItems/s1",
        "POST /UserFavoriteItems/al1",
    ] {
        assert_eq!(s.did(at).len(), 1, "{at}");
    }
    s.fails(
        "starItem",
        json!(["song", "s1", true]),
        "only albums and artists",
    )
    .await;
    s.call("scrobble", json!(["s1", false])).await.unwrap();
    s.call("scrobble", json!(["s1", true])).await.unwrap();
    assert_eq!(
        (
            s.did("POST /Sessions/Playing").len(),
            s.did("POST /UserPlayedItems/s1").len()
        ),
        (1, 1)
    );
    let l = s.call("lyrics", json!(["s1"])).await.unwrap();
    assert_eq!(l["syncedLyrics"], "[00:00.00]one\n[01:01.50]two");
    assert_eq!(s.call("lyrics", json!(["s2"])).await.unwrap(), Value::Null);
    let f = s.jf.file_for("s1").await.unwrap();
    assert_eq!((f.suffix.as_str(), f.size), ("flac", 42));
    assert!(f.url.contains("/Items/s1/Download?ApiKey=tok"));
}
#[test]
fn addresses_keep_a_proxy_path_and_lose_the_web_page() {
    for (from, to) in [
        ("192.168.1.10:8096", "http://192.168.1.10:8096"),
        (
            "https://media.example.com/jf/web/index.html#!/home",
            "https://media.example.com/jf",
        ),
        (
            "https://media.example.com/webmusic/",
            "https://media.example.com/webmusic",
        ),
    ] {
        assert_eq!(clean_jellyfin_base(from).unwrap(), to);
    }
    assert!(
        clean_jellyfin_base("ftp://x").is_err()
            || clean_jellyfin_base("ftp://x")
                .unwrap()
                .starts_with("http://")
    );
}
#[tokio::test]
async fn pagination_stops_cleanly_near_usize_max() {
    let s = Server::new().await;
    s.login().await;
    let huge = usize::MAX.to_string();
    let page = s.call("findPage", json!(["song", "", huge])).await.unwrap();
    assert!(page["next"].is_null());
    let shelf = s
        .call("shelfMore", json!(["recent", null, format!("recent:{huge}")]))
        .await
        .unwrap();
    assert!(shelf["next"].is_null());
}
