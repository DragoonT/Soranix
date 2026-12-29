//! Yandex Music sign-in: OAuth implicit flow in Soranix's sign-in browser window (on Windows and
//! macOS, matching Electron) plus a paste-token dialog. On Linux, where the sign-in window is not
//! used, only the paste-token dialog is shown. Tokens are stored through `vault` and never logged.

use super::*;
use gtk::ResponseType;
use soranix_core::yandex::{extract_token, OAUTH_URL};

#[cfg(not(target_os = "linux"))]
use super::sp_browser::{find_chromium_browser, free_local_port, shutdown_browser, CdpWs};
#[cfg(not(target_os = "linux"))]
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
#[cfg(not(target_os = "linux"))]
use std::time::Instant;

#[cfg(not(target_os = "linux"))]
const CANCELLED: &str = "Yandex Music sign-in was cancelled.";
#[cfg(not(target_os = "linux"))]
const NO_BROWSER: &str = "NO_BROWSER";
#[cfg(not(target_os = "linux"))]
const FOLDER: &str = "soranix-ym-sign-in-";

/// Removes any leftover temporary sign-in browser folders from an earlier interrupted run.
pub fn restore() {
    #[cfg(not(target_os = "linux"))]
    std::thread::spawn(|| {
        for f in std::fs::read_dir(std::env::temp_dir())
            .into_iter()
            .flatten()
            .flatten()
        {
            if f.file_name().to_string_lossy().starts_with(FOLDER) {
                let _ = std::fs::remove_dir_all(f.path());
            }
        }
    });
}

#[cfg(not(target_os = "linux"))]
fn is_yandex_oauth_landing(raw: &str) -> bool {
    let Ok(url) = url::Url::parse(raw) else {
        return false;
    };
    if url.scheme() != "https" || url.port().is_some() {
        return false;
    }
    let host = url.host_str().unwrap_or("");
    matches!(host, "music.yandex.ru" | "music.yandex.com")
        || (host == "oauth.yandex.ru"
            && (url.path().contains("verification_code") || url.path().contains("callback")))
}

#[cfg(not(target_os = "linux"))]
fn inspect_pages(pages: &Value) -> (Option<String>, Vec<String>) {
    let mut cdp_targets = Vec::new();
    for p in pages.as_array().into_iter().flatten() {
        if p["type"] != "page" {
            continue;
        }
        let Some(raw) = p["url"].as_str() else {
            continue;
        };
        if !is_yandex_oauth_landing(raw) {
            continue;
        }
        if raw.contains("access_token=") {
            if let Some(tok) = extract_token(raw) {
                return (Some(tok), Vec::new());
            }
        }
        if let Some(ws) = p["webSocketDebuggerUrl"].as_str() {
            cdp_targets.push(ws.to_owned());
        }
    }
    (None, cdp_targets)
}

#[cfg(not(target_os = "linux"))]
async fn read_location_token(ws_url: &str) -> Option<String> {
    let mut ws = CdpWs::connect(ws_url).await.ok()?;
    let mut quiet = |_: Value| {};
    let res = ws
        .call(
            "Runtime.evaluate",
            json!({ "expression": "location.href", "returnByValue": true }),
            &mut quiet,
        )
        .await
        .ok()?;
    let href = res.pointer("/result/value").and_then(Value::as_str)?;
    if is_yandex_oauth_landing(href) && href.contains("access_token=") {
        extract_token(href)
    } else {
        None
    }
}

#[cfg(not(target_os = "linux"))]
async fn sign_in_window(cancel: Arc<AtomicBool>) -> Result<String, &'static str> {
    let browser = find_chromium_browser().ok_or(NO_BROWSER)?;
    let folder = tempfile::Builder::new()
        .prefix(FOLDER)
        .tempdir()
        .map_err(|_| "Unable to prepare the sign-in window.")?
        .keep();
    let result = run_window(browser, &folder, &cancel).await;
    for _ in 0..20 {
        if std::fs::remove_dir_all(&folder).is_ok() || !folder.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    result
}

