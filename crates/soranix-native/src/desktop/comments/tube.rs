//! YouTube's comments, as a list like YouTube's own.
use super::*;
use gtk::gdk_pixbuf::Pixbuf;
use gtk::pango::EllipsizeMode;

pub struct Tube {
    pub scroll: gtk::ScrolledWindow,
    pub list: gtk::Box,
    more: glib::WeakRef<gtk::Button>,
    /// How many there are, and the channel; then the box to write in.
    head: gtk::Box,
    total: gtk::Label,
    channel: gtk::Label,
    subscribe: gtk::Button,
    entry: gtk::Entry,
    send: gtk::Button,
    /// The answer to something the user did, always in sight.
    pub says: gtk::Label,
    said: Cell<u64>,
}
fn label(name: &str, text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_widget_name(name);
    l.set_xalign(0.);
    l
}
/// Something to click among the text.
fn link(text: &str) -> gtk::Button {
    let b = plain_button(text, || {});
    b.set_widget_name("yt-link");
    b.set_halign(gtk::Align::Start);
    b
}
fn says(text: &str) -> gtk::Label {
    let l = label("yt-says", &format!("* {text}"));
    l.set_line_wrap(true);
    l
}
impl Tube {
    pub fn new(app: &Rc<App>) -> Self {
        let scroll = scroller();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Always);
        let column = gtk::Box::new(Vertical, 12);
        column.set_border_width(10);
        scroll.add(&column);
        let head = gtk::Box::new(Vertical, 10);
        let top = gtk::Box::new(Horizontal, 8);
        let total = label("yt-total", "");
        top.pack_start(&total, false, false, 0);
        let a = Rc::downgrade(app);
        let subscribe = small_press("Subscribed", Face::Silver, move || {
            if let Some(a) = a.upgrade() {
                a.tube_subscribe()
            }
        });
        top.pack_end(&subscribe, false, false, 0);
        let channel = label("yt-channel", "");
        channel.set_ellipsize(EllipsizeMode::End);
        channel.set_xalign(1.);
        top.pack_end(&channel, true, true, 0);
        head.pack_start(&top, false, false, 0);
        let form = gtk::Box::new(Horizontal, 6);
        let entry = gtk::Entry::new();
        entry.set_widget_name("yt-write");
        entry.set_width_chars(1);
        entry.set_max_length(500);
        entry.set_placeholder_text(Some("Add a comment..."));
        let a = Rc::downgrade(app);
        let post = move || {
            if let Some(a) = a.upgrade() {
                a.post_to_tube()
            }
        };
        let send = small_press("Comment", Face::Silver, post.clone());
        entry.connect_activate(move |_| post());
        form.pack_start(&entry, true, true, 0);
        form.pack_start(&send, false, false, 0);
        head.pack_start(&form, false, false, 0);
        column.pack_start(&head, false, false, 0);
        let list = gtk::Box::new(Vertical, 12);
        column.pack_start(&list, false, false, 0);
        let says = says("");
        says.set_widget_name("yt-answer");
        says.set_margin_start(4);
        says.set_no_show_all(true);
        Self {
            scroll,
            list,
            more: Default::default(),
            head,
            total,
            channel,
            subscribe,
            entry,
            send,
            says,
            said: Default::default(),
        }
    }
    /// What became of a click; it goes away by itself.
    fn answer(self: &Rc<Self>, text: &str) {
        self.said.set(self.said.get() + 1);
        self.says.set_text(&format!("* {text}"));
        self.says.show();
        let (me, this) = (Rc::downgrade(self), self.said.get());
        glib::timeout_add_local_once(Duration::from_secs(7), move || {
            if let Some(me) = me.upgrade().filter(|me| me.said.get() == this) {
                me.says.hide()
            }
        });
    }
    fn writes(&self, yes: bool) {
        self.entry.set_sensitive(yes);
        self.send.set_sensitive(yes)
    }
    pub fn clear(&self) {
        self.more.set(None);
        for w in self.list.children() {
            // SAFETY: nothing else holds on to these rows.
            unsafe { w.destroy() }
        }
        self.scroll.vadjustment().set_value(0.)
    }
    /// Something in place of the comments. `write`: there could be some.
    pub fn say(&self, text: &str, write: bool) {
        self.clear();
        self.head.set_visible(write);
        self.list.pack_start(&says(text), false, false, 0);
        self.list.show_all()
    }
    pub fn loading(&self, text: &str) {
        match self
            .list
            .children()
            .first()
            .and_then(|w| w.downcast_ref::<gtk::Label>())
        {
            Some(l) => l.set_text(&format!("* {text}")),
            None => self.say(text, false),
        }
    }
}
/// "796" → "796 replies"; YouTube sometimes says it in words itself.
fn replies(v: &Value) -> String {
    match v["replies"].as_str().unwrap_or("").trim() {
        "" => "View replies".into(),
        "1" => "1 reply".into(),
        n if n.to_lowercase().contains("repl") => n.into(),
        n => format!("{n} replies"),
    }
}
/// The likes, with the user's own.
fn likes(v: &Value) -> String {
    let count = |key: &str| v[key].as_str().unwrap_or("").trim().to_owned();
    let n = match (v["liked"] == true, count("likes"), count("likesLiked")) {
        (false, n, _) => n,
        (_, _, n) if !n.is_empty() => n,
        (_, n, _) => match n.parse::<u64>() {
            Ok(n) => n.saturating_add(1).to_string(),
            Err(_) if n.is_empty() => "1".into(),
            Err(_) => n,
        },
    };
    format!("👍 {n}").trim_end().to_owned()
}
#[test]
fn ones_own_like_is_counted() {
    let l = |liked: bool, a: &str, b: &str| {
        likes(&json!({"liked": liked, "likes": a, "likesLiked": b}))
    };
    assert_eq!(
        [l(false, "78K", "79K"), l(true, "78K", "79K")],
        ["👍 78K", "👍 79K"]
    );
    assert_eq!([l(true, "9", ""), l(true, "", "")], ["👍 10", "👍 1"]);
    assert_eq!(l(true, &u64::MAX.to_string(), ""), format!("👍 {}", u64::MAX));
    assert_eq!([l(true, "2K", ""), l(false, "", "1")], ["👍 2K", "👍"]);
}
const OLD_LOGIN: &str = "YouTube did not take the sign-in. Log out of YouTube Music and in again.";
/// Why YouTube didn't do it.
fn why(e: &soranix_core::error::CoreError) -> String {
    use soranix_core::error::CoreError;
    match e {
        CoreError::Http(_) => "YouTube can't be reached right now.".into(),
        CoreError::Upstream(s) if s.ends_with("401") || s.ends_with("403") => OLD_LOGIN.into(),
        e => format!("{}.", e.to_string().trim_end_matches('.')),
    }
}
/// The text with its times as links.
fn markup(text: &str, dur: i64) -> String {
    let safe = |s: &str| glib::markup_escape_text(s).to_string();
    let (mut out, mut done) = (String::new(), 0);
    for (place, ms) in rules::times(text, dur) {
        out += &safe(&text[done..place.start]);
        out += &format!("<a href=\"{ms}\" title=\"\">{}</a>", &text[place.clone()]);
        done = place.end
    }
    out + &safe(&text[done..])
}
#[test]
fn texts_and_replies() {
    assert_eq!(
        markup("<3 at 1:05 & on", 200_000),
        "&lt;3 at <a href=\"65000\" title=\"\">1:05</a> &amp; on"
    );
    let r = |n: &str| replies(&json!({ "replies": n }));
    assert_eq!(
        [r("796"), r("1"), r("")],
        ["796 replies", "1 reply", "View replies"]
    );
    assert_eq!(r("2 replies"), "2 replies");
}

