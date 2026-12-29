//! Pretend-server integration tests for `YandexClient` against a local 127.0.0.1 server.
//! Covers every API call, HMAC/MD5 signatures, fallback paths, bad answers, refused tokens,
//! empty lists, and verifies the OAuth token never appears in any error text.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::{
    body::Bytes,
    http::{HeaderMap, Method, StatusCode, Uri},
    Router,
};
use base64::Engine as _;
use serde_json::{json, Value};
use tokio::sync::Notify;
use soranix_core::{
    error::CoreError,
    storage::{NoopLocker, SecretLocker},
    yandex::{hmac_sha256, WaveSettings, YandexClient},
};

const GOOD_TOKEN: &str = "y0_SECRET_TEST_TOKEN_987654321";
const BAD_TOKEN: &str = "y0_REFUSED_SECRET_TOKEN_111222";
const SIGN_SALT: &str = "XGRlBW9FXlekgbPrRHuSiA";
const LYRICS_SIGN_KEY: &str = "p93jhgh689SBReK6ghtw62";

#[derive(Clone, Debug)]
struct Asked {
    at: String,
    q: HashMap<String, String>,
    raw_body: String,
    body: Value,
    auth: String,
    client_hdr: String,
}

#[derive(Default)]
struct Mode {
    pause_account: Option<(Arc<Notify>, Arc<Notify>)>,
    /// Forces non-JSON HTML answers on API endpoints.
    bad_json: bool,
    /// Forces HTTP 500 on API endpoints.
    server_error: bool,
    /// Returns empty collections for search, liked, playlists, albums, artists, wave.
    empty: bool,
    unknown_likes: bool,
    /// Fails GET /tracks so client must fall back to POST /tracks.
    fail_get_tracks: bool,
    /// Fails POST /albums so client must fall back to GET /albums.
    fail_post_albums: bool,
    /// Fails /get-file-info so client must fall back to /tracks/{id}/download-info.
    fail_file_info: bool,
    /// Serves XML instead of JSON at /cdn-info-xml.
    xml_download_info: bool,
    /// Fails LRC lyrics endpoint so client must fall back to /supplement.
    fail_lrc: bool,
    /// Rejects even GOOD_TOKEN with 401.
    revoke_token: bool,
    /// Points download/stream responses at a separate local server that must never be contacted.
    untrusted_base: Option<String>,
    /// Serves a non-Yandex host in /dl-info-json.
    bad_stream_host: bool,
}

struct Server {
    base: String,
    asked: Arc<Mutex<Vec<Asked>>>,
    mode: Arc<Mutex<Mode>>,
    dir: tempfile::TempDir,
    ym: Arc<YandexClient>,
}

fn raw_track(id: &str, title: &str, artist: &str, album: &str) -> Value {
    json!({
        "id": id,
        "title": title,
        "artists": [{ "id": "10", "name": artist }],
        "albums": [{ "id": "20", "title": album, "coverUri": "avatars.yandex.net/get-music-content/1/%%" }],
        "durationMs": 215000,
        "coverUri": "avatars.yandex.net/get-music-content/1/%%"
    })
}

fn raw_album(id: &str, title: &str) -> Value {
    json!({
        "id": id,
        "title": title,
        "year": 2021,
        "artists": [{ "id": "10", "name": "Kino" }],
        "coverUri": "avatars.yandex.net/get-music-content/2/%%"
    })
}

fn raw_artist(id: &str, name: &str) -> Value {
    json!({
        "id": id,
        "name": name,
        "counts": { "tracks": 42 },
        "cover": { "uri": "avatars.yandex.net/get-music-content/3/%%" }
    })
}

fn raw_playlist(uid: &str, kind: &str, title: &str) -> Value {
    json!({
        "owner": { "uid": uid, "login": "tester", "name": "Tester" },
        "uid": uid,
        "kind": kind,
        "title": title,
        "trackCount": 2,
        "ogImage": "avatars.yandex.net/get-music-content/4/%%"
    })
}

