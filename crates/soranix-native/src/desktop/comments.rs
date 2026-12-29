//! The comments on a song. SoundCloud's come like the talk in an IRC channel, each at its moment
//! of the song; YouTube's are a list. Nothing is kept longer than Soranix runs.
use super::*;
use gtk::gdk::keys::constants as key;
use gtk::Orientation::{Horizontal, Vertical};
use lyrics::{
    window::{self, Face},
    THEMES,
};
use std::cell::OnceCell;

mod log;
mod look;
mod rules;
mod tube;

const SIZE: (i32, i32) = (480, 340);
/// The songs whose comments stay ready.
const READY: usize = 30;
/// Who skips through songs doesn't ask for the comments of each.
const SKIPPING: Duration = Duration::from_millis(200);
const LOADING: [&str; 3] = ["Loading.", "Loading. .", "Loading. . ."];
const NO_ANSWER: &str = "Could not load comments right now.";

type Data = Rc<RefCell<Value>>;
#[derive(Clone, Copy, Default, PartialEq)]
enum Stage {
    /// There is no song with comments.
    #[default]
    None,
    Loading,
    Failed,
    Here,
}
#[derive(Default)]
pub(super) struct Chat {
    parts: OnceCell<Parts>,
    /// The song whose comments these are.
    song: RefCell<Option<Track>>,
    /// It was started for the so many'th time then (`play_id`).
    started: Cell<u64>,
    stage: Cell<Stage>,
    /// Goes up when the user signs in or out.
    era: Cell<u64>,
    /// Goes up with every song: an answer for an earlier one comes too late.
    asked: Cell<u64>,
    /// The song request whose next page is loading, even when Filter rebuilds the list.
    tube_page_turn: Cell<Option<u64>>,
    data: RefCell<Option<Data>>,
    ready: RefCell<Vec<(String, Data)>>,
    /// SoundCloud's, in the order they are said, and how many of them were.
    lines: RefCell<Vec<rules::Line>>,
    said: Cell<usize>,
    /// Where the song was then, in milliseconds.
    at: Cell<i64>,
    second: Cell<i64>,
}
struct Parts {
    outer: gtk::Box,
    topic: gtk::Label,
    log: log::Log,
    tube: Rc<tube::Tube>,
    /// Where one writes, with the time it would be for.
    row: gtk::Box,
    stamp: gtk::Label,
    entry: gtk::Entry,
    send: gtk::Button,
    filter: gtk::Button,
    css: gtk::CssProvider,
}
fn name_of(t: &Track) -> String {
    format!("{} {}", t.service, t.id)
}
/// One of the original's small buttons, as wide as its word.
fn small_press(text: &str, face: Face, f: impl Fn() + 'static) -> gtk::Button {
    let lamp = if matches!(face, Face::Lamp(_)) { 13 } else { 0 };
    let b = window::press(text, face, f);
    b.set_size_request(skin::glyph_width(&text.to_uppercase()) * 2 + 18 + lamp, 22);
    b.set_valign(gtk::Align::Center);
    b
}

