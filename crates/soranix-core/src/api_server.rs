use std::collections::HashMap;
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::sync::{oneshot, Mutex};

use crate::error::CoreResult;
use crate::mcp::{self, AskFuture, McpAsker, COMMANDS};
use crate::storage::write_private_file;

pub const API_PORT: u16 = 8889;
pub const MAX_BODY: usize = 4096;
pub const MCP_MAX_BODY: usize = 65536;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ApiConfig {
    pub on: bool,
    /// Other devices on the home network may ask too (they need the token as well).
    pub lan: bool,
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiStateView {
    pub on: bool,
    pub lan: bool,
    pub running: bool,
    pub error: String,
    pub url: String,
    /// The address for other devices on the network.
    pub lan_url: String,
    pub mcp: String,
}

pub type ApiAskSender = Arc<dyn Fn(u64, String, Option<Value>) + Send + Sync>;

pub struct ChannelPageAsker {
    next_id: AtomicU64,
    pending: StdMutex<HashMap<u64, oneshot::Sender<Value>>>,
    sender: StdMutex<Option<ApiAskSender>>,
    timeout: Duration,
}

impl ChannelPageAsker {
    pub fn new(timeout: Duration) -> Arc<Self> {
        Arc::new(Self {
            next_id: AtomicU64::new(1),
            pending: StdMutex::new(HashMap::new()),
            sender: StdMutex::new(None),
            timeout,
        })
    }

    pub fn set_sender(&self, sender: ApiAskSender) {
        *self.sender.lock().unwrap() = Some(sender);
    }

    pub fn answer(&self, id: u64, payload: Value) -> bool {
        let tx = self.pending.lock().unwrap().remove(&id);
        if let Some(tx) = tx {
            let _ = tx.send(payload);
            true
        } else {
            false
        }
    }
}

impl McpAsker for ChannelPageAsker {
    fn ask<'a>(&'a self, command: &'a str, value: Option<Value>) -> AskFuture<'a> {
        struct PendingGuard<'a> {
            asker: &'a ChannelPageAsker,
            id: u64,
        }
        impl Drop for PendingGuard<'_> {
            fn drop(&mut self) {
                self.asker.pending.lock().unwrap().remove(&self.id);
            }
        }
        Box::pin(async move {
            let Some(sender) = self.sender.lock().unwrap().clone() else {
                return json!({ "error": "page_not_ready" });
            };
            let id = self.next_id.fetch_add(1, Ordering::Relaxed);
            let (tx, rx) = oneshot::channel();
            self.pending.lock().unwrap().insert(id, tx);
            let _guard = PendingGuard { asker: self, id };
            sender(id, command.to_string(), value);
            match tokio::time::timeout(self.timeout, rx).await {
                Ok(Ok(val)) => val,
                _ => json!({ "error": "timeout" }),
            }
        })
    }
}

pub type ClipboardCopyFn = Arc<dyn Fn(&str) + Send + Sync>;

struct ServerRuntime {
    shutdown: Option<oneshot::Sender<()>>,
    task: Option<tokio::task::JoinHandle<()>>,
    port: u16,
    error: String,
}

pub struct LocalApiManager {
    cfg_path: PathBuf,
    version: String,
    desired_port: u16,
    cfg: StdMutex<ApiConfig>,
    runtime: StdMutex<ServerRuntime>,
    op_lock: Mutex<()>,
    asker: Arc<dyn McpAsker>,
    clipboard: ClipboardCopyFn,
}

impl LocalApiManager {
    pub fn new(
        user_data: PathBuf,
        version: impl Into<String>,
        desired_port: u16,
        asker: Arc<dyn McpAsker>,
        clipboard: ClipboardCopyFn,
    ) -> Arc<Self> {
        let cfg_path = user_data.join("api.json");
        let cfg = load_api_config(&cfg_path);
        Arc::new(Self {
            cfg_path,
            version: version.into(),
            desired_port,
            cfg: StdMutex::new(cfg),
            runtime: StdMutex::new(ServerRuntime {
                shutdown: None,
                task: None,
                port: desired_port,
                error: String::new(),
            }),
            op_lock: Mutex::new(()),
            asker,
            clipboard,
        })
    }

