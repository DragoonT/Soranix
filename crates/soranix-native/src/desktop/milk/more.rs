//! "Get MilkDrop presets": browse Butterchurn's preset collection (MIT), try any preset in
//! MilkDrop before keeping it, add one or all matching presets to the user's presets folder,
//! and take added presets off again.
use super::{super::lyrics::window, super::*, draw, list, preset, run};
use glib::{ControlFlow, Propagation};
use gtk::gdk::{self, keys::constants as key};
use rand::seq::SliceRandom;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::Read,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        OnceLock,
    },
    time::{SystemTime, UNIX_EPOCH},
};

const PACK: &str = "butterchurn-presets@2.4.7";
/// The exact two jsDelivr addresses used by Electron (and no other).
const CATALOG_URL: &str = "https://data.jsdelivr.com/v1/package/npm/butterchurn-presets@2.4.7";
const PRESET_BASE: &str = "https://cdn.jsdelivr.net/npm/butterchurn-presets@2.4.7/presets/converted/";
/// At most 2 MB per preset, enforced on download and when reading saved presets from disk.
pub(super) const MAX_PRESET_BYTES: usize = 2 * 1024 * 1024;
const MAX_CATALOG_BYTES: usize = 4 * 1024 * 1024;
const WEEK_SECS: u64 = 7 * 86_400;
const AT_ONCE: usize = 4;
const CONFIRM_ABOVE: usize = 20;
const TRIED_CAP: usize = 16;
const NAME: &str = "GET MILKDROP PRESETS";

#[derive(Clone, Debug)]
struct Sources {
    catalog: String,
    preset_base: String,
}
impl Sources {
    fn live() -> Self {
        Self {
            catalog: CATALOG_URL.to_owned(),
            preset_base: PRESET_BASE.to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PresetError {
    Network,
    TooBig,
    Broken,
    SaveFailed,
}
impl PresetError {
    fn message(self) -> &'static str {
        match self {
            Self::Network => "Could not get the preset. Check your connection.",
            Self::TooBig => "This preset is too big.",
            Self::Broken => "This preset can't be read.",
            Self::SaveFailed => "The preset could not be saved.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    BuiltIn,
    Added,
    New,
}
impl Kind {
    fn badge(self) -> &'static str {
        match self {
            Self::BuiltIn => "in Soranix",
            Self::Added => "added",
            Self::New => "new",
        }
    }
    fn is_owned(self) -> bool {
        !matches!(self, Self::New)
    }
}

#[derive(Clone, Debug)]
struct PresetRow {
    name: String,
    lower: String,
    safe: Option<String>,
    kind: Kind,
}

#[derive(Serialize, Deserialize)]
struct CachedCatalog {
    pack: String,
    at: u64,
    names: Vec<String>,
}

/// Dedicated HTTP client with redirects disabled so requests can never leave the two hosts.
fn http_client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(30))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new())
        })
        .clone()
}

fn tr_fmt(lang: usize, key: &str, args: &[&str]) -> String {
    let mut out = popup::tr(lang, key);
    for (i, val) in args.iter().enumerate() {
        out = out.replace(&format!("__I18N_{i}__"), val);
    }
    out
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The presets that this MilkDrop shows well, each with the beginning of its file's SHA-256. Made
/// by scripts/milk-list.py. The package never changes, so other bytes are not the preset.
fn known() -> &'static HashMap<&'static str, &'static str> {
    static KNOWN: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let packed: &[u8] = include_bytes!("../../../assets/milkdrop/more.txt.gz");
        let mut text = String::new();
        let _ = flate2::read::GzDecoder::new(packed).read_to_string(&mut text);
        String::leak(text).lines().filter_map(|l| l.split_once('\t')).map(|(print, name)| (name, print)).collect()
    })
}
/// Whether these are the bytes the known list means.
fn is_the_known(name: &str, bytes: &[u8]) -> bool {
    let is = format!("{:x}", Sha256::digest(bytes));
    known().get(name).is_none_or(|print| print.len() >= 24 && is.starts_with(print))
}

// ---- safe file names and storage --------------------------------------------------------------

fn is_windows_reserved(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || matches!(
            upper.as_bytes(),
            [b'C', b'O', b'M', b'0'..=b'9'] | [b'L', b'P', b'T', b'0'..=b'9']
        )
}

fn strip_json_suffix(s: &str) -> &str {
    s.len()
        .checked_sub(5)
        .filter(|&i| s.is_char_boundary(i) && s[i..].eq_ignore_ascii_case(".json"))
        .map_or(s, |i| &s[..i])
}

/// Turns a preset name into a safe file stem (no extension) for Windows, macOS, and Linux.
fn safe_name(raw: &str) -> Option<String> {
    let stripped = strip_json_suffix(raw.trim());
    let mut out = String::with_capacity(stripped.len());
    for ch in stripped.chars() {
        let bad = ch.is_control()
            || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*');
        out.push(if bad { '_' } else { ch });
    }
    // Windows silently trims trailing dots and spaces from file names.
    let trimmed = out.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() || trimmed.chars().count() > 180 || trimmed.chars().all(|c| c == '.') {
        return None;
    }
    let mut safe = if trimmed.starts_with('.') {
        format!("_{trimmed}")
    } else {
        trimmed.to_owned()
    };
    let head = safe.split('.').next().unwrap_or("");
    if is_windows_reserved(head) {
        safe.insert(0, '_');
    }
    if safe.chars().count() > 180 {
        return None;
    }
    Some(safe)
}

/// Where the user's added presets are kept.
fn folder() -> PathBuf {
    root().join("milkdrop")
}

/// Where the catalog list is cached for a week.
fn cache_file() -> PathBuf {
    cache_place("milkdrop-catalog.json")
}

/// The saved file for an added preset, if it exists. Rejects paths so `.milk` files are untouched.
pub fn file(id: &str) -> Option<PathBuf> {
    file_in(&folder(), id)
}

fn file_in(dir: &Path, id: &str) -> Option<PathBuf> {
    if id.contains(['/', '\\', ':', '\0']) {
        return None;
    }
    let stem = safe_name(id)?;
    let path = dir.join(format!("{stem}.json"));
    (path.parent() == Some(dir) && path.is_file()).then_some(path)
}

/// The names of the user's added presets, restored at every start.
pub fn kept() -> Vec<String> {
    kept_in(&folder())
}

fn kept_in(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let stem = strip_json_suffix(&name);
        if stem.len() == name.len() || stem.is_empty() {
            continue;
        }
        if safe_name(stem).as_deref() == Some(stem) {
            out.push(stem.to_owned());
        }
    }
    out.sort_by_cached_key(|s| s.to_lowercase());
    out
}

fn save_preset_in(dir: &Path, name: &str, bytes: &[u8]) -> Result<String, PresetError> {
    let stem = safe_name(name).ok_or(PresetError::Broken)?;
    std::fs::create_dir_all(dir).map_err(|_| PresetError::SaveFailed)?;
    let path = dir.join(format!("{stem}.json"));
    if path.parent() != Some(dir) {
        return Err(PresetError::Broken);
    }
    soranix_core::storage::write_private_file(&path, bytes).map_err(|_| PresetError::SaveFailed)?;
    Ok(stem)
}

/// Deletes an added preset from the user's presets folder, returning its saved stem on success.
pub(super) fn remove(name: &str) -> Option<String> {
    remove_in(&folder(), name)
}

fn remove_in(dir: &Path, name: &str) -> Option<String> {
    let stem = safe_name(name)?;
    let path = dir.join(format!("{stem}.json"));
    if path.parent() != Some(dir) || !path.is_file() {
        return None;
    }
    std::fs::remove_file(&path).ok()?;
    Some(stem)
}

// ---- catalog, network fetching, and untrusted preset validation -------------------------------

async fn read_limited(mut resp: reqwest::Response, max: usize) -> Result<Vec<u8>, PresetError> {
    if resp.content_length().is_some_and(|n| n > max as u64) {
        return Err(PresetError::TooBig);
    }
    let mut buf = Vec::new();
    while let Some(part) = resp.chunk().await.map_err(|_| PresetError::Network)? {
        if buf.len().saturating_add(part.len()) > max {
            return Err(PresetError::TooBig);
        }
        buf.extend_from_slice(&part);
    }
    Ok(buf)
}

