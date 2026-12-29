// Soranix 5-row display glyphs from the classic player.
pub fn glyph(c: char) -> Option<&'static str> {
    Some(match c {
        '◀' => "....#|..###|#####|..###|....#",
        '▶' => "#....|###..|#####|###..|#....",
        '↕' => ".#.|###|.#.|###|.#.",
        '×' => "#...#|.#.#.|..#..|.#.#.|#...#",
        '⟳' => ".###.|#..##|#.###|#....|.###.",
        '0' => "###|#.#|#.#|#.#|###",
        '1' => ".#.|##.|.#.|.#.|###",
        '2' => "##.|..#|.#.|#..|###",
        '3' => "##.|..#|.#.|..#|##.",
        '4' => "#.#|#.#|###|..#|..#",
        '5' => "###|#..|##.|..#|##.",
        '6' => ".##|#..|###|#.#|###",
        '7' => "###|..#|.#.|.#.|.#.",
        '8' => "###|#.#|###|#.#|###",
        '9' => "###|#.#|###|..#|##.",
        'A' => ".#.|#.#|###|#.#|#.#",
        'B' => "##.|#.#|##.|#.#|##.",
        'C' => ".##|#..|#..|#..|.##",
        'D' => "##.|#.#|#.#|#.#|##.",
        'E' => "###|#..|##.|#..|###",
        'F' => "###|#..|##.|#..|#..",
        'G' => ".##|#..|#.#|#.#|.##",
        'H' => "#.#|#.#|###|#.#|#.#",
        'I' => "###|.#.|.#.|.#.|###",
        'J' => "..#|..#|..#|#.#|.#.",
        'K' => "#.#|#.#|##.|#.#|#.#",
        'L' => "#..|#..|#..|#..|###",
        'M' => "#...#|##.##|#.#.#|#...#|#...#",
        'N' => "#..#|##.#|#.##|#..#|#..#",
        'O' => ".#.|#.#|#.#|#.#|.#.",
        'P' => "##.|#.#|##.|#..|#..",
        'Q' => ".#.|#.#|#.#|#.#|.##",
        'R' => "##.|#.#|##.|#.#|#.#",
        'S' => ".##|#..|.#.|..#|##.",
        'T' => "###|.#.|.#.|.#.|.#.",
        'U' => "#.#|#.#|#.#|#.#|###",
        'V' => "#.#|#.#|#.#|#.#|.#.",
        'W' => "#...#|#...#|#.#.#|##.##|#...#",
        'X' => "#.#|#.#|.#.|#.#|#.#",
        'Y' => "#.#|#.#|.#.|.#.|.#.",
        'Z' => "###|..#|.#.|#..|###",
        ' ' => "..|..|..|..|..",
        '.' => ".|.|.|.|#",
        ',' => ".|.|.|#|#",
        ':' => ".|#|.|#|.",
        ';' => ".|#|.|#|#",
        '-' => "...|...|###|...|...",
        '+' => "...|.#.|###|.#.|...",
        '=' => "...|###|...|###|...",
        '_' => "...|...|...|...|###",
        '/' => "..#|..#|.#.|#..|#..",
        '\\' => "#..|#..|.#.|..#|..#",
        '(' => ".#|#.|#.|#.|.#",
        ')' => "#.|.#|.#|.#|#.",
        '[' => "##|#.|#.|#.|##",
        ']' => "##|.#|.#|.#|##",
        '*' => "...|#.#|.#.|#.#|...",
        '\'' => "#|#|.|.|.",
        '"' => "#.#|#.#|...|...|...",
        '–' => "...|...|###|...|...",
        '…' => ".....|.....|.....|.....|#.#.#",
        '!' => "#|#|#|.|#",
        '?' => "##.|..#|.#.|...|.#.",
        '&' => ".#.|#.#|.#.|#.#|.##",
        '%' => "#.#|..#|.#.|#..|#.#",
        '#' => "#.#|###|#.#|###|#.#",
        '<' => "..#|.#.|#..|.#.|..#",
        '>' => "#..|.#.|..#|.#.|#..",
        '@' => "###|#.#|#.#|#..|.##",
        'Å' => ".#.|...|###|#.#|###",
        'Ä' => "#.#|...|###|#.#|###",
        'Ö' => "#.#|...|###|#.#|###",
        'É' => "..#|##.|#..|##.|###",
        '~' => "....|.#.#|#.#.|....|....",
        '|' => "#|#|#|#|#",
        '$' => ".##|##.|.#.|.##|##.",
        _ => return None,
    })
}

