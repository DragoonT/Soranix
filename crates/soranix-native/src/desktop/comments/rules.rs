//! What the comments window says, and when: no windows in here.
use regex::Regex;
use serde_json::Value;
use std::{collections::HashSet, sync::LazyLock};

/// The nick colours on a dark ground, and on paper.
const DARK: [&str; 16] = [
    "#ff6b6b", "#ffa94d", "#ffd43b", "#69db7c", "#38d9a9", "#4dabf7", "#748ffc", "#da77f2",
    "#f783ac", "#a9e34b", "#66d9e8", "#ff8787", "#ffc078", "#b197fc", "#63e6be", "#74c0fc",
];
const LIGHT: [&str; 16] = [
    "#b82525", "#b55600", "#8f6b00", "#1f7a32", "#0b7285", "#1864ab", "#364fc7", "#862e9c",
    "#a61e4d", "#5c940d", "#0c8599", "#c92a2a", "#d9480f", "#5f3dc4", "#087f5b", "#1971c2",
];
/// Everybody keeps one colour, the same as in the original.
pub fn nick_color(name: &str, paper: bool) -> &'static str {
    let hash = name
        .to_lowercase()
        .encode_utf16()
        .fold(2166136261u32, |h, c| {
            (h ^ u32::from(c)).wrapping_mul(16777619)
        });
    (if paper { LIGHT } else { DARK })[hash as usize % 16]
}
/// 3:07 as an IRC program writes it.
pub fn stamp(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    match h {
        0 => format!("{m:02}:{s:02}"),
        _ => format!("{h}:{m:02}:{s:02}"),
    }
}
/// The channel a song is talked about in.
pub fn channel(artist: &str, title: &str) -> String {
    let all = format!("{artist}-{title}").to_lowercase();
    let words: Vec<_> = all
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let name: String = words.join("-").chars().take(48).collect();
    format!("#{}", if name.is_empty() { "music" } else { &name })
}
/// One line, and not a whole story.
pub fn cut(text: &str) -> String {
    const MOST: usize = 260;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MOST {
        return line;
    }
    let short: String = line.chars().take(MOST - 1).collect();
    format!("{}…", short.trim_end())
}

static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)https?://\S+|www\.\S+|\b[a-z0-9-]+\.(?:com|net|org|io|co|me|ly|be|gg|tv|xyz|ru|de|uk)/\S*").unwrap()
});
static ADS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(check out my (profile|page|track|music|beats?|channel|soundcloud|link)|follow\s*(for|4)\s*follow|f4f|sub\s*(for|4)\s*sub|sub4sub|repost\s*(for|4)\s*repost|buy\s+beats|free\s+beats|link\s+in\s+(my\s+)?bio)\b").unwrap()
});
fn letters(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}
/// Repeats, signs without a word, bare links and advertising. `seen`: what was said before.
pub fn is_spam(text: &str, seen: &mut HashSet<String>) -> bool {
    let words = letters(text);
    words.is_empty()
        || !seen.insert(words)
        || letters(&LINK.replace_all(text, "")).chars().count() < 2
        || ADS.is_match(text)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// When it is said, in milliseconds of the song.
    pub at: i64,
    pub user: String,
    pub text: String,
    pub mine: bool,
}
/// The comments that stay, as they came.
pub fn kept(items: &[Value], filter: bool) -> Vec<&Value> {
    let mut seen = HashSet::new();
    let stays = |v: &&Value| {
        let text = v["text"].as_str().unwrap_or("").trim();
        !text.is_empty() && (v["mine"] == true || !filter || !is_spam(text, &mut seen))
    };
    items.iter().filter(stays).collect()
}
/// SoundCloud's comments in the order they are said. Those without a time are spread over the song.
pub fn schedule(items: &[Value], filter: bool, dur: i64) -> Vec<Line> {
    let dur = dur.max(30_000);
    let kept = kept(items, filter);
    let without = kept.iter().filter(|v| v["ts"].as_i64().is_none()).count() as i64;
    let step = (dur * 88 / 100 / without.max(1)).clamp(5000, 15_000);
    let mut next = 2000;
    let mut lines: Vec<_> = kept
        .into_iter()
        .map(|v| Line {
            at: v["ts"]
                .as_i64()
                .map(|ts| ts.clamp(0, dur))
                .unwrap_or_else(|| {
                    let at = next;
                    next += step;
                    at.min(dur - 1000)
                }),
            user: v["user"].as_str().unwrap_or("listener").to_owned(),
            text: cut(v["text"].as_str().unwrap_or("")),
            mine: v["mine"] == true,
        })
        .collect();
    lines.sort_by_key(|l| l.at);
    lines
}