/// Reads the jsDelivr package tree and extracts preset names under `presets/converted/*.json`.
fn parse_catalog_json(bytes: &[u8]) -> Result<Vec<String>, PresetError> {
    let root: Value = serde_json::from_slice(bytes).map_err(|_| PresetError::Broken)?;
    let presets = root
        .get("files")
        .and_then(Value::as_array)
        .and_then(|arr| arr.iter().find(|f| f.get("name").and_then(Value::as_str) == Some("presets")));
    let converted = presets
        .and_then(|p| p.get("files"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.iter().find(|f| f.get("name").and_then(Value::as_str) == Some("converted")));
    let files = converted
        .and_then(|c| c.get("files"))
        .and_then(Value::as_array)
        .ok_or(PresetError::Broken)?;

    let mut seen = HashSet::new();
    let mut names = Vec::with_capacity(files.len());
    for entry in files {
        if entry.get("type").and_then(Value::as_str) != Some("file") {
            continue;
        }
        let Some(raw) = entry.get("name").and_then(Value::as_str) else {
            continue;
        };
        let name = strip_json_suffix(raw);
        if name.len() == raw.len() || name.is_empty() || name.contains(['/', '\\', '\0']) {
            continue;
        }
        if seen.insert(name.to_owned()) {
            names.push(name.to_owned());
        }
    }
    if names.is_empty() {
        return Err(PresetError::Broken);
    }
    Ok(names)
}

fn load_catalog_cache(path: &Path, now_secs: u64) -> Option<Vec<String>> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_CATALOG_BYTES as u64 + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > MAX_CATALOG_BYTES {
        return None;
    }
    let cached: CachedCatalog = serde_json::from_slice(&bytes).ok()?;
    let fresh = cached.pack == PACK
        && !cached.names.is_empty()
        && cached.at <= now_secs.saturating_add(300)
        && now_secs.saturating_sub(cached.at) < WEEK_SECS;
    fresh.then_some(cached.names)
}

fn save_catalog_cache(path: &Path, names: &[String], now_secs: u64) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let cached = CachedCatalog {
        pack: PACK.to_owned(),
        at: now_secs,
        names: names.to_vec(),
    };
    if let Ok(bytes) = serde_json::to_vec(&cached) {
        let _ = soranix_core::storage::write_private_file(path, &bytes);
    }
}

async fn catalog_from(
    client: reqwest::Client,
    sources: Sources,
    cache_path: PathBuf,
    now_secs: u64,
) -> Result<Vec<String>, PresetError> {
    let read_path = cache_path.clone();
    let cached = tokio::task::spawn_blocking(move || load_catalog_cache(&read_path, now_secs))
        .await
        .ok()
        .flatten();
    if let Some(names) = cached {
        return Ok(names);
    }
    let resp = client
        .get(&sources.catalog)
        .send()
        .await
        .map_err(|_| PresetError::Network)?;
    if !resp.status().is_success() {
        return Err(PresetError::Network);
    }
    let bytes = read_limited(resp, MAX_CATALOG_BYTES).await?;
    let names = parse_catalog_json(&bytes)?;
    let write_names = names.clone();
    let _ = tokio::task::spawn_blocking(move || save_catalog_cache(&cache_path, &write_names, now_secs))
        .await;
    Ok(names)
}

fn preset_url(base: &str, name: &str) -> Option<url::Url> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
        return None;
    }
    let file = format!("{name}.json");
    let encoded = urlencoding::encode(&file);
    let slash = if base.ends_with('/') { "" } else { "/" };
    url::Url::parse(&format!("{base}{slash}{encoded}")).ok()
}

/// Parses raw Butterchurn preset JSON through MilkDrop's own reader.
pub(super) fn parse_preset(bytes: &[u8]) -> Result<preset::Preset, String> {
    let val: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    preset::from_value(&val)
}

/// Validates an untrusted preset through the same reader, compiler, and runtime limits as all
/// other presets (must be called off the UI and drawing threads).
fn validate_preset(bytes: &[u8]) -> Result<(), PresetError> {
    if bytes.len() > MAX_PRESET_BYTES {
        return Err(PresetError::TooBig);
    }
    let parsed = parse_preset(bytes).map_err(|_| PresetError::Broken)?;
    let now = run::Now {
        frame: 0,
        time: 0.0,
        fps: 30.0,
        loud: [1.0; 3],
        soft: [1.0; 3],
        size: run::Size { w: 512, h: 512 },
    };
    draw::Ready::new(parsed, now, 1).map_err(|_| PresetError::Broken)?;
    Ok(())
}

async fn fetch_and_validate(
    client: &reqwest::Client,
    sources: &Sources,
    name: &str,
) -> Result<Vec<u8>, PresetError> {
    let url = preset_url(&sources.preset_base, name).ok_or(PresetError::Broken)?;
    let resp = client.get(url).send().await.map_err(|_| PresetError::Network)?;
    if !resp.status().is_success() {
        return Err(PresetError::Network);
    }
    let bytes = read_limited(resp, MAX_PRESET_BYTES).await?;
    if !is_the_known(name, &bytes) {
        return Err(PresetError::Broken);
    }
    tokio::task::spawn_blocking(move || {
        validate_preset(&bytes)?;
        Ok(bytes)
    })
    .await
    .map_err(|_| PresetError::Broken)?
}

#[derive(Debug)]
enum BatchEvent {
    One {
        name: String,
        saved: Option<String>,
        done: usize,
        total: usize,
    },
    Finished {
        added: usize,
        total: usize,
        cancelled: bool,
    },
}

/// Downloads and validates a list of presets concurrently, skipping any that fail or exceed 2 MB.
async fn add_many(
    client: reqwest::Client,
    sources: Sources,
    dir: PathBuf,
    names: Vec<String>,
    cancel: Arc<AtomicBool>,
    tx: Option<std::sync::mpsc::Sender<BatchEvent>>,
) -> (usize, usize, bool) {
    let total = names.len();
    let names = Arc::new(names);
    let sources = Arc::new(sources);
    let dir = Arc::new(dir);
    let next = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicUsize::new(0));
    let added = Arc::new(AtomicUsize::new(0));
    let workers = AT_ONCE.min(total.max(1));
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let (client, sources, dir, names, cancel, next, done, added, tx) = (
            client.clone(),
            sources.clone(),
            dir.clone(),
            names.clone(),
            cancel.clone(),
            next.clone(),
            done.clone(),
            added.clone(),
            tx.clone(),
        );
        handles.push(tokio::spawn(async move {
            loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let idx = next.fetch_add(1, Ordering::Relaxed);
                let Some(name) = names.get(idx) else {
                    break;
                };
                let saved = match fetch_and_validate(&client, &sources, name).await {
                    Ok(bytes) => {
                        let dir_c = (*dir).clone();
                        let name_c = name.clone();
                        tokio::task::spawn_blocking(move || save_preset_in(&dir_c, &name_c, &bytes))
                            .await
                            .ok()
                            .and_then(Result::ok)
                    }
                    Err(_) => None,
                };
                if saved.is_some() {
                    added.fetch_add(1, Ordering::Relaxed);
                }
                let finished = done.fetch_add(1, Ordering::Relaxed) + 1;
                if let Some(tx) = &tx {
                    let _ = tx.send(BatchEvent::One {
                        name: name.clone(),
                        saved,
                        done: finished,
                        total,
                    });
                }
            }
        }));
    }
    for h in handles {
        let _ = h.await;
    }
    let added = added.load(Ordering::Relaxed);
    let cancelled = cancel.load(Ordering::Relaxed);
    if let Some(tx) = &tx {
        let _ = tx.send(BatchEvent::Finished {
            added,
            total,
            cancelled,
        });
    }
    (added, total, cancelled)
}

// ---- row sorting and search -------------------------------------------------------------------