#[cfg(not(target_os = "linux"))]
async fn run_window(
    browser: PathBuf,
    folder: &std::path::Path,
    cancel: &AtomicBool,
) -> Result<String, &'static str> {
    let port = free_local_port()?;
    let mut window = tokio::process::Command::new(browser)
        .arg(format!("--app={OAUTH_URL}"))
        .arg(format!("--user-data-dir={}", folder.display()))
        .arg(format!("--remote-debugging-port={port}"))
        .arg("--window-size=560,760")
        .arg("--disable-sync")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "Could not open the sign-in window.")?;

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .no_proxy()
        .build()
        .map_err(|_| "Network unavailable.")?;

    let began = Instant::now();
    let mut last_ws: Option<String> = None;
    let result = 'wait: loop {
        tokio::time::sleep(Duration::from_millis(400)).await;
        if cancel.load(Ordering::Relaxed) || !matches!(window.try_wait(), Ok(None)) {
            break 'wait Err(CANCELLED);
        }
        if began.elapsed() > Duration::from_secs(600) {
            break 'wait Err("Yandex Music sign-in took too long. Try again.");
        }
        let Ok(resp) = http
            .get(format!("http://127.0.0.1:{port}/json/list"))
            .send()
            .await
        else {
            continue;
        };
        let pages: Value = resp.json().await.unwrap_or_default();
        let (found, targets) = inspect_pages(&pages);
        if let Some(tok) = found {
            break 'wait Ok(tok);
        }
        for ws_url in targets {
            last_ws = Some(ws_url.clone());
            if let Some(tok) = read_location_token(&ws_url).await {
                break 'wait Ok(tok);
            }
        }
    };

    let mut ws = match &last_ws {
        Some(p) => CdpWs::connect(p).await.ok(),
        None => None,
    };
    shutdown_browser(ws.as_mut(), &mut window).await;
    result
}

impl App {
    pub(super) fn ym_sign_in(self: &Rc<Self>) {
        #[cfg(target_os = "linux")]
        {
            self.ym_paste_token(false);
        }
        #[cfg(not(target_os = "linux"))]
        {
            let cancel = Arc::new(AtomicBool::new(false));
            if let Some(old) = self.lib.ym_signing_in.replace(Some(cancel.clone())) {
                old.store(true, Ordering::Relaxed);
            }
            self.status(
                "Sign in on Yandex's page in the window that opens. It closes by itself.",
            );
            let (a, mine) = (self.clone(), cancel.clone());
            self.services.task(sign_in_window(cancel), move |res| {
                let current = a
                    .lib
                    .ym_signing_in
                    .borrow()
                    .as_ref()
                    .is_some_and(|c| Arc::ptr_eq(c, &mine));
                if !current {
                    return;
                }
                a.lib.ym_signing_in.take();
                match res {
                    Ok(token) => a.ym_finish_token(token),
                    Err(NO_BROWSER) => a.ym_paste_token(true),
                    Err(msg) => a.status(msg),
                }
            });
        }
    }

    /// Shows the paste-token dialog with Soranix's own frame, buttons, and skin.
    pub(super) fn ym_paste_token(self: &Rc<Self>, no_browser: bool) {
        let lang = self.language();
        let tr = |s: &str| popup::tr(lang, s);
        let title = if vault::PERSISTENT {
            tr("Connect to Yandex Music")
        } else {
            format!("{} · {}", tr("Connect to Yandex Music"), tr("This session"))
        };
        let cancel = tr("Cancel");
        let cont = tr("Continue");
        let d = gtk::Dialog::with_buttons(
            Some(&title),
            Some(self.front()),
            gtk::DialogFlags::MODAL,
            &[
                (cancel.as_str(), ResponseType::Cancel),
                (cont.as_str(), ResponseType::Accept),
            ],
        );
        let body = d.content_area();
        body.set_spacing(8);

        let intro = if no_browser {
            tr("No supported browser was found for the sign-in window. Open the Yandex sign-in page in your browser, sign in, and paste the address or token below.")
        } else {
            tr("Open the Yandex sign-in page in your browser, sign in, then paste the token or the full address bar link below.")
        };
        let note = gtk::Label::new(Some(&intro));
        note.set_line_wrap(true);
        note.set_max_width_chars(56);
        note.set_xalign(0.);
        body.add(&note);

        let open_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let open_btn = button(&tr("Open Yandex sign-in page"), || {
            catalog::open(OAUTH_URL);
        });
        open_row.pack_start(&open_btn, false, false, 0);
        body.add(&open_row);

        let entry = gtk::Entry::new();
        entry.set_width_chars(46);
        entry.set_placeholder_text(Some(&tr("Yandex token")));
        entry.set_visibility(false);
        entry.set_activates_default(true);
        body.add(&entry);

        bars::wear(&d);
        classic_responses(&d);
        d.set_default_response(ResponseType::Accept);
        d.show_all();
        entry.grab_focus();
        let ok = d.run() == ResponseType::Accept;
        let raw = entry.text().to_string();
        d.hide();
        d.close();
        if !ok {
            return;
        }
        self.ym_finish_token(raw);
    }