fn reply_page(page: &Value) -> Option<(&[Value], &str)> {
    let rows = page["items"].as_array()?.as_slice();
    Some((rows, page["nextToken"].as_str().unwrap_or("")))
}

#[test]
fn a_failed_reply_page_is_distinct_from_an_empty_thread() {
    assert_eq!(reply_page(&Value::Null), None);
    assert_eq!(reply_page(&json!({"items": [], "nextToken": ""})), Some((&[][..], "")));
    let page = json!({"items": [{"id": "reply"}], "nextToken": "later"});
    let (rows, next) = reply_page(&page).unwrap();
    assert_eq!(rows[0]["id"], "reply");
    assert_eq!(next, "later");
}

fn empty_message(items: &[Value], kept: &[&Value], data: &Value) -> Option<(&'static str, bool)> {
    let off = data["disabled"] == true;
    let more = data["nextToken"].as_str().is_some_and(|next| !next.is_empty());
    if !kept.is_empty() || (more && !off) {
        return None;
    }
    let text = match (items.is_empty(), off) {
        (_, true) => "Comments are turned off for this video.",
        (true, _) => "No comments on this video yet.",
        _ => "All comments were filtered out (turn Filter off to see them).",
    };
    Some((text, !off))
}

#[test]
fn a_filtered_comment_page_can_still_offer_more_comments() {
    let page = json!({"items": [{"text": "https://example.com"}], "nextToken": "later"});
    let items = page["items"].as_array().unwrap();
    let kept = rules::kept(items, true);
    assert!(kept.is_empty());
    assert_eq!(empty_message(items, &kept, &page), None);
    let mut last = page.clone();
    last["nextToken"] = json!("");
    assert!(empty_message(items, &kept, &last).is_some());
    let off = json!({"disabled": true, "nextToken": "later"});
    assert_eq!(
        empty_message(&[], &[], &off),
        Some(("Comments are turned off for this video.", false)),
    );
}