fn build_rows(names: Vec<String>, kept_stems: &HashSet<String>) -> Vec<PresetRow> {
    let mut rows: Vec<PresetRow> = names
        .into_iter()
        .map(|name| {
            let safe = safe_name(&name);
            let kind = if list::is_own(&name) {
                Kind::BuiltIn
            } else if safe.as_ref().is_some_and(|s| kept_stems.contains(s)) {
                Kind::Added
            } else {
                Kind::New
            };
            let lower = name.to_lowercase();
            PresetRow {
                name,
                lower,
                safe,
                kind,
            }
        })
        .collect();
    sort_rows(&mut rows);
    rows
}

/// Unowned ("new") presets come first so they are easy to discover. In each group come first those
/// that begin with a letter, whatever signs are in front of it.
fn sort_rows(rows: &mut [PresetRow]) {
    rows.sort_by_cached_key(|r| {
        let name = r.lower.trim_start_matches(|c: char| !c.is_alphanumeric()).to_owned();
        (r.kind.is_owned(), !name.starts_with(char::is_alphabetic), name, r.lower.clone())
    });
}

fn filter_rows(rows: &[PresetRow], query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return (0..rows.len()).collect();
    }
    rows.iter()
        .enumerate()
        .filter(|(_, r)| words.iter().all(|w| r.lower.contains(w)))
        .map(|(i, _)| i)
        .collect()
}

// ---- GTK window -------------------------------------------------------------------------------

struct More {
    win: gtk::Window,
    search: gtk::Entry,
    list: gtk::TreeView,
    says: gtk::Label,
    add_btn: gtk::Button,
    remove_btn: gtk::Button,
    add_all_btn: gtk::Button,
    all: RefCell<Vec<PresetRow>>,
    shown: RefCell<Vec<usize>>,
    selected: RefCell<Option<usize>>,
    /// Bounded in-window memory cache of validated bytes so Add after Try needs no second fetch.
    tried: RefCell<VecDeque<(String, Vec<u8>)>>,
    /// Goes up with every click so only the latest try/add result updates the window.
    asked: Cell<u32>,
    batch_cancel: RefCell<Option<Arc<AtomicBool>>>,
    closed: Arc<AtomicBool>,
    filling: Cell<bool>,
}

impl More {
    fn is_batching(&self) -> bool {
        self.batch_cancel.borrow().is_some()
    }
    fn remember_tried(&self, name: &str, bytes: Vec<u8>) {
        let mut cache = self.tried.borrow_mut();
        cache.retain(|(n, _)| n != name);
        if cache.len() >= TRIED_CAP {
            cache.pop_front();
        }
        cache.push_back((name.to_owned(), bytes));
    }
    fn get_tried(&self, name: &str) -> Option<Vec<u8>> {
        self.tried
            .borrow()
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, b)| b.clone())
    }
    fn visible_new_names(&self) -> Vec<String> {
        let all = self.all.borrow();
        let shown = self.shown.borrow();
        shown
            .iter()
            .filter_map(|&idx| all.get(idx))
            .filter(|r| r.kind == Kind::New)
            .map(|r| r.name.clone())
            .collect()
    }
    /// Any of the presets in the list that isn't there yet.
    fn any_new(&self) -> Option<usize> {
        let (all, shown) = (self.all.borrow(), self.shown.borrow());
        let new = |i: &usize| all.get(*i).is_some_and(|r| r.kind == Kind::New);
        let new: Vec<usize> = shown.iter().copied().filter(new).collect();
        new.choose(&mut rand::thread_rng()).copied()
    }
    fn missing_counts(&self) -> (usize, usize, usize) {
        let all = self.all.borrow();
        let shown = self.shown.borrow();
        let total = all.len();
        let shown_missing = shown
            .iter()
            .filter_map(|&idx| all.get(idx))
            .filter(|r| r.kind == Kind::New)
            .count();
        let total_missing = all.iter().filter(|r| r.kind == Kind::New).count();
        (shown_missing, total_missing, total)
    }
    fn update_buttons(&self, lang: usize) {
        let batching = self.is_batching();
        let (shown_missing, _, _) = self.missing_counts();
        if batching {
            self.add_all_btn.set_label(&popup::tr(lang, "Stop"));
            self.add_all_btn.set_sensitive(true);
        } else if shown_missing > 0 {
            self.add_all_btn.set_label(&tr_fmt(
                lang,
                "Add all __I18N_0__",
                &[&shown_missing.to_string()],
            ));
            self.add_all_btn.set_sensitive(true);
        } else {
            self.add_all_btn.set_label(&popup::tr(lang, "Add all"));
            self.add_all_btn.set_sensitive(false);
        }
        self.add_all_btn.queue_draw();

        let sel_kind = self
            .selected
            .borrow()
            .and_then(|idx| self.all.borrow().get(idx).map(|r| r.kind));
        match sel_kind {
            Some(Kind::Added) => {
                self.add_btn.hide();
                self.remove_btn.show();
                self.remove_btn.set_sensitive(!batching);
                self.remove_btn.queue_draw();
            }
            Some(Kind::New) => {
                self.remove_btn.hide();
                self.add_btn.show();
                self.add_btn.set_sensitive(!batching);
                self.add_btn.queue_draw();
            }
            _ => {
                self.remove_btn.hide();
                self.add_btn.show();
                self.add_btn.set_sensitive(false);
                self.add_btn.queue_draw();
            }
        }
    }
    fn show_summary(&self, lang: usize) {
        let (shown_missing, total_missing, total) = self.missing_counts();
        let query = self.search.text().to_string();
        let trimmed = query.trim();
        let shown_len = self.shown.borrow().len();
        let text = if total == 0 {
            String::new()
        } else if shown_len == 0 && !trimmed.is_empty() {
            tr_fmt(lang, "No presets match \"__I18N_0__\".", &[trimmed])
        } else if total_missing == 0 {
            tr_fmt(lang, "You have all __I18N_0__ presets.", &[&total.to_string()])
        } else if !trimmed.is_empty() {
            tr_fmt(
                lang,
                "__I18N_0__ presets you don't have yet, of __I18N_1__.",
                &[&shown_missing.to_string(), &shown_len.to_string()],
            )
        } else {
            tr_fmt(
                lang,
                "__I18N_0__ presets you don't have yet, of __I18N_1__.",
                &[&total_missing.to_string(), &total.to_string()],
            )
        };
        self.says.set_text(&text);
    }
    /// Populates a detached `ListStore` and swaps it into the fixed-height `TreeView` in one shot.
    fn fill(&self, lang: usize, update_summary: bool) {
        let query = self.search.text().to_string();
        let shown = {
            let all = self.all.borrow();
            filter_rows(&all, &query)
        };
        let prev = *self.selected.borrow();
        let new_pos = prev.and_then(|idx| shown.iter().position(|&i| i == idx));
        let store = gtk::ListStore::new(&[glib::Type::STRING; 3]);
        {
            let all = self.all.borrow();
            let b_in = popup::tr(lang, Kind::BuiltIn.badge());
            let b_add = popup::tr(lang, Kind::Added.badge());
            let b_new = popup::tr(lang, Kind::New.badge());
            for &idx in &shown {
                let row = &all[idx];
                let badge = match row.kind {
                    Kind::BuiltIn => b_in.as_str(),
                    Kind::Added => b_add.as_str(),
                    Kind::New => b_new.as_str(),
                };
                store.insert_with_values(
                    None,
                    &[
                        (0, &row.name),
                        (1, &badge),
                        (2, &glib::markup_escape_text(&row.name)),
                    ],
                );
            }
        }
        self.shown.replace(shown);
        self.filling.set(true);
        self.list.set_model(Some(&store));
        if let Some(pos) = new_pos {
            let path = gtk::TreePath::from_indicesv(&[pos as i32]);
            self.list.selection().select_path(&path);
        } else {
            self.selected.replace(None);
        }
        self.filling.set(false);
        self.update_buttons(lang);
        if update_summary && !self.is_batching() {
            self.show_summary(lang);
        }
    }
    /// Updates a single row's badge in place without rebuilding all 1,700 rows.
    fn set_kind(&self, lang: usize, all_idx: usize, kind: Kind) {
        {
            let mut all = self.all.borrow_mut();
            let Some(row) = all.get_mut(all_idx) else {
                return;
            };
            row.kind = kind;
        }
        let pos = self.shown.borrow().iter().position(|&i| i == all_idx);
        let store = self
            .list
            .model()
            .and_then(|m| m.downcast::<gtk::ListStore>().ok());
        if let (Some(pos), Some(store)) = (pos, store) {
            if let Some(iter) = store.iter_nth_child(None, pos as i32) {
                let badge = popup::tr(lang, kind.badge());
                store.set_value(&iter, 1, &badge.to_value());
            }
        }
        self.update_buttons(lang);
    }
    fn set_kind_by_name(&self, lang: usize, name: &str, kind: Kind) {
        let all_idx = self.all.borrow().iter().position(|r| r.name == name);
        if let Some(idx) = all_idx {
            self.set_kind(lang, idx, kind);
        }
    }
}

