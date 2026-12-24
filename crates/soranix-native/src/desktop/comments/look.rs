//! The colours of the comments window: the lyrics' themes, as the original has them here.
use super::super::{lyrics::themes, skin};

pub struct Look {
    /// Behind the comments, and behind the channel's name.
    ground: String,
    head: String,
    pub ink: String,
    head_ink: String,
    /// The times, and what the window itself says.
    pub time: String,
    pub own: String,
    /// The letters of the player's own display: they are the app's text font now.
    pub pixel: bool,
    /// Dark letters on a light ground.
    pub paper: bool,
    skinned: bool,
    write: String,
    /// The colour of the song's service.
    lit: String,
}
/// `color`: the skin's colour of this name; none: no skin. `pixel`: the app writes in pixel letters.
pub fn look(theme: &str, service: &str, color: Option<&dyn Fn(&str) -> [u8; 3]>, pixel: bool) -> Look {
    let make = |ground: &str, head: &str, ink: &str, head_ink: &str, time: &str, own: &str| Look {
        ground: ground.into(),
        head: head.into(),
        ink: ink.into(),
        head_ink: head_ink.into(),
        time: time.into(),
        own: own.into(),
        pixel,
        paper: false,
        skinned: false,
        lit: service.into(),
        write: match color {
            Some(_) => String::new(),
            None => format!("#native #lyr-box.chat {{color:{service}; caret-color:{service};}}"),
        },
    };
    let own = "#72a872";
    if let Some((t, [ground, ink, small])) = themes::theme(theme).and_then(|t| Some((t, t.colors?)))
    {
        return Look {
            paper: t.light,
            ..make(ground, ground, ink, small, small, small)
        };
    }
    match theme {
        "Player" => {
            let v = u32::from_str_radix(&service[1..], 16).unwrap_or(0xe000);
            let part = |by: f64| {
                let c = [v >> 16, (v >> 8) & 255, v & 255];
                skin::hex(c.map(|c| (f64::from(c) * by) as u8))
            };
            make("#000", "#000", service, service, &part(0.385), &part(0.78))
        }
        "Sunset" => make(
            "linear-gradient(#140b24,#261436)",
            "#120920",
            "#e8dcf8",
            "#c7b2e6",
            "#8c74b0",
            own,
        ),
        "Neon" => make(
            "linear-gradient(#0d0221,#1a0b3b)",
            "#0b021c",
            "#aef4ff",
            "#5ee7ff",
            "#577a99",
            own,
        ),
        "Paper" => Look {
            paper: true,
            ..make(
                "#f5f0e6", "#e8e0d0", "#222222", "#555555", "#7a7468", "#4b6b4b",
            )
        },
        "Ocean" => make(
            "linear-gradient(#071a2b,#0b2b42)",
            "#051422",
            "#d6f2ff",
            "#7cc8e8",
            "#5487a6",
            own,
        ),
        "Amber" => make(
            "#120b02", "#0d0801", "#ffcc66", "#c99238", "#8c6524", "#b88430",
        ),
        "Karaoke" => make("#090914", "#0b0c12", "#f0f0ff", "#8f96b8", "#787c94", own),
        "Clean" => make("#14151c", "#101118", "#e6e8f0", "#9ea3b8", "#787c94", own),
        "Fire" => make(
            "linear-gradient(#1a0602,#2e0c04)",
            "#140401",
            "#ffd6b8",
            "#f08850",
            "#9e5332",
            own,
        ),
        _ => match color {
            Some(color) => {
                let c = |name: &str| skin::hex(color(name));
                let light = |c: [u8; 3]| c.iter().map(|v| u32::from(*v)).sum::<u32>() > 382;
                let (names, ground) = match theme {
                    "Skin" => (["lcdBg", "lcdText", "lcdDim", "lcdOn"], color("lcdBg")),
                    _ => (["itemBg", "itemFg", "itemDim", "itemDim"], color("itemBg")),
                };
                let [back, ink, dim, own] = names.map(c);
                Look {
                    paper: light(ground),
                    skinned: true,
                    ..make(&back, &c("headBg"), &ink, &c("headText"), &dim, &own)
                }
            }
            None => make("#07080d", "#0b0c12", "#d8dce8", "#8f96b8", "#787c94", own),
        },
    }
}
impl Look {
    pub fn css(&self) -> String {
        let Look {
            ground,
            head,
            ink,
            head_ink,
            time,
            own,
            ..
        } = self;
        // (with a skin the box to write in has the skin's colours)
        let (write, lit) = (&self.write, if self.skinned { ink } else { &self.lit });
        let font = match self.pixel {
            true => "16px \"Soranix Pixel\",Arial",
            // (the font of the lists, or the one the user chose: `TextFont::wear`)
            false => "14px Arial,sans-serif",
        };
        // YouTube's own look: name, text, the small things, what can be clicked, a line.
        let [name, text, small, link, line] = match (self.skinned, self.paper) {
            (true, _) => [ink, ink, time, ink, time].map(String::as_str),
            (_, true) => ["#111", "#222", "#555", "#1366b8", "#bbb"],
            _ => ["#eef0f8", "#dcdfec", "#8a8ea8", "#6ea8fe", "#26293d"],
        };
        format!(
            r#"
#native #chat-topic {{background:{head}; color:{head_ink}; font:{font}; border:1px solid #000; padding:3px 6px;}}
#native #chat-well {{background:{ground}; border:1px solid #000; border-radius:0; padding:0;}}
#native #chat-well viewport {{background:none;}}
#native #chat-log, #native #chat-log text {{background:none; color:{ink}; caret-color:{ink}; font:{font};}}
#native #chat-log text selection, #native #yt-text selection {{background:#3a5fcd; color:#fff;}}
{write}
#native #chat-stamp {{color:#8f96b8; font:{font};}}
#native #lyr-box.chat {{font:{font};}}
#native #chat-well scrollbar {{background:#15162a; border:0; margin:0; padding:0;}}
#native #chat-well scrollbar trough {{border:0; margin:0; padding:0; background:none;}}
#native #chat-well scrollbar slider {{border:0; margin:0; min-width:12px; min-height:20px;}}
#native #yt-total {{color:{name}; font:bold 13px Arial,sans-serif;}}
#native #yt-channel {{color:{small}; font:11px Arial,sans-serif;}}
#native #yt-user {{color:{name}; font:bold 11px Arial,sans-serif;}}
#native #yt-time {{color:{small}; font:10px Arial,sans-serif;}}
#native #yt-text {{color:{text}; font:12px Arial,sans-serif;}}
#native #yt-text link {{color:{link};}}
#native #yt-says {{color:{own}; font:italic 12px Arial,sans-serif;}}
#native #yt-answer {{font:12px Arial,sans-serif;}}
#native #yt-replies {{border-left:2px solid {line}; padding-left:10px;}}
#native button#yt-link, #native button#yt-link:hover, #native button#yt-link:active {{
 background:none; border:0; box-shadow:none; padding:0; min-height:0; min-width:0; color:{link}; font:bold 11px Arial,sans-serif;
}}
#native button#yt-link:hover {{text-decoration:underline;}}
#native button#yt-like, #native button#yt-like:hover, #native button#yt-like:active {{
 background:none; border:0; box-shadow:none; padding:0; min-height:0; min-width:0; color:{small}; font:11px Arial,sans-serif;
}}
#native button#yt-like:hover {{color:{name};}}
#native button#yt-like.on {{color:{lit}; font-weight:bold;}}
#native #yt-write {{
 background:none; border:0; border-bottom:1px solid {small}; border-radius:0; box-shadow:none; min-height:0; padding:4px 2px;
 color:{name}; caret-color:{name}; font:12px Arial,sans-serif;
}}
#native #yt-write:focus {{border-bottom-color:{lit};}}
"#
        )
    }
}
#[test]
fn the_player_theme_has_the_services_colour() {
    let l = look("Player", "#ff9f27", None, true);
    assert_eq!((l.ink.as_str(), l.time.as_str()), ("#ff9f27", "#623d0f"));
    assert!(l.pixel && !l.paper);
    // (a skin's own colours only where the user wants them)
    let skin: &dyn Fn(&str) -> [u8; 3] = &|name| if name == "itemBg" { [255; 3] } else { [0; 3] };
    assert!(look("Default", "#ff9f27", Some(skin), false).paper);
    assert_eq!(look("Ocean", "#ff9f27", Some(skin), false).ink, "#d6f2ff");
}
#[test]
fn the_comments_have_the_font_of_the_app() {
    use super::super::font::TEXT_FONTS;
    for theme in ["Player", "Ocean", "Paper"] {
        let css = |pixel| look(theme, "#ff9f27", None, pixel).css();
        // Classic: as the lists. (nothing is changed by a chosen font)
        assert!(!css(false).contains("Soranix Pixel") && !css(false).contains("Lucida"));
        for f in &TEXT_FONTS[1..] {
            let css = f.wear(&css(f.pixel()));
            let family = f.at(14.).family().unwrap().split(',').next().unwrap().to_owned();
            for part in ["#chat-topic", "#chat-log text", "#chat-stamp", "#lyr-box.chat", "#yt-text"] {
                let rule = css.split('}').find(|r| {
                    r.split_once('{').is_some_and(|(of, body)| of.trim_end().ends_with(part) && body.contains("font:"))
                });
                assert!(rule.is_some_and(|r| r.contains(&family)), "{theme} {} {part}", f.name);
            }
        }
    }
}
