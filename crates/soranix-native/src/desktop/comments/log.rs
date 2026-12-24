//! SoundCloud's comments the way an IRC program shows a channel.
use super::look::Look;
use super::rules::{nick_color, stamp, Line};
use super::*;
use gtk::pango;
use std::time::Instant;

/// More lines than this are never kept.
const MOST: i32 = 520;
/// What writes the letters that the pixel font doesn't have.
const PLAIN: &str = "Lucida Console,Consolas,monospace bold 13px";
/// Where those are, counted in letters.
fn odd_letters(text: &str) -> Vec<(i32, i32)> {
    let mut found: Vec<(i32, i32)> = vec![];
    let mut spaces = 0;
    for (i, c) in text.chars().enumerate() {
        let i = i as i32;
        match found.last_mut() {
            _ if c == ' ' => spaces += 1,
            _ if font::glyph(c.to_ascii_uppercase()).is_some() => spaces = 0,
            // (words of another language stay together, with the spaces between them)
            Some(last) if last.1 + spaces == i => {
                last.1 = i + 1;
                spaces = 0
            }
            _ => {
                found.push((i, i + 1));
                spaces = 0
            }
        }
    }
    found
}
#[test]
fn letters_of_other_fonts() {
    assert_eq!(odd_letters("[03:22] <Vqua> fight it!"), vec![]);
    assert_eq!(odd_letters("powa 🔥 🔥 br"), vec![(5, 8)]);
    assert_eq!(odd_letters("<dd†> я плачу a"), vec![(3, 4), (6, 13)]);
}

