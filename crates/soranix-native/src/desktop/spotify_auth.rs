//! Official Spotify Web API PKCE sign-in, Client ID selection, singleflight token refresh,
//! and in-flight GET coalescing.
//!
//! Uses Authorization Code with PKCE only: never asks for, stores, logs, or sends a Client Secret.
use super::{
    catalog::{self, SpotifyAuth, Token},
    limit,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, OnceLock,
    },
    time::{Duration, Instant},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use url::Url;

pub(super) const REDIRECT: &str = "http://127.0.0.1:8888/";
pub(super) const LIBRESPOT_CLIENT_ID: &str = "65b708073fc0480ea92a077233ca87bd";
pub(super) const LIBRESPOT_REDIRECT: &str = "http://127.0.0.1:8888/login";
/// The last two are for what comes later (the place in a podcast, covers of playlists): asking for
/// them later would make everyone sign in again.
pub(super) const SP_SCOPES: &str = "streaming user-library-read user-read-recently-played user-top-read playlist-read-private playlist-read-collaborative user-follow-read user-read-private playlist-modify-private user-read-playback-state user-modify-playback-state user-read-currently-playing playlist-modify-public user-library-modify user-follow-modify user-read-playback-position ugc-image-upload";
/// The shared app only links the player; what it may do stays as it is.
pub(super) const SP_LIBRESPOT_SCOPES: &str = "streaming user-library-read user-read-recently-played user-top-read playlist-read-private playlist-read-collaborative user-follow-read user-read-private playlist-modify-private user-read-playback-state user-modify-playback-state user-read-currently-playing playlist-modify-public user-library-modify user-follow-modify";

const EXPIRED: &str = "Your sign-in has expired. Please sign in again.";

