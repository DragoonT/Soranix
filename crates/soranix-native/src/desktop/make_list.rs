//! "+" in the library: a new playlist on Spotify, YouTube Music or SoundCloud, with its picture
//! and a text about it.
use super::*;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};

/// What the new playlist is like.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct NewList {
    pub name: String,
    pub about: String,
    pub public: bool,
    /// A square JPEG.
    pub picture: Option<Vec<u8>>,
}
/// How wide the picture is that is sent, and how wide it is in the window.
const SIDE: u32 = 640;
const SHOWN: i32 = 150;
/// Spotify takes 256 KB, written as letters: a third more than the picture itself.
const MOST: usize = 190_000;

/// The middle of a picture as a square JPEG that every service takes, and as it is shown.
fn square(file: &Path) -> Result<(Vec<u8>, Vec<u8>), &'static str> {
    use image::{imageops::FilterType, DynamicImage, ImageDecoder, ImageReader};
    const BAD: &str = "Soranix can't read this picture. Use a JPG, PNG or BMP file.";
    let small = std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= 50_000_000);
    if !small {
        return Err(BAD);
    }
    let reader = ImageReader::open(file).and_then(|r| r.with_guessed_format()).map_err(|_| BAD)?;
    let mut decoder = reader.into_decoder().map_err(|_| BAD)?;
    // (a phone's picture may lie on its side, and says so)
    let turned = decoder.orientation().ok();
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| BAD)?;
    if let Some(turned) = turned {
        picture.apply_orientation(turned)
    }
    let (w, h) = (picture.width(), picture.height());
    let side = w.min(h);
    let picture = picture.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    let see_through = picture.resize_exact(SIDE, SIDE, FilterType::Lanczos3).to_rgba8();
    // (what one can see through would be anything: it becomes black)
    let mut flat = image::RgbImage::new(SIDE, SIDE);
    for (to, from) in flat.pixels_mut().zip(see_through.pixels()) {
        let a = u32::from(from[3]);
        to.0 = [0, 1, 2].map(|i| (u32::from(from[i]) * a / 255) as u8)
    }
    let jpeg = [92, 85, 75, 60, 40].into_iter().find_map(|quality| {
        let mut out = vec![];
        let ok = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&flat);
        (ok.is_ok() && out.len() <= MOST).then_some(out)
    });
    let shown = image::imageops::resize(&flat, SHOWN as u32, SHOWN as u32, FilterType::Triangle);
    Ok((jpeg.ok_or(BAD)?, shown.into_raw()))
}

/// Makes it. False: it is there, but without its picture.
async fn on_youtube(list: &NewList) -> Result<bool, &'static str> {
    // (YouTube takes neither of these two in a name or a text)
    let clean = |s: &str| s.replace(['<', '>'], "");
    let v = yt_thumbs::send("playlist/create", json!({
        "title": clean(&list.name),
        "description": clean(&list.about),
        "privacyStatus": if list.public { "PUBLIC" } else { "PRIVATE" },
    }))
    .await?;
    let id = v["playlistId"].as_str().filter(|id| !id.is_empty());
    let id = id.ok_or("YouTube Music did not make the playlist")?;
    let Some(picture) = &list.picture else { return Ok(true) };
    let Ok(name) = yt_login::upload_picture(picture).await else { return Ok(false) };
    let image = json!({
        "imageKey": {"type": "PLAYLIST_IMAGE_TYPE_CUSTOM_THUMBNAIL", "name": "studio_square_thumbnail"},
        "playlistScottyEncryptedBlobId": name,
    });
    let actions = json!([{"action": "ACTION_SET_CUSTOM_THUMBNAIL", "addedCustomThumbnail": image}]);
    let v = yt_thumbs::send("browse/edit_playlist", json!({"playlistId": id, "actions": actions})).await;
    Ok(v.is_ok_and(|v| v["status"] == "STATUS_SUCCEEDED"))
}
/// The same for SoundCloud, as `newPlaylist` takes it.
fn for_soundcloud(list: &NewList) -> Vec<Value> {
    let mut more = json!({
        "description": list.about,
        "sharing": if list.public { "public" } else { "private" },
    });
    if let Some(picture) = &list.picture {
        more["picture"] = json!(BASE64.encode(picture))
    }
    vec![json!(list.name), json!([]), more]
}