pub struct Log {
    pub scroll: gtk::ScrolledWindow,
    pub text: gtk::TextView,
    buffer: gtk::TextBuffer,
    /// New lines stay in sight, unless the user has scrolled up.
    stuck: Rc<Cell<bool>>,
    /// When the user last did something that can scroll.
    hand: Rc<Cell<Option<Instant>>>,
    /// The last line is the one that says "Loading".
    waits: Cell<bool>,
    pixel: Cell<bool>,
    paper: Cell<bool>,
}
impl Log {
    pub fn new() -> Self {
        let scroll = scroller();
        // (with "Never" the window could not get narrower than its text is now)
        scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Always);
        let buffer = gtk::TextBuffer::new(None::<&gtk::TextTagTable>);
        let text = gtk::TextView::with_buffer(&buffer);
        text.set_widget_name("chat-log");
        text.set_editable(false);
        text.set_cursor_visible(false);
        text.set_wrap_mode(gtk::WrapMode::WordChar);
        text.set_left_margin(6);
        text.set_right_margin(6);
        text.set_top_margin(5);
        text.set_bottom_margin(5);
        scroll.add(&text);
        let stuck = Rc::new(Cell::new(true));
        let adj = scroll.vadjustment();
        let hand: Rc<Cell<Option<Instant>>> = Default::default();
        let (s, h) = (stuck.clone(), hand.clone());
        adj.connect_value_changed(move |a| {
            // (the text also moves by itself while its lines get their places)
            let user = h
                .get()
                .is_some_and(|at| at.elapsed() < Duration::from_millis(1200));
            if a.value() + a.page_size() >= a.upper() - 16. {
                s.set(true)
            } else if user {
                s.set(false)
            }
        });
        let h = hand.clone();
        let touched = move || h.set(Some(Instant::now()));
        let t = touched.clone();
        text.connect_scroll_event(move |_, _| {
            t();
            glib::Propagation::Proceed
        });
        let t = touched.clone();
        text.connect_motion_notify_event(move |_, e| {
            // (selecting past the edge)
            if e.state().contains(gtk::gdk::ModifierType::BUTTON1_MASK) {
                t()
            }
            glib::Propagation::Proceed
        });
        let t = touched.clone();
        text.connect_move_cursor(move |_, _, _, _| t());
        if let Some(bar) = scroll
            .vscrollbar()
            .and_then(|b| b.downcast::<gtk::Scrollbar>().ok())
        {
            bar.connect_change_value(move |_, _, _| {
                touched();
                glib::Propagation::Proceed
            });
        }
        let s = stuck.clone();
        adj.connect_changed(move |a| {
            if s.get() {
                a.set_value(a.upper() - a.page_size());
                s.set(true)
            }
        });
        Self {
            scroll,
            text,
            buffer,
            stuck,
            hand,
            waits: Default::default(),
            pixel: Default::default(),
            paper: Default::default(),
        }
    }
    /// The colours for the lines that come from now on.
    pub fn wear(&self, look: &Look) {
        self.pixel.set(look.pixel);
        self.paper.set(look.paper);
        lyrics::window::letters_as_drawn(&self.text, look.pixel);
        let (inside, below) = if look.pixel { (2, 2) } else { (3, 4) };
        self.text.set_pixels_inside_wrap(inside);
        self.text.set_pixels_below_lines(below);
        let Some(table) = self.buffer.tag_table() else {
            return;
        };
        let tag = |name: &str| {
            table.lookup(name).unwrap_or_else(|| {
                let tag = gtk::TextTag::new(Some(name));
                table.add(&tag);
                tag
            })
        };
        // (a name in another script doesn't turn the line around)
        tag("line").set_property("direction", gtk::TextDirection::Ltr);
        tag("time").set_property("foreground", &look.time);
        tag("own").set_property("foreground", &look.own);
        let style = if look.pixel {
            pango::Style::Normal
        } else {
            pango::Style::Italic
        };
        tag("own").set_property("style", style);
        tag("mine").set_property(
            "paragraph-background",
            if look.paper { "#e2dccd" } else { "#26262b" },
        );
        tag("odd").set_property("font", PLAIN);
    }
    fn tag(&self, name: &str) -> gtk::TextTag {
        let table = self.buffer.tag_table().expect("a buffer has a table");
        table.lookup(name).unwrap_or_else(|| {
            // A nick in its colour.
            let tag = gtk::TextTag::new(Some(name));
            tag.set_property("foreground", name);
            tag.set_property("weight", 700);
            table.add(&tag);
            tag
        })
    }
    /// Up or down by most of what is seen.
    pub fn turn(&self, pages: f64) {
        self.hand.set(Some(Instant::now()));
        let adj = self.scroll.vadjustment();
        adj.set_value(adj.value() + adj.page_size() * 0.9 * pages)
    }
    pub fn clear(&self) {
        self.hand.take();
        self.buffer.set_text("");
        self.waits.set(false);
        self.stuck.set(true)
    }
    fn write(&self, parts: &[(&str, &str)], mine: bool) {
        let b = &self.buffer;
        if b.char_count() > 0 {
            b.insert(&mut b.end_iter(), "\n")
        }
        let line = b.char_count();
        for (text, tag) in parts {
            let from = b.char_count();
            let mut end = b.end_iter();
            b.insert(&mut end, text);
            if !tag.is_empty() {
                b.apply_tag(&self.tag(tag), &b.iter_at_offset(from), &b.end_iter())
            }
            if self.pixel.get() {
                for (a, z) in odd_letters(text) {
                    let (a, z) = (b.iter_at_offset(from + a), b.iter_at_offset(from + z));
                    b.apply_tag_by_name("odd", &a, &z)
                }
            }
        }
        let whole = |name| b.apply_tag_by_name(name, &b.iter_at_offset(line), &b.end_iter());
        whole("line");
        if mine {
            whole("mine")
        }
        let more = b.line_count() - MOST;
        if more > 0 {
            b.delete(&mut b.start_iter(), &mut b.iter_at_line(more))
        }
    }
    /// Something the window says itself.
    pub fn say(&self, text: &str) {
        self.loading(None);
        self.write(&[(&format!("* {text}"), "own")], false)
    }
    pub fn add(&self, line: &Line) {
        let nick = nick_color(&line.user, self.paper.get());
        let (time, user) = (stamp(line.at), rules::cut(&line.user));
        self.write(
            &[
                (&format!("[{time}] "), "time"),
                (&format!("<{user}>"), nick),
                (" ", ""),
                (&line.text, ""),
            ],
            line.mine,
        )
    }
    /// The dots that show it is still busy; none: they go away.
    pub fn loading(&self, text: Option<&str>) {
        let b = &self.buffer;
        if self.waits.replace(false) {
            let mut from = b.iter_at_line(b.line_count() - 1);
            from.backward_char();
            b.delete(&mut from, &mut b.end_iter())
        }
        if let Some(text) = text {
            self.write(&[(&format!("* {text}"), "own")], false);
            self.waits.set(true)
        }
    }
}