fn append_comment_page(data: &mut Value, mut page: Value) -> Option<Vec<Value>> {
    let new = std::mem::take(page.get_mut("items")?.as_array_mut()?);
    let old = data["items"].as_array().map_or(&[][..], Vec::as_slice);
    let fresh: Vec<Value> = new.into_iter()
        .filter(|n| old.iter().all(|o| o["id"] != n["id"]))
        .collect();
    let ids = fresh.iter().map(|v| v["id"].clone()).collect();
    data["nextToken"] = page["nextToken"].take();
    if let Some(items) = data["items"].as_array_mut() {
        items.extend(fresh)
    }
    Some(ids)
}

#[test]
fn a_repeated_final_comment_ends_paging_and_a_failed_request_keeps_the_cursor() {
    let item = json!({"id": "existing", "text": "A comment"});
    let mut data = json!({"items": [item], "nextToken": "more"});
    assert_eq!(append_comment_page(&mut data, Value::Null), None);
    assert_eq!(data["nextToken"], "more");

    let last = json!({"items": [item], "nextToken": ""});
    assert_eq!(append_comment_page(&mut data, last), Some(vec![]));
    assert_eq!(data["nextToken"], "");
    assert_eq!(data["items"], json!([item]));
}

impl Chat {
    fn tube_page_pending(&self) -> bool {
        self.tube_page_turn.get() == Some(self.asked.get())
    }

    fn start_tube_page(&self, data: &Value) -> Option<String> {
        if self.tube_page_pending() {
            return None;
        }
        let token = data["nextToken"].as_str().filter(|s| !s.is_empty())?;
        self.tube_page_turn.set(Some(self.asked.get()));
        Some(token.to_owned())
    }
}

#[test]
fn rebuilding_the_comments_list_cannot_request_the_pending_page_again() {
    let chat = Chat::default();
    let page = json!({"items": [], "nextToken": "later"});
    assert_eq!(chat.start_tube_page(&page).as_deref(), Some("later"));
    assert!(chat.tube_page_pending());
    assert_eq!(chat.start_tube_page(&page), None);
    chat.asked.set(1);
    assert!(!chat.tube_page_pending());
    assert_eq!(chat.start_tube_page(&page).as_deref(), Some("later"));
    chat.tube_page_turn.set(None);
    assert_eq!(chat.start_tube_page(&json!({"nextToken": ""})), None);
    assert_eq!(chat.start_tube_page(&page).as_deref(), Some("later"));
}