impl App {
    /// The services that show on Discord, as in Soranix (Electron).
    pub(super) fn discord_here(&self) -> bool {
        matches!(self.svc(), SP | YT | 5)
    }
    pub(super) fn can_make_list(&self) -> bool {
        matches!(self.svc(), SP | YT | 5 | 1 | 2 | JF)
    }
    /// Lights the button of the library up while Discord is told.
    pub(super) fn show_discord(&self) {
        if let Some(b) = self.lib.discord.get() {
            let on = self.cfg.borrow().discord;
            b.set_widget_name(if on { "active" } else { "discord" });
            let tip = if on {
                "Discord shows what I am listening to. Click to turn it off."
            } else {
                "Discord: show what I am listening to"
            };
            b.set_tooltip_text(Some(&popup::tr(self.language(), tip)));
            b.queue_draw()
        }
    }
    /// The window for a new playlist. False: nobody is signed in there.
    pub(super) fn make_list(self: &Rc<Self>) -> bool {
        let svc = self.svc();
        let (name, signed_in) = match svc {
            SP => ("NEW SPOTIFY PLAYLIST", self.spotify_connected()),
            YT => ("NEW YOUTUBE MUSIC PLAYLIST", yt_login::name().is_some()),
            5 => ("NEW SOUNDCLOUD PLAYLIST", self.services.sc_signed_in()),
            _ => return false,
        };
        if !signed_in {
            return false;
        }
        if let Some(d) = lists::shown(name) {
            d.present();
            return true;
        }
        let w = lists::Rows::new(self, name, 520, 270);
        let language = self.language();
        let tr = |text: &str| popup::tr(language, text);
        w.d.set_title(&tr(name));
        let head = |text: &str| {
            let l = gtk::Label::new(Some(&tr(text)));
            l.set_xalign(0.);
            l
        };
        let picked: Rc<RefCell<Option<Vec<u8>>>> = Default::default();
        let says = head("");
        says.set_widget_name("status");
        says.set_line_wrap(true);
        says.set_max_width_chars(1);

        // The picture: click it, or drop a file on it.
        let cover = gtk::Button::new();
        cover.set_widget_name("list-cover");
        cover.set_size_request(SHOWN + 8, SHOWN + 8);
        cover.set_valign(gtk::Align::Start);
        cover.set_tooltip_text(Some(&tr("Choose a picture (JPG, PNG or BMP). Its middle is used as a square.")));
        let hint = gtk::Label::new(Some(&tr("Add a picture")));
        hint.set_line_wrap(true);
        hint.set_justify(gtk::Justification::Center);
        cover.add(&hint);
        let (a, to, b, note) = (Rc::downgrade(self), picked.clone(), cover.downgrade(), says.clone());
        let take = Rc::new(move |file: PathBuf| {
            let Some(a) = a.upgrade() else { return };
            let (to, b, note, language) = (to.clone(), b.clone(), note.clone(), a.language());
            let job = async move { tokio::task::spawn_blocking(move || square(&file)).await };
            a.services.task(job, move |done| {
                let Some(b) = b.upgrade() else { return };
                match done.unwrap_or(Err("Soranix can't read this picture. Use a JPG, PNG or BMP file.")) {
                    Ok((jpeg, shown)) => {
                        if let Some(old) = b.child() {
                            b.remove(&old)
                        }
                        b.add(&gtk::Image::from_pixbuf(Some(&skin::small_pixbuf(&shown, SHOWN))));
                        b.show_all();
                        note.set_text("");
                        to.replace(Some(jpeg));
                    }
                    Err(e) => note.set_text(&popup::tr(language, e)),
                }
            })
        });
        let (d, go) = (w.d.downgrade(), take.clone());
        let title = tr("Choose a picture");
        cover.connect_clicked(move |_| {
            let file = d.upgrade().and_then(|d| extras::pick(d.upcast_ref(), &title, None));
            if let Some(file) = file {
                go(file)
            }
        });
        let files = [gtk::TargetEntry::new("text/uri-list", gtk::TargetFlags::OTHER_APP, 0)];
        cover.drag_dest_set(gtk::DestDefaults::ALL, &files, gtk::gdk::DragAction::COPY);
        cover.connect_drag_data_received(move |_, _, _, _, data, _, _| {
            let file = data.uris().iter().find_map(|u| url::Url::parse(u).ok()?.to_file_path().ok());
            if let Some(file) = file {
                take(file)
            }
        });

        let title = gtk::Entry::new();
        title.set_max_length(100);
        title.set_activates_default(true);
        let about = gtk::TextView::new();
        about.set_wrap_mode(gtk::WrapMode::WordChar);
        about.set_accepts_tab(false);
        let about_box = ui::scroller();
        about_box.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        about_box.add(&about);
        let public = gtk::CheckButton::with_label(&tr("Everyone can see it"));
        let right = gtk::Box::new(gtk::Orientation::Vertical, 4);
        right.pack_start(&head("Playlist name"), false, false, 0);
        right.pack_start(&title, false, false, 0);
        right.pack_start(&head("Description"), false, false, 0);
        right.pack_start(&about_box, true, true, 0);
        right.pack_start(&public, false, false, 2);
        let both = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        both.set_margin(6);
        both.pack_start(&cover, false, false, 0);
        both.pack_start(&right, true, true, 0);
        let area = w.d.content_area();
        area.pack_start(&both, true, true, 0);
        says.set_margin_start(8);
        area.pack_start(&says, false, false, 0);

        let busy = Rc::new(Cell::new(false));
        let (a, d, name_box, note, wait) =
            (Rc::downgrade(self), w.d.downgrade(), title.clone(), says.clone(), busy.clone());
        let create = Rc::new(move || {
            let Some(a) = a.upgrade().filter(|_| !wait.get()) else { return };
            let name = name_box.text().trim().to_owned();
            if name.is_empty() {
                note.set_text(&popup::tr(a.language(), "Give the playlist a name"));
                return name_box.grab_focus();
            }
            let text = about.buffer().map(|b| b.text(&b.start_iter(), &b.end_iter(), false));
            let text = text.flatten().map(|t| t.trim().to_owned()).unwrap_or_default();
            let most = if svc == SP { 300 } else { 4000 };
            let list = NewList {
                name,
                about: text.chars().take(most).collect(),
                public: public.is_active(),
                picture: picked.borrow().clone(),
            };
            wait.set(true);
            note.set_text(&popup::tr(a.language(), "Saving…"));
            let (b, d, note, wait, name) = (a.clone(), d.clone(), note.clone(), wait.clone(), list.name.clone());
            a.send_list(svc, list, move |done| {
                wait.set(false);
                let language = b.language();
                match done {
                    Ok(whole) => {
                        let said = if whole {
                            format!("{} {name}", popup::tr(language, "Created"))
                        } else {
                            popup::tr(language, "The playlist is there, but its picture was not accepted")
                        };
                        if let Some(d) = d.upgrade() {
                            d.close()
                        }
                        b.list_made(svc);
                        b.status(&said)
                    }
                    Err(e) => {
                        note.set_text(&popup::tr(language, &e));
                        b.status(&e)
                    }
                }
            })
        });
        let go = create.clone();
        w.button("Create", "Make this playlist", move || go());
        title.connect_activate(move |_| create());
        let d = w.d.clone();
        w.button("Cancel", "Close   (Esc)", move || d.close());
        area.pack_start(&w.buttons, false, false, 0);
        w.d.show_all();
        title.grab_focus();
        true
    }
    fn send_list(self: &Rc<Self>, svc: usize, list: NewList, then: impl FnOnce(Result<bool, String>) + 'static) {
        match svc {
            SP => self.make_on_spotify(list, then),
            YT => self.services.task(async move { on_youtube(&list).await }, move |done| {
                then(done.map_err(String::from))
            }),
            _ => {
                let s = self.services.clone();
                let args = for_soundcloud(&list);
                self.services.task(async move { s.dispatch(5, "newPlaylist", args).await }, move |done| {
                    then(match done {
                        Ok(v) => Ok(v["picture_refused"] != true),
                        Err(e) => Err(services::explain(&e)),
                    })
                })
            }
        }
    }
    /// Shows it in the side bar, if that service is still open.
    fn list_made(self: &Rc<Self>, svc: usize) {
        if svc == YT {
            self.services.forget_lists(YT)
        }
        if self.svc() == svc {
            match svc {
                SP => self.spotify_bootstrap(),
                YT => self.yt_playlists(),
                _ => self.load_playlists(),
            }
        }
    }
    /// The two buttons between the service's name and the one that loads it again.
    pub(super) fn list_buttons(self: &Rc<Self>, f: &gtk::Fixed, right: i32) {
        let l = &self.lib;
        let a = self.clone();
        // (its mark is drawn in place of the name)
        let name = "Discord";
        let discord = button(name, move || a.toggle_discord());
        let a = self.clone();
        let plus = button("+", move || a.new_playlist());
        plus.set_tooltip_text(Some(&popup::tr(self.language(), "New playlist   (Ctrl+N)")));
        put(f, &discord, right - 2 * HEAD_BUTTON, 35, HEAD_BUTTON - 3, 26);
        put(f, &plus, right - HEAD_BUTTON, 35, HEAD_BUTTON - 3, 26);
        for (b, here) in [(&discord, Self::discord_here as fn(&Self) -> bool), (&plus, Self::can_make_list)] {
            let a = Rc::downgrade(self);
            b.connect_show(move |b| {
                if a.upgrade().is_some_and(|a| !here(&a)) {
                    b.hide()
                }
            });
        }
        let _ = (l.discord.set(discord), l.plus.set(plus));
        self.show_discord()
    }
    pub(super) fn show_list_buttons(&self) {
        let l = &self.lib;
        for (b, here) in [(l.discord.get(), self.discord_here()), (l.plus.get(), self.can_make_list())] {
            if let Some(b) = b {
                b.set_visible(here)
            }
        }
        self.show_discord()
    }
    /// How much of the line they need.
    pub(super) fn list_buttons_room(&self) -> i32 {
        HEAD_BUTTON * (i32::from(self.can_make_list()) + i32::from(self.discord_here()))
    }
}
const HEAD_BUTTON: i32 = 33;