    pub fn token(&self) -> String {
        self.cfg.lock().unwrap().token.clone()
    }

    pub fn state(&self) -> ApiStateView {
        let cfg = self.cfg.lock().unwrap();
        let rt = self.runtime.lock().unwrap();
        let port = rt.port;
        ApiStateView {
            on: cfg.on,
            lan: cfg.lan,
            running: rt.shutdown.is_some(),
            error: rt.error.clone(),
            url: format!("http://127.0.0.1:{port}/api/v1"),
            lan_url: format!("http://{}:{port}/api/v1", lan_ip()),
            mcp: format!("http://127.0.0.1:{port}/mcp"),
        }
    }

    pub async fn start_if_enabled(self: &Arc<Self>) {
        if self.cfg.lock().unwrap().on {
            let _ = self.handle("on").await;
        }
    }

    pub async fn handle(self: &Arc<Self>, fn_name: &str) -> CoreResult<ApiStateView> {
        let _guard = self.op_lock.lock().await;
        match fn_name {
            "on" => {
                let mut next = self.cfg.lock().unwrap().clone();
                next.on = true;
                if next.token.is_empty() {
                    next.token = gen_token();
                }
                save_api_config(&self.cfg_path, &next)?;
                *self.cfg.lock().unwrap() = next;
                self.start_server().await;
            }
            "off" => {
                let mut next = self.cfg.lock().unwrap().clone();
                next.on = false;
                save_api_config(&self.cfg_path, &next)?;
                *self.cfg.lock().unwrap() = next;
                self.stop_and_wait().await;
            }
            "lan-on" | "lan-off" => {
                let mut next = self.cfg.lock().unwrap().clone();
                next.lan = fn_name == "lan-on";
                save_api_config(&self.cfg_path, &next)?;
                let on = next.on;
                *self.cfg.lock().unwrap() = next;
                // It listens in another place now.
                self.stop_and_wait().await;
                if on {
                    self.start_server().await;
                }
            }
            "new-token" => {
                let mut next = self.cfg.lock().unwrap().clone();
                next.token = gen_token();
                save_api_config(&self.cfg_path, &next)?;
                *self.cfg.lock().unwrap() = next;
            }
            "copy-token" => {
                let tok = self.cfg.lock().unwrap().token.clone();
                if !tok.is_empty() {
                    (self.clipboard)(&tok);
                }
            }
            s if s.starts_with("copy-mcp:") => {
                let client = &s["copy-mcp:".len()..];
                let tok = self.cfg.lock().unwrap().token.clone();
                let port = self.runtime.lock().unwrap().port;
                let snippet = mcp::setup(client, &format!("http://127.0.0.1:{port}/mcp"), &tok);
                if !snippet.is_empty() {
                    (self.clipboard)(&snippet);
                }
            }
            _ => {}
        }
        Ok(self.state())
    }

    pub fn stop_server(&self) {
        let mut rt = self.runtime.lock().unwrap();
        if let Some(tx) = rt.shutdown.take() {
            let _ = tx.send(());
        }
        rt.error.clear();
    }

    async fn stop_and_wait(&self) {
        self.stop_server();
        let old = self.runtime.lock().unwrap().task.take();
        if let Some(mut old) = old {
            if tokio::time::timeout(Duration::from_secs(1), &mut old)
                .await
                .is_err()
            {
                old.abort();
                let _ = old.await;
            }
        }
    }

