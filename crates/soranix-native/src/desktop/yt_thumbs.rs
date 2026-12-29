//! Thumbs up and down for YouTube Music, and putting songs into the user's own playlists there.
//! Everything here is sent as the user, so without a sign-in nothing is sent at all.
use super::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;
type Result<T> = std::result::Result<T, &'static str>;

const SIGN_IN_FIRST: &str = "Sign in to YouTube Music first";
/// A thumb is remembered this long: it can be changed on the website too.
const GOOD_FOR: Duration = Duration::from_secs(600);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thumb {
    Up,
    Down,
    None,
}
impl Thumb {
    fn op(self) -> &'static str {
        match self {
            Thumb::Up => "like/like",
            Thumb::Down => "like/dislike",
            Thumb::None => "like/removelike",
        }
    }
    /// The words in a menu, for a thumb that is (not) given yet.
    fn label(self, given: bool) -> &'static str {
        match (self, given) {
            (Thumb::Up, false) => "Add to Liked songs",
            (Thumb::Up, true) => "Remove from Liked songs",
            (_, false) => "Thumbs down",
            (_, true) => "Remove thumbs down",
        }
    }
    fn said(self) -> &'static str {
        match self {
            Thumb::Up => "Thumbs up: saved to Liked Music",
            Thumb::Down => "Thumbs down: YouTube Music plays less like it",
            Thumb::None => "Thumb removed",
        }
    }
}
/// The thumbs that are known, and since when.
static KNOWN: Mutex<Option<HashMap<String, (Thumb, Instant)>>> = Mutex::new(None);

