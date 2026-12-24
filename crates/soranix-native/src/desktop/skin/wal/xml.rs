//! skin.xml. Written by hand, by many people: tags in any case, one not closed, a & that isn't
//! one... all read.
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub t: String,
    /// In the order they were written, names in small letters.
    pub a: Vec<(String, String)>,
    pub k: Vec<Rc<Node>>,
    /// The folder of the file it is from.
    pub dir: Rc<str>,
}
impl Node {
    pub fn new(t: &str, a: &[(&str, &str)], k: Vec<Node>) -> Self {
        let a = a.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Self { t: t.into(), a, k: k.into_iter().map(Rc::new).collect(), dir: "".into() }
    }
    pub fn get(&self, name: &str) -> Option<&str> {
        self.a.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
    }
    pub fn low(&self, name: &str) -> String {
        super::low(self.get(name).unwrap_or(""))
    }
}
/// `&amp;`, `&#65;`, `&#x41;`...
pub fn plain(s: &str) -> String {
    if !s.contains('&') {
        return s.into();
    }
    let (mut out, mut rest) = (String::with_capacity(s.len()), s);
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let known = rest.get(1..).and_then(|r| r.split_once(';')).and_then(|(name, _)| {
            let low = name.to_ascii_lowercase();
            let c = match low.as_str() {
                "amp" => '&'.to_string(),
                "lt" => '<'.to_string(),
                "gt" => '>'.to_string(),
                "quot" => '"'.to_string(),
                "apos" => '\''.to_string(),
                _ => {
                    let n = low.strip_prefix('#')?;
                    let code = match n.strip_prefix('x') {
                        Some(h) if (1..=6).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_hexdigit()) => u32::from_str_radix(h, 16).ok()?,
                        None if (1..=7).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()) => n.parse().ok()?,
                        _ => return None,
                    };
                    char::from_u32(code).filter(|c| *c != '\0').map(String::from).unwrap_or_default()
                }
            };
            Some((c, name.len() + 2))
        });
        match known {
            Some((c, len)) => {
                out.push_str(&c);
                rest = &rest[len..]
            }
            None => {
                out.push('&');
                rest = &rest[1..]
            }
        }
    }
    out + rest
}
fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'.' | b'-')
}
/// One tag: is it a closing one, its name, what is written in it, and where it ends.
type Tag<'a> = (bool, &'a str, &'a str, usize);
/// Finds the tags one after the other, and what is between them.
pub struct Tags<'a> {
    s: &'a str,
    at: usize,
    /// From here on there is no " (or ') any more.
    none: [usize; 2],
    /// Where the last > is.
    last: usize,
}
impl<'a> Tags<'a> {
    pub fn new(s: &'a str) -> Self {
        Self { s, at: 0, none: [usize::MAX; 2], last: s.rfind('>').unwrap_or(0) }
    }
    fn quoted(&mut self, from: usize, q: u8) -> Option<usize> {
        let k = usize::from(q == b'\'');
        if from >= self.none[k] {
            return None;
        }
        let end = self.s.as_bytes()[from..].iter().position(|b| *b == q);
        if end.is_none() {
            self.none[k] = from
        }
        Some(from + end? + 1)
    }
}
impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;
    fn next(&mut self) -> Option<Tag<'a>> {
        let (s, b) = (self.s, self.s.as_bytes());
        loop {
            let from = self.at + b.get(self.at..)?.iter().position(|b| *b == b'<')?;
            self.at = from + 1;
            if b[from..].starts_with(b"<!--") {
                self.at = s[from + 4..].find("-->").map_or(b.len(), |i| from + 4 + i + 3);
                continue;
            }
            if matches!(b.get(from + 1), Some(b'?' | b'!')) {
                if let Some(i) = s[from..].find('>') {
                    self.at = from + i + 1
                }
                continue;
            }
            let close = b.get(from + 1) == Some(&b'/');
            let name = from + 1 + usize::from(close);
            if !b.get(name).is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_') {
                continue;
            }
            let mut i = name + b[name..].iter().take_while(|b| word(**b)).count();
            let inside = i;
            let end = loop {
                match b.get(i).filter(|_| i <= self.last) {
                    None => break None,
                    Some(b'>') => break Some(i),
                    Some(q @ (b'"' | b'\'')) => match self.quoted(i + 1, *q) {
                        Some(next) => i = next,
                        None => break None,
                    },
                    Some(_) => i += 1,
                }
            };
            let Some(end) = end else { continue };
            self.at = end + 1;
            return Some((close, &s[name..inside], &s[inside..end], end + 1));
        }
    }
}
/// `name="value"`, one after the other; of two with the same name the first counts.
pub fn attributes(s: &str) -> Vec<(String, String)> {
    let b = s.as_bytes();
    let (mut out, mut i): (Vec<(String, String)>, _) = (vec![], 0);
    let space = |mut i: usize| {
        while let Some(c) = s[i..].chars().next().filter(|c| c.is_whitespace() || *c == '\u{feff}') {
            i += c.len_utf8()
        }
        i
    };
    while i < b.len() {
        if !word(b[i]) {
            i += 1;
            continue;
        }
        let end = i + b[i..].iter().take_while(|b| word(**b)).count();
        let name = &s[i..end];
        i = end;
        let is = space(end);
        if b.get(is) != Some(&b'=') {
            continue;
        }
        let q = space(is + 1);
        let Some(quote) = b.get(q).filter(|q| matches!(q, b'"' | b'\'')) else {
            continue;
        };
        let Some(len) = b[q + 1..].iter().position(|b| b == quote) else {
            continue;
        };
        let name = name.to_lowercase();
        if !out.iter().any(|a| a.0 == name) {
            out.push((name, plain(&s[q + 1..q + 1 + len])))
        }
        i = q + len + 2
    }
    out
}
pub fn read(text: &str) -> Node {
    let mut open = vec![Node::default()];
    let shut = |open: &mut Vec<Node>| {
        if let Some(n) = open.pop() {
            if let Some(up) = open.last_mut() {
                up.k.push(Rc::new(n))
            }
        }
    };
    for (close, name, inside, _) in Tags::new(text) {
        let t = name.to_lowercase();
        if close {
            if let Some(i) = open.iter().rposition(|n| n.t == t).filter(|i| *i > 0) {
                while open.len() > i {
                    shut(&mut open)
                }
            }
            continue;
        }
        open.push(Node { t, a: attributes(inside), ..Default::default() });
        // (never more than 60 inside each other)
        if inside.trim_end().ends_with('/') || open.len() > 60 {
            shut(&mut open)
        }
    }
    while open.len() > 1 {
        shut(&mut open)
    }
    open.pop().unwrap_or_default()
}
#[test]
fn any_case_things_not_closed_a_loose_and_comments() {
    let x = read(
        "<?xml version=\"1.0\"?><!-- <layer id=\"no\"/> --><Container ID=\"Main\" name=\"A & B &amp; C\"><layout id='normal'>\
         <Layer id=\"a\" x=\"1\"/><group id=\"g\"><text id=\"t\" default=\"x > y\"></layout></CONTAINER><color id=\"after\"/>",
    );
    let c = &x.k[0];
    assert_eq!((c.t.as_str(), c.get("id"), c.get("name")), ("container", Some("Main"), Some("A & B & C")));
    let layout = &c.k[0];
    assert_eq!(layout.k.iter().map(|n| n.t.as_str()).collect::<Vec<_>>(), ["layer", "group"]);
    assert_eq!(layout.k[1].k[0].get("default"), Some("x > y"));
    assert_eq!(x.k[1].get("id"), Some("after"));
    assert!(read("< <<>> \" <a").k.is_empty());
    assert_eq!(plain("&#65;&#x42;&nope;&&lt;&#0;"), "AB&nope;&<");
}
#[test]
fn many_open_tags_are_read_quickly() {
    let start = std::time::Instant::now();
    read(&"<a b=\"".repeat(100_000));
    read(&"<a ".repeat(100_000));
    read(&"<a>".repeat(100_000));
    assert!(start.elapsed().as_secs() < 5);
}