impl App {
    /// The song's comments, from the first one.
    pub(super) fn show_tube(self: &Rc<Self>) {
        let chat = &self.now.chat;
        let (Some(parts), Some(data)) = (chat.parts.get(), chat.data.borrow().clone()) else {
            return;
        };
        let tube = &parts.tube;
        let data = data.borrow();
        let items = data["items"].as_array().map_or(&[][..], Vec::as_slice);
        let kept = rules::kept(items, self.cfg.borrow().comments_filter);
        self.tube_channel();
        let next = data["nextToken"].as_str().unwrap_or("");
        // (they come some at a time: how many there are only YouTube knows)
        let total = match data["total"].as_str().unwrap_or("") {
            "" if next.is_empty() => format!("{} Comments", kept.len()),
            "" => "Comments".into(),
            total => total.into(),
        };
        tube.total.set_text(&total);
        if let Some((text, write)) = empty_message(items, &kept, &data) {
            return tube.say(text, write);
        }
        tube.clear();
        tube.head.show();
        // One's own come first.
        let (mine, others): (Vec<_>, Vec<_>) = kept.into_iter().partition(|v| v["mine"] == true);
        for v in mine.into_iter().chain(others) {
            tube.list
                .pack_start(&self.tube_row(v, false), false, false, 0)
        }
        if !next.is_empty() {
            let pending = chat.tube_page_pending();
            let label = if pending { "Loading..." } else { "More comments" };
            let more = small_press(label, Face::Silver, || {});
            more.set_sensitive(!pending);
            more.set_halign(gtk::Align::Center);
            let weak = Rc::downgrade(self);
            more.connect_clicked(move |b| {
                if let Some(a) = weak.upgrade() {
                    a.more_of_tube(b)
                }
            });
            tube.more.set(Some(&more));
            tube.list.pack_end(&more, false, false, 0)
        }
        tube.list.show_all()
    }
    /// What comes after a token of YouTube's; `then` only if it is still the same song.
    fn ask_tube(self: &Rc<Self>, token: String, then: impl FnOnce(&Rc<Self>, Value) + 'static) {
        let chat = &self.now.chat;
        let ctx = chat
            .data
            .borrow()
            .as_ref()
            .map(|d| d.borrow()["ctx"].clone());
        let (Some(ctx), asked) = (ctx, chat.asked.get()) else {
            return;
        };
        let (youtube, me) = yt_login::commenter(self.services.client.clone());
        let a = self.clone();
        self.services.task(
            async move { youtube.yt_comments_more(&ctx, &token, me.as_deref()).await },
            move |v| {
                if a.now.chat.asked.get() == asked {
                    then(&a, v)
                }
            },
        );
    }
    fn more_of_tube(self: &Rc<Self>, button: &gtk::Button) {
        let Some(data) = self.now.chat.data.borrow().clone() else {
            return;
        };
        let Some(token) = self.now.chat.start_tube_page(&data.borrow()) else {
            return;
        };
        button.set_sensitive(false);
        button.set_label("Loading...");
        self.ask_tube(token, move |a, v| {
            a.now.chat.tube_page_turn.set(None);
            let ids = append_comment_page(&mut data.borrow_mut(), v);
            if ids.is_none() {
                a.status("No more comments came. Try again in a moment.");
            }
            let Some(parts) = a.now.chat.parts.get() else {
                return;
            };
            // Filter may have replaced the button while this page was loading.
            let Some(b) = parts.tube.more.upgrade() else {
                return;
            };
            b.set_label("More comments");
            b.set_sensitive(true);
            let Some(ids) = ids else {
                return;
            };
            let data = data.borrow();
            let items = data["items"].as_array().map_or(&[][..], Vec::as_slice);
            let kept = rules::kept(items, a.cfg.borrow().comments_filter);
            if let Some((text, write)) = empty_message(items, &kept, &data) {
                return parts.tube.say(text, write);
            }
            for v in kept {
                if ids.contains(&v["id"]) {
                    let row = a.tube_row(v, false);
                    parts.tube.list.pack_start(&row, false, false, 0);
                    row.show_all()
                }
            }
            b.set_visible(!data["nextToken"].as_str().unwrap_or("").is_empty())
        })
    }
    fn tube_row(self: &Rc<Self>, v: &Value, reply: bool) -> gtk::Box {
        let word = |key: &str| v[key].as_str().unwrap_or("").trim();
        let row = gtk::Box::new(Horizontal, 9);
        row.pack_start(
            &self.face(word("user"), word("avatar"), if reply { 22 } else { 28 }),
            false,
            false,
            0,
        );
        let main = gtk::Box::new(Vertical, 2);
        row.pack_start(&main, true, true, 0);
        let meta = gtk::Box::new(Horizontal, 6);
        let user = label("yt-user", word("user"));
        user.set_ellipsize(EllipsizeMode::End);
        meta.pack_start(&user, false, true, 0);
        meta.pack_start(&label("yt-time", word("time")), false, false, 0);
        if !word("deleteAction").is_empty() {
            let gone = link("Delete");
            let (weak, at, v) = (Rc::downgrade(self), row.downgrade(), v.clone());
            gone.connect_clicked(move |b| {
                if let (Some(a), Some(row)) = (weak.upgrade(), at.upgrade()) {
                    a.tube_delete(b, &row, &v)
                }
            });
            meta.pack_end(&gone, false, false, 0)
        }
        main.pack_start(&meta, false, false, 0);
        let text = label("yt-text", "");
        text.set_markup(&markup(word("text"), self.chat_length()));
        text.set_line_wrap(true);
        text.set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
        // (as wide as the window lets it, not as its longest line would like)
        text.set_width_chars(1);
        text.set_max_width_chars(1);
        text.set_hexpand(true);
        text.set_selectable(true);
        text.set_track_visited_links(false);
        let weak = Rc::downgrade(self);
        text.connect_activate_link(move |_, ms| {
            if let (Some(a), Ok(ms)) = (weak.upgrade(), ms.parse()) {
                a.chat_jump(ms)
            }
            glib::Propagation::Stop
        });
        main.pack_start(&text, false, false, 0);
        let stats = gtk::Box::new(Horizontal, 12);
        if !word("id").is_empty() && (v["mine"] != true || !word("likes").is_empty()) {
            stats.pack_start(&self.tube_like(v), false, false, 0)
        }
        let token = word("replyToken").to_owned();
        if !reply && !token.is_empty() {
            let (name, more) = (replies(v), gtk::Box::new(Vertical, 8));
            more.set_widget_name("yt-replies");
            more.set_margin_top(6);
            more.set_no_show_all(true);
            let open = link(&format!("{name} ▾"));
            stats.pack_start(&open, false, false, 0);
            main.pack_start(&stats, false, false, 2);
            main.pack_start(&more, false, false, 0);
            let weak = Rc::downgrade(self);
            open.connect_clicked(move |b| {
                let shown = !more.is_visible();
                more.set_visible(shown);
                b.set_label(&format!("{name} {}", if shown { "▴" } else { "▾" }));
                if let (true, true, Some(a)) = (shown, more.children().is_empty(), weak.upgrade()) {
                    a.more_replies(&more, token.clone())
                }
            });
        } else if !stats.children().is_empty() {
            main.pack_start(&stats, false, false, 2)
        }
        row
    }
    // ---- what the user does there: YouTube shows it to everybody -------------------------------

