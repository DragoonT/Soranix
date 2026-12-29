//! Reading a skin file. A .wsz is a ZIP, names in any case. Skins were made with 25 years of
//! different programs, so the reader is forgiving: a damaged or cut-off file loses only what is
//! damaged, a ZIP without its list at the end is read from the front, a skin may sit in a folder
//! (of several the most complete one is worn) and Mac's hidden doubles are left out.
use super::{
    colors, frame,
    picture::{contrast, lum, mix, Pic, Rgb},
    wal, wmz,
};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// The pictures a classic skin can have.
pub const PICTURES: [&str; 17] = [
    "main", "titlebar", "cbuttons", "shufrep", "posbar", "volume", "balance", "monoster",
    "playpaus", "numbers", "nums_ex", "text", "eqmain", "eq_ex", "pledit", "gen", "genex",
];
/// The most one file, and one whole skin, may unpack to.
const FILE: usize = 60_000_000;
const ALL: usize = 200_000_000;

struct Entry {
    name: String,
    at: usize,
    size: usize,
    method: u16,
    locked: bool,
}
fn n16(d: &[u8], at: usize) -> Option<usize> {
    let b = d.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]) as usize)
}
fn n32(d: &[u8], at: usize) -> Option<usize> {
    let b = d.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}
/// A part of `d`; what lies after its end is left out.
fn some(d: &[u8], from: usize, len: usize) -> &[u8] {
    let from = from.min(d.len());
    &d[from..from.saturating_add(len).min(d.len())]
}
fn name(d: &[u8]) -> String {
    String::from_utf8_lossy(d).replace('\\', "/")
}
const FILE_HERE: usize = 0x04034b50;
const IN_LIST: usize = 0x02014b50;
const LIST_END: usize = 0x06054b50;
const SIZES: usize = 0x08074b50;

