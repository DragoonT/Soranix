use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use md5::{Digest, Md5};
use regex::Regex;
use reqwest::header::USER_AGENT;
use serde_json::{json, Value};

const LFM_API: &str = "https://ws.audioscrobbler.com/2.0/";

pub fn sign_params(params: &BTreeMap<String, String>, secret: &str) -> String {
    let mut raw = String::new();
    for (k, v) in params {
        raw.push_str(k);
        raw.push_str(v);
    }
    raw.push_str(secret);
    hex::encode(Md5::digest(raw.as_bytes()))
}

pub struct LastFmClient {
    client: reqwest::Client,
    api_url: String,
    version: String,
    open_external: Arc<dyn Fn(&str) + Send + Sync>,
}

impl LastFmClient {
    pub fn new(
        client: reqwest::Client,
        version: impl Into<String>,
        open_external: Arc<dyn Fn(&str) + Send + Sync>,
    ) -> Self {
        Self::with_url(client, LFM_API, version, open_external)
    }

    pub fn with_url(
        client: reqwest::Client,
        api_url: &str,
        version: impl Into<String>,
        open_external: Arc<dyn Fn(&str) + Send + Sync>,
    ) -> Self {
        Self {
            client,
            api_url: api_url.to_string(),
            version: version.into(),
            open_external,
        }
    }

    async fn call(
        &self,
        method: &str,
        key: &str,
        secret: &str,
        extra: BTreeMap<String, String>,
        post: bool,
    ) -> Value {
        let mut p = BTreeMap::new();
        for (k, v) in extra {
            if !v.is_empty() {
                p.insert(k, v);
            }
        }
        p.insert("method".to_string(), method.to_string());
        p.insert("api_key".to_string(), key.to_string());
        let sig = sign_params(&p, secret);
        p.insert("api_sig".to_string(), sig);
        p.insert("format".to_string(), "json".to_string());

        let ua = format!("Soranix/{}", self.version);
        let resp = if post {
            let form: Vec<(String, String)> = p.into_iter().collect();
            self.client
                .post(&self.api_url)
                .header(USER_AGENT, ua)
                .form(&form)
                .timeout(Duration::from_secs(15))
                .send()
                .await
        } else {
            let qs = {
                let mut ser = url::form_urlencoded::Serializer::new(String::new());
                for (k, v) in &p {
                    ser.append_pair(k, v);
                }
                ser.finish()
            };
            let sep = if self.api_url.contains('?') { '&' } else { '?' };
            let url = format!("{}{sep}{qs}", self.api_url);
            self.client
                .get(&url)
                .header(USER_AGENT, ua)
                .timeout(Duration::from_secs(15))
                .send()
                .await
        };

        let r = match resp {
            Ok(r) => r,
            // Never return the full GET URL, which carries api_key, api_sig and token.
            Err(e) => return json!({ "error": "net", "message": e.without_url().to_string() }),
        };
        let status = r.status();
        let Ok(j) = r.json::<Value>().await else {
            return json!({ "error": "net", "message": format!("HTTP {}", status.as_u16()) });
        };
        if let Some(err) = j.get("error").filter(|v| !v.is_null()) {
            let msg = j.get("message").and_then(Value::as_str).unwrap_or("");
            return json!({ "error": err, "message": msg });
        }
        if !status.is_success() {
            return json!({ "error": "net", "message": format!("HTTP {}", status.as_u16()) });
        }
        j
    }

