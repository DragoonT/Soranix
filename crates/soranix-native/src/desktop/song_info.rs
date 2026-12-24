//! "Song info": what the player knows about a song, without asking anybody. The cover, a black
//! display with the letters of the player, and the buttons.
use super::lyrics::window::{self, press, Face};
use super::*;
use gtk::{prelude::*, Orientation::*, ResponseType};

const WIDE: i32 = 520;
const COVER: i32 = 140;

/// What has a name and a value; the empty ones are left out.
type Rows = Vec<(&'static str, String)>;
fn sound_rows(t: &Track, tags: Option<&soranix_core::local_tags::AudioTags>) -> Rows {
    let mut rows: Rows = vec![("Album", t.album.clone())];
    if let Some(tags) = tags {
        if tags.album_artist != t.artist {
            rows.push(("Album artist", tags.album_artist.clone()))
        }
        rows.push(("Year", tags.year.to_string()));
        if tags.track > 0 {
            let disc = match tags.disc {
                0 | 1 => String::new(),
                n => format!("  (disc {n})"),
            };
            rows.push(("Track", format!("{}{disc}", tags.track)))
        }
    }
    let kind = match t.service {
        YT => ytm::kind_name(&t.id),
        5 => "Song",
        _ => "",
    };
    rows.push(("Type", kind.into()));
    rows.push(("Length", duration(t.dur)));
    if let Some(tags) = tags {
        let mut sound = vec![tags.fmt.to_uppercase()];
        if tags.kbps > 0 {
            sound.push(format!("{} kbps", tags.kbps))
        }
        if tags.khz > 0 {
            // (Hz in some files, kHz in others)
            let khz = tags.khz as f64 / if tags.khz > 1000 { 1000. } else { 1. };
            sound.push(format!("{khz} kHz"))
        }
        rows.push(("Format", sound.join(", ")))
    }
    rows.push(("Service", NAMES[t.service].into()));
    rows.retain(|(_, v)| !v.is_empty() && v != "0");
    rows
}
fn text(words: &str, color: &str) -> gtk::Label {
    let l = gtk::Label::new(None);
    l.set_markup(&format!(
        "<span foreground=\"{color}\">{}</span>",
        glib::markup_escape_text(words)
    ));
    l.set_widget_name("info-text");
    l.set_xalign(0.);
    l.set_yalign(0.);
    window::letters_as_drawn(&l, true);
    l
}
/// Something to read and to copy, as wide as there is room.
fn value(words: &str, color: &str) -> gtk::Label {
    let l = text(words, color);
    l.set_selectable(true);
    l.set_line_wrap(true);
    l.set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
    l.set_width_chars(1);
    l.set_max_width_chars(1);
    l.set_hexpand(true);
    l
}
fn wide_enough(b: &gtk::Button, label: &str) {
    b.set_size_request(
        (skin::glyph_width(&label.to_uppercase()) * 2 + 26).max(76),
        25,
    )
}

impl App {
    pub(super) fn song_info(self: &Rc<Self>, t: &Track) {
        let file = t.uri.to_file_path().ok().filter(|_| t.service == 0);
        let tags = file
            .as_ref()
            .and_then(|f| soranix_core::local_tags::read_tags(f, false).ok());
        let mut rows = sound_rows(t, tags.as_ref());
        let link = controls::page_of(t);
        if let Some(l) = &link {
            rows.push(("Link", l.clone()))
        }
        let free = t.service == SP && (self.spotify_is_free_mode() || !self.spotify_connected());
        if free {
            rows.push(("Sound", "YouTube Music".into()))
        }
        if let Some(f) = &file {
            rows.push(("File", f.display().to_string()))
        }

        let d = gtk::Dialog::new();
        d.set_title("Song info");
        d.set_transient_for(Some(self.front()));
        d.set_modal(true);
        d.set_resizable(false);
        bars::slim(d.upcast_ref(), window::frame);
        let (classic, ink, ground) = {
            let p = self.p.borrow();
            let color = |name: &str| skin::hex(p.art.look.colors[name]);
            match p.classic {
                true => (true, COLORS[t.service].to_owned(), "#000".to_owned()),
                false => (false, color("lcdText"), color("lcdBg")),
            }
        };
        let area = d.content_area();
        area.set_border_width(0);
        // (its own place for buttons stays empty)
        for w in area.children() {
            w.set_no_show_all(true);
            w.hide()
        }
        let body = gtk::Box::new(Vertical, 12);
        let (side, top, bottom) = if classic { (14, 30, 12) } else { (18, 38, 18) };
        body.set_margin_start(side);
        body.set_margin_end(side);
        body.set_margin_top(top);
        body.set_margin_bottom(bottom);
        body.set_size_request(WIDE - 2 * side, -1);
        area.pack_start(&body, true, true, 0);

        let cover = gtk::Image::new();
        cover.set_widget_name("info-cover");
        cover.set_halign(gtk::Align::Center);
        cover.set_no_show_all(true);
        body.pack_start(&cover, false, false, 0);
        let (s, of, pic) = (self.services.clone(), t.clone(), cover.downgrade());
        let read = async move { s.small(&of, COVER as u32).await };
        self.services.task(read, move |rgb| {
            if let (Some(pic), Some(rgb)) = (pic.upgrade(), rgb) {
                pic.set_from_pixbuf(Some(&skin::small_pixbuf(&rgb, COVER)));
                pic.show()
            }
        });

        let grid = gtk::Grid::new();
        grid.set_widget_name("info-well");
        grid.set_column_spacing(18);
        grid.set_row_spacing(2);
        let css = gtk::CssProvider::new();
        let _ = css.load_from_data(format!("#info-well {{background:{ground};}}").as_bytes());
        grid.style_context()
            .add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_USER);
        let mut at = 0;
        for words in [&t.title, &t.artist].into_iter().filter(|w| !w.is_empty()) {
            grid.attach(&value(words, &ink), 0, at, 2, 1);
            at += 1
        }
        for (i, (name, words)) in rows.iter().enumerate() {
            let name = text(&format!("{name}:"), &ink);
            if i == 0 {
                name.set_margin_top(16)
            }
            let words = value(words, &ink);
            words.set_margin_top(name.margin_top());
            grid.attach(&name, 0, at, 1, 1);
            grid.attach(&words, 1, at, 1, 1);
            at += 1
        }
        body.pack_start(&grid, false, false, 0);

        let buttons = gtk::Box::new(Horizontal, 6);
        buttons.set_halign(gtk::Align::End);
        let answers = |label: &str, face: Face, answer: ResponseType| {
            let d = d.downgrade();
            let b = press(label, face, move || {
                if let Some(d) = d.upgrade() {
                    d.response(answer)
                }
            });
            wide_enough(&b, label);
            buttons.pack_start(&b, false, false, 0);
            b
        };
        if free {
            answers(
                "Wrong song? Pick another",
                Face::Silver,
                ResponseType::Other(1),
            );
        }
        if file.is_some() {
            answers("Show in folder", Face::Silver, ResponseType::Other(2));
        }
        if let Some(l) = link {
            let b = press("Copy link", Face::Silver, || {});
            wide_enough(&b, "Copy link");
            b.connect_clicked(move |b| {
                controls::copy(&l);
                b.set_label("Copied!");
                let b = b.downgrade();
                glib::timeout_add_local_once(Duration::from_millis(1500), move || {
                    if let Some(b) = b.upgrade() {
                        b.set_label("Copy link")
                    }
                });
            });
            buttons.pack_start(&b, false, false, 0)
        }
        let close = answers("Close", Face::Gold, ResponseType::Close);
        body.pack_start(&buttons, false, false, 0);
        body.show_all();
        close.grab_focus();
        let answer = d.run();
        d.hide();
        d.close();
        match (answer, file) {
            (ResponseType::Other(1), _) => self.pick_match(t),
            (ResponseType::Other(2), Some(f)) => self.show_in_folder(&f),
            _ => {}
        }
    }
}
#[test]
fn only_what_is_known_is_shown() {
    let mut t = Track::empty();
    (t.service, t.id, t.kind, t.dur) = (5, "1".into(), "track".into(), 287_000);
    let names = |t: &Track| -> Vec<_> { sound_rows(t, None).iter().map(|r| r.0).collect() };
    assert_eq!(names(&t), ["Type", "Length", "Service"]);
    t.album = "Best Sound".into();
    t.service = SP;
    assert_eq!(names(&t), ["Album", "Length", "Service"]);
}
