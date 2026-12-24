//! "Get presets": the rest of Butterchurn's collection (MIT). Soranix knows their names; a click
//! fetches one, keeps it, and shows it.
use super::{super::lyrics::window, super::*, preset};
use glib::Propagation;
use gtk::gdk::keys::constants as key;
use rand::seq::SliceRandom;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Read, sync::OnceLock};

/// Two places that hand out the same published package, whose files never change.
const FROM: [&str; 2] = [
    "https://cdn.jsdelivr.net/npm/butterchurn-presets@2.4.7/presets/converted/",
    "https://unpkg.com/butterchurn-presets@2.4.7/presets/converted/",
];
/// (the largest one has 29 KB)
const LARGEST: usize = 1024 * 1024;
const NAME: &str = "GET PRESETS";

/// The names, each with the beginning of its file's SHA-256. Made by scripts/milk-list.py, which
/// leaves out those that this MilkDrop can't show well.
fn list() -> &'static BTreeMap<&'static str, &'static str> {
    static LIST: OnceLock<BTreeMap<&str, &str>> = OnceLock::new();
    LIST.get_or_init(|| {
        let packed: &[u8] = include_bytes!("../../../assets/milkdrop/more.txt.gz");
        let mut text = String::new();
        let _ = flate2::read::GzDecoder::new(packed).read_to_string(&mut text);
        String::leak(text).lines().filter_map(|l| l.split_once('\t')).map(|(print, name)| (name, print)).collect()
    })
}
/// Where the fetched ones are.
fn folder() -> PathBuf {
    root().join("milkdrop")
}
/// The file of a fetched one. Only names of the list lead to one.
pub fn file(name: &str) -> Option<PathBuf> {
    list().contains_key(name).then(|| folder().join(format!("{name}.json")))
}
/// The names of those that were fetched.
pub fn kept() -> Vec<String> {
    let Ok(files) = std::fs::read_dir(folder()) else { return vec![] };
    let name = |f: std::fs::DirEntry| f.file_name().to_str()?.strip_suffix(".json").map(str::to_owned);
    files.flatten().filter_map(name).filter(|n| list().contains_key(n.as_str())).collect()
}
/// Whether these are the bytes the list means, and a preset.
fn right(bytes: &[u8], print: &str) -> bool {
    let is = format!("{:x}", Sha256::digest(bytes));
    print.len() >= 24
        && is.starts_with(print)
        && serde_json::from_slice(bytes).is_ok_and(|v| preset::from_value(&v).is_ok())
}
fn address(from: &str, name: &str) -> Option<url::Url> {
    let mut url = url::Url::parse(from).ok()?;
    // (it puts in what a "#" or a "%" in a name has to be written as)
    url.path_segments_mut().ok()?.pop_if_empty().push(&format!("{name}.json"));
    Some(url)
}
async fn fetch(client: reqwest::Client, name: String) -> Result<(), &'static str> {
    let (Some(print), Some(to)) = (list().get(name.as_str()), file(&name)) else {
        return Err("This preset can't be read.");
    };
    for from in FROM {
        let Some(url) = address(from, &name) else { continue };
        let got = client.get(url).timeout(Duration::from_secs(20)).send().await;
        let Ok(got) = got.and_then(|r| r.error_for_status()) else { continue };
        let Some(bytes) = catalog::read_bounded(got, LARGEST).await else { continue };
        if !right(&bytes, print) {
            continue;
        }
        let kept = std::fs::create_dir_all(folder()).is_ok()
            && soranix_core::storage::write_private_file(&to, &bytes).is_ok();
        return if kept { Ok(()) } else { Err("The preset could not be saved.") };
    }
    Err("Could not get the preset. Check your connection.")
}
/// Those with all the words in their names.
fn find(words: &str) -> Vec<&'static str> {
    let words = words.to_lowercase();
    let mut found: Vec<&str> = list().keys().copied().filter(|n| {
        let name = n.to_lowercase();
        words.split_whitespace().all(|w| name.contains(w))
    }).collect();
    // (first those that begin with a letter, whatever signs are in front of it)
    found.sort_by_cached_key(|n| {
        let name = n.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        (!name.starts_with(char::is_alphabetic), name)
    });
    found
}