    async fn start_server(self: &Arc<Self>) {
        if self.runtime.lock().unwrap().shutdown.is_some() {
            return;
        }
        // Finish tearing down any previously stopped listener before re-binding the port.
        let old = self.runtime.lock().unwrap().task.take();
        if let Some(mut old) = old {
            if tokio::time::timeout(Duration::from_secs(1), &mut old)
                .await
                .is_err()
            {
                old.abort();
                let _ = old.await;
            }
        }
        let lan = self.cfg.lock().unwrap().lan;
        let bind_addr = SocketAddr::from((
            if lan { [0, 0, 0, 0] } else { [127, 0, 0, 1] },
            self.desired_port,
        ));
        match TcpListener::bind(bind_addr).await {
            Ok(listener) => {
                let actual_port = listener
                    .local_addr()
                    .map(|a| a.port())
                    .unwrap_or(self.desired_port);
                let (tx, rx) = oneshot::channel::<()>();
                {
                    let mut rt = self.runtime.lock().unwrap();
                    rt.shutdown = Some(tx);
                    rt.port = actual_port;
                    rt.error.clear();
                }
                let app_state = Arc::clone(self);
                let router = Router::new()
                    .route("/mcp", any(handle_mcp))
                    .fallback(any(handle_rest))
                    .with_state(app_state);
                let task = tokio::spawn(async move {
                    let _ = axum::serve(listener, router)
                        .with_graceful_shutdown(async {
                            let _ = rx.await;
                        })
                        .await;
                });
                self.runtime.lock().unwrap().task = Some(task);
            }
            Err(e) => {
                let mut rt = self.runtime.lock().unwrap();
                rt.error = if e.kind() == std::io::ErrorKind::AddrInUse {
                    "port".to_string()
                } else {
                    "failed".to_string()
                };
            }
        }
    }
}

fn load_api_config(path: &PathBuf) -> ApiConfig {
    let Ok(text) = fs::read_to_string(path) else {
        return ApiConfig::default();
    };
    let Ok(mut cfg) = serde_json::from_str::<ApiConfig>(&text) else {
        return ApiConfig::default();
    };
    if !is_valid_token(&cfg.token) {
        cfg.token.clear();
    }
    cfg
}

fn save_api_config(path: &std::path::Path, cfg: &ApiConfig) -> CoreResult<()> {
    write_private_file(path, serde_json::to_string_pretty(cfg)?.as_bytes())
}

fn is_valid_token(tok: &str) -> bool {
    tok.len() == 64 && tok.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn gen_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn same_token(given: &str, expected: &str) -> bool {
    if given.is_empty() || expected.is_empty() {
        return false;
    }
    let ha = Sha256::digest(given.as_bytes());
    let hb = Sha256::digest(expected.as_bytes());
    let mut diff = 0u8;
    for (x, y) in ha.iter().zip(hb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn json_response(status: StatusCode, body: Value, extra: Option<(&'static str, &str)>) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Some((k, v)) = extra {
        if let (Ok(kn), Ok(hv)) = (
            header::HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            headers.insert(kn, hv);
        }
    }
    (status, headers, body.to_string()).into_response()
}

/// This computer's address on its network. (Nothing is sent: connecting a UDP socket only
/// asks the system which way it would go.)
fn lan_ip() -> std::net::IpAddr {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        })
        .map(|a| a.ip())
        .unwrap_or(std::net::Ipv4Addr::LOCALHOST.into())
}
fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| fs::read_to_string("/etc/hostname"))
        .unwrap_or_default()
        .trim()
        .to_lowercase()
}
/// An address inside the home network, so that a web page can't reach the player under a
/// name of its own.
fn is_lan_host(host: &str, port: u16) -> bool {
    let Some((name, given)) = host.trim().rsplit_once(':') else {
        return false;
    };
    if given.parse() != Ok(port) {
        return false;
    }
    let name = name.to_lowercase();
    if name.ends_with(".local") || (!name.is_empty() && name == computer_name()) {
        return true;
    }
    name.parse::<std::net::Ipv4Addr>()
        .is_ok_and(|ip| ip.is_private() || ip.is_loopback() || ip.is_link_local())
}

