use super::{
    cache::{Covers, Lists},
    songs::Songs,
    queue::Track,
    skin, vault,
};
use gtk::glib;
use serde_json::{json, Value};
use soranix_core::{
    error::{CoreError, CoreResult},
    http_server::{self, RunningHttpServer, StreamProxyRegistry},
    jellyfin::JellyfinClient,
    navidrome::NavidromeClient,
    pandora::PandoraClient,
    plex::PlexClient,
    radio::RadioClient,
    soundcloud::SoundCloudClient,
    tunein::TuneInClient,
    yandex::YandexClient,
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
/// Jellyfin. New services go last: these numbers are saved in settings and playlists.
pub const JF: usize = 9;
/// Yandex Music.
pub const YM: usize = 10;
pub const NAMES: [&str; 11] = [
    "Local player",
    "Navidrome",
    "Plex",
    "Radio",
    "TuneIn",
    "SoundCloud",
    "Pandora",
    "YouTube Music",
    "Spotify",
    "Jellyfin",
    "Yandex Music",
];
/// What the original's local API calls them.
pub const SHORT_NAMES: [&str; 11] = [
    "lf", "nd", "px", "rb", "ti", "sc", "pd", "ytm", "spotify", "jf", "ym",
];
pub const COLORS: [&str; 11] = [
    "#4cc9f0", "#b07cff", "#e5a00d", "#2ee6a8", "#14d8cc", "#ff9f27", "#4f7bff", "#ff0033",
    "#00e000", "#00a4dc", "#ffcc00",
];
/// The order the services are offered in.
pub const ORDER: [usize; 11] = [8, 7, 5, 1, 2, JF, 3, 6, 4, 0, YM];

/// What to tell the user about a failed call. The services' own sentences say what to do;
/// transport errors can hold an address with a login in it, so those get a plain sentence.
/// Whether there is a picture to look for: an address, or a music file with one in it.
pub fn has_picture(t: &Track) -> bool {
    let whole = t.kind != "track" && t.uri.scheme() == "file";
    match t.service {
        0 => whole || t.file.as_ref().is_some_and(|f| f.cover),
        _ => !(t.cover.is_empty() && t.thumb.is_empty()),
    }
}
/// A Pandora song whose address ran out: its station has to be asked for new ones.
pub const EXPIRED: &str = "This Pandora song ran out.";
pub fn explain(e: &CoreError) -> String {
    match e {
        CoreError::Validation(m)
        | CoreError::Auth(m)
        | CoreError::Permission(m)
        | CoreError::Unsupported(m)
        | CoreError::NotFound(m)
        | CoreError::Upstream(m)
        | CoreError::Internal(m) => m.clone(),
        CoreError::Cancelled => "Cancelled".into(),
        CoreError::Http(e) if e.is_timeout() => "The server took too long to answer.".into(),
        CoreError::Http(_) => "Could not reach the server. Check your connection.".into(),
        CoreError::Json(_) => "The server sent an answer Soranix could not read.".into(),
        CoreError::Io(e) => format!("File error: {}", e.kind()),
    }
}

pub struct Services {
    pub rt: tokio::runtime::Runtime,
    nd: Arc<NavidromeClient>,
    px: Arc<PlexClient>,
    rb: Arc<RadioClient>,
    ti: Arc<TuneInClient>,
    sc: Arc<SoundCloudClient>,
    pd: Arc<PandoraClient>,
    jf: Arc<JellyfinClient>,
    ym: Arc<YandexClient>,
    registry: Arc<StreamProxyRegistry>,
    server: tokio::sync::OnceCell<RunningHttpServer>,
    pub client: reqwest::Client,
    session: Mutex<Option<tempfile::TempDir>>,
    pub covers: Arc<Covers>,
    /// Songs that were played.
    pub songs: Arc<Songs>,
    pub lists: Lists,
}
impl Services {
    pub fn new(root: PathBuf, covers: PathBuf) -> Result<Arc<Self>, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(&root)?;
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()?;
        // Encrypted logins are kept next to the settings. Where nothing can encrypt them they
        // only last as long as the program.
        let temp = if vault::is_persistent() {
            None
        } else {
            Some(tempfile::tempdir()?)
        };
        let session = temp
            .as_ref()
            .map_or_else(|| root.clone(), |d| d.path().to_owned());
        let c = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .build()?;
        let reg = StreamProxyRegistry::new();
        let version = env!("CARGO_PKG_VERSION");
        let locker = vault::locker();
        let covers = Arc::new(Covers::new(covers));
        let old = covers.clone();
        let songs = Arc::new(Songs::new(super::cache_place("songs")));
        let kept = songs.clone();
        rt.spawn_blocking(move || {
            old.prune();
            kept.start();
            // (SoundCloud's rules: what earlier versions saved of it goes)
            super::cache::store().forget(5);
            super::cache::store().tidy()
        });
        Ok(Arc::new(Self {
            nd: NavidromeClient::new(session.clone(), locker.clone(), c.clone(), reg.clone()),
            px: PlexClient::new(
                session.clone(),
                locker.clone(),
                c.clone(),
                version,
                Arc::new(|_| {}),
            ),
            rb: RadioClient::new(root.clone(), c.clone(), version, Arc::new(|| {}), None),
            ti: TuneInClient::new(root.clone(), c.clone(), version, Arc::new(|| {}), None),
            sc: SoundCloudClient::locked(session.clone(), c.clone(), locker.clone()),
            jf: JellyfinClient::new(session.clone(), locker.clone(), c.clone(), version),
            pd: PandoraClient::new(session.clone(), locker.clone(), c.clone(), Arc::new(|| {}), None),
            ym: YandexClient::new(session, root, Some(locker), c.clone()),
            registry: reg,
            client: c,
            rt,
            server: Default::default(),
            session: Mutex::new(temp),
            covers,
            songs,
            lists: Lists::default(),
        }))
    }
    pub fn signed_in(&self, svc: usize) -> bool {
        match svc {
            1 => self.nd.signed_in(),
            2 => self.px.signed_in(),
            5 => self.sc.signed_in(),
            6 => self.pd.signed_in(),
            9 => self.jf.signed_in(),
            YM => self.ym.signed_in(),
            _ => false,
        }
    }
    pub fn clear_session_files(&self) {
        self.session.lock().unwrap().take();
    }
    /// Call a service. Lists it already gave are answered from memory for a few minutes, until
    /// something is changed there or the user reloads.
    pub async fn dispatch(&self, svc: usize, op: &str, args: Vec<Value>) -> CoreResult<Value> {
        if !Lists::cacheable(svc, op) {
            let res = self.call(svc, op, args).await;
            if res.is_ok() && !Lists::harmless(op) {
                self.forget_lists(svc)
            }
            return res;
        }
        if let Some(v) = self.lists.get(svc, op, &args) {
            return Ok(v);
        }
        let revision = self.lists.revision(svc);
        let v = self.call(svc, op, args.clone()).await?;
        self.lists.put(svc, op, &args, &v, revision);
        Ok(v)
    }
    /// Something was changed there, or the user wants to see it anew.
    pub fn forget_lists(&self, svc: usize) {
        self.lists.forget(svc);
        if svc == super::YT {
            super::cache::store().forget(svc)
        }
        if let Some(sc) = self.sc_official().filter(|_| svc == 5) {
            sc.forget()
        }
    }
    /// SoundCloud's official API.
    pub fn sc_official(&self) -> Option<&soranix_core::soundcloud_official::OfficialSoundCloud> {
        self.sc.official.as_ref()
    }
    pub fn sc_signed_in(&self) -> bool {
        self.sc.signed_in()
    }
    /// The address of the user's own server.
    pub fn base(&self, svc: usize) -> String {
        match svc {
            1 => self.nd.base(),
            2 => self.px.base(),
            JF => self.jf.base(),
            _ => String::new(),
        }
    }
    async fn call(&self, svc: usize, op: &str, args: Vec<Value>) -> CoreResult<Value> {
        match svc {
            1 => self.nd.dispatch(op, args).await,
            2 => self.px.dispatch(op, args).await,
            3 => self.rb.dispatch(op, args).await,
            4 => self.ti.dispatch(op, args).await,
            5 if op == "logout" => {
                if let Some(sc) = self.sc_official() {
                    sc.log_out().await
                }
                // (and what earlier versions kept of the website's login)
                self.sc.clear_session();
                Ok(json!(true))
            }
            5 => self.sc.dispatch(op, args).await,
            6 => self.pd.dispatch(op, args).await,
            JF => self.jf.dispatch(op, args).await,
            YM => self.ym.dispatch(op, args).await,
            _ => Err(CoreError::validation("Select a music service")),
        }
    }
    /// What to show on Discover and whether the Subsonic server lacks an album list.
    pub async fn discover(&self, service: usize) -> Result<(Value, bool), CoreError> {
        if service == 1 {
            let (shelves, missing_albums) = self.nd.home_with_availability().await?;
            return Ok((serde_json::to_value(shelves)?, missing_albums));
        }
        self.dispatch(service, "home", vec![]).await.map(|value| (value, false))
    }

    /// The address to play a song from, or why there is none.
    pub async fn resolve(&self, track: &mut Track) -> Result<url::Url, String> {
        const GONE: &str = "Stream unavailable. Check your connection or sign in again.";
        if track.service == super::YT {
            if let Some(url) = super::ytm::play(track).await {
                return Ok(url);
            }
            if super::ytm::told_to_wait() {
                return Err(super::ytm::ROBOT.into());
            }
            if track.exact_video {
                return Err("This YouTube video is unavailable.".into());
            }
            // Not available here: another version of the same song often is.
            if track.title.is_empty() || super::ytm::missing_artist(track) {
                return Err(GONE.into());
            }
            let name = super::ytm::named(track);
            return match super::catalog::sound_for(&name, None).await {
                Ok((id, url)) => {
                    // (what plays now, for when it breaks off)
                    track.id = id;
                    Ok(url)
                }
                Err(why) if why != super::ytm::ROBOT && super::ytm::for_adults(&track.id) => {
                    Err("YouTube plays this one only after an age check.".into())
                }
                Err(why) => Err(why.into()),
            };
        }
        if matches!(track.service, 1 | JF) {
            let stream = if track.service == 1 {
                self.nd.stream(&track.id).await
            } else {
                self.jf.stream(&track.id).await
            };
            let stream = stream.map_err(|e| explain(&e))?;
            let tags = stream.track;
            if !tags.title.is_empty() {
                track.title = tags.title;
            }
            if !tags.artists.is_empty() {
                track.artist = tags.artists.join(", ");
            }
            if !tags.album.is_empty() {
                track.album = tags.album;
            }
            if tags.dur > 0 {
                track.dur = tags.dur;
            }
            if !tags.img_large.is_empty() {
                track.cover = tags.img_large;
            }
            return self
                .media_uri(track.service, &stream.url)
                .await
                .ok_or_else(|| GONE.into());
        }
        let v = self
            .dispatch(track.service, "stream", vec![json!(track.id)])
            .await
            .map_err(|e| explain(&e))?;
        if v["expired"] == true {
            return Err(EXPIRED.into());
        }
        self.media_uri(track.service, v["url"].as_str().unwrap_or_default())
            .await
            .ok_or_else(|| GONE.into())
    }
    async fn media_uri(&self, service: usize, url: &str) -> Option<url::Url> {
        let mut uri = Track::stream(url)?.uri;
        if service == 1
            && uri.host_str() == Some("127.0.0.1")
            && uri.path().starts_with("/proxy/stream/")
        {
            let token = uri.path().strip_prefix("/proxy/stream/")?;
            self.registry.lookup(token)?;
            let server = self
                .server
                .get_or_try_init(|| {
                    http_server::start_media_server(self.registry.clone(), self.client.clone())
                })
                .await
                .ok()?;
            uri.set_port(Some(server.addr.port())).ok()?;
        }
        Some(uri)
    }
    /// The full-size cover.
    pub async fn cover(&self, t: &Track) -> Option<Arc<Vec<u8>>> {
        if let Some(large) = (t.service == super::catalog::YT).then(|| super::ytm::large_cover(&t.cover)).flatten() {
            if let Some(b) = self.picture(t.service, &large).await {
                return Some(b);
            }
        }
        self.picture(t.service, &t.cover).await
    }
    /// The picture of somebody who wrote a comment. It is not kept.
    pub async fn face(&self, address: &str) -> Option<Vec<u8>> {
        let uri = url::Url::parse(address).ok()?;
        let client = no_redirect_client();
        fetch_checked(
            &client,
            uri,
            Some("image/jpeg, image/png, image/*;q=0.5"),
            None,
            8 * 1024 * 1024,
            std::time::Duration::from_secs(15),
            |u| super::ytm::trusted_image_url(u.as_str()),
        )
        .await
    }
    async fn picture(&self, service: usize, address: &str) -> Option<Arc<Vec<u8>>> {
        if address.is_empty() {
            return None;
        }
        if service == 5 {
            // (SoundCloud's rules: only kept while Soranix runs)
            let key = format!("{service} {address}");
            if let Some(b) = self.covers.remembered(&key) {
                return Some(b);
            }
            let bytes = Arc::new(self.fetch(service, address).await?);
            self.covers.remember(key, bytes.clone());
            return Some(bytes);
        }
        self.covers
            .get(service, address, self.fetch(service, address))
            .await
    }
    /// The address a list picture of this size is made from.
    fn small_address(t: &Track, side: u32) -> &str {
        if side <= 32 && !t.thumb.is_empty() {
            &t.thumb
        } else {
            &t.cover
        }
    }
    fn small_key(t: &Track, side: u32) -> String {
        if t.service == 0 {
            return format!("{side} {}", t.uri);
        }
        format!("{side} {} {}", t.service, Self::small_address(t, side))
    }
    /// A list picture that is ready in memory.
    pub fn small_now(&self, t: &Track, side: u32) -> Option<Arc<Vec<u8>>> {
        self.covers.remembered(&Self::small_key(t, side))
    }
    /// The cover as `side` × `side` RGB bytes.
    pub async fn small(&self, t: &Track, side: u32) -> Option<Arc<Vec<u8>>> {
        let rgb = if t.service == 0 {
            let t = t.clone();
            let read = move || skin::decode_small(&super::local::picture(&t)?, side);
            tokio::task::spawn_blocking(read).await.ok()??
        } else {
            let bytes = self
                .picture(t.service, Self::small_address(t, side))
                .await?;
            let small = move || skin::decode_small(&bytes, side);
            tokio::task::spawn_blocking(small).await.ok()??
        };
        let rgb = Arc::new(rgb);
        self.covers.remember(Self::small_key(t, side), rgb.clone());
        Some(rgb)
    }
    async fn fetch(&self, service: usize, address: &str) -> Option<Vec<u8>> {
        if service == 1 {
            return self.nd.fetch_cover(address).await;
        }
        let signed = if service == 2 {
            self.px.sign_cover(address)?
        } else {
            address.to_owned()
        };
        let uri = self.media_uri(service, &signed).await?;
        const ACCEPT: &str = "image/jpeg, image/png, image/*;q=0.5";
        const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
        const MAX: usize = 8 * 1024 * 1024;
        if service == JF {
            let base = url::Url::parse(&self.jf.base()).ok()?;
            let client = no_redirect_client();
            return fetch_checked(&client, uri, Some(ACCEPT), None, MAX, TIMEOUT, |u| {
                u.origin() == base.origin()
            })
            .await;
        }
        if service != 2 {
            let client = no_redirect_client();
            return fetch_checked(&client, uri, Some(ACCEPT), None, MAX, TIMEOUT, is_public_url)
                .await;
        }
        let mut resp = self
            .client
            .get(uri)
            .header(reqwest::header::ACCEPT, ACCEPT)
            .timeout(TIMEOUT)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        let mut bytes = vec![];
        while let Some(chunk) = resp.chunk().await.ok()? {
            if bytes.len().saturating_add(chunk.len()) > MAX {
                return None;
            }
            bytes.extend_from_slice(&chunk)
        }
        Some(bytes)
    }
    /// The original file of a server song. `Ok(None)`: it was there already.
    /// Saves a song; true when it was not there yet.
    pub async fn download(
        &self,
        t: &Track,
        folder: PathBuf,
        percent: &(dyn Fn(u8) + Send + Sync),
    ) -> Result<(PathBuf, bool), String> {
        const FAILED: &str = "The download did not finish.";
        let file = match t.service {
            1 => self.nd.file_for(&t.id).await,
            2 => self.px.file_for(&t.id).await,
            JF => self.jf.file_for(&t.id).await,
            _ => return Err("Downloads are unavailable for this service".into()),
        }
        .map_err(|e| explain(&e))?;
        let ext = file.suffix.to_ascii_lowercase();
        if !soranix_core::local_tags::is_supported_or_known_ext(&format!(".{ext}")) {
            return Err(format!("Unknown audio format: {ext}"));
        }
        let dst = folder.join(format!("{}.{ext}", file_name(&t.label())));
        if dst.exists() {
            return Ok((dst, false));
        }
        let uri = self.media_uri(t.service, &file.url).await.ok_or(FAILED)?;
        let mut resp = self
            .client
            .get(uri)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| explain(&CoreError::Http(e)))?;
        let write = |e: std::io::Error| format!("Could not write the file: {}", e.kind());
        let mut tmp = tempfile::NamedTempFile::new_in(folder).map_err(write)?;
        let (mut len, mut last) = (0u64, 0);
        while let Some(bytes) = resp.chunk().await.map_err(|_| FAILED)? {
            len += bytes.len() as u64;
            let now = (len * 100).checked_div(file.size).unwrap_or(0).min(99) as u8;
            if now != last {
                last = now;
                percent(now)
            }
            if len > 2_147_483_648 {
                return Err("The file is larger than 2 GB.".into());
            }
            std::io::Write::write_all(&mut tmp, &bytes).map_err(write)?;
        }
        if len == 0 || file.size > 0 && file.size != len {
            return Err(FAILED.into());
        }
        match tmp.persist_noclobber(&dst) {
            Ok(_) => Ok((dst, true)),
            Err(_) if dst.exists() => Ok((dst, false)),
            Err(e) => Err(write(e.error)),
        }
    }
    pub fn task<T: Send + 'static>(
        self: &Arc<Self>,
        future: impl std::future::Future<Output = T> + Send + 'static,
        done: impl FnOnce(T) + 'static,
    ) {
        let job = self.rt.spawn(future);
        glib::MainContext::default().spawn_local(async move {
            if let Ok(value) = job.await {
                done(value)
            }
        });
    }
}
pub(super) fn no_redirect_client() -> reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            let builder = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(std::time::Duration::from_secs(10))
                .read_timeout(std::time::Duration::from_secs(30));
            #[cfg(test)]
            let builder = builder.no_proxy();
            builder.build().unwrap_or_else(|_| reqwest::Client::new())
        })
        .clone()
}
pub(super) async fn fetch_checked(
    client: &reqwest::Client,
    mut uri: url::Url,
    accept: Option<&str>,
    user_agent: Option<&str>,
    max: usize,
    timeout: std::time::Duration,
    allow: impl Fn(&url::Url) -> bool,
) -> Option<Vec<u8>> {
    for _ in 0..=5 {
        if !matches!(uri.scheme(), "http" | "https")
            || !uri.username().is_empty()
            || uri.password().is_some()
            || !allow(&uri)
        {
            return None;
        }
        let mut req = client.get(uri.clone()).timeout(timeout);
        if let Some(a) = accept {
            req = req.header(reqwest::header::ACCEPT, a);
        }
        if let Some(ua) = user_agent {
            req = req.header(reqwest::header::USER_AGENT, ua);
        }
        let mut resp = req.send().await.ok()?;
        if resp.status().is_redirection() {
            let loc = resp.headers().get(reqwest::header::LOCATION)?.to_str().ok()?;
            uri = uri.join(loc).ok()?;
            continue;
        }
        resp = resp.error_for_status().ok()?;
        let mut bytes = vec![];
        while let Some(chunk) = resp.chunk().await.ok()? {
            if bytes.len().saturating_add(chunk.len()) > max {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        return Some(bytes);
    }
    None
}
fn is_public_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (o[0] == 100 && (o[1] & 0xc0) == 64)
        || o[0] == 0
        || o[0] >= 240)
}
fn is_public_ipv6(ip: std::net::Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_ipv4(v4);
    }
    let segs = ip.segments();
    if segs[..6] == [0; 6] {
        return false;
    }
    let seg0 = segs[0];
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg0 & 0xfe00) == 0xfc00
        || (seg0 & 0xffc0) == 0xfe80
        || (seg0 & 0xffc0) == 0xfec0)
}
pub(super) fn is_public_url(uri: &url::Url) -> bool {
    match uri.host() {
        Some(url::Host::Ipv4(ip)) => is_public_ipv4(ip),
        Some(url::Host::Ipv6(ip)) => is_public_ipv6(ip),
        Some(url::Host::Domain(host)) => {
            let host = host.trim_end_matches('.');
            if host.is_empty() || host.starts_with('.') {
                return false;
            }
            if let Ok(ip) = host.parse::<std::net::IpAddr>() {
                return match ip {
                    std::net::IpAddr::V4(v4) => is_public_ipv4(v4),
                    std::net::IpAddr::V6(v6) => is_public_ipv6(v6),
                };
            }
            let lower = host.to_ascii_lowercase();
            !(lower == "localhost"
                || lower.ends_with(".localhost")
                || lower.ends_with(".local")
                || lower.ends_with(".internal")
                || lower.ends_with(".home.arpa"))
        }
        None => false,
    }
}
/// A song's name as a file name every system accepts.
pub fn file_name(label: &str) -> String {
    let name: String = label
        .chars()
        .take(120)
        .map(|c| {
            if c.is_control() || r#"/\:<>|?*""#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name
        .trim()
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    if name.is_empty() || device {
        format!("_{name}")
    } else {
        name.into()
    }
}
pub fn items(svc: usize, v: &Value) -> Vec<Track> {
    let mut rows = vec![];
    for item in v.get("items").unwrap_or(v).as_array().into_iter().flatten() {
        if item.get("items").is_some() {
            rows.extend(items(svc, item));
            continue;
        }
        let text = |k: &str| item.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let mut id = text("videoId");
        let mut kind = "track".to_owned();
        if id.is_empty() {
            id = text("id");
            kind = match text("type").as_str() {
                "album" => "album",
                "artist" => "artist",
                _ => "playlist",
            }
            .into()
        }
        if id.is_empty() {
            continue;
        }
        let artists = item["artists"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_else(|| text("sub"));
        let title = if text("title").is_empty() {
            text("name")
        } else {
            text("title")
        };
        rows.push(Track {
            cover: if text("imgLarge").is_empty() {
                text("img")
            } else {
                text("imgLarge")
            },
            thumb: if text("imgLarge").is_empty() {
                String::new()
            } else {
                text("img")
            },
            station: text("station"),
            starred: item["starred"].as_bool(),
            link: match text("link") {
                l if !l.is_empty() => l,
                _ if svc == 5 && text("url").starts_with('/') => {
                    format!("https://soundcloud.com{}", text("url"))
                }
                l => l,
            },
            service: svc,
            id,
            kind,
            title,
            artist: artists,
            album: text("album"),
            dur: item["dur"].as_u64().unwrap_or(0),
            added: item["added"].as_i64(),
            ..Track::empty()
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_names_are_safe_everywhere() {
        assert_eq!(file_name("AC/DC – \"T.N.T.\""), "AC_DC – _T.N.T._");
        assert_eq!(file_name("CON"), "_CON");
        assert_eq!(file_name("com1.live"), "_com1.live");
        assert_eq!(file_name("Wait..."), "Wait");
        assert_eq!(file_name("Wait. ."), "Wait");
        assert_eq!(file_name("CON .live"), "_CON .live");
        assert_eq!(file_name("..."), "_");
        assert_eq!(file_name(&"x".repeat(300)).len(), 120);
    }
    #[test]
    fn missing_navidrome_cover_is_only_requested_once() {
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let cover_hits = Arc::new(AtomicUsize::new(0));
        let hits = cover_hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first = req.lines().next().unwrap_or("");
                let (status, body) = if first.contains("/rest/ping") {
                    ("200 OK", r#"{"subsonic-response":{"status":"ok"}}"#)
                } else if first.contains("/rest/getCoverArt") {
                    hits.fetch_add(1, Ordering::SeqCst);
                    ("404 Not Found", "")
                } else {
                    ("404 Not Found", "")
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let c = reqwest::Client::builder().no_proxy().build().unwrap();
        let reg = StreamProxyRegistry::new();
        let locker: Arc<dyn soranix_core::storage::SecretLocker> =
            Arc::new(soranix_core::storage::NoopLocker);
        let services = Services {
            nd: NavidromeClient::new(root.clone(), locker.clone(), c.clone(), reg.clone()),
            px: PlexClient::new(root.clone(), locker.clone(), c.clone(), "1.0", Arc::new(|_| {})),
            rb: RadioClient::new(root.clone(), c.clone(), "1.0", Arc::new(|| {}), None),
            ti: TuneInClient::new(root.clone(), c.clone(), "1.0", Arc::new(|| {}), None),
            sc: SoundCloudClient::locked(root.clone(), c.clone(), locker.clone()),
            jf: JellyfinClient::new(root.clone(), locker.clone(), c.clone(), "1.0"),
            pd: PandoraClient::new(root.clone(), locker.clone(), c.clone(), Arc::new(|| {}), None),
            ym: YandexClient::new(root.clone(), root, Some(locker), c.clone()),
            registry: reg,
            client: c,
            rt,
            server: Default::default(),
            session: Mutex::new(None),
            covers: Arc::new(Covers::new(dir.path().join("covers"))),
            songs: Arc::new(Songs::new(dir.path().join("songs"))),
            lists: Lists::default(),
        };
        let cover_url = format!("{base}/rest/getCoverArt?id=missing");
        services.rt.block_on(async {
            services
                .dispatch(1, "setLogin", vec![json!(base), json!("u"), json!("p"), json!("")])
                .await
                .unwrap();
            assert!(services.fetch(1, &cover_url).await.is_none());
        });
        assert_eq!(cover_hits.load(Ordering::SeqCst), 1);
    }
    #[test]
    fn untrusted_comment_face_url_is_never_fetched() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_c = hits.clone();
        std::thread::spawn(move || {
            for _ in listener.incoming().flatten() {
                hits_c.fetch_add(1, Ordering::SeqCst);
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let c = reqwest::Client::builder().no_proxy().build().unwrap();
        let reg = StreamProxyRegistry::new();
        let locker: Arc<dyn soranix_core::storage::SecretLocker> =
            Arc::new(soranix_core::storage::NoopLocker);
        let services = Services {
            nd: NavidromeClient::new(root.clone(), locker.clone(), c.clone(), reg.clone()),
            px: PlexClient::new(root.clone(), locker.clone(), c.clone(), "1.0", Arc::new(|_| {})),
            rb: RadioClient::new(root.clone(), c.clone(), "1.0", Arc::new(|| {}), None),
            ti: TuneInClient::new(root.clone(), c.clone(), "1.0", Arc::new(|| {}), None),
            sc: SoundCloudClient::locked(root.clone(), c.clone(), locker.clone()),
            jf: JellyfinClient::new(root.clone(), locker.clone(), c.clone(), "1.0"),
            pd: PandoraClient::new(root.clone(), locker.clone(), c.clone(), Arc::new(|| {}), None),
            ym: YandexClient::new(root.clone(), root, Some(locker), c.clone()),
            registry: reg,
            client: c,
            rt,
            server: Default::default(),
            session: Mutex::new(None),
            covers: Arc::new(Covers::new(dir.path().join("covers"))),
            songs: Arc::new(Songs::new(dir.path().join("songs"))),
            lists: Lists::default(),
        };
        assert!(super::super::ytm::trusted_image_url("https://yt3.ggpht.com/avatar"));
        services.rt.block_on(async {
            for bad in [
                format!("http://{addr}/face.png"),
                format!("https://{addr}/face.png"),
                "https://evil.example/face.png".to_string(),
                "https://user@yt3.ggpht.com/avatar".to_string(),
                "https://yt3.ggpht.com:8443/avatar".to_string(),
                "https://.ggpht.com/avatar".to_string(),
            ] {
                assert!(services.face(&bad).await.is_none(), "{bad}");
            }
        });
        assert_eq!(hits.load(Ordering::SeqCst), 0);
    }
    #[test]
    fn local_network_cover_urls_are_refused_for_public_services_and_wrong_jellyfin_origins() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_c = hits.clone();
        std::thread::spawn(move || {
            for _ in listener.incoming().flatten() {
                hits_c.fetch_add(1, Ordering::SeqCst);
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let c = reqwest::Client::builder().no_proxy().build().unwrap();
        let reg = StreamProxyRegistry::new();
        let locker: Arc<dyn soranix_core::storage::SecretLocker> =
            Arc::new(soranix_core::storage::NoopLocker);
        let services = Services {
            nd: NavidromeClient::new(root.clone(), locker.clone(), c.clone(), reg.clone()),
            px: PlexClient::new(root.clone(), locker.clone(), c.clone(), "1.0", Arc::new(|_| {})),
            rb: RadioClient::new(root.clone(), c.clone(), "1.0", Arc::new(|| {}), None),
            ti: TuneInClient::new(root.clone(), c.clone(), "1.0", Arc::new(|| {}), None),
            sc: SoundCloudClient::locked(root.clone(), c.clone(), locker.clone()),
            jf: JellyfinClient::new(root.clone(), locker.clone(), c.clone(), "1.0"),
            pd: PandoraClient::new(root.clone(), locker.clone(), c.clone(), Arc::new(|| {}), None),
            ym: YandexClient::new(root.clone(), root, Some(locker), c.clone()),
            registry: reg,
            client: c,
            rt,
            server: Default::default(),
            session: Mutex::new(None),
            covers: Arc::new(Covers::new(dir.path().join("covers"))),
            songs: Arc::new(Songs::new(dir.path().join("songs"))),
            lists: Lists::default(),
        };
        assert!(is_public_url(&url::Url::parse("https://i.scdn.co/image/1").unwrap()));
        for bad in [
            "http://127.0.0.1:8889/cover.png",
            "http://localhost:8889/cover.png",
            "http://foo.localhost/cover.png",
            "http://router.local/cover.png",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/cover.png",
            "http://192.168.1.1/cover.png",
            "http://100.64.0.1/cover.png",
            "http://[::1]:8889/cover.png",
            "http://[::ffff:127.0.0.1]/cover.png",
            "http://[fe80::1]/cover.png",
            "http://[fc00::1]/cover.png",
        ] {
            assert!(!is_public_url(&url::Url::parse(bad).unwrap()), "{bad}");
        }
        let local_cover = format!("http://{addr}/cover.png");
        services.rt.block_on(async {
            for svc in [3, 4, 5, 6, super::super::YT, super::super::SP, JF, YM] {
                assert!(services.fetch(svc, &local_cover).await.is_none(), "svc {svc}");
            }
        });
        assert_eq!(hits.load(Ordering::SeqCst), 0);
    }
    #[test]
    fn redirect_to_local_network_is_never_followed() {
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicUsize, Ordering};
        let trap = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let trap_addr = trap.local_addr().unwrap();
        let trap_hits = Arc::new(AtomicUsize::new(0));
        let hits = trap_hits.clone();
        std::thread::spawn(move || {
            for _ in trap.incoming().flatten() {
                hits.fetch_add(1, Ordering::SeqCst);
            }
        });
        let hop = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let hop_base = url::Url::parse(&format!("http://{}", hop.local_addr().unwrap())).unwrap();
        std::thread::spawn(move || {
            for mut stream in hop.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first = req.lines().next().unwrap_or("");
                let resp = if first.contains(" /to-trap ") {
                    format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://{trap_addr}/secret.png\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                } else if first.contains(" /to-ok ") {
                    "HTTP/1.1 302 Found\r\nLocation: /ok.png\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_string()
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                        .to_string()
                };
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let hop_origin = hop_base.origin();
        let client = no_redirect_client();
        rt.block_on(async {
            let allow = |u: &url::Url| u.origin() == hop_origin || is_public_url(u);
            let bad = fetch_checked(
                &client,
                hop_base.join("/to-trap").unwrap(),
                None,
                None,
                1024,
                std::time::Duration::from_secs(5),
                &allow,
            )
            .await;
            assert!(bad.is_none());
            let good = fetch_checked(
                &client,
                hop_base.join("/to-ok").unwrap(),
                None,
                None,
                1024,
                std::time::Duration::from_secs(5),
                &allow,
            )
            .await;
            assert_eq!(good.as_deref(), Some(&b"ok"[..]));
        });
        assert_eq!(trap_hits.load(Ordering::SeqCst), 0);
    }
    #[test]
    fn errors_are_told_without_addresses() {
        assert_eq!(explain(&CoreError::auth("Sign in first")), "Sign in first");
        let e = CoreError::from(std::io::Error::other("C:/Users/me/secret"));
        assert!(!explain(&e).contains("secret"));
    }
    #[test]
    fn shelf_tracks_and_albums() {
        let rows = items(
            1,
            &json!([{"items":[{"videoId":"abc","title":"River","artists":["A","B"],"dur":142000},{"id":"z","type":"album","name":"Sea"}]}]),
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].label(), "A, B – River");
        assert_eq!(rows[1].kind, "album");
    }
    #[test]
    #[ignore = "requires the local private CA test server"]
    fn private_subsonic_stream() {
        let dir = tempfile::tempdir().unwrap();
        let covers = dir.path().join("covers");
        let services = Services::new(dir.path().to_owned(), covers).unwrap();
        let url = format!(
            "https://127.0.0.1:{}",
            std::env::var("TEST_HTTPS_PORT").unwrap()
        );
        let pem = std::fs::read_to_string(std::env::var("TEST_CA_PEM").unwrap()).unwrap();
        services.rt.block_on(async {
            let args = vec![json!(url), json!("test"), json!("test"), json!(pem)];
            services.dispatch(1, "setLogin", args).await.unwrap();
            let v = services
                .dispatch(1, "findPage", vec![json!("River"), json!("all")])
                .await
                .unwrap();
            let mut tracks = items(1, &v);
            let server_tags = tracks[0].label();
            tracks[0].artist.clear();
            tracks[0].title.clear();
            let url = services.resolve(&mut tracks[0]).await.unwrap();
            assert_eq!(tracks[0].label(), server_tags);
            assert_eq!(url.host_str(), Some("127.0.0.1"));
            assert!(url.query().is_none());
            let resp = services.client.get(url.clone()).send().await.unwrap();
            assert!(resp.status().is_success());
            assert!(resp.bytes().await.unwrap().starts_with(b"RIFF"));
            let (file, new) = services
                .download(&tracks[0], dir.path().to_owned(), &|_| ())
                .await
                .unwrap();
            assert!(new);
            assert!(std::fs::read(&file).unwrap().starts_with(b"RIFF"));
            std::fs::write(&file, b"existing recording").unwrap();
            let again = services.download(&tracks[0], dir.path().to_owned(), &|_| ());
            assert_eq!(again.await.unwrap(), (file.clone(), false));
            assert_eq!(std::fs::read(file).unwrap(), b"existing recording");
            services.dispatch(1, "logout", vec![]).await.unwrap();
            assert_eq!(services.client.get(url).send().await.unwrap().status(), 410);
        });
    }
}
