//! What Rust makes of skins, in the same files as Electron's, to compare the two:
//! `SORANIX_SKINS=<folder> SORANIX_EXPORT=<folder>`, then the ignored test below.
use super::{classic_file, colors, parts, picture::Pic, read, shot::shot, windows, Look};
pub use super::shot::twice;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

pub fn hash(b: &[u8]) -> String {
    Sha256::digest(b)[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub fn rgb([r, g, b]: [u8; 3]) -> String {
    format!("rgb({r},{g},{b})")
}
pub fn save(p: &Pic, to: &Path) {
    image::save_buffer(to, &p.px, p.w as u32, p.h as u32, image::ColorType::Rgba8).unwrap()
}
/// The size of every picture and what is in it.
pub fn pictures(skin: &read::Skin) -> Map<String, Value> {
    let one = |p: &Pic| json!({"w": p.w, "h": p.h, "rgba": hash(&p.px)});
    skin.pics.iter().map(|(k, p)| (k.clone(), one(p))).collect()
}
fn export(file: &Path, out: &Path) -> Result<(), String> {
    let name = file.file_name().unwrap().to_string_lossy().into_owned();
    let bytes = std::fs::read(file).unwrap();
    let kind = file.extension().unwrap().to_string_lossy().to_lowercase();
    let good = |c: char| c.is_ascii_alphanumeric() || "_ .()!'+,&-".contains(c);
    let folder: String = file.file_stem().unwrap().to_string_lossy().into_owned();
    let folder: String = folder
        .chars()
        .map(|c| if good(c) { c } else { '_' })
        .collect();
    let dir = out.join(&kind).join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    if kind != "wsz" {
        let done = match kind.as_str() {
            "wmz" => super::wmz::export::export(&bytes, &name, &dir),
            _ => super::wal::export::export(&bytes, &name, &dir),
        };
        let text = match &done {
            Ok(all) => ("numbers.json", all.to_string()),
            Err(e) => ("refused.txt", e.clone()),
        };
        std::fs::write(dir.join(text.0), text.1).unwrap();
        return done.map(|_| ());
    }
    let skin = read::read(&bytes, classic_file(), true)?;
    save(&twice(&shot(&skin)), &dir.join("browser.png"));
    let look = Look::of(&skin, true);
    let own = skin.pic("gen").is_some_and(|g| g.reaches(155, 86));
    let mut all = json!({
        "name": name,
        "kind": "wsz",
        "files": skin.files.iter().map(|(k, b)| (k.clone(), json!([b.len(), hash(b)])))
            .collect::<Map<_, _>>(),
        "pictures": pictures(&skin),
        "region": parts::regions(&skin.text("region.txt")).iter()
            .map(|(k, p)| {
                let rolled = k.contains("shade") || k.ends_with("ws");
                (k.clone(), json!(parts::rects(p, 275, if rolled { 14 } else { 116 })))
            })
            .collect::<Map<_, _>>(),
        "pledit": colors::ini(&skin.text("pledit.txt")).iter()
            .map(|(k, c)| (k.clone(), json!(rgb(*c))))
            .collect::<Map<_, _>>(),
        "colors": look.colors.0.iter().map(|(k, c)| (k.to_string(), json!(rgb(*c))))
            .collect::<Map<_, _>>(),
        "vis": colors::vis_lines(&skin.text("viscolor.txt")).into_iter().map(rgb).collect::<Vec<_>>(),
    });
    let mix = if colors::light(look.colors["winBg"], 110.) {
        "multiply"
    } else {
        "screen"
    };
    all["colors"]["lampMix"] = json!(mix);
    if let Some(p) = skin.pic("pledit").filter(|_| !own) {
        if let Some((pieces, rows)) = super::frame::from_playlist(p) {
            all["frame"] = json!({ "rows": rows });
            for (k, p) in pieces {
                save(&p, &dir.join(format!("frame-{k}.png")))
            }
        }
    }
    let text = serde_json::to_string::<Value>(&all).unwrap();
    std::fs::write(dir.join("numbers.json"), text).unwrap();
    // (not compared: the buttons and scrollbars of the other windows, to look at)
    if std::env::var_os("SORANIX_PIECES").is_some() {
        for (k, p) in &look.pieces {
            save(p, &dir.join(format!("piece-{k}.png")))
        }
        if let (Some(g), Some(l)) = (skin.pic("gen"), &look.letters) {
            for front in [true, false] {
                let p = windows::title(g, l, "Library", front).unwrap();
                save(&p, &dir.join(format!("title-{front}.png")))
            }
        }
    }
    Ok(())
}
#[test]
#[ignore]
fn skins_as_files() {
    let (from, out) = (
        std::env::var("SORANIX_SKINS").unwrap(),
        std::env::var("SORANIX_EXPORT").unwrap(),
    );
    let mut files: Vec<_> = std::fs::read_dir(from)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| {
            let kinds = std::env::var("SORANIX_KIND").unwrap_or("wsz".into());
            p.extension().is_some_and(|e| kinds.split(',').any(|k| e.eq_ignore_ascii_case(k)))
        })
        .collect();
    files.sort();
    let out = Path::new(&out);
    let bad = std::thread::scope(|s| {
        let work: Vec<_> = files
            .chunks(files.len().div_ceil(8).max(1))
            .map(|part| {
                s.spawn(move || {
                    let done = part.iter().map(|f| (f, export(f, out)));
                    done.filter_map(|(f, r)| Some(format!("{}: {}", f.display(), r.err()?)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        work.into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect::<Vec<_>>()
    });
    println!("{} skins, refused: {bad:#?}", files.len());
}