fn known(id: &str) -> Option<Thumb> {
    let all = KNOWN.lock().unwrap();
    let (thumb, since) = all.as_ref()?.get(id)?;
    (since.elapsed() < GOOD_FOR).then_some(*thumb)
}
fn learn(id: &str, thumb: Thumb, asked: Instant) -> Thumb {
    let mut all = KNOWN.lock().unwrap();
    let all = all.get_or_insert_with(HashMap::new);
    all.retain(|_, (_, since)| since.elapsed() < GOOD_FOR);
    let now = Instant::now();
    let rating = all.entry(id.into()).or_insert((thumb, now));
    if rating.1 <= asked {
        *rating = (thumb, now);
    }
    rating.0
}
/// Somebody else may be signed in now.
pub fn forget() {
    KNOWN.lock().unwrap().take();
}
pub(super) async fn send(op: &str, body: Value) -> Result<Value> {
    let answer = yt_login::ask(op, &ytm::as_web(body)).await;
    answer.unwrap_or(Err(SIGN_IN_FIRST))
}
async fn rate(ids: &[String], thumb: Thumb) -> Result<()> {
    for id in ids {
        send(thumb.op(), json!({"target": {"videoId": id}})).await?;
        learn(id, thumb, Instant::now());
    }
    Ok(())
}
/// The user's thumb on a song.
async fn of(id: &str) -> Result<Thumb> {
    if let Some(thumb) = known(id) {
        return Ok(thumb);
    }
    let asked = Instant::now();
    let v = send("next", json!({"videoId": id})).await?;
    // (one that was given while the answer was on its way counts)
    Ok(learn(id, ytm::thumb_in(&v, id), asked))
}
/// Puts songs at the end of a playlist. One that is there already isn't added again.
async fn add(list: &str, ids: &[String]) -> Result<()> {
    let own = list.strip_prefix("VL").unwrap_or(list);
    let actions: Vec<Value> = ids
        .iter()
        .map(|id| json!({"action": "ACTION_ADD_VIDEO", "addedVideoId": id, "dedupeOption": "DEDUPE_OPTION_SKIP"}))
        .collect();
    let v = send("browse/edit_playlist", json!({"playlistId": own, "actions": actions})).await?;
    if v["status"] != "STATUS_SUCCEEDED" {
        return Err("YouTube Music did not add them");
    }
    ytm::forget_list(list);
    Ok(())
}
fn ids_of(songs: &[Track]) -> Vec<String> {
    songs.iter().map(|t| t.id.clone()).collect()
}
/// The two buttons beside the song's name in Now Playing.
#[derive(Default)]
pub(super) struct Thumbs {
    buttons: RefCell<Vec<gtk::Button>>,
    pub shown: Cell<bool>,
    /// The song they stand for, and the one that was asked about last.
    song: RefCell<String>,
    asked: RefCell<String>,
}
impl App {
    /// Thumbs up and down for these songs, and adding them to a playlist. Only when signed in.
    pub(super) fn thumb_items(self: &Rc<Self>, items: &mut ui::Actions, songs: &[Track]) {
        if yt_login::name().is_none() || songs.is_empty() {
            return;
        }
        let liked = self.svc() == YT && self.lib.opened().is_some_and(|t| t.id == ytm::LIKED);
        let ids = ids_of(songs);
        let given = move |id: &String| known(id).or(liked.then_some(Thumb::Up));
        for thumb in [Thumb::Up, Thumb::Down] {
            let on = ids.iter().all(|id| given(id) == Some(thumb));
            let (a, ids) = (self.clone(), ids.clone());
            items.push((
                thumb.label(on).into(),
                Box::new(move || a.give_thumb(ids.clone(), if on { Thumb::None } else { thumb })),
            ))
        }
        let (a, songs) = (self.clone(), ids.clone());
        items.push((
            "Add to YouTube Music playlist…".into(),
            Box::new(move || a.pick_yt_playlist(songs.clone())),
        ));
    }
    fn give_thumb(self: &Rc<Self>, ids: Vec<String>, thumb: Thumb) {
        let a = self.clone();
        self.services.task(async move { rate(&ids, thumb).await }, move |done| {
            match done {
                Ok(()) => a.say(&popup::tr(a.language(), thumb.said()), 2000),
                Err(e) => a.status(e),
            }
            a.show_thumbs();
            let liked = a.svc() == YT && a.lib.opened().is_some_and(|t| t.id == ytm::LIKED);
            if done.is_ok() && liked {
                a.refresh()
            }
        })
    }
    fn pick_yt_playlist(self: &Rc<Self>, songs: Vec<String>) {
        let a = self.clone();
        self.services.task(ytm::library(ytm::PLAYLISTS), move |lists| {
            let lists = match lists {
                Ok(lists) if lists.is_empty() => return a.status("No editable lists available"),
                Ok(lists) => lists,
                Err(e) => return a.status(e),
            };
            let mut items: ui::Actions = vec![];
            for list in lists {
                let (a, songs) = (a.clone(), songs.clone());
                // (a tab would make a menu of its own)
                let name = list.title.replace('\t', " ");
                items.push((name, Box::new(move || a.add_to_yt(&list, songs.clone()))))
            }
            ui::menu(items)
        })
    }
    fn add_to_yt(self: &Rc<Self>, list: &Track, songs: Vec<String>) {
        let (a, id, name) = (self.clone(), list.id.clone(), list.title.clone());
        let to = id.clone();
        self.services.task(async move { add(&to, &songs).await }, move |done| match done {
            Ok(()) => {
                if a.svc() == YT && a.lib.opened().is_some_and(|t| t.id == id) {
                    a.refresh()
                }
                a.status(&format!("Added to {name}"))
            }
            Err(e) => a.status(e),
        })
    }
    pub(super) fn build_thumbs(self: &Rc<Self>, f: &gtk::Fixed) {
        for (i, thumb) in [Thumb::Up, Thumb::Down].into_iter().enumerate() {
            let a = Rc::downgrade(self);
            let b = ui::plain_button("", move || {
                let Some(a) = a.upgrade() else { return };
                let id = a.thumbs.song.borrow().clone();
                if !id.is_empty() {
                    let now = known(&id) == Some(thumb);
                    a.give_thumb(vec![id], if now { Thumb::None } else { thumb })
                }
            });
            let a = Rc::downgrade(self);
            b.connect_draw(move |b, c| {
                if let Some(a) = a.upgrade() {
                    let lit = known(&a.thumbs.song.borrow()) == Some(thumb);
                    draw(&a.p.borrow(), b, c, lit, thumb == Thumb::Down)
                }
                glib::Propagation::Stop
            });
            // (`resize_panel` knows them by this place)
            ui::put(f, &b, 400 + 30 * i as i32, 270, 26, 22);
            self.thumbs.buttons.borrow_mut().push(b);
        }
    }
    /// The thumbs of the song that plays. Asked for only while Now Playing is open.
    pub(super) fn show_thumbs(self: &Rc<Self>) {
        let now = self.p.borrow().queue.current().cloned();
        let now = now.filter(|t| t.service == YT && t.kind == "track" && yt_login::name().is_some());
        let id = now.map(|t| t.id).unwrap_or_default();
        self.thumbs.song.replace(id.clone());
        if self.thumbs.shown.replace(!id.is_empty()) == id.is_empty() {
            self.reflow_now()
        }
        for (b, thumb) in self.thumbs.buttons.borrow().iter().zip([Thumb::Up, Thumb::Down]) {
            let text = thumb.label(known(&id) == Some(thumb));
            b.set_tooltip_text(Some(&popup::tr(self.language(), text)));
            b.queue_draw()
        }
        if id.is_empty() || known(&id).is_some() || *self.thumbs.asked.borrow() == id {
            return;
        }
        self.thumbs.asked.replace(id.clone());
        // (a moment later: songs that are skipped aren't asked about)
        let a = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            let Some(a) = a.upgrade() else { return };
            if *a.thumbs.song.borrow() != id || !a.windows[6].is_visible() {
                let still_asked = *a.thumbs.asked.borrow() == id;
                if still_asked {
                    a.thumbs.asked.take();
                }
                return;
            }
            let (then, asked) = (a.clone(), id.clone());
            a.services.task(async move { of(&asked).await }, move |found| {
                if found.is_ok() && *then.thumbs.song.borrow() == id {
                    then.show_thumbs()
                }
            })
        });
    }
}
/// A button with a hand on it, upside down for "down".
fn draw(p: &Player, b: &gtk::Button, c: &gtk::cairo::Context, lit: bool, down: bool) {
    let (w, h) = (b.allocated_width(), b.allocated_height());
    let flags = b.state_flags();
    let held = flags.contains(gtk::StateFlags::ACTIVE);
    let over = flags.contains(gtk::StateFlags::PRELIGHT);
    let ink = skin::paint::button(p, c, (w, h), [held, lit, over]);
    let [r, g, bl] = if lit { [0x5f, 0xd0, 0x3a] } else { ink };
    c.set_source_rgb(r as f64 / 255., g as f64 / 255., bl as f64 / 255.);
    c.translate(((w - 12) / 2) as f64, ((h - 12) / 2) as f64);
    if down {
        c.translate(0., 12.);
        c.scale(1., -1.)
    }
    // The sleeve, then the hand with its thumb.
    c.rectangle(0., 5., 3., 7.);
    for (i, (x, y)) in [(4., 5.), (7., 0.), (9., 1.), (8., 5.), (12., 5.), (11., 12.), (4., 12.)]
        .into_iter()
        .enumerate()
    {
        if i == 0 {
            c.move_to(x, y)
        } else {
            c.line_to(x, y)
        }
    }
    c.close_path();
    let _ = c.fill();
}