/// What is in a ZIP.
fn list(d: &[u8]) -> Vec<Entry> {
    list_at(d, 0)
}
/// The same of a big one, of which only the end was read. `base`: how much is in front of that.
fn list_at(d: &[u8], base: i64) -> Vec<Entry> {
    let mut out = vec![];
    let from = d.len().saturating_sub(65557);
    let end = (from..(d.len() + 1).saturating_sub(22))
        .rev()
        .find(|p| n32(d, *p) == Some(LIST_END));
    if let Some(end) = end {
        let size = n32(d, end + 12).unwrap_or(0) as i64;
        let said = n32(d, end + 16).unwrap_or(0) as i64 - base;
        // Something in front of the ZIP moves everything.
        let real = end as i64 - size;
        let both = [said, real];
        for start in &both[..if said == real { 1 } else { 2 }] {
            if *start < 0 || *start >= d.len() as i64 {
                continue;
            }
            let shift = if *start == said { 0 } else { real - said };
            let d = &d[..end.max(*start as usize)];
            let mut p = *start as usize;
            while p + 46 <= d.len() && n32(d, p) == Some(IN_LIST) {
                let n = |at| n16(d, p + at).unwrap_or(0);
                let len = n(28);
                out.push(Entry {
                    name: name(some(d, p + 46, len)),
                    at: usize::try_from(n32(d, p + 42).unwrap_or(0) as i64 + shift)
                        .unwrap_or(usize::MAX / 2),
                    size: n32(d, p + 20).unwrap_or(0),
                    method: n(10) as u16,
                    locked: n(8) & 1 == 1,
                });
                p += 46 + len + n(30) + n(32);
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    if d.len() > 60_000_000 || base > 0 {
        return out;
    }
    // No list, or a broken one: file after file from the front.
    let mark = |p: usize| matches!(n32(d, p), Some(FILE_HERE | IN_LIST | SIZES | LIST_END));
    let mut p = 0;
    while p + 30 <= d.len() {
        if n32(d, p) != Some(FILE_HERE) {
            p += 1;
            continue;
        }
        let n = |at| n16(d, p + at).unwrap_or(0);
        let start = p + 30 + n(26) + n(28);
        let mut size = n32(d, p + 18).unwrap_or(0);
        if size == 0 || start + size > d.len() {
            let next = (start..d.len()).find(|q| mark(*q)).unwrap_or(d.len());
            size = next.saturating_sub(start)
        }
        out.push(Entry {
            name: name(some(d, p + 30, n(26))),
            at: p,
            size,
            method: n(8) as u16,
            locked: n(6) & 1 == 1,
        });
        p = (p + 1).max(start + size);
    }
    out
}
/// One file out of it. A damaged one gives what could be read.
fn unpack(d: &[u8], x: &Entry, most: usize) -> Option<Vec<u8>> {
    let d = some(d, x.at, usize::MAX);
    if d.len() < 30 {
        return None;
    }
    let len = n16(d, 26)?;
    if n32(d, 0) != Some(FILE_HERE) && !(x.at == 0 && name(some(d, 30, len)) == x.name) {
        return None;
    }
    let raw = some(d, 30 + len + n16(d, 28)?, x.size);
    match x.method {
        0 => Some(raw[..raw.len().min(most)].to_vec()),
        8 => {
            let mut from = flate2::read::DeflateDecoder::new(raw).take(most as u64);
            let (mut out, mut part, mut broken) = (vec![], [0; 4096], false);
            loop {
                match from.read(&mut part) {
                    Ok(0) => break,
                    Ok(n) => out.extend_from_slice(&part[..n]),
                    Err(_) => {
                        broken = true;
                        break;
                    }
                }
            }
            (!broken || !out.is_empty()).then_some(out)
        }
        _ => None,
    }
}
fn base(n: &str) -> String {
    n.rsplit('/').next().unwrap_or("").to_lowercase()
}
fn folder(n: &str) -> String {
    n[..n.rfind('/').map_or(0, |i| i + 1)].to_lowercase()
}
fn ends(n: &str, with: &[&str]) -> bool {
    let n = n.to_lowercase();
    with.iter().any(|e| n.ends_with(e))
}
fn real(x: &Entry) -> bool {
    let n = x.name.to_lowercase();
    !n.ends_with('/')
        && !n.starts_with("__macosx/")
        && !n.contains("/__macosx/")
        && !n.split('/').any(|part| part.starts_with("._"))
}
/// Which files are the skin: its name and its place in the list. The folder with the player's
/// picture and the most of the others; what it doesn't have may come from folders that aren't a
/// skin of their own (cursors/, readme/).
fn pick(names: &[&str]) -> Option<Vec<(String, usize)>> {
    type Folder = Vec<(String, usize)>;
    let mut dirs: Vec<(String, Folder)> = vec![];
    for (i, n) in names.iter().enumerate() {
        let dir = folder(n);
        let at = dirs.iter().position(|d| d.0 == dir).unwrap_or_else(|| {
            dirs.push((dir, vec![]));
            dirs.len() - 1
        });
        let (files, name) = (&mut dirs[at].1, base(n));
        match files.iter_mut().find(|f| f.0 == name) {
            Some(f) => f.1 = i,
            None => files.push((name, i)),
        }
    }
    let score = |d: &Folder| {
        let has = |k: &str| {
            d.iter()
                .any(|f| matches!(f.0.strip_prefix(k), Some(".bmp" | ".png")))
        };
        PICTURES.iter().filter(|k| has(k)).count() + if has("main") { 100 } else { 0 }
    };
    let mut all: Vec<(Folder, usize)> = dirs
        .into_iter()
        .map(|(_, d)| {
            let n = score(&d);
            (d, n)
        })
        .collect();
    all.sort_by_key(|d| std::cmp::Reverse(d.1));
    let mut all = all.into_iter();
    // Three pictures and no main.bmp: still a skin, the player is borrowed.
    let mut out = all.next().filter(|d| d.1 >= 3)?.0;
    for (d, _) in all.filter(|d| d.1 < 100) {
        for f in d {
            if !out.iter().any(|o| o.0 == f.0) {
                out.push(f)
            }
        }
    }
    Some(out)
}

pub type Files = Vec<(String, Vec<u8>)>;
/// What is in a skin file.
pub enum Kind {
    /// .wsz: Winamp 2.
    Classic(Files),
    /// .wal: Winamp 3 and 5, files with their folders.
    Wal(wal::model::Files),
    /// .wmz: Windows Media Player.
    Wmz(wal::model::Files),
}
/// The files of a classic skin. `want`: which ones are needed.
pub fn unzip(d: &[u8], want: &dyn Fn(&str) -> bool) -> Result<Files, String> {
    match open(d, want)? {
        Kind::Classic(f) => Ok(f),
        _ => Err("This is a modern skin".into()),
    }
}
/// The files of any skin. `want`: which ones are needed of a classic one.
pub fn open(d: &[u8], want: &dyn Fn(&str) -> bool) -> Result<Kind, String> {
    open_in(d, want, false)
}
const LOCKED: &str = "It is locked with a password";
fn open_in(d: &[u8], want: &dyn Fn(&str) -> bool, inner: bool) -> Result<Kind, String> {
    let mut list = list(d);
    list.retain(real);
    if list.is_empty() {
        return Err("Not a ZIP file, or a damaged one".into());
    }
    if let Some(top) = modern(&list) {
        if top.locked {
            return Err(LOCKED.into());
        }
        let dir = folder(&top.name);
        const ENDS: [&str; 9] = [".xml", ".png", ".bmp", ".jpg", ".jpeg", ".gif", ".maki", ".ttf", ".otf"];
        let mine = |x: &Entry| x.name.to_lowercase().starts_with(&dir) && ends(&x.name, &ENDS);
        let named = |x: &Entry| x.name.to_lowercase()[dir.len()..].to_owned();
        return Ok(Kind::Wal(many(d, &list, &mine, &named, 80_000_000)));
    }
    if let Some(x) = list.iter().find(|x| ends(&x.name, &[".wms"])) {
        if x.locked {
            return Err(LOCKED.into());
        }
        let mine = |x: &Entry| ends(&x.name, &[".wms", ".js", ".png", ".bmp", ".jpg", ".jpeg", ".gif"]);
        return Ok(Kind::Wmz(many(d, &list, &mine, &|x| wal::model::path(&x.name), 120_000_000)));
    }
    let names: Vec<&str> = list.iter().map(|x| x.name.as_str()).collect();
    let Some(pick) = pick(&names) else {
        let packed = |x: &&Entry| ends(&x.name, &PACKED) && !x.locked;
        return match list.iter().find(packed).filter(|_| !inner) {
            Some(z) => open_in(
                &unpack(d, z, FILE).ok_or("The skin in this ZIP is damaged")?,
                want,
                true,
            ),
            None => Ok(Kind::Classic(vec![])),
        };
    };
    if pick
        .iter()
        .all(|(_, i)| list[*i].locked || !ends(&list[*i].name, &[".bmp", ".png"]))
    {
        return Err(LOCKED.into());
    }
    let mut room = ALL;
    let files = pick
        .into_iter()
        .filter(|(name, i)| want(name) && !list[*i].locked)
        .filter_map(|(name, i)| {
            let b = unpack(d, &list[i], FILE)?;
            room = room.checked_sub(b.len())?;
            Some((name, b))
        })
        .collect();
    Ok(Kind::Classic(files))
}
const PACKED: [&str; 4] = [".wsz", ".wal", ".wmz", ".zip"];
/// The files of a modern skin: never more than 3000, and only so big.
fn many(d: &[u8], list: &[Entry], mine: &dyn Fn(&Entry) -> bool, named: &dyn Fn(&Entry) -> String, room: usize) -> wal::model::Files {
    let (mut room, mut out) = (room, wal::model::Files::new());
    for x in list.iter().filter(|x| !x.locked && mine(x)).take(3000) {
        let Some(b) = unpack(d, x, 30_000_000) else { continue };
        if b.len() >= room {
            break;
        }
        room -= b.len();
        out.insert(named(x), b);
    }
    out
}
/// A skin in a file somebody wants to add: the file itself, or one of those in a ZIP.
pub struct Found {
    pub name: String,
    part: Option<Entry>,
}
/// The skins in a file, also in a big collection: only the list of that is read here.
pub fn skins_in(path: &Path) -> Result<Vec<Found>, String> {
    const CANT: &str = "Cannot read this file";
    let mut f = std::fs::File::open(path).map_err(|_| CANT)?;
    let len = f.metadata().map_err(|_| CANT)?.len();
    let mut end = |n: u64| -> Result<Vec<u8>, String> {
        let n = n.min(len);
        f.seek(SeekFrom::Start(len - n)).map_err(|_| CANT)?;
        let mut out = vec![];
        (&mut f).take(n).read_to_end(&mut out).map_err(|_| CANT)?;
        Ok(out)
    };
    let mut all = if len <= super::LARGEST {
        list(&end(len)?)
    } else {
        let d = end(65557)?;
        let at = (0..d.len().saturating_sub(21)).rev().find(|p| n32(&d, *p) == Some(LIST_END));
        let size = at.map(|at| d.len() - at + n32(&d, at + 12).unwrap_or(0));
        let size = size.filter(|n| *n <= 100_000_000).ok_or("Not a ZIP file, or a damaged one")?;
        let d = end(size as u64)?;
        list_at(&d, len as i64 - d.len() as i64)
    };
    all.retain(real);
    let names: Vec<&str> = all.iter().map(|x| x.name.as_str()).collect();
    let one = modern(&all).is_some() || names.iter().any(|n| ends(n, &[".wms"])) || pick(&names).is_some();
    if !one {
        all.retain(|x| ends(&x.name, &PACKED) && !x.locked);
        if !all.is_empty() {
            let found = |x: Entry| Found { name: x.name.rsplit('/').next().unwrap_or("").to_owned(), part: Some(x) };
            return Ok(all.into_iter().map(found).collect());
        }
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Ok(vec![Found { name, part: None }])
}
impl Found {
    pub fn read(&self, path: &Path) -> Result<Vec<u8>, String> {
        const CANT: &str = "Cannot read skin";
        const BIG: &str = "Choose a skin up to 60 MB";
        let mut f = std::fs::File::open(path).map_err(|_| CANT)?;
        let Some(x) = &self.part else {
            if f.metadata().map_err(|_| CANT)?.len() > super::LARGEST {
                return Err(BIG.into());
            }
            let mut out = vec![];
            f.read_to_end(&mut out).map_err(|_| CANT)?;
            return Ok(out);
        };
        if x.size as u64 > super::LARGEST {
            return Err(BIG.into());
        }
        // (its name stands in front of it once more, with a few notes)
        let mut d = vec![];
        f.seek(SeekFrom::Start(x.at as u64)).map_err(|_| CANT)?;
        f.take(30 + 2 * 65535 + x.size as u64).read_to_end(&mut d).map_err(|_| CANT)?;
        let here = Entry { name: x.name.clone(), at: 0, ..*x };
        unpack(&d, &here, FILE).ok_or_else(|| CANT.into())
    }
}
/// A .wal has a skin.xml; of several the one nearest the top. (a classic skin with a stray one next
/// to its main.bmp stays a classic skin)
fn modern(list: &[Entry]) -> Option<&Entry> {
    let top = list
        .iter()
        .filter(|x| base(&x.name) == "skin.xml")
        .min_by_key(|x| x.name.split('/').count())?;
    let dir = folder(&top.name);
    let classic = |x: &Entry| folder(&x.name) == dir && base(&x.name) == "main.bmp";
    (!list.iter().any(classic)).then_some(top)
}

/// A skin, read: its files, and its pictures after what it lacks was borrowed.
pub struct Skin {
    pub files: Files,
    pub pics: HashMap<String, Pic>,
}
impl Skin {
    pub fn text(&self, name: &str) -> String {
        let file = self.files.iter().find(|f| f.0 == name);
        file.map(|f| colors::text(&f.1)).unwrap_or_default()
    }
    pub fn pic(&self, name: &str) -> Option<&Pic> {
        self.pics.get(name)
    }
}
/// The metal of a skin: the commonest colour round the player's buttons.
fn metal(main: &Pic) -> Option<Rgb> {
    main.colors(16, 74, 220, 30).first().map(|c| c.0)
}
/// A picture of one skin in another's metal: each grey goes to the shade of `to` that `from` has
/// there; lights and other strong colours stay. On dark metal what is written dark becomes light,
/// and light places only a little lighter than the metal.
/// `deep`: what black, the wells, becomes.
pub fn ramp(px: &mut [u8], from: Rgb, to: Rgb, deep: Option<Rgb>) {
    let mid = lum(from).max(1.);
    let (up, dark) = ((255. - mid).max(1.), lum(to) < 90.);
    for p in px.chunks_exact_mut(4) {
        let c = [p[0], p[1], p[2]];
        if c.iter().max().unwrap() - c.iter().min().unwrap() > 100 {
            continue;
        }
        let l = lum(c);
        if let Some(deep) = deep.filter(|_| l < 4.) {
            p[..3].copy_from_slice(&deep);
            continue;
        }
        let t = if l <= mid { l / mid } else { (l - mid) / up };
        for k in 0..3 {
            let to = to[k] as f64;
            let v = if l > mid {
                to + (255. - to) * t * if dark { 0.3 } else { 0.6 }
            } else if dark {
                to + (255. - to) * (1. - t) * 0.6
            } else {
                to * t
            };
            p[k] = v.clamp(0., 255.).round_ties_even() as u8;
        }
    }
}
/// Read a classic skin. `all`: also the pictures and files that Soranix doesn't use.
#[cfg(test)]
pub fn read(d: &[u8], classic: &[u8], all: bool) -> Result<Skin, String> {
    match read_any(d, classic, all)? {
        (skin, Modern::No) => Ok(skin),
        _ => Err("This is a modern skin".into()),
    }
}
fn cursor(n: &str) -> bool {
    n.strip_suffix(".cur").is_some_and(|k| super::cursor::NAMES.contains(&k))
}
/// What a skin has of its own beside the classic pictures.
pub enum Modern {
    No,
    Wal(Box<wal::Wal>, Worn),
    Wmz(Box<wmz::Wmz>, Worn),
}
/// How the classic pictures of a modern skin came out.
#[derive(Clone, Copy, Debug, Default)]
pub struct Worn {
    pub metal: Option<Rgb>,
    pub title: Option<Rgb>,
    pub bg: Rgb,
    pub generated_frame: bool,
}

fn sheet_label_ink(pic: &Pic, x: i32, width: i32, face_y: i32, ink: Rgb) -> Rgb {
    // Use one ink across the label so a gradient can't split a word into light and dark.
    let contrast_on_face = |color| {
        (x..x + width)
            .map(|x| contrast(color, pic.at(x, face_y)))
            .fold(f64::INFINITY, f64::min)
    };
    let (black, white) = (colors::BLACK, colors::WHITE);
    let strong = if contrast_on_face(black) >= contrast_on_face(white) { black } else { white };
    (0..10)
        .map(|step| mix(ink, strong, f64::from(step) / 10.))
        .find(|&ink| contrast_on_face(ink) >= 4.5)
        .unwrap_or(strong)
}

/// Restore the ink on the borrowed Classic sheet after its metal has been retinted.
fn equalizer_ink(was: &Pic, now: &mut Pic) {
    for (face_y, ink) in [(137, [249, 254, 255]), (152, [175, 175, 187])] {
        let color = sheet_label_ink(now, 94, 95, face_y, ink);
        for x in 94..189 {
            let old_face = lum(was.at(x, face_y));
            let face = now.at(x, face_y);
            let full = lum(ink) - old_face;
            for y in face_y + 2..face_y + 9 {
                let lift = lum(was.at(x, y)) - old_face;
                // Ignore the face's dither. Blend the glyph edges into the retinted face.
                if lift > 3. {
                    now.set(x, y, mix(face, color, (lift / full).min(1.)));
                }
            }
        }
    }
    let mut words = |[x, y, w, h]: [i32; 4], face_y, ink: &[Rgb]| {
        let color = sheet_label_ink(now, x, w, face_y, ink[0]);
        for x in x..x + w {
            for y in y..y + h {
                if ink.contains(&was.at(x, y)) {
                    now.set(x, y, color);
                }
            }
        }
    };
    // Each mask uses the original glyph colors. The face, bevel and lamps keep the tint.
    let band_ink = [[212, 212, 217], [215, 215, 221]];
    words([16, 101, 26, 8], 109, &band_ink);
    for x in (78..=240).step_by(18) {
        words([x, 101, 18, 8], 109, &band_ink);
    }
    for y in [36, 65, 95] {
        words([44, y, 22, 7], y + 7, &[[212, 168, 12]]);
    }
    for (x, width) in [(10, 26), (36, 32), (69, 26), (95, 32)] {
        words([x + 10, 122, width - 12, 5], 121, &[[47, 55, 77]]);
        words([x + 129, 124, width - 12, 5], 123, &[[8, 8, 16]]);
    }
    words([228, 167, 37, 5], 166, &[[47, 55, 77]]);
    words([229, 181, 37, 5], 180, &[[0, 0, 0]]);
    for (x, y, pressed) in [(264, 137, false), (264, 152, false), (0, 125, true)] {
        let face = now.at(x + 4, y + 2);
        now.put(&frame::close_button(face, pressed), 0, 0, 9, 9, x, y);
    }
}

/// The arrows on the borrowed Playlist sheet can fade into the retinted footer.
fn playlist_arrows(was: &Pic, now: &mut Pic) {
    for top in [74, 80] {
        let face = now.at(269, top + 1);
        let mark = was.at(265, top + 1);
        let ink = colors::toned(now.at(265, top + 1), face, 4.5);
        for y in top..top + 4 {
            for x in 261..269 {
                if was.at(x, y) == mark {
                    now.set(x, y, ink);
                }
            }
        }
    }
}

fn playlist_transport(was: &Pic, now: &mut Pic) {
    const GOLD: Rgb = [236, 206, 122];
    const SOFT: Rgb = [115, 108, 82];
    const FACE_Y: i32 = 94;
    for (left, right) in [(132, 138), (140, 148), (150, 158), (160, 167), (169, 175), (178, 185)] {
        let pixels = || (left..right).flat_map(|x| (95..102).map(move |y| (x, y)));
        let core = |x, y| matches!(was.at(x, y), GOLD | colors::WHITE);
        if pixels().filter(|&(x, y)| core(x, y)).all(|(x, y)| {
            contrast(now.at(x, y), now.at(x, FACE_Y)) >= 4.5
        }) {
            continue;
        }
        let ink = sheet_label_ink(now, left, right - left, FACE_Y, GOLD);
        // Keep the Classic glyph shapes, blending their softer edges into the new face.
        for (x, y) in pixels() {
            if core(x, y) {
                now.set(x, y, ink);
            } else if was.at(x, y) == SOFT {
                now.set(x, y, mix(now.at(x, FACE_Y), ink, 0.35));
            }
        }
    }
}

/// Read any skin: classic pictures for every window, and what a modern one has beside them.
pub fn read_any(d: &[u8], classic: &[u8], all: bool) -> Result<(Skin, Modern), String> {
    let known = |n: &str| {
        let pic = |e| n.strip_suffix(e).is_some_and(|k| PICTURES.contains(&k));
        pic(".bmp") || pic(".png") || ["pledit.txt", "viscolor.txt", "region.txt"].contains(&n) || cursor(n)
    };
    let mut pics = HashMap::new();
    let (files, modern, worn) = match open(d, &|n| all || known(n))? {
        Kind::Classic(files) => {
            for (n, b) in &files {
                if let Some(key) = n.strip_suffix(".bmp").or_else(|| n.strip_suffix(".png")) {
                    // (of two with one name Winamp's own kind)
                    if n.ends_with(".png") && pics.contains_key(key) {
                        continue;
                    }
                    if let Some(pic) = Pic::read(b) {
                        pics.insert(key.to_owned(), pic);
                    }
                }
            }
            if PICTURES.iter().filter(|k| pics.contains_key(**k)).count() < 3 {
                return Err("This isn't a Winamp skin: it has no main.bmp".into());
            }
            (files, Modern::No, None)
        }
        kind => {
            let (c, own) = match kind {
                Kind::Wmz(files) => {
                    let mut w = wmz::Wmz::open(files, "")?;
                    let v = w.still().ok_or("There is nothing to see in it")?;
                    let shot = w.picture(v, false);
                    (wal::Wal::parse(Default::default()).classic(Some(&shot)), Err(w))
                }
                Kind::Wal(files) => {
                    let mut w = wal::Wal::open(files, "")?;
                    if w.layout("main", None).is_none() {
                        return Err("There is no player in it".into());
                    }
                    (w.classic(None), Ok(w))
                }
                Kind::Classic(_) => unreachable!(),
            };
            let worn = Worn { metal: c.metal, title: c.title, bg: c.bg, generated_frame: c.generated_frame };
            pics.extend(c.pics.into_iter().map(|(k, p)| (k.to_owned(), p)));
            let mut files = vec![("pledit.txt".to_owned(), c.pledit.into_bytes())];
            if !c.viscolor.is_empty() {
                files.push(("viscolor.txt".into(), c.viscolor.into_bytes()))
            }
            let modern = match own {
                Ok(w) => Modern::Wal(Box::new(w), worn),
                Err(w) => Modern::Wmz(Box::new(w), worn),
            };
            (files, modern, Some(worn))
        }
    };
    // A picture the skin doesn't have (or only a dot in its place) comes from the Classic skin,
    // in this skin's colours; the balance looks like the volume, as in Winamp.
    let none: HashSet<String> = [
        ("main", 0, 0),
        ("titlebar", 0, 0),
        ("cbuttons", 0, 0),
        ("shufrep", 0, 0),
        ("posbar", 0, 0),
        ("volume", 0, 0),
        ("monoster", 0, 0),
        ("playpaus", 0, 0),
        ("eqmain", 275, 116),
        ("pledit", 276, 110),
    ]
    .into_iter()
    .filter(|(k, w, h)| !pics.get(*k).is_some_and(|p| p.reaches(*w, *h)))
    .map(|(k, ..)| format!("{k}.bmp"))
    .collect();
    if !none.is_empty() && d != classic {
        let own = match worn {
            Some(w) => w.metal,
            None => pics.get("main").and_then(metal),
        };
        let more = unzip(classic, &|n| n == "main.bmp" || none.contains(n))?;
        let main = more.iter().find(|f| f.0 == "main.bmp");
        let old = main.and_then(|f| metal(&Pic::read(&f.1)?));
        for (n, b) in more.iter().filter(|f| none.contains(&f.0)) {
            if let Some(mut pic) = Pic::read(b) {
                if let (Some(own), Some(old)) = (own, old) {
                    let list = worn.is_some() && n == "pledit.bmp";
                    let eq = matches!(&modern, Modern::Wmz(..)) && n == "eqmain.bmp";
                    let was = (list || eq).then(|| pic.clone());
                    ramp(&mut pic.px, old, own, worn.map(|w| w.bg));
                    if let Some(was) = &was {
                        if eq {
                            equalizer_ink(was, &mut pic);
                        } else {
                            wal::classic::words(was, &mut pic);
                            if matches!(&modern, Modern::Wmz(..)) {
                                playlist_arrows(was, &mut pic);
                                playlist_transport(was, &mut pic);
                            }
                        }
                    }
                }
                if n == "pledit.bmp" && matches!(&modern, Modern::Wmz(..)) {
                    // Retinting the compatibility sheet can flatten the original X into its bezel.
                    let active = pic.at(171, 5);
                    // Normal and shaded title corners, in both focus states.
                    for (x, y) in [(167, 3), (167, 24), (138, 45), (138, 60)] {
                        let face = pic.at(x + 4, y + 2);
                        pic.put(&frame::close_button(face, false), 0, 0, 9, 9, x, y);
                    }
                    pic.put(&frame::close_button(active, true), 0, 0, 9, 9, 52, 42);
                }
                pics.insert(n.trim_end_matches(".bmp").to_owned(), pic);
            }
        }
    }
    if !pics.contains_key("balance") {
        if let Some(volume) = pics.get("volume").cloned() {
            pics.insert("balance".into(), volume);
        }
    }
    Ok((Skin { files, pics }, modern))
}
