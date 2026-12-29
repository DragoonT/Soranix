use super::*;
use gtk::gdk_pixbuf::Pixbuf;
use std::cell::OnceCell;

#[derive(Default)]
pub(super) struct Now {
    pub art: Cell<bool>,
    pub lyrics: Cell<bool>,
    video: Cell<bool>,
    /// The music video that plays for the song: its sound is heard instead of the song's.
    pub movie: RefCell<Option<String>>,
    serial: Cell<u64>,
    /// Counts the changes between the two.
    swaps: Cell<u64>,
    pub geometry: Cell<Option<(i32, i32, i32, i32)>>,
    pub comments: OnceCell<gtk::Window>,
    pub chat: comments::Chat,
    pub buttons: OnceCell<Vec<gtk::Button>>,
    pub picture: RefCell<Option<Pixbuf>>,
    /// The same picture as it came, for the system and the local API.
    pub raw: RefCell<Option<Vec<u8>>>,
    /// Which song it was asked for, and whether the answer is there.
    pub cover_of: RefCell<(String, bool)>,
    frame: RefCell<Option<Pixbuf>>,
    player: RefCell<Option<gst::Element>>,
    video_runs: Cell<bool>,
}
/// Soon, when the last parts of what was closed are gone too.
pub(super) fn memory_back() {
    #[cfg(windows)]
    glib::timeout_add_local_once(Duration::from_millis(1500), || {
        // (away from the windows, which would wait for it)
        std::thread::spawn(win::give_back_memory);
    });
}
impl Now {
    pub fn stop_video(&self) {
        self.serial.set(self.serial.get() + 1);
        self.video_runs.set(false);
        if let Some(p) = self.player.take() {
            let _ = p.set_state(State::Null);
            memory_back()
        }
        self.frame.take();
    }
    pub fn cancel_swap(&self) {
        self.swaps.set(self.swaps.get() + 1);
    }
    pub fn media(&self) -> bool {
        self.art.get() || self.video.get()
    }
}
impl App {
    pub(super) fn build_now(self: &Rc<Self>, f: &gtk::Fixed) {
        let n = &self.now;
        n.geometry.set(self.cfg.borrow().comments_geometry);
        n.art.set(!self.cfg.borrow().hide_art);
        n.lyrics.set(!self.cfg.borrow().hide_lyrics);
        if !n.media() && !n.lyrics.get() {
            n.art.set(true);
            n.lyrics.set(true)
        }
        let weak = Rc::downgrade(self);
        self.cover.connect_draw(move |area, c| {
            c.set_source_rgb(0., 0., 0.);
            let _ = c.paint();
            if let Some(a) = weak.upgrade() {
                // (the cover until the video is there, or for a song without one)
                let frame = a.now.frame.borrow();
                let picture = a.now.picture.borrow();
                let frame = frame.as_ref().filter(|_| a.now.video.get());
                if let Some(img) = frame.or(picture.as_ref()) {
                    let (w, h) = (
                        area.allocated_width() as f64,
                        area.allocated_height() as f64,
                    );
                    let scale = (w / img.width() as f64).min(h / img.height() as f64);
                    c.translate(
                        (w - scale * img.width() as f64) / 2.,
                        (h - scale * img.height() as f64) / 2.,
                    );
                    c.scale(scale, scale);
                    c.set_source_pixbuf(img, 0., 0.);
                    let _ = c.paint();
                }
            }
            glib::Propagation::Stop
        });
        put(f, &self.cover, 6, 60, 468, 204);
        let weak = Rc::downgrade(self);
        self.cover.connect_map(move |_| {
            if let Some(a) = weak.upgrade() {
                a.run_video();
            }
        });
        let weak = Rc::downgrade(self);
        self.windows[6].connect_window_state_event(move |_, event| {
            if event.changed_mask().contains(gtk::gdk::WindowState::ICONIFIED) {
                if let Some(a) = weak.upgrade() {
                    a.run_video();
                }
            }
            glib::Propagation::Proceed
        });
        let mut buttons = vec![];
        for (i, label) in ["Cover art", "Lyrics", "Video", "Comments"]
            .iter()
            .enumerate()
        {
            let a = self.clone();
            let b = button(label, move || {
                let n = &a.now;
                match i {
                    0 => {
                        n.art.set(!n.art.get());
                        if n.art.get() && n.video.replace(false) {
                            a.right_version()
                        }
                    }
                    1 => n.lyrics.set(!n.lyrics.get()),
                    2 => {
                        n.video.set(!n.video.get());
                        n.art.set(!n.video.get());
                        a.right_version()
                    }
                    _ => {
                        if let Some(w) = n.comments.get().filter(|w| w.is_visible()) {
                            w.hide()
                        } else {
                            a.comments(false)
                        }
                    }
                }
                if !n.media() && !n.lyrics.get() {
                    n.art.set(true);
                    n.lyrics.set(true);
                    a.windows[6].hide();
                }
                a.sync_now();
            });
            b.set_widget_name("now-switch");
            // (`resize_panel` knows them by these places, and gives them the width they need)
            put(f, &b, 6 + i as i32 * 85, 30, 80, 25);
            buttons.push(b);
        }
        let _ = n.buttons.set(buttons);
        let weak = Rc::downgrade(self);
        let on_show = weak.clone();
        self.windows[6].connect_show(move |_| {
            if let Some(a) = on_show.upgrade() {
                a.right_version()
            }
        });
        self.windows[6].connect_hide(move |_| {
            if let Some(a) = weak.upgrade() {
                a.right_version()
            }
        });
    }
    pub(super) fn sync_now(self: &Rc<Self>) {
        let n = &self.now;
        let svc = self.svc();
        if svc != YT && n.video.replace(false) {
            n.art.set(true);
            self.right_version()
        }
        if let Some(bs) = n.buttons.get() {
            for ((b, text), on) in bs
                .iter()
                .zip(["Cover art", "Lyrics", "Video", "Comments"])
                .zip([
                    n.art.get(),
                    n.lyrics.get(),
                    n.video.get(),
                    n.comments.get().is_some_and(|w| w.is_visible()),
                ])
            {
                b.set_tooltip_text(Some(text));
                b.queue_draw();
                b.set_widget_name(if on { "now-lit" } else { "now-switch" });
            }
        }
        self.reflow_now();
    }
    pub(super) fn reflow_now(&self) {
        if self.rolls.borrow().contains_key(&6) {
            return;
        }
        let v = &self.views[6];
        self.resize_panel(6, v.width_request(), v.height_request());
        self.cover.queue_draw();
    }
    fn shows_video(&self) -> bool {
        self.now.video.get() && self.windows[6].is_visible()
    }
    /// Is the video to be played instead of the song? Also while everything is minimized.
    pub(super) fn wants_video(&self) -> bool {
        let parked = self.group.visible.borrow();
        let open = parked.as_ref().and_then(|w| w.get(6).copied());
        self.now.video.get() && open.unwrap_or_else(|| self.windows[6].is_visible())
    }
    /// The video can't be had. Its song goes on.
    pub(super) fn video_error(self: &Rc<Self>) {
        self.now.video.set(false);
        self.now.art.set(true);
        let played = self.now.movie.borrow().is_some();
        self.right_version();
        self.sync_now();
        self.status(if played {
            "The video can't be played. Going on with the song."
        } else {
            "No video for this one."
        });
    }
    /// Plays the music video of a YouTube Music song while Now Playing shows it, and the song
    /// itself again when it doesn't, from the same place on. Either way it is the same song.
    pub(super) fn right_version(self: &Rc<Self>) {
        self.now.stop_video();
        self.cover.queue_draw();
        let (serial, id) = (self.now.serial.get(), self.play_id.get());
        let movie = self.now.movie.borrow().clone();
        let (t, idle) = {
            let p = self.p.borrow();
            (p.queue.current().cloned(), p.a.state == State::Null)
        };
        let Some(t) = t.filter(|_| !idle && self.yt_recovery.get().is_none()) else {
            // (what is on its way, or started later, looks for itself)
            return;
        };
        if t.exact_video {
            let movie = self.wants_video().then_some(t.id);
            self.now.movie.replace(movie.clone());
            if let Some(movie) = movie.filter(|_| self.shows_video()) {
                self.start_picture(movie);
            }
            return;
        }
        let a = self.clone();
        match (self.wants_video(), movie) {
            (true, _) if t.service != YT => self.video_error(),
            (true, Some(movie)) => {
                if self.shows_video() {
                    self.start_picture(movie)
                }
            }
            (true, None) => {
                self.flash("LOOKING FOR THE MUSIC VIDEO...", 2000);
                self.services
                    .task(async move { ytm::movie_sound(&t).await }, move |found| {
                        if a.now.serial.get() != serial || a.play_id.get() != id || a.yt_recovery.get().is_some() {
                            return;
                        }
                        let Some((movie, url)) = found else {
                            a.flash("NO MUSIC VIDEO FOUND FOR THIS SONG", 2500);
                            return;
                        };
                        let own = a.p.borrow().queue.current().is_some_and(|t| t.id == movie);
                        a.now.movie.replace(Some(movie.clone()));
                        // (a video that has no song plays already)
                        if !own {
                            a.swap_sound(url)
                        }
                        if a.shows_video() {
                            a.start_picture(movie)
                        }
                    });
            }
            (false, Some(movie)) => {
                let kept = self.kept_song(&t);
                self.services.task(
                    async move {
                        if let Some((t, file)) = kept {
                            return (t, Some(file));
                        }
                        let mut t = t;
                        let uri = ytm::play(&mut t).await;
                        (t, uri)
                    },
                    move |(mut t, uri)| {
                        if a.now.serial.get() != serial || a.play_id.get() != id || a.yt_recovery.get().is_some() {
                            return;
                        }
                        // (no answer: the video's sound goes on)
                        let Some(url) = uri else { return };
                        a.now.movie.take();
                        if t.id == movie {
                            return;
                        }
                        a.now_plays(&t);
                        a.swap_sound(url.clone());
                        t.uri = url;
                        a.keep_songs(&t)
                    },
                );
            }
            (false, None) => {}
        }
    }
    /// A video in the list gave way to its song.
    pub(super) fn now_plays(self: &Rc<Self>, t: &Track) {
        {
            let mut p = self.p.borrow_mut();
            match p.queue.current_mut() {
                Some(now) if now.id != t.id => *now = t.clone(),
                _ => return,
            }
        }
        self.refresh_queue();
        if self.windows[6].is_visible() || self.lyrics_on_top() {
            self.update_song(t);
        }
    }
    /// Another sound for the song that plays, from the same place on.
    fn swap_sound(self: &Rc<Self>, uri: url::Url) {
        let n = self.now.swaps.get() + 1;
        self.now.swaps.set(n);
        let id = self.play_id.get();
        let to = {
            let mut p = self.p.borrow_mut();
            let (to, len) = p.time();
            if p.a.load_at(uri.as_str(), to, len).is_err() {
                drop(p);
                self.song_failed("Cannot start playback.");
                return;
            }
            (p.kbps, p.khz) = (0, 0);
            to
        };
        self.from_disk.set(uri.scheme() == "file");
        self.update_timer();
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(15), move || {
            let Some(a) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if a.play_id.get() != id
                || a.now.swaps.get() != n
                || a.yt_recovery.get().is_some()
                || a.p.borrow().a.state == State::Null
            {
                return glib::ControlFlow::Break;
            }
            if a.p.borrow().a.arrived(to) {
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }
    /// The picture of the video that plays.
    fn start_picture(self: &Rc<Self>, id: String) {
        let serial = self.now.serial.get();
        let a = self.clone();
        const FORMAT: &str = concat!(
            "bestvideo[height<=480][protocol=https][vcodec^=vp9]/",
            "bestvideo[height<=480][protocol=https]/best[height<=480][protocol=https]"
        );
        self.services.task(
            async move {
                match ytm::video(&id).await {
                    Some(url) => Some(url),
                    None => ytm::resolve_format(&catalog::track(YT, &id)?, FORMAT).await,
                }
            },
            move |uri| {
                a.attach_video(serial, uri);
            },
        );
    }
    fn attach_video(self: &Rc<Self>, serial: u64, uri: Option<url::Url>) {
        let a = self;
        if a.now.serial.get() != serial {
            return;
        }
        let Some(uri) = uri else {
            a.video_error();
            return;
        };
        let Ok(player) = gst::ElementFactory::make("playbin").build() else {
            a.video_error();
            return;
        };
        let Ok(sink) = gst::ElementFactory::make("appsink").build() else {
            a.video_error();
            return;
        };
        sink.set_property(
            "caps",
            gst::Caps::builder("video/x-raw")
                .field("format", "RGB")
                .build(),
        );
        sink.set_property("max-buffers", 1u32);
        sink.set_property("drop", true);
        player.set_property_from_str("flags", "video");
        player.set_property("video-sink", &sink);
        player.set_property("uri", uri.as_str());
        a.now.player.replace(Some(player.clone()));
        if player.set_state(State::Paused).is_err() {
            a.video_error();
            return;
        }
        a.run_video();
    }
    fn video_seen(&self) -> bool {
        self.yt_recovery.get().is_none()
            && self.on_show(6) && self.cover.is_mapped() && self.p.borrow().state() == State::Playing
    }
    pub(super) fn run_video(self: &Rc<Self>) {
        let Some(player) = self.now.player.borrow().clone() else { return };
        if !self.video_seen() || self.now.video_runs.replace(true) {
            return;
        }
        let serial = self.now.serial.get();
        let sink = player.property::<gst::Element>("video-sink");
        let Some(bus) = player.bus() else {
            self.now.video_runs.set(false);
            return;
        };
        let weak = Rc::downgrade(self);
        let mut ticks = 0u32;
        let (mut synced, mut ended) = (false, false);
        let mut last_frame = None;
        glib::timeout_add_local(Duration::from_millis(40), move || {
            let Some(a) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if serial != a.now.serial.get() {
                return glib::ControlFlow::Break;
            }
            if !a.video_seen() {
                let _ = player.set_state(State::Paused);
                a.now.video_runs.set(false);
                return glib::ControlFlow::Break;
            }
            while let Some(msg) = bus.pop() {
                match msg.view() {
                    gst::MessageView::Error(err) => {
                        eprintln!("GStreamer video error: {}", err.error());
                        a.video_error();
                        return glib::ControlFlow::Break;
                    }
                    // (the picture may end a little before the sound)
                    gst::MessageView::Eos(_) => ended = true,
                    _ => {}
                }
            }
            ticks = ticks.wrapping_add(1);
            if player.current_state() < State::Paused {
                if ticks > 500 {
                    a.video_error();
                    return glib::ControlFlow::Break;
                }
                return glib::ControlFlow::Continue;
            }
            let pos = a.p.borrow().time().0;
            if !synced || ticks % 15 == 0 {
                let video = player
                    .query_position::<gst::ClockTime>()
                    .map_or(0, |t| t.nseconds());
                let off = pos.abs_diff(video) > 550_000_000;
                if off && !(ended && pos > video) {
                    ended = false;
                    let _ = player.seek_simple(
                        gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
                        gst::ClockTime::from_nseconds(pos),
                    );
                }
                synced = true;
            }
            if player.current_state() != State::Playing {
                let _ = player.set_state(State::Playing);
            }
            if let Some(sample) = sink.property::<Option<gst::Sample>>("last-sample") {
                let pts = sample.buffer().and_then(|b| b.pts());
                if pts.is_some() && pts == last_frame {
                    return glib::ControlFlow::Continue;
                }
                last_frame = pts;
                if let Some(image) = video_frame(&sample) {
                    a.now.frame.replace(Some(image));
                    a.cover.queue_draw();
                }
            }
            glib::ControlFlow::Continue
        });
    }
}
fn video_frame(sample: &gst::Sample) -> Option<Pixbuf> {
    let caps = sample.caps()?.structure(0)?;
    let w = caps.get::<i32>("width").ok()?;
    let h = caps.get::<i32>("height").ok()?;
    if !(1..=4096).contains(&w) || !(1..=2160).contains(&h) {
        return None;
    }
    let stride = (w * 3 + 3) & !3;
    let data = sample.buffer()?.map_readable().ok()?;
    let bytes = data.as_slice().get(..(stride * h) as usize)?.to_vec();
    Some(Pixbuf::from_mut_slice(
        bytes,
        gtk::gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        w,
        h,
        stride,
    ))
}

#[test]
fn video_rejects_truncated_frames_and_respects_row_padding() {
    gst::init().unwrap();
    let caps = gst::Caps::builder("video/x-raw")
        .field("format", "RGB")
        .field("width", 3i32)
        .field("height", 2i32)
        .build();
    let make = |size| {
        let buf = gst::Buffer::with_size(size).unwrap();
        gst::Sample::builder().caps(&caps).buffer(&buf).build()
    };
    assert!(video_frame(&make(18)).is_none());
    let image = video_frame(&make(24)).unwrap();
    assert_eq!(
        (image.width(), image.height(), image.rowstride()),
        (3, 2, 12)
    );
}
