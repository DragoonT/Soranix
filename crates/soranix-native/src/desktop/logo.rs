//! The logo on the player: it lights up under the mouse, goes in while it is pressed, and then
//! opens the switch between the music services, or closes it. A right click lists which of them
//! show.
use super::controls::Button;
use super::popup::{popup, sep, show, unavailable};
use super::*;
use gtk::gdk::{self, prelude::DeviceExt};
use std::collections::BTreeMap;

/// How the services are called in the switch.
const SHORT: [&str; NAMES.len()] = [
    "LOCAL",
    "NAVIDROME",
    "PLEX",
    "RADIO",
    "TUNEIN",
    "SOUNDCLOUD",
    "PANDORA",
    "YT MUSIC",
    "SPOTIFY",
    "JELLYFIN",
    "YANDEX",
];
/// A service's room in the switch, and the heights of its title and of itself, in the player's
/// own pixels.
const WIDE: i32 = 80;
const TITLE: i32 = 18;
const HIGH: i32 = 23;
/// How long the knob takes to slide over.
const SLIDE: f64 = 0.2;

#[derive(Default)]
pub(super) struct Logo {
    /// It is pressed while the switch is open.
    held: Cell<bool>,
    /// What each service calls the user; empty: it was asked, and didn't say.
    names: RefCell<BTreeMap<usize, String>>,
    /// When the switch went away the last time.
    closed: Cell<Option<std::time::Instant>>,
}
/// Where the logo is on the player.
pub(super) fn at(x: i32, y: i32) -> bool {
    (244..=274).contains(&x) && (83..=109).contains(&y)
}