fn confirm_add_all(
    app: &Rc<App>,
    parent: &gtk::Window,
    count: usize,
    on_yes: impl Fn() + 'static,
) {
    const CONFIRM_NAME: &str = "ADD ALL PRESETS";
    if let Some(old) = window::opened(CONFIRM_NAME, Path::new("")) {
        old.close();
    }
    let lang = app.language();
    let tr = |s: &str| popup::tr(lang, s);
    let mb = ((count as f64 * 7.5) / 1000.0).round().max(1.0) as usize;
    let msg = tr_fmt(
        lang,
        "Download __I18N_0__ presets (about __I18N_1__ MB) into your presets folder?",
        &[&count.to_string(), &mb.to_string()],
    );
    let (dlg, body) = window::window(app, CONFIRM_NAME, Path::new(""), 128);
    dlg.set_title(&tr(NAME));
    dlg.set_transient_for(Some(parent));
    dlg.set_modal(true);
    let note = window::label(&body, "lyr-note", &msg, [15, 34, 490]);
    note.set_ellipsize(gtk::pango::EllipsizeMode::None);
    note.set_line_wrap(true);
    note.set_max_width_chars(1);

    let dlg_yes = dlg.downgrade();
    let yes = window::press(&tr("Add all"), window::Face::Gold, move || {
        if let Some(d) = dlg_yes.upgrade() {
            d.close();
        }
        on_yes();
    });
    put(&body, &yes, 303, 86, 114, 28);
    let dlg_no = dlg.downgrade();
    let no = window::press(&tr("Cancel"), window::Face::Silver, move || {
        if let Some(d) = dlg_no.upgrade() {
            d.close();
        }
    });
    put(&body, &no, 425, 86, 80, 28);
    dlg.connect_key_press_event(|d, e| {
        if e.keyval() == key::Escape {
            d.close();
            return Propagation::Stop;
        }
        Propagation::Proceed
    });
    dlg.show_all();
}

impl App {
    /// Tries a new preset in MilkDrop without saving it, or plays an already-owned preset.
    fn milk_more_try(self: &Rc<Self>, more: &Rc<More>, all_idx: usize) {
        let info = {
            let all = more.all.borrow();
            all.get(all_idx)
                .map(|r| (r.name.clone(), r.safe.clone(), r.kind))
        };
        let Some((name, safe, kind)) = info else {
            return;
        };
        let turn = more.asked.get().wrapping_add(1);
        more.asked.set(turn);
        let lang = self.language();
        more.selected.replace(Some(all_idx));
        more.update_buttons(lang);

        match kind {
            Kind::BuiltIn => {
                more.says.set_text(&tr_fmt(lang, "Playing: __I18N_0__", &[&name]));
                self.milk_put_on(&name);
                return;
            }
            Kind::Added => {
                if let Some(stem) = safe.filter(|s| file(s).is_some()) {
                    more.says.set_text(&tr_fmt(lang, "Playing: __I18N_0__", &[&name]));
                    self.milk_put_on(&stem);
                    return;
                }
            }
            Kind::New => {}
        }

        if let Some(bytes) = more.get_tried(&name) {
            more.says.set_text(&tr_fmt(
                lang,
                "Trying: __I18N_0__ (Add to keep it)",
                &[&name],
            ));
            self.milk_try(&name, bytes);
            return;
        }

        more.says.set_text(&popup::tr(lang, "Getting the preset..."));

        let (a, more_c, fetch_name) = (Rc::downgrade(self), more.clone(), name.clone());
        let client = http_client();
        self.services.task(
            async move { fetch_and_validate(&client, &Sources::live(), &fetch_name).await },
            move |got| {
                let Some(a) = a.upgrade() else { return };
                if more_c.closed.load(Ordering::Relaxed) || more_c.asked.get() != turn {
                    return;
                }
                let lang = a.language();
                match got {
                    Ok(bytes) => {
                        more_c.remember_tried(&name, bytes.clone());
                        more_c.says.set_text(&tr_fmt(
                            lang,
                            "Trying: __I18N_0__ (Add to keep it)",
                            &[&name],
                        ));
                        a.milk_try(&name, bytes);
                    }
                    Err(err) => {
                        more_c.says.set_text(&popup::tr(lang, err.message()));
                    }
                }
            },
        );
    }

    /// Saves the selected new preset into the user's presets folder (reusing tried bytes if cached).
    fn milk_more_add(self: &Rc<Self>, more: &Rc<More>, all_idx: usize) {
        let info = {
            let all = more.all.borrow();
            all.get(all_idx).map(|r| (r.name.clone(), r.kind))
        };
        let Some((name, Kind::New)) = info else {
            return;
        };
        let lang = self.language();
        if let Some(bytes) = more.get_tried(&name) {
            let dir = folder();
            let (a, more_c, save_name) = (Rc::downgrade(self), more.clone(), name.clone());
            self.services.task(
                async move {
                    tokio::task::spawn_blocking(move || save_preset_in(&dir, &save_name, &bytes))
                        .await
                        .map_err(|_| PresetError::SaveFailed)?
                },
                move |got| {
                    let Some(a) = a.upgrade() else { return };
                    if more_c.closed.load(Ordering::Relaxed) {
                        return;
                    }
                    let lang = a.language();
                    match got {
                        Ok(stem) => {
                            more_c.set_kind(lang, all_idx, Kind::Added);
                            more_c.says.set_text(&tr_fmt(lang, "Added: __I18N_0__", &[&name]));
                            a.milk_kept(&stem);
                        }
                        Err(err) => {
                            more_c.says.set_text(&popup::tr(lang, err.message()));
                        }
                    }
                },
            );
            return;
        }

        let turn = more.asked.get().wrapping_add(1);
        more.asked.set(turn);
        more.says.set_text(&popup::tr(lang, "Getting the preset..."));

        let dir = folder();
        let (a, more_c, fetch_name) = (Rc::downgrade(self), more.clone(), name.clone());
        let client = http_client();
        self.services.task(
            async move {
                let bytes = fetch_and_validate(&client, &Sources::live(), &fetch_name).await?;
                let save_name = fetch_name.clone();
                let saved = tokio::task::spawn_blocking(move || {
                    let stem = save_preset_in(&dir, &save_name, &bytes)?;
                    Ok::<(String, Vec<u8>), PresetError>((stem, bytes))
                })
                .await
                .map_err(|_| PresetError::SaveFailed)??;
                Ok::<(String, Vec<u8>), PresetError>(saved)
            },
            move |got| {
                let Some(a) = a.upgrade() else { return };
                if more_c.closed.load(Ordering::Relaxed) {
                    return;
                }
                let lang = a.language();
                match got {
                    Ok((stem, bytes)) => {
                        more_c.remember_tried(&name, bytes);
                        more_c.set_kind(lang, all_idx, Kind::Added);
                        a.milk_kept(&stem);
                        if more_c.asked.get() == turn {
                            more_c.says.set_text(&tr_fmt(lang, "Added: __I18N_0__", &[&name]));
                        }
                    }
                    Err(err) => {
                        if more_c.asked.get() == turn {
                            more_c.says.set_text(&popup::tr(lang, err.message()));
                        }
                    }
                }
            },
        );
    }

    /// Removes an added preset from the presets folder and updates both windows.
    fn milk_more_remove(self: &Rc<Self>, more: &Rc<More>, all_idx: usize) {
        let info = {
            let all = more.all.borrow();
            all.get(all_idx).map(|r| (r.name.clone(), r.kind))
        };
        let Some((name, Kind::Added)) = info else {
            return;
        };
        if self.milk_remove(&name) {
            let lang = self.language();
            more.set_kind(lang, all_idx, Kind::New);
            more.says.set_text(&tr_fmt(lang, "Removed: __I18N_0__", &[&name]));
        }
    }

