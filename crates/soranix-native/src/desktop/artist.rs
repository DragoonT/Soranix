//! The artist window: a picture, a short biography, facts and official links. They come from
//! MusicBrainz (an open music database) and Wikipedia; only the artist's name is sent there, or
//! the address of the artist's page on Spotify.
use std::ops::Range;
use super::*;
use std::collections::HashMap;

const NAME: &str = "SORANIX ARTIST";
const PICTURE: i32 = 240;
/// MusicBrainz and Wikipedia turn away programs that don't say what they are.
const AGENT: &str = "desktop-music-player/1.0";
const MUSIC: [&str; 23] = [
    "musician",
    "singer",
    "rapper",
    "band",
    "group",
    "producer",
    "dj",
    "composer",
    "songwriter",
    "duo",
    "trio",
    "vocalist",
    "trackmaker",
    "idol",
    "artist",
    "guitarist",
    "pianist",
    "orchestra",
    "drummer",
    "bassist",
    "violinist",
    "quartet",
    "ensemble",
];
const LINKS: [(&str, &str); 16] = [
    ("instagram.com", "Instagram"),
    ("twitter.com", "X"),
    ("x.com", "X"),
    ("youtube.com", "YouTube"),
    ("tiktok.com", "TikTok"),
    ("soundcloud.com", "SoundCloud"),
    ("bandcamp.com", "Bandcamp"),
    ("facebook.com", "Facebook"),
    ("music.apple.com", "Apple Music"),
    ("itunes.apple.com", "Apple Music"),
    ("twitch.tv", "Twitch"),
    ("patreon.com", "Patreon"),
    ("genius.com", "Genius"),
    ("discogs.com", "Discogs"),
    ("last.fm", "Last.fm"),
    ("wikipedia.org", "Wikipedia"),
];
#[derive(Clone, Default, Debug, PartialEq)]
struct About {
    text: String,
    page: String,
    picture: String,
    facts: Vec<String>,
    links: Vec<(String, String)>,
    /// MusicBrainz did not answer: nothing to be kept.
    busy: bool,
}
thread_local! {
    /// Artists looked at since the start.
    static KNOWN: RefCell<HashMap<String, About>> = Default::default();
}
async fn json_of(client: &reqwest::Client, url: &str) -> Option<Value> {
    for wait in [2000, 4000, 0] {
        let r = client
            .get(url)
            .header("User-Agent", AGENT)
            .header("Accept", "application/json")
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .ok()?;
        if r.status().as_u16() == 503 && wait > 0 {
            tokio::time::sleep(Duration::from_millis(wait)).await; // (busy)
            continue;
        }
        let r = r.error_for_status().ok()?;
        let bytes = catalog::read_bounded(r, 4 * 1024 * 1024).await?;
        return serde_json::from_slice(&bytes).ok();
    }
    None
}
fn base(path: &str, query: &[(&str, &str)]) -> String {
    let mut url = url::Url::parse("https://musicbrainz.org/ws/2/").unwrap();
    url = url.join(path).unwrap_or(url);
    url.query_pairs_mut()
        .extend_pairs(query)
        .append_pair("fmt", "json");
    url.into()
}
/// MusicBrainz asks for at most one request in a second.
async fn a_second() {
    tokio::time::sleep(Duration::from_millis(1100)).await
}
/// None: no answer. Some(None): nobody there has that name.
async fn find_id(
    client: &reqwest::Client,
    name: &str,
    spotify: Option<&str>,
) -> Option<Option<String>> {
    if let Some(id) = spotify {
        let page = format!("https://open.spotify.com/artist/{id}");
        let url = base("url", &[("resource", &page), ("inc", "artist-rels")]);
        let v = json_of(client, &url).await.unwrap_or_default();
        a_second().await;
        let mut all = v["relations"].as_array().into_iter().flatten();
        if let Some(id) = all.find_map(|r| r["artist"]["id"].as_str()) {
            return Some(Some(id.into()));
        }
    }
    let quoted = name.replace(['"', '\\'], " ");
    let query = format!("artist:\"{quoted}\"");
    let url = base("artist", &[("query", &query), ("limit", "5")]);
    let v = json_of(client, &url).await?;
    a_second().await;
    Some(same_name(&v, name))
}
/// Only an artist who is called exactly like that: a wrong biography is worse than none.
fn same_name(found: &Value, name: &str) -> Option<String> {
    let fits = |a: &&Value| {
        a["score"].as_u64().unwrap_or(0) >= 95
            && a["name"]
                .as_str()
                .is_some_and(|n| n.to_lowercase() == name.to_lowercase())
    };
    let all = found["artists"].as_array()?;
    all.iter().find(fits)?["id"].as_str().map(String::from)
}
fn addresses(artist: &Value) -> Vec<(&str, &str)> {
    let all = artist["relations"].as_array().into_iter().flatten();
    all.filter_map(|r| {
        Some((
            r["type"].as_str().unwrap_or(""),
            r["url"]["resource"].as_str()?,
        ))
    })
    .collect()
}
fn links(artist: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for (kind, page) in addresses(artist) {
        let Some(host) = url::Url::parse(page)
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https"))
            .and_then(|u| u.host_str().map(String::from))
        else {
            continue;
        };
        let on = |site: &str| host == site || host.ends_with(&format!(".{site}"));
        let known = LINKS.iter().find(|(site, _)| on(site)).map(|(_, n)| *n);
        let Some(name) = known.or((kind == "official homepage").then_some("Website")) else {
            continue;
        };
        if out.iter().all(|(n, _)| n != name) {
            out.push((name.into(), page.into()))
        }
    }
    out
}
fn facts(artist: &Value) -> Vec<String> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let mut out = vec![];
    let person = artist["type"] == "Person";
    let kind = match artist["type"].as_str() {
        Some("Person") => "Solo artist",
        other => other.unwrap_or(""),
    };
    let from = [&artist["area"]["name"], &artist["begin-area"]["name"]];
    let from = from.into_iter().map(text).find(|s| !s.is_empty());
    let from = from.map(|f| format!("from {f}")).unwrap_or_default();
    let line = format!("{kind} {from}");
    if !line.trim().is_empty() {
        out.push(format!("{}.", line.trim()))
    }
    let life = &artist["life-span"];
    let (begin, end) = (text(&life["begin"]), text(&life["end"]));
    let year = |s: &str| s.chars().take(4).collect::<String>();
    if !begin.is_empty() {
        let until = if life["ended"] == true && !end.is_empty() {
            format!(", until {}", year(&end))
        } else {
            String::new()
        };
        out.push(if person {
            format!("Born {begin}{until}.")
        } else {
            format!("Active since {}{until}.", year(&begin))
        })
    }
    let note = text(&artist["disambiguation"]);
    if let Some(c) = note.chars().next() {
        out.push(format!(
            "{}{}.",
            c.to_uppercase(),
            &note[c.len_utf8()..].trim_end_matches('.')
        ))
    }
    out
}
/// The language and the title of an article: linked on MusicBrainz, or through Wikidata.
async fn article(client: &reqwest::Client, artist: &Value) -> Option<(String, String)> {
    let all = addresses(artist);
    if let Some(found) = all.iter().find_map(|(_, u)| wiki_page(u)) {
        return Some(found);
    }
    let item = all.iter().find_map(|(_, u)| {
        let id = u.split("wikidata.org/wiki/").nth(1)?;
        let digits = id.strip_prefix('Q')?;
        (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())).then_some(id)
    })?;
    let ask = "https://www.wikidata.org/w/api.php?action=wbgetentities&props=sitelinks&format=json";
    let v = json_of(client, &format!("{ask}&ids={item}")).await?;
    site_of(&v["entities"][item]["sitelinks"])
}
fn wiki_page(address: &str) -> Option<(String, String)> {
    let u = url::Url::parse(address).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    let language = u.host_str()?.strip_suffix(".wikipedia.org")?;
    let title = u.path().strip_prefix("/wiki/")?;
    let title = urlencoding::decode(title).ok()?.into_owned();
    (!language.is_empty()
        && !language.starts_with('-')
        && !language.ends_with('-')
        && language
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !title.is_empty())
    .then(|| (language.to_owned(), title))
}
fn site_of(links: &Value) -> Option<(String, String)> {
    let links = links.as_object()?;
    let of = |site: &str| {
        let language = site.strip_suffix("wiki")?;
        let other = [
            "commons", "species", "meta", "wikidata", "sources", "simple",
        ];
        if language.is_empty()
            || other.contains(&language)
            || language.starts_with('_')
            || language.ends_with('_')
            || !language.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        {
            return None;
        }
        let title = links.get(site)?["title"].as_str()?;
        Some((language.replace('_', "-"), title.to_owned()))
    };
    ["enwiki", "jawiki"]
        .into_iter()
        .find_map(of)
        .or_else(|| links.keys().find_map(|k| of(k)))
}
/// `sure`: the article is known to be about the artist; otherwise it has to sound like it.
fn read_article(v: &Value, sure: bool) -> Option<(String, String, String)> {
    let text = v["extract"].as_str().filter(|t| !t.is_empty())?;
    if v["type"] == "disambiguation" {
        return None;
    }
    let start: String = text.chars().take(300).collect();
    let about = format!("{} {start}", v["description"].as_str().unwrap_or("")).to_lowercase();
    let music = about
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| MUSIC.contains(&w));
    if !sure && !music {
        return None;
    }
    let page = v["content_urls"]["desktop"]["page"]
        .as_str()
        .filter(|s| {
            url::Url::parse(s)
                .ok()
                .is_some_and(|u| matches!(u.scheme(), "http" | "https"))
        })
        .unwrap_or_default()
        .to_owned();
    let picture = v["thumbnail"]["source"].as_str().unwrap_or_default().to_owned();
    Some((text.to_owned(), page, picture))
}
async fn look_up(client: reqwest::Client, names: Vec<String>, spotify: Option<String>) -> About {
    let mut out = About::default();
    let mut artist = Value::Null;
    for name in &names {
        let Some(id) = find_id(&client, name, spotify.as_deref()).await else {
            out.busy = true;
            break;
        };
        if let Some(id) = id {
            let url = base(&format!("artist/{id}"), &[("inc", "url-rels")]);
            let found = json_of(&client, &url).await;
            out.busy = found.is_none();
            artist = found.unwrap_or_default();
            break;
        }
    }
    out.facts = facts(&artist);
    out.links = links(&artist);
    let known = article(&client, &artist).await;
    let sure = known.is_some();
    let tries = match known {
        Some(page) => vec![page],
        None => names.iter().map(|n| ("en".into(), n.clone())).collect(),
    };
    for (language, title) in tries {
        let title = title.replace(' ', "_");
        let page = urlencoding::encode(&title);
        let url = format!("https://{language}.wikipedia.org/api/rest_v1/page/summary/{page}");
        let v = json_of(&client, &url).await.unwrap_or_default();
        if let Some((text, page, picture)) = read_article(&v, sure) {
            (out.text, out.page, out.picture) = (text, page, picture);
            break;
        }
    }
    if !out.page.is_empty() && out.links.iter().all(|(n, _)| n != "Wikipedia") {
        out.links.push(("Wikipedia".into(), out.page.clone()))
    }
    out
}
fn trusted_picture_url(address: &str) -> Option<url::Url> {
    let u = url::Url::parse(address).ok()?;
    let host = u.host_str()?;
    if u.scheme() != "https"
        || u.port().is_some()
        || !u.username().is_empty()
        || u.password().is_some()
        || host.starts_with('.')
        || !(host == "wikimedia.org" || host.ends_with(".wikimedia.org"))
    {
        return None;
    }
    Some(u)
}
async fn picture(address: String) -> Option<Vec<u8>> {
    let u = trusted_picture_url(&address)?;
    let client = services::no_redirect_client();
    let bytes = services::fetch_checked(
        &client,
        u,
        None,
        Some(AGENT),
        12 * 1024 * 1024,
        Duration::from_secs(20),
        |u| trusted_picture_url(u.as_str()).is_some(),
    )
    .await?;
    let small = move || skin::decode_small(&bytes, PICTURE as u32);
    tokio::task::spawn_blocking(small).await.ok()?
}
fn heading(text: &str) -> gtk::Label {
    let l = about::line(text, true);
    l.set_margin_top(12);
    l
}
fn clear(b: &gtk::Box) {
    for w in b.children() {
        b.remove(&w)
    }
}
/// The artists in a song's line: their ids, when the service gave them, their names, and where
/// each is in the text.
fn names(text: &str, known: &[(String, String)]) -> Vec<(String, String, Range<usize>)> {
    let (mut out, mut from) = (vec![], 0);
    for (id, name) in known {
        let Some(at) = text[from..].find(name.as_str()) else { continue };
        let place = from + at..from + at + name.len();
        from = place.end;
        out.push((id.clone(), name.clone(), place))
    }
    if !known.is_empty() && out.len() == known.len() {
        return out;
    }
    // Without them a comma stands between two artists, and an "&" before the last of a longer
    // line. Not in a band's own name.
    const BANDS: [&str; 6] = ["Earth, Wind", "Crosby, Stills", "Blood, Sweat", "Emerson, Lake", "Peter, Paul", "Tyler, The"];
    let mut ends = vec![];
    if !BANDS.iter().any(|b| text.contains(b)) {
        ends.extend(text.match_indices([',', '•', ';']).map(|(i, s)| (i, s.len())));
        if let Some(&(last, _)) = ends.last() {
            ends.extend(text[last..].match_indices(" & ").map(|(i, s)| (last + i, s.len())))
        }
    }
    ends.push((text.len(), 0));
    out.clear();
    let mut from = 0;
    for (end, len) in ends {
        let part = &text[from..end];
        let name = part.trim();
        if !name.is_empty() {
            let start = from + part.len() - part.trim_start().len();
            out.push((String::new(), name.to_owned(), start..start + name.len()))
        }
        from = end + len
    }
    out
}
impl App {
    /// The artists' names in the Now Playing window: each is a link of its own to the artist window.
    pub(super) fn artist_name(self: &Rc<Self>) -> gtk::EventBox {
        let area = gtk::EventBox::new();
        area.set_visible_window(false);
        area.add(&self.artist);
        area.set_tooltip_text(Some("About the artist"));
        area.add_events(
            gtk::gdk::EventMask::POINTER_MOTION_MASK | gtk::gdk::EventMask::LEAVE_NOTIFY_MASK,
        );
        let a = self.clone();
        area.connect_button_press_event(move |_, e| {
            let found = (e.button() == 1).then(|| a.name_at(e.position())).flatten();
            let Some((one, _)) = found else {
                return glib::Propagation::Proceed;
            };
            a.about_artist(&one);
            glib::Propagation::Stop
        });
        // The name under the pointer lights up.
        let lit: Rc<RefCell<Option<Range<usize>>>> = Default::default();
        let (a, old) = (Rc::downgrade(self), lit.clone());
        area.connect_motion_notify_event(move |area, e| {
            if let Some(a) = a.upgrade() {
                a.light_name(area, &old, a.name_at(e.position()).map(|n| n.1))
            }
            glib::Propagation::Proceed
        });
        let (a, old) = (Rc::downgrade(self), lit.clone());
        area.connect_leave_notify_event(move |area, _| {
            if let Some(a) = a.upgrade() {
                a.light_name(area, &old, None)
            }
            glib::Propagation::Proceed
        });
        self.artist.connect_label_notify(move |l| {
            lit.take();
            l.set_attributes(None)
        });
        area
    }
    /// The artist whose name is at this place, and where the name is in the line. (the area is as
    /// wide as the window, the names are not)
    fn name_at(&self, (x, y): (f64, f64)) -> Option<(Track, Range<usize>)> {
        use gtk::pango::SCALE;
        let t = self.has_artist()?;
        let layout = self.artist.layout()?;
        let at = self.artist.allocation();
        let from = self.artist.layout_offsets();
        let (x, y) = (x as i32 - (from.0 - at.x()), y as i32 - (from.1 - at.y()));
        let (wide, high) = layout.pixel_size();
        if x < 0 || x > wide + 2 {
            return None;
        }
        let (_, byte, _) = layout.xy_to_index(x * SCALE, y.clamp(0, high - 1) * SCALE);
        let text = self.artist.text();
        let (id, name, place) = names(&text, &t.singers())
            .into_iter()
            .find(|n| n.2.contains(&(byte as usize)))?;
        let one = catalog::sp_artist(&id, &name).unwrap_or(Track { artist: name, artists: vec![], ..t });
        Some((one, place))
    }
    /// The song that plays, unless it is a station or a podcast: they have no artist.
    fn has_artist(&self) -> Option<Track> {
        let now = self.p.borrow().queue.current().cloned();
        now.filter(|t| !t.episode() && !matches!(t.service, 3 | 4))
    }
    fn light_name(&self, area: &gtk::EventBox, old: &RefCell<Option<Range<usize>>>, new: Option<Range<usize>>) {
        use gtk::pango;
        if *old.borrow() == new {
            return;
        }
        let attrs = new.as_ref().map(|place| {
            let [r, g, b] = {
                let p = self.p.borrow();
                let ink = if p.classic { [255; 3] } else { p.art.look.colors["winText"] };
                ink.map(|v| u16::from(v) * 257)
            };
            let all = pango::AttrList::new();
            let line = pango::AttrInt::new_underline(pango::Underline::Single);
            let ink = pango::AttrColor::new_foreground(r, g, b);
            for mut a in [pango::Attribute::from(line), ink.into()] {
                a.set_start_index(place.start as u32);
                a.set_end_index(place.end as u32);
                all.insert(a)
            }
            all
        });
        self.artist.set_attributes(attrs.as_ref());
        if let Some(w) = area.window() {
            let hand = new.is_some().then(|| gtk::gdk::Cursor::from_name(&w.display(), "pointer"));
            w.set_cursor(hand.flatten().as_ref())
        }
        old.replace(new);
    }
    /// Follow or unfollow this artist on Spotify.
    fn follow_button(self: &Rc<Self>, t: &Track) -> gtk::Button {
        let lang = self.language();
        let label = move |on: bool| popup::tr(lang, if on { "Unfollow" } else { "Follow" });
        let on = Rc::new(Cell::new(self.follows_artist(&t.id)));
        let me: Rc<RefCell<glib::WeakRef<gtk::Button>>> = Default::default();
        let (a, uri, this) = (self.clone(), spotify::address(t), me.clone());
        let b = plain_button(&label(on.get()), move || {
            let Some(b) = this.borrow().upgrade() else { return };
            b.set_sensitive(false);
            let (new, on, b) = (!on.get(), on.clone(), b.downgrade());
            let done = if new { "You follow them now" } else { "You don't follow them any more" };
            let what = spotify::Change::Library(vec![uri.clone()], new);
            a.spotify_change_then(what, done.into(), move |ok| {
                if ok {
                    on.set(new)
                }
                if let Some(b) = b.upgrade() {
                    b.set_label(&label(on.get()));
                    b.set_sensitive(true)
                }
            })
        });
        me.replace(b.downgrade());
        b
    }
    /// "About the artist": of a song, or an artist from the library.
    pub(super) fn about_artist(self: &Rc<Self>, t: &Track) {
        let artist = t.kind == "artist";
        let full = if artist { &t.title } else { &t.artist };
        let mut names = vec![full.trim().to_owned()];
        let first = similar::first_artist(full);
        if !artist && !first.is_empty() && first != names[0] {
            names.push(first.to_owned())
        }
        if names[0].is_empty() {
            return self.flash("NO ARTIST KNOWN FOR THIS SONG", 2000);
        }
        let shown = names.last().cloned().unwrap_or_default();
        let old = lists::shown(NAME);
        let new = old.is_none();
        let d = old.unwrap_or_else(|| lists::Rows::new(self, NAME, 460, 560).d);
        let area = d.content_area();
        for w in area.children() {
            if w.widget_name() != bars::ROOM {
                area.remove(&w)
            }
        }
        let all = gtk::Box::new(gtk::Orientation::Vertical, 4);
        all.set_margin(10);
        let pic = gtk::Image::new();
        pic.set_halign(gtk::Align::Start);
        all.pack_start(&pic, false, false, 0);
        let name = gtk::Label::new(None);
        name.set_markup(&format!(
            "<span size='x-large' weight='bold'>{}</span>",
            glib::markup_escape_text(&shown)
        ));
        name.set_xalign(0.);
        name.set_line_wrap(true);
        name.set_max_width_chars(30);
        all.pack_start(&name, false, false, 0);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let (a, song) = (self.clone(), t.clone());
        if artist || matches!(t.service, 0 | 1 | 2 | YT | SP | JF | YM) {
            let go = plain_button("Albums in library", move || match song.kind == "artist" {
                true => {
                    a.to_service(song.service);
                    a.open_item(&song)
                }
                false => a.go_to(&song, false),
            });
            row.pack_start(&go, false, false, 0);
            if artist && t.service == SP && self.spotify_connected() {
                row.pack_start(&self.follow_button(t), false, false, 0)
            }
            all.pack_start(&row, false, false, 4);
        }
        all.pack_start(&heading("About"), false, false, 0);
        let bio = gtk::Box::new(gtk::Orientation::Vertical, 4);
        bio.pack_start(&about::line("Looking up info...", false), false, false, 0);
        all.pack_start(&bio, false, false, 0);
        let more = gtk::Box::new(gtk::Orientation::Vertical, 3);
        all.pack_start(&more, false, false, 0);
        let from = about::line("Info: MusicBrainz, Wikipedia", false);
        from.set_margin_top(14);
        from.set_opacity(0.6);
        all.pack_start(&from, false, false, 0);
        let view = ui::scroller();
        view.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        view.add(&all);
        area.pack_start(&view, true, true, 0);
        d.set_title(&format!("{NAME}: {}", shown.to_uppercase()));
        area.show_all();
        if new {
            d.show_all()
        } else {
            d.present()
        }
        let spotify = (artist && t.service == SP).then(|| t.id.clone());
        let key = names.join("\n").to_lowercase();
        let (s, bio) = (self.services.clone(), bio.downgrade());
        let fill = move |found: About| {
            // (closed meanwhile, or another artist is shown)
            let Some(bio) = bio.upgrade().filter(|b| b.parent().is_some()) else {
                return;
            };
            clear(&bio);
            let none = "No bio found for this artist.";
            let text = if found.text.is_empty() {
                none
            } else {
                &found.text
            };
            let text = about::line(text, false);
            text.set_selectable(true);
            text.set_can_focus(false);
            bio.pack_start(&text, false, false, 0);
            let section = |name: &str| more.pack_start(&heading(name), false, false, 0);
            section("Artist details");
            for f in &found.facts {
                more.pack_start(&about::line(&format!("• {f}"), false), false, false, 0)
            }
            if found.facts.is_empty() {
                let none = match found.busy {
                    true => "MusicBrainz did not answer. Try again later.",
                    false => "No details found.",
                };
                more.pack_start(&about::line(none, false), false, false, 0)
            }
            if !found.links.is_empty() {
                section("Links");
                let row = gtk::FlowBox::new();
                row.set_selection_mode(gtk::SelectionMode::None);
                row.set_max_children_per_line(5);
                for (name, page) in found.links.clone() {
                    let b = plain_button(&name, {
                        let page = page.clone();
                        move || {
                            catalog::open(&page);
                        }
                    });
                    b.set_tooltip_text(Some(&page));
                    row.add(&b)
                }
                more.pack_start(&row, false, false, 0)
            }
            bio.show_all();
            more.show_all();
            if !found.picture.is_empty() {
                let pic = pic.downgrade();
                let read = picture(found.picture);
                s.task(read, move |rgb| {
                    if let (Some(pic), Some(rgb)) = (pic.upgrade(), rgb) {
                        pic.set_from_pixbuf(Some(&skin::small_pixbuf(&rgb, PICTURE)))
                    }
                })
            }
        };
        if let Some(found) = KNOWN.with(|k| k.borrow().get(&key).cloned()) {
            return fill(found);
        }
        let client = self.services.client.clone();
        self.services
            .task(look_up(client, names, spotify), move |found| {
                if !found.busy && found != About::default() {
                    KNOWN.with(|k| k.borrow_mut().insert(key, found.clone()));
                }
                fill(found)
            })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_artist_of_a_song_is_a_link() {
        let of = |text: &str, known: &[(&str, &str)]| -> Vec<String> {
            let known: Vec<_> = known.iter().map(|k| (k.0.to_owned(), k.1.to_owned())).collect();
            let all = names(text, &known);
            assert!(all.iter().all(|n| text[n.2.clone()] == n.1), "{all:?}");
            all.into_iter().map(|n| n.0 + &n.1).collect()
        };
        let four = "Raekwon, Ghostface Killah, Method Man, Cappadonna";
        assert_eq!(of(four, &[]), ["Raekwon", "Ghostface Killah", "Method Man", "Cappadonna"]);
        assert_eq!(of("Tyler, The Creator, Frank Ocean", &[("1", "Tyler, The Creator"), ("2", "Frank Ocean")]), ["1Tyler, The Creator", "2Frank Ocean"]);
        assert_eq!(of("Björk, 宇多田ヒカル & Sia", &[]), ["Björk", "宇多田ヒカル", "Sia"]);
        assert_eq!(of("Simon & Garfunkel", &[]), ["Simon & Garfunkel"]);
        assert_eq!(of("Earth, Wind & Fire", &[]), ["Earth, Wind & Fire"]);
        assert!(of("", &[]).is_empty());
    }
    #[test]
    fn what_musicbrainz_tells() {
        let v = json!({
            "type": "Group", "area": {"name": "Sweden"}, "disambiguation": "Swedish pop group",
            "life-span": {"begin": "1972-05", "end": "1982", "ended": true},
            "relations": [
                {"type": "official homepage", "url": {"resource": "https://abbasite.com/"}},
                {"type": "social network", "url": {"resource": "https://www.instagram.com/abba"}},
                {"type": "social network", "url": {"resource": "https://instagram.com/other"}},
                {"type": "lyrics", "url": {"resource": "https://notx.com/abba"}},
                {"type": "bad", "url": {"resource": "file:///C:/x.com"}},
            ]
        });
        assert_eq!(
            facts(&v),
            [
                "Group from Sweden.",
                "Active since 1972, until 1982.",
                "Swedish pop group."
            ]
        );
        let names: Vec<_> = links(&v).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["Website", "Instagram"]);
        assert!(facts(&Value::Null).is_empty() && links(&Value::Null).is_empty());
        let found = json!({"artists": [
            {"id": "1", "score": 100, "name": "ABBA Gold"}, {"id": "2", "score": 96, "name": "ABBA"}]});
        assert_eq!(same_name(&found, "Abba").as_deref(), Some("2"));
        assert_eq!(same_name(&found, "Queen"), None);
    }
    #[test]
    fn articles() {
        let page = wiki_page("https://en.wikipedia.org/wiki/Beyonc%C3%A9");
        assert_eq!(page, Some(("en".into(), "Beyoncé".into())));
        assert_eq!(wiki_page("https://example.com/wiki/X"), None);
        assert_eq!(wiki_page("https://.wikipedia.org/wiki/X"), None);
        assert_eq!(wiki_page("https://-en.wikipedia.org/wiki/X"), None);
        assert_eq!(wiki_page("file://en.wikipedia.org/wiki/X"), None);
        let sites = json!({"commonswiki": {"title": "C"}, "wiki": {"title": "Bad"}, "_enwiki": {"title": "Bad"}, "dewiki": {"title": "D"}});
        assert_eq!(site_of(&sites), Some(("de".into(), "D".into())));
        assert!(trusted_picture_url("https://upload.wikimedia.org/wikipedia/commons/a.jpg").is_some());
        for bad in [
            "http://upload.wikimedia.org/a.jpg",
            "https://upload.wikimedia.org:8443/a.jpg",
            "https://user@upload.wikimedia.org/a.jpg",
            "https://.wikimedia.org/a.jpg",
            "https://127.0.0.1/a.jpg",
        ] {
            assert!(trusted_picture_url(bad).is_none(), "{bad}");
        }
        let v = |text: &str| json!({"type": "standard", "extract": text});
        assert!(read_article(&v("Queen are a British rock band."), false).is_some());
        assert!(read_article(&v("A queen is a female monarch."), false).is_none());
        assert!(read_article(&v("A queen is a female monarch."), true).is_some());
        let bad_link = json!({"type": "standard", "extract": "Queen are a British rock band.", "content_urls": {"desktop": {"page": "file:///C:/Windows/win.ini"}}});
        assert_eq!(read_article(&bad_link, true).unwrap().1, "");
        assert!(
            read_article(&json!({"type": "disambiguation", "extract": "band"}), true).is_none()
        );
    }
}
