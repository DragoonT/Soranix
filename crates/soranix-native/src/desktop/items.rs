//! Whole albums, artists and playlists of a service: what can be done with one from its menu,
//! the user's own playlists there, Pandora's stations and radio stations that drop out.
use super::*;
use std::collections::{BTreeMap, HashSet};

/// The kinds of results a service can be searched for: how its search calls them, and the tab.
pub(super) fn search_tabs(svc: usize) -> &'static [(&'static str, &'static str)] {
    match svc {
        1 | 2 | JF => &[
            ("all", "Songs"),
            ("albums", "Albums"),
            ("artists", "Artists"),
        ],
        3 => &[
            ("all", "Stations"),
            ("tag", "By Genre/Tag"),
            ("country", "By Country"),
            ("url", "By URL"),
        ],
        4 => &[("all", "Stations"), ("albums", "Podcasts")],
        5 => &[
            ("all", "All"),
            ("songs", "Tracks"),
            ("artists", "People"),
            ("albums", "Albums"),
            ("playlists", "Playlists"),
        ],
        YM => &[
            ("all", "All"),
            ("songs", "Songs"),
            ("albums", "Albums"),
            ("artists", "Artists"),
            ("playlists", "Playlists"),
        ],
        _ => &[],
    }
}
/// Pandora's stations: played last first, by name, or as Pandora lists them.
pub(super) const ORDERS: [(&str, &str); 3] = [
    ("recent", "Stations: recently played first"),
    ("az", "Stations: A to Z"),
    ("pandora", "Stations: in Pandora's order"),
];
/// `about` tells an item's id and name.
pub(super) fn station_order<T>(
    mut list: Vec<T>,
    how: &str,
    played: &BTreeMap<String, i64>,
    about: impl Fn(&T) -> (String, String),
) -> Vec<T> {
    match how {
        "az" => list.sort_by_cached_key(|t| controls::natural(&about(t).1)),
        "pandora" => {}
        _ => list.sort_by_cached_key(|t| {
            std::cmp::Reverse(played.get(&about(t).0).copied().unwrap_or(0))
        }),
    }
    list
}
pub(super) fn now_ms() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |d| d.as_millis() as i64)
}
/// Whether `now` is within `limit` ms after `then` (a backward clock or bad value never locks it).
fn within_ms(now: i64, then: i64, limit: i64) -> bool {
    now >= then && now.saturating_sub(then) < limit
}
/// The page of an album, an artist, a playlist or a song on its service's site or server.
pub(super) fn link_of(base: &str, t: &Track) -> Option<String> {
    let id = urlencoding::encode(&t.id);
    let whole = matches!(t.kind.as_str(), "album" | "artist" | "playlist");
    match t.service {
        _ if t.id.is_empty() => None,
        1 if whole && !base.is_empty() => Some(format!("{base}/app/#/{}/{id}/show", t.kind)),
        2 if whole && !base.is_empty() => Some(format!(
            "{base}/web/index.html#!/details?key=%2Flibrary%2Fmetadata%2F{id}"
        )),
        JF if whole && !base.is_empty() => Some(format!("{base}/web/#/details?id={id}")),
        3 if t.id.starts_with("url:") => Some(t.id[4..].into()),
        3 => Some(format!("https://www.radio-browser.info/history/{id}")),
        5 if !t.link.is_empty() => Some(t.link.clone()),
        5 if t.id.starts_with('/') => Some(format!("https://soundcloud.com{}", t.id)),
        SP if t.episode() => Some(format!("https://open.spotify.com/episode/{id}")),
        SP if whole || matches!(t.kind.as_str(), "track" | "show") => {
            Some(format!("https://open.spotify.com/{}/{id}", t.kind))
        }
        YT if t.kind == "track" => Some(format!("https://music.youtube.com/watch?v={id}")),
        YT if t.kind == "playlist" => {
            let list = urlencoding::encode(t.id.strip_prefix("VL").unwrap_or(&t.id));
            Some(format!("https://music.youtube.com/playlist?list={list}"))
        }
        YT => Some(format!("https://music.youtube.com/browse/{id}")),
        YM if !t.link.is_empty() => Some(t.link.clone()),
        YM if t.kind == "track" => Some(format!("https://music.yandex.ru/track/{id}")),
        YM if t.kind == "album" => Some(format!("https://music.yandex.ru/album/{id}")),
        YM if t.kind == "artist" => Some(format!("https://music.yandex.ru/artist/{id}")),
        YM if t.kind == "playlist" => {
            let (owner, kind) = t.id.split_once(':')?;
            Some(format!(
                "https://music.yandex.ru/users/{}/playlists/{}",
                urlencoding::encode(owner),
                urlencoding::encode(kind)
            ))
        }
        _ => None,
    }
}