    fn tube_answer(&self, text: &str) {
        if let Some(parts) = self.now.chat.parts.get() {
            parts.tube.answer(text)
        }
    }
    /// The song's comments, and what YouTube wants to hear again with every request.
    fn tube_data(&self) -> Option<(Data, Value)> {
        let data = self.now.chat.data.borrow().clone()?;
        let ctx = data.borrow()["ctx"].clone();
        Some((data, ctx))
    }
    fn tube_like(self: &Rc<Self>, v: &Value) -> gtk::Button {
        let b = plain_button(&likes(v), || {});
        b.set_widget_name("yt-like");
        let show = |b: &gtk::Button, v: &Value| {
            let on = v["liked"] == true;
            b.set_label(&likes(v));
            b.set_tooltip_text(Some(if on { "Unlike" } else { "Like" }));
            let style = b.style_context();
            if on {
                style.add_class("on")
            } else {
                style.remove_class("on")
            }
        };
        show(&b, v);
        let (weak, v) = (Rc::downgrade(self), Rc::new(RefCell::new(v.clone())));
        b.connect_clicked(move |b| {
            let Some(a) = weak.upgrade() else { return };
            let Some((data, ctx)) = a.tube_data() else {
                return;
            };
            if yt_login::name().is_none() {
                return a.tube_answer("Sign in to YouTube Music to like comments.");
            }
            let on = v.borrow()["liked"] != true;
            let key = if on { "likeAction" } else { "unlikeAction" };
            let action = v.borrow()[key].as_str().unwrap_or("").to_owned();
            if action.is_empty() {
                return a.tube_answer(OLD_LOGIN);
            }
            // (it shows at once, and goes back if YouTube says no)
            v.borrow_mut()["liked"] = json!(on);
            show(b, &v.borrow());
            b.set_sensitive(false);
            let (youtube, me) = yt_login::commenter(a.services.client.clone());
            let (b, v) = (b.clone(), v.clone());
            a.services.clone().task(
                async move { youtube.yt_like_comment(&action, &ctx, me.as_deref()).await },
                move |done| {
                    b.set_sensitive(true);
                    if let Err(e) = done {
                        v.borrow_mut()["liked"] = json!(!on);
                        show(&b, &v.borrow());
                        return a.tube_answer(&format!("Not liked: {}", why(&e)));
                    }
                    let id = v.borrow()["id"].clone();
                    let mut data = data.borrow_mut();
                    let mut all = data["items"].as_array_mut().into_iter().flatten();
                    if let Some(item) = all.find(|i| i["id"] == id) {
                        item["liked"] = json!(on)
                    }
                },
            )
        });
        b
    }
    fn tube_delete(self: &Rc<Self>, b: &gtk::Button, row: &gtk::Box, v: &Value) {
        let (Some((data, ctx)), Some(action)) = (self.tube_data(), v["deleteAction"].as_str())
        else {
            return;
        };
        if !self.confirm("Delete your comment from YouTube? It can't be brought back.") {
            return;
        }
        b.set_sensitive(false);
        b.set_label("Deleting...");
        let (youtube, me) = yt_login::commenter(self.services.client.clone());
        let (a, action, id) = (self.clone(), action.to_owned(), v["id"].clone());
        let (b, row) = (b.downgrade(), row.downgrade());
        self.services.task(
            // (every action on a comment goes the same way)
            async move { youtube.yt_like_comment(&action, &ctx, me.as_deref()).await },
            move |done| match done {
                Ok(_) => {
                    if let Some(items) = data.borrow_mut()["items"].as_array_mut() {
                        items.retain(|i| i["id"] != id)
                    }
                    if let Some(row) = row.upgrade() {
                        // SAFETY: nothing else holds on to the row.
                        unsafe { row.destroy() }
                    }
                    a.tube_answer("Your comment is deleted.")
                }
                Err(e) => {
                    if let Some(b) = b.upgrade() {
                        b.set_label("Delete");
                        b.set_sensitive(true)
                    }
                    a.tube_answer(&format!("Not deleted: {}", why(&e)))
                }
            },
        )
    }
    /// The channel's name, and whether the user follows it.
    fn tube_channel(&self) {
        let (Some(parts), Some((data, _))) = (self.now.chat.parts.get(), self.tube_data()) else {
            return;
        };
        let (tube, data) = (&parts.tube, data.borrow());
        let channel = &data["channel"];
        tube.channel
            .set_text(channel["name"].as_str().unwrap_or(""));
        let on = channel["subscribed"] == true;
        tube.subscribe
            .set_label(if on { "Subscribed" } else { "Subscribe" });
        tube.subscribe.set_visible(channel["id"].is_string());
        tube.subscribe.set_sensitive(true)
    }
    fn tube_subscribe(self: &Rc<Self>) {
        let (Some(parts), Some((data, ctx))) = (self.now.chat.parts.get(), self.tube_data()) else {
            return;
        };
        if yt_login::name().is_none() {
            return self.tube_answer("Sign in to YouTube Music to subscribe.");
        }
        let channel = data.borrow()["channel"].clone();
        let on = channel["subscribed"] != true;
        let name = channel["name"]
            .as_str()
            .unwrap_or("this channel")
            .to_owned();
        if !on && !self.confirm(&format!("Unsubscribe from {name}?")) {
            return;
        }
        parts.tube.subscribe.set_sensitive(false);
        let id = channel["id"].as_str().unwrap_or("").to_owned();
        let (youtube, me) = yt_login::commenter(self.services.client.clone());
        let a = self.clone();
        self.services.task(
            async move { youtube.yt_subscribe(&id, on, &ctx, me.as_deref()).await },
            move |done| {
                let text = match &done {
                    Ok(_) if on => format!("Subscribed to {name}."),
                    Ok(_) => format!("Unsubscribed from {name}."),
                    Err(e) => format!("That did not work: {}", why(e)),
                };
                if done.is_ok() {
                    data.borrow_mut()["channel"]["subscribed"] = json!(on)
                }
                a.tube_channel();
                a.tube_answer(&text)
            },
        )
    }
    fn post_to_tube(self: &Rc<Self>) {
        let chat = &self.now.chat;
        let (Some(parts), Some((data, ctx))) = (chat.parts.get(), self.tube_data()) else {
            return;
        };
        let Some(song) = chat.song.borrow().clone().filter(|t| t.service == YT) else {
            return;
        };
        let text = parts.tube.entry.text().trim().to_owned();
        if text.is_empty() || !parts.tube.entry.is_sensitive() {
            return;
        }
        if yt_login::name().is_none() {
            return self.tube_answer("Sign in to YouTube Music to post comments.");
        }
        parts.tube.writes(false);
        self.tube_answer("Posting to YouTube...");
        let (youtube, me) = yt_login::commenter(self.services.client.clone());
        let (a, id, said) = (self.clone(), song.id, text.clone());
        self.services.task(
            async move {
                youtube
                    .yt_post_comment(&id, &said, &ctx, me.as_deref())
                    .await
            },
            move |answer| {
                let Some(parts) = a.now.chat.parts.get() else {
                    return;
                };
                let tube = &parts.tube;
                tube.writes(true);
                let v = match answer {
                    Ok(v) => v,
                    Err(e) => return a.tube_answer(&format!("Not posted: {}", why(&e))),
                };
                tube.entry.set_text("");
                let or = |key: &str, other: String| match v[key].as_str().unwrap_or("") {
                    "" => other,
                    s => s.to_owned(),
                };
                let mine = json!({
                    "id": or("id", format!("mine {}", glib::monotonic_time())),
                    "user": or("user", yt_login::name().unwrap_or_else(|| "You".into())),
                    "avatar": v["avatar"], "deleteAction": v["deleteAction"],
                    "text": text, "time": "Just now", "mine": true,
                });
                if let Some(items) = data.borrow_mut()["items"].as_array_mut() {
                    items.insert(0, mine)
                }
                let here = a
                    .now
                    .chat
                    .data
                    .borrow()
                    .as_ref()
                    .is_some_and(|d| Rc::ptr_eq(d, &data));
                if here {
                    a.show_tube();
                    tube.entry.grab_focus()
                }
                a.tube_answer("Your comment is on YouTube.")
            },
        )
    }
    /// Another account, or none: what is liked and one's own is different now.
    pub(in super::super) fn forget_tube(self: &Rc<Self>) {
        let chat = &self.now.chat;
        chat.era.set(chat.era.get() + 1);
        chat.ready.borrow_mut().clear();
        if chat.song.borrow().as_ref().is_some_and(|t| t.service == YT) {
            chat.song.take();
            chat.asked.set(chat.asked.get() + 1);
            self.song_comments(true)
        }
    }
    /// Loads replies into their place, after the ones that are there.
    fn more_replies(self: &Rc<Self>, place: &gtk::Box, token: String) {
        let wait = says("Loading replies...");
        place.pack_start(&wait, false, false, 0);
        wait.show();
        let place = place.downgrade();
        self.ask_tube(token.clone(), move |a, v| {
            let Some(place) = place.upgrade() else { return };
            place.remove(&wait);
            let (rows, next, label) = match reply_page(&v) {
                Some((rows, next)) => (rows, next, "More replies"),
                None => (&[][..], token.as_str(), "Could not load (click to retry)"),
            };
            for v in rows {
                place.pack_start(&a.tube_row(v, true), false, false, 0)
            }
            if !next.is_empty() {
                let next = next.to_owned();
                let more = link(&popup::tr(a.language(), label));
                let (weak, at) = (Rc::downgrade(a), place.downgrade());
                more.connect_clicked(move |b| {
                    if let (Some(a), Some(place)) = (weak.upgrade(), at.upgrade()) {
                        place.remove(b);
                        a.more_replies(&place, next.clone())
                    }
                });
                place.pack_start(&more, false, false, 0)
            } else if rows.is_empty() && place.children().is_empty() {
                place.pack_start(&says("No replies found."), false, false, 0)
            }
            place.foreach(|w| w.show_all())
        })
    }
    /// Somebody's round picture; their first letter until it is there.
    fn face(self: &Rc<Self>, user: &str, address: &str, side: i32) -> gtk::DrawingArea {
        let area = gtk::DrawingArea::new();
        area.set_size_request(side, side);
        area.set_valign(gtk::Align::Start);
        area.set_margin_top(2);
        let letter = user.trim_start_matches('@').chars().next().unwrap_or('?');
        let letter = letter.to_uppercase().to_string();
        let picture: Rc<RefCell<Option<Pixbuf>>> = Default::default();
        let shown = picture.clone();
        area.connect_draw(move |_, c| {
            let half = f64::from(side) / 2.;
            c.arc(half, half, half, 0., std::f64::consts::TAU);
            if let Some(p) = &*shown.borrow() {
                c.clip();
                let by = f64::from(side) / f64::from(p.width().min(p.height()).max(1));
                c.scale(by, by);
                c.set_source_pixbuf(p, 0., 0.);
                let _ = c.paint();
            } else {
                c.set_source_rgb(0.149, 0.161, 0.239);
                let _ = c.fill();
                let letter = skin::Words::new(c, &letter, 12., true);
                c.set_source_rgb(0.667, 0.69, 0.8);
                letter.show(c, half - letter.width / 2., half + 4.5)
            }
            glib::Propagation::Stop
        });
        if address.starts_with("https://") {
            let (services, address, at) =
                (self.services.clone(), address.to_owned(), area.downgrade());
            self.services
                .task(async move { services.face(&address).await }, move |bytes| {
                    let found = bytes.and_then(|b| skin::decode(&b, 512));
                    if let (Some(area), true) = (at.upgrade(), found.is_some()) {
                        picture.replace(found);
                        area.queue_draw()
                    }
                })
        }
        area
    }
}
