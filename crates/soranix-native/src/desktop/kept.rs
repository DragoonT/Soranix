//! Favorites and Recent across services: playlists, albums, liked lists and stations of every
//! service, kept on this computer. A favorite is opened fresh each time it is played, never
//! from a copy of its songs. The files are the ones the original Soranix writes.
use super::*;
use std::collections::HashSet;

const KINDS: [&str; 7] = [
    "liked", "playlist", "album", "artist", "station", "podcast", "view",
];
const KEEP: usize = 30;
const SHOW: usize = 12;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Kept {
    key: String,
    svc: String,
    kind: String,
    id: String,
    pub name: String,
    sub: String,
    img: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    covers: Vec<String>,
    /// Where it was when it was last played (in "Recent").
    #[serde(skip_serializing_if = "Option::is_none")]
    index: Option<usize>,
}
#[derive(Serialize, Deserialize)]
struct File {
    #[serde(rename = "soranixFavorites")]
    version: u32,
    items: Vec<Value>,
}

/// The name of a service's own list of songs that are liked.
fn liked_name(svc: usize) -> &'static str {
    match svc {
        0 => "All songs",
        1 => "Starred songs",
        2 => "Top rated songs",
        3 | 4 => "Favorite stations",
        5 => "Likes",
        6 => "Shuffle (all stations)",
        YT => "Favorite songs",
        JF => "Favorite songs",
        YM => "Liked songs",
        _ => "Liked Songs",
    }
}
/// A picture's address that says nothing about the user's sign-in.
fn picture_of(t: &Track) -> String {
    match t.service {
        0 if t.uri.scheme() == "file" => t.uri.to_string(),
        s => cache::public_cover(s, &t.cover),
    }
}
impl Kept {
    fn new(svc: usize, kind: &str, id: &str, name: &str) -> Self {
        Self {
            key: format!("{}:{kind}:{id}", SHORT_NAMES[svc]),
            svc: SHORT_NAMES[svc].into(),
            kind: kind.into(),
            id: id.into(),
            name: name.into(),
            ..Default::default()
        }
    }
    pub fn liked(svc: usize) -> Self {
        Self::new(svc, "liked", "liked", liked_name(svc))
    }
    /// A row of the library as something to keep; None when it can't be.
    pub fn of(t: &Track) -> Option<Self> {
        let kind = match t.kind.as_str() {
            "track" if matches!(t.service, 3 | 4) => "station",
            // (a radio station's page, or a station that isn't made yet)
            _ if t.id.starts_with("new:") || (t.service == 4 && t.kind != "track") => return None,
            "liked" => return Some(Self::liked(t.service)),
            "playlist" => "playlist",
            "album" => "album",
            _ => return None,
        };
        if t.id.is_empty() {
            return None;
        }
        let sub = if kind == "station" { "" } else { &t.artist };
        Some(Self {
            sub: sub.into(),
            img: picture_of(t),
            ..Self::new(t.service, kind, &t.id, &t.title)
        })
    }
    /// From a file: only what an item is, nothing else from wherever it came.
    fn from_file(v: &Value) -> Option<Self> {
        let k: Self = serde_json::from_value(v.clone()).ok()?;
        let svc = k.service()?;
        (KINDS.contains(&k.kind.as_str()) && !k.id.is_empty()).then(|| Self {
            sub: k.sub.clone(),
            img: k.img.clone(),
            covers: k.covers.iter().take(4).cloned().collect(),
            ..Self::new(svc, &k.kind, &k.id, &k.name)
        })
    }
    fn service(&self) -> Option<usize> {
        SHORT_NAMES.iter().position(|n| *n == self.svc)
    }
    /// What it looks like for a list without a picture of its own: its songs' covers.
    fn looks(&mut self, songs: &[Track]) {
        let mut seen = HashSet::new();
        self.covers = songs
            .iter()
            .filter(|t| services::has_picture(t))
            .map(picture_of)
            .filter(|c| !c.is_empty() && seen.insert(c.clone()))
            .take(4)
            .collect();
    }
    fn track(&self, kind: &str, id: &str) -> Track {
        let svc = self.service().unwrap_or(0);
        let picture = match self.img.as_str() {
            "" => self.covers.first().cloned().unwrap_or_default(),
            img => img.into(),
        };
        let mut t = Track {
            service: svc,
            kind: kind.into(),
            id: id.into(),
            title: self.name.clone(),
            artist: self.sub.clone(),
            ..Track::empty()
        };
        match url::Url::parse(&picture) {
            Ok(file) if svc == 0 && file.scheme() == "file" => t.uri = file,
            _ => t.cover = picture,
        }
        t
    }
    /// As a card of the library.
    fn card(&self) -> Track {
        let svc = self.service().unwrap_or(0);
        let mut t = self.track("shared", &self.key);
        if t.title.is_empty() {
            t.title = NAMES[svc].into()
        }
        let kind = match self.kind.as_str() {
            "liked" => "liked list",
            "view" => "list",
            k => k,
        };
        t.artist = format!("{} · {kind}", NAMES[svc]);
        t
    }
    /// The list, album or station itself.
    pub fn real(&self) -> Track {
        match self.kind.as_str() {
            "station" if matches!(self.service(), Some(3 | 4)) => self.track("track", &self.id),
            "station" | "podcast" | "view" => self.track("playlist", &self.id),
            kind => self.track(kind, &self.id),
        }
    }
}
/// Puts an item in front, once.
fn put_first(list: &mut Vec<Kept>, item: Kept) {
    list.retain(|k| k.key != item.key);
    list.insert(0, item);
    list.truncate(KEEP)
}
/// Items of a file that aren't in the list yet are added at its end.
fn add_from_file(list: &mut Vec<Kept>, text: &str) -> Option<usize> {
    let file: File = serde_json::from_str(text).ok()?;
    if file.version != 1 {
        return None;
    }
    for k in file.items.iter().filter_map(Kept::from_file) {
        if list.iter().all(|x| x.key != k.key) {
            list.push(k)
        }
    }
    Some(list.len())
}
/// A card without a picture: the service's name in its colour.
pub(super) fn tile(svc: usize, side: i32) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    let s = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, side, side).ok()?;
    let c = gtk::cairo::Context::new(&s).ok()?;
    let color: gtk::gdk::RGBA = COLORS[svc].parse().ok()?;
    let (r, g, b) = (color.red(), color.green(), color.blue());
    c.set_source_rgb(0.07, 0.07, 0.1);
    c.paint().ok()?;
    c.set_source_rgb(r, g, b);
    let mid = side as f64 / 2.;
    // (Soranix's play mark, and the name below it)
    c.arc(mid, mid - 14., 22., 0., std::f64::consts::TAU);
    c.fill().ok()?;
    c.set_source_rgb(0.07, 0.07, 0.1);
    c.move_to(mid - 7., mid - 25.);
    c.line_to(mid + 13., mid - 14.);
    c.line_to(mid - 7., mid - 3.);
    c.fill().ok()?;
    c.set_source_rgb(r, g, b);
    c.select_font_face(
        "Arial",
        gtk::cairo::FontSlant::Normal,
        gtk::cairo::FontWeight::Bold,
    );
    c.set_font_size(15.);
    let e = c.text_extents(NAMES[svc]).ok()?;
    c.move_to(mid - e.width() / 2. - e.x_bearing(), mid + 34.);
    c.show_text(NAMES[svc]).ok()?;
    drop(c);
    gtk::gdk::pixbuf_get_from_surface(&s, 0, 0, side, side)
}

