//! Numbers and words the way JavaScript has them: the skins' scripts and files are read exactly as
//! Soranix on Electron reads them.

/// The number a text starts with, or NaN: `parseFloat`.
pub fn parse_float(s: &str) -> f64 {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut i = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    if s[i..].starts_with("Infinity") {
        return if b[0] == b'-' { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let digits = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1
        }
        i
    };
    let whole = digits(i);
    let mut any = whole > i;
    i = whole;
    if b.get(i) == Some(&b'.') {
        let part = digits(i + 1);
        if part > i + 1 || any {
            any |= part > i + 1;
            i = part
        }
    }
    if !any {
        return f64::NAN;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let from = i + 1 + usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
        let end = digits(from);
        if end > from {
            i = end
        }
    }
    s[..i].parse().unwrap_or(f64::NAN)
}
/// `parseInt(s, 10)`.
pub fn parse_int(s: &str) -> f64 {
    let s = s.trim_start();
    let sign = usize::from(s.starts_with(['+', '-']));
    let n = s[sign..].bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 {
        return f64::NAN;
    }
    s[..sign + n].parse().unwrap_or(f64::NAN)
}
/// A whole text as a number: `Number(s)`.
pub fn number(s: &str) -> f64 {
    let s = s.trim();
    if s.is_empty() {
        return 0.;
    }
    if let Some(hex) = s.strip_prefix("0x").or(s.strip_prefix("0X")) {
        return hex.chars().try_fold(0., |n, c| Some(n * 16. + c.to_digit(16)? as f64)).filter(|_| !hex.is_empty()).unwrap_or(f64::NAN);
    }
    let unsigned = s.strip_prefix(['+', '-']).unwrap_or(s);
    if unsigned == "Infinity" {
        return if s.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    if !unsigned.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-')) {
        return f64::NAN;
    }
    s.parse().unwrap_or(f64::NAN)
}
/// A number as a text: `String(n)`.
pub fn text(n: f64) -> String {
    if n == 0. {
        return "0".into();
    }
    if n.is_nan() {
        return "NaN".into();
    }
    if n.is_infinite() {
        return if n > 0. { "Infinity" } else { "-Infinity" }.into();
    }
    if n.abs() >= 1e21 || n.abs() < 1e-6 {
        let s = format!("{n:e}");
        return if s.contains("e-") { s } else { s.replace('e', "e+") };
    }
    format!("{n}")
}
/// `n.toFixed(digits)`: halves go up.
pub fn fixed(n: f64, digits: usize) -> String {
    let (a, by) = (n.abs(), 10f64.powi(digits as i32));
    let half = (a * 2f64.powi(digits as i32 + 1)).fract() == 0. && (a * by).fract() == 0.5;
    let s = if half { format!("{:.digits$}", ((a * by).floor() + 1.) / by) } else { format!("{a:.digits$}") };
    if n < 0. { format!("-{s}") } else { s }
}
/// A whole number of 32 bits, wrapping round: `n | 0`.
pub fn int(n: f64) -> i32 {
    if !n.is_finite() {
        return 0;
    }
    n.trunc().rem_euclid(4_294_967_296.) as u32 as i32
}
/// How long a text is for JavaScript, which counts in UTF-16.
pub fn len(s: &str) -> usize {
    if s.is_ascii() { s.len() } else { s.encode_utf16().count() }
}
/// `s.slice(from, to)` for places counted from the start.
pub fn slice(s: &str, from: usize, to: usize) -> String {
    if from >= to {
        return String::new();
    }
    if s.is_ascii() {
        return s[from.min(s.len())..to.min(s.len())].into();
    }
    let all: Vec<u16> = s.encode_utf16().skip(from).take(to - from).collect();
    String::from_utf16_lossy(&all)
}
/// `s.indexOf(what, from)`.
pub fn find(s: &str, what: &str, from: usize) -> i64 {
    let (s, what): (Vec<u16>, Vec<u16>) = (s.encode_utf16().collect(), what.encode_utf16().collect());
    let from = from.min(s.len());
    if what.is_empty() {
        return from as i64;
    }
    s[from..].windows(what.len()).position(|w| w == what).map_or(-1, |i| (i + from) as i64)
}
/// Bytes of a file older than UTF-8 (a browser's "latin1" is Windows-1252).
pub fn latin(b: &[u8]) -> String {
    const HIGH: [u16; 32] = [
        0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039, 0x152, 0x8d, 0x17d, 0x8f, 0x90, 0x2018, 0x2019,
        0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0x9d, 0x17e, 0x178,
    ];
    let one = |b: &u8| match b {
        0x80..=0x9f => char::from_u32(HIGH[*b as usize - 0x80] as u32).unwrap_or(' '),
        b => *b as char,
    };
    b.iter().map(one).collect()
}
/// A text file of a skin: UTF-16 with its mark, UTF-8, or else older.
pub fn file(b: &[u8]) -> String {
    if let Some(rest) = b.strip_prefix(&[0xff, 0xfe]) {
        let all: Vec<u16> = rest.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
        return String::from_utf16_lossy(&all);
    }
    let b = b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b);
    std::str::from_utf8(b).map_or_else(|_| latin(b), String::from)
}
#[test]
fn numbers_are_read_as_javascript_reads_them() {
    for (s, n) in [("12px", 12.), (".5x", 0.5), ("-3.25", -3.25), ("5.", 5.), ("1e3z", 1000.), (" 7", 7.), ("1e", 1.), ("+4", 4.)] {
        assert_eq!(parse_float(s), n, "{s}")
    }
    for s in ["", "x1", "-", ".", "e5"] {
        assert!(parse_float(s).is_nan(), "{s}")
    }
    assert_eq!((parse_int("42.9"), number(""), number(" 12 "), number("0x1F")), (42., 0., 12., 31.));
    assert!(number("12px").is_nan() && number("inf").is_nan() && number("nan").is_nan() && parse_int("a").is_nan());
    assert_eq!((int(-2.5), int(4294967295.), int(f64::NAN), int(2147483648.)), (-2, -1, 0, i32::MIN));
    assert_eq!([text(5.), text(-0.5), text(0.1 + 0.2), text(1e21), text(-0.)], ["5", "-0.5", "0.30000000000000004", "1e+21", "0"]);
    assert_eq!([fixed(2.5, 0), fixed(1.45, 1), fixed(-0.125, 2), fixed(3., 2)], ["3", "1.4", "-0.13", "3.00"]);
    assert_eq!((len("a😀"), slice("héllo", 1, 3), find("abcabc", "c", 3)), (3, "él".into(), 5));
}