fn item_link_choices(
    base: &str,
    t: &Track,
    language: usize,
) -> impl Iterator<Item = (String, String, &'static str)> {
    let svc = t.service;
    let group = if svc == SP && t.kind == "playlist" { "Share\t" } else { "" };
    let link = link_of(base, t).map(|link| {
        let label = if svc == SP {
            popup::tr(language, "Copy Spotify link")
        } else {
            format!("Copy {} link", NAMES[svc])
        };
        (format!("{group}{label}"), link, "LINK COPIED")
    });
    let uri = controls::spotify_uri(t).map(|uri| {
        let label = popup::tr(language, "Copy Spotify URI");
        (format!("{group}{label}"), uri, "SPOTIFY URI COPIED")
    });
    link.into_iter().chain(uri)
}

impl App {
    /// A playlist (or station) of the side bar, as the service described it.
    fn listed(&self, svc: usize, id: &str) -> Option<Value> {
        let lists = self.lib.lists.borrow();
        let mut rows = lists.1.iter().filter(|_| lists.0 == svc);
        rows.find(|r| r["id"].as_str() == Some(id)).cloned()
    }
    /// The playlist that is open, when the user may change it.
    pub(super) fn open_own_list(&self) -> Option<(String, Value)> {
        let (id, _) = self.open_playlist()?;
        let row = self.listed(self.svc(), &id)?;
        (row["own"].as_bool() != Some(false)).then_some((id, row))
    }
    /// Loads the songs of an album, an artist or a playlist, and goes on with them.
    pub(super) fn with_songs(
        self: &Rc<Self>,
        t: &Track,
        then: impl FnOnce(&Rc<Self>, Vec<Track>) + 'static,
    ) {
        let t = &self.real_row(t.clone());
        if t.kind == "track" {
            return then(self, vec![t.clone()]);
        }
        if t.service == 0 {
            if self.lib.all.borrow().is_empty() {
                // (My music wasn't opened yet)
                let t = t.clone();
                return self.read_local(move |a, _| then(a, a.local_songs(&t)));
            }
            let rows = self.local_songs(t);
            return then(self, rows);
        }
        if t.service == YT && t.kind == "liked" {
            let list = self.cfg.borrow().yt_favorites.clone();
            let rows = list.iter().filter_map(ytm::Bookmark::track).collect();
            return then(self, rows);
        }
        let new = t.service == 6 && t.id.starts_with("new:");
        if new && !self.confirm("Create this Pandora station?") {
            return;
        }
        self.status(&format!("Loading {}…", t.title));
        let (a, s, creds, t) = (
            self.clone(),
            self.services.clone(),
            self.sp_creds(),
            t.clone(),
        );
        let name = t.title.clone();
        self.services.task(
            async move { library::songs_of(&s, creds, &t).await },
            move |res| match res {
                Ok(rows) if rows.is_empty() => a.status(&format!("No songs found in {name}.")),
                Ok(rows) => {
                    a.status("");
                    then(&a, rows);
                    if new && a.svc() == 6 {
                        a.load_playlists()
                    }
                }
                Err(e) => a.status(&format!("Could not load {name}: {e}")),
            },
        );
    }
    /// The menu of an album, an artist, a playlist or a station.
    pub(super) fn whole_items(self: &Rc<Self>, items: &mut Actions, t: &Track) {
        let svc = t.service;
        let mut add = |label: String, f: Box<dyn Fn()>| items.push((label, f));
        let (a, i) = (self.clone(), t.clone());
        add(
            "Open".into(),
            Box::new(move || {
                a.remember_view();
                a.open_item(&i)
            }),
        );
        let (a, i) = (self.clone(), t.clone());
        add(
            "Play".into(),
            Box::new(move || {
                let list = i.clone();
                a.with_songs(&i, move |a, rows| {
                    a.note_played(&list, 0, &rows);
                    a.play_apart(rows, None)
                })
            }),
        );
        let (a, i) = (self.clone(), t.clone());
        add(
            "Add to queue".into(),
            Box::new(move || a.with_songs(&i, |a, rows| a.queue_tracks(rows))),
        );
        let (a, i) = (self.clone(), t.clone());
        add(
            "Add to Soranix playlist".into(),
            Box::new(move || a.with_songs(&i, |a, rows| a.add_to_list(rows))),
        );
        let (a, i) = (self.clone(), t.clone());
        add(
            "Add to mixed playlist…".into(),
            Box::new(move || a.with_songs(&i, |a, rows| a.add_to_mixed_playlist(rows))),
        );
        self.favorite_item(items, kept::Kept::of(t));
        let mut add = |label: String, f: Box<dyn Fn()>| items.push((label, f));
        let whole = matches!(t.kind.as_str(), "album" | "artist");
        if whole && matches!(svc, 1 | 2 | JF) {
            let known = self.lib.stars.borrow();
            let is = known
                .as_ref()
                .filter(|k| k.0 == svc)
                .map(|k| k.1.contains(&format!("{}:{}", t.kind, t.id)));
            for on in [true, false].into_iter().filter(|on| is != Some(*on)) {
                let label = match (svc, on) {
                    (2, true) => "Rate 5 stars on Plex".into(),
                    (2, false) => "Clear Plex rating".into(),
                    (_, true) => format!("Star on {}", NAMES[svc]),
                    (_, false) => format!("Unstar on {}", NAMES[svc]),
                };
                let (a, i) = (self.clone(), t.clone());
                add(label, Box::new(move || a.star(&i, on)))
            }
        }
        if t.kind == "artist" {
            let (a, i) = (self.clone(), t.clone());
            items.push((
                "About the artist…".into(),
                Box::new(move || a.about_artist(&i)),
            ))
        }
        let own = self.listed(svc, &t.id);
        if t.kind == "playlist" || t.kind == "album" {
            match own {
                Some(row) if row["own"].as_bool() != Some(false) => {
                    self.own_items(items, svc, &row)
                }
                have if svc == 5 && !t.id.starts_with("urn:") => {
                    let on = have.is_none();
                    let label = if on {
                        "Like on SoundCloud (save to library)"
                    } else {
                        "Unlike on SoundCloud (remove from library)"
                    };
                    let (a, i) = (self.clone(), t.clone());
                    items.push((
                        label.into(),
                        Box::new(move || {
                            let done = if on {
                                format!("Liked {}", i.title)
                            } else {
                                format!("Removed {} from your library", i.title)
                            };
                            a.act("likePlaylist", vec![json!(i.id), json!(on)], done, None)
                        }),
                    ))
                }
                _ => {}
            }
        }
        if matches!(t.kind.as_str(), "album" | "playlist") && download::service_can(svc) {
            let (a, i) = (self.clone(), t.clone());
            items.push((
                "Download…".into(),
                Box::new(move || {
                    let name = i.title.clone();
                    a.with_songs(&i, |a, rows| a.download_songs(rows, Some(name)))
                }),
            ))
        }
        self.item_links(items, t);
    }
    pub(super) fn item_links(self: &Rc<Self>, items: &mut Actions, t: &Track) {
        let base = self.services.base(t.service);
        for (label, address, done) in item_link_choices(&base, t, self.language()) {
            let a = self.clone();
            items.push((
                label,
                Box::new(move || {
                    controls::copy(&address);
                    a.flash(done, 1500)
                }),
            ));
        }
    }
    /// The pinned playlists first, the others as they were.
    pub(super) fn pinned_first<T>(&self, svc: usize, list: Vec<T>, id: impl Fn(&T) -> String) -> Vec<T> {
        let pins = &self.cfg.borrow().pins;
        let up = |t: &T| is_pinned(pins, svc, &id(t));
        let (first, rest): (Vec<_>, Vec<_>) = list.into_iter().partition(up);
        first.into_iter().chain(rest).collect()
    }
    /// The name of a playlist in the side bar.
    pub(super) fn pin_name(&self, svc: usize, id: &str, name: &str) -> String {
        let up = is_pinned(&self.cfg.borrow().pins, svc, id);
        format!("{}{name}", if up { "\u{1F4CC} " } else { "" })
    }
    pub(super) fn pin_item(self: &Rc<Self>, items: &mut Actions, svc: usize, id: &str, name: &str) {
        let up = is_pinned(&self.cfg.borrow().pins, svc, id);
        let (a, id, name) = (self.clone(), id.to_owned(), name.to_uppercase());
        items.push((
            if up { "Unpin playlist" } else { "Pin playlist" }.into(),
            Box::new(move || {
                {
                    let pins = &mut a.cfg.borrow_mut().pins;
                    pins.retain(|p| *p != (svc, id.clone()));
                    if !up {
                        pins.push((svc, id.clone()))
                    }
                }
                a.flash(&format!("{}: {name}", if up { "UNPINNED" } else { "PINNED" }), 1500);
                match a.svc() {
                    s if s != svc => {}
                    SP => a.render_sp_sidebar(),
                    YT => a.show_yt_playlists(),
                    _ => a.render_playlists(),
                }
            }),
        ))
    }
    /// The menu of a playlist in the side bar.
    pub(super) fn playlist_menu(self: &Rc<Self>, svc: usize, row: &Value) {
        let text = |k: &str| row[k].as_str().unwrap_or("").to_owned();
        let album = svc == 5 && text("sub").starts_with("Album");
        let t = Track {
            service: svc,
            id: text("id"),
            title: text("name"),
            artist: text("sub"),
            cover: text("img"),
            link: text("link"),
            kind: if album { "album" } else { "playlist" }.into(),
            ..Track::empty()
        };
        let mut items: Actions = vec![];
        self.whole_items(&mut items, &t);
        if svc != 6 {
            self.pin_item(&mut items, svc, &t.id, &t.title);
            return menu(items);
        }
        let m = ui::built(items);
        popup::sep(&m);
        self.order_items(&m);
        popup::show(m)
    }
    pub(super) fn order_items(self: &Rc<Self>, m: &gtk::Menu) {
        for (k, label) in ORDERS {
            let on = self.station_sort() == k;
            self.tick(m, label, on, move |a| {
                a.cfg.borrow_mut().stations = k.into();
                a.render_playlists();
                if !a.lib.nd_shelves.borrow().is_empty()
                    && a.lib.title() == library::DISCOVER
                {
                    a.reload()
                }
            })
        }
    }
    fn station_sort(&self) -> &'static str {
        let now = &self.cfg.borrow().stations;
        ORDERS
            .iter()
            .find(|(k, _)| k == now)
            .map_or("recent", |o| o.0)
    }
    /// Stations in the chosen order, "Shuffle" always first.
    pub(super) fn sort_stations<T>(
        &self,
        list: Vec<T>,
        about: impl Fn(&T) -> (String, String),
    ) -> Vec<T> {
        let (first, rest): (Vec<_>, Vec<_>) =
            list.into_iter().partition(|t| about(t).1 == "Shuffle");
        let played = &self.cfg.borrow().stations_played;
        let rest = station_order(rest, self.station_sort(), played, about);
        first.into_iter().chain(rest).collect()
    }
    /// Remember when a station played last, for their order.
    pub(super) fn station_played(self: &Rc<Self>, station: &str) {
        if station.is_empty() {
            return;
        }
        let now = now_ms();
        {
            let at = &mut self.cfg.borrow_mut().stations_played;
            if at.get(station).is_some_and(|t| within_ms(now, *t, 60_000)) {
                return;
            }
            at.insert(station.into(), now);
        }
        if self.svc() == 6 && self.station_sort() == "recent" {
            self.render_playlists()
        }
    }
    fn star(self: &Rc<Self>, t: &Track, on: bool) {
        let done = match (t.service, on) {
            (2, true) => "Rated 5★",
            (2, false) => "Rating cleared",
            (_, true) => "Starred",
            (_, false) => "Unstarred",
        };
        let list = match (t.service, t.kind.as_str()) {
            (2, "album") => "Top rated albums",
            (2, _) => "Top rated artists",
            (_, "album") => "Starred albums",
            _ => "Starred artists",
        };
        if let Some((_, known)) = self
            .lib
            .stars
            .borrow_mut()
            .as_mut()
            .filter(|(s, _)| *s == t.service)
        {
            let key = format!("{}:{}", t.kind, t.id);
            if on {
                known.insert(key);
            } else {
                known.remove(&key);
            }
        }
        self.act(
            "starItem",
            vec![json!(t.kind), json!(t.id), json!(on)],
            format!("{done}: {}", t.title),
            Some(list),
        )
    }
    /// Which albums and artists have a star, so their menu offers the other choice.
    pub(super) fn load_stars(self: &Rc<Self>) {
        let svc = self.svc();
        if !matches!(svc, 1 | 2 | JF) {
            return;
        }
        let (a, s) = (self.clone(), self.services.clone());
        self.services.task(
            async move { s.dispatch(svc, "starredMore", vec![]).await },
            move |res| {
                if a.svc() != svc {
                    return;
                }
                let Ok(v) = res else { return };
                let mut all = HashSet::new();
                for (kind, list) in [("album", "albums"), ("artist", "artists")] {
                    for row in v[list].as_array().into_iter().flatten() {
                        if let Some(id) = row["id"].as_str() {
                            all.insert(format!("{kind}:{id}"));
                        }
                    }
                }
                a.lib.stars.replace(Some((svc, all)));
            },
        );
    }

    // ---- the user's own playlists ----------------------------------------------------------
    /// Edit, public or private, and delete, for a playlist or a Pandora station of the user's.
    pub(super) fn own_items(self: &Rc<Self>, items: &mut Actions, svc: usize, row: &Value) {
        if svc == 6 {
            if row["quickMix"] != true {
                let (a, row) = (self.clone(), row.clone());
                items.push((
                    "Delete station…".into(),
                    Box::new(move || a.delete_list(svc, &row)),
                ))
            }
            return;
        }
        let (a, r) = (self.clone(), row.clone());
        let label = if svc == JF {
            "Rename playlist…"
        } else {
            "Edit details (name, description)..."
        };
        items.push((label.into(), Box::new(move || a.edit_list(svc, &r))));
        if let Some(now) = row["sharing"].as_str().filter(|_| svc != 2) {
            let public = now == "public";
            let (a, id) = (self.clone(), row["id"].clone());
            items.push((
                if public {
                    "Make private"
                } else {
                    "Make public"
                }
                .into(),
                Box::new(move || {
                    let (to, done) = if public {
                        ("private", "PLAYLIST IS NOW PRIVATE")
                    } else {
                        ("public", "PLAYLIST IS NOW PUBLIC")
                    };
                    let args = vec![id.clone(), json!({ "sharing": to })];
                    a.change_list(svc, "editPlaylist", args, move |a| {
                        a.flash(done, 2000);
                        a.load_playlists()
                    })
                }),
            ))
        }
        let (a, r) = (self.clone(), row.clone());
        items.push((
            "Delete playlist...".into(),
            Box::new(move || a.delete_list(svc, &r)),
        ))
    }
    /// Changes something at a service, and goes on when that worked.
    pub(super) fn change_list(
        self: &Rc<Self>,
        svc: usize,
        op: &'static str,
        args: Vec<Value>,
        done: impl FnOnce(&Rc<Self>) + 'static,
    ) {
        let (a, s) = (self.clone(), self.services.clone());
        self.services.task(
            async move { s.dispatch(svc, op, args).await },
            move |res| match res {
                Ok(_) if a.svc() == svc => done(&a),
                Ok(_) => {}
                Err(e) => a.status(&services::explain(&e)),
            },
        )
    }
    fn edit_list(self: &Rc<Self>, svc: usize, row: &Value) {
        let text = |k: &str| row[k].as_str().unwrap_or("").to_owned();
        let (id, name, about) = (text("id"), text("name"), text("description"));
        let fields: &[&str] = if svc == JF {
            &["Name"]
        } else {
            &["Name", "Description"]
        };
        let title = format!("Edit {} playlist", NAMES[svc]);
        let Some(v) = self.prompt_with_values(&title, fields, false, &[&name, &about]) else {
            return;
        };
        let get = |i: usize| v.get(i).and_then(Value::as_str).unwrap_or("").trim();
        let new = get(0).to_owned();
        if new.is_empty() || (new == name && (svc == JF || get(1) == about)) {
            return;
        }
        let mut change = json!({ "title": new });
        if svc != JF {
            change["description"] = json!(get(1));
        }
        self.change_list(svc, "editPlaylist", vec![json!(id), change], move |a| {
            a.lib.renamed(&id, &new);
            a.load_playlists();
            a.flash("PLAYLIST UPDATED", 2000)
        })
    }
    fn delete_list(self: &Rc<Self>, svc: usize, row: &Value) {
        let text = |k: &str| row[k].as_str().unwrap_or("").to_owned();
        let (id, name) = (text("id"), text("name"));
        let (op, ask) = if svc == 6 {
            (
                "deleteStation",
                format!("Delete the Pandora station \"{name}\"?"),
            )
        } else {
            let on = NAMES[svc];
            (
                "deletePlaylist",
                format!(
                    "Delete \"{name}\" from {on}?\n\nThis can't be undone: {on} has no way to \
                     bring a deleted playlist back."
                ),
            )
        };
        if !self.confirm(&ask) {
            return;
        }
        self.change_list(svc, op, vec![json!(id)], move |a| {
            if a.open_playlist().is_some_and(|(i, _)| i == id) {
                a.back()
            }
            a.load_playlists();
            a.status(&format!("Deleted {name}"))
        })
    }

    // ---- stations --------------------------------------------------------------------------
    /// Pandora's songs run out after a few hours: the station's next ones take their place.
    pub(super) fn pandora_fresh(self: &Rc<Self>, t: &Track) {
        const GONE: &str = "This Pandora song ran out: play its station again";
        let now = now_ms();
        if t.station.is_empty() || within_ms(now, self.fresh.get(), 20_000) {
            return self.song_failed(GONE);
        }
        self.fresh.set(now);
        self.flash("PANDORA: GETTING FRESH SONGS FROM THE STATION...", 2500);
        let (a, s, station) = (self.clone(), self.services.clone(), t.station.clone());
        let (id, ask) = (self.play_id.get(), station.clone());
        self.services.task(
            async move { s.dispatch(6, "more", vec![json!(ask)]).await },
            move |res| {
                if a.play_id.get() != id {
                    return;
                }
                let rows = match res {
                    Ok(v) => services::items(6, &v),
                    Err(e) => return a.song_failed(&services::explain(&e)),
                };
                let had =
                    a.p.borrow_mut()
                        .queue
                        .renew(rows, |t| t.service == 6 && t.station == station);
                if !had {
                    return a.song_failed("the station gave no songs");
                }
                a.refresh_queue();
                a.play()
            },
        )
    }
    /// A station has no end: when it drops out after it really played, it is opened again
    /// instead of going on to the next one.
    pub(super) fn station_again(self: &Rc<Self>) -> bool {
        let live = self.p.borrow().queue.current().is_some_and(Track::live);
        let played = self
            .live_from
            .get()
            .is_some_and(|t| t.elapsed().as_secs() >= 10);
        if !live || !played {
            return false;
        }
        self.live_from.set(None);
        self.flash("RADIO: CONNECTING AGAIN...", 2500);
        let id = self.play_id.get();
        let a = self.clone();
        glib::timeout_add_local_once(Duration::from_secs(1), move || {
            if a.play_id.get() == id && a.p.borrow().a.state != State::Null {
                a.play()
            }
        });
        true
    }
}
#[test]
fn spotify_playlists_group_both_copy_actions_under_share() {
    let id = "a".repeat(22);
    let playlist = Track { service: SP, kind: "playlist".into(), id: id.clone(), ..Track::empty() };
    for language in 0..popup::LANG.len() {
        let choices: Vec<_> = item_link_choices("", &playlist, language).collect();
        assert_eq!(choices, [
            (format!("Share\t{}", popup::tr(language, "Copy Spotify link")),
             format!("https://open.spotify.com/playlist/{id}"), "LINK COPIED"),
            (format!("Share\t{}", popup::tr(language, "Copy Spotify URI")),
             format!("spotify:playlist:{id}"), "SPOTIFY URI COPIED"),
        ]);
    }
    let album = Track { kind: "album".into(), ..playlist.clone() };
    let other = Track { service: YT, ..playlist.clone() };
    for item in [album, other] {
        let choices: Vec<_> = item_link_choices("", &item, 0).collect();
        assert!(!choices.is_empty());
        assert!(choices.iter().all(|(label, _, _)| !label.contains('\t')));
    }
    let missing = Track { id: String::new(), ..playlist };
    assert!(item_link_choices("", &missing, 0).next().is_none());
}
#[test]
fn stations_come_in_the_chosen_order() {
    let list = || vec!["b10", "a", "b2", "c"];
    let about = |s: &&str| (s.to_string(), s.to_string());
    let played = BTreeMap::from([("c".to_string(), 5), ("b2".to_string(), 9)]);
    assert_eq!(
        station_order(list(), "recent", &played, about),
        ["b2", "c", "b10", "a"]
    );
    assert_eq!(
        station_order(list(), "az", &played, about),
        ["a", "b2", "b10", "c"]
    );
    assert_eq!(station_order(list(), "pandora", &played, about), list());
    let extreme = BTreeMap::from([("a".to_string(), i64::MIN), ("c".to_string(), 1)]);
    assert_eq!(station_order(vec!["a", "b", "c"], "recent", &extreme, about), ["c", "b", "a"]);
    assert!(within_ms(10_000, 5_000, 20_000));
    assert!(!within_ms(30_000, 5_000, 20_000));
    assert!(!within_ms(1_000, 5_000, 20_000), "backward clock must not lock refresh");
    assert!(!within_ms(1_000, i64::MIN, 20_000));
}
#[test]
fn pages_of_albums_and_songs() {
    let t = |service, kind: &str, id: &str| Track {
        service,
        kind: kind.into(),
        id: id.into(),
        ..Track::empty()
    };
    let home = "http://home:4533";
    let page = |t: Track| {
        link_of(
            if matches!(t.service, 1 | 2 | JF) {
                home
            } else {
                ""
            },
            &t,
        )
    };
    assert_eq!(
        page(t(1, "album", "a/1")).unwrap(),
        "http://home:4533/app/#/album/a%2F1/show"
    );
    assert_eq!(
        page(t(2, "artist", "12")).unwrap(),
        "http://home:4533/web/index.html#!/details?key=%2Flibrary%2Fmetadata%2F12"
    );
    assert_eq!(
        page(t(JF, "playlist", "ab")).unwrap(),
        "http://home:4533/web/#/details?id=ab"
    );
    // A server's song has no page, and a station of Pandora's neither.
    assert_eq!(page(t(1, "track", "1")), None);
    assert_eq!(page(t(6, "playlist", "1")), None);
    assert_eq!(
        page(t(5, "playlist", "/me/sets/mix")).unwrap(),
        "https://soundcloud.com/me/sets/mix"
    );
    assert_eq!(page(t(5, "playlist", "urn:x")), None);
    assert_eq!(
        page(t(YT, "playlist", "VLabc")).unwrap(),
        "https://music.youtube.com/playlist?list=abc"
    );
    assert_eq!(
        page(t(YM, "track", "12345")).unwrap(),
        "https://music.yandex.ru/track/12345"
    );
    assert_eq!(
        page(t(YM, "album", "99")).unwrap(),
        "https://music.yandex.ru/album/99"
    );
    assert_eq!(
        page(t(YM, "artist", "77")).unwrap(),
        "https://music.yandex.ru/artist/77"
    );
    assert_eq!(
        page(t(YM, "playlist", "alice:3")).unwrap(),
        "https://music.yandex.ru/users/alice/playlists/3"
    );
    let mut episode = t(SP, "track", "5");
    assert!(page(episode.clone()).unwrap().contains("/track/5"));
    episode.uri = url::Url::parse("https://open.spotify.com/episode/5").unwrap();
    assert!(page(episode).unwrap().contains("/episode/5"));
}
fn is_pinned(pins: &[(usize, String)], svc: usize, id: &str) -> bool {
    pins.iter().any(|(s, i)| *s == svc && i == id)
}
#[test]
fn a_pin_belongs_to_one_service() {
    let pins = [(SP, "1".to_owned())];
    assert!(is_pinned(&pins, SP, "1"));
    assert!(!is_pinned(&pins, 1, "1") && !is_pinned(&pins, SP, "2"));
}
