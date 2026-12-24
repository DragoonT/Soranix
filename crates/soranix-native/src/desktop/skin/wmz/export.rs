//! What Rust makes of .wmz skins, in the same files as Electron's, to compare the two.
use super::*;
use crate::desktop::skin::{
    classic_file,
    export::{hash, pictures, rgb, save, twice},
    read::{read_any, Modern},
    shot::shot,
};
use serde_json::{json, Map, Value};
use std::path::Path;

pub fn export(bytes: &[u8], name: &str, dir: &Path) -> Result<Value, String> {
    let (skin, modern) = read_any(bytes, classic_file(), true)?;
    let Modern::Wmz(mut w, look) = modern else { return Err("not a .wmz".into()) };
    w.name = name.into();
    let v = w.still().ok_or("there is nothing to see in it")?;
    let short = |n: f64| serde_json::from_str::<Value>(&js::text(crate::desktop::skin::picture::round(n * 100.) / 100.)).unwrap();
    let mut things = vec![];
    for o in w.view(v).all.clone().iter().copied() {
        let b = if w.things[o].p.is_some() { w.place(o) } else { [0., 0., w.view(v).w, w.view(v).h] };
        let [x, y, wide, high] = b.map(short);
        let (seen, a) = (u8::from(!w.off(o, "visible")), short(num_or(&w.val(o, "alphablend"), 255.)));
        let me = &w.things[o];
        things.push(json!([me.tag, me.id, x, y, wide, high, seen, a, me.does]))
    }
    things.truncate(2500);
    save(&w.shot(&twice(&shot(&skin))).ok_or("no picture")?, &dir.join("browser.png"));
    save(&w.picture(v, false), &dir.join("view.png"));
    save(&w.picture(v, true), &dir.join("view-plain.png"));
    for k in ["gen", "genex", "pledit", "text"] {
        let own = k != "gen" || skin.pic(k).is_some();
        let made = k != "pledit" || skin.pic(k).is_some_and(|p| (p.w, p.h) == (280, 186));
        if let Some(p) = skin.pic(k).filter(|_| own && made) {
            save(p, &dir.join(format!("made-{k}.png")))
        }
    }
    let text = |k: &str| Some(skin.text(k)).filter(|t| !t.is_empty());
    let view = w.view(v);
    Ok(json!({
        "name": name,
        "kind": "wmz",
        "view": {"id": view.id, "w": view.w as i32, "h": view.h as i32, "things": things},
        "files": w.files.iter().map(|(k, b)| (k.clone(), json!([b.len(), hash(b)]))).collect::<Map<_, _>>(),
        "notes": w.note,
        "prefs": w.told.iter().collect::<Vec<_>>(),
        "look": {
            "metal": look.metal.map(rgb).unwrap_or_default().replace(' ', ""),
            "title": look.title.map(rgb).unwrap_or_default(),
            "bg": rgb(look.bg),
        },
        "pictures": pictures(&skin),
        "text": {"pledit": text("pledit.txt").unwrap_or_default(), "viscolor": text("viscolor.txt").unwrap_or_default()},
    }))
}