/// The player's pixel letters as a font of its own, for boxes to write in and long texts; and
/// what stands in for a letter it doesn't have.
pub const PIXEL: &str = "Soranix Pixel, Arial";
/// Makes the font known to this program. Fontconfig only takes files, so it lies in `dir`.
pub fn install(dir: &std::path::Path) {
    let _ = FOLDER.set(dir.join("skins"));
    add(dir, "soranix-pixel.ttf", include_bytes!("../../assets/fonts/soranix-pixel.ttf"));
    // (all of them now: Pango looks for new ones only once, when the first text is drawn)
    for (name, bytes) in TEXT_FONTS.iter().filter_map(|f| f.file) {
        add(dir, name, bytes)
    }
}
static FOLDER: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
/// A font that came with a skin, under a name of its own, so that it can't take the place of
/// another one. Returns that name.
pub fn borrow(bytes: &[u8]) -> Option<String> {
    use sha2::Digest;
    use std::{cell::RefCell, collections::HashSet};
    thread_local!(static KNOWN: RefCell<HashSet<String>> = RefCell::default());
    let sum = sha2::Sha256::digest(bytes);
    let name = sum[..8].iter().fold("Skin ".to_owned(), |n, b| format!("{n}{b:02x}"));
    if KNOWN.with(|k| k.borrow().contains(&name)) {
        return Some(name);
    }
    let own = renamed(bytes, &name)?;
    let dir = FOLDER.get().cloned().unwrap_or_else(|| std::env::temp_dir().join("soranix-fonts"));
    add(&dir, &format!("{}.ttf", name.replace(' ', "-").to_lowercase()), &own);
    fonts_changed();
    KNOWN.with(|k| k.borrow_mut().insert(name.clone()));
    Some(name)
}
/// The same font with another name.
fn renamed(b: &[u8], name: &str) -> Option<Vec<u8>> {
    let n16 = |at: usize| Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?));
    if b.len() > 20_000_000 || ![&[0, 1, 0, 0], b"true", b"OTTO"].contains(&b.get(..4)?.try_into().ok()?) {
        return None;
    }
    let entry = (0..n16(4)? as usize).map(|i| 12 + i * 16).find(|at| b.get(*at..at + 4) == Some(b"name"))?;
    b.get(entry..entry + 16)?;
    let words: Vec<(u16, Vec<u8>)> = [(1, name), (2, "Regular"), (4, name), (6, &name.replace(' ', "-"))]
        .map(|(id, s)| (id, s.encode_utf16().flat_map(u16::to_be_bytes).collect()))
        .into();
    let mut table: Vec<u8> = [0, words.len() as u16, 6 + 12 * words.len() as u16].into_iter().flat_map(u16::to_be_bytes).collect();
    let mut at = 0;
    for (id, w) in &words {
        table.extend([3, 1, 0x409, *id, w.len() as u16, at].into_iter().flat_map(u16::to_be_bytes));
        at += w.len() as u16
    }
    table.extend(words.into_iter().flat_map(|w| w.1));
    let mut out = b.to_vec();
    out.resize(b.len().next_multiple_of(4), 0);
    let start = out.len() as u32;
    out[entry + 8..entry + 12].copy_from_slice(&start.to_be_bytes());
    out[entry + 12..entry + 16].copy_from_slice(&(table.len() as u32).to_be_bytes());
    out.extend(table);
    Some(out)
}
/// Pango looks for fonts once; this makes it look again.
#[cfg(windows)]
fn fonts_changed() {
    use gtk::glib::translate::ToGlibPtr;
    use windows::{core::{s, w}, Win32::System::LibraryLoader as lib};
    use gtk::prelude::*;
    let words = super::skin::wal::draw::scratch().map(|c| super::skin::Words::of(&c, "", &Default::default()));
    let Some(map) = words.and_then(|w| w.layout.context().font_map()) else { return };
    if !map.type_().name().contains("Fc") {
        return;
    }
    // SAFETY: the library is loaded already and stays; the function takes a font map of this kind,
    // which was just checked, and keeps nothing.
    unsafe {
        let Ok(library) = lib::GetModuleHandleW(w!("libpangoft2-1.0-0.dll")) else { return };
        if let Some(f) = lib::GetProcAddress(library, s!("pango_fc_font_map_config_changed")) {
            let f = std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(*mut std::ffi::c_void)>(f);
            let map: *mut gtk::pango::ffi::PangoFontMap = map.to_glib_none().0;
            f(map.cast())
        }
    }
}
#[cfg(not(windows))]
fn fonts_changed() {
    use gtk::glib::translate::ToGlibPtr;
    use gtk::prelude::*;
    extern "C" {
        fn dlsym(library: *mut std::ffi::c_void, name: *const std::ffi::c_char) -> *mut std::ffi::c_void;
    }
    let words = super::skin::wal::draw::scratch()
        .map(|c| super::skin::Words::of(&c, "", &Default::default()));
    let Some(map) = words.and_then(|w| w.layout.context().font_map()) else {
        return;
    };
    if !map.type_().name().contains("Fc") {
        return;
    }
    let all = if cfg!(target_os = "macos") { -2isize } else { 0 } as *mut std::ffi::c_void;
    // SAFETY: `pango_fc_font_map_config_changed` is in libpangoft2 (already loaded by GTK)
    // and takes a `PangoFcFontMap*`, verified above via type name check.
    unsafe {
        let f = dlsym(all, c"pango_fc_font_map_config_changed".as_ptr());
        if !f.is_null() {
            let f = std::mem::transmute::<*mut std::ffi::c_void, unsafe extern "C" fn(*mut std::ffi::c_void)>(f);
            let map: *mut gtk::pango::ffi::PangoFontMap = map.to_glib_none().0;
            f(map.cast());
        }
    }
}
fn add(dir: &std::path::Path, name: &str, bytes: &[u8]) {
    let file = dir.join(name);
    if std::fs::read(&file).ok().as_deref() != Some(bytes) {
        let _ = std::fs::create_dir_all(dir);
        if std::fs::write(&file, bytes).is_err() {
            return;
        }
    }
    let name = file.to_str().and_then(|f| std::ffi::CString::new(f).ok());
    if let (Some(add), Some(name)) = (adder(), name) {
        // SAFETY: the function of this name takes a configuration (none: the one in use) and a
        // file name that ends with a zero, which it copies.
        unsafe { add(std::ptr::null_mut(), name.as_ptr()) };
    }
}
type Add = unsafe extern "C" fn(*mut std::ffi::c_void, *const std::ffi::c_char) -> i32;
#[cfg(windows)]
fn adder() -> Option<Add> {
    use windows::{core::{s, w}, Win32::System::LibraryLoader as lib};
    // SAFETY: the library is loaded already (Pango needs it) and stays; the type is its own.
    unsafe {
        let library = lib::GetModuleHandleW(w!("libfontconfig-1.dll")).ok()?;
        let f = lib::GetProcAddress(library, s!("FcConfigAppFontAddFile"))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Add>(f))
    }
}
#[cfg(not(windows))]
fn adder() -> Option<Add> {
    extern "C" {
        fn dlsym(library: *mut std::ffi::c_void, name: *const std::ffi::c_char) -> *mut std::ffi::c_void;
    }
    // (macOS calls "every library of this program" -2, Linux 0)
    let all = if cfg!(target_os = "macos") { -2isize } else { 0 } as *mut std::ffi::c_void;
    // SAFETY: only looks up a name; where it is found it has this type.
    unsafe {
        let f = dlsym(all, c"FcConfigAppFontAddFile".as_ptr());
        (!f.is_null()).then(|| std::mem::transmute::<*mut std::ffi::c_void, Add>(f))
    }
}