fn respond(base: &str, a: &Asked, path: &str, m: &Mode) -> (u16, String) {
    // Public/signed asset endpoints served on the same test server.
    if path == "/lrc-file" {
        return (200, "[00:05.50] First line\n[00:12.00] Second line\n".into());
    }
    if path == "/dl-info-json" {
        let host = if m.bad_stream_host {
            "127.0.0.1"
        } else {
            "s1.music.yandex.net"
        };
        return (
            200,
            json!({
                "host": host,
                "path": "/audio/file1.mp3",
                "ts": "66000000",
                "s": "salt123"
            })
            .to_string(),
        );
    }
    if path == "/dl-info-xml" {
        return (
            200,
            "<download-info><host>s2.music.yandex.net</host><path>/audio/file2.aac</path><ts>66000001</ts><s>salt456</s></download-info>".into(),
        );
    }

    if m.bad_json {
        return (200, "<html><body>Not JSON</body></html>".into());
    }
    if m.server_error {
        return (500, json!({"error": "boom"}).to_string());
    }

    let authed = !m.revoke_token && a.auth == format!("OAuth {GOOD_TOKEN}");
    if !authed {
        return (401, json!({"error": "unauthorized"}).to_string());
    }

    match a.at.as_str() {
        "GET /account/status" => (
            200,
            json!({
                "result": {
                    "account": {
                        "uid": 4242,
                        "login": "yuser",
                        "displayName": "Yandex User"
                    }
                }
            })
            .to_string(),
        ),
        "GET /search" => {
            if m.empty {
                return (200, json!({"result": {}}).to_string());
            }
            let kind = a.q.get("type").map(String::as_str).unwrap_or("all");
            let page: usize = a.q.get("page").and_then(|p| p.parse().ok()).unwrap_or(0);
            let mut result = json!({});
            if matches!(kind, "all" | "track") {
                result["tracks"] = json!({
                    "total": 45,
                    "results": [raw_track(&format!("{}", 100 + page), "Gruppa Krovi", "Kino", "Blood Type")]
                });
            }
            if matches!(kind, "all" | "album") {
                result["albums"] = json!({
                    "total": 1,
                    "results": [raw_album("200", "Zvezda")]
                });
            }
            if matches!(kind, "all" | "artist") {
                result["artists"] = json!({
                    "total": 1,
                    "results": [raw_artist("300", "Kino")]
                });
            }
            if matches!(kind, "all" | "playlist") {
                result["playlists"] = json!({
                    "total": 1,
                    "results": [raw_playlist("4242", "5", "Night Drive")]
                });
            }
            (200, json!({"result": result}).to_string())
        }
        "GET /users/4242/likes/tracks" => {
            if m.unknown_likes {
                return (200, json!({"result": {"library": {}}}).to_string());
            }
            if m.empty {
                return (
                    200,
                    json!({"result": {"library": {"tracks": []}}}).to_string(),
                );
            }
            (
                200,
                json!({
                    "result": {
                        "library": {
                            "tracks": [
                                {"id": "101", "timestamp": "2026-01-02T01:00:00+01:00"},
                                {"id": "102", "timestamp": "2026-01-01T00:00:00Z"},
                                {"id": "103"}
                            ]
                        }
                    }
                })
                .to_string(),
            )
        }
        "GET /tracks" => {
            if m.fail_get_tracks {
                return (502, json!({"error": "try post"}).to_string());
            }
            let ids = a.q.get("track-ids").cloned().unwrap_or_default();
            let list: Vec<Value> = ids
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|id| raw_track(id, &format!("Song {id}"), "Artist", "Album"))
                .collect();
            (200, json!({"result": list}).to_string())
        }
        "POST /tracks" => {
            let form: HashMap<String, String> =
                url::form_urlencoded::parse(a.raw_body.as_bytes())
                    .into_owned()
                    .collect();
            let ids = form.get("track-ids").cloned().unwrap_or_default();
            let list: Vec<Value> = ids
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|id| raw_track(id, &format!("Posted Song {id}"), "Artist", "Album"))
                .collect();
            (200, json!({"result": list}).to_string())
        }
        "GET /users/4242/likes/albums" => {
            if m.empty {
                return (200, json!({"result": []}).to_string());
            }
            (
                200,
                json!({"result": [{"id": "200"}, {"album": {"id": "201"}}]}).to_string(),
            )
        }
        "POST /albums" => {
            if m.fail_post_albums {
                return (502, json!({"error": "try get"}).to_string());
            }
            (
                200,
                json!({"result": [raw_album("200", "Zvezda"), raw_album("201", "Noch")]}).to_string(),
            )
        }
        "GET /albums" => (
            200,
            json!({"result": [raw_album("200", "Zvezda GET"), raw_album("201", "Noch GET")]})
                .to_string(),
        ),
        "GET /users/4242/likes/artists" => {
            if m.empty {
                return (200, json!({"result": []}).to_string());
            }
            (
                200,
                json!({"result": [raw_artist("300", "Kino")]}).to_string(),
            )
        }
        "GET /users/4242/playlists/list" => {
            if m.empty {
                return (200, json!({"result": []}).to_string());
            }
            (
                200,
                json!({"result": [raw_playlist("4242", "3", "Favorites Mix")]}).to_string(),
            )
        }
        "GET /users/4242/likes/playlists" => {
            if m.empty {
                return (200, json!({"result": []}).to_string());
            }
            (
                200,
                json!({
                    "result": [
                        // Duplicate of own playlist to verify deduplication.
                        {"playlist": raw_playlist("4242", "3", "Favorites Mix")},
                        {"playlist": raw_playlist("999", "7", "Saved Radio")}
                    ]
                })
                .to_string(),
            )
        }
        "GET /users/4242/playlists/3" => (
            200,
            json!({
                "result": {
                    "tracks": [
                        {"track": raw_track("501", "Pl Song 1", "Band A", "Alb A"),
                         "timestamp": "2026-01-02T00:00:00Z"},
                        {"track": raw_track("502", "Pl Song 2", "Band B", "Alb B")}
                    ]
                }
            })
            .to_string(),
        ),
        "GET /albums/200/with-tracks" => (
            200,
            json!({
                "result": {
                    "volumes": [
                        [raw_track("601", "Disc 1 Track 1", "Kino", "Zvezda")],
                        [raw_track("602", "Disc 2 Track 1", "Kino", "Zvezda")]
                    ]
                }
            })
            .to_string(),
        ),
        "GET /artists/300/brief-info" => (
            200,
            json!({
                "result": {
                    "popularTracks": [raw_track("701", "Popular 1", "Kino", "Zvezda")]
                }
            })
            .to_string(),
        ),
        "GET /artists/300/tracks" => (
            200,
            json!({
                "result": {
                    "pager": { "total": 2 },
                    "tracks": [
                        raw_track("701", "Popular 1", "Kino", "Zvezda"),
                        raw_track("702", "Deep Cut", "Kino", "Noch")
                    ]
                }
            })
            .to_string(),
        ),
        "GET /rotor/station/user:onyourwave/tracks" => {
            if m.empty {
                return (
                    200,
                    json!({"result": {"batchId": "b-empty", "sequence": []}}).to_string(),
                );
            }
            let suffix = a.q.get("queue").map(String::as_str).unwrap_or("first");
            (
                200,
                json!({
                    "result": {
                        "batchId": "batch-xyz",
                        "sequence": [
                            {"track": raw_track("801", &format!("Wave {suffix} 1"), "Wave Artist", "Wave Alb")},
                            {"track": raw_track("802", &format!("Wave {suffix} 2"), "Wave Artist", "Wave Alb")}
                        ]
                    }
                })
                .to_string(),
            )
        }
        "POST /rotor/station/user:onyourwave/feedback" => (200, json!({"result": "ok"}).to_string()),
        "POST /rotor/station/user:onyourwave/settings2" => (200, json!({"result": "ok"}).to_string()),
        "GET /tracks/101/lyrics" => {
            if m.fail_lrc {
                return (404, json!({"error": "no lrc"}).to_string());
            }
            let ts = a.q.get("timeStamp").cloned().unwrap_or_default();
            let got_sign = a.q.get("sign").cloned().unwrap_or_default();
            let expected = base64::engine::general_purpose::STANDARD.encode(hmac_sha256(
                LYRICS_SIGN_KEY.as_bytes(),
                format!("101{ts}").as_bytes(),
            ));
            if got_sign != expected {
                return (403, json!({"error": "bad signature"}).to_string());
            }
            let dl_url = match &m.untrusted_base {
                Some(trap) => format!("{trap}/lrc-secret"),
                None => format!("{base}/lrc-file"),
            };
            (
                200,
                json!({"result": {"downloadUrl": dl_url}}).to_string(),
            )
        }
        "GET /tracks/101/supplement" => (
            200,
            json!({"result": {"lyrics": {"fullLyrics": "Plain fallback lyrics"}}}).to_string(),
        ),
        "GET /tracks/999/lyrics" | "GET /tracks/999/supplement" => (404, json!({}).to_string()),
        "POST /users/4242/likes/tracks/add-multiple"
        | "POST /users/4242/likes/tracks/remove"
        | "POST /play-audio" => (200, json!({"result": "ok"}).to_string()),
        "GET /get-file-info" => {
            if m.fail_file_info {
                return (500, json!({"error": "use fallback"}).to_string());
            }
            let ts = a.q.get("ts").cloned().unwrap_or_default();
            let tid = a.q.get("trackId").cloned().unwrap_or_default();
            let quality = a.q.get("quality").cloned().unwrap_or_default();
            let codecs = a.q.get("codecs").cloned().unwrap_or_default();
            let transport = a.q.get("transport").cloned().unwrap_or_default();
            let got_sign = a.q.get("sign").cloned().unwrap_or_default();
            let expected = base64::engine::general_purpose::STANDARD.encode(hmac_sha256(
                SIGN_SALT.as_bytes(),
                format!("{ts}{tid}{quality}{codecs}{transport}").as_bytes(),
            ));
            if got_sign != expected {
                return (403, json!({"error": "bad file-info sign"}).to_string());
            }
            let url = match &m.untrusted_base {
                Some(trap) => format!("{trap}/direct.mp3"),
                None => format!("https://cdn.music.yandex.net/signed/{tid}.mp3"),
            };
            (
                200,
                json!({
                    "result": {
                        "downloadInfo": {
                            "url": url,
                            "bitrate": 320
                        }
                    }
                })
                .to_string(),
            )
        }
        "GET /tracks/501/download-info" | "GET /tracks/502/download-info" => {
            if let Some(trap) = &m.untrusted_base {
                return (
                    200,
                    json!({
                        "result": [
                            {"codec": "mp3", "bitrateInKbps": 320, "downloadInfoUrl": format!("{trap}/dl-info")},
                            {"codec": "aac", "bitrateInKbps": 128, "downloadInfoUrl": format!("{base}/dl-info-json")}
                        ]
                    })
                    .to_string(),
                );
            }
            let (url, codec) = if m.xml_download_info {
                (format!("{base}/dl-info-xml"), "aac")
            } else {
                (format!("{base}/dl-info-json"), "mp3")
            };
            (
                200,
                json!({
                    "result": [
                        {"codec": "aac", "bitrateInKbps": 64, "downloadInfoUrl": "http://127.0.0.1:1/low"},
                        {"codec": codec, "bitrateInKbps": 320, "downloadInfoUrl": url}
                    ]
                })
                .to_string(),
            )
        }
        _ => (404, json!({"error": "not found"}).to_string()),
    }
}