/// Checks at compile time that an embedded Spotify Client ID is exactly 32 ASCII hex characters.
pub(super) const fn validate_client_id(raw: Option<&'static str>) -> Option<&'static str> {
    let Some(s) = raw else {
        return None;
    };
    let bytes = s.as_bytes();
    if bytes.len() != 32 {
        return None;
    }
    let mut i = 0;
    while i < 32 {
        if !bytes[i].is_ascii_hexdigit() {
            return None;
        }
        i += 1;
    }
    Some(s)
}

/// Optional Spotify Client ID provided at build time via `SORANIX_SPOTIFY_CLIENT_ID`.
pub(super) const BUILTIN_SPOTIFY_CLIENT_ID: Option<&'static str> =
    validate_client_id(option_env!("SORANIX_SPOTIFY_CLIENT_ID"));

pub(super) fn is_valid_client_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClientIdKind {
    User,
    BuiltIn,
    Shared,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SpotifyApp {
    pub client_id: String,
    pub redirect_uri: &'static str,
    pub scopes: &'static str,
    pub kind: ClientIdKind,
}

pub(super) fn shared_spotify_app() -> SpotifyApp {
    SpotifyApp {
        client_id: LIBRESPOT_CLIENT_ID.to_owned(),
        redirect_uri: LIBRESPOT_REDIRECT,
        scopes: SP_LIBRESPOT_SCOPES,
        kind: ClientIdKind::Shared,
    }
}

/// Picks the Spotify Client ID in this order:
/// 1. the one the user signs in with ("Use my own Developer Client ID"),
/// 2. the one the program was built with (unless Spotify refused it for this user),
/// 3. the shared one.
#[cfg(any(not(windows), test))]
pub(super) fn resolve_spotify_app(
    user_setting: &str,
    builtin: Option<&str>,
    refused_builtin: &str,
) -> SpotifyApp {
    let user = user_setting.trim();
    if is_valid_client_id(user) {
        return SpotifyApp {
            client_id: user.to_owned(),
            redirect_uri: REDIRECT,
            scopes: SP_SCOPES,
            kind: ClientIdKind::User,
        };
    }
    if let Some(id) = builtin.map(str::trim).filter(|id| is_valid_client_id(id)) {
        if !refused_builtin.trim().eq_ignore_ascii_case(id) {
            return SpotifyApp {
                client_id: id.to_owned(),
                redirect_uri: REDIRECT,
                scopes: SP_SCOPES,
                kind: ClientIdKind::BuiltIn,
            };
        }
    }
    shared_spotify_app()
}

#[derive(Clone, Debug)]
pub(super) struct SpotifyEndpoints {
    pub authorize: String,
    pub token: String,
    pub api_base: String,
}

impl SpotifyEndpoints {
    pub fn production() -> Self {
        Self {
            authorize: "https://accounts.spotify.com/authorize".into(),
            token: "https://accounts.spotify.com/api/token".into(),
            api_base: "https://api.spotify.com/v1".into(),
        }
    }

    #[cfg(test)]
    pub fn local(base: &str) -> Self {
        let base = base.trim_end_matches('/');
        Self {
            authorize: format!("{base}/authorize"),
            token: format!("{base}/api/token"),
            api_base: format!("{base}/v1"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AuthFailure {
    /// Spotify rejected this app for the account (403 on `/v1/me` or `/api/token`, or
    /// `unauthorized_client` / `invalid_client`).
    RefusedByApp(&'static str),
    /// User cancelled, timed out, rate limited, network failed, etc. Never falls back.
    Other(&'static str),
}

impl AuthFailure {
    pub fn message(self) -> &'static str {
        match self {
            Self::RefusedByApp(msg) | Self::Other(msg) => msg,
        }
    }
}

pub(super) struct SignInOutcome {
    pub token: Token,
    pub account_id: Option<String>,
    pub account_name: Option<String>,
    pub product: Option<String>,
}

pub(super) struct Pkce {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

pub(super) fn new_pkce() -> Pkce {
    let verifier = B64.encode(rand::random::<[u8; 32]>());
    let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
    let state = B64.encode(rand::random::<[u8; 32]>());
    Pkce {
        verifier,
        challenge,
        state,
    }
}

pub(super) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(super) fn valid_pkce(verifier: &str, challenge: &str) -> bool {
    let ok = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~'))
    };
    if verifier.len() != 43 || !ok(verifier) {
        return false;
    }
    let expected = B64.encode(Sha256::digest(verifier.as_bytes()));
    constant_time_eq(challenge.as_bytes(), expected.as_bytes())
}

pub(super) fn build_authorize_url(
    endpoints: &SpotifyEndpoints,
    client_id: &str,
    redirect_uri: &str,
    scopes: &str,
    pkce: &Pkce,
    show_dialog: bool,
) -> Url {
    let mut url = Url::parse(&endpoints.authorize)
        .unwrap_or_else(|_| Url::parse("https://accounts.spotify.com/authorize").unwrap());
    {
        let mut qp = url.query_pairs_mut();
        qp.extend_pairs([
            ("client_id", client_id),
            ("response_type", "code"),
            ("redirect_uri", redirect_uri),
            ("state", &pkce.state),
            ("scope", scopes),
            ("code_challenge_method", "S256"),
            ("code_challenge", &pkce.challenge),
        ]);
        if show_dialog {
            qp.append_pair("show_dialog", "true");
        }
    }
    url
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum CallbackAction {
    /// Request path is unrelated (for example `/favicon.ico`): reply 404 and keep listening.
    NotFound,
    /// Callback path matched, but `state` is missing or wrong: reply 400 and abort sign-in.
    BadState,
    /// Valid `state` and non-empty authorization code.
    Code(String),
    /// Valid `state` and an OAuth error from Spotify.
    OAuthError(AuthFailure),
}

pub(super) fn parse_callback(
    request_line: &str,
    expected_state: &str,
    expected_path: &str,
    bound_port: u16,
) -> CallbackAction {
    let Some(target) = request_line
        .strip_prefix("GET ")
        .and_then(|rest| rest.split_whitespace().next())
    else {
        return CallbackAction::NotFound;
    };
    let Ok(u) = Url::parse(&format!("http://127.0.0.1:{bound_port}{target}")) else {
        return CallbackAction::NotFound;
    };
    if u.path() != expected_path {
        return CallbackAction::NotFound;
    }
    let got_state = u
        .query_pairs()
        .find(|(k, _)| k == "state")
        .map(|(_, v)| v.into_owned());
    let state_ok = !expected_state.is_empty()
        && got_state
            .as_deref()
            .is_some_and(|s| constant_time_eq(s.as_bytes(), expected_state.as_bytes()));
    if !state_ok {
        return CallbackAction::BadState;
    }
    if let Some((_, err)) = u.query_pairs().find(|(k, _)| k == "error") {
        return CallbackAction::OAuthError(match err.as_ref() {
            "access_denied" => AuthFailure::Other("Spotify sign-in was cancelled."),
            "unauthorized_client" | "invalid_client" => {
                AuthFailure::RefusedByApp("Spotify refused this app for your account.")
            }
            _ => AuthFailure::Other("Spotify sign-in failed."),
        });
    }
    match u
        .query_pairs()
        .find(|(k, v)| k == "code" && !v.is_empty())
        .map(|(_, v)| v.into_owned())
    {
        Some(code) => CallbackAction::Code(code),
        None => CallbackAction::OAuthError(AuthFailure::Other("Spotify sign-in cancelled")),
    }
}

/// Immediately wakes a waiting loopback OAuth listener when the user cancels sign-in.
pub(super) struct CancelSignal {
    tx: tokio::sync::watch::Sender<bool>,
}

impl CancelSignal {
    pub fn new() -> Arc<Self> {
        let (tx, _) = tokio::sync::watch::channel(false);
        Arc::new(Self { tx })
    }

    pub fn cancel(&self) {
        let _ = self.tx.send(true);
    }

    pub async fn cancelled(&self) {
        let mut rx = self.tx.subscribe();
        loop {
            if *rx.borrow() {
                return;
            }
            if rx.changed().await.is_err() {
                return;
            }
        }
    }
}

/// Exchanges a PKCE authorization code or refresh token at `token_url` without a Client Secret.
pub(super) async fn exchange_token_at(
    token_url: &str,
    client_id: String,
    form: &[(&str, &str)],
    previous_refresh: &str,
) -> std::result::Result<Token, AuthFailure> {
    let resp = catalog::client()
        .map_err(AuthFailure::Other)?
        .post(token_url)
        .form(form)
        .send()
        .await
        .map_err(|_| AuthFailure::Other("Unable to contact the music service"))?;
    let status = resp.status().as_u16();
    match status {
        200 => {
            let bytes = catalog::read_bounded(resp, 4 * 1024 * 1024)
                .await
                .ok_or(AuthFailure::Other("Incomplete reply"))?;
            let v: Value = serde_json::from_slice(&bytes)
                .map_err(|_| AuthFailure::Other("Unexpected response from the service"))?;
            let access = v["access_token"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or(AuthFailure::Other("Sign-in failed"))?;
            let refresh = v["refresh_token"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(previous_refresh);
            let expires_in = v["expires_in"].as_u64().unwrap_or(3600).min(86400);
            Ok(Token::new_oauth(
                access.into(),
                client_id,
                refresh.into(),
                expires_in,
            ))
        }
        403 => Err(AuthFailure::RefusedByApp(
            "Spotify refused this app for your account.",
        )),
        400 => {
            // Inspect only the standard OAuth `error` code; never log or surface raw bodies.
            let err_code = catalog::read_bounded(resp, 64 * 1024)
                .await
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .and_then(|v| v["error"].as_str().map(str::to_owned));
            match err_code.as_deref() {
                Some("invalid_client" | "unauthorized_client") => Err(AuthFailure::RefusedByApp(
                    "Spotify refused this app for your account.",
                )),
                Some("invalid_grant") => Err(AuthFailure::Other(
                    EXPIRED,
                )),
                _ => Err(AuthFailure::Other("Spotify sign-in failed.")),
            }
        }
        401 => Err(AuthFailure::Other(
            EXPIRED,
        )),
        429 => Err(AuthFailure::Other(limit::LIMITED)),
        _ => Err(AuthFailure::Other(
            "The music service could not complete the request",
        )),
    }
}

/// Accepts one OAuth callback on `127.0.0.1`, verifies `Host`, `state`, and PKCE, drops the
/// socket and listener before calling `/api/token`, and exchanges the code for a `Token`.
pub(super) async fn authorize_with(
    listener: std::net::TcpListener,
    client_id: String,
    redirect_uri: &str,
    pkce: Pkce,
    next: Option<&str>,
    endpoints: &SpotifyEndpoints,
    cancel: Arc<CancelSignal>,
) -> std::result::Result<Token, AuthFailure> {
    if !valid_pkce(&pkce.verifier, &pkce.challenge) {
        return Err(AuthFailure::Other("Spotify sign-in failed."));
    }
    let _ = listener.set_nonblocking(true);
    let bound_port = listener
        .local_addr()
        .map_err(|_| AuthFailure::Other("Unable to start Spotify sign-in"))?
        .port();
    let expected_host = format!("host: 127.0.0.1:{bound_port}");
    let expected_path = Url::parse(redirect_uri)
        .ok()
        .map(|u| u.path().to_owned())
        .unwrap_or_else(|| "/".into());
    let server = tokio::net::TcpListener::from_std(listener)
        .map_err(|_| AuthFailure::Other("Unable to start Spotify sign-in"))?;

    loop {
        let accepted = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                drop(server);
                return Err(AuthFailure::Other("Spotify sign-in was cancelled."));
            }
            res = server.accept() => res,
        };
        let (mut socket, _) =
            accepted.map_err(|_| AuthFailure::Other("Unable to receive Spotify reply"))?;
        let mut buf = [0u8; 8192];
        let mut n = 0usize;
        let read_req = async {
            while n < buf.len() {
                let count = socket.read(&mut buf[n..]).await.ok()?;
                if count == 0 {
                    return None;
                }
                n += count;
                if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            std::str::from_utf8(&buf[..n]).ok().map(str::to_owned)
        };
        let Ok(Some(text)) = tokio::time::timeout(Duration::from_secs(2), read_req).await else {
            drop(socket);
            continue;
        };
        if !text
            .lines()
            .any(|l| l.trim().eq_ignore_ascii_case(&expected_host))
        {
            let _ = socket
                .write_all(
                    b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                )
                .await;
            drop(socket);
            continue;
        }
        let first_line = text.lines().next().unwrap_or("");
        match parse_callback(first_line, &pkce.state, &expected_path, bound_port) {
            CallbackAction::NotFound => {
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
                    )
                    .await;
                drop(socket);
                continue;
            }
            CallbackAction::BadState => {
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nSpotify sign-in failed: invalid state.",
                    )
                    .await;
                drop(socket);
                drop(server);
                return Err(AuthFailure::Other("Spotify sign-in failed."));
            }
            CallbackAction::OAuthError(err) => {
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nSpotify sign-in did not finish. You can close this tab and return to Soranix.",
                    )
                    .await;
                drop(socket);
                drop(server);
                return Err(err);
            }
            CallbackAction::Code(code) => {
                let answer = match next {
                    Some(page) => format!(
                        "HTTP/1.1 302 Found\r\nLocation: {page}\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
                    ),
                    None => "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nSigned in to Spotify! You can close this tab and return to Soranix.".into(),
                };
                let _ = socket.write_all(answer.as_bytes()).await;
                drop(socket);
                drop(server);
                return exchange_token_at(
                    &endpoints.token,
                    client_id.clone(),
                    &[
                        ("client_id", &client_id),
                        ("grant_type", "authorization_code"),
                        ("code", &code),
                        ("redirect_uri", redirect_uri),
                        ("code_verifier", &pkce.verifier),
                    ],
                    "",
                )
                .await;
            }
        }
    }
}

/// Calls `GET /v1/me` directly after sign-in to verify app access (catching 403 allowlist
/// refusals), identify the account owner in `limit.rs`, and seed the `/v1/me` cache entry.
pub(super) async fn verify_me(
    tok: &Token,
    endpoints: &SpotifyEndpoints,
    kept: &limit::Answers,
) -> std::result::Result<(Option<String>, Option<String>, Option<String>), AuthFailure> {
    let session = kept.session();
    let me_url = format!("{}/me", endpoints.api_base.trim_end_matches('/'));
    let resp = catalog::client()
        .map_err(AuthFailure::Other)?
        .get(&me_url)
        .bearer_auth(&tok.access)
        .send()
        .await
        .map_err(|_| AuthFailure::Other("Unable to contact the music service"))?;
    match resp.status().as_u16() {
        200 => {
            let bytes = catalog::read_bounded(resp, 4 * 1024 * 1024)
                .await
                .ok_or(AuthFailure::Other("Incomplete reply"))?;
            let v: Value = serde_json::from_slice(&bytes)
                .map_err(|_| AuthFailure::Other("Unexpected response from the service"))?;
            let account_id = v["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let account_name = v["display_name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or(account_id.as_deref())
                .map(str::to_owned);
            let product = v["product"].as_str().map(str::to_owned);
            let mut active_session = Some(session);
            if let Some(id) = account_id.as_deref() {
                active_session = kept.owner_if(id, session);
            }
            if let (Some(k), Some(active)) = (limit::key(&me_url, &[]), active_session) {
                kept.put_if(&k, &v, active);
            }
            Ok((account_id, account_name, product))
        }
        403 => Err(AuthFailure::RefusedByApp(
            "Spotify refused this app for your account.",
        )),
        401 => Err(AuthFailure::Other(
            EXPIRED,
        )),
        429 => {
            let catalog::Refusal { after, quota } = catalog::Refusal::read(resp).await;
            kept.refused(tok.app_id(), &limit::kind(&me_url), after, quota);
            Err(AuthFailure::Other(limit::LIMITED))
        }
        _ => Err(AuthFailure::Other(
            "The music service could not complete the request",
        )),
    }
}

/// Whether the player's lasting sign-in may belong to someone else than who signed in now.
pub(super) fn another_account(before: &Option<String>, now: &Option<String>) -> bool {
    before.is_none() || before != now
}

/// Runs the full loopback PKCE callback, token exchange, and `/v1/me` verification.
#[allow(clippy::too_many_arguments)]
pub(super) async fn complete_oauth_sign_in(
    listener: std::net::TcpListener,
    sp_app: &SpotifyApp,
    redirect_uri: &str,
    pkce: Pkce,
    next: Option<&str>,
    endpoints: &SpotifyEndpoints,
    cancel: Arc<CancelSignal>,
    timeout: Duration,
    kept: &limit::Answers,
) -> std::result::Result<SignInOutcome, AuthFailure> {
    let tok = tokio::time::timeout(
        timeout,
        authorize_with(
            listener,
            sp_app.client_id.clone(),
            redirect_uri,
            pkce,
            next,
            endpoints,
            cancel,
        ),
    )
    .await
    .unwrap_or(Err(AuthFailure::Other("Spotify sign-in timed out")))?;

    // (until Spotify says who this is, nothing kept is taken for theirs)
    kept.new_sign_in();
    match verify_me(&tok, endpoints, kept).await {
        Ok((account_id, account_name, product)) => Ok(SignInOutcome {
            token: tok,
            account_id,
            account_name,
            product,
        }),
        // The sign-in itself worked. A wait or a hiccup right after it doesn't throw it away;
        // the name follows with the library.
        Err(AuthFailure::Other(why)) if sp_app.kind != ClientIdKind::BuiltIn && why != EXPIRED => {
            Ok(SignInOutcome {
                token: tok,
                account_id: None,
                account_name: None,
                product: None,
            })
        }
        Err(e) => Err(e),
    }
}

/// Serializes PKCE token refreshes so rotating refresh tokens are never sent twice concurrently.
#[derive(Default)]
pub(super) struct RefreshGate {
    generation: AtomicU64,
    inner: tokio::sync::Mutex<HashMap<(u64, String, String), Token>>,
}

impl RefreshGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn global() -> &'static Self {
        static GATE: OnceLock<RefreshGate> = OnceLock::new();
        GATE.get_or_init(RefreshGate::new)
    }

    pub fn epoch(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Invalidates cached renewals on disconnect or new sign-in without blocking the UI thread.
    pub fn clear(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut map) = self.inner.try_lock() {
            map.clear();
        }
    }

    pub async fn refresh_oauth(
        &self,
        client_id: &str,
        refresh_token: &str,
        token_url: &str,
        persist: &(dyn Fn(&Token) + Send + Sync),
    ) -> std::result::Result<Token, &'static str> {
        let epoch = self.generation.load(Ordering::SeqCst);
        let mut map = self.inner.lock().await;
        map.retain(|(g, _, _), _| *g == epoch);

        let key = (epoch, client_id.to_owned(), refresh_token.to_owned());
        let mut active_refresh = refresh_token.to_owned();
        if let Some(cached) = map.get(&key) {
            if Instant::now() < cached.until {
                return Ok(cached.clone());
            }
            // If an older caller comes back after the cached renewal also expired, roll forward
            // using the latest rotated refresh token instead of reusing the spent one.
            if let SpotifyAuth::OAuth { refresh, .. } = &cached.auth {
                if !refresh.is_empty() {
                    active_refresh = refresh.clone();
                }
            }
        }

        let next = exchange_token_at(
            token_url,
            client_id.to_owned(),
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", active_refresh.as_str()),
                ("client_id", client_id),
            ],
            &active_refresh,
        )
        .await
        .map_err(AuthFailure::message)?;

        // If the user disconnected or started a new sign-in while this refresh was in flight,
        // never persist or cache the stale session.
        if self.generation.load(Ordering::SeqCst) != epoch {
            return Err(EXPIRED);
        }
        persist(&next);
        if map.len() >= 16 {
            map.clear();
        }
        map.insert(key, next.clone());
        Ok(next)
    }
}

pub(super) type GetOutcome = std::result::Result<(Value, Option<Token>), &'static str>;

/// Coalesces concurrent identical `GET` requests so overlapping callers share one HTTP call.
#[derive(Default)]
pub(super) struct InFlightGets {
    pending: std::sync::Mutex<
        HashMap<(String, String), tokio::sync::watch::Receiver<Option<GetOutcome>>>,
    >,
}

impl InFlightGets {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn global() -> &'static Self {
        static IN_FLIGHT: OnceLock<InFlightGets> = OnceLock::new();
        IN_FLIGHT.get_or_init(InFlightGets::new)
    }

    pub async fn run<Fut>(&self, app_id: &str, key: &str, fut: Fut) -> GetOutcome
    where
        Fut: std::future::Future<Output = GetOutcome>,
    {
        enum Role {
            Follow(tokio::sync::watch::Receiver<Option<GetOutcome>>),
            Lead(tokio::sync::watch::Sender<Option<GetOutcome>>),
        }
        struct Cleanup<'a> {
            pending: &'a std::sync::Mutex<
                HashMap<(String, String), tokio::sync::watch::Receiver<Option<GetOutcome>>>,
            >,
            key: (String, String),
        }
        impl Drop for Cleanup<'_> {
            fn drop(&mut self) {
                self.pending.lock().unwrap().remove(&self.key);
            }
        }

        let k = (app_id.to_owned(), key.to_owned());
        loop {
            let role = {
                let mut map = self.pending.lock().unwrap();
                if let Some(rx) = map.get(&k) {
                    Role::Follow(rx.clone())
                } else {
                    let (tx, rx) = tokio::sync::watch::channel(None);
                    map.insert(k.clone(), rx);
                    Role::Lead(tx)
                }
            };
            match role {
                Role::Lead(tx) => {
                    let guard = Cleanup {
                        pending: &self.pending,
                        key: k,
                    };
                    let res = fut.await;
                    drop(guard);
                    let _ = tx.send(Some(res.clone()));
                    return res;
                }
                Role::Follow(mut rx) => loop {
                    if let Some(res) = rx.borrow().clone() {
                        return res;
                    }
                    if rx.changed().await.is_err() {
                        break;
                    }
                },
            }
        }
    }
}