// ---- the text font ------------------------------------------------------------------------

/// The font of the lists, menus, lyrics, dialogs and of the title that scrolls. Buttons, window
/// titles and the display's labels keep their own.
pub struct TextFont {
    pub name: &'static str,
    family: &'static str,
    /// How big it is drawn, so that it looks as big as the others.
    size: f64,
    file: Option<(&'static str, &'static [u8])>,
}
macro_rules! text_font {
    ($name:literal, $family:literal, $size:literal) => {
        TextFont { name: $name, family: $family, size: $size, file: None }
    };
    ($name:literal, $family:literal, $size:literal, $file:literal) => {
        TextFont {
            name: $name,
            family: $family,
            size: $size,
            file: Some(($file, include_bytes!(concat!("../../assets/fonts/", $file)))),
        }
    };
}
pub static TEXT_FONTS: [TextFont; 11] = [
    text_font!("Classic", "", 1.0),
    text_font!("Normal", "\"Segoe UI\",Arial,Tahoma,sans-serif", 1.0),
    text_font!("8-bit", "\"Soranix Pixel\",Arial,Tahoma,sans-serif", 1.3333),
    text_font!("Audiowide", "Audiowide,Arial,Tahoma,sans-serif", 0.88, "audiowide.ttf"),
    text_font!("Orbitron", "Orbitron,Arial,Tahoma,sans-serif", 0.88, "orbitron.ttf"),
    text_font!("Fredoka", "Fredoka,Arial,Tahoma,sans-serif", 0.98, "fredoka.ttf"),
    text_font!("Comic Neue", "\"Comic Neue\",Arial,Tahoma,sans-serif", 1.02, "comicneue.ttf"),
    text_font!("VT323", "VT323,Arial,Tahoma,sans-serif", 1.25, "vt323.ttf"),
    text_font!("Exo 2", "\"Exo 2\",Arial,Tahoma,sans-serif", 1.0, "exo2.ttf"),
    text_font!("Righteous", "Righteous,Arial,Tahoma,sans-serif", 0.96, "righteous.ttf"),
    text_font!("Varela Round", "\"Varela Round\",Arial,Tahoma,sans-serif", 0.96, "varelaround.ttf"),
];
static CHOSEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// None: the classic fonts.
pub fn text_font() -> Option<&'static TextFont> {
    let i = CHOSEN.load(std::sync::atomic::Ordering::Relaxed);
    TEXT_FONTS.get(i).filter(|_| i > 0)
}
pub fn choose_text_font(name: &str) -> &'static TextFont {
    let i = TEXT_FONTS.iter().position(|f| f.name == name).unwrap_or(0);
    CHOSEN.store(i, std::sync::atomic::Ordering::Relaxed);
    &TEXT_FONTS[i]
}
impl TextFont {
    /// The player's own pixel letters. They have no small letters and few signs.
    pub fn pixel(&self) -> bool {
        self.family.starts_with("\"Soranix Pixel")
    }
    /// For text that is this big in the classic font.
    pub fn at(&self, size: f64) -> gtk::pango::FontDescription {
        let mut f = gtk::pango::FontDescription::new();
        f.set_family(&self.family.replace('"', ""));
        f.set_absolute_size(size * self.size * f64::from(gtk::pango::SCALE));
        f
    }
    /// A style sheet with this font wherever text is written.
    pub fn wear(&self, css: &str) -> String {
        let mut out = String::with_capacity(css.len() + 4096);
        for rule in css.split_inclusive('}') {
            let Some((of, body)) = rule.split_once('{') else {
                out.push_str(rule);
                continue;
            };
            let own = ["button", "#timer", "#Player", "silver"];
            let kept = own.iter().any(|k| of.contains(k)) && !of.contains("#sidebar button");
            out.push_str(of);
            out.push('{');
            if kept {
                out.push_str(body);
                continue;
            }
            for part in body.split_inclusive([';', '}']) {
                out.push_str(&self.declared(part))
            }
            if of.trim_end().ends_with("#native ") || of.trim() == "#native" {
                // (what isn't text goes on without it)
                out.push_str(
                    "\n#native button, #native treeview header button, #native checkbutton \
                     {font-family:Arial,sans-serif; font-size:14px;}",
                )
            }
        }
        out.push_str(&format!(
            "\n#native #sidebar button, #native #sidebar button label {{font-family:{}; font-size:{:.2}px;}}\n#native #service {{font-size:15px;}}\n",
            self.family,
            15. * self.size
        ));
        out
    }
    /// One line of a rule: `font`, `font-size` and `font-family` change.
    fn declared(&self, part: &str) -> String {
        let end = part.len() - part.chars().last().filter(|c| ";}".contains(*c)).map_or(0, |_| 1);
        let (line, end) = part.split_at(end);
        let Some((key, value)) = line.split_once(':') else {
            return part.into();
        };
        let bigger = |px: &str, by: f64| -> Option<String> {
            let n: f64 = px.strip_suffix("px")?.parse().ok()?;
            Some(format!("{:.2}px", n * by * self.size))
        };
        match key.trim() {
            "font-family" => format!("{key}:{}{end}", self.family),
            "font-size" => match bigger(value.trim(), 1.) {
                Some(px) => format!("{key}:{px}{end}"),
                None => part.into(),
            },
            "font" => {
                let words: Vec<&str> = value.split_whitespace().collect();
                let Some(at) = words.iter().position(|w| w.ends_with("px")) else {
                    return part.into();
                };
                // (the pixel font is written a third bigger than others)
                let by = if words[at + 1..].join(" ").starts_with("\"Soranix") { 0.75 } else { 1. };
                let Some(px) = bigger(words[at], by) else {
                    return part.into();
                };
                let before = words[..at].join(" ");
                format!("{key}:{before} {px} {}{end}", self.family)
            }
            _ => part.into(),
        }
    }
}
#[test]
fn the_text_font_leaves_the_buttons_alone() {
    let f = TEXT_FONTS.iter().find(|f| f.name == "VT323").unwrap();
    let css = f.wear(
        "/* a: b; */ #native {font:14px Arial,sans-serif;color:red;}\n#x button {font:bold 10px Arial;}\n\
         #lyr {color:#fff; font:bold 16px \"Soranix Pixel\",Arial}\n#s {font-size:20px;}\n#Player {font:16px \"Soranix Pixel\";}",
    );
    assert!(css.contains("{font: 17.50px VT323,Arial,Tahoma,sans-serif;color:red;}"), "{css}");
    assert!(css.contains("#x button {font:bold 10px Arial;}"));
    assert!(css.contains("font:bold 15.00px VT323,Arial,Tahoma,sans-serif}"));
    assert!(css.contains("#s {font-size:25.00px;}"));
    assert!(css.contains("#Player {font:16px \"Soranix Pixel\";}"));
    assert_eq!(css.matches('{').count(), css.matches('}').count());
}