/// The real requests, against a pretend YouTube Music.
#[tokio::test]
async fn thumbs_and_playlists_are_sent_only_when_signed_in() {
    let (at, heard) = yt_login::pretend_server();
    let ids = ["song1".to_string()];
    yt_login::pretend(&at, false);
    assert_eq!(rate(&ids, Thumb::Up).await, Err(SIGN_IN_FIRST));
    assert_eq!(of("song1").await, Err(SIGN_IN_FIRST));
    assert_eq!(add("VLPL1", &ids).await, Err(SIGN_IN_FIRST));
    assert!(heard.lock().unwrap().is_empty(), "signed out, nothing is sent");

    yt_login::pretend(&at, true);
    // What the account has already is asked once.
    assert_eq!(of("song1").await, Ok(Thumb::Down));
    assert_eq!(of("song1").await, Ok(Thumb::Down));
    let before_rating = Instant::now();
    for thumb in [Thumb::Up, Thumb::Down, Thumb::None] {
        rate(&ids, thumb).await.unwrap();
        assert_eq!(known("song1"), Some(thumb));
    }
    assert_eq!(learn("song1", Thumb::Down, before_rating), Thumb::None);
    assert_eq!(known("song1"), Some(Thumb::None));
    add("VLPL1", &ids).await.unwrap();
    assert!(add("VLnotmine", &ids).await.is_err());
    make_list::youtube_gets_a_whole_playlist().await;
    yt_login::pretend(&at, false);
    let heard = heard.lock().unwrap();
    let ops: Vec<_> = heard.iter().map(|(op, _)| op.as_str()).collect();
    let edit = "browse/edit_playlist";
    assert_eq!(ops, ["next", "like/like", "like/dislike", "like/removelike", edit, edit,
        "playlist/create", "playlist/create", "upload", "upload", edit]);
    assert_eq!((&heard[6].1["title"], &heard[6].1["description"], &heard[6].1["privacyStatus"]),
        (&json!("Mine 3"), &json!("Hi"), &json!("PUBLIC")));
    let (_, v) = &heard[10];
    assert_eq!(v["playlistId"], "PLnew");
    assert_eq!(v["actions"][0]["addedCustomThumbnail"]["playlistScottyEncryptedBlobId"], "blob");
    assert!(heard[1..4].iter().all(|(_, v)| v["target"]["videoId"] == "song1"));
    let (_, v) = &heard[4];
    assert_eq!((&v["playlistId"], &v["actions"][0]["addedVideoId"]), (&json!("PL1"), &json!("song1")));
}