impl App {
    fn comments_window(self: &Rc<Self>) -> &gtk::Window {
        self.now.comments.get_or_init(|| {
            let w = gtk::Window::new(gtk::WindowType::Toplevel);
            w.set_title("Soranix Comments");
            bars::slim(&w, window::frame);
            w.set_keep_above(self.cfg.borrow().on_top);
            w.set_skip_taskbar_hint(true);
            if cfg!(windows) {
                w.set_transient_for(Some(&self.windows[0]));
            }
            w.set_default_size(SIZE.0, SIZE.1);
            let parts = self.comments_parts();
            w.add(&parts.outer);
            parts.outer.show_all();
            if let Some(screen) = gtk::gdk::Screen::default() {
                let over = gtk::STYLE_PROVIDER_PRIORITY_USER + 1;
                gtk::StyleContext::add_provider_for_screen(&screen, &parts.css, over)
            }
            let _ = self.now.chat.parts.set(parts);
            w.connect_delete_event(|w, _| {
                w.hide();
                glib::Propagation::Stop
            });
            let weak = Rc::downgrade(self);
            w.connect_hide(move |_| {
                if let Some(a) = weak.upgrade() {
                    a.sync_now();
                }
            });
            let weak = Rc::downgrade(self);
            w.connect_configure_event(move |w, _| {
                if let Some(a) = weak.upgrade() {
                    let (x, y) = w.position();
                    let (width, height) = w.size();
                    a.now.geometry.set(Some((x, y, width, height)))
                }
                false
            });
            w
        })
    }
    fn comments_parts(self: &Rc<Self>) -> Parts {
        let outer = gtk::Box::new(Vertical, 4);
        let topic = gtk::Label::new(None);
        topic.set_widget_name("chat-topic");
        topic.set_xalign(0.);
        topic.set_ellipsize(gtk::pango::EllipsizeMode::End);
        outer.pack_start(&topic, false, false, 0);
        let (log, tube) = (log::Log::new(), Rc::new(tube::Tube::new(self)));
        for scroll in [&log.scroll, &tube.scroll] {
            scroll.set_widget_name("chat-well");
            window::silver_bar(scroll);
            scroll.set_size_request(280, 90);
            outer.pack_start(scroll, true, true, 0);
        }
        outer.pack_start(&tube.says, false, false, 0);
        let row = gtk::Box::new(Horizontal, 5);
        let stamp = gtk::Label::new(Some("[00:00]"));
        stamp.set_widget_name("chat-stamp");
        let entry = gtk::Entry::new();
        entry.set_widget_name("lyr-box");
        entry.style_context().add_class("chat");
        entry.set_width_chars(1);
        entry.set_max_length(260);
        entry.set_placeholder_text(Some("Comment at current time... (Enter)"));
        entry.set_size_request(-1, 24);
        let a = Rc::downgrade(self);
        let post = move || {
            if let Some(a) = a.upgrade() {
                a.post_comment()
            }
        };
        let send = small_press("Send", Face::Silver, post.clone());
        entry.connect_activate(move |_| post());
        row.pack_start(&stamp, false, false, 0);
        row.pack_start(&entry, true, true, 0);
        row.pack_start(&send, false, false, 0);
        outer.pack_start(&row, false, false, 0);

        let foot = gtk::Box::new(Horizontal, 6);
        let lit = Rc::new(Cell::new(self.cfg.borrow().comments_filter));
        let (weak, on) = (Rc::downgrade(self), lit.clone());
        let filter = small_press("Filter", Face::Lamp(lit), move || {
            let Some(a) = weak.upgrade() else { return };
            on.set(!on.get());
            a.cfg.borrow_mut().comments_filter = on.get();
            a.save();
            a.show_song_comments();
            a.flash(
                if on.get() {
                    "COMMENTS SPAM FILTER: ON"
                } else {
                    "COMMENTS SPAM FILTER: OFF"
                },
                1500,
            )
        });
        filter.set_tooltip_text(Some(
            "Leaves out repeats, bare links, emoji and advertising",
        ));
        let weak = Rc::downgrade(self);
        let theme = small_press("Theme", Face::Silver, move || {
            if let Some(a) = weak.upgrade() {
                a.comments_theme_menu()
            }
        });
        let weak = Rc::downgrade(self);
        let hide = small_press("Hide", Face::Silver, move || {
            if let Some(w) = weak.upgrade().and_then(|a| a.now.comments.get().cloned()) {
                w.hide()
            }
        });
        for b in [&filter, &theme, &hide] {
            foot.pack_start(b, false, false, 0)
        }
        outer.pack_start(&foot, false, false, 0);
        // What is written goes to the box, wherever the pointer clicked before.
        let (to, shown) = (entry.clone(), row.clone());
        log.text.connect_key_press_event(move |_, e| {
            let held = gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::MOD1_MASK;
            let writes = e.keyval().to_unicode().is_some_and(|c| !c.is_control());
            if !writes || e.state().intersects(held) || !shown.is_visible() {
                return glib::Propagation::Proceed;
            }
            to.grab_focus_without_selecting();
            to.set_position(-1);
            let _ = to.event(e);
            glib::Propagation::Stop
        });
        let weak = Rc::downgrade(self);
        entry.connect_key_press_event(move |_, e| {
            let log = weak
                .upgrade()
                .filter(|_| matches!(e.keyval(), key::Page_Up | key::Page_Down));
            let Some(a) = log else {
                return glib::Propagation::Proceed;
            };
            if let Some(parts) = a.now.chat.parts.get() {
                parts
                    .log
                    .turn(if e.keyval() == key::Page_Up { -1. } else { 1. })
            }
            glib::Propagation::Stop
        });
        Parts {
            outer,
            topic,
            log,
            tube,
            row,
            stamp,
            entry,
            send,
            filter,
            css: gtk::CssProvider::new(),
        }
    }