fn check_security(
    headers: &HeaderMap,
    port: u16,
    saved_token: &str,
    lan: bool,
) -> Option<Response> {
    if headers.contains_key(header::ORIGIN) {
        return Some(json_response(
            StatusCode::FORBIDDEN,
            json!({ "error": "forbidden" }),
            None,
        ));
    }
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let ok_host = ["127.0.0.1", "localhost", "[::1]"]
        .iter()
        .any(|name| host == format!("{name}:{port}"))
        || (lan && is_lan_host(host, port));
    if !ok_host {
        return Some(json_response(
            StatusCode::FORBIDDEN,
            json!({ "error": "forbidden" }),
            None,
        ));
    }

    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let given = auth
        .split_once(' ')
        .filter(|(scheme, rest)| {
            scheme.eq_ignore_ascii_case("bearer") && !rest.is_empty() && !rest.contains(' ')
        })
        .map(|(_, tok)| tok)
        .unwrap_or("");

    if !same_token(given, saved_token) {
        return Some(json_response(
            StatusCode::UNAUTHORIZED,
            json!({ "error": "unauthorized" }),
            Some(("WWW-Authenticate", "Bearer")),
        ));
    }
    None
}

async fn read_json_body(body: Body, max: usize) -> Result<Value, (StatusCode, &'static str)> {
    let bytes = to_bytes(body, max)
        .await
        .map_err(|_| (StatusCode::PAYLOAD_TOO_LARGE, "body_too_large"))?;
    if bytes.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice::<Value>(&bytes).map_err(|_| (StatusCode::BAD_REQUEST, "invalid_json"))
}

fn map_asker_error(err: &str) -> StatusCode {
    match err {
        "player_not_ready" | "page_not_ready" => StatusCode::SERVICE_UNAVAILABLE,
        "nothing_to_play" => StatusCode::CONFLICT,
        "timeout" => StatusCode::GATEWAY_TIMEOUT,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

async fn handle_mcp(
    State(mgr): State<Arc<LocalApiManager>>,
    method: Method,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let port = mgr.runtime.lock().unwrap().port;
    let token = mgr.token();
    let lan = mgr.cfg.lock().unwrap().lan;
    if let Some(resp) = check_security(&headers, port, &token, lan) {
        return resp;
    }
    if method != Method::POST {
        return json_response(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({ "error": "method_not_allowed" }),
            Some(("Allow", "POST")),
        );
    }

    let msg = match read_json_body(body, MCP_MAX_BODY).await {
        Ok(v) => v,
        Err((StatusCode::PAYLOAD_TOO_LARGE, _)) => {
            return json_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                json!({ "error": "body_too_large" }),
                None,
            );
        }
        Err(_) => {
            return json_response(
                StatusCode::BAD_REQUEST,
                json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": "Parse error" }
                }),
                None,
            );
        }
    };

    let res = mcp::answer(msg, &headers, mgr.asker.as_ref(), &mgr.version).await;
    let status = StatusCode::from_u16(res.status).unwrap_or(StatusCode::OK);
    match res.body {
        Some(v) => json_response(status, v, None),
        None => {
            let mut h = HeaderMap::new();
            h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            (status, h).into_response()
        }
    }
}