struct More {
    search: gtk::Entry,
    list: gtk::TreeView,
    says: gtk::Label,
    /// What the rows are, from the top.
    shown: RefCell<Vec<&'static str>>,
    /// Goes up with every click: only the last one is shown.
    asked: Cell<u32>,
}
impl More {
    fn fill(&self) {
        let store = gtk::ListStore::new(&[glib::Type::STRING; 3]);
        let (found, kept) = (find(&self.search.text()), kept());
        for name in &found {
            let there = super::list::is_own(name) || kept.iter().any(|k| k == name);
            store.insert_with_values(None, &[(0, &if there { "✓" } else { "" }), (1, name), (2, &glib::markup_escape_text(name))]);
        }
        self.shown.replace(found);
        self.list.set_model(Some(&store))
    }
    /// The mark in front of one that is there now.
    fn mark(&self, name: &str) {
        let row = self.shown.borrow().iter().position(|n| *n == name);
        let store = self.list.model().and_then(|m| m.downcast::<gtk::ListStore>().ok());
        if let (Some(row), Some(store)) = (row, store) {
            if let Some(at) = store.iter_nth_child(None, row as i32) {
                store.set_value(&at, 0, &"✓".to_value())
            }
        }
    }
}

impl App {
    /// Fetches it, if it isn't there yet, and shows it.
    fn milk_get(self: &Rc<Self>, more: &Rc<More>, name: &'static str) {
        let my = more.asked.get().wrapping_add(1);
        more.asked.set(my);
        let say = |a: &App, text: &str| more.says.set_text(&popup::tr(a.language(), text));
        if super::list::is_own(name) || file(name).is_some_and(|f| f.is_file()) {
            say(self, "This one plays now. Pick another one, or close this window.");
            return self.milk_put_on(name);
        }
        say(self, "Getting the preset...");
        let (a, more) = (Rc::downgrade(self), more.clone());
        self.services.task(fetch(self.services.client.clone(), name.to_owned()), move |got| {
            let Some(a) = a.upgrade() else { return };
            let last = more.asked.get() == my;
            let text = match got {
                Ok(()) => {
                    more.mark(name);
                    if last {
                        a.milk_put_on(name)
                    } else {
                        a.milk_fill()
                    }
                    "This one plays now. Pick another one, or close this window."
                }
                Err(why) => why,
            };
            if last {
                more.says.set_text(&popup::tr(a.language(), text))
            }
        })
    }
    pub(in super::super) fn milk_more(self: &Rc<Self>) {
        if let Some(w) = window::opened(NAME, Path::new("")) {
            return w.present();
        }
        let tr = |text: &str| popup::tr(self.language(), text);
        let (w, body) = window::window(self, NAME, Path::new(""), 452);
        if let Some(milk) = self.milk_window().filter(|m| m.is_visible()) {
            // (it stays above MilkDrop, also on a full screen)
            w.set_transient_for(Some(milk))
        }
        let [left, room] = [15, 490];
        window::label(&body, "lyr-note", &tr("Click a preset: Soranix gets it and plays it at once."), [left, 31, room]);
        let search = window::entry(&body, &tr("Search"), "", [left, 53, 408]);
        search.set_placeholder_text(Some(&tr("Name or artist")));

        let list = gtk::TreeView::new();
        list.set_headers_visible(false);
        list.set_enable_search(false);
        list.set_activate_on_single_click(true);
        list.set_fixed_height_mode(false);
        list.set_widget_name("skin-list");
        // (a tooltip is read as markup)
        list.set_tooltip_column(2);
        for (i, wide) in [22, 440].into_iter().enumerate() {
            let (column, cell) = (gtk::TreeViewColumn::new(), gtk::CellRendererText::new());
            if i == 1 {
                cell.set_ellipsize(gtk::pango::EllipsizeMode::End)
            }
            cell.set_padding(4, 3);
            column.set_sizing(gtk::TreeViewColumnSizing::Fixed);
            column.set_fixed_width(wide);
            gtk::prelude::TreeViewColumnExt::pack_start(&column, &cell, true);
            gtk::prelude::TreeViewColumnExt::add_attribute(&column, &cell, "text", i as i32);
            list.append_column(&column);
        }
        // (all rows are alike: a long list is there at once)
        list.set_fixed_height_mode(true);
        let scroll = ui::scroller();
        window::silver_bar(&scroll);
        scroll.set_widget_name("lyr-list");
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.add(&list);
        put(&body, &scroll, left, 106, room, 260);
        window::sunken(&body, [left, 106, room, 260]);
        let says = window::label(&body, "lyr-note", "", [left, 380, room]);

        let more = Rc::new(More { search, list, says, shown: Default::default(), asked: Cell::new(0) });
        more.fill();
        let me = Rc::downgrade(&more);
        more.search.connect_changed(move |_| {
            if let Some(m) = me.upgrade() {
                m.fill()
            }
        });
        let pick = {
            let (a, more) = (Rc::downgrade(self), Rc::downgrade(&more));
            Rc::new(move |row: i32| {
                let (Some(a), Some(more)) = (a.upgrade(), more.upgrade()) else { return };
                let name = more.shown.borrow().get(row as usize).copied();
                if let Some(name) = name {
                    a.milk_get(&more, name)
                }
            })
        };
        let go = pick.clone();
        more.search.connect_activate(move |_| go(0));
        more.list.connect_row_activated(move |_, path, _| pick(path.indices().first().copied().unwrap_or(-1)));

        // One of those that are listed now, but not there yet.
        let (a, me) = (Rc::downgrade(self), Rc::downgrade(&more));
        let b = window::press(&tr("Surprise me"), window::Face::Gold, move || {
            let (Some(a), Some(more)) = (a.upgrade(), me.upgrade()) else { return };
            let kept = kept();
            let new = |n: &&&'static str| !super::list::is_own(n) && !kept.iter().any(|k| k == **n);
            let name = {
                let shown = more.shown.borrow();
                let new: Vec<&'static str> = shown.iter().filter(new).copied().collect();
                new.choose(&mut rand::thread_rng()).copied()
            };
            if let Some(name) = name {
                a.milk_get(&more, name)
            }
        });
        b.set_tooltip_text(Some(&tr("Gets any preset of this list that you don't have yet")));
        put(&body, &b, left, 411, 130, 28);
        let win = w.downgrade();
        let b = window::press(&tr("Close"), window::Face::Silver, move || {
            if let Some(w) = win.upgrade() {
                w.close()
            }
        });
        put(&body, &b, 429, 411, 76, 28);
        let keys = more.clone();
        w.connect_key_press_event(move |w, e| {
            match e.keyval() {
                key::Escape => w.close(),
                key::Down if keys.search.has_focus() => keys.list.grab_focus(),
                _ => return Propagation::Proceed,
            }
            Propagation::Stop
        });
        more.search.grab_focus();
        w.show_all()
    }
}