static TIME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(\d{1,2}):([0-5]\d)(?::([0-5]\d))?\b").unwrap());
/// The times of the song that a text names: where they are in it, and in milliseconds.
pub fn times(text: &str, dur: i64) -> Vec<(std::ops::Range<usize>, i64)> {
    let most = if dur > 1000 { dur } else { 7_200_000 } + 1000;
    TIME.captures_iter(text)
        .filter_map(|c| {
            let n = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<i64>().ok());
            let (a, b) = (n(1)?, n(2)?);
            let s = n(3).map_or(a * 60 + b, |s| a * 3600 + b * 60 + s);
            (s * 1000 <= most).then(|| (c.get(0).unwrap().range(), s * 1000))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nicks_have_the_originals_colours() {
        // (from the original's own function)
        for (name, color) in NICKS {
            assert_eq!(nick_color(name, false), color, "{name}")
        }
    }
    const NICKS: [(&str, &str); 8] = [
        ("vqua", "#ffd43b"),
        ("agentdd†", "#ffd43b"),
        ("daigozin", "#f783ac"),
        ("R", "#4dabf7"),
        ("Is that a JoJo refrence?", "#ff6b6b"),
        ("tubularthinker", "#4dabf7"),
        ("Egor", "#38d9a9"),
        ("Римфо🔥", "#ff8787"),
    ];
    #[test]
    fn channels_and_times() {
        assert_eq!(
            channel("Taku Iwasaki", "\"Libera Me\" From Hell"),
            "#taku-iwasaki-libera-me-from-hell"
        );
        assert_eq!(channel("", "♥"), "#music");
        assert_eq!(channel("Амр", "Дом 2"), "#амр-дом-2");
        assert_eq!(stamp(202_999), "03:22");
        assert_eq!(stamp(3_661_000), "1:01:01");
        assert_eq!(stamp(-5), "00:00");
    }
    #[test]
    fn long_texts_are_cut() {
        assert_eq!(cut(" a\r\n\n b  c "), "a b c");
        let long = cut(&"ä".repeat(400));
        assert_eq!(long.chars().count(), 260);
        assert!(long.ends_with('…'));
    }
    #[test]
    fn spam_is_found() {
        let mut seen = HashSet::new();
        assert!(!is_spam("Row row fight the power!", &mut seen));
        assert!(is_spam("ROW ROW, fight the POWER", &mut seen), "a repeat");
        for text in [
            "🔥🔥🔥",
            "!!!",
            "https://example.com/abc",
            "Check out my profile",
            "f4f anyone",
            "free beats here",
        ] {
            assert!(is_spam(text, &mut seen), "{text}")
        }
        for text in ["я плачу", "nice 🔥", "see https://a.com/x it is good", "كل"] {
            assert!(!is_spam(text, &mut seen), "{text}")
        }
    }
    #[test]
    fn comments_come_at_their_time() {
        let items = [
            json!({"ts": 9000, "user": "b", "text": "later"}),
            json!({"ts": null, "user": "c", "text": "no time"}),
            json!({"ts": 500, "user": "a", "text": "first"}),
            json!({"ts": 999_000, "user": "d", "text": "after the end"}),
            json!({"ts": 700, "user": "e", "text": "First!"}),
            json!({"ts": 800, "user": "f", "text": "first", "mine": true}),
        ];
        let said = |filter| -> Vec<(i64, String)> {
            let lines = schedule(&items, filter, 100_000);
            lines.into_iter().map(|l| (l.at, l.user)).collect()
        };
        let who = |v: Vec<(i64, String)>| v.into_iter().map(|l| l.1).collect::<String>();
        assert_eq!(said(true)[0], (500, "a".into()));
        assert_eq!(
            who(said(true)),
            "afcbd",
            "the repeat is gone, one's own stays"
        );
        assert_eq!(who(said(false)), "aefcbd");
        assert_eq!(said(true).last().unwrap().0, 100_000);
    }
    #[test]
    fn times_in_a_text_can_be_clicked() {
        let text = "best part 2:15 and 1:02:03, not 9:75";
        let found = times(text, 0);
        assert_eq!(found.len(), 2);
        assert_eq!((&text[found[0].0.clone()], found[0].1), ("2:15", 135_000));
        assert_eq!(found[1].1, 3_723_000);
        assert_eq!(times(text, 200_000).len(), 1, "not past the song's end");
    }
}
