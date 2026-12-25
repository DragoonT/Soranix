//! The SoundCloud sign-in: SoundCloud's own page in the user's browser, which comes back through a
//! `soranix://` link, as in the Electron version. Soranix never sees the password.
use super::*;
use std::time::Instant;

pub const SC: usize = 5;
pub const LINKS: &str = "soranix://";
const BACK: &str = "soranix://soundcloud/callback";
/// Time enough to make an account first.
const PATIENCE: Duration = Duration::from_secs(30 * 60);

/// A sign-in that waits for the browser.
pub struct Waiting {
    verifier: String,
    state: String,
    until: Instant,
}
/// The code of the sign-in that waits. Any page or program can open such a link, so it only
/// counts with that sign-in's own state; `None`: it isn't for this one.
fn code_of(link: &str, waiting: &Waiting) -> Option<Result<String, &'static str>> {
    let u = url::Url::parse(link).ok()?;
    if (u.scheme(), u.host_str(), u.path()) != ("soranix", Some("soundcloud"), "/callback") {
        return None;
    }
    let value = |k: &str| u.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
    let same = spotify_auth::constant_time_eq(value("state")?.as_bytes(), waiting.state.as_bytes());
    if !same || waiting.until < Instant::now() {
        return None;
    }
    Some(match (value("code").filter(|c| !c.is_empty()), value("error").as_deref()) {
        (Some(code), None) => Ok(code),
        (_, Some("access_denied")) => Err("You did not let Soranix in, so nothing changed."),
        _ => Err("SoundCloud did not finish the sign-in. Please try again."),
    })
}
#[cfg(windows)]
fn links(on: bool) -> Result<(), String> {
    win::soranix_links(on)
}
#[cfg(target_os = "linux")]
fn links(on: bool) -> Result<(), String> {
    linux::soranix_links(on)
}
#[cfg(not(any(windows, target_os = "linux")))]
fn links(on: bool) -> Result<(), String> {
    match on {
        true => Err("Signing in to SoundCloud is not supported on this platform yet.".into()),
        false => Ok(()),
    }
}

impl App {
    pub(super) fn sc_sign_in(self: &Rc<Self>) {
        self.status("Opening SoundCloud's sign-in page…");
        let (a, s, key) = (self.clone(), self.services.clone(), spotify_auth::new_pkce());
        let (challenge, state) = (key.challenge.clone(), key.state.clone());
        let work = async move {
            let sc = s.sc_official().ok_or("SoundCloud is not available")?;
            let page = sc.sign_in_page(BACK, &challenge, &state).await;
            page.map_err(|e| services::explain(&e))
        };
        self.services.task(work, move |page| {
            let page = match page.and_then(|p| links(true).map(|_| p)) {
                Ok(p) => p,
                Err(e) => return a.status(&e),
            };
            a.lib.sc_signing_in.replace(Some(Waiting {
                verifier: key.verifier.clone(),
                state: key.state.clone(),
                until: Instant::now() + PATIENCE,
            }));
            a.status(match catalog::open(page.as_str()) {
                true => "Sign in on SoundCloud's page in your browser, then let it open Soranix.",
                false => "Could not open your browser.",
            });
        });
    }
    /// The browser came back.
    pub(super) fn sc_came_back(self: &Rc<Self>, link: &str) {
        let answer = self.lib.sc_signing_in.borrow().as_ref().and_then(|w| code_of(link, w));
        let Some(answer) = answer else { return };
        let Some(waiting) = self.lib.sc_signing_in.take() else { return };
        let _ = links(false);
        let code = match answer {
            Ok(code) => code,
            Err(why) => return self.status(why),
        };
        self.status("Signing in to SoundCloud…");
        let (a, s) = (self.clone(), self.services.clone());
        let work = async move {
            let sc = s.sc_official().ok_or("SoundCloud is not available")?;
            let who = sc.finish(&code, &waiting.verifier, BACK).await;
            who.map_err(|e| services::explain(&e))
        };
        self.services.task(work, move |r| match r {
            Ok(name) => {
                a.forget_name(SC);
                a.services.forget_lists(SC);
                if a.svc() == SC {
                    a.service(SC)
                }
                a.flash("SIGNED IN TO SOUNDCLOUD", 3000);
                a.status(&format!("Signed in to SoundCloud as {name}"));
            }
            Err(e) => a.status(&e),
        });
    }
}

#[test]
fn only_the_waiting_sign_in_is_answered() {
    let mut w = Waiting {
        verifier: "v".into(),
        state: "right".into(),
        until: Instant::now() + Duration::from_secs(60),
    };
    let good = "soranix://soundcloud/callback?code=good&state=right";
    assert_eq!(code_of(good, &w), Some(Ok("good".into())));
    for other in [
        "soranix://soundcloud/callback?code=x&state=wrong",
        "soranix://soundcloud/callback?code=x",
        "soranix://soundcloud/other?code=x&state=right",
        "soranix://evil/callback?code=x&state=right",
        "https://soundcloud/callback?code=x&state=right",
        "soranix://",
    ] {
        assert_eq!(code_of(other, &w), None, "{other}");
    }
    let no = code_of("soranix://soundcloud/callback?error=access_denied&state=right", &w);
    assert!(no.unwrap().unwrap_err().contains("did not let"));
    assert!(code_of("soranix://soundcloud/callback?state=right", &w).unwrap().is_err());
    w.until = Instant::now();
    std::thread::sleep(Duration::from_millis(5));
    assert_eq!(code_of(good, &w), None, "too late");
}
