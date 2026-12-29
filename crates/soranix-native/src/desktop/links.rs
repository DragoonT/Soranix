//! Links to songs, albums, playlists, artists and stations: pasted, dropped, copied in
//! another program, typed in the search box or given on the command line.
use super::{
    catalog::{Token, SP_WEB_UA},
    *,
};
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Song,
    Episode,
    Album,
    Playlist,
    Artist,
    Show,
    Station,
    /// An address that leads to another one of these.
    Short,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub svc: usize,
    pub what: What,
    /// The service's id, or the whole address for SoundCloud and short links.
    pub id: String,
}
impl Link {
    /// "Spotify album", "SoundCloud playlist"...
    pub fn label(&self) -> String {
        let word = match self.what {
            What::Song => "song",
            What::Episode => "episode",
            What::Album => "album",
            What::Playlist => "playlist",
            What::Artist => "artist",
            What::Show => "podcast",
            What::Station => "station",
            What::Short => "link",
        };
        format!("{} {word}", NAMES[self.svc])
    }
}
/// What a link opened.
struct Page {
    title: String,
    sub: String,
    rows: Vec<Track>,
    /// Where the rows came from, to load the rest of them.
    item: Option<Track>,
    next: Option<String>,
}

/// The first music link in a text.
pub fn parse(text: &str) -> Option<Link> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
        .find_map(one)
}

