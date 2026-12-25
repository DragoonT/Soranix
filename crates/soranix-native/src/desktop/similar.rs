//! What happens around a song while it plays: similar music after a searched song, the song a
//! radio station has on air, and the play counts of the user's own servers.
use super::*;
use rand::seq::SliceRandom;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// Similar music that follows a song from the search results.
pub(super) struct Mix {
    seed: Track,
    seen: HashSet<String>,
    /// Artists whose songs were skipped early, and how often.
    down: HashMap<String, u8>,
    busy: bool,
}
/// The same song under any spelling.
fn song_key(t: &Track) -> String {
    let (title, artist) = (plain(&t.title), plain(first_artist(&t.artist)));
    format!("{artist}|{title}")
}
fn plain(s: &str) -> String {
    let letters = s.to_lowercase();
    letters.chars().filter(|c| c.is_alphanumeric()).collect()
}
pub(super) fn first_artist(names: &str) -> &str {
    names.split([',', '•', '&']).next().unwrap_or("").trim()
}
/// Versions that rarely belong in a mix, unless the song it started from is one.
fn fits(t: &Track, seed: &Track) -> bool {
    let has = |t: &Track, words: &[&str]| {
        let text = format!(" {} {} ", t.title, t.album).to_lowercase();
        words.iter().any(|w| text.contains(w))
    };
    const ODD: [&str; 9] = [
        "karaoke",
        "instrumental",
        "a cappella",
        "acapella",
        "originally performed",
        "in the style of",
        "tribute to",
        "backing track",
        "lullaby",
    ];
    const LIVE: [&str; 6] = [
        "(live",
        "[live",
        "- live",
        " live at ",
        " live in ",
        " live from ",
    ];
    [&ODD[..], &LIVE[..]]
        .iter()
        .all(|words| !has(t, words) || has(seed, words))
}
/// The last song of a list is one of YouTube Music, and nothing says what comes after it: then
/// YouTube Music goes on. All the songs that were there, so that none of them comes again.
fn last_of_all(q: &Queue) -> Option<Vec<String>> {
    let now = q.current()?;
    let music = now.service == YT && now.kind == "track" && !now.episode() && !now.live();
    let ends = q.upcoming().is_empty() && !q.repeat && !q.one && !q.shuffle;
    (music && ends).then(|| q.tracks.iter().map(song_key).collect())
}
/// No artist again within four songs, as far as the songs allow it.
fn spread(mut left: Vec<Track>, before: &[Track]) -> Vec<Track> {
    let artist = |t: &Track| plain(first_artist(&t.artist));
    let mut placed: Vec<String> = before.iter().map(artist).collect();
    let mut out = vec![];
    while !left.is_empty() {
        let recent = &placed[placed.len().saturating_sub(4)..];
        let waiting = |a: &String| left.iter().filter(|t| artist(t) == *a).count();
        let best = (0..left.len())
            .filter(|i| !recent.contains(&artist(&left[*i])))
            // The artist with the most songs left goes first, or they all end up at the end.
            .max_by_key(|i| (waiting(&artist(&left[*i])), left.len() - i));
        let at = best.unwrap_or_else(|| {
            let last = |i: &usize| placed.iter().rposition(|a| *a == artist(&left[*i]));
            (0..left.len()).min_by_key(last).unwrap_or(0)
        });
        let t = left.remove(at);
        placed.push(artist(&t));
        out.push(t)
    }
    out
}
/// Artists like this one, from Deezer's public list.
async fn like(client: &reqwest::Client, name: &str) -> Vec<String> {
    let ask = |url: url::Url| async move {
        let r = client.get(url).timeout(Duration::from_secs(8)).send().await;
        r.ok()?.json::<Value>().await.ok()
    };
    let found = async {
        let query = [("limit", "10"), ("q", name)];
        let url = url::Url::parse_with_params("https://api.deezer.com/search/artist", query);
        let v = ask(url.ok()?).await?;
        let id = v["data"]
            .as_array()?
            .iter()
            .filter(|a| a["name"].as_str().is_some_and(|n| plain(n) == plain(name)))
            // (the best-known one, when several share the name)
            .max_by_key(|a| a["nb_fan"].as_u64().unwrap_or(0))?["id"]
            .as_u64()?;
        let url = format!("https://api.deezer.com/artist/{id}/related?limit=20");
        let v = ask(url::Url::parse(&url).ok()?).await?;
        let names = v["data"].as_array()?.iter();
        Some(
            names
                .filter_map(|a| a["name"].as_str().map(String::from))
                .collect(),
        )
    };
    found.await.unwrap_or_default()
}
/// Spotify songs by artists like the ones of `seed` and `now`.
async fn spotify_mix(
    client: reqwest::Client,
    tok: catalog::Token,
    seed: String,
    now: String,
) -> Vec<Track> {
    let mut names = vec![];
    for (name, first, take) in [(&seed, 15, 5), (&now, 10, 2)] {
        if name.is_empty() || (*name == now && now == seed && take == 2) {
            continue;
        }
        let mut found = like(&client, name).await;
        found.truncate(first);
        found.shuffle(&mut rand::thread_rng());
        names.extend(found.into_iter().take(take));
    }
    let mut asked = HashSet::new();
    names.retain(|name| plain(name) != plain(&seed) && asked.insert(plain(name)));
    let more = if names.is_empty() { 10 } else { 2 };
    names.push(seed);
    let last = names.len() - 1;
    let mut out = vec![];
    for (i, name) in names.iter().enumerate() {
        let q = format!("artist:\"{}\"", name.replace('"', " "));
        // A mix uses at most ten candidates per artist. Start with one service page.
        let Ok((v, _)) = spotify::search_page(&tok, &q, "track", None).await else {
            break;
        };
        let mut rows: Vec<Track> = v["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| catalog::decode_sp_track(r, "", ""))
            .filter(|t| t.artist.split(',').any(|a| plain(a) == plain(name)))
            .take(10)
            .collect();
        rows.shuffle(&mut rand::thread_rng());
        out.extend(rows.into_iter().take(if i == last { more } else { 3 }));
    }
    out
}
impl Player {
    /// The song that plays, as it is shown: a radio station with what it has on air.
    pub fn shown(&self) -> Option<&Track> {
        let t = self.queue.current()?;
        let air = self.on_air.as_ref();
        air.filter(|a| a.id == t.id && a.service == t.service)
            .or(Some(t))
    }
}
impl App {
    /// The song that was just started came from a search: similar music follows it.
    pub(super) fn mix_start(self: &Rc<Self>) {
        let Some(seed) = self.p.borrow().queue.current().cloned() else {
            return;
        };
        self.mix.replace(Some(Mix {
            seen: HashSet::from([song_key(&seed)]),
            down: Default::default(),
            busy: false,
            seed,
        }));
        self.mix_more()
    }
    /// Another song started: more music when the mix runs out of it.
    pub(super) fn mix_step(self: &Rc<Self>) {
        if self.mix.borrow().is_none() && self.cfg.borrow().yt_goes_on {
            let last = last_of_all(&self.p.borrow().queue);
            if let Some(seen) = last {
                self.mix_start();
                if let Some(mix) = self.mix.borrow_mut().as_mut() {
                    mix.seen.extend(seen)
                }
                return;
            }
        }
        if self.mix.borrow().is_some() && self.p.borrow().queue.upcoming().len() < 3 {
            self.mix_more()
        }
    }
    /// "Next" in the first half minute: less of this artist, and none after the second time.
    pub(super) fn mix_skipped(&self) {
        let mut mix = self.mix.borrow_mut();
        let Some(mix) = mix.as_mut() else {
            return;
        };
        let mut p = self.p.borrow_mut();
        let (pos, len) = p.time();
        let Some(t) = p
            .queue
            .current()
            .filter(|t| song_key(t) != song_key(&mix.seed))
        else {
            return;
        };
        if pos > 30_000_000_000 || len < 45_000_000_000 {
            return;
        }
        let artist = plain(first_artist(&t.artist));
        let times = mix.down.entry(artist.clone()).or_default();
        *times = times.saturating_add(1);
        if *times < 2 {
            return;
        }
        let next = p.queue.upcoming().iter().copied();
        let gone: Vec<usize> = next
            .filter(|i| plain(first_artist(&p.queue.tracks[*i].artist)) == artist)
            .collect();
        if !gone.is_empty() {
            p.queue.remove(&gone)
        }
    }
    pub(super) fn mix_more(self: &Rc<Self>) {
        let seed = {
            let mut mix = self.mix.borrow_mut();
            let Some(mix) = mix.as_mut().filter(|m| !m.busy) else {
                return;
            };
            mix.busy = true;
            mix.seed.clone()
        };
        let (now, stamp) = {
            let p = self.p.borrow();
            let last = p.queue.tracks.last().cloned();
            (last.unwrap_or_else(|| seed.clone()), p.queue.stamp())
        };
        self.flash("MAKING A MIX OF SIMILAR MUSIC...", 2500);
        let token = self.catalog.spotify.borrow().clone();
        let client = self.services.client.clone();
        let (service, first) = (seed.service, first_artist(&seed.artist).to_owned());
        let ask = async move {
            match (service, token) {
                (YT, _) => ytm::related(&now).await.unwrap_or_default(),
                (SP, Some(tok)) => {
                    let now = first_artist(&now.artist).to_owned();
                    spotify_mix(client, tok, first, now).await
                }
                _ => vec![],
            }
        };
        let a = self.clone();
        self.services.task(ask, move |found| {
            let rows = {
                let mut mix = a.mix.borrow_mut();
                let (Some(mix), true) = (mix.as_mut(), a.p.borrow().queue.stamp() == stamp) else {
                    return;
                };
                mix.busy = false;
                let mut rows = found;
                rows.retain(|t| {
                    let off = mix.down.get(&plain(first_artist(&t.artist)));
                    off.is_none_or(|n| *n < 2) && fits(t, &mix.seed) && mix.seen.insert(song_key(t))
                });
                rows
            };
            let n = rows.len();
            if n == 0 {
                a.flash("NO SIMILAR MUSIC FOUND FOR THIS SONG", 2500);
                return;
            }
            let ended = {
                let mut p = a.p.borrow_mut();
                let had = p.queue.tracks.len();
                let ended = a.mix_waits.take();
                // YouTube Music's own order is a good one already.
                let rows = if service == SP {
                    spread(rows, &p.queue.tracks[had.saturating_sub(4)..])
                } else {
                    rows
                };
                p.queue.append(rows);
                if ended {
                    p.queue.jump(had)
                }
                ended
            };
            let like = first_artist(&seed.artist).to_uppercase();
            a.flash(&format!("UP NEXT: {n} SONGS LIKE {like}"), 3000);
            if ended {
                // The song was over before the answer came.
                a.play()
            } else {
                a.refresh_queue();
                a.prepare_next()
            }
        });
    }
    /// Four times a second while something plays: what the station has on air, and the play
    /// counts of a server of the user's.
    pub(super) fn listen(self: &Rc<Self>) {
        let (t, dur) = {
            let p = self.p.borrow();
            if p.state() != State::Playing {
                return;
            }
            let service = p.queue.current().map(|t| t.service);
            // (the song itself is only copied when there is something to do)
            let due = match service {
                Some(3 | 4) => self.air_at.get().is_none_or(|t| Instant::now() >= t),
                Some(1 | 2 | JF | YM) => self.counted.get() < 2,
                _ => false,
            };
            let Some(t) = p.queue.current().filter(|_| due) else {
                return;
            };
            (t.clone(), p.time().1 / 1_000_000)
        };
        if t.service == 3 || t.service == 4 {
            // Once it plays, then every 20 seconds.
            let first = self.air_at.get().is_none();
            let wait = Duration::from_secs(if first { 4 } else { 20 });
            self.air_at.set(Some(Instant::now() + wait));
            if !first {
                self.ask_on_air(t)
            }
            return;
        }
        // Half of it or four minutes, the way Last.fm counts.
        let step = self.counted.get();
        let enough = dur > 30_000 && self.fm_heard.get() >= (dur / 2).min(240_000);
        if t.id.is_empty() || (step == 1 && !enough) {
            return;
        }
        self.counted.set(step + 1);
        let s = self.services.clone();
        let args = vec![json!(t.id), json!(step == 1), json!(dur)];
        self.services.rt.spawn(async move {
            let _ = s.dispatch(t.service, "scrobble", args).await;
        });
    }
    fn ask_on_air(self: &Rc<Self>, station: Track) {
        let id = self.play_id.get();
        let (a, s) = (self.clone(), self.services.clone());
        let ask = json!(station.id);
        self.services.task(
            async move { s.dispatch(station.service, "nowPlaying", vec![ask]).await },
            move |answer| {
                if a.play_id.get() != id {
                    return;
                }
                let v = answer.unwrap_or_default();
                let now = on_air(&station, &v);
                let same = {
                    let name = |t: &Track| (t.title.clone(), t.artist.clone());
                    let old = &a.p.borrow().on_air;
                    old.as_ref().map(name) == now.as_ref().map(name)
                };
                if same {
                    return;
                }
                if let Some(t) = now.as_ref().filter(|_| v["kind"] != "show") {
                    a.flash(&format!("ON AIR: {}", t.label()), 3000)
                }
                let shown = now.as_ref().unwrap_or(&station);
                a.song.set_text(&shown.title);
                a.artist.set_text(&shown.artist);
                a.p.borrow_mut().on_air = now;
                a.update_title();
                a.redraw()
            },
        );
    }
}
/// The station's song in place of the station, which becomes its album.
fn on_air(station: &Track, v: &Value) -> Option<Track> {
    let title = v["title"]
        .as_str()
        .map(str::trim)
        .filter(|t| !t.is_empty())?;
    let artist = v["artist"]
        .as_str()
        .map(str::trim)
        .filter(|a| !a.is_empty());
    Some(Track {
        title: title.into(),
        artist: artist.unwrap_or(&station.title).into(),
        album: station.title.clone(),
        ..station.clone()
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn song(artist: &str, title: &str) -> Track {
        Track {
            title: title.into(),
            artist: artist.into(),
            ..Track::empty()
        }
    }
    #[test]
    fn what_belongs_in_a_mix() {
        let seed = song("Band", "Song");
        assert!(fits(&song("X", "Alive"), &seed));
        assert!(fits(&song("X", "Live Forever"), &seed));
        assert!(!fits(&song("X", "Song (Live)"), &seed));
        assert!(!fits(&song("X", "Song - Karaoke Version"), &seed));
        assert!(fits(
            &song("X", "Song (Live)"),
            &song("Band", "Song - Live at Home")
        ));
        let same = [
            song("Björk, Someone", "It's Oh So Quiet"),
            song("björk", "Its oh so quiet"),
        ];
        assert_eq!(song_key(&same[0]), song_key(&same[1]));
    }
    #[test]
    fn youtube_music_goes_on_after_the_last_song_only() {
        let on = |title: &str, service| Track { service, kind: "track".into(), ..song("A", title) };
        let mut q = Queue::default();
        q.replace(vec![on("one", YT), on("two", YT)]);
        q.select(0);
        assert!(last_of_all(&q).is_none(), "another song of the list follows");
        q.select(1);
        assert_eq!(last_of_all(&q).map(|s| s.len()), Some(2));
        q.repeat = true;
        assert!(last_of_all(&q).is_none(), "the list starts again");
        q.repeat = false;
        q.replace(vec![on("one", YT), on("two", SP)]);
        q.select(1);
        assert!(last_of_all(&q).is_none(), "a song of another service");
    }
    #[test]
    fn artists_are_spread() {
        let list = |s: &str| {
            s.chars()
                .map(|c| song(&c.to_string(), "x"))
                .collect::<Vec<_>>()
        };
        let out = spread(list("aaabbbcccdddeee"), &list("a"));
        let order: Vec<_> = out.iter().map(|t| t.artist.clone()).collect();
        assert_eq!(order.len(), 15);
        assert_ne!(order[0], "a");
        for w in order.windows(5) {
            assert_eq!(w.iter().collect::<HashSet<_>>().len(), 5, "{order:?}");
        }
        assert_eq!(spread(list("aaa"), &[]).len(), 3);
    }
    #[test]
    fn a_station_on_air() {
        let station = song("", "Radio One");
        let t = on_air(&station, &json!({"artist": "Band", "title": "Song"})).unwrap();
        assert_eq!(
            (t.label().as_str(), t.album.as_str()),
            (song("Band", "Song").label().as_str(), "Radio One")
        );
        let show = on_air(
            &station,
            &json!({"kind": "show", "artist": "", "title": "News"}),
        );
        assert_eq!(show.unwrap().artist, "Radio One");
        assert!(on_air(&station, &Value::Null).is_none());
    }
}