/// Simple XOR locker to prove encrypted persistence round-trips cleanly.
struct XorLocker;
impl SecretLocker for XorLocker {
    fn is_available(&self) -> bool {
        true
    }
    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, CoreError> {
        Ok(plaintext.iter().map(|b| b ^ 0x5a).collect())
    }
    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, CoreError> {
        Ok(ciphertext.iter().map(|b| b ^ 0x5a).collect())
    }
}

impl Server {
    async fn new() -> Self {
        let asked: Arc<Mutex<Vec<Asked>>> = Default::default();
        let mode: Arc<Mutex<Mode>> = Default::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());

        let (log, md, srv_base) = (asked.clone(), mode.clone(), base.clone());
        let app = Router::new().fallback(
            move |method: Method, uri: Uri, headers: HeaderMap, body: Bytes| {
                let (log, md, srv_base) = (log.clone(), md.clone(), srv_base.clone());
                async move {
                    let path = uri.path().to_owned();
                    let raw_body = String::from_utf8_lossy(&body).into_owned();
                    let a = Asked {
                        at: format!("{method} {path}"),
                        q: url::form_urlencoded::parse(uri.query().unwrap_or("").as_bytes())
                            .into_owned()
                            .collect(),
                        body: serde_json::from_slice(&body).unwrap_or(Value::Null),
                        raw_body,
                        auth: headers
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_owned(),
                        client_hdr: headers
                            .get("x-yandex-music-client")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_owned(),
                    };
                    let ((code, text), pause) = {
                        let mut guard = md.lock().unwrap();
                        let pause = if path == "/account/status" { guard.pause_account.take() } else { None };
                        (respond(&srv_base, &a, &path, &guard), pause)
                    };
                    log.lock().unwrap().push(a);
                    if let Some((received, resume)) = pause {
                        received.notify_one();
                        resume.notified().await;
                    }
                    (StatusCode::from_u16(code).unwrap(), text)
                }
            },
        );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let dir = tempfile::tempdir().unwrap();
        let ym = YandexClient::with_base(
            dir.path().into(),
            dir.path().into(),
            Some(Arc::new(NoopLocker)),
            reqwest::Client::new(),
            base.clone(),
        );
        Self {
            base,
            asked,
            mode,
            dir,
            ym,
        }
    }

    async fn call(&self, op: &str, args: Value) -> Result<Value, CoreError> {
        self.ym.dispatch(op, args.as_array().unwrap().clone()).await
    }

    async fn login(&self) -> Value {
        self.call(
            "setToken",
            json!([format!(
                "https://music.yandex.ru/#access_token={GOOD_TOKEN}&token_type=bearer"
            )]),
        )
        .await
        .unwrap()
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
async fn an_account_reply_cannot_restore_a_logged_out_session() {
    let s = Server::new().await;
    s.login().await;
    let (received, resume) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    s.mode.lock().unwrap().pause_account = Some((received.clone(), resume.clone()));
    let ym = s.ym.clone();
    let account = tokio::spawn(async move { ym.account().await });
    tokio::time::timeout(std::time::Duration::from_secs(3), received.notified()).await.unwrap();
    assert!(s.ym.logout());
    resume.notify_one();
    assert!(matches!(account.await.unwrap(), Err(CoreError::Auth(_))));
    assert!(!s.ym.signed_in());
}

#[tokio::test]
async fn login_account_persistence_and_logout() {
    let s = Server::new().await;
    assert_eq!(s.call("signedIn", json!([])).await.unwrap(), json!(false));

    let acct = s.login().await;
    assert_eq!(acct["name"], "Yandex User");
    assert_eq!(acct["handle"], "yuser");
    assert_eq!(s.call("signedIn", json!([])).await.unwrap(), json!(true));

    let reqs = s.did("GET /account/status");
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].client_hdr, "YandexMusicAndroid/24023621");

    // Verify encrypted persistence with SecretLocker across restart.
    let enc_dir = tempfile::tempdir().unwrap();
    let locker: Arc<dyn SecretLocker> = Arc::new(XorLocker);
    let c1 = YandexClient::with_base(
        enc_dir.path().into(),
        enc_dir.path().into(),
        Some(locker.clone()),
        reqwest::Client::new(),
        s.base.clone(),
    );
    c1.set_token(&format!("OAuth {GOOD_TOKEN}")).await.unwrap();
    let disk = std::fs::read_to_string(enc_dir.path().join("yandex.json")).unwrap();
    assert!(!disk.contains(GOOD_TOKEN), "token must be encrypted on disk");

    let c2 = YandexClient::with_base(
        enc_dir.path().into(),
        enc_dir.path().into(),
        Some(locker),
        reqwest::Client::new(),
        s.base.clone(),
    );
    assert!(c2.signed_in());
    assert_eq!(c2.account().await.unwrap().name, "Yandex User");

    assert_eq!(s.call("logout", json!([])).await.unwrap(), json!(true));
    assert_eq!(s.call("signedIn", json!([])).await.unwrap(), json!(false));
    assert!(matches!(
        s.call("account", json!([])).await,
        Err(CoreError::Auth(_))
    ));
}

