//! Which presets there are, and which one comes next. A preset goes by its name, also one that
//! was fetched (`more`); one of the user's own files by its path.
use super::{
    milk, more,
    preset::{from_value, Preset},
};

use rand::Rng;
use serde_json::Value;
use std::{
    collections::BTreeMap, io::Read, path::Path, sync::OnceLock};

/// Those that come with Soranix. They are unpacked when they are needed first.
fn own() -> &'static BTreeMap<String, Value> {
    static OWN: OnceLock<BTreeMap<String, Value>> = OnceLock::new();
    OWN.get_or_init(|| {
        let packed: &[u8] = include_bytes!("../../../assets/milkdrop/presets.json.gz");
        let mut text = String::new();
        let _ = flate2::read::GzDecoder::new(packed).read_to_string(&mut text);
        serde_json::from_str(&text).unwrap_or_default()
    })
}
pub fn is_own(id: &str) -> bool {
    own().contains_key(id)
}
/// What is shown for it.
pub fn title(id: &str) -> String {
    // (a name may have dots in it)
    if !id.contains(['/', '\\']) {
        return id.to_owned();
    }
    Path::new(id).file_stem().map_or_else(|| id.to_owned(), |n| n.to_string_lossy().into_owned())
}
/// All that can be shown now, in the order of their names.
pub fn all(files: &[String]) -> Vec<String> {
    let there = files.iter().filter(|f| Path::new(f).is_file());
    let mut all: Vec<String> = own().keys().chain(there).cloned().collect();
    all.extend(more::kept().into_iter().filter(|n| !is_own(n)));
    all.sort_by_cached_key(|id| {
        let title = title(id).to_lowercase();
        title.trim_start_matches(|c: char| !c.is_alphanumeric()).to_owned()
    });
    all
}
/// Those with all the words in their names; favorites come first.
pub fn find(all: &[String], words: &str, favorites: &[String]) -> Vec<String> {
    let words = words.to_lowercase();
    let fits = |id: &&String| {
        let title = title(id).to_lowercase();
        words.split_whitespace().all(|w| title.contains(w))
    };
    let mut found: Vec<String> = all.iter().filter(fits).cloned().collect();
    found.sort_by_key(|id| !favorites.contains(id));
    found
}
/// Reads one. (On a thread: files can be slow.)
pub fn read(id: &str) -> Result<Preset, String> {
    match own().get(id) {
        Some(v) => from_value(v),
        None if more::file(id).is_some() => {
            let text = std::fs::read(more::file(id).unwrap_or_default()).map_err(|e| e.to_string())?;
            from_value(&serde_json::from_slice(&text).map_err(|e| e.to_string())?)
        }
        None => {
            let file = std::fs::File::open(id).map_err(|e| e.to_string())?;
            let mut bytes = vec![];
            file.take(milk::LARGEST as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            let (preset, left_out) = milk::read(&bytes)?;
            for what in left_out {
                eprintln!("MilkDrop: {id}: left out: {what}")
            }
            Ok(preset)
        }
    }
}

/// What was shown, to go back.
#[derive(Default)]
pub struct Past {
    shown: Vec<String>,
    at: usize,
}
impl Past {
    pub fn now(&self) -> Option<&String> {
        self.shown.get(self.at)
    }
    /// Another one is shown. After going back, the way forward is a new one.
    pub fn show(&mut self, id: &str) {
        if self.now().is_some_and(|n| n == id) {
            return;
        }
        self.shown.truncate(self.at + 1);
        self.shown.push(id.to_owned());
        if self.shown.len() > 200 {
            self.shown.remove(0);
        }
        self.at = self.shown.len() - 1
    }
    /// It can't be shown after all: the one before is there still.
    pub fn forget(&mut self, id: &str) {
        let before = self.shown[..self.at.min(self.shown.len())].iter().filter(|s| *s != id).count();
        let was = self.now().is_some_and(|n| n == id);
        self.shown.retain(|s| s != id);
        self.at = if was { before.saturating_sub(1) } else { before }
    }
    /// The one before that can still be shown.
    pub fn back(&mut self, pool: &[String]) -> Option<String> {
        let at = (0..self.at).rev().find(|i| pool.contains(&self.shown[*i]))?;
        self.at = at;
        self.now().cloned()
    }
    /// The one that was gone back from, or the one that follows in the list.
    pub fn next(&mut self, pool: &[String]) -> Option<String> {
        if let Some(at) = (self.at + 1..self.shown.len()).find(|i| pool.contains(&self.shown[*i])) {
            self.at = at;
            return self.now().cloned();
        }
        let here = self.now().and_then(|n| pool.iter().position(|id| id == n));
        pool.get(here.map_or(0, |i| (i + 1) % pool.len())).cloned()
    }
    /// Any one, but none of the last ones.
    pub fn random(&self, pool: &[String], dice: &mut impl Rng) -> Option<String> {
        let lately = self.shown.iter().rev().take(pool.len() / 2);
        let lately: Vec<&String> = lately.chain(self.now()).collect();
        let rest: Vec<&String> = pool.iter().filter(|id| !lately.contains(id)).collect();
        let from: Vec<&String> = if rest.is_empty() { pool.iter().collect() } else { rest };
        (!from.is_empty()).then(|| from[dice.gen_range(0..from.len())].clone())
    }
}

#[test]
fn next_back_and_random() {
    let pool: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
    let mut p = Past::default();
    let go = |p: &mut Past, id: Option<String>| {
        let id = id.unwrap();
        p.show(&id);
        id
    };
    assert_eq!(p.back(&pool), None);
    p.show("b");
    let n = p.next(&pool);
    assert_eq!(go(&mut p, n), "c");
    p.show("a");
    // Back through what was shown, not through the list ...
    let n = p.back(&pool);
    assert_eq!(go(&mut p, n), "c");
    let n = p.back(&pool);
    assert_eq!(go(&mut p, n), "b");
    assert_eq!(p.back(&pool), None);
    // ... and forward again, then on in the list, and around its end.
    for right in ["c", "a", "b", "c", "d", "a"] {
        let n = p.next(&pool);
        assert_eq!(go(&mut p, n), right)
    }
    // One that is gone is passed over.
    let less: Vec<String> = pool.iter().filter(|id| *id != "d").cloned().collect();
    assert_eq!(p.back(&less).unwrap(), "c");
    let mut dice = rand::thread_rng();
    for _ in 0..50 {
        let before = p.now().cloned();
        let n = p.random(&pool, &mut dice);
        assert_ne!(Some(go(&mut p, n)), before)
    }
    let mut p = Past::default();
    p.forget("a");
    for id in ["a", "b", "a", "c", "x"] {
        p.show(id)
    }
    p.forget("x");
    assert_eq!(p.now().unwrap(), "c");
    p.forget("a");
    assert_eq!((p.now().cloned(), p.back(&pool)), (Some("c".into()), Some("b".into())));
    assert_eq!(Past::default().random(&[], &mut dice), None);
    assert_eq!(Past::default().next(&[]), None);
    let one = [String::from("a")];
    let mut p = Past::default();
    p.show("a");
    assert_eq!((p.random(&one, &mut dice), p.next(&one)), (Some("a".into()), Some("a".into())));
}
#[test]
fn the_presets_in_the_program_are_found_and_can_be_read() {
    let all = all(&["C:/not/there.milk".into()]);
    assert!((55..=70).contains(&all.len()), "{}", all.len());
    for id in &all {
        assert_eq!(&title(id), id);
        let p = read(id).unwrap();
        assert!(!p.warp.is_empty() || !p.comp.is_empty() || !p.frame.is_empty(), "{id}")
    }
    assert!(read("C:/not/there.milk").is_err());
    assert_eq!(title("C:/presets/Mine - one.two.milk"), "Mine - one.two");
    let found = find(&all, "GEISS dust", &[]);
    assert!(found.len() >= 2 && found.iter().all(|n| n.contains("Cosmic Dust")));
    let last = all.last().unwrap().clone();
    let found = find(&all, " ", std::slice::from_ref(&last));
    assert_eq!((found.len(), &found[0]), (all.len(), &last));
    assert!(find(&all, "nothing like it", &[]).is_empty());
}