impl Player {
    /// The logo is always on Soranix's own skin, and on others when the user wants it there.
    pub(super) fn has_logo(&self) -> bool {
        self.classic || self.logo
    }
    /// Whether this place of the player is on the logo, as the player looks now.
    pub(super) fn logo_at(&self, x: i32, y: i32) -> bool {
        self.has_logo() && !self.shaded && at(x, y)
    }
}
/// Settings of older versions had it on without anybody asking for it.
#[test]
fn skins_come_without_the_logo_until_it_is_turned_on() {
    let read = |s: &str| serde_json::from_str::<Settings>(s).unwrap().skin_logo;
    assert_eq!(["{}", r#"{"hide_logo":false}"#, r#"{"skin_logo":true}"#].map(read), [false, false, true]);
}

impl App {
    /// The mouse is over the logo, or leaves it.
    pub(super) fn logo_over(&self, over: bool) {
        if std::mem::replace(&mut self.p.borrow_mut().lit, over) == over {
            return;
        }
        let v = &self.views[0];
        let z = f64::from(v.width_request()) / 275.;
        let [x, y, w, h] = [240., 78., 35., 38.].map(|n| (n * z) as i32);
        v.queue_draw_area(x, y, w, h)
    }
    /// Whether this place on the screen is on the logo.
    fn on_logo(&self, (x, y): (f64, f64)) -> bool {
        self.views[0].window().is_some_and(|win| {
            let (_, left, top) = win.origin();
            let (x, y) = self.on_player((x - f64::from(left), y - f64::from(top)));
            self.p.borrow().logo_at(x, y)
        })
    }
    /// Who is signed in, for the logo's tip.
    pub(super) fn logo_says(self: &Rc<Self>) -> String {
        let svc = self.svc();
        let name = match svc {
            0 => return "Local player (your PC)".into(),
            3 | 4 => return NAMES[svc].into(),
            SP => self.lib.sp_account.borrow().clone(),
            YT => yt_login::name(),
            _ if !self.services.signed_in(svc) => None,
            _ => {
                let known = self.logo.names.borrow().get(&svc).cloned();
                if known.is_none() {
                    self.ask_name(svc)
                }
                Some(known.unwrap_or_default())
            }
        };
        match name {
            Some(name) if !name.is_empty() => format!("Connected as {name}"),
            Some(_) => format!("Connected to {}", NAMES[svc]),
            None if svc == SP && self.spotify_connected() => format!("Connected to {}", NAMES[svc]),
            None => format!("Not signed in to {}", NAMES[svc]),
        }
    }
    /// Asked once: the answer is kept until Soranix closes or the user signs out.
    fn ask_name(self: &Rc<Self>, svc: usize) {
        self.logo.names.borrow_mut().insert(svc, String::new());
        let (services, a) = (self.services.clone(), self.clone());
        self.services.task(
            async move { services.dispatch(svc, "account", vec![]).await },
            move |found| {
                let Ok(v) = found else {
                    a.logo.names.borrow_mut().remove(&svc);
                    return;
                };
                let said = |key: &str| v[key].as_str().filter(|s| !s.is_empty());
                if let Some(name) = said("name").or_else(|| said("handle")) {
                    a.logo.names.borrow_mut().insert(svc, name.to_owned());
                    a.views[0].trigger_tooltip_query()
                }
            },
        )
    }
    /// Another user may be signed in now.
    pub(super) fn forget_name(&self, svc: usize) {
        self.logo.names.borrow_mut().remove(&svc);
    }
    /// Which services show: here and in "Choose your music". The one in use always does.
    fn shown_services(&self) -> Vec<usize> {
        let (cfg, now) = (self.cfg.borrow(), self.svc());
        let shows = |i: &usize| cfg.allowed.is_empty() || cfg.allowed.contains(i) || *i == now;
        ORDER.into_iter().filter(shows).collect()
    }
    /// Right click: every service with a tick. The menu stays, so several can be changed at once.
    pub(super) fn logo_ticks(self: &Rc<Self>) {
        let m = popup();
        self.closes_beside(&m);
        unavailable(&m, "Services to show");
        sep(&m);
        for i in ORDER {
            let allowed = &self.cfg.borrow().allowed;
            let item = gtk::CheckMenuItem::with_label(NAMES[i]);
            item.set_active(allowed.is_empty() || allowed.contains(&i));
            let a = Rc::downgrade(self);
            let turn = move |item: &gtk::CheckMenuItem| {
                let Some(a) = a.upgrade() else { return };
                let mut cfg = a.cfg.borrow_mut();
                match ticked(&cfg.allowed, i) {
                    Some(new) => {
                        item.set_active(new.contains(&i));
                        cfg.allowed = new;
                        drop(cfg);
                        a.save()
                    }
                    None => a.flash("KEEP AT LEAST ONE SERVICE", 2500),
                }
            };
            item.connect_button_release_event(move |item, _| {
                turn(item);
                glib::Propagation::Stop
            });
            m.append(&item)
        }
        show(m)
    }
    /// The switch gets everything the mouse does while it is open, so it passes on what happens to
    /// the logo: that one lights up and goes in as ever, and letting go of it closes the switch.
    fn logo_works(self: &Rc<Self>, m: &gtk::Menu) {
        let a = Rc::downgrade(self);
        let moved = move |place: (f64, f64)| {
            if let Some(a) = a.upgrade() {
                let on = a.on_logo(place);
                a.logo_over(on);
                if a.logo.held.get() {
                    a.look_pressed(0, if on { Button::Logo } else { Button::None })
                }
            }
            glib::Propagation::Proceed
        };
        let left = moved.clone();
        m.connect_motion_notify_event(move |_, e| moved(e.root()));
        m.connect_leave_notify_event(move |_, e| left(e.root()));
        let a = Rc::downgrade(self);
        m.connect_button_press_event(move |_, e| match a.upgrade() {
            Some(a) if e.button() == 1 && a.on_logo(e.root()) => {
                a.logo.held.set(true);
                a.look_pressed(0, Button::Logo);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        let a = Rc::downgrade(self);
        m.connect_button_release_event(move |m, e| {
            let Some(a) = a.upgrade().filter(|a| a.logo.held.take()) else {
                return glib::Propagation::Proceed;
            };
            a.look_pressed(0, Button::None);
            if a.on_logo(e.root()) {
                m.popdown();
                // (the next click opens it again, however soon it comes)
                a.logo.closed.set(None)
            }
            glib::Propagation::Stop
        });
        let a = Rc::downgrade(self);
        m.connect_hide(move |_| {
            let Some(a) = a.upgrade() else { return };
            if a.logo.held.take() {
                a.look_pressed(0, Button::None)
            }
            let mouse = gdk::Display::default().and_then(|d| d.default_seat()?.pointer());
            if let Some(mouse) = mouse {
                let (_, x, y) = mouse.position_double();
                a.logo_over(a.on_logo((x, y)))
            }
        });
    }
    /// A menu keeps every click for itself, also the one on the logo that should put it away
    /// again: a click beside it closes it.
    fn closes_beside(self: &Rc<Self>, m: &gtk::Menu) {
        m.connect_button_press_event(|m, e| {
            let Some(win) = m.window() else {
                return glib::Propagation::Proceed;
            };
            let ((_, left, top), (x, y)) = (win.origin(), e.root());
            let (x, y) = (x as i32 - left, y as i32 - top);
            if (0..win.width()).contains(&x) && (0..win.height()).contains(&y) {
                return glib::Propagation::Proceed;
            }
            m.popdown();
            glib::Propagation::Stop
        });
        let a = Rc::downgrade(self);
        m.connect_hide(move |_| {
            if let Some(a) = a.upgrade() {
                a.logo.closed.set(Some(std::time::Instant::now()))
            }
        });
    }
    /// A click: the switch opens under the logo, or goes away if it was there when the
    /// button went down (`since`).
    pub(super) fn logo_switch(self: &Rc<Self>, since: std::time::Instant) {
        const SAME: Duration = Duration::from_millis(250);
        if self.logo.closed.get().is_some_and(|t| t + SAME > since) {
            return;
        }
        let list = self.shown_services();
        let view = &self.views[0];
        let wide = list.len() as i32 * WIDE + 10;
        let player = f64::from(view.width_request()) / 275.;
        // (all of them fit on the screen)
        let most = f64::from(workarea().width() - 40) / f64::from(wide);
        let z = player.clamp(1., 3.).min(most);
        let size = |n: i32| (f64::from(n) * z).round() as i32;
        let m = gtk::Menu::new();
        m.set_widget_name("logo-switch");
        m.set_reserve_toggle_size(false);
        self.logo_works(&m);
        self.closes_beside(&m);
        let now = list.iter().position(|i| *i == self.svc()).unwrap_or(0);
        // Where the knob is, in services from the left, and the one it slides to.
        let knob = Rc::new(Cell::new(now as f64));
        let to = Rc::new(Cell::new(now));
        let title = gtk::MenuItem::new();
        title.set_sensitive(false);
        title.set_size_request(size(wide), size(TITLE));
        title.connect_draw(move |item, c| {
            c.scale(z, z);
            bars::with(|p| draw_title(p, c, f64::from(item.allocated_width()) / z));
            glib::Propagation::Stop
        });
        let n = list.len() as u32;
        m.attach(&title, 0, n, 0, 1);
        for (place, &svc) in list.iter().enumerate() {
            let item = gtk::MenuItem::new();
            // (the first and the last one have the frame's edge as well)
            let edge = |at: usize| if place == at { 5 } else { 0 };
            item.set_size_request(size(WIDE + edge(0) + edge(list.len() - 1)), size(HIGH));
            let (at, target, count) = (knob.clone(), to.clone(), list.len());
            item.connect_draw(move |item, c| {
                c.scale(z, z);
                let lit = item.state_flags().contains(gtk::StateFlags::PRELIGHT);
                let look = (svc, target.get() == place, lit);
                let w = f64::from(item.allocated_width()) / z;
                bars::with(|p| draw_part(p, c, look, (place, count), (w, at.get())));
                glib::Propagation::Stop
            });
            // The knob slides over first, then the service changes.
            let (at, target) = (knob.clone(), to.clone());
            let (menu, a) = (m.downgrade(), Rc::downgrade(self));
            let go = Rc::new(move || {
                let from = target.replace(place);
                if from == place {
                    if let Some(m) = menu.upgrade() {
                        m.popdown()
                    }
                    return;
                }
                if let Some(a) = a.upgrade() {
                    let name = NAMES[svc].to_uppercase();
                    a.flash(&format!("SWITCHING TO {name}..."), 1500)
                }
                let (start, begin) = (at.get(), std::time::Instant::now());
                let (at, menu, a) = (at.clone(), menu.clone(), a.clone());
                glib::timeout_add_local(Duration::from_millis(12), move || {
                    let part = (begin.elapsed().as_secs_f64() / SLIDE).min(1.);
                    let soft = part * part * (3. - 2. * part);
                    at.set(start + (place as f64 - start) * soft);
                    if let Some(m) = menu.upgrade() {
                        m.queue_draw();
                        if part >= 1. {
                            m.popdown()
                        }
                    }
                    if part < 1. {
                        return glib::ControlFlow::Continue;
                    }
                    if let Some(a) = a.upgrade() {
                        a.service(svc)
                    }
                    glib::ControlFlow::Break
                });
            });
            let press = go.clone();
            item.connect_button_release_event(move |_, _| {
                press();
                glib::Propagation::Stop
            });
            item.connect_activate(move |_| go());
            m.attach(&item, place as u32, place as u32 + 1, 1, 2)
        }
        m.show_all();
        let Some(win) = view.window() else { return };
        let at = |n: f64| (n * player) as i32;
        // (a little away from the logo)
        let spot = gdk::Rectangle::new(at(248.), at(82.), at(22.), at(30.));
        use gdk::Gravity::{NorthEast, SouthEast};
        m.popup_at_rect(&win, &spot, SouthEast, NorthEast, None)
    }
}
/// The services that show once this one was ticked or unticked. None: it is the last one.
fn ticked(allowed: &[usize], i: usize) -> Option<Vec<usize>> {
    let all = allowed.is_empty();
    let on = |j: &usize| (all || allowed.contains(j)) != (*j == i);
    let new: Vec<_> = ORDER.into_iter().filter(on).collect();
    (!new.is_empty()).then_some(new)
}
fn ink(c: &gtk::cairo::Context, [r, g, b]: [u8; 3]) {
    let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.);
    c.set_source_rgb(r, g, b)
}
fn fill(c: &gtk::cairo::Context, color: [u8; 3], x: f64, y: f64, w: f64, h: f64) {
    ink(c, color);
    c.rectangle(x, y, w, h);
    let _ = c.fill();
}
/// The frame behind the switch: `top` and `end` say how much of it this piece is.
fn ground(p: &Player, c: &gtk::cairo::Context, (w, y, h): (f64, f64, f64)) -> [u8; 3] {
    let whole = f64::from(TITLE + HIGH);
    if p.classic {
        let g = gtk::cairo::LinearGradient::new(0., -y, 0., whole - y);
        for (at, [r, g_, b]) in [(0., [0x4a, 0x4b, 0x63]), (1., [0x2c, 0x2d, 0x40])] {
            let [r, g_, b] = [r, g_, b].map(|v: i32| f64::from(v) / 255.);
            g.add_color_stop_rgb(at, r, g_, b)
        }
        let _ = c.set_source(&g);
        c.rectangle(0., 0., w, h);
        let _ = c.fill();
        [0x7a, 0x7d, 0x96]
    } else {
        fill(c, p.art.look.colors["winBg"], 0., 0., w, h);
        p.art.look.colors["divider"]
    }
}
fn words(c: &gtk::cairo::Context, text: &str, size: f64, apart: f64) -> skin::Words {
    use gtk::pango;
    let mut font = pango::FontDescription::from_string("Lucida Console,Consolas,monospace bold");
    font.set_absolute_size(size * f64::from(pango::SCALE));
    let mut w = skin::Words::of(c, text, &font);
    let list = pango::AttrList::new();
    list.insert(pango::AttrInt::new_letter_spacing(
        (apart * f64::from(pango::SCALE)) as i32,
    ));
    w.layout.set_attributes(Some(&list));
    w.width = f64::from(w.layout.size().0) / f64::from(pango::SCALE);
    w
}
fn draw_title(p: &Player, c: &gtk::cairo::Context, w: f64) {
    let edge = ground(p, c, (w, 0., f64::from(TITLE)));
    fill(c, [0; 3], 0., 0., w, 1.);
    fill(c, [0; 3], 0., 0., 1., f64::from(TITLE));
    fill(c, [0; 3], w - 1., 0., 1., f64::from(TITLE));
    fill(c, edge, 1., 1., w - 2., 1.);
    fill(c, edge, 1., 1., 1., f64::from(TITLE));
    let text = words(c, "MUSIC SERVICE", 7., 1.);
    ink(
        c,
        if p.classic {
            [0xd6, 0xc8, 0x9a]
        } else {
            p.art.look.colors["winText"]
        },
    );
    text.show(c, (w - text.width) / 2., 12.5)
}
fn draw_part(
    p: &Player,
    c: &gtk::cairo::Context,
    (svc, on, lit): (usize, bool, bool),
    (place, count): (usize, usize),
    (w, knob): (f64, f64),
) {
    let (first, last) = (place == 0, place + 1 == count);
    let (left, high) = (if first { 5. } else { 0. }, f64::from(HIGH));
    let wide = w - left - if last { 5. } else { 0. };
    let edge = ground(p, c, (w, f64::from(TITLE), high));
    // The groove, and the light at its lower and right side.
    fill(c, [0; 3], left, 0., wide, 17.);
    fill(c, edge, left, 17., wide, 1.);
    if last {
        fill(c, edge, left + wide, 1., 1., 17.);
        fill(c, [0; 3], w - 1., 0., 1., high)
    }
    if first {
        fill(c, [0; 3], 0., 0., 1., high);
        fill(c, edge, 1., 0., 1., high - 1.)
    }
    fill(c, [0; 3], 0., high - 1., w, 1.);
    // The part of the knob that is over this service.
    let _ = c.save();
    c.rectangle(left, 0., wide, 18.);
    c.clip();
    let x = left + (knob - place as f64) * wide + 1.;
    let g = gtk::cairo::LinearGradient::new(0., 1., 0., 16.);
    g.add_color_stop_rgb(0., 0.373, 0.384, 0.471);
    g.add_color_stop_rgb(1., 0.204, 0.212, 0.29);
    let _ = c.set_source(&g);
    c.rectangle(x, 1., wide - 2., 15.);
    let _ = c.fill();
    fill(c, [0x9a, 0x9d, 0xb6], x, 1., wide - 2., 1.);
    fill(c, [0x9a, 0x9d, 0xb6], x, 1., 1., 15.);
    let _ = c.restore();
    let text = words(c, SHORT[svc], 8., 0.5);
    let x = left + (wide - text.width) / 2.;
    if on {
        // Its own colour, with a little light around it.
        for (dx, dy) in [(-1., 0.), (1., 0.), (0., -1.), (0., 1.)] {
            let _ = c.save();
            skin::accent(c, svc);
            c.push_group();
            text.show(c, x + dx, 11.5 + dy);
            if c.pop_group_to_source().is_ok() {
                let _ = c.paint_with_alpha(0.14);
            }
            let _ = c.restore();
        }
        skin::accent(c, svc)
    } else {
        ink(
            c,
            if lit {
                [0xff; 3]
            } else {
                [0x6a, 0x6c, 0x80]
            },
        )
    }
    text.show(c, x, 11.5)
}
#[test]
fn at_least_one_service_stays() {
    assert_eq!(ticked(&[], SP).unwrap().len(), NAMES.len() - 1);
    assert_eq!(ticked(&[SP, 5], 5), Some(vec![SP]));
    assert_eq!(ticked(&[SP], 5), Some(vec![SP, 5]));
    assert_eq!(ticked(&[SP], SP), None);
}