/// Removes token- or secret-looking material before an upstream error is logged or shown.
pub(super) fn sanitize_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    for bad in [
        "bearer ",
        "access_token",
        "refresh_token",
        "sp_dc=",
        "authorization:",
    ] {
        if lower.contains(bad) {
            return "Spotify playback session failed".into();
        }
    }
    let mut out = Vec::new();
    for word in raw.split_whitespace() {
        let trimmed = word.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | '(' | ')' | '{' | '}'));
        let looks_like_token = (trimmed.starts_with("BQ") || trimmed.starts_with("AQ"))
            && trimmed.len() >= 24
            && trimmed
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
        let looks_like_long_secret = trimmed.len() >= 48
            && trimmed
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'+' | b'/' | b'='));
        if looks_like_token || looks_like_long_secret {
            out.push("[redacted]");
        } else {
            out.push(word);
        }
    }
    let clean = out.join(" ");
    if clean.is_empty() {
        "Spotify playback session failed".into()
    } else {
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::super::{queue::Track, spotify, vault};
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use tokio::net::{TcpListener, TcpStream};

    // ---- Pretend Spotify server on 127.0.0.1 (never touches real Spotify) ----

    #[derive(Clone, Debug)]
    struct RecordedReq {
        path: String,
        query: String,
        /// Method and body, for those that change something.
        change: Option<(String, String)>,
    }

    #[derive(Default)]
    struct PretendState {
        requests: Vec<RecordedReq>,
        expected_challenges: HashMap<String, String>,
        valid_refresh_tokens: HashSet<String>,
        spent_refresh_tokens: HashSet<String>,
        invalid_grant_count: usize,
        secret_seen: bool,
        refresh_seq: usize,
        token_delay: Duration,
        refuse_me_for_client: Option<String>,
        refuse_token_for_client: Option<String>,
        access_to_client: HashMap<String, String>,
        valid_access_tokens: HashSet<String>,
        /// Remaining 429 responses to emit on GET/PUT `/v1/` before succeeding: `(retry_after, body)`.
        rate_limits: std::collections::VecDeque<(Option<u64>, String)>,
        /// Playlist IDs that return 403 on `/v1/playlists/{id}/items` (non-owned Personal Tier).
        forbidden_playlists: HashSet<String>,
        api_delays: HashMap<String, Duration>,
        me_by_token: HashMap<String, Value>,
        tracks_by_token: HashMap<String, Value>,
    }

    struct PretendSpotify {
        base_url: String,
        state: Arc<Mutex<PretendState>>,
        _task: tokio::task::JoinHandle<()>,
    }

    impl PretendSpotify {
        async fn start(state: PretendState) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let shared = Arc::new(Mutex::new(state));
            let loop_state = shared.clone();
            let task = tokio::spawn(async move {
                while let Ok((mut stream, _)) = listener.accept().await {
                    let st = loop_state.clone();
                    tokio::spawn(async move {
                        handle_pretend_conn(&mut stream, st).await;
                    });
                }
            });
            Self {
                base_url: format!("http://127.0.0.1:{port}"),
                state: shared,
                _task: task,
            }
        }

        fn endpoints(&self) -> SpotifyEndpoints {
            SpotifyEndpoints::local(&self.base_url)
        }

        fn count_path(&self, path: &str) -> usize {
            self.state
                .lock()
                .unwrap()
                .requests
                .iter()
                .filter(|r| r.path == path)
                .count()
        }

        fn count_prefix(&self, prefix: &str) -> usize {
            self.state
                .lock()
                .unwrap()
                .requests
                .iter()
                .filter(|r| r.path.starts_with(prefix))
                .count()
        }

        fn requests(&self) -> Vec<RecordedReq> {
            self.state.lock().unwrap().requests.clone()
        }
    }

    impl Drop for PretendSpotify {
        fn drop(&mut self) {
            self._task.abort();
        }
    }

    async fn read_http_request(stream: &mut TcpStream) -> Option<(String, String, Vec<(String, String)>, String)> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        let header_end = loop {
            let n = stream.read(&mut chunk).await.ok()?;
            if n == 0 {
                return None;
            }
            buf.extend_from_slice(&chunk[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
            if buf.len() > 65536 {
                return None;
            }
        };
        let head = std::str::from_utf8(&buf[..header_end]).ok()?.to_owned();
        let mut lines = head.lines();
        let first = lines.next()?;
        let mut parts = first.split_whitespace();
        let method = parts.next()?.to_owned();
        let target = parts.next()?.to_owned();
        let mut headers = Vec::new();
        let mut content_len = 0usize;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                let k_low = k.trim().to_ascii_lowercase();
                let v_trim = v.trim().to_owned();
                if k_low == "content-length" {
                    content_len = v_trim.parse().unwrap_or(0);
                }
                headers.push((k_low, v_trim));
            }
        }
        let mut body = buf[header_end..].to_vec();
        while body.len() < content_len {
            let n = stream.read(&mut chunk).await.ok()?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..n]);
        }
        body.truncate(content_len);
        let body_str = String::from_utf8_lossy(&body).into_owned();
        Some((method, target, headers, body_str))
    }

    async fn write_http_response(
        stream: &mut TcpStream,
        status: u16,
        content_type: &str,
        extra_headers: &[(&str, String)],
        body: &str,
    ) {
        let reason = match status {
            200 => "OK",
            204 => "No Content",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            429 => "Too Many Requests",
            _ => "Error",
        };
        let mut out = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        for (k, v) in extra_headers {
            out.push_str(&format!("{k}: {v}\r\n"));
        }
        out.push_str("\r\n");
        out.push_str(body);
        let _ = stream.write_all(out.as_bytes()).await;
        let _ = stream.shutdown().await;
    }

    fn parse_form(body: &str) -> HashMap<String, String> {
        Url::parse(&format!("http://127.0.0.1/?{body}"))
            .map(|u| {
                u.query_pairs()
                    .map(|(k, v)| (k.into_owned(), v.into_owned()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn fake_track_json(id: &str, name: &str) -> Value {
        json!({
            "id": id,
            "uri": format!("spotify:track:{id}"),
            "name": name,
            "duration_ms": 180000,
            "artists": [{"id": "1111111111111111111111", "name": "Demo Artist"}],
            "album": {
                "id": "2222222222222222222222",
                "name": "Demo Album",
                "images": []
            }
        })
    }

    fn embed_html(kind: &str, id: &str, track_count: usize) -> String {
        let tracks: Vec<Value> = (0..track_count)
            .map(|i| {
                let tid = format!("333333333333333333{:04}", i);
                json!({
                    "uri": format!("spotify:track:{tid}"),
                    "title": format!("Track {i}"),
                    "subtitle": "Demo Artist",
                    "duration": 180000
                })
            })
            .collect();
        let entity = json!({
            "uri": format!("spotify:{kind}:{id}"),
            "name": format!("Public {kind}"),
            "subtitle": "Demo Artist",
            "trackList": tracks
        });
        let next_data = json!({
            "props": { "pageProps": { "state": { "data": { "entity": entity } } } }
        });
        format!(
            "<html><script id=\"__NEXT_DATA__\" type=\"application/json\">{next_data}</script></html>"
        )
    }

    /// What the pretend server says to a request for a token.
    fn token_answer(st: &mut PretendState, form: &HashMap<String, String>) -> (u16, String) {
        let no = |why: &str| (400, json!({ "error": why }).to_string());
        let of = |name: &str| form.get(name).cloned().unwrap_or_default();
        let client_id = of("client_id");
        if st.refuse_token_for_client.as_deref() == Some(client_id.as_str()) {
            return no("unauthorized_client");
        }
        let name = match of("grant_type").as_str() {
            "authorization_code" => {
                let known = st.expected_challenges.get(&of("code"));
                if !known.is_some_and(|ch| valid_pkce(&of("code_verifier"), ch)) {
                    return no("invalid_grant");
                }
                ["acc", "rt"]
            }
            "refresh_token" => {
                let old = of("refresh_token");
                if st.spent_refresh_tokens.contains(&old) || !st.valid_refresh_tokens.remove(&old) {
                    st.invalid_grant_count += 1;
                    return no("invalid_grant");
                }
                st.spent_refresh_tokens.insert(old);
                ["acc-refreshed", "rt-rotated"]
            }
            _ => return no("unsupported_grant_type"),
        };
        st.refresh_seq += 1;
        let [access, refresh] = name.map(|n| format!("{n}-{}", st.refresh_seq));
        st.valid_refresh_tokens.insert(refresh.clone());
        st.valid_access_tokens.insert(access.clone());
        st.access_to_client.insert(access.clone(), client_id);
        let said = json!({
            "access_token": access, "token_type": "Bearer", "expires_in": 3600, "refresh_token": refresh
        });
        (200, said.to_string())
    }

    async fn handle_pretend_conn(stream: &mut TcpStream, state: Arc<Mutex<PretendState>>) {
        let Some((method, target, headers, body)) = read_http_request(stream).await else {
            return;
        };
        let (path, query) = match target.split_once('?') {
            Some((p, q)) => (p.to_owned(), q.to_owned()),
            None => (target.clone(), String::new()),
        };
        let token_delay = {
            let mut st = state.lock().unwrap();
            st.requests.push(RecordedReq {
                path: path.clone(),
                query: query.clone(),
                change: (method != "GET").then(|| (method.clone(), body.clone())),
            });
            if path == "/api/token" {
                st.token_delay
            } else {
                Duration::ZERO
            }
        };
        if !token_delay.is_zero() {
            tokio::time::sleep(token_delay).await;
        }

        if method == "POST" && path == "/api/token" {
            let form = parse_form(&body);
            let secret_key = ["client", "_", "secret"].concat();
            if form.contains_key(&secret_key) {
                state.lock().unwrap().secret_seen = true;
                write_http_response(
                    stream,
                    400,
                    "application/json",
                    &[],
                    r#"{"error":"invalid_request"}"#,
                )
                .await;
                return;
            }
            let (status, answer) = token_answer(&mut state.lock().unwrap(), &form);
            write_http_response(stream, status, "application/json", &[], &answer).await;
            return;
        }

        // Public embed pages (no auth required)
        if let Some(rest) = path.strip_prefix("/embed/") {
            if let Some((kind, id)) = rest.split_once('/') {
                let html = embed_html(kind, id, 12);
                write_http_response(stream, 200, "text/html", &[], &html).await;
                return;
            }
        }

        // Web API `/v1/*` endpoints
        let bearer = headers
            .iter()
            .find(|(k, _)| k == "authorization")
            .and_then(|(_, v)| v.strip_prefix("Bearer "))
            .unwrap_or("")
            .to_owned();
        let api_delay = state
            .lock()
            .unwrap()
            .api_delays
            .get(&bearer)
            .copied()
            .unwrap_or(Duration::ZERO);
        if !api_delay.is_zero() {
            tokio::time::sleep(api_delay).await;
        }
        let refused = {
            let mut st = state.lock().unwrap();
            if !st.valid_access_tokens.contains(&bearer) {
                Some((401, None, r#"{"error":{"status":401,"message":"expired"}}"#.to_owned()))
            } else if let Some((retry_after, body)) = st.rate_limits.pop_front() {
                Some((429, retry_after, body))
            } else {
                let app = st.access_to_client.get(&bearer);
                (path == "/v1/me" && app.is_some() && app == st.refuse_me_for_client.as_ref()).then(|| {
                    let said = r#"{"error":{"status":403,"message":"User not registered in the Developer Dashboard"}}"#;
                    (403, None, said.to_owned())
                })
            }
        };
        if let Some((status, retry_after, body)) = refused {
            let wait: Vec<_> = retry_after.map(|s| ("Retry-After", s.to_string())).into_iter().collect();
            write_http_response(stream, status, "application/json", &wait, &body).await;
            return;
        }

        if path == "/v1/me" {
            let custom = state.lock().unwrap().me_by_token.get(&bearer).cloned();
            let body = custom
                .unwrap_or_else(|| {
                    json!({
                        "id": "demo_user_1",
                        "display_name": "Demo User",
                        "product": "premium"
                    })
                })
                .to_string();
            write_http_response(stream, 200, "application/json", &[], &body).await;
            return;
        }
        if path == "/v1/me/playlists" {
            let body = json!({
                "items": [{
                    "id": "4444444444444444444444",
                    "name": "My Playlist",
                    "owner": {"id": "demo_user_1", "display_name": "Demo User"},
                    "collaborative": false,
                    "images": []
                }],
                "next": null
            })
            .to_string();
            write_http_response(stream, 200, "application/json", &[], &body).await;
            return;
        }
        if path == "/v1/me/tracks" {
            let custom = state.lock().unwrap().tracks_by_token.get(&bearer).cloned();
            let body = custom
                .unwrap_or_else(|| {
                    json!({
                        "items": [{
                            "track": fake_track_json("5555555555555555555555", "Liked Song"),
                            "added_at": "2026-01-02T00:00:00Z"
                        }],
                        "next": null
                    })
                })
                .to_string();
            write_http_response(stream, 200, "application/json", &[], &body).await;
            return;
        }
        if let Some(rest) = path.strip_prefix("/v1/playlists/") {
            if method == "PUT" && !rest.contains('/') {
                let forbidden = state.lock().unwrap().forbidden_playlists.contains(rest);
                let code = if forbidden { 403 } else { 200 };
                write_http_response(stream, code, "application/json", &[], "{}").await;
                return;
            }
            if let Some(id) = rest.strip_suffix("/items") {
                let forbidden = state.lock().unwrap().forbidden_playlists.contains(id);
                if forbidden {
                    write_http_response(
                        stream,
                        403,
                        "application/json",
                        &[],
                        r#"{"error":{"status":403,"message":"Forbidden"}}"#,
                    )
                    .await;
                    return;
                }
                if method == "PUT" {
                    let body = r#"{"snapshot_id":"version-2"}"#;
                    write_http_response(stream, 200, "application/json", &[], body).await;
                    return;
                }
                let items = if id == "4444444444444444444448" {
                    vec![]
                } else {
                    vec![json!({
                        "item": fake_track_json("6666666666666666666666", "Playlist Song"),
                        "added_at": "2025-11-02T00:00:00Z"
                    })]
                };
                let body = json!({
                    "items": items,
                    "next": null
                })
                .to_string();
                write_http_response(stream, 200, "application/json", &[], &body).await;
                return;
            }
        }
        if path == "/v1/search" {
            let body = json!({
                "tracks": {
                    "items": [fake_track_json("7777777777777777777777", "Found Track")],
                    "next": "https://api.spotify.com/v1/search?offset=10"
                },
                "albums": {
                    "items": [
                        {"id": "8888888888888888888888", "name": "Theirs", "images": [],
                         "artists": [{"id": "1111111111111111111112", "name": "Demo Artist"}]},
                        {"id": "8888888888888888888889", "name": "By another of that name", "images": [],
                         "artists": [{"id": "1111111111111111111119", "name": "Demo Artist"}]}
                    ],
                    "next": null
                }
            })
            .to_string();
            write_http_response(stream, 200, "application/json", &[], &body).await;
            return;
        }
        if path.starts_with("/v1/artists/") && path.ends_with("/albums") {
            let body = json!({
                "items": [{
                    "id": "8888888888888888888888",
                    "name": "Artist Album",
                    "artists": [{"name": "Demo Artist"}],
                    "release_date": "2026-01-01",
                    "images": []
                }],
                "next": null
            })
            .to_string();
            write_http_response(stream, 200, "application/json", &[], &body).await;
            return;
        }
        if path.starts_with("/v1/albums/") && path.ends_with("/tracks") {
            let body = json!({
                "items": [fake_track_json("9999999999999999999999", "Album Track")],
                "next": null
            })
            .to_string();
            write_http_response(stream, 200, "application/json", &[], &body).await;
            return;
        }
        if path == "/v1/playlists/mine/images" {
            let jpeg = headers.iter().any(|(k, v)| k == "content-type" && v == "image/jpeg");
            write_http_response(stream, if jpeg { 202 } else { 400 }, "application/json", &[], "").await;
            return;
        }
        if path == "/v1/me/library" {
            // (as Spotify does)
            if !headers.iter().any(|(k, _)| k == "content-length") {
                write_http_response(stream, 411, "text/html", &[], "Length Required").await;
                return;
            }
            write_http_response(stream, 200, "application/json", &[], "{}").await;
            return;
        }
        write_http_response(stream, 404, "application/json", &[], "{}").await;
    }

    async fn send_loopback_get(port: u16, target: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let req = format!(
            "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out).await;
        out
    }

    // ---- 1. Client ID priority & compile-time validation ----

    #[test]
    fn client_id_priority_and_compile_time_validation() {
        const VALID_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        const VALID_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        assert_eq!(validate_client_id(Some(VALID_A)), Some(VALID_A));
        assert_eq!(validate_client_id(Some("short")), None);
        assert_eq!(validate_client_id(Some("gggggggggggggggggggggggggggggggg")), None);
        assert_eq!(
            validate_client_id(Some(" aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")),
            None
        );
        assert_eq!(validate_client_id(None), None);

        // Priority 1: valid user setting wins over built-in and shared.
        let app = resolve_spotify_app(&format!("  {VALID_A}  "), Some(VALID_B), "");
        assert_eq!(app.kind, ClientIdKind::User);
        assert_eq!(app.client_id, VALID_A);
        assert_eq!(app.redirect_uri, REDIRECT);

        // Priority 2: invalid user setting is ignored; built-in wins when not refused.
        let app = resolve_spotify_app("not-a-client-id", Some(VALID_B), "");
        assert_eq!(app.kind, ClientIdKind::BuiltIn);
        assert_eq!(app.client_id, VALID_B);
        assert_eq!(app.redirect_uri, REDIRECT);

        // Refused built-in is skipped (case-insensitive) -> shared fallback.
        let app = resolve_spotify_app("", Some(VALID_B), &VALID_B.to_ascii_uppercase());
        assert_eq!(app.kind, ClientIdKind::Shared);
        assert_eq!(app.client_id, LIBRESPOT_CLIENT_ID);
        assert_eq!(app.redirect_uri, LIBRESPOT_REDIRECT);

        // A newer built-in ID (different from the refused one) retries automatically.
        let app = resolve_spotify_app("", Some(VALID_A), VALID_B);
        assert_eq!(app.kind, ClientIdKind::BuiltIn);
        assert_eq!(app.client_id, VALID_A);

        // Invalid or missing built-in -> shared fallback.
        let app = resolve_spotify_app("", Some("bad"), "");
        assert_eq!(app.kind, ClientIdKind::Shared);
        assert_eq!(app.client_id, LIBRESPOT_CLIENT_ID);
    }

    // ---- 2. Full PKCE sign-in, listener hygiene, and locked vault ----

    #[tokio::test]
    async fn pkce_sign_in_succeeds_closes_listener_and_saves_locked_vault() {
        let pkce = new_pkce();
        assert!(valid_pkce(&pkce.verifier, &pkce.challenge));

        let mut st = PretendState::default();
        st.expected_challenges
            .insert("good-code-1".into(), pkce.challenge.clone());
        let server = PretendSpotify::start(st).await;
        let endpoints = server.endpoints();

        let cb = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let cb_port = cb.local_addr().unwrap().port();
        let redirect_uri = format!("http://127.0.0.1:{cb_port}/");
        let builtin_id = "a".repeat(32);
        let sp_app = SpotifyApp {
            client_id: builtin_id.clone(),
            redirect_uri: REDIRECT,
            scopes: SP_SCOPES,
            kind: ClientIdKind::BuiltIn,
        };

        let auth_url = build_authorize_url(
            &endpoints,
            &sp_app.client_id,
            &redirect_uri,
            sp_app.scopes,
            &pkce,
            false,
        );
        let secret_key = ["client", "_", "secret"].concat();
        assert!(auth_url.as_str().contains("code_challenge_method=S256"));
        assert!(!auth_url.as_str().contains(&secret_key));

        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));
        let cancel = CancelSignal::new();
        let state_param = pkce.state.clone();

        let browser = tokio::spawn(async move {
            // Unrelated path gets 404 and does not abort the listener.
            let r404 = send_loopback_get(cb_port, "/favicon.ico").await;
            assert!(r404.starts_with("HTTP/1.1 404"), "{r404}");
            // Real callback with matching state gets 200.
            let r200 =
                send_loopback_get(cb_port, &format!("/?code=good-code-1&state={state_param}"))
                    .await;
            assert!(r200.starts_with("HTTP/1.1 200"), "{r200}");
        });

        let outcome = complete_oauth_sign_in(
            cb,
            &sp_app,
            &redirect_uri,
            pkce,
            None,
            &endpoints,
            cancel,
            Duration::from_secs(5),
            &kept,
        )
        .await
        .unwrap();
        browser.await.unwrap();

        assert_eq!(outcome.account_id.as_deref(), Some("demo_user_1"));
        assert_eq!(outcome.account_name.as_deref(), Some("Demo User"));
        assert_eq!(server.count_path("/api/token"), 1);
        assert_eq!(server.count_path("/v1/me"), 1);
        assert!(!server.state.lock().unwrap().secret_seen);
        // Listener must be closed after use.
        assert!(TcpStream::connect(("127.0.0.1", cb_port)).await.is_err());

        // Saving through vault keeps refresh tokens locked on disk on Windows.
        let SpotifyAuth::OAuth { client_id, refresh } = &outcome.token.auth else {
            panic!("expected OAuth token");
        };
        let session_path = tmp.path().join("spotify_premium_session.json");
        let saved = catalog::SavedSpotifyPremiumSession {
            client_id: client_id.clone(),
            refresh_token: refresh.clone(),
            account_name: outcome.account_name.clone(),
            account_id: outcome.account_id.clone(),
        };
        vault::save(&session_path, &saved);
        if vault::is_persistent() {
            let raw = std::fs::read_to_string(&session_path).unwrap();
            assert!(!raw.contains(refresh), "refresh token leaked on disk");
        }
        let loaded: catalog::SavedSpotifyPremiumSession = vault::load(&session_path).unwrap();
        assert_eq!(loaded.refresh_token, *refresh);
        assert_eq!(loaded.account_id.as_deref(), Some("demo_user_1"));
    }

    // ---- 3. Wrong state -> HTTP 400, 0 token calls, listener closed ----

    #[tokio::test]
    async fn wrong_state_returns_400_sends_zero_token_requests_and_closes_listener() {
        let server = PretendSpotify::start(PretendState::default()).await;
        let endpoints = server.endpoints();
        let cb = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let cb_port = cb.local_addr().unwrap().port();
        let redirect_uri = format!("http://127.0.0.1:{cb_port}/");
        let pkce = new_pkce();
        let sp_app = shared_spotify_app();
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));

        let browser = tokio::spawn(async move {
            send_loopback_get(cb_port, "/?code=stolen&state=completely-wrong-state").await
        });

        let res = complete_oauth_sign_in(
            cb,
            &sp_app,
            &redirect_uri,
            pkce,
            None,
            &endpoints,
            CancelSignal::new(),
            Duration::from_secs(5),
            &kept,
        )
        .await;
        let resp = browser.await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 400"), "{resp}");
        assert!(matches!(res, Err(AuthFailure::Other(_))));
        assert_eq!(server.count_path("/api/token"), 0);
        assert!(TcpStream::connect(("127.0.0.1", cb_port)).await.is_err());
    }

    // ---- 4. Refused built-in app -> one-shot fallback; access_denied does NOT fall back ----

    #[tokio::test]
    async fn refused_builtin_falls_back_once_and_access_denied_does_not() {
        let builtin_id = "b".repeat(32);
        let pkce1 = new_pkce();
        let pkce2 = new_pkce();
        let mut st = PretendState::default();
        st.expected_challenges
            .insert("code-builtin".into(), pkce1.challenge.clone());
        st.expected_challenges
            .insert("code-shared".into(), pkce2.challenge.clone());
        st.refuse_me_for_client = Some(builtin_id.clone());
        let server = PretendSpotify::start(st).await;
        let endpoints = server.endpoints();
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));

        // Step A: built-in gets 403 on /v1/me -> RefusedByApp.
        let mut refused_setting = String::new();
        let first_app = resolve_spotify_app("", Some(&builtin_id), &refused_setting);
        assert_eq!(first_app.kind, ClientIdKind::BuiltIn);
        let cb1 = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let p1 = cb1.local_addr().unwrap().port();
        let r1 = format!("http://127.0.0.1:{p1}/");
        let st1 = pkce1.state.clone();
        let b1 = tokio::spawn(async move {
            send_loopback_get(p1, &format!("/?code=code-builtin&state={st1}")).await
        });
        let err = complete_oauth_sign_in(
            cb1,
            &first_app,
            &r1,
            pkce1,
            None,
            &endpoints,
            CancelSignal::new(),
            Duration::from_secs(5),
            &kept,
        )
        .await;
        b1.await.unwrap();
        assert!(matches!(err, Err(AuthFailure::RefusedByApp(_))));

        // Step B: remember refusal -> resolver immediately selects shared fallback once.
        refused_setting = first_app.client_id.clone();
        let fallback_app = resolve_spotify_app("", Some(&builtin_id), &refused_setting);
        assert_eq!(fallback_app.kind, ClientIdKind::Shared);
        let cb2 = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let p2 = cb2.local_addr().unwrap().port();
        let r2 = format!("http://127.0.0.1:{p2}/login");
        let st2 = pkce2.state.clone();
        let b2 = tokio::spawn(async move {
            send_loopback_get(p2, &format!("/login?code=code-shared&state={st2}")).await
        });
        let ok = complete_oauth_sign_in(
            cb2,
            &fallback_app,
            &r2,
            pkce2,
            None,
            &endpoints,
            CancelSignal::new(),
            Duration::from_secs(5),
            &kept,
        )
        .await
        .unwrap();
        b2.await.unwrap();
        assert_eq!(ok.account_id.as_deref(), Some("demo_user_1"));

        // Step C: user cancellation (`access_denied`) must NOT return RefusedByApp.
        let pkce3 = new_pkce();
        let cb3 = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let p3 = cb3.local_addr().unwrap().port();
        let r3 = format!("http://127.0.0.1:{p3}/");
        let st3 = pkce3.state.clone();
        let b3 = tokio::spawn(async move {
            send_loopback_get(p3, &format!("/?error=access_denied&state={st3}")).await
        });
        let cancelled = complete_oauth_sign_in(
            cb3,
            &first_app,
            &r3,
            pkce3,
            None,
            &endpoints,
            CancelSignal::new(),
            Duration::from_secs(5),
            &kept,
        )
        .await;
        b3.await.unwrap();
        assert_eq!(
            cancelled.err(),
            Some(AuthFailure::Other("Spotify sign-in was cancelled."))
        );
        // Step D: `unauthorized_client` on `/api/token` is also classified as RefusedByApp.
        server.state.lock().unwrap().refuse_token_for_client = Some(builtin_id.clone());
        let refused_tok = exchange_token_at(
            &endpoints.token,
            builtin_id.clone(),
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", "rt-unused"),
                ("client_id", &builtin_id),
            ],
            "",
        )
        .await;
        assert!(matches!(refused_tok, Err(AuthFailure::RefusedByApp(_))));
    }

    // ---- 5. Renewed token persists rotated refresh token to vault ----

    #[tokio::test]
    async fn renewed_token_persists_rotated_refresh_token_to_vault() {
        let mut st = PretendState::default();
        st.valid_refresh_tokens.insert("rt-initial".into());
        let server = PretendSpotify::start(st).await;
        let endpoints = server.endpoints();
        let gate = RefreshGate::new();

        let tmp = tempfile::tempdir().unwrap();
        let session_path = tmp.path().join("spotify_premium_session.json");
        let persist_path = session_path.clone();
        let persist = move |t: &Token| {
            if let SpotifyAuth::OAuth { client_id, refresh } = &t.auth {
                let saved = catalog::SavedSpotifyPremiumSession {
                    client_id: client_id.clone(),
                    refresh_token: refresh.clone(),
                    account_name: Some("Demo User".into()),
                    account_id: Some("demo_user_1".into()),
                };
                vault::save(&persist_path, &saved);
            }
        };

        let expired = Token {
            access: "old-access".into(),
            auth: SpotifyAuth::OAuth {
                client_id: "c".repeat(32),
                refresh: "rt-initial".into(),
            },
            until: Instant::now() - Duration::from_secs(10),
        };
        let (active, refreshed) =
            catalog::ensure_active_token_with(&expired, &gate, &endpoints, &persist)
                .await
                .unwrap();
        assert!(refreshed.is_some());
        assert_eq!(active.access, "acc-refreshed-1");
        let loaded: catalog::SavedSpotifyPremiumSession = vault::load(&session_path).unwrap();
        assert_eq!(loaded.refresh_token, "rt-rotated-1");
        assert_eq!(server.count_path("/api/token"), 1);
    }

    // ---- 6. Two concurrent renewals send 1 request, zero invalid_grant ----

    #[tokio::test]
    async fn concurrent_renewals_send_single_token_request_and_never_hit_invalid_grant() {
        let mut st = PretendState::default();
        st.valid_refresh_tokens.insert("rt-once".into());
        st.token_delay = Duration::from_millis(60);
        let server = PretendSpotify::start(st).await;
        let endpoints = server.endpoints();
        let gate = RefreshGate::new();
        let in_flight = InFlightGets::new();
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));
        let session_path = tmp.path().join("spotify_premium_session.json");
        let persist_path = session_path.clone();
        let persist = move |t: &Token| {
            if let SpotifyAuth::OAuth { client_id, refresh } = &t.auth {
                vault::save(
                    &persist_path,
                    &catalog::SavedSpotifyPremiumSession {
                        client_id: client_id.clone(),
                        refresh_token: refresh.clone(),
                        account_name: None,
                        account_id: None,
                    },
                );
            }
        };

        // Case A: two tasks hit 401 simultaneously on different endpoints with the same token.
        let stale_access = Token {
            access: "expired-server-side".into(),
            auth: SpotifyAuth::OAuth {
                client_id: "d".repeat(32),
                refresh: "rt-once".into(),
            },
            until: Instant::now() + Duration::from_secs(600),
        };
        let tracks_url = format!("{}/me/tracks", endpoints.api_base);
        let lists_url = format!("{}/me/playlists", endpoints.api_base);
        let (r1, r2) = tokio::join!(
            catalog::spotify_get_with(
                &stale_access,
                &tracks_url,
                &[],
                &kept,
                &gate,
                &in_flight,
                &endpoints,
                &persist,
            ),
            catalog::spotify_get_with(
                &stale_access,
                &lists_url,
                &[],
                &kept,
                &gate,
                &in_flight,
                &endpoints,
                &persist,
            ),
        );
        let (_, t1) = r1.unwrap();
        let (_, t2) = r2.unwrap();
        assert_eq!(t1.unwrap().access, "acc-refreshed-1");
        assert_eq!(t2.unwrap().access, "acc-refreshed-1");
        assert_eq!(server.count_path("/api/token"), 1);
        assert_eq!(server.state.lock().unwrap().invalid_grant_count, 0);
        let loaded: catalog::SavedSpotifyPremiumSession = vault::load(&session_path).unwrap();
        assert_eq!(loaded.refresh_token, "rt-rotated-1");

        // Case B: two tasks expire locally at the exact same moment with the rotated token.
        let expired2 = Token {
            access: "old-2".into(),
            auth: SpotifyAuth::OAuth {
                client_id: "d".repeat(32),
                refresh: "rt-rotated-1".into(),
            },
            until: Instant::now() - Duration::from_secs(5),
        };
        let (e1, e2) = tokio::join!(
            catalog::ensure_active_token_with(&expired2, &gate, &endpoints, &persist),
            catalog::ensure_active_token_with(&expired2, &gate, &endpoints, &persist),
        );
        assert_eq!(e1.unwrap().0.access, "acc-refreshed-2");
        assert_eq!(e2.unwrap().0.access, "acc-refreshed-2");
        assert_eq!(server.count_path("/api/token"), 2);
        assert_eq!(server.state.lock().unwrap().invalid_grant_count, 0);
        let loaded2: catalog::SavedSpotifyPremiumSession = vault::load(&session_path).unwrap();
        assert_eq!(loaded2.refresh_token, "rt-rotated-2");
    }

    // ---- 7. 429 short wait vs long wait & QUOTA_EXCEEDED ----

    #[tokio::test]
    async fn rate_limit_short_wait_sits_out_and_long_wait_uses_cache_or_fails_fast() {
        let mut st = PretendState::default();
        st.valid_access_tokens.insert("tok-429".into());
        st.rate_limits.push_back((Some(1), "{}".into()));
        let server = PretendSpotify::start(st).await;
        let endpoints = server.endpoints();
        let gate = RefreshGate::new();
        let in_flight = InFlightGets::new();
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));
        let noop = |_: &Token| {};
        let tok = Token {
            access: "tok-429".into(),
            auth: SpotifyAuth::OAuth {
                client_id: "e".repeat(32),
                refresh: String::new(),
            },
            until: Instant::now() + Duration::from_secs(600),
        };

        // Short wait (1s): sat out via limit.rs, succeeds on retry (2 requests total).
        let tracks_url = format!("{}/me/tracks", endpoints.api_base);
        let (val, _) = catalog::spotify_get_with(
            &tok,
            &tracks_url,
            &[],
            &kept,
            &gate,
            &in_flight,
            &endpoints,
            &noop,
        )
        .await
        .unwrap();
        assert!(val["items"].is_array());
        assert_eq!(server.count_path("/v1/me/tracks"), 2);

        // Short wait on spotify_api_send_with (1s): sat out and retried cleanly.
        server
            .state
            .lock()
            .unwrap()
            .rate_limits
            .push_back((Some(1), "{}".into()));
        let lib_url = format!("{}/me/library", endpoints.api_base);
        let (code, _, _) = catalog::spotify_api_send_with(
            &tok,
            reqwest::Method::PUT,
            &lib_url,
            &[("uris", "spotify:track:5555555555555555555555")],
            None,
            &kept,
            &gate,
            &endpoints,
            &noop,
        )
        .await
        .unwrap();
        assert_eq!(code, 200);
        assert_eq!(server.count_path("/v1/me/library"), 2);

        // A playlist's picture goes as a picture, not as JSON.
        let picture = format!("{}/playlists/mine/images", endpoints.api_base);
        let (code, _, _) = catalog::spotify_api_send_with(
            &tok,
            reqwest::Method::PUT,
            &picture,
            &[],
            Some(json!("AQID")),
            &kept,
            &gate,
            &endpoints,
            &noop,
        )
        .await
        .unwrap();
        assert_eq!(code, 202);

        // Long wait (`Retry-After: 3600`): fails fast on uncached endpoint, returns cached on
        // cached endpoint, sends 0 extra requests.
        server
            .state
            .lock()
            .unwrap()
            .rate_limits
            .push_back((Some(3600), r#"{"error":{"status":429,"reason":"QUOTA_EXCEEDED"}}"#.into()));
        let lists_url = format!("{}/me/playlists", endpoints.api_base);
        let t0 = Instant::now();
        let err = catalog::spotify_get_with(
            &tok,
            &lists_url,
            &[],
            &kept,
            &gate,
            &in_flight,
            &endpoints,
            &noop,
        )
        .await;
        assert_eq!(err.err(), Some(limit::LIMITED));
        assert!(t0.elapsed() < Duration::from_millis(500));
        assert_eq!(server.count_path("/v1/me/playlists"), 1);

        // Repeated calls during long wait send 0 extra requests.
        let before = server.requests().len();
        for _ in 0..3 {
            assert_eq!(
                catalog::spotify_get_with(
                    &tok,
                    &lists_url,
                    &[],
                    &kept,
                    &gate,
                    &in_flight,
                    &endpoints,
                    &noop,
                )
                .await
                .err(),
                Some(limit::LIMITED)
            );
        }
        assert_eq!(server.requests().len(), before);
        // The wait is for the playlists. The songs changed (`/me/library` above): asked once.
        let (cached, _) = catalog::spotify_get_with(
            &tok,
            &tracks_url,
            &[],
            &kept,
            &gate,
            &in_flight,
            &endpoints,
            &noop,
        )
        .await
        .unwrap();
        assert!(cached["items"].is_array());
        assert_eq!(server.requests().len(), before + 1);
        // Refused for the songs as well: the kept ones show, however old, and nothing is sent.
        kept.refused(tok.app_id(), "/me/tracks", Some(3600), false);
        kept.edited();
        for _ in 0..3 {
            let (cached, _) = catalog::spotify_get_with(
                &tok,
                &tracks_url,
                &[],
                &kept,
                &gate,
                &in_flight,
                &endpoints,
                &noop,
            )
            .await
            .unwrap();
            assert!(cached["items"].is_array());
        }
        assert_eq!(server.requests().len(), before + 1);

        // QUOTA_EXCEEDED without Retry-After: half an hour for that kind, and it fails fast.
        let tok2 = Token {
            access: "tok-429".into(),
            auth: SpotifyAuth::OAuth {
                client_id: "2".repeat(32),
                refresh: String::new(),
            },
            until: Instant::now() + Duration::from_secs(600),
        };
        server.state.lock().unwrap().rate_limits.push_back((
            None,
            r#"{"error":{"status":429,"reason":"QUOTA_EXCEEDED"}}"#.into(),
        ));
        let t1 = Instant::now();
        let q_err = catalog::spotify_get_with(
            &tok2,
            &lists_url,
            &[],
            &kept,
            &gate,
            &in_flight,
            &endpoints,
            &noop,
        )
        .await;
        assert_eq!(q_err.err(), Some(limit::LIMITED));
        assert!(t1.elapsed() < Duration::from_millis(500));
        assert!((1798..=1800).contains(&kept.left_for(tok2.app_id(), "/me/playlists")));
        assert_eq!(kept.left(tok2.app_id()), 0);
    }

    #[test]
    fn both_apps_ask_for_what_they_need() {
        let has = |all: &str, one: &str| all.split(' ').any(|s| s == one);
        let shared = shared_spotify_app();
        for new in ["user-read-playback-position", "ugc-image-upload"] {
            assert!(has(SP_SCOPES, new), "{new}");
            assert!(!has(shared.scopes, new), "the shared app stays as it was");
        }
        for old in shared.scopes.split(' ') {
            assert!(has(SP_SCOPES, old), "{old}");
        }
        let url = build_authorize_url(
            &SpotifyEndpoints::production(),
            &"a".repeat(32),
            REDIRECT,
            SP_SCOPES,
            &new_pkce(),
            false,
        );
        let asked = url.query_pairs().find(|(k, _)| k == "scope").unwrap().1.into_owned();
        assert_eq!(asked, SP_SCOPES);
    }

    /// Ten different lists at once, when Spotify has enough: those still in the line stay home.
    #[tokio::test]
    async fn a_refusal_stops_those_behind_it_and_never_costs_more() {
        let mut st = PretendState::default();
        st.valid_access_tokens.insert("tok".into());
        for _ in 0..50 {
            st.rate_limits.push_back((Some(3600), "{}".into()));
        }
        let server = PretendSpotify::start(st).await;
        let endpoints = server.endpoints();
        let (gate, in_flight) = (RefreshGate::new(), InFlightGets::new());
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));
        let noop = |_: &Token| {};
        let tok = Token {
            access: "tok".into(),
            auth: SpotifyAuth::OAuth { client_id: "3".repeat(32), refresh: String::new() },
            until: Instant::now() + Duration::from_secs(600),
        };
        let get = |path: String| {
            let (tok, kept, gate, in_flight) = (&tok, &kept, &gate, &in_flight);
            let (endpoints, noop) = (&endpoints, &noop);
            async move {
                let url = format!("{}{path}", endpoints.api_base);
                catalog::spotify_get_with(tok, &url, &[], kept, gate, in_flight, endpoints, noop).await
            }
        };
        let all = futures_util::future::join_all(
            (0..10).map(|n| get(format!("/playlists/44444444444444444444{n:02}/items"))),
        )
        .await;
        assert!(all.iter().all(|r| r.as_ref().err() == Some(&limit::LIMITED)));
        let sent = server.requests().len();
        assert!(sent <= 3, "{sent} of 10 were sent; before, all of them");
        // Clicking through everything else during the wait: one more, and then no more.
        for _ in 0..3 {
            for path in ["/me/tracks", "/me/albums", "/me/playlists", "/me/shows", "/search"] {
                assert_eq!(get(path.into()).await.err(), Some(limit::LIMITED));
            }
        }
        assert_eq!(server.requests().len(), sent + 1);
    }

    #[tokio::test]
    async fn past_the_safe_number_another_way_is_used() {
        let mut st = PretendState::default();
        st.valid_access_tokens.insert("tok".into());
        let server = PretendSpotify::start(st).await;
        let endpoints = server.endpoints();
        let (gate, in_flight) = (RefreshGate::new(), InFlightGets::new());
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));
        let noop = |_: &Token| {};
        let app = "4".repeat(32);
        let tok = Token {
            access: "tok".into(),
            auth: SpotifyAuth::OAuth { client_id: app.clone(), refresh: String::new() },
            until: Instant::now() + Duration::from_secs(600),
        };
        let open = |kind: &str, id: &str| {
            let item = Track {
                service: catalog::SP,
                kind: kind.into(),
                id: id.into(),
                title: "Demo Artist".into(),
                ..Track::empty()
            };
            let (tok, kept, gate, in_flight) = (&tok, &kept, &gate, &in_flight);
            let (endpoints, noop, base) = (&endpoints, &noop, &server.base_url);
            async move {
                spotify::open_item_page_with(
                    Some(tok), &item, None, base, kept, gate, in_flight, endpoints, noop,
                )
                .await
                .unwrap()
            }
        };
        let (known, new) = ("4444444444444444444446", "4444444444444444444447");
        assert_eq!(open("playlist", known).await.0.len(), 1);
        kept.pretend_asked(&app, "/playlists/x/items", 60);
        kept.pretend_asked(&app, "/artists/x/albums", 20);
        kept.outdated();
        let before = server.count_prefix("/v1/");
        // A playlist that was open before: the kept one. A new one: its public page.
        let (rows, _, _, part) = open("playlist", known).await;
        assert_eq!((rows.len(), part), (1, false));
        let (rows, _, _, part) = open("playlist", new).await;
        assert_eq!((rows.len(), part), (12, true));
        assert_eq!(server.count_prefix("/v1/"), before);
        // An artist: one search instead of one request for the albums, and only their own.
        let (rows, next, _, part) = open("artist", "1111111111111111111112").await;
        assert_eq!((rows.len(), part), (1, false));
        assert_eq!((rows[0].title.as_str(), next), ("Theirs", None));
        assert_eq!(server.count_path("/v1/search"), 1);
        assert_eq!(server.count_prefix("/v1/"), before + 1);
    }

    #[tokio::test]
    async fn cancel_signal_closes_listener_immediately() {
        let server = PretendSpotify::start(PretendState::default()).await;
        let endpoints = server.endpoints();
        let cb = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let cb_port = cb.local_addr().unwrap().port();
        let redirect_uri = format!("http://127.0.0.1:{cb_port}/");
        let cancel = CancelSignal::new();
        let trigger = cancel.clone();
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(40)).await;
            trigger.cancel();
        });
        let start = Instant::now();
        let res = complete_oauth_sign_in(
            cb,
            &shared_spotify_app(),
            &redirect_uri,
            new_pkce(),
            None,
            &endpoints,
            cancel,
            Duration::from_secs(30),
            &kept,
        )
        .await;
        assert!(start.elapsed() < Duration::from_secs(2));
        assert_eq!(
            res.err(),
            Some(AuthFailure::Other("Spotify sign-in was cancelled."))
        );
        assert!(TcpStream::connect(("127.0.0.1", cb_port)).await.is_err());
    }

    // ---- 8. No network -> clean error, no fallback loop, no token leak ----

    #[tokio::test]
    async fn no_network_returns_clean_error_without_leaking_tokens() {
        let closed = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let dead_port = closed.local_addr().unwrap().port();
        drop(closed);

        let endpoints = SpotifyEndpoints::local(&format!("http://127.0.0.1:{dead_port}"));
        let gate = RefreshGate::new();
        let in_flight = InFlightGets::new();
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));
        let noop = |_: &Token| {};

        let secret_access = "secret-tok-xyz-999";
        let secret_refresh = "secret-rt-xyz-888";
        let tok = Token {
            access: secret_access.into(),
            auth: SpotifyAuth::OAuth {
                client_id: "f".repeat(32),
                refresh: secret_refresh.into(),
            },
            until: Instant::now() + Duration::from_secs(600),
        };
        let err = catalog::spotify_get_with(
            &tok,
            &format!("{}/me/tracks", endpoints.api_base),
            &[],
            &kept,
            &gate,
            &in_flight,
            &endpoints,
            &noop,
        )
        .await
        .err()
        .unwrap();
        assert!(!err.contains(secret_access) && !err.contains(secret_refresh));

        let auth_err = exchange_token_at(
            &endpoints.token,
            "f".repeat(32),
            &[("grant_type", "refresh_token"), ("refresh_token", secret_refresh)],
            secret_refresh,
        )
        .await
        .err()
        .unwrap();
        assert!(matches!(auth_err, AuthFailure::Other(_)));
        assert!(!auth_err.message().contains(secret_refresh));

        // Verify error sanitizer strips bearer and Spotify-shaped tokens.
        let fake_bq = format!("{}{}", "BQ", "a".repeat(30));
        let cleaned = sanitize_error(&format!("upstream failed with {fake_bq} on host"));
        assert!(!cleaned.contains(&fake_bq));
        assert!(cleaned.contains("[redacted]"));
        let cleaned_bearer = sanitize_error(&format!("Authorization: Bearer {fake_bq}"));
        assert!(!cleaned_bearer.contains(&fake_bq));
    }

    #[tokio::test]
    async fn dragged_songs_are_saved_by_place() {
        use super::super::reorder::Way;
        let mut st = PretendState::default();
        st.valid_access_tokens.insert("tok-move".into());
        let server = PretendSpotify::start(st).await;
        let endpoints = server.endpoints();
        let gate = RefreshGate::new();
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));
        let noop = |_: &Token| {};
        let tok = Token {
            access: "tok-move".into(),
            auth: SpotifyAuth::OAuth { client_id: "1".repeat(32), refresh: String::new() },
            until: Instant::now() + Duration::from_secs(600),
        };
        let list = "4444444444444444444444";
        let go = |steps: Vec<(usize, usize, usize)>, song: &str, sure: bool| {
            let way = Way::Places(steps.clone(), (steps[0].0, song.into()));
            let (tok, kept, gate, endpoints) = (&tok, &kept, &gate, &endpoints);
            async move { spotify::rearrange_with(tok, list, way, sure, kept, gate, endpoints, &noop).await }
        };
        let changes = || -> Vec<Value> {
            let all = server.requests().into_iter().filter_map(|r| r.change);
            all.map(|(m, b)| {
                assert_eq!(m, "PUT");
                serde_json::from_str(&b).unwrap()
            })
            .collect()
        };
        // The song at that place is looked at first, then moved.
        assert!(go(vec![(7, 2, 1)], "spotify:track:6666666666666666666666", false).await.is_ok());
        let first = server.requests()[0].clone();
        assert_eq!((first.path.as_str(), first.change), ("/v1/playlists/4444444444444444444444/items", None));
        assert!(first.query.contains("offset=7") && first.query.contains("limit=1"));
        assert_eq!(changes(), [json!({"range_start": 7, "insert_before": 2, "range_length": 1})]);
        // Another song is there by now: nothing is moved.
        assert!(go(vec![(7, 2, 1)], "spotify:track:another", false).await.is_err());
        assert_eq!(changes().len(), 1);
        // Two places: the second request counts on the first one. One request each, no look.
        let before = server.requests().len();
        assert!(go(vec![(3, 9, 1), (1, 8, 2)], "spotify:track:x", true).await.is_ok());
        assert_eq!(server.requests().len(), before + 2);
        assert_eq!(changes()[1..], [
            json!({"range_start": 3, "insert_before": 9, "range_length": 1}),
            json!({"range_start": 1, "insert_before": 8, "range_length": 2, "snapshot_id": "version-2"}),
        ]);
        // The rows of a list know their places.
        let item = Track { service: super::super::SP, kind: "playlist".into(), id: list.into(), ..Track::empty() };
        let flights = InFlightGets::new();
        let (rows, ..) =
            spotify::page_with(&tok, &item, None, &kept, &gate, &flights, &endpoints, &noop).await.unwrap();
        assert_eq!(rows[0].spot, Some(super::super::reorder::Spot::At(0)));
    }

    // ---- 9. Request-count measurements against pretend server ----

    #[tokio::test]
    async fn collaborative_playlists_send_one_write_per_change() {
        let mut state = PretendState::default();
        state.valid_access_tokens.insert("fixture".into());
        let own = "4444444444444444444444";
        let shared = "4444444444444444444445";
        state.forbidden_playlists.insert(shared.into());
        let server = PretendSpotify::start(state).await;
        let endpoints = server.endpoints();
        let gate = RefreshGate::new();
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));
        let tok = Token {
            access: "fixture".into(),
            auth: SpotifyAuth::OAuth { client_id: "1".repeat(32), refresh: String::new() },
            until: Instant::now() + Duration::from_secs(600),
        };
        let owner = json!({"owner": {"id": "me"}, "collaborative": true});
        assert!(spotify::owns_playlist(&owner, Some("me")));
        assert!(!spotify::owns_playlist(&owner, Some("another")));
        assert!(!spotify::owns_playlist(&owner, None));
        for on in [true, false] {
            assert!(spotify::set_collaboration_with(&tok, own, on, &kept, &gate, &endpoints, &|_| {}).await.is_ok());
        }
        let refused =
            spotify::set_collaboration_with(&tok, shared, true, &kept, &gate, &endpoints, &|_| {})
                .await.err().expect("the fixture refuses this playlist");
        assert!(refused.contains("Spotify refused"));
        let requests = server.requests();
        assert_eq!(requests.len(), 3);
        let changes: Vec<_> = requests[..2].iter().map(|r| {
            let (method, body) = r.change.as_ref().unwrap();
            assert_eq!(method, "PUT");
            assert_eq!(r.path, format!("/v1/playlists/{own}"));
            serde_json::from_str::<Value>(body).unwrap()
        }).collect();
        assert_eq!(changes, [json!({"collaborative": true, "public": false}), json!({"collaborative": false})]);
    }

    #[tokio::test]
    async fn request_counts_for_common_flows() {
        let mut st = PretendState::default();
        st.valid_access_tokens.insert("tok-count".into());
        st.forbidden_playlists
            .insert("4444444444444444444445".into());
        let server = PretendSpotify::start(st).await;
        let endpoints = server.endpoints();
        let gate = RefreshGate::new();
        let in_flight = InFlightGets::new();
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));
        let noop = |_: &Token| {};
        let tok = Token {
            access: "tok-count".into(),
            auth: SpotifyAuth::OAuth {
                client_id: "1".repeat(32),
                refresh: String::new(),
            },
            until: Instant::now() + Duration::from_secs(600),
        };

        // Signing in prepares the sidebar. The Liked Songs page comes when the library loads.
        let (aid, _, _) = verify_me(&tok, &endpoints, &kept).await.unwrap();
        assert_eq!(aid.as_deref(), Some("demo_user_1"));
        let lists_url = format!("{}/me/playlists?limit=50", endpoints.api_base);
        let _ = spotify::all_with(
            &tok,
            &lists_url,
            None,
            &kept,
            &gate,
            &in_flight,
            &endpoints,
            &noop,
        )
        .await
        .unwrap();
        assert_eq!(server.count_prefix("/v1/"), 2, "me + playlists");

        // Opening Liked Songs twice costs one page in total.
        let before = server.count_prefix("/v1/");
        let liked_item = Track {
            service: catalog::SP,
            kind: "liked".into(),
            title: "Liked Songs".into(),
            ..Track::empty()
        };
        for _ in 0..2 {
            let (rows, _, _) = spotify::page_with(
                &tok, &liked_item, None, &kept, &gate, &in_flight, &endpoints, &noop,
            )
            .await
            .unwrap();
            assert_eq!(rows.len(), 1);
            assert!(rows[0].added.is_some());
        }
        assert_eq!(server.count_prefix("/v1/") - before, 1);

        // Flow 3: Opening an owned playlist twice -> 1 Web API request total.
        let before = server.count_prefix("/v1/");
        let own_pl = Track {
            service: catalog::SP,
            kind: "playlist".into(),
            id: "4444444444444444444444".into(),
            title: "My Playlist".into(),
            ..Track::empty()
        };
        for _ in 0..2 {
            let (rows, _, _, part) = spotify::open_item_page_with(
                Some(&tok),
                &own_pl,
                None,
                &server.base_url,
                &kept,
                &gate,
                &in_flight,
                &endpoints,
                &noop,
            )
            .await
            .unwrap();
            assert_eq!(rows.len(), 1);
            assert!(rows[0].added.is_some());
            assert!(!part);
        }
        assert_eq!(server.count_prefix("/v1/") - before, 1);

        // An empty playlist is a successful answer and needs no public fallback.
        let before_embed = server.count_prefix("/embed/");
        let empty_pl = Track { id: "4444444444444444444448".into(), ..own_pl };
        let (rows, next, _, part) = spotify::open_item_page_with(
            Some(&tok), &empty_pl, None, &server.base_url, &kept,
            &gate, &in_flight, &endpoints, &noop,
        )
        .await
        .unwrap();
        assert!(rows.is_empty() && next.is_none() && !part);
        assert_eq!(server.count_prefix("/embed/"), before_embed);

        // Flow 4: Opening a non-owned playlist twice (403 -> cached embed) -> 1 Web API + 1 embed.
        let before_api = server.count_prefix("/v1/");
        let before_embed = server.count_prefix("/embed/");
        let other_pl = Track {
            service: catalog::SP,
            kind: "playlist".into(),
            id: "4444444444444444444445".into(),
            title: "Other Playlist".into(),
            ..Track::empty()
        };
        for _ in 0..2 {
            let (rows, _, _, part) = spotify::open_item_page_with(
                Some(&tok),
                &other_pl,
                None,
                &server.base_url,
                &kept,
                &gate,
                &in_flight,
                &endpoints,
                &noop,
            )
            .await
            .unwrap();
            assert_eq!(rows.len(), 12);
            assert!(part);
        }
        assert_eq!(server.count_prefix("/v1/") - before_api, 1);
        assert_eq!(server.count_prefix("/embed/") - before_embed, 1);

        // Flow 5: OAuth Search -> 1 Web API request with limit=10 (was 3 requests for 25).
        let before = server.count_prefix("/v1/");
        let (res, _) = spotify::search_with(
            &tok,
            "midnight",
            "track",
            None,
            10,
            &kept,
            &gate,
            &in_flight,
            &endpoints,
            &noop,
        )
        .await
        .unwrap();
        assert_eq!(res["items"].as_array().unwrap().len(), 1);
        assert_eq!(res["next"].as_str(), Some("10"));
        assert_eq!(server.count_prefix("/v1/") - before, 1);
        let search_req = server
            .requests()
            .into_iter()
            .rfind(|r| r.path == "/v1/search")
            .unwrap();
        assert!(search_req.query.contains("limit=10"), "{}", search_req.query);

        // An album link with a short list shares one public request on repeated opens.
        let before_api = server.count_prefix("/v1/");
        let before_embed = server.count_prefix("/embed/");
        let open_album = || spotify::open_with(
            Some(tok.clone()),
            "album",
            "2222222222222222222222",
            &server.base_url,
            &kept,
            &gate,
            &in_flight,
            &endpoints,
            &noop,
        );
        let (first, second) = tokio::join!(open_album(), open_album());
        assert_eq!(first.unwrap().1.len(), 12);
        assert_eq!(second.unwrap().1.len(), 12);
        assert_eq!(open_album().await.unwrap().1.len(), 12);
        assert_eq!(server.count_prefix("/v1/") - before_api, 0);
        assert_eq!(server.count_prefix("/embed/") - before_embed, 1);

        // Flow 7: Artist albums OAuth uses limit=10 (Personal Tier 2026 cap).
        let before = server.count_prefix("/v1/");
        let artist = Track {
            service: catalog::SP,
            kind: "artist".into(),
            id: "1111111111111111111111".into(),
            title: "Demo Artist".into(),
            ..Track::empty()
        };
        let (albums, _, _) = spotify::page_with(
            &tok,
            &artist,
            None,
            &kept,
            &gate,
            &in_flight,
            &endpoints,
            &noop,
        )
        .await
        .unwrap();
        assert_eq!(albums.len(), 1);
        assert_eq!(server.count_prefix("/v1/") - before, 1);
        let artist_req = server
            .requests()
            .into_iter()
            .rfind(|r| r.path == "/v1/artists/1111111111111111111111/albums")
            .unwrap();
        assert!(artist_req.query.contains("limit=10"), "{}", artist_req.query);
    }

    #[tokio::test]
    async fn stale_requests_never_coalesce_or_poison_another_accounts_cache() {
        let mut st = PretendState::default();
        st.valid_access_tokens.insert("tok-alice".into());
        st.valid_access_tokens.insert("tok-bob".into());
        st.api_delays
            .insert("tok-alice".into(), Duration::from_millis(450));
        st.me_by_token.insert(
            "tok-alice".into(),
            json!({"id": "alice", "display_name": "Alice", "product": "premium"}),
        );
        st.me_by_token.insert(
            "tok-bob".into(),
            json!({"id": "bob", "display_name": "Bob", "product": "premium"}),
        );
        st.tracks_by_token.insert(
            "tok-alice".into(),
            json!({"items": [{"track": fake_track_json("5555555555555555555551", "Alice Song")}], "next": null}),
        );
        st.tracks_by_token.insert(
            "tok-bob".into(),
            json!({"items": [{"track": fake_track_json("5555555555555555555552", "Bob Song")}], "next": null}),
        );
        let server = PretendSpotify::start(st).await;
        let endpoints = server.endpoints();
        let gate = RefreshGate::new();
        let in_flight = InFlightGets::new();
        let tmp = tempfile::tempdir().unwrap();
        let kept = limit::Answers::new(tmp.path().join("cache"));
        let noop = |_: &Token| {};

        let tok_alice = Token {
            access: "tok-alice".into(),
            auth: SpotifyAuth::OAuth {
                client_id: LIBRESPOT_CLIENT_ID.into(),
                refresh: "rt-alice".into(),
            },
            until: Instant::now() + Duration::from_secs(600),
        };
        let tok_bob = Token {
            access: "tok-bob".into(),
            auth: SpotifyAuth::OAuth {
                client_id: LIBRESPOT_CLIENT_ID.into(),
                refresh: "rt-bob".into(),
            },
            until: Instant::now() + Duration::from_secs(600),
        };
        let me_url = format!("{}/me", endpoints.api_base);
        let tracks_url = format!("{}/me/tracks", endpoints.api_base);
        let me_key = limit::key(&me_url, &[]).unwrap();
        let tracks_key = limit::key(&tracks_url, &[]).unwrap();

        kept.owner("alice");
        let (alice_tracks, alice_me, bob_res) = tokio::join!(
            catalog::spotify_get_with(
                &tok_alice,
                &tracks_url,
                &[],
                &kept,
                &gate,
                &in_flight,
                &endpoints,
                &noop,
            ),
            catalog::spotify_get_with(
                &tok_alice,
                &me_url,
                &[],
                &kept,
                &gate,
                &in_flight,
                &endpoints,
                &noop,
            ),
            async {
                tokio::time::sleep(Duration::from_millis(30)).await;
                kept.new_sign_in();
                let (me, _) = catalog::spotify_get_with(
                    &tok_bob,
                    &me_url,
                    &[],
                    &kept,
                    &gate,
                    &in_flight,
                    &endpoints,
                    &noop,
                )
                .await
                .unwrap();
                let (tracks, _) = catalog::spotify_get_with(
                    &tok_bob,
                    &tracks_url,
                    &[],
                    &kept,
                    &gate,
                    &in_flight,
                    &endpoints,
                    &noop,
                )
                .await
                .unwrap();
                (me, tracks)
            }
        );

        assert!(alice_tracks.is_err());
        assert!(alice_me.is_err());
        assert_eq!(bob_res.0["id"].as_str(), Some("bob"));
        assert_eq!(
            bob_res.1["items"][0]["track"]["name"].as_str(),
            Some("Bob Song")
        );
        assert_eq!(server.count_path("/v1/me/tracks"), 2);
        assert_eq!(
            kept.fresh(&tracks_key).unwrap()["items"][0]["track"]["name"].as_str(),
            Some("Bob Song")
        );
        assert_eq!(kept.fresh(&me_key).unwrap()["id"].as_str(), Some("bob"));

        // A late reply after disconnect cannot repopulate the cleared cache.
        server
            .state
            .lock()
            .unwrap()
            .api_delays
            .insert("tok-bob".into(), Duration::from_millis(200));
        kept.outdated();
        let (late_bob, ()) = tokio::join!(
            catalog::spotify_get_with(
                &tok_bob,
                &tracks_url,
                &[],
                &kept,
                &gate,
                &in_flight,
                &endpoints,
                &noop,
            ),
            async {
                tokio::time::sleep(Duration::from_millis(30)).await;
                kept.clear();
            }
        );
        assert!(late_bob.is_err());
        assert!(kept.fresh(&tracks_key).is_none());
    }

    #[test]
    fn the_player_only_keeps_its_sign_in_for_the_same_account() {
        let id = |s: &str| Some(s.to_owned());
        assert!(!another_account(&id("ann"), &id("ann")));
        assert!(another_account(&id("ann"), &id("bob")));
        // Not sure who it was, or who it is: the old sign-in must not be used.
        assert!(another_account(&None, &id("bob")));
        assert!(another_account(&id("ann"), &None));
        assert!(another_account(&None, &None));
    }

    // ---- 10. Source, docs, and binary secret/token scanner ----

    fn is_base64url_byte(b: u8) -> bool {
        b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')
    }

    fn has_spotify_token_shape(text: &str, prefix: &str, min_rest: usize) -> bool {
        let bytes = text.as_bytes();
        let mut from = 0usize;
        while let Some(rel) = text[from..].find(prefix) {
            let start = from + rel;
            let boundary_ok = start == 0 || !is_base64url_byte(bytes[start - 1]);
            if boundary_ok {
                let mut end = start + prefix.len();
                while end < bytes.len() && is_base64url_byte(bytes[end]) {
                    end += 1;
                }
                let rest = &text[start + prefix.len()..end];
                let has_upper = rest.bytes().any(|b| b.is_ascii_uppercase());
                let has_lower = rest.bytes().any(|b| b.is_ascii_lowercase());
                let has_digit = rest.bytes().any(|b| b.is_ascii_digit());
                if rest.len() >= min_rest && has_upper && has_lower && has_digit {
                    return true;
                }
                from = end;
            } else {
                from = start + prefix.len();
            }
        }
        false
    }

    fn find_non_allowlisted_hex32(text: &str, allowlist: &[&str]) -> Vec<String> {
        let bytes = text.as_bytes();
        let mut hits = Vec::new();
        let mut i = 0usize;
        while i < bytes.len() {
            if !bytes[i].is_ascii_hexdigit() {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            if i - start == 32 {
                let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
                let right_ok = i == bytes.len() || !bytes[i].is_ascii_alphanumeric();
                if left_ok && right_ok {
                    let tok = &text[start..i];
                    let lower = tok.to_ascii_lowercase();
                    let unique = lower.bytes().collect::<HashSet<u8>>().len();
                    if unique > 4 && !allowlist.iter().any(|a| *a == lower) {
                        hits.push(format!("{}...{}", &lower[..4], &lower[28..]));
                    }
                }
            }
        }
        hits
    }

    fn scan_text_for_leaks(
        path: &Path,
        text: &str,
        check_hex32: bool,
        allowlist: &[&str],
    ) -> Vec<String> {
        let mut findings = Vec::new();
        let lower = text.to_ascii_lowercase();

        let field = ["client", "_", "secret"].concat();
        if lower.contains(&field) {
            findings.push(format!("{}: contains forbidden OAuth secret field", path.display()));
        }
        let pem_needles = [
            ["-----BEGIN ", "PRIVATE KEY-----"].concat(),
            ["-----BEGIN ", "RSA PRIVATE KEY-----"].concat(),
            ["-----BEGIN ", "EC PRIVATE KEY-----"].concat(),
        ];
        for needle in &pem_needles {
            if text.contains(needle) {
                findings.push(format!("{}: contains private key PEM header", path.display()));
            }
        }
        let pat_prefixes = [
            ["gh", "p_"].concat(),
            ["gh", "o_"].concat(),
            ["github", "_pat_"].concat(),
        ];
        for pref in &pat_prefixes {
            if has_spotify_token_shape(text, pref, 20) {
                findings.push(format!("{}: contains token matching {pref}*", path.display()));
            }
        }
        if has_spotify_token_shape(text, "BQ", 80) {
            findings.push(format!("{}: contains Spotify access-token-shaped string", path.display()));
        }
        if has_spotify_token_shape(text, "AQ", 80) {
            findings.push(format!("{}: contains Spotify refresh/cookie-shaped string", path.display()));
        }
        let bearer_needle = ["Bearer", " "].concat();
        if has_spotify_token_shape(text, &bearer_needle, 50) {
            findings.push(format!("{}: contains hardcoded Bearer token", path.display()));
        }
        if check_hex32 {
            for hit in find_non_allowlisted_hex32(text, allowlist) {
                findings.push(format!(
                    "{}: unexpected 32-hex ID/secret ({hit})",
                    path.display()
                ));
            }
        }
        findings
    }

    fn scan_binary_bytes_for_leaks(path: &Path, bytes: &[u8]) -> Vec<String> {
        let mut findings = Vec::new();
        let pem = ["-----BEGIN ", "PRIVATE KEY-----"].concat();
        let pat_ghp = ["gh", "p_"].concat();
        let pat_gho = ["gh", "o_"].concat();
        let pat_fine = ["github", "_pat_"].concat();
        let secret = ["client", "_", "secret"].concat();
        // The words alone are in the libraries for encryption and sign-ins; a leak has a value.
        let has_value = |run: &str, name: &str, between: &[&str], long: usize| {
            run.match_indices(name).any(|(at, _)| {
                let after = &run[at + name.len()..];
                let value = between.iter().find_map(|b| after.strip_prefix(b)).unwrap_or("");
                let ok = |&b: &u8| is_base64url_byte(b) || b == b'+' || b == b'/';
                value.bytes().take_while(ok).count() >= long
            })
        };
        let bearer = ["Bearer", " "].concat();

        let mut i = 0usize;
        while i < bytes.len() {
            if !(0x20..=0x7E).contains(&bytes[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len() && (0x20..=0x7E).contains(&bytes[i]) {
                i += 1;
            }
            if i - start < 12 {
                continue;
            }
            let Ok(run) = std::str::from_utf8(&bytes[start..i]) else {
                continue;
            };
            if has_value(run, &pem, &["\\n", ""], 40) {
                findings.push(format!("{}: PEM private key in binary", path.display()));
            }
            if has_value(run, &secret, &["=", "\":\"", "\": \""], 32) {
                findings.push(format!("{}: client secret material in binary", path.display()));
            }
            for pref in [&pat_ghp, &pat_gho, &pat_fine] {
                if has_spotify_token_shape(run, pref, 20) {
                    findings.push(format!("{}: PAT-shaped token in binary", path.display()));
                }
            }
            // (the compiler's own long names end in letters by chance: "__ZN...", "__R...")
            let compiled = run.starts_with('_') && ['Z', 'R'].iter().any(|c| run.trim_start_matches('_').starts_with(*c));
            if !run.contains("::") && !compiled {
                if has_spotify_token_shape(run, "BQ", 80) {
                    findings.push(format!("{}: Spotify access token in binary", path.display()));
                }
                if has_spotify_token_shape(run, "AQ", 100) {
                    findings.push(format!("{}: Spotify refresh/cookie token in binary", path.display()));
                }
                if has_spotify_token_shape(run, &bearer, 40) {
                    findings.push(format!("{}: hardcoded Bearer token in binary", path.display()));
                }
            }
        }
        findings
    }

    #[test]
    fn the_scan_finds_a_planted_secret_and_leaves_plain_words_alone() {
        let found = |text: String| scan_binary_bytes_for_leaks(Path::new("x"), text.as_bytes()).len();
        let secret = ["client", "_", "secret"].concat();
        let value = "0123456789abcdef".repeat(2);
        assert_eq!(found(format!("\0grant&{secret}={value}\0")), 1);
        assert_eq!(found(format!("{{\"{secret}\":\"{value}\"}}")), 1);
        let key = ["-----BEGIN ", "PRIVATE KEY-----"].concat();
        assert_eq!(found(format!("{key}{}", "MIIE".repeat(20))), 1);
        assert_eq!(found(format!("a token: {}{}", ["B", "Q"].concat(), "xY1".repeat(40))), 1);
        assert_eq!(found(format!("expected '{key}' and more\0images{secret}\0")), 0);
    }

    #[test]
    fn no_secrets_or_tokens_in_source_docs_or_binary() {
        // Explicit, short allowlist of known public Spotify Client IDs in the repository.
        const ALLOWLIST: &[&str] = &[
            LIBRESPOT_CLIENT_ID,
            "d8a5ed958d274c2e8ee717e6a4b0971d", // Spotify public Web Player Client ID
        ];
        const SPOTIFY_FILES: &[&str] = &[
            "spotify_auth.rs",
            "catalog.rs",
            "spotify.rs",
            "soloist.rs",
            "soloist_login.rs",
            "sp_browser.rs",
            "librespot_player.rs",
            "limit.rs",
            "vault.rs",
            "mod.rs",
            "build.rs",
        ];

        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir
            .parent()
            .and_then(Path::parent)
            .expect("workspace root");

        let mut findings = Vec::new();
        let roots = [
            repo_root.join("crates"),
            repo_root.join("scripts"),
            repo_root.join("docs"),
            repo_root.join("README.md"),
            repo_root.join("Cargo.toml"),
        ];
        for root_path in roots {
            if !root_path.exists() {
                continue;
            }
            for entry in walkdir::WalkDir::new(&root_path)
                .into_iter()
                .filter_map(std::result::Result::ok)
            {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                if !matches!(ext, "rs" | "toml" | "md" | "sh" | "ps1" | "yml" | "yaml" | "txt") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(path) else {
                    continue;
                };
                let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                let in_docs_or_scripts = path.starts_with(repo_root.join("docs"))
                    || path.starts_with(repo_root.join("scripts"))
                    || fname == "README.md";
                let check_hex32 = in_docs_or_scripts || SPOTIFY_FILES.contains(&fname);
                findings.extend(scan_text_for_leaks(path, &text, check_hex32, ALLOWLIST));
            }
        }

        // Scan the current test executable and any built `soranix-native` binary in `target/`.
        let mut binaries = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            binaries.push(exe);
        }
        for rel in [
            "target/debug/soranix-native",
            "target/debug/soranix-native.exe",
            "target/release/soranix-native",
            "target/release/soranix-native.exe",
            "target/x86_64-pc-windows-gnu/debug/soranix-native.exe",
            "target/x86_64-pc-windows-gnu/release/soranix-native.exe",
        ] {
            let candidate = repo_root.join(rel);
            if candidate.is_file() && !binaries.contains(&candidate) {
                binaries.push(candidate);
            }
        }
        for bin in binaries {
            if let Ok(bytes) = std::fs::read(&bin) {
                findings.extend(scan_binary_bytes_for_leaks(&bin, &bytes));
            }
        }

        assert!(
            findings.is_empty(),
            "Potential secret/token findings:\n{}",
            findings.join("\n")
        );
    }
}