#[tokio::test]
async fn search_all_tabs_and_pagination() {
    let s = Server::new().await;
    s.login().await;

    let all = s
        .call("findPage", json!(["Kino", "all"]))
        .await
        .unwrap();
    assert_eq!(all["items"].as_array().unwrap().len(), 4);
    assert_eq!(all["next"], json!("1"));

    let songs = s
        .call("findPage", json!(["Kino", "songs", "1"]))
        .await
        .unwrap();
    assert_eq!(songs["items"][0]["videoId"], "101");
    assert_eq!(songs["next"], json!("2"));

    let albums = s
        .call("findPage", json!(["Kino", "albums"]))
        .await
        .unwrap();
    assert_eq!(albums["items"][0]["type"], "album");
    assert_eq!(albums["items"][0]["id"], "200");

    let artists = s
        .call("findPage", json!(["Kino", "artists"]))
        .await
        .unwrap();
    assert_eq!(artists["items"][0]["type"], "artist");
    assert_eq!(artists["items"][0]["id"], "300");

    let playlists = s
        .call("findPage", json!(["Kino", "playlists"]))
        .await
        .unwrap();
    assert_eq!(playlists["items"][0]["id"], "4242:5");
    assert_eq!(playlists["items"][0]["own"], false);
}

#[tokio::test]
async fn search_page_cursor_larger_than_the_result_count_has_no_next_page() {
    let s = Server::new().await;
    s.login().await;
    let page = (usize::MAX / 2).to_string();
    let result = s.call("findPage", json!(["Kino", "songs", page])).await.unwrap();
    assert!(result["next"].is_null());
}

