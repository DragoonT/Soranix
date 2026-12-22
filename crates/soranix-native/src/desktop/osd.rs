//! The small window in the corner of the screen: the song that starts, or a copied link that can
//! be played. It never takes the keyboard.
use super::*;

const W: i32 = 340;
const H: i32 = 76;
const COVER: i32 = 58;

type Click = Rc<dyn Fn()>;
#[derive(Default)]
pub(super) struct Corner {
    parts: std::cell::OnceCell<Parts>,
    click: RefCell<Option<Click>>,
    hide: RefCell<Option<glib::SourceId>>,
}
struct Parts {
    window: gtk::Window,
    picture: gtk::Image,
    title: gtk::Label,
    text: gtk::Label,
}

impl App {
    fn corner_parts(self: &Rc<Self>) -> &Parts {
        self.corner.parts.get_or_init(|| {
            let window = gtk::Window::new(gtk::WindowType::Popup);
            window.set_title("Soranix message");
            window.set_widget_name("corner");
            window.set_accept_focus(false);
            window.set_keep_above(true);
            window.set_skip_taskbar_hint(true);
            window.set_skip_pager_hint(true);
            window.set_size_request(W, H);
            window.set_resizable(false);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            row.set_border_width(8);
            let picture = gtk::Image::new();
            let lines = gtk::Box::new(gtk::Orientation::Vertical, 4);
            lines.set_valign(gtk::Align::Center);
            let line = |name: &str| {
                let l = gtk::Label::new(None);
                l.set_widget_name(name);
                l.set_xalign(0.);
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                l.set_max_width_chars(1);
                l.set_hexpand(true);
                l.show();
                lines.add(&l);
                l
            };
            let (title, text) = (line("corner-title"), line("corner-text"));
            row.pack_start(&picture, false, false, 0);
            row.pack_start(&lines, true, true, 0);
            let area = gtk::EventBox::new();
            area.add_events(gtk::gdk::EventMask::BUTTON_PRESS_MASK);
            let a = Rc::downgrade(self);
            area.connect_button_press_event(move |_, _| {
                if let Some(a) = a.upgrade() {
                    a.hide_corner();
                    let click = a.corner.click.take();
                    if let Some(click) = click {
                        click()
                    }
                }
                glib::Propagation::Stop
            });
            lines.show();
            row.show();
            area.add(&row);
            area.show();
            window.add(&area);
            Parts {
                window,
                picture,
                title,
                text,
            }
        })
    }
    /// Show it for a few seconds. With `click` it can be clicked; without, the mouse goes
    /// through it.
    pub(super) fn corner(
        self: &Rc<Self>,
        title: &str,
        text: &str,
        seconds: u64,
        click: Option<Click>,
    ) {
        let input = if click.is_some() {
            gtk::cairo::Region::create_rectangle(&gtk::cairo::RectangleInt::new(0, 0, W, H))
        } else {
            gtk::cairo::Region::create()
        };
        self.corner.click.replace(click);
        let p = self.corner_parts();
        p.title.set_text(title);
        p.text.set_text(text);
        p.picture.hide();
        // The corner of the screen the player is on.
        let screen = self.area_of(0);
        p.window.move_(
            screen.x() + screen.width() - W - 16,
            screen.y() + screen.height() - H - 16,
        );
        p.window.realize();
        if let Some(gdk) = p.window.window() {
            gdk.input_shape_combine_region(&input, 0, 0);
        }
        p.window.show();
        if let Some(old) = self.corner.hide.take() {
            old.remove()
        }
        let a = Rc::downgrade(self);
        self.corner.hide.replace(Some(glib::timeout_add_local_once(
            Duration::from_secs(seconds),
            move || {
                if let Some(a) = a.upgrade() {
                    a.corner.hide.take();
                    a.hide_corner()
                }
            },
        )));
    }
    fn hide_corner(&self) {
        if let Some(timer) = self.corner.hide.take() {
            timer.remove()
        }
        if let Some(p) = self.corner.parts.get() {
            p.window.hide()
        }
    }
    /// The song's cover has arrived.
    pub(super) fn corner_cover(&self) {
        let Some(p) = self.corner.parts.get() else {
            return;
        };
        if !p.window.is_visible() || self.corner.click.borrow().is_some() {
            return;
        }
        let small = self
            .now
            .picture
            .borrow()
            .as_ref()
            .and_then(|p| p.scale_simple(COVER, COVER, gtk::gdk_pixbuf::InterpType::Bilinear));
        p.picture.set_from_pixbuf(small.as_ref());
        p.picture.set_visible(small.is_some());
    }
}