#[test]
fn the_list_is_whole_and_leads_only_to_its_own_files() {
    assert!(list().len() > 1000, "{}", list().len());
    for (name, print) in list() {
        assert!(print.len() == 24 && print.bytes().all(|b| b.is_ascii_hexdigit()), "{name}");
        assert!(!name.contains(['/', '\\', ':']) && !name.starts_with('.') && *name != "..", "{name}");
    }
    assert!(file("../settings").is_none() && file("C:/a").is_none() && file("nothing like it").is_none());
    let found = find("geiss DUST");
    assert!(!found.is_empty() && found.iter().all(|n| n.to_lowercase().contains("dust")));
    assert_eq!(find("").len(), list().len());
    assert!(find("")[0].to_lowercase().contains('a') && find("").last().unwrap().contains(|c: char| c.is_ascii_digit()));
    let odd = address(FROM[0], "100% a+b #1 & c′s ").unwrap();
    assert!(odd.as_str().ends_with("/converted/100%25%20a+b%20%231%20&%20c%E2%80%B2s%20.json"), "{odd}");
}
#[test]
fn only_the_right_bytes_are_kept() {
    let good = br#"{"baseVals":{"zoom":1.0},"waves":[],"shapes":[],"warp":"","comp":""}"#;
    let print = |b: &[u8]| format!("{:x}", Sha256::digest(b))[..24].to_owned();
    assert!(right(good, &print(good)));
    assert!(!right(good, &print(b"other")) && !right(good, ""));
    let not_one = br#"{"hello":1}"#;
    assert!(!right(not_one, &print(not_one)) && !right(b"<html>", &print(b"<html>")))
}
#[tokio::test]
#[ignore = "asks the real servers"]
async fn both_places_hand_them_out() {
    let hard = list().iter().filter(|(n, _)| n.contains(['#', '%', '′']) || n.ends_with(' ')).take(4);
    for (name, print) in hard {
        for from in FROM {
            let got = reqwest::get(address(from, name).unwrap()).await.unwrap().error_for_status().unwrap();
            assert!(right(&got.bytes().await.unwrap(), print), "{from} {name}")
        }
    }
}