    // ---- its look -----------------------------------------------------------------------------

    fn comments_theme(&self) -> &'static str {
        let cfg = self.cfg.borrow();
        THEMES
            .into_iter()
            .find(|n| *n == cfg.comments_theme && (*n != "Skin" || !self.p.borrow().classic))
            .unwrap_or("Player")
    }
    pub(super) fn comments_themes(self: &Rc<Self>) -> gtk::Menu {
        let menu = popup::popup();
        let selected = self.comments_theme();
        for name in THEMES {
            if name == "Skin" && self.p.borrow().classic {
                continue;
            }
            let a = self.clone();
            popup::check(&menu, name, selected == name, move || {
                a.cfg.borrow_mut().comments_theme = name.into();
                a.save();
                a.apply_comments_theme();
                a.show_song_comments()
            });
        }
        menu
    }
    fn comments_theme_menu(self: &Rc<Self>) {
        let menu = self.comments_themes();
        popup::columns(&menu, 2);
        popup::show(menu)
    }
    pub(super) fn apply_comments_theme(&self) {
        let chat = &self.now.chat;
        let Some(parts) = chat.parts.get() else {
            return;
        };
        let name = self.comments_theme();
        let p = self.p.borrow();
        let service = chat.song.borrow().as_ref().map_or(p.color, |t| t.service);
        let color = |name: &str| p.art.look.colors[name];
        let pixel = font::text_font().is_some_and(|f| f.pixel());
        let look = look::look(name, COLORS[service], (!p.classic).then_some(&color as _), pixel);
        let mut css = look.css();
        if let Some(f) = font::text_font() {
            css = f.wear(&css)
        }
        let _ = parts.css.load_from_data(css.as_bytes());
        parts.log.wear(&look);
        window::letters_as_drawn(&parts.topic, look.pixel);
        window::letters_as_drawn(&parts.stamp, look.pixel);
        window::letters_as_drawn(&parts.entry, look.pixel);
        // (a skin's buttons have their lamp at the edge)
        let wide = skin::glyph_width("FILTER") * 2 + if p.classic { 31 } else { 43 };
        parts.filter.set_size_request(wide, 22);
        // The original's narrow bar, or the skin's own frame.
        let (side, top, bottom) = if p.classic { (6, 22, 6) } else { (12, 30, 12) };
        parts.outer.set_margin_start(side);
        parts.outer.set_margin_end(side);
        parts.outer.set_margin_top(top);
        parts.outer.set_margin_bottom(bottom)
    }

    // ---- the song -----------------------------------------------------------------------------

    /// Whether the visualizer or MilkDrop shows comments.
    fn comments_on_top(&self) -> bool {
        let cfg = self.cfg.borrow();
        cfg.overlay_comments || cfg.milk.comments && self.milk_seen()
    }
    /// The comment to show over a picture, so far into the song.
    pub(super) fn comment_at(&self, time: u64) -> Option<String> {
        const EACH: u64 = 8_000_000_000;
        let feed = self.comments_feed.borrow();
        let i = (time / EACH).checked_rem(feed.len() as u64)?;
        feed.get(i as usize).cloned()
    }
    fn comments_seen(&self) -> bool {
        self.now.comments.get().is_some_and(|w| w.is_visible())
    }
    /// Opens the window; `overlay`: only for the visualizer.
    pub(super) fn comments(self: &Rc<Self>, overlay: bool) {
        if overlay {
            return self.song_comments(true);
        }
        let w = self.comments_window().clone();
        if !w.is_visible() {
            let (x, y) = self.windows[6].position();
            // (370 × 300 is the size it had before, too narrow for the box to write in)
            let known = self.now.geometry.get().map(|g| match g {
                (x, y, 370, 300) => (x, y, SIZE.0, SIZE.1),
                g => g,
            });
            let above = (x, y - SIZE.1 - 2, SIZE.0, SIZE.1);
            let (x, y, width, height) = known.unwrap_or(above);
            let screen = area_at(x, y, width, height);
            let (x, y) = fit_position((x, y), (width, height), screen);
            w.resize(width, height);
            w.move_(x, y);
            w.show();
        }
        self.song_comments(true);
        self.sync_now()
    }
    /// The song that plays has changed, or begins again. `now`: the user waits for them.
    pub(super) fn song_comments(self: &Rc<Self>, now: bool) {
        let chat = &self.now.chat;
        if !self.comments_seen() && !self.comments_on_top() {
            // (whoever opens the window asks)
            return;
        }
        let song = self.p.borrow().queue.current().cloned();
        chat.started.set(self.play_id.get());
        let name = song.as_ref().map(name_of);
        let same = name == chat.song.borrow().as_ref().map(name_of);
        if same && matches!(chat.stage.get(), Stage::Loading | Stage::Here) {
            return self.show_song_comments();
        }
        chat.asked.set(chat.asked.get() + 1);
        chat.song.replace(song.clone());
        chat.data.take();
        chat.lines.borrow_mut().clear();
        chat.said.set(0);
        self.comments_feed.borrow_mut().clear();
        chat.stage.set(Stage::None);
        self.apply_comments_theme();
        let Some(t) = song.filter(|t| matches!(t.service, 5 | YT)) else {
            return self.show_song_comments();
        };
        let ready = |n: &(String, Data)| Some(&n.0) == name.as_ref();
        let found = chat
            .ready
            .borrow()
            .iter()
            .find(|n| ready(n))
            .map(|n| n.1.clone());
        if let Some(data) = found {
            chat.data.replace(Some(data));
            chat.stage.set(Stage::Here);
            return self.show_song_comments();
        }
        chat.stage.set(Stage::Loading);
        self.show_song_comments();
        let asked = chat.asked.get();
        self.comments_wait(asked, 0);
        if now {
            return self.load_comments(t, asked);
        }
        let a = self.clone();
        glib::timeout_add_local_once(SKIPPING, move || {
            if a.now.chat.asked.get() == asked {
                a.load_comments(t, asked)
            }
        });
    }
    fn load_comments(self: &Rc<Self>, t: Track, asked: u64) {
        let (s, a) = (self.services.clone(), self.clone());
        let (name, service, id) = (name_of(&t), t.service, t.id);
        let era = self.now.chat.era.get();
        let (youtube, me) = yt_login::commenter(s.client.clone());
        self.services.task(
            async move {
                if service == 5 {
                    let v = s.dispatch(5, "comments", vec![json!(id)]).await;
                    return v.unwrap_or_default();
                }
                youtube.yt_comments(&id, me.as_deref()).await
            },
            move |v| {
                let chat = &a.now.chat;
                if chat.era.get() != era {
                    return;
                }
                let data = v.is_object().then(|| Rc::new(RefCell::new(v)));
                if let Some(data) = &data {
                    // (also when the song is over by now: it may come again)
                    let mut ready = chat.ready.borrow_mut();
                    ready.retain(|n| n.0 != name);
                    ready.push((name, data.clone()));
                    let old = ready.len().saturating_sub(READY);
                    ready.drain(..old);
                }
                if chat.asked.get() == asked {
                    let stage = if data.is_some() {
                        Stage::Here
                    } else {
                        Stage::Failed
                    };
                    chat.stage.set(stage);
                    chat.data.replace(data);
                    a.show_song_comments()
                }
            },
        )
    }
    /// The dots move until the answer is there.
    fn comments_wait(self: &Rc<Self>, asked: u64, step: usize) {
        let chat = &self.now.chat;
        if chat.asked.get() != asked || chat.stage.get() != Stage::Loading {
            return;
        }
        if let Some(parts) = chat.parts.get() {
            let text = LOADING[step % LOADING.len()];
            if parts.row.is_visible() {
                parts.log.loading(Some(text))
            } else {
                parts.tube.loading(text)
            }
        }
        let a = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(450), move || {
            a.comments_wait(asked, step + 1)
        });
    }
    /// How long the song is, in milliseconds.
    fn chat_length(&self) -> i64 {
        let real = self.p.borrow().time().1 as i64 / 1_000_000;
        if real > 10_000 {
            return real;
        }
        self.now
            .chat
            .song
            .borrow()
            .as_ref()
            .map_or(0, |t| t.dur as i64)
    }
    fn chat_time(&self) -> i64 {
        self.p.borrow().time().0 as i64 / 1_000_000
    }
    fn chat_jump(self: &Rc<Self>, ms: i64) {
        let long = self.p.borrow().time().1 as f64 / 1e6;
        if long > 1000. {
            self.seek_to(ms as f64 / long);
            self.comments_tick()
        }
    }

    // ---- what is in the window ----------------------------------------------------------------

    /// Everything anew: another song, filter or theme, or another place in the song.
    /// The text font changed: the lines that are there are written again.
    pub(super) fn comments_font(self: &Rc<Self>) {
        if self.comments_seen() {
            self.show_song_comments()
        }
    }
    fn show_song_comments(self: &Rc<Self>) {
        let chat = &self.now.chat;
        let song = chat.song.borrow().clone();
        let data = chat.data.borrow().clone();
        let tube = song.as_ref().is_some_and(|t| t.service == YT);
        let timed = song.as_ref().filter(|t| t.service == 5);
        if let Some(parts) = chat.parts.get() {
            parts.tube.scroll.set_visible(tube);
            parts.log.scroll.set_visible(!tube);
            parts.topic.set_visible(!tube);
            parts.row.set_visible(timed.is_some());
            let channel = timed.map(|t| rules::channel(&t.artist, &t.title));
            parts.topic.set_text(&match &channel {
                Some(channel) => format!("* Now talking in {channel}"),
                None => "* Not in a channel".into(),
            });
            parts.tube.says.hide();
            parts.log.clear();
            match (&song, timed, channel) {
                (_, Some(t), Some(channel)) => {
                    let who = if t.artist.is_empty() {
                        "Soranix"
                    } else {
                        &t.artist
                    };
                    parts.log.say(&format!("Now talking in {channel}"));
                    parts
                        .log
                        .say(&format!("{who} has joined {channel} ({})", t.title))
                }
                (Some(t), ..) if t.service == SP => {
                    parts.log.say("Spotify does not have song comments.");
                    parts
                        .log
                        .say("Switch to SoundCloud or YouTube Music to see them.")
                }
                _ => parts
                    .log
                    .say("Play a song on SoundCloud or YouTube Music to see comments."),
            }
            match chat.stage.get() {
                Stage::Failed if tube => parts.tube.say(NO_ANSWER, false),
                Stage::Failed => parts.log.say(NO_ANSWER),
                Stage::Loading if tube => parts.tube.say(LOADING[0], false),
                Stage::Loading => parts.log.loading(Some(LOADING[0])),
                _ => {}
            }
        }
        chat.second.set(-1);
        chat.lines.borrow_mut().clear();
        chat.said.set(0);
        let Some(data) = data else { return };
        if tube {
            if self.comments_on_top() {
                let data = data.borrow();
                let items = data["items"].as_array().into_iter().flatten();
                let texts = items.filter_map(|r| r["text"].as_str()).take(50);
                let texts = texts.map(|s| s.chars().take(100).collect());
                self.comments_feed.replace(texts.collect());
            }
            return self.show_tube();
        }
        let (data, filter) = (data.borrow(), self.cfg.borrow().comments_filter);
        let items = data["items"].as_array().map_or(&[][..], Vec::as_slice);
        let lines = rules::schedule(items, filter, self.chat_length());
        if let Some(parts) = chat.parts.get().filter(|_| lines.is_empty()) {
            parts
                .log
                .say(match (data["disabled"] == true, items.is_empty()) {
                    (true, _) => "Comments are turned off for this song.",
                    (_, true) => "No comments on this song yet.",
                    _ => "All comments were filtered out (turn Filter off to see them).",
                })
        }
        chat.lines.replace(lines);
        chat.at.set(self.chat_time());
        self.say_comments()
    }
    /// The comments up to where the song is.
    fn say_comments(&self) {
        let chat = &self.now.chat;
        let lines = chat.lines.borrow();
        let from = chat.said.get();
        let upto = from + lines[from..].partition_point(|l| l.at <= chat.at.get());
        if upto == from {
            return;
        }
        chat.said.set(upto);
        if let Some(parts) = chat.parts.get() {
            lines[from..upto].iter().for_each(|l| parts.log.add(l))
        }
        if self.comments_on_top() {
            let last = &lines[upto - 1];
            let text = format!("<{}> {}", last.user, last.text);
            self.comments_feed
                .replace(vec![text.chars().take(100).collect()]);
        }
    }
    /// A few times a second while a song plays.
    pub(super) fn comments_tick(self: &Rc<Self>) {
        let chat = &self.now.chat;
        let seen = self.comments_seen();
        if !seen && !self.comments_on_top() {
            return;
        }
        // (a song can also change without being started here; a video that gives way to its
        // song while it starts keeps its comments)
        let changed = {
            let p = self.p.borrow();
            p.queue.current().map(name_of) != chat.song.borrow().as_ref().map(name_of)
        };
        if changed && chat.started.get() != self.play_id.get() {
            return self.song_comments(false);
        }
        if chat.song.borrow().as_ref().is_none_or(|t| t.service != 5) {
            return;
        }
        let (now, before) = (self.chat_time(), chat.at.get());
        if let Some(parts) = chat.parts.get().filter(|_| seen) {
            if chat.second.replace(now / 1000) != now / 1000 {
                parts.stamp.set_text(&format!("[{}]", rules::stamp(now)))
            }
        }
        if chat.stage.get() != Stage::Here {
            return;
        }
        if now < before - 1500 || now > before + 15_000 {
            return self.show_song_comments();
        }
        chat.at.set(now);
        self.say_comments()
    }

    // ---- one's own ----------------------------------------------------------------------------

    fn post_comment(self: &Rc<Self>) {
        let chat = &self.now.chat;
        let (Some(parts), Some(t)) = (chat.parts.get(), chat.song.borrow().clone()) else {
            return;
        };
        let text = parts.entry.text().trim().to_owned();
        if text.is_empty() || t.service != 5 || !parts.entry.is_sensitive() {
            return;
        }
        if !self.services.signed_in(5) {
            return parts.log.say("Sign in to SoundCloud to post comments.");
        }
        let at = self.chat_time().max(0);
        for w in [
            parts.entry.upcast_ref::<gtk::Widget>(),
            parts.send.upcast_ref(),
        ] {
            w.set_sensitive(false)
        }
        parts.log.say("Posting to SoundCloud...");
        let (s, a, id) = (self.services.clone(), self.clone(), t.id.clone());
        self.services.task(
            async move {
                let args = vec![json!(id), json!(text), json!(at)];
                s.dispatch(5, "postComment", args).await
            },
            move |answer| {
                let chat = &a.now.chat;
                let Some(parts) = chat.parts.get() else {
                    return;
                };
                for w in [
                    parts.entry.upcast_ref::<gtk::Widget>(),
                    parts.send.upcast_ref(),
                ] {
                    w.set_sensitive(true)
                }
                let here = chat.song.borrow().as_ref().map(name_of) == Some(name_of(&t));
                let Ok(mut mine) = answer else {
                    if here {
                        parts
                            .log
                            .say("Could not post to SoundCloud. Is the sign-in still good?")
                    } else {
                        a.status("Could not post your comment to SoundCloud")
                    }
                    return;
                };
                parts.entry.set_text("");
                if here {
                    parts.entry.grab_focus()
                }
                mine["mine"] = json!(true);
                let ready = chat.ready.borrow();
                let data = ready
                    .iter()
                    .find(|n| n.0 == name_of(&t))
                    .map(|n| n.1.clone());
                drop(ready);
                if let Some(items) = data.as_ref().map(|d| d.borrow_mut()) {
                    let mut items = items;
                    if let Some(items) = items["items"].as_array_mut() {
                        items.push(mine)
                    }
                }
                if here {
                    a.show_song_comments();
                    let time = rules::stamp(at);
                    parts.log.say(&format!("Posted to SoundCloud at [{time}]."))
                }
            },
        )
    }
}
