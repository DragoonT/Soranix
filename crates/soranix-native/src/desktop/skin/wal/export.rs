//! What Rust makes of .wal skins, in the same files as Electron's, to compare the two.
use super::{
    draw::{Look, Now},
    maki,
    Wal,
};
use crate::desktop::skin::{
    classic_file,
    export::{hash, pictures, rgb, save, twice},
    js,
    picture::round,
    read::{read_any, Modern},
    shot::shot,
};
use serde_json::{json, Map, Value};
use std::path::Path;

pub fn export(bytes: &[u8], name: &str, dir: &Path) -> Result<Value, String> {
    let (skin, modern) = read_any(bytes, classic_file(), true)?;
    let Modern::Wal(mut worn, look) = modern else { return Err("not a .wal".into()) };
    worn.name = name.into();
    let mut w = Wal::open(worn.files.clone(), name)?;
    let (mut windows, mut scripts) = (Map::new(), Map::new());
    for id in w.conts.keys().cloned().collect::<Vec<_>>() {
        let Some(l) = w.layout(&id, None) else { continue };
        let things: Vec<Value> = w
            .each(l.o)
            .into_iter()
            .take(1200)
            .map(|o| {
                let [x, y, wide, high] = w.place(o).map(js::text).map(|n| serde_json::from_str::<Value>(&n).unwrap());
                let o = &w.objs[o];
                json!([o.tag, o.id, x, y, wide, high, u8::from(o.vis), round(o.alpha) as i32])
            })
            .collect();
        windows.insert(id, json!({"w": l.w, "h": l.h, "layouts": l.layouts, "things": things}));
    }
    for (f, b) in w.files.iter().filter(|f| f.0.ends_with(".maki")) {
        let p = maki::read(b).map(|p| {
            let ops: Vec<String> = p.ops.iter().map(|(o, a, k)| format!("[{o},{a},{k}]")).collect();
            json!({
                "types": p.types,
                "calls": p.calls.iter().map(|c| c.to_string()).collect::<Vec<_>>(),
                "vars": p.vars.len(),
                "ops": p.ops.len(),
                "on": p.on,
                "code": hash(format!("[{}]", ops.join(",")).as_bytes()),
            })
        });
        scripts.insert(f.clone(), json!(p));
    }
    let mut base = twice(&shot(&skin));
    base = worn.shot(&base);
    save(&base, &dir.join("browser.png"));
    for id in ["main", "eq"] {
        let Some(mut l) = worn.layout(id, None) else { continue };
        // (on a canvas of whole pixels)
        (l.w, l.h) = (l.w.ceil(), l.h.ceil());
        let now = Now::sample();
        save(&worn.picture(&l, &Look::words(&now), 1.), &dir.join(format!("{id}.png")));
        save(&worn.picture(&l, &Look::plain(&now), 1.), &dir.join(format!("{id}-plain.png")));
    }
    for k in ["gen", "genex", "pledit", "text"] {
        let own = k != "gen" || skin.pic(k).is_some();
        let made = k != "pledit" || skin.pic(k).is_some_and(|p| (p.w, p.h) == (280, 186));
        if let Some(p) = skin.pic(k).filter(|_| own && made) {
            save(p, &dir.join(format!("made-{k}.png")))
        }
    }
    let text = |k: &str| Some(skin.text(k)).filter(|t| !t.is_empty());
    Ok(json!({
        "name": name,
        "kind": "wal",
        "files": w.files.iter().map(|(k, b)| (k.clone(), json!([b.len(), hash(b)]))).collect::<Map<_, _>>(),
        "themes": w.sets.iter().map(|s| s.name.clone()).collect::<Vec<_>>(),
        "windows": windows,
        "scripts": scripts,
        "look": {
            "metal": look.metal.map(rgb).unwrap_or_default().replace(' ', ""),
            "title": look.title.map(rgb).unwrap_or_default(),
            "bg": rgb(look.bg),
        },
        "pictures": pictures(&skin),
        "text": {"pledit": text("pledit.txt").unwrap_or_default(), "viscolor": text("viscolor.txt").unwrap_or_default()},
    }))
}
