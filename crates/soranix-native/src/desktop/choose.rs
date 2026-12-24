use super::*;
use gtk::{Dialog, ResponseType};
fn badge(index: usize) -> gtk::Image {
    let img = image::load_from_memory(include_bytes!("../../assets/icons/badge.png"))
        .unwrap()
        .resize_exact(22, 22, image::imageops::FilterType::Lanczos3);
    let mut rgba = img.into_rgba8();
    let hex = u32::from_str_radix(&COLORS[index][1..], 16).unwrap();
    for px in rgba.pixels_mut() {
        let [r, g, b, _] = px.0;
        if g > r && g > b {
            let tone = |shift: u32| ((((hex >> shift) & 255) * g as u32) / 255) as u8;
            px[0] = tone(16);
            px[1] = tone(8);
            px[2] = tone(0);
        }
    }
    let buf = gtk::gdk_pixbuf::Pixbuf::from_mut_slice(
        rgba.into_raw(),
        gtk::gdk_pixbuf::Colorspace::Rgb,
        true,
        8,
        22,
        22,
        88,
    );
    gtk::Image::from_pixbuf(Some(&buf))
}
impl App {
    pub fn services_menu(self: &Rc<Self>) {
        self.choose(false)
    }
    pub fn choose(self: &Rc<Self>, edit: bool) {
        thread_local! {
            static OPEN: RefCell<glib::WeakRef<Dialog>> = Default::default();
        }
        // One is enough: asking again starts anew.
        if let Some(old) = OPEN.with(|o| o.borrow().upgrade()) {
            old.response(ResponseType::Cancel)
        }
        let d = Dialog::new();
        OPEN.with(|o| o.borrow().set(Some(&d)));
        d.set_widget_name("native");
        d.set_title("Soranix music services");
        d.set_decorated(false);
        d.set_resizable(false);
        d.set_transient_for(Some(&self.windows[0]));
        // The player goes on working beside it.
        d.set_modal(false);
        d.set_position(gtk::WindowPosition::Center);
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 8);
        box_.set_border_width(10);
        let title = if edit {
            "YOUR MUSIC SERVICES"
        } else {
            "CHOOSE YOUR MUSIC"
        };
        let header = gtk::DrawingArea::new();
        header.set_size_request(404, if self.p.borrow().classic { 20 } else { 28 });
        let a = self.clone();
        header.connect_draw(move |_, c| {
            super::ui::frame(&a.p.borrow(), c, title, (404, 36), [true, false]);
            glib::Propagation::Stop
        });
        header.add_events(gtk::gdk::EventMask::BUTTON_PRESS_MASK);
        let weak = d.downgrade();
        header.connect_button_press_event(move |_, e| {
            if let Some(d) = weak.upgrade() {
                if e.position().0 > 384. {
                    d.response(ResponseType::Cancel)
                } else {
                    let (x, y) = e.root();
                    d.begin_move_drag(1, x as i32, y as i32, e.time())
                }
            }
            glib::Propagation::Stop
        });
        d.content_area().pack_start(&header, false, false, 0);
        d.content_area().pack_start(&box_, false, false, 0);
        let desc = gtk::Label::new(Some(if edit {
            "Which services do you use? Only these will show in Soranix."
        } else {
            "Select a music service."
        }));
        desc.set_widget_name("status");
        desc.set_xalign(0.);
        box_.add(&desc);
        let grid = gtk::Grid::new();
        grid.set_row_spacing(6);
        grid.set_column_spacing(6);
        grid.set_column_homogeneous(true);
        box_.add(&grid);
        let allowed = self.cfg.borrow().allowed.clone();
        let mut toggles = vec![];
        for (pos, i) in ORDER
            .into_iter()
            .filter(|i| edit || allowed.is_empty() || allowed.contains(i))
            .enumerate()
        {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.set_margin_start(5);
            row.add(&badge(i));
            let label = gtk::Label::new(Some(NAMES[i]));
            row.add(&label);
            if edit {
                let b = gtk::CheckButton::new();
                b.add(&row);
                b.set_active(allowed.contains(&i));
                b.set_size_request(184, 38);
                grid.attach(&b, (pos % 2) as i32, (pos / 2) as i32, 1, 1);
                toggles.push((i, b))
            } else {
                let b = gtk::Button::new();
                b.set_widget_name("service-choice");
                b.add(&row);
                b.set_size_request(184, 38);
                let weak = d.downgrade();
                b.connect_clicked(move |_| {
                    if let Some(d) = weak.upgrade() {
                        d.response(ResponseType::Other(i as u16))
                    }
                });
                grid.attach(&b, (pos % 2) as i32, (pos / 2) as i32, 1, 1)
            }
        }
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        box_.add(&foot);
        let weak = d.downgrade();
        if edit {
            let more = toggles.clone();
            let all = button("Tick all", move || {
                let new = more.iter().any(|(_, b)| !b.is_active());
                for (_, b) in &more {
                    b.set_active(new)
                }
            });
            foot.pack_start(&all, false, false, 0);
            let ok = button("Continue", move || {
                if let Some(d) = weak.upgrade() {
                    d.response(ResponseType::Accept)
                }
            });
            foot.pack_end(&ok, false, false, 0);
        } else {
            let customize = button("Music services…", move || {
                if let Some(d) = weak.upgrade() {
                    d.response(ResponseType::Apply)
                }
            });
            foot.pack_end(&customize, false, false, 0);
        }
        let a = self.clone();
        let done = Cell::new(false);
        d.connect_response(move |d, response| {
            let checked: Vec<_> = toggles
                .iter()
                .filter(|(_, b)| b.is_active())
                .map(|(i, _)| *i)
                .collect();
            if response == ResponseType::Accept && checked.is_empty() {
                desc.set_text("Select at least one service.");
                return;
            }
            // (closing it is an answer as well)
            if done.replace(true) {
                return;
            }
            d.hide();
            let (a, d) = (a.clone(), d.clone());
            glib::idle_add_local_once(move || {
                // SAFETY: nothing uses it after its answer.
                unsafe { d.destroy() }
                match response {
                    ResponseType::Other(i) => {
                        a.service(i as usize);
                        a.windows[3].present()
                    }
                    ResponseType::Apply => a.choose(true),
                    ResponseType::Accept => {
                        a.cfg.borrow_mut().allowed = checked.clone();
                        if checked.len() == 1 {
                            a.service(checked[0])
                        } else {
                            a.choose(false)
                        }
                    }
                    _ => {}
                }
            });
        });
        d.show_all();
    }
}