    fn ym_finish_token(self: &Rc<Self>, raw: String) {
        let Some(token) = extract_token(&raw) else {
            self.status("Paste a valid Yandex Music token or sign-in link.");
            return;
        };
        self.status("Connecting to Yandex Music…");
        let (a, s) = (self.clone(), self.services.clone());
        self.services.task(
            async move { s.dispatch(YM, "setToken", vec![json!(token)]).await },
            move |res| match res {
                Ok(v) => {
                    let name = v["name"].as_str().unwrap_or("Yandex Music").to_owned();
                    a.forget_name(YM);
                    a.services.forget_lists(YM);
                    if a.svc() == YM {
                        a.service(YM);
                    }
                    a.flash("SIGNED IN TO YANDEX MUSIC", 3000);
                    a.status(&format!("Signed in to Yandex Music as {name}"));
                }
                Err(e) => a.status(&services::explain(&e)),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ym_token_parser_extracts_redirect_and_raw_tokens() {
        assert_eq!(
            extract_token("https://music.yandex.ru/#access_token=y0_SampleToken12345&expires_in=1") // not a secret
                .as_deref(),
            Some("y0_SampleToken12345")
        );
        assert_eq!(
            extract_token("OAuth y0_SampleToken12345").as_deref(),
            Some("y0_SampleToken12345")
        );
        assert_eq!(
            extract_token("y0_SampleToken12345").as_deref(),
            Some("y0_SampleToken12345")
        );
        assert_eq!(extract_token("not valid token"), None);
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn ym_inspect_pages_captures_token_from_redirect_url() {
        let pages = json!([
            {
                "type": "page",
                "url": "https://music.yandex.ru/#access_token=y0_CapturedToken999&token_type=bearer", // not a secret
                "webSocketDebuggerUrl": "ws://127.0.0.1:9999/devtools/page/1"
            }
        ]);
        let (tok, targets) = inspect_pages(&pages);
        assert_eq!(tok.as_deref(), Some("y0_CapturedToken999"));
        assert!(targets.is_empty());

        let landed = json!([
            {
                "type": "page",
                "url": "https://music.yandex.ru/",
                "webSocketDebuggerUrl": "ws://127.0.0.1:9999/devtools/page/2"
            }
        ]);
        let (tok2, targets2) = inspect_pages(&landed);
        assert!(tok2.is_none());
        assert_eq!(targets2, vec!["ws://127.0.0.1:9999/devtools/page/2"]);

        let untrusted = json!([
            {
                "type": "page",
                "url": "https://evil.example/#access_token=y0_ForeignToken999&token_type=bearer", // not a secret
                "webSocketDebuggerUrl": "ws://127.0.0.1:9999/devtools/page/3"
            },
            {
                "type": "page",
                "url": "http://music.yandex.ru/#access_token=y0_PlainHttpToken999&token_type=bearer", // not a secret
                "webSocketDebuggerUrl": "ws://127.0.0.1:9999/devtools/page/4"
            }
        ]);
        let (tok3, targets3) = inspect_pages(&untrusted);
        assert!(tok3.is_none());
        assert!(targets3.is_empty());
    }
}
