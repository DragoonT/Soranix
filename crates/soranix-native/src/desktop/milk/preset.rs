//! A preset as it was written: its values, the texts of its programs and its two shaders.
use super::names::{Main, Shape, Wave};
use serde_json::Value;

/// How a preset's programs are written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tongue {
    /// Butterchurn's converted ones
    Js,
    /// MilkDrop's own
    Eel,
}
/// The programs of a wave or a shape. `point`: for each point of a wave.
#[derive(Clone, Debug, Default)]
pub struct Piece {
    pub values: Vec<f64>,
    pub init: String,
    pub frame: String,
    pub point: String,
}
#[derive(Clone, Debug)]
pub struct Preset {
    pub tongue: Tongue,
    pub values: Vec<f64>,
    pub init: String,
    pub frame: String,
    pub pixel: String,
    pub waves: Vec<Piece>,
    pub shapes: Vec<Piece>,
    /// In OpenGL's language; empty: the standard one.
    pub warp: String,
    pub comp: String,
}
pub fn starts(all: &[(&str, f64)]) -> Vec<f64> {
    all.iter().map(|v| v.1).collect()
}
impl Default for Preset {
    fn default() -> Self {
        Self {
            tongue: Tongue::Js,
            values: starts(Main::ALL),
            init: String::new(),
            frame: String::new(),
            pixel: String::new(),
            waves: vec![],
            shapes: vec![],
            warp: String::new(),
            comp: String::new(),
        }
    }
}
/// The converted ones, as they are in Butterchurn's collection.
#[cfg(test)]
pub fn from_json(text: &str) -> Result<Preset, String> {
    from_value(&serde_json::from_str(text).map_err(|e| e.to_string())?)
}
pub fn from_value(v: &Value) -> Result<Preset, String> {
    if !v["baseVals"].is_object() {
        return Err("not a preset".into());
    }
    let text = |v: &Value| v.as_str().unwrap_or("").trim().to_owned();
    let values = |v: &Value, all: &[(&str, f64)]| -> Vec<f64> {
        all.iter().map(|(name, start)| v["baseVals"][name].as_f64().unwrap_or(*start)).collect()
    };
    let pieces = |v: &Value, all: &[(&str, f64)]| -> Vec<Piece> {
        let list = v.as_array().map(|v| &v[..]).unwrap_or(&[]);
        let one = |v: &Value| Piece {
            values: values(v, all),
            init: text(&v["init_eqs_str"]),
            frame: text(&v["frame_eqs_str"]),
            point: text(&v["point_eqs_str"]),
        };
        // (MilkDrop has room for four)
        list.iter().take(4).map(one).collect()
    };
    Ok(Preset {
        tongue: Tongue::Js,
        values: values(v, Main::ALL),
        init: text(&v["init_eqs_str"]),
        frame: text(&v["frame_eqs_str"]),
        pixel: text(&v["pixel_eqs_str"]),
        waves: pieces(&v["waves"], Wave::ALL),
        shapes: pieces(&v["shapes"], Shape::ALL),
        warp: text(&v["warp"]),
        comp: text(&v["comp"]),
    })
}
