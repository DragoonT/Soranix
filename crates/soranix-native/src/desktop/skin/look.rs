//! Everything that is worked out once when a skin is put on.
use super::{
    colors::{self, toned, Colors, VisColors, BLACK},
    frame,
    parts::{self, Has, Rect, Tone},
    picture::Pic,
    read::Skin,
    style::{self, Style},
    windows::{self, Letters},
};
use std::collections::BTreeMap;

/// The shapes of windows that aren't rectangles, as pieces of 275 x 116 (rolled up 275 x 14).
#[derive(Clone, Debug, Default)]
pub struct Shapes {
    pub normal: Option<Vec<Rect>>,
    pub windowshade: Option<Vec<Rect>>,
    pub equalizer: Option<Vec<Rect>>,
    pub equalizer_ws: Option<Vec<Rect>>,
}
#[derive(Default)]
pub struct Look {
    pub colors: Colors,
    pub vis: Option<VisColors>,
    /// Buttons, arrows, scroll handles, and the frame of the other windows, by name.
    pub pieces: BTreeMap<String, Pic>,
    /// How high the bottom of the frame is. `None`: there is no frame.
    pub bottom: Option<i32>,
    /// The frame is made from the playlist's.
    pub from_list: bool,
    /// How the playlist's own title is written, for the titles of the windows framed like it.
    pub style: Option<Style>,
    pub generated_frame: bool,
    pub letters: Option<Letters>,
    /// The titles of the other windows: in the window you use, and in the others.
    pub titles: [Tone; 2],
    pub has: Has,
    pub strips: [bool; 5],
    pub shapes: Shapes,
    /// The playlist's font.
    pub font: Option<String>,
}
impl Look {
    /// `framed`: a skin without a frame for the other windows gets one from its playlist.
    pub fn of(s: &Skin, framed: bool) -> Self {
        let pic = |k: &str| s.pic(k).cloned();
        let ini = s.text("pledit.txt");
        let mut col = Colors::of(
            &colors::ini(&ini),
            s.pic("text"),
            s.pic("main"),
            s.pic("genex"),
        );
        let polys = parts::regions(&s.text("region.txt"));
        let made = windows::pieces(&pic, &col, polys.contains_key("normal"));
        col.windows(made.face);
        let main = s.pic("main").filter(|m| m.w >= 275);
        if let Some([light, rim]) = main.and_then(|m| windows::lamp(&m.part(8, 14, 259, 44))) {
            col.set("lamp", light);
            col.set("lamp2", rim)
        }
        let eq = s.pic("eqmain");
        let line = eq.and_then(|e| e.get(115, 294 + 9)).unwrap_or_else(|| {
            let under = eq.and_then(|e| e.colors(86, 17, 113, 19).first().map(|c| c.0));
            toned(col["text"], under.unwrap_or(BLACK), 3.)
        });
        col.set("eqLine", line);
        let mut pieces = made.pics;
        let gen = s.pic("gen");
        let own = gen.and_then(frame::from_gen);
        // Match the title and its ink to the frame that will actually be painted.
        let gen = gen.filter(|_| own.is_some());
        let from_list = own.is_none();
        let list = s.pic("pledit").filter(|_| framed);
        let frame = own.or_else(|| list.and_then(frame::from_playlist));
        let bottom = frame.as_ref().map(|f| f.1);
        for (k, p) in frame.into_iter().flat_map(|f| f.0) {
            pieces.insert(k.to_owned(), p);
        }
        for (corner, idle, down) in [
            ("gTR", "gCloseIdle", "gCloseDown"),
            ("gTRi", "gCloseIdlei", "gCloseDowni"),
        ] {
            let fallback = pieces
                .get(corner)
                .and_then(|p| frame::close_fallback(p, (14, 3), col["winBg"]));
            if let Some((up, pressed)) = fallback {
                pieces.insert(idle.into(), up);
                pieces.insert(down.into(), pressed);
            }
        }
        let shape = |k: &str, h| parts::rects(polys.get(k)?, 275, h);
        Self {
            vis: colors::vis(&s.text("viscolor.txt")),
            titles: parts::titles(s.pic("pledit"), eq, gen, &col),
            has: Has::of(&pic, &col),
            strips: parts::strips(s.pic("pledit")),
            letters: windows::letters(gen),
            font: colors::list_font(&ini),
            shapes: Shapes {
                normal: shape("normal", 116),
                windowshade: shape("windowshade", 14),
                equalizer: shape("equalizer", 116),
                equalizer_ws: shape("equalizerws", 14),
            },
            colors: col,
            pieces,
            from_list: from_list && bottom.is_some(),
            style: style::of(s.pic("pledit").filter(|_| from_list && bottom.is_some())),
            generated_frame: false,
            bottom,
        }
    }
}