    /// Starts downloading every visible `"new"` preset in the current search, 4 at a time.
    fn milk_more_add_all(self: &Rc<Self>, more: &Rc<More>, names: Vec<String>) {
        if names.is_empty() || more.is_batching() {
            return;
        }
        let total = names.len();
        let lang = self.language();
        let cancel = Arc::new(AtomicBool::new(false));
        more.batch_cancel.replace(Some(cancel.clone()));
        more.update_buttons(lang);
        more.says.set_text(&tr_fmt(
            lang,
            "Downloading... __I18N_0__ / __I18N_1__",
            &["0", &total.to_string()],
        ));

        let (tx, rx) = std::sync::mpsc::channel();
        let client = http_client();
        let dir = folder();
        self.services.rt.spawn(async move {
            add_many(client, Sources::live(), dir, names, cancel, Some(tx)).await;
        });

        let (a, more_c) = (Rc::downgrade(self), more.clone());
        glib::timeout_add_local(Duration::from_millis(60), move || {
            let Some(a) = a.upgrade() else {
                return ControlFlow::Break;
            };
            if more_c.closed.load(Ordering::Relaxed) {
                // (what came until then is there)
                a.milk_fill();
                return ControlFlow::Break;
            }
            let lang = a.language();
            let mut finished = false;
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    BatchEvent::One {
                        name,
                        saved,
                        done,
                        total,
                    } => {
                        if saved.is_some() {
                            more_c.set_kind_by_name(lang, &name, Kind::Added);
                        }
                        more_c.says.set_text(&tr_fmt(
                            lang,
                            "Downloading... __I18N_0__ / __I18N_1__",
                            &[&done.to_string(), &total.to_string()],
                        ));
                    }
                    BatchEvent::Finished {
                        added,
                        total,
                        cancelled,
                    } => {
                        finished = true;
                        more_c.batch_cancel.take();
                        more_c.update_buttons(lang);
                        let key = if cancelled {
                            "Stopped after adding __I18N_0__ of __I18N_1__ presets."
                        } else {
                            "Added __I18N_0__ of __I18N_1__ presets."
                        };
                        more_c.says.set_text(&tr_fmt(
                            lang,
                            key,
                            &[&added.to_string(), &total.to_string()],
                        ));
                        a.milk_fill();
                    }
                }
            }
            if finished {
                ControlFlow::Break
            } else {
                ControlFlow::Continue
            }
        });
    }

    pub(in super::super) fn milk_more(self: &Rc<Self>) {
        if let Some(w) = window::opened(NAME, Path::new("")) {
            return w.present();
        }
        let lang = self.language();
        let tr = |text: &str| popup::tr(lang, text);
        let (w, body) = window::window(self, NAME, Path::new(""), 478);
        w.set_title(&tr(NAME));
        if let Some(milk) = self.milk_window().filter(|m| m.is_visible()) {
            // Stay above MilkDrop, also when MilkDrop is full screen.
            w.set_transient_for(Some(milk))
        }

        let [left, room] = [15, 490];
        let intro = window::label(
            &body,
            "lyr-note",
            &tr("Free presets from Butterchurn's preset collection. Click one to try it in MilkDrop; Add keeps it."),
            [left, 30, room],
        );
        intro.set_ellipsize(gtk::pango::EllipsizeMode::None);
        intro.set_line_wrap(true);
        intro.set_max_width_chars(1);

        let search = window::entry(&body, &tr("Search"), "", [left, 66, room]);
        search.set_placeholder_text(Some(&tr("a name or an artist (Flexi, Geiss, Rovastar...)")));

        let list = gtk::TreeView::new();
        list.set_headers_visible(false);
        list.set_enable_search(false);
        list.set_activate_on_single_click(true);
        list.set_fixed_height_mode(false);
        list.set_widget_name("skin-list");
        // Tooltip column is parsed as Pango markup; column 2 holds escaped text.
        list.set_tooltip_column(2);
        for (i, (wide, align)) in [(378, 0.0f32), (94, 1.0f32)].into_iter().enumerate() {
            let (column, cell) = (gtk::TreeViewColumn::new(), gtk::CellRendererText::new());
            if i == 0 {
                cell.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            cell.set_xalign(align);
            cell.set_padding(4, 3);
            column.set_sizing(gtk::TreeViewColumnSizing::Fixed);
            column.set_fixed_width(wide);
            gtk::prelude::TreeViewColumnExt::pack_start(&column, &cell, true);
            gtk::prelude::TreeViewColumnExt::add_attribute(&column, &cell, "text", i as i32);
            list.append_column(&column);
        }
        // Fixed row heights keep 1,700+ presets instant to populate and scroll.
        list.set_fixed_height_mode(true);

        let scroll = ui::scroller();
        window::silver_bar(&scroll);
        scroll.set_widget_name("lyr-list");
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.add(&list);
        put(&body, &scroll, left, 118, room, 252);
        window::sunken(&body, [left, 118, room, 252]);

        let says = window::label(&body, "lyr-note", &tr("Getting the list..."), [left, 378, room]);

        let more_slot: Rc<RefCell<std::rc::Weak<More>>> = Default::default();

        // Row 1: Open the presets folder (own row so its pixel-font label fits in every language).
        let folder_says = says.clone();
        let a_folder = Rc::downgrade(self);
        let folder_btn = window::press(&tr("Open the presets folder"), window::Face::Silver, move || {
            let dir = folder();
            let ok = std::fs::create_dir_all(&dir).is_ok()
                && url::Url::from_directory_path(&dir).is_ok_and(|u| catalog::open(u.as_str()));
            if !ok {
                if let Some(a) = a_folder.upgrade() {
                    folder_says.set_text(&popup::tr(a.language(), "Could not open the presets folder."));
                }
            }
        });
        put(&body, &folder_btn, left, 404, 260, 26);

        let (a_any, slot_any) = (Rc::downgrade(self), more_slot.clone());
        let any_btn = window::press(&tr("Surprise me"), window::Face::Gold, move || {
            let (Some(a), Some(more)) = (a_any.upgrade(), slot_any.borrow().upgrade()) else {
                return;
            };
            let idx = more.any_new();
            if let Some(idx) = idx {
                a.milk_more_try(&more, idx)
            }
        });
        any_btn.set_tooltip_text(Some(&tr("Gets any preset of this list that you don't have yet")));
        put(&body, &any_btn, 337, 404, 168, 26);

        // Row 2: Add all / Stop, Add / Remove (swapped by selection), Close.

        let (a_all, slot_all) = (Rc::downgrade(self), more_slot.clone());
        let add_all_btn = window::press(&tr("Add all"), window::Face::Silver, move || {
            let (Some(a), Some(more)) = (a_all.upgrade(), slot_all.borrow().upgrade()) else {
                return;
            };
            if let Some(cancel) = more.batch_cancel.borrow().as_ref() {
                cancel.store(true, Ordering::Relaxed);
                return;
            }
            let names = more.visible_new_names();
            if names.is_empty() {
                return;
            }
            if names.len() > CONFIRM_ABOVE {
                let (a_yes, more_yes) = (a.clone(), more.clone());
                let count = names.len();
                confirm_add_all(&a, &more.win, count, move || {
                    a_yes.milk_more_add_all(&more_yes, names.clone());
                });
            } else {
                a.milk_more_add_all(&more, names);
            }
        });
        add_all_btn.set_sensitive(false);
        put(&body, &add_all_btn, 191, 438, 138, 28);

        let (a_add, slot_add) = (Rc::downgrade(self), more_slot.clone());
        let add_btn = window::press(&tr("Add"), window::Face::Gold, move || {
            let (Some(a), Some(more)) = (a_add.upgrade(), slot_add.borrow().upgrade()) else {
                return;
            };
            if more.is_batching() {
                return;
            }
            let idx = *more.selected.borrow();
            if let Some(idx) = idx {
                a.milk_more_add(&more, idx);
            }
        });
        add_btn.set_sensitive(false);
        put(&body, &add_btn, 337, 438, 84, 28);

        let (a_rem, slot_rem) = (Rc::downgrade(self), more_slot.clone());
        let remove_btn = window::press(&tr("Remove"), window::Face::Silver, move || {
            let (Some(a), Some(more)) = (a_rem.upgrade(), slot_rem.borrow().upgrade()) else {
                return;
            };
            if more.is_batching() {
                return;
            }
            let idx = *more.selected.borrow();
            if let Some(idx) = idx {
                a.milk_more_remove(&more, idx);
            }
        });
        put(&body, &remove_btn, 337, 438, 84, 28);
        remove_btn.show_all();
        remove_btn.hide();
        remove_btn.set_no_show_all(true);

        let win_close = w.downgrade();
        let close_btn = window::press(&tr("Close"), window::Face::Silver, move || {
            if let Some(w) = win_close.upgrade() {
                w.close();
            }
        });
        put(&body, &close_btn, 429, 438, 76, 28);

        let more = Rc::new(More {
            win: w.clone(),
            search,
            list,
            says,
            add_btn,
            remove_btn,
            add_all_btn,
            all: Default::default(),
            shown: Default::default(),
            selected: Default::default(),
            tried: Default::default(),
            asked: Cell::new(0),
            batch_cancel: Default::default(),
            closed: Arc::new(AtomicBool::new(false)),
            filling: Cell::new(false),
        });
        more_slot.replace(Rc::downgrade(&more));

        // Search filters the in-memory list without touching disk.
        let (a_q, m_q) = (Rc::downgrade(self), Rc::downgrade(&more));
        more.search.connect_changed(move |_| {
            if let (Some(a), Some(m)) = (a_q.upgrade(), m_q.upgrade()) {
                m.fill(a.language(), true);
            }
        });

        let (a_sel, m_sel) = (Rc::downgrade(self), Rc::downgrade(&more));
        more.list.selection().connect_changed(move |sel| {
            let (Some(a), Some(m)) = (a_sel.upgrade(), m_sel.upgrade()) else {
                return;
            };
            if m.filling.get() {
                return;
            }
            let (paths, _) = sel.selected_rows();
            let all_idx = paths
                .first()
                .and_then(|p| p.indices().first().copied())
                .and_then(|row| m.shown.borrow().get(row as usize).copied());
            m.selected.replace(all_idx);
            m.update_buttons(a.language());
        });

        // Clicking a row (or pressing Enter) tries it in MilkDrop without keeping it.
        let (a_act, m_act) = (Rc::downgrade(self), Rc::downgrade(&more));
        more.list.connect_row_activated(move |_, path, _| {
            let (Some(a), Some(m)) = (a_act.upgrade(), m_act.upgrade()) else {
                return;
            };
            let all_idx = path
                .indices()
                .first()
                .copied()
                .and_then(|row| m.shown.borrow().get(row as usize).copied());
            if let Some(idx) = all_idx {
                a.milk_more_try(&m, idx);
            }
        });

        let (a_ent, m_ent) = (Rc::downgrade(self), Rc::downgrade(&more));
        more.search.connect_activate(move |_| {
            let (Some(a), Some(m)) = (a_ent.upgrade(), m_ent.upgrade()) else {
                return;
            };
            let first = m.shown.borrow().first().copied();
            if let Some(idx) = first {
                a.milk_more_try(&m, idx);
            }
        });

        // Right-click an "added" row to remove it directly from the list.
        let (a_ctx, m_ctx) = (Rc::downgrade(self), Rc::downgrade(&more));
        more.list.connect_button_press_event(move |tv, e| {
            if e.button() != 3 || e.event_type() != gdk::EventType::ButtonPress {
                return Propagation::Proceed;
            }
            let (Some(a), Some(m)) = (a_ctx.upgrade(), m_ctx.upgrade()) else {
                return Propagation::Proceed;
            };
            if m.is_batching() {
                return Propagation::Proceed;
            }
            let Some(row) = lists::row_under(tv, e.position()) else {
                return Propagation::Proceed;
            };
            let Some(all_idx) = m.shown.borrow().get(row).copied() else {
                return Propagation::Proceed;
            };
            let is_added = m
                .all
                .borrow()
                .get(all_idx)
                .is_some_and(|r| r.kind == Kind::Added);
            if !is_added {
                return Propagation::Proceed;
            }
            let menu = popup::popup();
            let (a_do, m_do) = (a.clone(), m.clone());
            popup::add(&menu, "Remove this preset", move || {
                a_do.milk_more_remove(&m_do, all_idx);
            });
            a.translate_menu(&menu);
            popup::show(menu);
            Propagation::Stop
        });

        let (a_key, m_key) = (Rc::downgrade(self), Rc::downgrade(&more));
        w.connect_key_press_event(move |w, e| {
            let (Some(a), Some(m)) = (a_key.upgrade(), m_key.upgrade()) else {
                return Propagation::Proceed;
            };
            match e.keyval() {
                key::Escape => w.close(),
                key::Down if m.search.has_focus() => m.list.grab_focus(),
                key::Delete if m.list.has_focus() && !m.is_batching() => {
                    let idx = *m.selected.borrow();
                    if let Some(idx) = idx {
                        a.milk_more_remove(&m, idx);
                    }
                }
                _ => return Propagation::Proceed,
            }
            Propagation::Stop
        });

        // Closing cancels any active batch download and frees cached bytes immediately.
        let m_end = more.clone();
        w.connect_destroy(move |_| {
            m_end.closed.store(true, Ordering::Relaxed);
            if let Some(cancel) = m_end.batch_cancel.take() {
                cancel.store(true, Ordering::Relaxed);
            }
            m_end.tried.borrow_mut().clear();
        });

        // Fetch catalog once (or load 7-day cache) off the GTK and drawing threads.
        let (a_cat, m_cat) = (Rc::downgrade(self), more.clone());
        let client = http_client();
        let cache = cache_file();
        let dir = folder();
        self.services.task(
            async move {
                let mut names = catalog_from(client, Sources::live(), cache, now_unix_secs()).await?;
                names.retain(|n| list::is_own(n) || known().contains_key(n.as_str()));
                let kept_stems: HashSet<String> =
                    tokio::task::spawn_blocking(move || kept_in(&dir))
                        .await
                        .unwrap_or_default()
                        .into_iter()
                        .collect();
                Ok::<Vec<PresetRow>, PresetError>(build_rows(names, &kept_stems))
            },
            move |got| {
                let Some(a) = a_cat.upgrade() else { return };
                if m_cat.closed.load(Ordering::Relaxed) {
                    return;
                }
                let lang = a.language();
                match got {
                    Ok(rows) => {
                        m_cat.all.replace(rows);
                        m_cat.fill(lang, true);
                    }
                    Err(_) => {
                        m_cat.says.set_text(&popup::tr(
                            lang,
                            "Could not get the preset list. Check your connection.",
                        ));
                    }
                }
            },
        );

        more.search.grab_focus();
        w.show_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        net::TcpListener,
        sync::Mutex,
    };

    const GOOD_PRESET: &[u8] = br#"{"baseVals":{"zoom":1.0,"decay":0.98},"waves":[],"shapes":[],"warp":"","comp":""}"#;

    #[derive(Clone)]
    enum Reply {
        Ok(Vec<u8>),
        /// Sends a chunked response with no Content-Length header to test streaming cap enforcement.
        Chunked(Vec<u8>),
        Redirect(String),
        NotFound,
    }

    fn start_pretend_server(
        routes: HashMap<String, Reply>,
    ) -> (Sources, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (hits_s, seen_s) = (hits.clone(), seen.clone());
        let routes = Arc::new(routes);
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let (routes, hits_s, seen_s) = (routes.clone(), hits_s.clone(), seen_s.clone());
                std::thread::spawn(move || {
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/")
                        .to_owned();
                    hits_s.fetch_add(1, Ordering::SeqCst);
                    if let Ok(mut guard) = seen_s.lock() {
                        guard.push(path.clone());
                    }
                    let reply = routes.get(&path).cloned().unwrap_or(Reply::NotFound);
                    match reply {
                        Reply::Ok(body) => {
                            let head = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            );
                            let _ = stream.write_all(head.as_bytes());
                            let _ = stream.write_all(&body);
                        }
                        Reply::Chunked(body) => {
                            let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
                            let _ = stream.write_all(head.as_bytes());
                            for chunk in body.chunks(64 * 1024) {
                                let part = format!("{:x}\r\n", chunk.len());
                                if stream.write_all(part.as_bytes()).is_err()
                                    || stream.write_all(chunk).is_err()
                                    || stream.write_all(b"\r\n").is_err()
                                {
                                    return;
                                }
                            }
                            let _ = stream.write_all(b"0\r\n\r\n");
                        }
                        Reply::Redirect(loc) => {
                            let head = format!(
                                "HTTP/1.1 302 Found\r\nLocation: {loc}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            );
                            let _ = stream.write_all(head.as_bytes());
                        }
                        Reply::NotFound => {
                            let _ = stream.write_all(
                                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            );
                        }
                    }
                });
            }
        });
        let base = format!("http://127.0.0.1:{port}");
        let sources = Sources {
            catalog: format!("{base}/v1/package/npm/{PACK}"),
            preset_base: format!("{base}/npm/{PACK}/presets/converted/"),
        };
        (sources, hits, seen)
    }

    fn catalog_json(files: &[(&str, &str)]) -> Vec<u8> {
        let items: Vec<Value> = files
            .iter()
            .map(|(kind, name)| json!({ "type": kind, "name": name }))
            .collect();
        serde_json::to_vec(&json!({
            "type": "npm",
            "name": "butterchurn-presets",
            "files": [
                { "type": "file", "name": "README.md" },
                {
                    "type": "directory",
                    "name": "presets",
                    "files": [
                        {
                            "type": "directory",
                            "name": "converted",
                            "files": items
                        }
                    ]
                }
            ]
        }))
        .unwrap()
    }

    #[tokio::test]
    async fn catalog_is_read_cached_a_week_and_refetched_when_expired() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("milkdrop-catalog.json");
        let body = catalog_json(&[
            ("file", "Flexi - wave.json"),
            ("file", "Geiss - dust.JSON"),
            ("file", "ignore.txt"),
            ("directory", "nested.json"),
            ("file", "Flexi - wave.json"),
        ]);
        let mut routes = HashMap::new();
        routes.insert(format!("/v1/package/npm/{PACK}"), Reply::Ok(body));
        let (sources, hits, _) = start_pretend_server(routes);
        let client = http_client();

        let t0 = 1_700_000_000u64;
        let first = catalog_from(client.clone(), sources.clone(), cache.clone(), t0)
            .await
            .unwrap();
        assert_eq!(first, vec!["Flexi - wave", "Geiss - dust"]);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert!(cache.is_file());

        // Six days later: still served from cache, server not asked again.
        let second = catalog_from(client.clone(), sources.clone(), cache.clone(), t0 + WEEK_SECS - 10)
            .await
            .unwrap();
        assert_eq!(second, first);
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // After one week: cache expired, server is asked again.
        let third = catalog_from(client.clone(), sources.clone(), cache.clone(), t0 + WEEK_SECS + 1)
            .await
            .unwrap();
        assert_eq!(third, first);
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn the_known_presets_are_only_taken_with_their_own_bytes() {
        assert!(known().len() > 1000, "{}", known().len());
        for (name, print) in known() {
            assert!(print.len() == 24 && print.bytes().all(|b| b.is_ascii_hexdigit()), "{name}");
            assert!(!name.contains(['/', '\\', ':']) && safe_name(name).is_some(), "{name}");
        }
        let one = known().keys().next().unwrap();
        assert!(!is_the_known(one, GOOD_PRESET));
        assert!(is_the_known("not in the list", GOOD_PRESET));
        // Two names never end in the same file.
        let files: HashSet<_> = known().keys().filter_map(|n| safe_name(n)).map(|n| n.to_lowercase()).collect();
        assert_eq!(files.len(), known().len());
    }

    #[test]
    fn empty_or_malformed_catalog_is_refused() {
        assert_eq!(parse_catalog_json(b"not json"), Err(PresetError::Broken));
        assert_eq!(parse_catalog_json(b"{}"), Err(PresetError::Broken));
        assert_eq!(parse_catalog_json(&catalog_json(&[])), Err(PresetError::Broken));
        assert_eq!(
            parse_catalog_json(&catalog_json(&[("file", "notes.txt")])),
            Err(PresetError::Broken)
        );
    }

    #[test]
    fn search_and_sorting_stay_accurate_with_1700_names() {
        let mut names = vec![
            "Geiss - Cosmic Dust 2".to_owned(),
            "Rovastar - Solar Flare".to_owned(),
            "Flexi - Blue Wave".to_owned(),
            "Added Artist - Neon".to_owned(),
        ];
        for i in 0..1700 {
            names.push(format!("Author {i:04} - Pattern {i}"));
        }
        let mut kept_stems = HashSet::new();
        kept_stems.insert("Added Artist - Neon".to_owned());

        let rows = build_rows(names, &kept_stems);
        assert_eq!(rows.len(), 1704);
        // "new" presets always come before "added" and "in Soranix" presets.
        let first_owned = rows.iter().position(|r| r.kind.is_owned()).unwrap();
        assert!(rows[..first_owned].iter().all(|r| r.kind == Kind::New));
        assert!(rows[first_owned..].iter().all(|r| r.kind.is_owned()));

        let odd = ["$$$ Royal", "100 suns", "Zylot"].map(String::from).to_vec();
        let odd: Vec<_> = build_rows(odd, &HashSet::new()).into_iter().map(|r| r.name).collect();
        assert_eq!(odd, ["$$$ Royal", "Zylot", "100 suns"]);

        let wave = filter_rows(&rows, "FLEXI wave");
        assert_eq!(wave.len(), 1);
        assert_eq!(rows[wave[0]].name, "Flexi - Blue Wave");

        assert_eq!(filter_rows(&rows, "   ").len(), rows.len());
        assert!(filter_rows(&rows, "no-such-preset-xyz").is_empty());
    }

    #[test]
    fn file_names_are_made_safe_and_paths_never_escape() {
        assert_eq!(safe_name("Geiss - Dust.json").as_deref(), Some("Geiss - Dust"));
        assert_eq!(
            safe_name("a<b>c:d\"e/f\\g|h?i*j\x01k").as_deref(),
            Some("a_b_c_d_e_f_g_h_i_j_k")
        );
        assert_eq!(safe_name("trailing...  ").as_deref(), Some("trailing"));
        assert_eq!(safe_name(".hidden").as_deref(), Some("_.hidden"));
        assert_eq!(safe_name("CON").as_deref(), Some("_CON"));
        assert_eq!(safe_name("nul.preset").as_deref(), Some("_nul.preset"));
        assert_eq!(safe_name("com1.test").as_deref(), Some("_com1.test"));
        assert_eq!(safe_name("LPT9").as_deref(), Some("_LPT9"));
        assert_eq!(safe_name("."), None);
        assert_eq!(safe_name(".."), None);
        assert_eq!(safe_name("..."), None);
        assert_eq!(safe_name("   "), None);
        assert_eq!(safe_name(&"x".repeat(181)), None);
        // Multi-byte UTF-8 shorter than 5 bytes must never panic.
        assert_eq!(safe_name("★").as_deref(), Some("★"));

        let dir = tempfile::tempdir().unwrap();
        assert!(file_in(dir.path(), "../settings").is_none());
        assert!(file_in(dir.path(), "C:/presets/mine.milk").is_none());
        assert!(file_in(dir.path(), r"sub\file").is_none());
    }

    #[tokio::test]
    async fn fetch_validates_broken_and_too_big_presets_and_refuses_redirects() {
        let dir = tempfile::tempdir().unwrap();
        let encoded_odd = urlencoding::encode("100% a+b #1 & c.json");
        let base_prefix = format!("/npm/{PACK}/presets/converted/");

        let bad_json = b"{not valid json".to_vec();
        let no_base = br#"{"version":2,"warp":"","comp":""}"#.to_vec();
        let bad_js = br#"{"baseVals":{"zoom":1.0},"init_eqs_str":"a.q1=eval(\"1\");","waves":[],"shapes":[],"warp":"","comp":""}"#.to_vec();
        let endless = br#"{"baseVals":{"zoom":1.0},"init_eqs_str":"while(true){while(true){a.x1+=1}}","waves":[],"shapes":[],"warp":"","comp":""}"#.to_vec();
        let too_big = vec![b' '; MAX_PRESET_BYTES + 1];

        let mut routes = HashMap::new();
        routes.insert(format!("{base_prefix}{encoded_odd}"), Reply::Ok(GOOD_PRESET.to_vec()));
        routes.insert(format!("{base_prefix}bad-json.json"), Reply::Ok(bad_json));
        routes.insert(format!("{base_prefix}no-base.json"), Reply::Ok(no_base));
        routes.insert(format!("{base_prefix}bad-js.json"), Reply::Ok(bad_js));
        routes.insert(format!("{base_prefix}endless.json"), Reply::Ok(endless));
        routes.insert(format!("{base_prefix}too-big.json"), Reply::Ok(too_big.clone()));
        routes.insert(format!("{base_prefix}too-big-stream.json"), Reply::Chunked(too_big));
        routes.insert(
            format!("{base_prefix}redirect.json"),
            Reply::Redirect("https://evil.example/other.json".into()),
        );

        let (sources, _, seen) = start_pretend_server(routes);
        let client = http_client();

        // Valid preset with special URL characters works.
        let bytes = fetch_and_validate(&client, &sources, "100% a+b #1 & c")
            .await
            .unwrap();
        assert_eq!(bytes, GOOD_PRESET);

        // Broken presets all fail with Broken and a short user-facing sentence.
        for name in ["bad-json", "no-base", "bad-js", "endless"] {
            let err = fetch_and_validate(&client, &sources, name).await.unwrap_err();
            assert_eq!(err, PresetError::Broken, "{name}");
            assert_eq!(err.message(), "This preset can't be read.");
        }

        // Too-big presets fail whether Content-Length is sent or streamed chunked.
        for name in ["too-big", "too-big-stream"] {
            let err = fetch_and_validate(&client, &sources, name).await.unwrap_err();
            assert_eq!(err, PresetError::TooBig, "{name}");
            assert_eq!(err.message(), "This preset is too big.");
        }

        // Redirects to another address are refused.
        assert_eq!(
            fetch_and_validate(&client, &sources, "redirect").await,
            Err(PresetError::Network)
        );
        // Nothing broken or too big was ever written to the presets folder.
        assert!(kept_in(dir.path()).is_empty());
        assert!(seen.lock().unwrap().iter().any(|p| p.ends_with(&*encoded_odd)));
    }

    /// SORANIX_PRESETS: a folder to keep what came.
    #[tokio::test]
    #[ignore = "asks the real servers"]
    async fn the_real_list_and_some_real_presets_are_right() {
        let dir = tempfile::tempdir().unwrap();
        let names = catalog_from(http_client(), Sources::live(), dir.path().join("list"), 1).await.unwrap();
        let there = names.iter().filter(|n| known().contains_key(n.as_str())).count();
        assert_eq!(there, known().len(), "of {}", names.len());
        let hard = known().keys().filter(|n| n.contains(['#', '%', '′']) || n.ends_with(' ')).take(3);
        let easy = known().keys().filter(|n| n.starts_with("Geiss - ")).take(3);
        for name in hard.chain(easy) {
            let bytes = fetch_and_validate(&http_client(), &Sources::live(), name).await;
            let bytes = bytes.unwrap_or_else(|e| panic!("{name}: {e:?}"));
            if let Some(to) = std::env::var_os("SORANIX_PRESETS") {
                save_preset_in(Path::new(&to), name, &bytes).unwrap();
            }
        }
    }

    #[tokio::test]
    async fn keeping_restoring_removing_and_batch_add_all() {
        let dir = tempfile::tempdir().unwrap();
        let base_prefix = format!("/npm/{PACK}/presets/converted/");

        // Single keep -> restore -> remove cycle (including a name needing sanitization).
        let odd_name = "Artist: One? *Two*";
        let stem = save_preset_in(dir.path(), odd_name, GOOD_PRESET).unwrap();
        assert_eq!(stem, "Artist_ One_ _Two_");
        assert_eq!(kept_in(dir.path()), vec![stem.clone()]);
        assert!(file_in(dir.path(), &stem).is_some());
        assert!(list::read_json_file(&file_in(dir.path(), &stem).unwrap()).is_ok());

        // Removing works by catalog display name or by saved stem.
        assert_eq!(remove_in(dir.path(), odd_name), Some(stem.clone()));
        assert!(kept_in(dir.path()).is_empty());
        assert!(file_in(dir.path(), &stem).is_none());

        // Batch Add all with a mix of valid, broken, and too-big presets.
        let mut routes = HashMap::new();
        routes.insert(format!("{base_prefix}ok-1.json"), Reply::Ok(GOOD_PRESET.to_vec()));
        routes.insert(format!("{base_prefix}ok-2.json"), Reply::Ok(GOOD_PRESET.to_vec()));
        routes.insert(format!("{base_prefix}broken.json"), Reply::Ok(b"{bad".to_vec()));
        routes.insert(
            format!("{base_prefix}huge.json"),
            Reply::Ok(vec![b' '; MAX_PRESET_BYTES + 1]),
        );
        let (sources, _, _) = start_pretend_server(routes);
        let cancel = Arc::new(AtomicBool::new(false));
        let (added, total, cancelled) = add_many(
            http_client(),
            sources.clone(),
            dir.path().to_path_buf(),
            vec![
                "ok-1".into(),
                "broken".into(),
                "huge".into(),
                "ok-2".into(),
            ],
            cancel,
            None,
        )
        .await;
        assert_eq!((added, total, cancelled), (2, 4, false));
        assert_eq!(kept_in(dir.path()), vec!["ok-1", "ok-2"]);

        // Pre-cancelled batch adds nothing.
        let dir2 = tempfile::tempdir().unwrap();
        let stop = Arc::new(AtomicBool::new(true));
        let (added2, _, cancelled2) = add_many(
            http_client(),
            sources,
            dir2.path().to_path_buf(),
            vec!["ok-1".into(), "ok-2".into()],
            stop,
            None,
        )
        .await;
        assert_eq!((added2, cancelled2), (0, true));
        assert!(kept_in(dir2.path()).is_empty());
    }

    #[test]
    fn every_ui_string_is_translated_in_all_four_languages() {
        let keys = [
            "GET MILKDROP PRESETS",
            "Get MilkDrop presets",
            "Free presets from Butterchurn's preset collection. Click one to try it in MilkDrop; Add keeps it.",
            "Search",
            "a name or an artist (Flexi, Geiss, Rovastar...)",
            "in Soranix",
            "added",
            "new",
            "Getting the list...",
            "Getting the preset...",
            "Open the presets folder",
            "Add",
            "Add all",
            "Add all __I18N_0__",
            "Remove",
            "Remove this preset",
            "Stop",
            "Cancel",
            "Close",
            "Playing: __I18N_0__",
            "Trying: __I18N_0__ (Add to keep it)",
            "Added: __I18N_0__",
            "Removed: __I18N_0__",
            "Downloading... __I18N_0__ / __I18N_1__",
            "Download __I18N_0__ presets (about __I18N_1__ MB) into your presets folder?",
            "__I18N_0__ presets you don't have yet, of __I18N_1__.",
            "No presets match \"__I18N_0__\".",
            "You have all __I18N_0__ presets.",
            "Added __I18N_0__ of __I18N_1__ presets.",
            "Stopped after adding __I18N_0__ of __I18N_1__ presets.",
            "Could not get the preset list. Check your connection.",
            "Could not get the preset. Check your connection.",
            "This preset is too big.",
            "This preset can't be read.",
            "The preset could not be saved.",
            "Could not open the presets folder.",
        ];
        for key in keys {
            for lang in 1..5 {
                assert_ne!(
                    popup::tr(lang, key),
                    key,
                    "missing translation for {key:?} in language {lang}"
                );
            }
        }
    }
}
