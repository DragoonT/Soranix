//! What you can type in the search box to be exact, in every service:
//! `artist:"Nas"  album:"Illmatic"  track:"One Love"` (or song: / title:) `year:1994  year:1990-1999`
//! and, only where Spotify itself is asked, genre: tag: isrc: upc:
//! Spotify knows them. Everywhere else their words are searched, and only the results that fit
//! are kept, with no extra requests.
use super::queue::Track;

const NAMES: [&str; 10] = [
    "artist", "album", "track", "song", "title", "year", "genre", "tag", "isrc", "upc",
];
pub const NOTE: &str = "Some of these commands don't work here, so only their words were searched.";

#[derive(Debug, PartialEq)]
struct Cmd {
    name: &'static str,
    value: String,
    exact: bool,
}
pub struct Search {
    cmds: Vec<Cmd>,
    rest: String,
}
fn quote(c: char) -> bool {
    matches!(c, '"' | '“' | '”')
}
fn plain(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let folded: String = s
        .nfd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn years(v: &str) -> Option<(u32, u32)> {
    let year = |s: &str| {
        let s = s.trim();
        (s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok())?
    };
    let (a, b) = v.split_once('-').unwrap_or((v, v));
    let (a, b): (u32, u32) = (year(a)?, year(b)?);
    Some((a.min(b), a.max(b)))
}
/// Album rows can already carry the release year in their subtitle.
pub(super) fn album_year(t: &Track) -> Option<u32> {
    if t.kind != "album" {
        return None;
    }
    t.artist.rsplit('•').find_map(|part| {
        let (a, b) = years(part.trim())?;
        (a == b && a > 0).then_some(a)
    })
}
/// `name:` at the start of `s`, and what follows the colon.
fn command(s: &str) -> Option<(&'static str, &str)> {
    NAMES.iter().find_map(|n| {
        let head = s.get(..n.len())?;
        let rest = s.get(n.len()..)?.strip_prefix(':')?;
        head.eq_ignore_ascii_case(n).then_some((*n, rest))
    })
}
impl Search {
    pub fn parse(q: &str) -> Self {
        let (mut cmds, mut rest) = (vec![], String::new());
        let mut s = q;
        let mut at_word = true;
        while let Some(c) = s.chars().next() {
            if at_word {
                if let Some((name, after)) = command(s) {
                    // A space after the colon only counts before a quote, so a song called
                    // "Love Song: Part 2" is still just words.
                    let inner = after.trim_start();
                    let (value, exact, next) = if inner.starts_with(quote) {
                        let body = &inner[inner.chars().next().unwrap().len_utf8()..];
                        let end = body.find(quote).unwrap_or(body.len());
                        let tail = &body[end..];
                        let skip = tail.chars().next().map_or(0, char::len_utf8);
                        (&body[..end], true, &tail[skip..])
                    } else {
                        let end = after
                            .find(|c: char| c.is_whitespace() || quote(c))
                            .unwrap_or(after.len());
                        (&after[..end], false, &after[end..])
                    };
                    let value = value.trim();
                    let name = if matches!(name, "song" | "title") {
                        "track"
                    } else {
                        name
                    };
                    if (exact || !value.is_empty()) && !(name == "year" && years(value).is_none()) {
                        if !value.is_empty() {
                            cmds.push(Cmd {
                                name,
                                value: value.into(),
                                exact,
                            });
                        }
                        s = next;
                        continue;
                    }
                }
            }
            rest.push(c);
            at_word = c.is_whitespace();
            s = &s[c.len_utf8()..];
        }
        Self {
            cmds,
            rest: rest.split_whitespace().collect::<Vec<_>>().join(" "),
        }
    }
    pub fn any(&self) -> bool {
        !self.cmds.is_empty()
    }
    /// Everything typed, as plain words for services without commands.
    pub fn words(&self) -> String {
        let list = |all: bool| {
            self.cmds
                .iter()
                .filter(|c| all || !matches!(c.name, "year" | "tag"))
                .map(|c| c.value.as_str())
                .collect::<Vec<_>>()
        };
        let mut words = list(false);
        words.insert(0, &self.rest);
        let words = words
            .into_iter()
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if words.is_empty() {
            list(true).join(" ")
        } else {
            words
        }
    }
    /// The way Spotify's own search wants it (song: and title: are track: there).
    pub fn for_spotify(&self) -> String {
        let mut out = vec![];
        if !self.rest.is_empty() {
            out.push(self.rest.clone())
        }
        for c in &self.cmds {
            out.push(if matches!(c.name, "year" | "tag" | "isrc" | "upc") {
                let v: String = c.value.split_whitespace().collect();
                format!("{}:{v}", c.name)
            } else {
                format!("{}:\"{}\"", c.name, c.value)
            })
        }
        out.join(" ")
    }
    /// The results that fit, and whether a command could not be checked (the year in a list
    /// of songs without years, for example): such a command is left out.
    pub fn keep(&self, rows: Vec<Track>) -> (Vec<Track>, bool) {
        if !self.any() || rows.is_empty() {
            return (rows, false);
        }
        let (usable, unused): (Vec<_>, Vec<_>) = self
            .cmds
            .iter()
            .partition(|c| rows.iter().any(|t| fits(t, c).is_some()));
        let rows = rows
            .into_iter()
            .filter(|t| usable.iter().all(|c| fits(t, c) == Some(true)))
            .collect();
        (rows, !unused.is_empty())
    }
}
fn has(text: &str, v: &str) -> bool {
    format!(" {} ", plain(text)).contains(&format!(" {} ", plain(v)))
}
/// Whether a result fits, or `None` when it says nothing about it.
fn fits(t: &Track, c: &Cmd) -> Option<bool> {
    let text = |s: &str| (!s.trim().is_empty()).then(|| has(s, &c.value));
    match c.name {
        "artist" => {
            // Album and playlist cards say "Album • Artist • 1999" there.
            let by = if t.kind == "artist" {
                &t.title
            } else {
                &t.artist
            };
            if by.trim().is_empty() {
                return None;
            }
            if !c.exact {
                return Some(has(by, &c.value));
            }
            let lower = by.replace("feat.", ",").replace("ft.", ",");
            let want = plain(&c.value);
            Some(plain(by) == want || lower.split([',', '&', '•', ';']).any(|a| plain(a) == want))
        }
        "album" => text(if t.kind == "album" {
            &t.title
        } else {
            &t.album
        }),
        "track" => (t.kind == "track").then(|| text(&t.title)).flatten(),
        "year" => {
            let (from, to) = years(&c.value)?;
            let year = t.artist.rsplit('•').find_map(|p| years(p.trim()))?.0;
            (t.kind != "track").then_some((from..=to).contains(&year))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(title: &str, artist: &str, album: &str) -> Track {
        Track {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            ..Track::empty()
        }
    }
    #[test]
    fn commands_are_told_from_words() {
        let s = Search::parse(r#"live artist:"Nas" song:One year:1990-1999"#);
        assert_eq!(s.rest, "live");
        assert_eq!(s.words(), "live Nas One");
        assert_eq!(
            s.for_spotify(),
            r#"live artist:"Nas" track:"One" year:1990-1999"#
        );
        for q in ["Love Song: Part 2", "year:soon", "re:member", "artist:"] {
            let s = Search::parse(q);
            assert!(!s.any(), "{q}");
            assert_eq!(s.words(), q);
        }
        assert_eq!(Search::parse("artist: “Sigur Rós”").words(), "Sigur Rós");
        assert_eq!(Search::parse("year:1994").words(), "1994");
        assert_eq!(Search::parse("naïve ☂ album:x").words(), "naïve ☂ x");
    }
    #[test]
    fn only_results_that_fit_are_kept() {
        let rows = || {
            vec![
                song("One Love", "Nas", "Illmatic"),
                song("One Love", "Nasty C", "Other"),
                song("Hoppípolla", "Sigur Rós, Amiina", "Takk"),
            ]
        };
        let titles = |q: &str| {
            let (r, note) = Search::parse(q).keep(rows());
            (r.iter().map(|t| t.artist.clone()).collect::<Vec<_>>(), note)
        };
        assert_eq!(titles(r#"artist:"nas""#), (vec!["Nas".into()], false));
        assert_eq!(titles(r#"artist:"sigur ros""#).0.len(), 1);
        assert_eq!(titles("album:illmatic").0, ["Nas"]);
        assert_eq!(titles("track:love").0.len(), 2);
        // Songs without years: the command cannot be checked, so nothing is hidden.
        assert_eq!(titles("year:1994").0.len(), 3);
        assert!(titles("year:1994").1);
        let mut album = song("Illmatic", "Album • Nas • 1994", "");
        album.kind = "album".into();
        assert_eq!(
            Search::parse("year:1990-1995")
                .keep(vec![album.clone()])
                .0
                .len(),
            1
        );
        assert_eq!(
            Search::parse("year:2001").keep(vec![album.clone()]).0.len(),
            0
        );
        assert_eq!(
            Search::parse(r#"artist:"nas""#).keep(vec![album]).0.len(),
            1
        );
    }
}