async fn handle_rest(State(mgr): State<Arc<LocalApiManager>>, req: Request) -> Response {
    let port = mgr.runtime.lock().unwrap().port;
    let token = mgr.token();
    let lan = mgr.cfg.lock().unwrap().lan;
    if let Some(resp) = check_security(req.headers(), port, &token, lan) {
        return resp;
    }

    let path = req.uri().path().to_string();
    let method = req.method().clone();

    let Some(cmd) = path.strip_prefix("/api/v1/") else {
        return json_response(StatusCode::NOT_FOUND, json!({ "error": "not_found" }), None);
    };
    if cmd.is_empty() || !cmd.bytes().all(|b| b.is_ascii_lowercase()) {
        return json_response(StatusCode::NOT_FOUND, json!({ "error": "not_found" }), None);
    }

    if cmd == "status" {
        if method != Method::GET {
            return json_response(
                StatusCode::METHOD_NOT_ALLOWED,
                json!({ "error": "method_not_allowed" }),
                Some(("Allow", "GET")),
            );
        }
        let ans = mgr.asker.ask("status", None).await;
        if let Some(err) = ans.get("error").and_then(Value::as_str) {
            return json_response(map_asker_error(err), json!({ "error": err }), None);
        }
        return json_response(
            StatusCode::OK,
            ans.get("status").cloned().unwrap_or(Value::Null),
            None,
        );
    }

    if COMMANDS.contains(&cmd) {
        if method != Method::POST {
            return json_response(
                StatusCode::METHOD_NOT_ALLOWED,
                json!({ "error": "method_not_allowed" }),
                Some(("Allow", "POST")),
            );
        }
        let ans = mgr.asker.ask(cmd, None).await;
        if let Some(err) = ans.get("error").and_then(Value::as_str) {
            return json_response(map_asker_error(err), json!({ "error": err }), None);
        }
        return json_response(StatusCode::OK, json!({ "ok": true }), None);
    }

    if cmd == "cover" {
        if method != Method::GET {
            return json_response(
                StatusCode::METHOD_NOT_ALLOWED,
                json!({ "error": "method_not_allowed" }),
                Some(("Allow", "GET")),
            );
        }
        return cover(mgr.asker.ask("cover", None).await);
    }

    // The commands with a value: its name in the request, and what it has to be.
    let (field, wrong) = match cmd {
        "volume" => ("volume", "volume_must_be_0_to_100"),
        "seek" => ("position_ms", "position_ms_must_be_non_negative"),
        "shuffle" => ("shuffle", "shuffle_must_be_boolean"),
        "repeat" => ("repeat", "repeat_must_be_off_all_or_one"),
        _ => {
            return json_response(StatusCode::NOT_FOUND, json!({ "error": "not_found" }), None);
        }
    };
    if method != Method::POST {
        return json_response(
            StatusCode::METHOD_NOT_ALLOWED,
            json!({ "error": "method_not_allowed" }),
            Some(("Allow", "POST")),
        );
    }
    let parsed = match read_json_body(req.into_body(), MAX_BODY).await {
        Ok(v) => v,
        Err((status, msg)) => return json_response(status, json!({ "error": msg }), None),
    };
    let value = &parsed[field];
    let good = match cmd {
        "volume" => value.as_f64().is_some_and(|v| (0.0..=100.0).contains(&v)),
        "seek" => value.as_f64().is_some_and(|v| v.is_finite() && v >= 0.),
        "shuffle" => value.is_boolean(),
        _ => matches!(value.as_str(), Some("off" | "all" | "one")),
    };
    if !good {
        return json_response(StatusCode::BAD_REQUEST, json!({ "error": wrong }), None);
    }
    let ans = mgr.asker.ask(cmd, Some(value.clone())).await;
    if let Some(err) = ans.get("error").and_then(Value::as_str) {
        return json_response(map_asker_error(err), json!({ "error": err }), None);
    }
    json_response(StatusCode::OK, json!({ "ok": true }), None)
}

/// The current song's picture, as the player answered it: `{"cover": <base64>}`.
fn cover(answer: Value) -> Response {
    if let Some(err) = answer["error"].as_str() {
        return json_response(map_asker_error(err), json!({ "error": err }), None);
    }
    use base64::Engine;
    let picture = answer["cover"]
        .as_str()
        .and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok())
        .unwrap_or_default();
    let kind = match picture.as_slice() {
        [0xff, 0xd8, ..] => "image/jpeg",
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [b'G', b'I', b'F', ..] => "image/gif",
        [b'B', b'M', ..] => "image/bmp",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        _ => return json_response(StatusCode::NOT_FOUND, json!({ "error": "no_cover" }), None),
    };
    (
        [
            (header::CONTENT_TYPE, kind),
            (header::CACHE_CONTROL, "no-store"),
        ],
        picture,
    )
        .into_response()
}

#[test]
fn only_home_addresses_pass_on_the_network() {
    for good in [
        "192.168.1.20:8889",
        "10.0.0.2:8889",
        "172.20.1.1:8889",
        "music.local:8889",
    ] {
        assert!(is_lan_host(good, 8889), "{good}");
    }
    for bad in [
        "192.168.1.20:80",
        "192.168.1.20",
        "172.32.0.1:8889",
        "8.8.8.8:8889",
        "example.com:8889",
        ":8889",
    ] {
        assert!(!is_lan_host(bad, 8889), "{bad}");
    }
}
