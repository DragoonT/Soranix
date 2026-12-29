use axum::{extract::Path, http::StatusCode, response::IntoResponse, routing::any, Json, Router};
use serde_json::{json, Value};
use soranix_core::{
    error::CoreError, http_server::StreamProxyRegistry, navidrome::NavidromeClient,
    storage::NoopLocker,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Server {
    Full,
    Partial,
    Empty,
    Outage,
    Missing,
    Forbidden,
    SignedOut,
    BadReply,
}

#[tokio::test]
async fn partial_subsonic_servers_keep_the_features_they_have() {
    let mode = Arc::new(Mutex::new(Server::Full));
    let calls = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new().route("/rest/{op}", any({
        let (mode, calls) = (mode.clone(), calls.clone());
        move |Path(op): Path<String>| {
            let mode = *mode.lock().unwrap();
            calls.lock().unwrap().push(op.clone());
            async move {
                let reply = |v: Value| Json(json!({"subsonic-response": v})).into_response();
                let ok = |name: &str, v| reply(json!({"status": "ok", (name): v}));
                let failed = |code| reply(json!({"status": "failed", "error": {"code": code}}));
                let missing = || StatusCode::NOT_IMPLEMENTED.into_response();
                let song = json!({"id": "cover", "title": "Cover", "artist": "Singer", "duration": 47});
                match op.as_str() {
                    "ping" => reply(json!({"status": "ok"})),
                    "stream" => ([0u8, 1, 2, 3]).to_vec().into_response(),
                    "getSong" => match mode {
                        Server::Partial => missing(),
                        Server::Missing => failed(70),
                        Server::Forbidden => failed(50),
                        Server::SignedOut => failed(40),
                        Server::BadReply => "server error page".into_response(),
                        Server::Outage => StatusCode::SERVICE_UNAVAILABLE.into_response(),
                        _ => ok("song", song),
                    },
                    "getAlbumList2" => match mode {
                        Server::Partial => missing(),
                        Server::Outage => StatusCode::SERVICE_UNAVAILABLE.into_response(),
                        Server::Empty => ok("albumList2", json!({})),
                        _ => ok("albumList2", json!({"album": [{"id": "a", "name": "Album"}]})),
                    },
                    "getRandomSongs" => match mode {
                        Server::Outage => StatusCode::SERVICE_UNAVAILABLE.into_response(),
                        Server::Empty => ok("randomSongs", json!({})),
                        _ => ok("randomSongs", json!({"song": [song]})),
                    },
                    "getLyricsBySongId" => match mode {
                        Server::Partial => missing(),
                        Server::Missing => failed(70),
                        _ => ok("lyricsList", json!({"structuredLyrics": [{
                            "synced": true, "line": [{"start": 1000, "value": "Test line"}]
                        }]})),
                    },
                    _ => StatusCode::NOT_FOUND.into_response(),
                }
            }
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let dir = tempfile::tempdir().unwrap();
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let nd = NavidromeClient::new(
        dir.path().into(),
        Arc::new(NoopLocker),
        http.clone(),
        StreamProxyRegistry::new(),
    );
    nd.set_login(&base, "fixture", "fixture", String::new())
        .await
        .unwrap();

    assert_eq!(nd.home().await.unwrap().len(), 6);
    assert_eq!(nd.stream("cover").await.unwrap().track.title, "Cover");
    assert_eq!(
        nd.lyrics_result("cover")
            .await
            .unwrap()
            .unwrap()
            .synced_lyrics,
        "[00:01.00] Test line"
    );

    *mode.lock().unwrap() = Server::Missing;
    assert!(matches!(
        nd.stream("cover").await,
        Err(CoreError::NotFound(_))
    ));
    assert!(nd.lyrics_result("cover").await.unwrap().is_none());
    *mode.lock().unwrap() = Server::Forbidden;
    assert!(matches!(
        nd.stream("cover").await,
        Err(CoreError::Permission(_))
    ));
    *mode.lock().unwrap() = Server::SignedOut;
    assert!(matches!(nd.stream("cover").await, Err(CoreError::Auth(_))));
    *mode.lock().unwrap() = Server::BadReply;
    assert!(matches!(
        nd.stream("cover").await,
        Err(CoreError::Upstream(_))
    ));
    *mode.lock().unwrap() = Server::Empty;
    assert!(nd.home().await.unwrap().is_empty());
    *mode.lock().unwrap() = Server::Outage;
    assert!(matches!(nd.home().await, Err(CoreError::Upstream(_))));
    assert!(matches!(
        nd.stream("cover").await,
        Err(CoreError::Upstream(_))
    ));
    *mode.lock().unwrap() = Server::Full;
    assert_eq!(nd.stream("cover").await.unwrap().track.title, "Cover");

    *mode.lock().unwrap() = Server::Partial;
    calls.lock().unwrap().clear();
    let (shelves, missing_albums) = nd.home_with_availability().await.unwrap();
    assert!(missing_albums);
    assert_eq!(shelves.len(), 1);
    assert_eq!(shelves[0].title, "Random songs");
    for _ in 0..2 {
        let stream = nd.stream("cover").await.unwrap();
        assert!(stream.track.title.is_empty());
        let bytes = http
            .get(stream.url)
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        assert_eq!(bytes.as_ref(), &[0, 1, 2, 3]);
        assert!(matches!(
            nd.lyrics_result("cover").await,
            Err(CoreError::Unsupported(_))
        ));
    }
    assert_eq!(calls.lock().unwrap().len(), 10);
    *mode.lock().unwrap() = Server::Full;
    nd.set_login(&base, "fixture", "fixture", String::new())
        .await
        .unwrap();
    assert_eq!(nd.stream("cover").await.unwrap().track.title, "Cover");
    assert!(nd.lyrics_result("cover").await.unwrap().is_some());
    server.abort();
}