    pub async fn handle(&self, fn_name: &str, a: &Value) -> Value {
        let key = a.get("key").and_then(Value::as_str).unwrap_or("").trim();
        let secret = a.get("secret").and_then(Value::as_str).unwrap_or("").trim();
        static HEX32: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let hex32 = HEX32.get_or_init(|| Regex::new(r"^[0-9a-fA-F]{32}$").unwrap());
        if !hex32.is_match(key) || !hex32.is_match(secret) {
            return json!({ "error": "bad-key" });
        }

        match fn_name {
            "start" => {
                let j = self.call("auth.getToken", key, secret, BTreeMap::new(), false).await;
                if j.get("error").is_some() {
                    return j;
                }
                let tok = j.get("token").and_then(Value::as_str).unwrap_or("");
                if tok.is_empty() {
                    return json!({
                        "error": "net",
                        "message": "Last.fm did not return a sign-in token."
                    });
                }
                let auth_url = format!(
                    "https://www.last.fm/api/auth/?api_key={key}&token={}",
                    urlencoding::encode(tok)
                );
                (self.open_external)(&auth_url);
                json!({ "token": tok })
            }
            "finish" => {
                let mut p = BTreeMap::new();
                if let Some(tok) = a.get("token").and_then(Value::as_str) {
                    p.insert("token".to_string(), tok.to_string());
                }
                let j = self.call("auth.getSession", key, secret, p, false).await;
                if j.get("error").is_some() {
                    j
                } else {
                    json!({
                        "sk": j.pointer("/session/key").cloned().unwrap_or(Value::Null),
                        "user": j.pointer("/session/name").cloned().unwrap_or(Value::Null),
                    })
                }
            }
            "nowplaying" => {
                let sk = a.get("sk").and_then(Value::as_str).unwrap_or("");
                let s = a.get("song").unwrap_or(&Value::Null);
                let mut p = BTreeMap::new();
                p.insert("sk".to_string(), sk.to_string());
                for (dst, src) in [("artist", "artist"), ("track", "track"), ("album", "album")] {
                    if let Some(v) = s.get(src).and_then(Value::as_str) {
                        if !v.is_empty() {
                            p.insert(dst.to_string(), v.to_string());
                        }
                    }
                }
                if let Some(dur) = s.get("dur").and_then(Value::as_f64).filter(|&d| d > 0.0) {
                    p.insert(
                        "duration".to_string(),
                        (dur / 1000.0).round().to_string(),
                    );
                }
                self.call("track.updateNowPlaying", key, secret, p, true).await
            }
            "scrobble" => {
                let sk = a.get("sk").and_then(Value::as_str).unwrap_or("");
                let mut p = BTreeMap::new();
                p.insert("sk".to_string(), sk.to_string());
                if let Some(items) = a.get("items").and_then(Value::as_array) {
                    for (i, s) in items.iter().take(50).enumerate() {
                        for (dst, src) in [
                            ("artist", "artist"),
                            ("track", "track"),
                            ("album", "album"),
                        ] {
                            if let Some(v) = s.get(src).and_then(Value::as_str) {
                                if !v.is_empty() {
                                    p.insert(format!("{dst}[{i}]"), v.to_string());
                                }
                            }
                        }
                        if let Some(ts) = s.get("timestamp") {
                            if let Some(n) = ts.as_i64() {
                                p.insert(format!("timestamp[{i}]"), n.to_string());
                            } else if let Some(st) = ts.as_str() {
                                p.insert(format!("timestamp[{i}]"), st.to_string());
                            }
                        }
                        if let Some(dur) = s.get("dur").and_then(Value::as_f64).filter(|&d| d > 0.0) {
                            p.insert(
                                format!("duration[{i}]"),
                                (dur / 1000.0).round().to_string(),
                            );
                        }
                    }
                }
                self.call("track.scrobble", key, secret, p, true).await
            }
            _ => json!({ "error": "unknown" }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn network_error_never_leaks_api_key_or_token() {
        let closed = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);

        let key = "0123456789abcdef0123456789abcdef"; // not a secret
        let secret = "fedcba9876543210fedcba9876543210"; // not a secret
        let token = "SECRET_LASTFM_TOKEN_VALUE";
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let client = LastFmClient::with_url(
            http,
            &format!("http://127.0.0.1:{port}/2.0/"),
            "1.0.351",
            Arc::new(|_| {}),
        );

        let res = client
            .handle(
                "finish",
                &json!({ "key": key, "secret": secret, "token": token }),
            )
            .await;
        assert_eq!(res["error"], "net");
        let msg = res["message"].as_str().unwrap_or("");
        assert!(!msg.contains(key), "leaked api_key: {msg}");
        assert!(!msg.contains(secret), "leaked secret: {msg}");
        assert!(!msg.contains(token), "leaked token: {msg}");
        assert!(!msg.contains("api_sig"), "leaked api_sig: {msg}");
    }

    #[tokio::test]
    async fn start_with_missing_token_or_http_error_does_not_open_browser() {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = server.local_addr().unwrap();
        let serve = tokio::spawn(async move {
            for status in ["200 OK", "502 Bad Gateway"] {
                let (mut s, _) = server.accept().await.unwrap();
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
                );
                let _ = s.write_all(resp.as_bytes()).await;
            }
        });

        let opened = Arc::new(AtomicUsize::new(0));
        let opened_c = Arc::clone(&opened);
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let client = LastFmClient::with_url(
            http,
            &format!("http://{addr}/2.0/"),
            "1.0.351",
            Arc::new(move |_| {
                opened_c.fetch_add(1, Ordering::SeqCst);
            }),
        );
        let args = json!({
            "key": "0123456789abcdef0123456789abcdef", // not a secret
            "secret": "fedcba9876543210fedcba9876543210", // not a secret
        });

        for _ in 0..2 {
            let res = client.handle("start", &args).await;
            assert_eq!(res["error"], "net");
        }
        assert_eq!(opened.load(Ordering::SeqCst), 0);
        serve.await.unwrap();
    }
}