/// An explicitly pasted address can also be a station without a directory entry.
pub(super) fn pasted(text: &str) -> Option<Link> {
    parse(text).or_else(|| {
        let address = text.trim();
        if address.chars().any(char::is_whitespace) {
            return None;
        }
        soranix_core::radio::stream_address(address)?;
        Some(Link { svc: 3, what: What::Station, id: format!("url:{address}") })
    })
}
fn one(word: &str) -> Option<Link> {
    const STARTS: [&str; 12] = [
        "https://",
        "http://",
        "spotify:",
        "open.spotify.com/",
        "spotify.link/",
        "music.youtube.com/",
        "youtube.com/",
        "youtu.be/",
        "on.soundcloud.com/",
        "soundcloud.com/",
        "music.yandex.ru/",
        "music.yandex.com/",
    ];
    // (only ASCII letters change, so places in both texts are the same)
    let lower = word.to_ascii_lowercase();
    let at = STARTS.iter().filter_map(|s| lower.find(s)).min()?;
    let s = word[at..].trim_end_matches([')', '.', ',', '!']);
    if lower[at..].starts_with("spotify:") {
        let mut parts = s.rsplit(':');
        let (id, kind) = (parts.next()?, parts.next()?);
        return spotify(kind, id);
    }
    let u = if lower[at..].starts_with("http") {
        Url::parse(s)
    } else {
        Url::parse(&format!("https://{s}"))
    }
    .ok()?;
    if !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return None;
    }
    let host = u.host_str()?;
    let host = host
        .strip_prefix("www.")
        .or_else(|| host.strip_prefix("m."))
        .unwrap_or(host);
    let mut seg: Vec<&str> = u.path_segments()?.filter(|s| !s.is_empty()).collect();
    let first = |seg: &[&str]| seg.first().copied().unwrap_or("").to_owned();
    let https = || {
        let mut u = u.clone();
        let _ = u.set_scheme("https");
        String::from(u)
    };
    match host {
        "open.spotify.com" => {
            if first(&seg).starts_with("intl-") {
                seg.remove(0);
            }
            if first(&seg) == "embed" {
                seg.remove(0);
            }
            if first(&seg) == "user" && seg.get(2) == Some(&"playlist") {
                seg.drain(..2);
            }
            spotify(seg.first()?, seg.get(1)?)
        }
        "spotify.link" | "spotify.app.link" => Some(Link {
            svc: SP,
            what: What::Short,
            id: https(),
        }),
        "on.soundcloud.com" => Some(Link {
            svc: 5,
            what: What::Short,
            id: https(),
        }),
        "youtu.be" => youtube(What::Song, seg.first()?),
        "youtube.com" | "music.youtube.com" => {
            let ask = |name: &str| {
                u.query_pairs()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.into_owned())
            };
            let (v, list) = (ask("v"), ask("list"));
            // (a mix made for one listener, and "liked music", can't be opened by others)
            let list = list.filter(|l| !l.starts_with("RD") && l != "LM");
            match (v, list) {
                (None, Some(l)) => youtube(What::Playlist, &l),
                (_, Some(l)) if first(&seg) == "playlist" => youtube(What::Playlist, &l),
                (Some(v), _) => youtube(What::Song, &v),
                _ => match first(&seg).as_str() {
                    "shorts" | "live" => youtube(What::Song, seg.get(1)?),
                    "browse" | "channel" => {
                        let id = seg.get(1)?;
                        if id.starts_with("MPRE") {
                            youtube(What::Album, id)
                        } else if id.starts_with("UC") {
                            youtube(What::Artist, id)
                        } else {
                            youtube(What::Playlist, id.strip_prefix("VL")?)
                        }
                    }
                    _ => None,
                },
            }
        }
        "soundcloud.com" => {
            const PAGES: [&str; 26] = [
                "discover",
                "search",
                "you",
                "stream",
                "feed",
                "charts",
                "upload",
                "settings",
                "messages",
                "notifications",
                "signin",
                "pages",
                "jobs",
                "imprint",
                "terms-of-use",
                "mobile",
                "tags",
                "stations",
                "people",
                "popular",
                "logout",
                "connect",
                "creators",
                "artists",
                "pro",
                "go",
            ];
            const OF_USER: [&str; 9] = [
                "tracks",
                "likes",
                "reposts",
                "albums",
                "sets",
                "popular-tracks",
                "following",
                "followers",
                "spotlight",
            ];
            let user = seg.first()?.to_ascii_lowercase();
            if PAGES.contains(&user.as_str()) || user == "apps" {
                return None;
            }
            let what = if seg.get(1) == Some(&"sets") && seg.len() > 2 {
                What::Playlist
            } else if seg.get(1).is_none_or(|s| OF_USER.contains(s)) {
                What::Artist
            } else {
                What::Song
            };
            let keep = if what == What::Artist { 1 } else { 3 };
            seg.truncate(keep);
            Some(Link {
                svc: 5,
                what,
                id: format!("https://soundcloud.com/{}", seg.join("/")),
            })
        }
        "music.yandex.ru" | "music.yandex.com" => {
            let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
            match seg.as_slice() {
                ["album", _, "track", id] | ["track", id] if digits(id) => Some(Link {
                    svc: YM,
                    what: What::Song,
                    id: format!("track:{id}"),
                }),
                ["album", id] if digits(id) => Some(Link {
                    svc: YM,
                    what: What::Album,
                    id: format!("album:{id}"),
                }),
                ["artist", id, ..] if digits(id) => Some(Link {
                    svc: YM,
                    what: What::Artist,
                    id: format!("artist:{id}"),
                }),
                ["users", owner, "playlists", kind] if !owner.is_empty() && digits(kind) => {
                    Some(Link {
                        svc: YM,
                        what: What::Playlist,
                        id: format!("playlist:{owner}:{kind}"),
                    })
                }
                _ => None,
            }
        }
        "radio-browser.info" => {
            let id = seg.iter().find(|s| {
                let p: Vec<usize> = s.split('-').map(str::len).collect();
                p == [8, 4, 4, 4, 12] && s.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit())
            })?;
            Some(Link {
                svc: 3,
                what: What::Station,
                id: id.to_ascii_lowercase(),
            })
        }
        _ => None,
    }
}
fn spotify(kind: &str, id: &str) -> Option<Link> {
    let what = match kind {
        "track" => What::Song,
        "episode" => What::Episode,
        "album" => What::Album,
        "playlist" => What::Playlist,
        "artist" => What::Artist,
        "show" => What::Show,
        _ => return None,
    };
    catalog::valid_id(SP, id).then(|| Link {
        svc: SP,
        what,
        id: id.into(),
    })
}
fn youtube(what: What, id: &str) -> Option<Link> {
    let fits = if what == What::Song {
        catalog::valid_id(YT, id)
    } else {
        (6..=80).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    };
    fits.then(|| Link {
        svc: YT,
        what,
        id: id.into(),
    })
}
fn trusted_short_redirect(u: &Url) -> bool {
    if u.scheme() != "https" || u.port().is_some() || !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    let Some(h) = u.host_str() else {
        return false;
    };
    if h.starts_with('.') {
        return false;
    }
    h == "spotify-alternate.app.link"
        || ["spotify.link", "spotify.app.link", "spotify.com", "soundcloud.com"]
            .iter()
            .any(|d| h == *d || h.strip_suffix(d).is_some_and(|p| p.ends_with('.') && !p.starts_with('.')))
}
/// Where a short link leads. Only Spotify's and SoundCloud's own addresses are followed.
async fn resolve(short: &str) -> Result<Link, &'static str> {
    const FAILED: &str = "Could not open that link";
    if !Url::parse(short).is_ok_and(|u| trusted_short_redirect(&u)) {
        return Err(FAILED);
    }
    let c = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(move |a| {
            if a.previous().len() < 6 && trusted_short_redirect(a.url()) {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| FAILED)?;
    let resp = c
        .get(short)
        .header("User-Agent", SP_WEB_UA)
        .send()
        .await
        .map_err(|_| FAILED)?;
    let on = |s: &str| parse(s).filter(|l| l.what != What::Short);
    if let Some(l) = on(resp.url().as_str()) {
        return Ok(l);
    }
    let to = resp.headers().get("location").and_then(|v| v.to_str().ok());
    if let Some(l) = to.and_then(on) {
        return Ok(l);
    }
    let body = catalog::read_bounded(resp, 1024 * 1024)
        .await
        .unwrap_or_default();
    let body = String::from_utf8_lossy(&body);
    body.match_indices("https://open.spotify.com/")
        .find_map(|(i, _)| {
            let end = body[i..].find(['"', '\'', '<', '\\', '?', ' '])?;
            on(&body[i..i + end])
        })
        .ok_or(FAILED)
}
/// Get what a link stands for.
fn linked_video(id: &str) -> Option<Track> {
    let mut track = catalog::track(YT, id)?;
    track.exact_video = true;
    Some(track)
}

/// All songs behind a YouTube link; a playlist's or an album's with its name.
pub(super) async fn youtube_songs(link: Link) -> Result<(Option<String>, Vec<Track>), String> {
    if link.what == What::Song {
        let mut rows: Vec<Track> = linked_video(&link.id).into_iter().collect();
        let unnamed: Vec<String> = rows.iter().map(|t| t.title.clone()).collect();
        ytm::enrich(&mut rows).await;
        for (t, old) in rows.iter_mut().zip(unnamed) {
            if t.title == old && !ytm::name_video(t).await {
                return Err("YouTube doesn't have that video: it is private, removed or not \
                            available in your country."
                    .into());
            }
        }
        return Ok((None, rows));
    }
    let id = match link.what {
        What::Playlist => format!("VL{}", link.id),
        _ => link.id.clone(),
    };
    let page = ytm::open(&id, None).await?;
    let name = if page.title.is_empty() { link.label() } else { page.title.clone() };
    Ok((Some(name), ytm::songs_from(&id, page).await))
}
async fn open(s: Arc<Services>, tok: Option<Token>, link: &Link) -> Result<Page, String> {
    let page = |title: String, sub: String, rows: Vec<Track>| Page {
        title,
        sub,
        rows,
        item: None,
        next: None,
    };
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_owned();
    match (link.svc, link.what) {
        (SP, _) => {
            let kind = match link.what {
                What::Song => "track",
                What::Episode => "episode",
                What::Album => "album",
                What::Artist => "artist",
                What::Show => "show",
                _ => "playlist",
            };
            let (item, rows, next) = spotify::open(tok, kind, &link.id).await?;
            Ok(Page {
                title: item.title.clone(),
                sub: item.artist.clone(),
                rows,
                item: Some(item),
                next,
            })
        }
        (YT, What::Song) => {
            let mut rows: Vec<Track> = linked_video(&link.id).into_iter().collect();
            ytm::enrich(&mut rows).await;
            Ok(page(String::new(), String::new(), rows))
        }
        (YT, _) => {
            let id = if link.what == What::Playlist {
                format!("VL{}", link.id)
            } else {
                link.id.clone()
            };
            let p = ytm::open(&id, None).await?;
            let kind = match link.what {
                What::Album => "album",
                What::Artist => "artist",
                _ => "playlist",
            };
            let title = if p.title.is_empty() {
                link.label()
            } else {
                p.title
            };
            Ok(Page {
                sub: NAMES[YT].into(),
                rows: p.rows,
                item: Some(Track {
                    service: YT,
                    id,
                    kind: kind.into(),
                    title: title.clone(),
                    cover: p.cover,
                    ..Track::empty()
                }),
                title,
                next: p.next,
            })
        }
        (3, _) if link.id.starts_with("url:") => {
            let address = &link.id["url:".len()..];
            let v = s
                .dispatch(3, "stationByAddress", vec![json!(address)])
                .await
                .map_err(|e| services::explain(&e))?;
            Ok(page(String::new(), String::new(), services::items(3, &json!([v]))))
        }
        (3, _) => {
            let v = s
                .dispatch(3, "stream", vec![json!(link.id)])
                .await
                .map_err(|e| services::explain(&e))?;
            let rows = services::items(3, &json!([v["track"]]));
            Ok(page(String::new(), String::new(), rows))
        }
        (svc, _) => {
            let v = s
                .dispatch(svc, "link", vec![json!(link.id)])
                .await
                .map_err(|e| services::explain(&e))?;
            let rows = services::items(svc, &v["songs"]);
            Ok(page(text(&v, "title"), text(&v, "sub"), rows))
        }
    }
}
impl App {
    /// Play what a link stands for: a song at once, a list from its top.
    pub(super) fn play_link(self: &Rc<Self>, link: Link) {
        self.take_link(link, false)
    }
    /// Plays what a link leads to, or with `add` puts it at the end of the playlist.
    pub(super) fn take_link(self: &Rc<Self>, link: Link, add: bool) {
        thread_local! {
            static LAST: Cell<usize> = const { Cell::new(0) };
        }
        let turn = LAST.with(|l| {
            // (adding one doesn't stop another that is about to play)
            if !add {
                l.set(l.get() + 1)
            }
            l.get()
        });
        if link.what == What::Short || add {
            self.flash("OPENING LINK...", 1500)
        } else {
            self.flash(&format!("PLAYING {}", link.label().to_uppercase()), 2000)
        }
        let (a, s, tok) = (self.clone(), self.services.clone(), self.sp_creds());
        self.services.task(
            async move {
                let link = if link.what == What::Short {
                    resolve(&link.id).await?
                } else {
                    link
                };
                let page = open(s, tok, &link).await?;
                Ok::<_, String>((link, page))
            },
            move |res| {
                if !add && LAST.with(Cell::get) != turn {
                    return; // another link was opened since
                }
                let (link, page) = match res {
                    Ok(r) => r,
                    Err(e) => {
                        a.flash(&format!("LINK: {}", e.to_uppercase()), 4000);
                        a.status(&e);
                        return;
                    }
                };
                // (an item knows all its songs, the page only the first of them)
                if let Some(item) = page.item.as_ref().filter(|_| add) {
                    return a.with_songs(item, |a, songs| a.add_to_list(songs));
                }
                let songs: Vec<Track> = page
                    .rows
                    .iter()
                    .filter(|t| t.kind == "track")
                    .cloned()
                    .collect();
                if songs.is_empty() {
                    a.flash("NOTHING TO PLAY IN THIS LINK", 2500);
                    return;
                }
                if add {
                    return a.add_to_list(songs);
                }
                if matches!(link.what, What::Song | What::Episode | What::Station) {
                    a.play_apart(songs, Some(0));
                    return;
                }
                if a.svc() != link.svc {
                    a.service(link.svc);
                } else {
                    a.remember_view()
                }
                a.set_sp_login_visible(false);
                a.lib.request_id();
                a.lib.show(page.rows, &page.title);
                if !page.sub.is_empty() {
                    a.lib.count.set_text(&page.sub)
                }
                if let Some(item) = &page.item {
                    a.lib.came_from(item, page.next);
                }
                a.play_apart(songs, Some(0));
                a.play_rest()
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_paste_accepts_an_unlisted_radio_address() {
        for path in ["listen", "live.pls?quality=high", "live.m3u", "live.m3u8"] {
            let address = format!("http://radio.example:8000/{path}");
            assert!(parse(&address).is_none());
            let link = pasted(&format!("  {address}\n")).unwrap();
            assert_eq!((link.svc, link.what, link.id), (3, What::Station, format!("url:{address}")));
        }
        assert!(pasted("https://example.com/radio and words").is_none());
        assert!(pasted("file:///radio.m3u").is_none());
        assert_eq!(pasted("https://youtu.be/aqz-KE-bpKQ").unwrap().svc, YT);
    }
    #[test]
    fn single_video_intent_survives_the_queue_and_saved_rows() {
        let cover = "coverVID001";
        for text in [
            format!("https://music.youtube.com/watch?v={cover}&list=PLsomething"),
            format!("https://youtu.be/{cover}"),
            format!("https://m.youtube.com/watch?v={cover}"),
        ] {
            let link = parse(&text).unwrap();
            assert_eq!((link.what, link.id.as_str()), (What::Song, cover));
            let exact = linked_video(&link.id).unwrap();
            let ordinary = catalog::track(YT, &link.id).unwrap();
            let mut queue = Queue::default();
            queue.replace(vec![exact, ordinary]);
            assert!(queue.tracks[0].exact_video);
            assert!(!queue.tracks[1].exact_video);
            let kept = serde_json::to_value(SavedTrack::from_track(&queue.tracks[0])).unwrap();
            let track = serde_json::from_value::<SavedTrack>(kept).unwrap().to_track().unwrap();
            assert!(track.exact_video && track.id == cover);
            let older = serde_json::to_value(SavedTrack::from_track(&queue.tracks[1])).unwrap();
            assert!(older.get("exact_video").is_none());
            assert!(!serde_json::from_value::<SavedTrack>(older).unwrap().to_track().unwrap().exact_video);
        }
    }
    #[test]
    #[ignore = "asks YouTube Music"]
    fn a_link_gives_all_its_songs() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let get = |text: String| youtube_songs(parse(&text).unwrap());
            let (name, one) = get("https://youtu.be/aqz-KE-bpKQ?t=3".into()).await.unwrap();
            assert!(name.is_none() && one.len() == 1 && one[0].title.contains("Big Buck Bunny"));
            assert!(one[0].artist == "Blender" && one[0].dur > 600_000, "{:?}", one[0]);
            assert!(get("https://youtu.be/AAAAAAAAAAA".into()).await.is_err());
            let (found, _) = ytm::search("Kevin MacLeod".into(), 3, None).await.unwrap();
            let album = found.iter().find(|t| t.kind == "album").unwrap();
            let (name, all) = get(format!("https://music.youtube.com/browse/{}", album.id)).await.unwrap();
            println!("{name:?}: {} songs", all.len());
            assert!(name.is_some() && all.iter().all(|t| !t.title.is_empty()) && !all.is_empty())
        })
    }
    #[test]
    fn links_of_every_service() {
        let id = "4uLU6hMCjMI75M1A2tKUQC";
        let of = |s: &str| parse(s).map(|l| (l.svc, l.what, l.id));
        let sp = |what| Some((SP, what, id.to_string()));
        for (text, want) in [
            (format!("spotify:track:{id}"), sp(What::Song)),
            (format!("spotify:user:me:playlist:{id}"), sp(What::Playlist)),
            (
                format!("listen (https://open.spotify.com/intl-de/album/{id}?si=x)."),
                sp(What::Album),
            ),
            (
                format!("open.spotify.com/user/abc/playlist/{id}"),
                sp(What::Playlist),
            ),
            (
                format!("https://open.spotify.com/embed/show/{id}"),
                sp(What::Show),
            ),
            (format!("https://open.spotify.com/lyrics/{id}"), None),
            ("https://open.spotify.com/track/short".into(), None),
        ] {
            assert_eq!(of(&text), want, "{text}");
        }
        let yt = |what, id: &str| Some((YT, what, id.to_string()));
        let song = "dQw4w9WgXcQ";
        for (text, want) in [
            (format!("https://youtu.be/{song}?t=3"), yt(What::Song, song)),
            (
                format!("https://www.youtube.com/watch?v={song}&list=PLabcdef"),
                yt(What::Song, song),
            ),
            (format!("m.youtube.com/shorts/{song}"), yt(What::Song, song)),
            (format!("m.youtube.com/live/{song}"), yt(What::Song, song)),
            (
                "https://music.youtube.com/playlist?list=PLabcdef".into(),
                yt(What::Playlist, "PLabcdef"),
            ),
            (
                "https://music.youtube.com/playlist?list=RDmix123".into(),
                None,
            ),
            (
                "https://music.youtube.com/browse/MPREb_abc".into(),
                yt(What::Album, "MPREb_abc"),
            ),
            (
                "https://music.youtube.com/channel/UCabcdef".into(),
                yt(What::Artist, "UCabcdef"),
            ),
            (format!("https://example.com/watch?v={song}"), None),
            (format!("https://me@youtube.com/watch?v={song}"), None),
        ] {
            assert_eq!(of(&text), want, "{text}");
        }
        let sc = |what, p: &str| Some((5, what, format!("https://soundcloud.com/{p}")));
        for (text, want) in [
            (
                "https://soundcloud.com/ada/song?in=x",
                sc(What::Song, "ada/song"),
            ),
            (
                "m.soundcloud.com/ada/sets/mix",
                sc(What::Playlist, "ada/sets/mix"),
            ),
            ("https://soundcloud.com/ada/likes", sc(What::Artist, "ada")),
            ("https://soundcloud.com/discover", None),
        ] {
            assert_eq!(of(text), want, "{text}");
        }
        assert_eq!(of("https://on.soundcloud.com/AbC").unwrap().1, What::Short);
        assert_eq!(
            of("https://www.radio-browser.info/history/960E57C5-0601-11E8-AE97-52543BE04C81"),
            Some((
                3,
                What::Station,
                "960e57c5-0601-11e8-ae97-52543be04c81".into()
            ))
        );
        assert_eq!(
            of("https://music.yandex.ru/album/200/track/101"),
            Some((YM, What::Song, "track:101".into()))
        );
        assert_eq!(
            of("https://music.yandex.ru/album/200"),
            Some((YM, What::Album, "album:200".into()))
        );
        assert_eq!(
            of("https://music.yandex.com/artist/300/tracks"),
            Some((YM, What::Artist, "artist:300".into()))
        );
        assert_eq!(
            of("https://music.yandex.ru/users/tester/playlists/3"),
            Some((YM, What::Playlist, "playlist:tester:3".into()))
        );
        assert_eq!(of("no link here: spotify is nice"), None);
    }
    #[test]
    fn short_link_redirects_refuse_foreign_hosts_ports_and_credentials() {
        for ok in [
            "https://spotify.link/abc",
            "https://spotify.app.link/abc",
            "https://spotify-alternate.app.link/abc",
            "https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC",
            "https://on.soundcloud.com/AbC",
            "https://soundcloud.com/ada/song",
        ] {
            assert!(trusted_short_redirect(&Url::parse(ok).unwrap()), "{ok}");
        }
        for bad in [
            "https://evil.app.link/abc",
            "https://open.spotify.com:8443/track/4uLU6hMCjMI75M1A2tKUQC",
            "https://user@open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC",
            "http://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC",
            "https://127.0.0.1/track",
            "https://.spotify.com/track",
        ] {
            assert!(!trusted_short_redirect(&Url::parse(bad).unwrap()), "{bad}");
        }
    }
    /// Asks the real services; run it by hand with `--ignored`.
    #[test]
    #[ignore = "needs the internet"]
    fn links_open_without_an_account() {
        let dir = tempfile::tempdir().unwrap();
        let s = Services::new(dir.path().into(), dir.path().join("covers")).unwrap();
        let ask = |text: &'static str, least: usize| {
            let s = s.clone();
            s.clone().rt.spawn(async move {
                let link = parse(text).unwrap();
                let p = match open(s, None, &link).await {
                    Ok(p) => p,
                    Err(e) => return Err(format!("{text}: {e}")),
                };
                let songs = p.rows.iter().filter(|t| t.kind == "track").count();
                let first = p.rows.first().map(Track::label).unwrap_or_default();
                let more = p.next.is_some();
                let said = format!(
                    "{text}: \"{}\" {songs} songs, first {first}, more {more}",
                    p.title
                );
                if songs >= least && !first.contains(" · ") {
                    Ok(said)
                } else {
                    Err(said)
                }
            })
        };
        let all = [
            ask("https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC", 1),
            ask("https://open.spotify.com/album/4aawyAB9vmqN3uQ7FjRGTy", 18),
            ask(
                "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M",
                40,
            ),
            ask("https://open.spotify.com/artist/0gxyHStUsqpMadRV0Di1Qt", 5),
            ask("https://music.youtube.com/watch?v=dQw4w9WgXcQ", 1),
            ask(
                "https://music.youtube.com/channel/UCuAXFkgsw1L7xaCfnd5JJOw",
                3,
            ),
            ask(
                "https://www.youtube.com/playlist?list=PLMC9KNkIncKtPzgY-5rmhvj7fax8fdxoj",
                90,
            ),
            ask("https://soundcloud.com/forss/flickermood", 1),
            ask("https://soundcloud.com/forss", 3),
        ];
        let long =
            s.rt.spawn(ytm::songs("VLPLMC9KNkIncKtPzgY-5rmhvj7fax8fdxoj"));
        let mut bad = vec![];
        for one in all {
            match s.rt.block_on(one).unwrap() {
                Ok(said) => println!("{said}"),
                Err(said) => bad.push(said),
            }
        }
        let n = s.rt.block_on(long).unwrap().unwrap().len();
        println!("a long playlist, page by page: {n} songs");
        assert!(n > 100);
        assert!(bad.is_empty(), "{bad:?}");
    }
}