impl App {
    fn kept(&self, key: &str) -> Option<Kept> {
        let c = self.cfg.borrow();
        let mut all = c.kept_favorites.iter().chain(&c.kept_recent);
        all.find(|k| k.key == key).cloned()
    }
    /// What a card of Favorites or Recent stands for; any other row as it is.
    pub(super) fn real_row(&self, t: Track) -> Track {
        if t.kind != "shared" {
            return t;
        }
        self.kept(&t.id).map_or(t, |k| k.real())
    }
    pub(super) fn is_kept_page(&self) -> bool {
        self.lib
            .rows
            .borrow()
            .first()
            .is_some_and(|t| t.kind == "shared")
    }
    /// The page with what is kept: "Favorites", or "Recent".
    pub(super) fn open_kept(self: &Rc<Self>, favorites: bool) {
        if favorites {
            self.fill_kept()
        }
        let rows: Vec<Track> = {
            let c = self.cfg.borrow();
            match favorites {
                true => c.kept_favorites.iter().map(Kept::card).collect(),
                false => c.kept_recent.iter().take(SHOW).map(Kept::card).collect(),
            }
        };
        let none = rows.is_empty();
        let name = if favorites { "Favorites" } else { "Recent" };
        self.show_cards_page(rows, name, &popup::tr(self.language(), "All your services"));
        if none {
            self.status(match favorites {
                true => "Nothing here yet: right-click a playlist, album or radio station and pick Add to Favorites.",
                false => "Nothing played yet.",
            })
        }
    }
    /// The first time: the liked list of each service that is set up here.
    fn fill_kept(&self) {
        let mut c = self.cfg.borrow_mut();
        if std::mem::replace(&mut c.kept_filled, true) {
            return;
        }
        let mut new = vec![];
        if !(c.folders.is_empty() && c.files.is_empty()) {
            new.push(0)
        }
        if self.spotify_connected() {
            new.push(SP)
        }
        if !c.yt_favorites.is_empty() {
            new.push(YT)
        }
        new.extend(
            [1, 2, 5, 6, JF, YM]
                .iter()
                .filter(|s| self.services.signed_in(**s)),
        );
        for k in new.into_iter().map(Kept::liked) {
            if c.kept_favorites.iter().all(|x| x.key != k.key) {
                c.kept_favorites.push(k)
            }
        }
    }
    pub(super) fn keep_favorite(self: &Rc<Self>, k: Kept) {
        let name = k.name.to_uppercase();
        {
            let mut c = self.cfg.borrow_mut();
            if c.kept_favorites.iter().all(|x| x.key != k.key) {
                c.kept_favorites.push(k)
            }
        }
        self.flash(&format!("ADDED {name} TO FAVORITES"), 2000);
        if self.is_kept_page() && self.lib.title() == "Favorites" {
            self.open_kept(true)
        }
    }
    /// "Add to Favorites", for what can be kept.
    pub(super) fn favorite_item(self: &Rc<Self>, items: &mut Actions, k: Option<Kept>) {
        let Some(k) = k else {
            return;
        };
        let station = k.kind == "station";
        let a = self.clone();
        items.push((
            match station {
                true => "Add station to Favorites".into(),
                false => "Add to Favorites".into(),
            },
            Box::new(move || a.keep_favorite(k.clone())),
        ))
    }
    /// The list or station that plays now, for the player's own menu.
    pub(super) fn playing_from(&self) -> Option<Kept> {
        let p = self.p.borrow();
        let now = p.queue.current()?;
        if let Some(k) = Kept::of(now) {
            return Some(k);
        }
        p.own.as_ref()?;
        let c = self.cfg.borrow();
        let first = c.kept_recent.first()?;
        (first.svc == SHORT_NAMES[now.service]).then(|| first.clone())
    }
    /// A list (or a station) is played: it goes on top of "Recent".
    pub(super) fn note_played(&self, item: &Track, index: usize, songs: &[Track]) {
        let Some(mut k) = Kept::of(item) else {
            return;
        };
        let station = k.kind == "station";
        if !station {
            k.looks(songs);
            k.index = Some(index);
        }
        let mut c = self.cfg.borrow_mut();
        if let Some(f) = c.kept_favorites.iter_mut().find(|f| f.key == k.key) {
            if !k.covers.is_empty() {
                f.covers.clone_from(&k.covers)
            }
        }
        put_first(&mut c.kept_recent, k)
    }
    /// Play one of them. The library stays where it is.
    pub(super) fn play_kept(self: &Rc<Self>, key: &str) {
        let Some(k) = self.kept(key) else {
            return;
        };
        let t = k.real();
        if t.kind == "track" {
            return self.play_apart(vec![t], Some(0));
        }
        let start = k.index.unwrap_or(0);
        let item = t.clone();
        self.with_songs(&t, move |a, rows| {
            let start = start.min(rows.len().saturating_sub(1));
            a.note_played(&item, start, &rows);
            a.play_apart(rows, Some(start))
        })
    }
    /// The menu of a card in Favorites or Recent.
    pub(super) fn kept_menu(self: &Rc<Self>, key: &str) {
        let favorites = self.lib.title() == "Favorites";
        let mut items: Actions = vec![];
        let (a, k) = (self.clone(), key.to_owned());
        items.push(("Play".into(), Box::new(move || a.play_kept(&k))));
        let Some(kept) = self.kept(key) else {
            return;
        };
        let (a, t) = (self.clone(), kept.real());
        if t.kind != "track" {
            let t2 = t.clone();
            items.push((
                "Add to queue".into(),
                Box::new(move || a.with_songs(&t2, |a, rows| a.queue_tracks(rows))),
            ));
            let a = self.clone();
            items.push((
                "Add to Soranix playlist".into(),
                Box::new(move || a.with_songs(&t, |a, rows| a.add_to_list(rows))),
            ));
        }
        if !favorites {
            self.favorite_item(&mut items, Some(kept));
            return menu(items);
        }
        let list = self.cfg.borrow().kept_favorites.clone();
        let (at, last) = (
            list.iter().position(|k| k.key == key).unwrap_or(0),
            list.len().saturating_sub(1),
        );
        for (label, to, there) in [
            ("Move to the start", 0, at == 0),
            ("Move up", at.saturating_sub(1), at == 0),
            ("Move down", at + 1, at >= last),
        ] {
            if there {
                continue;
            }
            let a = self.clone();
            items.push((
                label.into(),
                Box::new(move || {
                    {
                        let list = &mut a.cfg.borrow_mut().kept_favorites;
                        if at < list.len() {
                            let k = list.remove(at);
                            list.insert(to.min(list.len()), k)
                        }
                    }
                    a.open_kept(true)
                }),
            ))
        }
        let (a, k) = (self.clone(), key.to_owned());
        items.push((
            "Remove from Favorites".into(),
            Box::new(move || {
                a.cfg.borrow_mut().kept_favorites.retain(|x| x.key != k);
                a.open_kept(true)
            }),
        ));
        menu(items)
    }
    /// Settings > Favorites: kept in a file (a new computer), or from one.
    pub(super) fn favorites_menu(self: &Rc<Self>) -> gtk::Menu {
        let m = popup::popup();
        for (label, on) in [("Open Favorites", true), ("Open Recent", false)] {
            self.item(&m, label, move |a| {
                a.windows[3].show();
                a.windows[3].present();
                a.remember_view();
                a.open_kept(on)
            })
        }
        popup::sep(&m);
        self.item(&m, "Save Favorites to a file...", |a| {
            a.fill_kept();
            let name = Some("Soranix favorites.json");
            let title = "Save Favorites to a file";
            let Some(path) = extras::pick(&a.windows[0], title, name) else {
                return;
            };
            let items = a.cfg.borrow().kept_favorites.clone();
            let items = items.iter().filter_map(|k| serde_json::to_value(k).ok());
            let file = File {
                version: 1,
                items: items.collect(),
            };
            let done = serde_json::to_vec(&file).is_ok_and(|d| std::fs::write(path, d).is_ok());
            a.flash(
                match done {
                    true => "FAVORITES SAVED",
                    false => "COULD NOT SAVE THE FILE",
                },
                2500,
            )
        });
        for (label, anew) in [
            ("Add Favorites from a file...", false),
            ("Replace Favorites with a file...", true),
        ] {
            self.item(&m, label, move |a| {
                let title = label.trim_end_matches('.');
                let Some(path) = extras::pick(&a.windows[0], title, None) else {
                    return;
                };
                let mut list = match anew {
                    true => vec![],
                    false => a.cfg.borrow().kept_favorites.clone(),
                };
                let text = std::fs::read(path).unwrap_or_default();
                let Some(n) = add_from_file(&mut list, &local::text_of(&text)) else {
                    a.flash("THAT IS NOT A SORANIX FAVORITES FILE", 3000);
                    return;
                };
                {
                    let mut c = a.cfg.borrow_mut();
                    c.kept_favorites = list;
                    c.kept_filled = true;
                }
                a.flash(&format!("FAVORITES: {n} NOW"), 3000);
                if a.lib.title() == "Favorites" {
                    a.open_kept(true)
                }
            })
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(svc: usize, kind: &str, id: &str) -> Track {
        Track {
            service: svc,
            kind: kind.into(),
            id: id.into(),
            title: format!("{kind} {id}"),
            ..Track::empty()
        }
    }
    #[test]
    fn what_can_be_kept() {
        let key = |t: &Track| Kept::of(t).map(|k| k.key);
        assert_eq!(
            key(&row(SP, "playlist", "7")).unwrap(),
            "spotify:playlist:7"
        );
        assert_eq!(key(&row(3, "track", "ab")).unwrap(), "rb:station:ab");
        assert_eq!(key(&row(1, "track", "ab")), None);
        assert_eq!(key(&row(1, "artist", "ab")), None);
        assert_eq!(key(&row(6, "playlist", "new:rock")), None);
        let k = Kept::of(&row(4, "track", "s1")).unwrap();
        assert_eq!(
            (k.real().kind.as_str(), k.card().kind.as_str()),
            ("track", "shared")
        );
        assert_eq!(k.card().artist, "TuneIn · station");
    }
    #[test]
    fn a_favorites_file_of_the_original() {
        let text = r#"{"soranixFavorites":1,"items":[
            {"key":"spotify:liked:liked","svc":"spotify","kind":"liked","id":"liked","name":"Liked Songs","sub":"","img":""},
            {"key":"x","svc":"rb","kind":"station","id":"12-ab","name":"Jazz","sub":"","img":"https://a/b.png","covers":["1","2","3","4","5"]},
            {"svc":"nope","kind":"album","id":"1"},{"svc":"jf","kind":"song","id":"1"},{"svc":"jf","kind":"album","id":""},7]}"#;
        let mut list = vec![Kept::liked(SP)];
        assert_eq!(add_from_file(&mut list, text), Some(2));
        assert_eq!(
            (list[1].key.as_str(), list[1].covers.len()),
            ("rb:station:12-ab", 4)
        );
        assert_eq!(add_from_file(&mut list, "{\"items\":[]}"), None);
        assert_eq!(
            add_from_file(&mut list, "{\"soranixFavorites\":2,\"items\":[]}"),
            None
        );
        // what is written can be read again
        let items = list
            .iter()
            .map(|k| serde_json::to_value(k).unwrap())
            .collect();
        let text = serde_json::to_string(&File { version: 1, items }).unwrap();
        let mut again = vec![];
        add_from_file(&mut again, &text);
        assert_eq!(again, list);
    }
    #[test]
    fn recent_has_each_list_once() {
        let mut list = vec![];
        for id in ["1", "2", "1"] {
            put_first(&mut list, Kept::of(&row(JF, "album", id)).unwrap())
        }
        let ids: Vec<&str> = list.iter().map(|k| k.id.as_str()).collect();
        assert_eq!(ids, ["1", "2"]);
    }
}