#[test]
fn a_picture_becomes_a_small_square() {
    let dir = std::env::temp_dir().join(format!("soranix-cover-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Red on the left and the right, which are cut off, and noise in the middle.
    let mut dice = 7u32;
    let wide = image::RgbImage::from_fn(1800, 900, |x, _| {
        dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        if (450..1350).contains(&x) { image::Rgb([0, (dice >> 16) as u8, 200]) } else { image::Rgb([255, 0, 0]) }
    });
    let file = dir.join("wide.png");
    wide.save(&file).unwrap();
    let (jpeg, shown) = square(&file).unwrap();
    assert!(jpeg.starts_with(&[0xff, 0xd8]) && jpeg.len() <= MOST);
    assert!(BASE64.encode(&jpeg).len() <= 256 * 1024);
    let back = image::load_from_memory(&jpeg).unwrap().to_rgb8();
    assert_eq!(back.dimensions(), (SIDE, SIDE));
    assert!(back.pixels().all(|p| p[0] < 120), "the sides are cut off");
    assert_eq!(shown.len(), (SHOWN * SHOWN * 3) as usize);
    std::fs::write(dir.join("no.png"), "not a picture").unwrap();
    assert!(square(&dir.join("no.png")).is_err() && square(&dir.join("none.png")).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}
/// Against a pretend YouTube Music. (`yt_thumbs` calls it: they share the made-up user)
#[cfg(test)]
pub(super) async fn youtube_gets_a_whole_playlist() {
    let mut list = NewList { name: "Mine <3".into(), about: "Hi".into(), public: true, picture: None };
    assert_eq!(on_youtube(&list).await, Ok(true));
    list.picture = Some(b"PICTURE".to_vec());
    assert_eq!(on_youtube(&list).await, Ok(true));
}
#[test]
fn soundcloud_gets_the_text_and_the_picture() {
    let list = NewList { name: "Mine".into(), about: "Hi".into(), public: true, picture: Some(vec![1, 2, 3]) };
    let args = for_soundcloud(&list);
    assert_eq!(args[2], json!({"description": "Hi", "sharing": "public", "picture": "AQID"}));
    assert_eq!(for_soundcloud(&NewList::default())[2], json!({"description": "", "sharing": "private"}));
}