#[tokio::test]
async fn library_liked_albums_artists_playlists_and_fallbacks() {
    let s = Server::new().await;
    s.login().await;

    // Liked songs + slice
    let liked = s.call("liked", json!([])).await.unwrap();
    assert_eq!(liked["total"], 3);
    assert_eq!(liked["items"].as_array().unwrap().len(), 3);
    assert_eq!(liked["items"][0]["starred"], true);
    assert_eq!(liked["items"][0]["added"], 1_767_312_000);
    assert!(liked["items"][2].get("added").is_none());

    // Fallback to POST /tracks when GET /tracks fails
    s.mode.lock().unwrap().fail_get_tracks = true;
    let slice = s.call("likedSlice", json!([1, 2])).await.unwrap();
    assert_eq!(slice["items"].as_array().unwrap().len(), 2);
    assert_eq!(slice["items"][0]["title"], "Posted Song 102");
    assert_eq!(slice["items"][0]["added"], 1_767_225_600);
    s.mode.lock().unwrap().fail_get_tracks = false;

    // Liked albums + GET /albums fallback
    let albums = s.call("likedAlbums", json!([])).await.unwrap();
    assert_eq!(albums.as_array().unwrap().len(), 2);
    assert_eq!(albums[0]["name"], "Zvezda");

    s.mode.lock().unwrap().fail_post_albums = true;
    let albums_fb = s.call("likedAlbums", json!([])).await.unwrap();
    assert_eq!(albums_fb[0]["name"], "Zvezda GET");
    s.mode.lock().unwrap().fail_post_albums = false;

    // Liked artists
    let artists = s.call("likedArtists", json!([])).await.unwrap();
    assert_eq!(artists.as_array().unwrap().len(), 1);
    assert_eq!(artists[0]["name"], "Kino");

    // Playlists (own + liked deduplicated)
    let pls = s.call("playlists", json!([])).await.unwrap();
    let arr = pls.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["id"], "4242:3");
    assert_eq!(arr[1]["id"], "999:7");

    // Playlist, album, artist songs
    let pl_songs = s.call("playlist", json!(["4242:3"])).await.unwrap();
    assert_eq!(pl_songs.as_array().unwrap().len(), 2);

    let al_songs = s.call("album", json!(["ym-album:200"])).await.unwrap();
    assert_eq!(al_songs.as_array().unwrap().len(), 2);
    assert_eq!(al_songs[1]["videoId"], "602");

    let ar_songs = s.call("artist", json!(["ym-artist:300"])).await.unwrap();
    // Deduplicates 701 from brief-info + tracks.
    assert_eq!(ar_songs.as_array().unwrap().len(), 2);

    // Home shelves (My Wave + Playlists)
    let home = s.call("home", json!([])).await.unwrap();
    assert_eq!(home.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn wave_feedback_and_settings() {
    let s = Server::new().await;
    s.login().await;

    let first = s.call("wave", json!([])).await.unwrap();
    assert_eq!(first["items"].as_array().unwrap().len(), 2);
    assert_eq!(first["next"], "802");

    let next = s.call("wave", json!(["802"])).await.unwrap();
    assert_eq!(next["items"][0]["title"], "Wave 802 1");

    assert_eq!(
        s.call("waveFeedback", json!(["trackFinished", "801", 180.5]))
            .await
            .unwrap(),
        json!(true)
    );
    let fb = s.did("POST /rotor/station/user:onyourwave/feedback");
    assert_eq!(fb.len(), 1);
    assert_eq!(fb[0].q.get("batch-id").map(String::as_str), Some("batch-xyz"));
    assert_eq!(fb[0].body["type"], "trackFinished");
    assert_eq!(fb[0].body["trackId"], "801");

    let updated = s
        .call(
            "setWaveSettings",
            json!([{"moodEnergy": "calm", "diversity": "discover", "language": "russian"}]),
        )
        .await
        .unwrap();
    assert_eq!(updated["moodEnergy"], "calm");
    assert_eq!(updated["diversity"], "discover");
    assert_eq!(updated["language"], "russian");

    // Verify settings persisted to ym-wave-settings.json.
    let saved: WaveSettings = serde_json::from_str(
        &std::fs::read_to_string(s.dir.path().join("ym-wave-settings.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(saved.mood_energy, "calm");
    assert_eq!(saved.diversity, "discover");
    assert_eq!(saved.language, "russian");
}

#[tokio::test]
async fn likes_lyrics_scrobble_and_stream_signatures() {
    let s = Server::new().await;
    s.login().await;

    // Likes
    assert_eq!(s.call("isLiked", json!(["101"])).await.unwrap(), json!(true));
    assert_eq!(s.call("isLiked", json!(["777"])).await.unwrap(), json!(false));
    assert_eq!(s.call("like", json!(["777"])).await.unwrap(), json!(true));
    assert_eq!(s.call("isLiked", json!(["777"])).await.unwrap(), json!(true));
    assert_eq!(s.call("unlike", json!(["777"])).await.unwrap(), json!(true));
    assert_eq!(s.call("isLiked", json!(["777"])).await.unwrap(), json!(false));

    // Lyrics: signed LRC primary
    let lrc = s.call("lyrics", json!(["101"])).await.unwrap();
    assert_eq!(lrc["source"], "yandex");
    assert!(lrc["syncedLyrics"].as_str().unwrap().contains("[00:05.50]"));

    // Lyrics: supplement plain fallback
    s.mode.lock().unwrap().fail_lrc = true;
    let plain = s.call("lyrics", json!(["101"])).await.unwrap();
    assert_eq!(plain["plainLyrics"], "Plain fallback lyrics");
    assert_eq!(plain["syncedLyrics"], "");
    s.mode.lock().unwrap().fail_lrc = false;

    // Missing lyrics -> null
    assert_eq!(s.call("lyrics", json!(["999"])).await.unwrap(), Value::Null);

    // Stream primary (/get-file-info with HMAC-SHA256 verified by pretend server)
    let st1 = s.call("stream", json!(["101"])).await.unwrap();
    assert_eq!(st1["url"], "https://cdn.music.yandex.net/signed/101.mp3");
    assert_eq!(st1["kbps"], 320);

    // Stream fallback: /tracks/{id}/download-info JSON -> MD5 signature
    s.mode.lock().unwrap().fail_file_info = true;
    let st2 = s.call("stream", json!(["501"])).await.unwrap();
    let expected_md5_json = {
        use md5::{Digest as _, Md5};
        hex::encode(Md5::digest(format!("{SIGN_SALT}audio/file1.mp3salt123").as_bytes()))
    };
    assert_eq!(
        st2["url"],
        format!("https://s1.music.yandex.net/get-mp3/{expected_md5_json}/66000000/audio/file1.mp3")
    );

    // Stream fallback: /tracks/{id}/download-info XML -> MD5 signature + get-aac
    s.mode.lock().unwrap().xml_download_info = true;
    let st3 = s.call("stream", json!(["502"])).await.unwrap();
    let expected_md5_xml = {
        use md5::{Digest as _, Md5};
        hex::encode(Md5::digest(format!("{SIGN_SALT}audio/file2.aacsalt456").as_bytes()))
    };
    assert_eq!(
        st3["url"],
        format!("https://s2.music.yandex.net/get-aac/{expected_md5_xml}/66000001/audio/file2.aac")
    );
    s.mode.lock().unwrap().fail_file_info = false;
    s.mode.lock().unwrap().xml_download_info = false;

    // Scrobble
    assert_eq!(
        s.call("scrobble", json!(["101", true, 215000])).await.unwrap(),
        json!(true)
    );
    let scr = s.did("POST /play-audio");
    assert_eq!(scr.len(), 1);
    assert!(scr[0].raw_body.contains("track-id=101"));
    assert!(scr[0].raw_body.contains("uid=4242"));
}

#[tokio::test]
async fn bad_answers_refused_tokens_empty_lists_and_token_never_leaks() {
    let s = Server::new().await;

    // Refused token on sign-in: must return Auth error and NEVER contain the token.
    let err = s
        .call("setToken", json!([BAD_TOKEN]))
        .await
        .unwrap_err();
    assert!(matches!(err, CoreError::Auth(_)));
    let msg = err.to_string();
    assert!(!msg.contains(BAD_TOKEN), "token leaked in error: {msg}");

    // Sign in properly, then test empty lists.
    s.login().await;
    s.mode.lock().unwrap().empty = true;
    assert!(s.call("findPage", json!(["anything", "all"])).await.unwrap()["items"]
        .as_array()
        .unwrap()
        .is_empty());
    assert!(s.call("liked", json!([])).await.unwrap()["items"]
        .as_array()
        .unwrap()
        .is_empty());
    assert!(s.call("likedAlbums", json!([])).await.unwrap().as_array().unwrap().is_empty());
    assert!(s.call("likedArtists", json!([])).await.unwrap().as_array().unwrap().is_empty());
    assert!(s.call("playlists", json!([])).await.unwrap().as_array().unwrap().is_empty());
    assert!(s.call("wave", json!([])).await.unwrap()["items"].as_array().unwrap().is_empty());
    s.mode.lock().unwrap().empty = false;

    // Bad answer (HTML instead of JSON): plain error, no token.
    s.mode.lock().unwrap().bad_json = true;
    let err = s.call("findPage", json!(["Kino", "all"])).await.unwrap_err();
    let msg = err.to_string();
    assert!(matches!(err, CoreError::Upstream(_)));
    assert!(!msg.contains(GOOD_TOKEN), "token leaked in bad_json error: {msg}");
    s.mode.lock().unwrap().bad_json = false;

    // HTTP 500 error: plain error, no token.
    s.mode.lock().unwrap().server_error = true;
    let err = s.call("liked", json!([])).await.unwrap_err();
    let msg = err.to_string();
    assert!(matches!(err, CoreError::Upstream(_)));
    assert!(!msg.contains(GOOD_TOKEN), "token leaked in 500 error: {msg}");
    s.mode.lock().unwrap().server_error = false;

    // Token revoked mid-session (HTTP 401): Auth error, no token.
    s.mode.lock().unwrap().revoke_token = true;
    for op in ["account", "liked", "playlists", "wave", "stream"] {
        let args = if op == "stream" { json!(["101"]) } else { json!([]) };
        let err = s.call(op, args).await.unwrap_err();
        assert!(matches!(err, CoreError::Auth(_)), "{op}: {err:?}");
        let msg = err.to_string();
        assert!(!msg.contains(GOOD_TOKEN), "token leaked in {op}: {msg}");
    }

    // Unreachable server: network error, no token.
    let dead_dir = tempfile::tempdir().unwrap();
    let dead = YandexClient::with_base(
        dead_dir.path().into(),
        dead_dir.path().into(),
        Some(Arc::new(NoopLocker)),
        reqwest::Client::new(),
        "http://127.0.0.1:1".into(),
    );
    let err = dead.set_token(BAD_TOKEN).await.unwrap_err();
    let msg = err.to_string();
    assert!(!msg.contains(BAD_TOKEN), "token leaked in network error: {msg}");
}

#[tokio::test]
async fn untrusted_download_and_stream_hosts_are_never_fetched_and_empty_likes_cache() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let trap_hits = Arc::new(AtomicUsize::new(0));
    let trap_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let trap_base = format!("http://{}", trap_listener.local_addr().unwrap());
    let hits = trap_hits.clone();
    let trap_app = Router::new().fallback(move || {
        let hits = hits.clone();
        async move {
            hits.fetch_add(1, Ordering::SeqCst);
            (StatusCode::OK, "secret")
        }
    });
    let trap_task = tokio::spawn(async move { axum::serve(trap_listener, trap_app).await.unwrap() });

    let s = Server::new().await;
    s.login().await;
    s.mode.lock().unwrap().untrusted_base = Some(trap_base);

    // Untrusted lyrics downloadUrl is ignored without fetching it, falling back to /supplement.
    let lyrics = s.call("lyrics", json!(["101"])).await.unwrap();
    assert_eq!(lyrics["plainLyrics"], "Plain fallback lyrics");
    assert_eq!(lyrics["syncedLyrics"], "");
    assert_eq!(trap_hits.load(Ordering::SeqCst), 0);

    // Untrusted direct stream URL and downloadInfoUrl are both ignored without contacting the trap.
    let st = s.call("stream", json!(["501"])).await.unwrap();
    assert!(st["url"]
        .as_str()
        .unwrap()
        .starts_with("https://s1.music.yandex.net/get-aac/"));
    assert_eq!(trap_hits.load(Ordering::SeqCst), 0);

    // A non-Yandex CDN host returned inside download-info is also refused.
    s.mode.lock().unwrap().bad_stream_host = true;
    assert!(matches!(
        s.call("stream", json!(["502"])).await,
        Err(CoreError::NotFound(_))
    ));
    assert_eq!(trap_hits.load(Ordering::SeqCst), 0);

    // An empty liked-tracks list is cached instead of re-fetching on every isLiked call.
    s.mode.lock().unwrap().empty = true;
    assert_eq!(s.call("isLiked", json!(["101"])).await.unwrap(), json!(false));
    assert_eq!(s.call("isLiked", json!(["102"])).await.unwrap(), json!(false));
    assert_eq!(s.did("GET /users/4242/likes/tracks").len(), 1);

    trap_task.abort();
}

#[tokio::test]
async fn an_unknown_likes_response_does_not_hide_later_likes() {
    let s = Server::new().await;
    s.login().await;
    s.mode.lock().unwrap().unknown_likes = true;
    assert_eq!(s.call("isLiked", json!(["101"])).await.unwrap(), json!(false));

    s.mode.lock().unwrap().unknown_likes = false;
    assert_eq!(s.call("isLiked", json!(["101"])).await.unwrap(), json!(true));
    assert_eq!(s.call("isLiked", json!(["101"])).await.unwrap(), json!(true));
    assert_eq!(s.did("GET /users/4242/likes/tracks").len(), 2);
}

#[tokio::test]
async fn a_local_like_does_not_hide_older_likes_in_a_cold_cache() {
    let s = Server::new().await;
    s.login().await;
    s.ym.like(&["102".into()]).await.unwrap();
    assert!(s.ym.is_liked("102").await.unwrap());
    assert!(s.did("GET /users/4242/likes/tracks").is_empty());

    assert!(s.ym.is_liked("101").await.unwrap());
    assert!(!s.ym.is_liked("999").await.unwrap());
    assert!(s.ym.is_liked("102").await.unwrap());
    assert_eq!(s.did("GET /users/4242/likes/tracks").len(), 1);
}
