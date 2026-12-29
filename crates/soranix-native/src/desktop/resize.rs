use super::*;
use gtk::gdk;

pub struct Panel {
    pub(super) fixed: gtk::Fixed,
    initial: (i32, i32),
    children: Vec<(gtk::Widget, i32, i32, i32, i32)>,
    pub grip: gtk::EventBox,
}

/// The library was laid out 6 pixels from both edges. A skin's frame can be wider: what lies on it
/// moves in or gets narrower. `at`: where it was before the window was resized, `sides`: how much
/// more room the frame takes. Gives its new place and width.
fn inside_frame((at, y): (i32, i32), (x, cw): (i32, i32), base: i32, sides: (i32, i32)) -> (i32, i32) {
    let (left, right) = sides;
    if at < 20 {
        (x + left, cw - left)
    } else if y >= 435 || at < 212 || (y == 31 && cw == 30) {
        // (the songs begin at 212 or 255; left of that only the end of the side bar)
        (x, cw)
    } else if at > base - 115 || (y == 66 && at >= base - library::HEADER_RIGHT) {
        (x - right, cw)
    } else {
        (x, cw - right)
    }
}
#[test]
fn the_library_stays_inside_a_wide_frame() {
    let put = |at, y, cw| inside_frame((at, y), (at, cw), 900, (8, 8));
    // the side bar, and the button at its end
    assert_eq!(put(6, 110, 239), (14, 231));
    assert_eq!(put(205, 35, 36), (205, 36));
    // the way back stays where it is
    assert_eq!(put(255, 31, 30), (255, 30));
    // the title of the page keeps its distance from the buttons after it
    assert_eq!(put(255, 64, 495), (255, 487));
    // the search box makes room for its button; the songs end before the frame
    assert_eq!(put(291, 31, 491), (291, 483));
    assert_eq!([put(786, 31, 28), put(818, 31, 73)], [(778, 28), (810, 73)]);
    assert_eq!(put(255, 101, 639), (255, 631));
    // the header's buttons move together, the footer has the frame's room already
    assert_eq!([put(756, 66, 30), put(792, 66, 101)], [(748, 30), (784, 101)]);
    assert_eq!(put(255, 441, 54), (255, 54));
}

fn library_footer_shift(frame: Option<i32>) -> i32 {
    // The original layout ends six pixels above the window edge.
    frame.map_or(0, |bottom| (bottom + 2 - 6).max(0))
}

#[test]
fn skin_frame_library_footer_reserves_the_bottom_trim() {
    assert_eq!(library_footer_shift(None), 0);
    assert_eq!(library_footer_shift(Some(4)), 0);
    for frame in [14, 24, 38] {
        let shift = library_footer_shift(Some(frame));
        assert_eq!(441 + 23 - shift + 2, 470 - frame);
        assert_eq!(110 + 354 - shift + 2, 470 - frame);
    }
}

pub fn draw_grip(p: &Player, c: &gtk::cairo::Context, width: i32, height: i32) {
    if p.classic {
        // Two slanted lines, as in Electron Soranix.
        c.set_source_rgb(0x9a as f64 / 255., 0x9d as f64 / 255., 0xb8 as f64 / 255.);
        for y in 5..=20 {
            for x in 5..=20 {
                if matches!(x + y, 15..=17 | 22..=25) {
                    c.rectangle((width - x) as f64, (height - y) as f64, 1., 1.)
                }
            }
        }
        let _ = c.fill();
        return;
    }
    let (hi, lo) = {
        let pal = skin::palette(&p.art);
        let mix = |x: u8, y: u8| ((x as u16 * 2 + y as u16) / 3).min(255) as u8;
        let hi = [
            mix(pal.border_hi[0], pal.label[0]),
            mix(pal.border_hi[1], pal.label[1]),
            mix(pal.border_hi[2], pal.label[2]),
        ];
        (hi, pal.border_lo)
    };
    let _ = c.save();
    c.translate((width - 18) as f64, (height - 18) as f64);
    c.set_line_cap(gtk::cairo::LineCap::Round);
    for offset in [4.5, 9.0, 13.5] {
        c.set_source_rgba(
            lo[0] as f64 / 255.,
            lo[1] as f64 / 255.,
            lo[2] as f64 / 255.,
            0.65,
        );
        c.set_line_width(1.3);
        c.move_to(offset + 1., 17.);
        c.line_to(17., offset + 1.);
        let _ = c.stroke();

        c.set_source_rgba(
            hi[0] as f64 / 255.,
            hi[1] as f64 / 255.,
            hi[2] as f64 / 255.,
            0.88,
        );
        c.set_line_width(1.4);
        c.move_to(offset, 16.5);
        c.line_to(16.5, offset);
        let _ = c.stroke();
    }
    let _ = c.restore();
}

impl Panel {
    /// The handle goes to the corner of a window of this size.
    pub(super) fn corner(&self, w: i32, h: i32) {
        self.fixed.move_(&self.grip, w - 18, h - 18)
    }
}
impl App {
    pub fn install_grip(self: &Rc<Self>, i: usize, f: &gtk::Fixed) {
        let view = &self.views[i];
        let initial = (view.width_request(), view.height_request());
        let children = f
            .children()
            .into_iter()
            .filter(|w| w != view)
            .map(|w| {
                let x = f.child_property(&w, "x");
                let y = f.child_property(&w, "y");
                let (width, height) = (w.width_request(), w.height_request());
                (w, x, y, width, height)
            })
            .collect();
        let grip = gtk::EventBox::new();
        grip.set_visible_window(false);
        grip.set_above_child(true);
        grip.set_tooltip_text(Some(if i == 0 {
            "Drag to scale player"
        } else {
            "Drag to resize"
        }));
        put(f, &grip, initial.0 - 18, initial.1 - 18, 18, 18);
        grip.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON1_MOTION_MASK
                | gdk::EventMask::ENTER_NOTIFY_MASK,
        );
        let a = Rc::downgrade(self);
        grip.connect_enter_notify_event(move |_, e| {
            if let (Some(w), Some(a)) = (e.window(), a.upgrade()) {
                a.grip_cursor(&w)
            }
            glib::Propagation::Proceed
        });
        let origin = Rc::new(Cell::new((0, 0)));
        let start = origin.clone();
        // What hangs on the player when its corner is taken, and how big the player is then.
        let docked: Rc<RefCell<Option<(dock::Docked, i32, i32)>>> = Default::default();
        let (hold, weak) = (docked.clone(), Rc::downgrade(self));
        let v = view.clone();
        grip.connect_button_press_event(move |_, e| {
            let (x, y) = e.root();
            let (w, h) = (v.width_request(), v.height_request());
            if let Some(a) = weak.upgrade().filter(|_| i == 0) {
                hold.replace(Some((a.docked(0), w, h)));
            }
            start.set((w - x as i32, h - y as i32));
            glib::Propagation::Stop
        });
        let v0 = view.clone();
        let weak = Rc::downgrade(self);
        grip.connect_motion_notify_event(move |_, e| {
            if !e.state().contains(gdk::ModifierType::BUTTON1_MASK) {
                return glib::Propagation::Proceed;
            }
            let (x, y) = e.root();
            let (dx, dy) = origin.get();
            if let Some(a) = weak.upgrade() {
                let mut width = x as i32 + dx;
                let height = y as i32 + dy;
                if i == 0
                    && (width - v0.width_request()).abs() < (height - v0.height_request()).abs()
                {
                    width = height * 275 / 116;
                }
                let (width, height) = a.snap_size(i, width, height);
                a.resize_panel(i, width, height);
                if let Some((docked, w, h)) = docked.borrow().as_ref().filter(|_| i == 0) {
                    a.follow(docked, v0.width_request() - w, v0.height_request() - h)
                }
            }
            glib::Propagation::Stop
        });
        self.panels.borrow_mut().insert(
            i,
            Panel {
                fixed: f.clone(),
                initial,
                children,
                grip,
            },
        );
    }
    /// How much more than the library's 6 pixels the frame of this skin takes, left and right.
    pub(super) fn frame_sides(&self) -> (i32, i32) {
        let p = self.p.borrow();
        let more = |key: &str| match p.classic {
            true => 0,
            false => p.art.get(key).map_or(0, |s| (s.w + 2 - 6).max(0)),
        };
        (more("gL"), more("gR"))
    }
    pub fn resize_panel(&self, i: usize, width: i32, height: i32) {
        self.resize_panel_on(i, width, height, self.area_of(i));
    }
    pub(super) fn resize_panel_on(&self, i: usize, width: i32, height: i32, screen: gdk::Rectangle) {
        if i == 0 && self.is_modern() {
            self.modern.base.set(width.clamp(275, (screen.width() - 20).max(275)));
            return self.fit_modern();
        }
        let panels = self.panels.borrow();
        let Some(panel) = panels.get(&i) else { return };
        let (bw, bh) = panel.initial;
        let (mw, mh) = match i {
            0 => (275, 116),
            2 => (550, 222),
            3 => (720, 320),
            5 => (320, 240),
            _ => (300, 420),
        };
        let mut w = width.clamp(mw, screen.width().max(mw));
        let mut h = height.clamp(mh, screen.height().max(mh));
        if i == 0 {
            w = w.min(1375).min((screen.height() * 275 / 116).max(mw));
            h = (w * 116 + 137) / 275;
        }
        let (classic, footer) = {
            let p = self.p.borrow();
            (p.classic, (!p.classic).then(|| p.art.look.bottom.unwrap_or(14)))
        };
        // A frame made from the playlist has a line under its title bar: what stood there moves down.
        let lead = if !classic && self.p.borrow().art.look.from_list { 7 } else { 0 };
        // The buttons of Now Playing end 19 pixels above the edge: a skin's frame can be higher.
        let under = lead + footer.map_or(0, |f| (f + 4 - 19).max(0));
        if i == 6 {
            (w, h) = self.now.fit((width, height), (screen.width(), screen.height()), under);
        }
        let (dx, dy) = (w - bw, h - bh);
        let sides = self.frame_sides();
        for (child, x, y, cw, ch) in &panel.children {
            let at = *x;
            let row = *y;
            let (mut x, mut y, mut cw, mut ch) = (*x, *y, *cw, *ch);
            match i {
                2 => {
                    cw += dx;
                    ch += dy;
                    if !classic {
                        // A skin's bar is 20 pixels high, twice as big.
                        y += 10;
                        ch -= 10
                    }
                }
                3 => {
                    let dy = dy - library_footer_shift(footer);
                    if child.widget_name() == "sp-login-scroll" {
                        x += sides.0;
                        cw += dx - sides.0 - sides.1;
                        ch += dy;
                    } else {
                        // The service's name ends where the buttons beside it begin.
                        if (x, y) == (10, 35) {
                            cw -= self.list_buttons_room()
                        }
                        // The buttons that only the music on this computer has.
                        const ROW: i32 = 40;
                        if self.svc() != 0 && x == 6 {
                            if y == 31 {
                                ch -= ROW
                            } else {
                                (y, ch) = (y - ROW, ch + ROW)
                            }
                        }
                        let header_button = y == 66 && x >= bw - library::HEADER_RIGHT;
                        if x > bw - 115 || header_button {
                            x += dx;
                        } else if (x + cw >= bw - 230 || matches!(y, 64 | 81)) && x > 190 {
                            cw += dx;
                        }
                        // The button to the Now Playing window is wide: what is on its left
                        // makes room.
                        if child.widget_name() == "now" {
                            x -= now_button::MORE;
                            cw += now_button::MORE
                        } else if header_button {
                            x -= now_button::MORE
                        } else if matches!(y, 64 | 81) && at > 190 {
                            cw -= now_button::MORE
                        }
                        if y >= 435 {
                            y += dy;
                        } else if ch > 300 {
                            ch += dy;
                        }
                        (x, cw) = inside_frame((at, row), (x, cw), bw, sides);
                        // (the first row, close to the second one already)
                        if (31..34).contains(&row) && ch < 40 || row == 35 && self.svc() != 0 {
                            y += lead / 2
                        }
                    }
                }
                5 => y = visual::visual_footer(h, footer).2,
                6 => {
                    // GEN draws 11 pixels on the left and 8 on the right.
                    // Keep both toolbars and the content inside the wider rail.
                    use super::now::{GAP, INSET};
                    let inner = w - 2 * INSET;
                    let media = self.now.media();
                    let lyrics = self.now.lyrics.get();
                    let beside = media && lyrics && self.now.beside.get();
                    let square = if beside { h - 132 - under } else { inner };
                    let (wide, art_height) = self.now.picture_size(square);
                    let top = 60 + art_height;
                    // Where the lyrics are, and what is below them.
                    let (left, words, below) = if beside {
                        (INSET + wide + GAP, 60, 60 + square + 8)
                    } else {
                        (INSET, top + 56, h - 42 - under)
                    };
                    // The button that puts the lyrics below the cover, or beside it.
                    let turn = if media && lyrics { 30 } else { 0 };
                    let show = match y {
                        29 => {
                            (x, y) = (w - INSET - cw, 30);
                            turn > 0
                        }
                        30 => {
                            let index = (x - 6) / 85;
                            let svc = self.svc();
                            let row = [
                                (0, "Cover art"),
                                (1, "Lyrics"),
                                (2, "Video"),
                                (3, "Comments"),
                            ];
                            let row = row.map(|(n, name)| {
                                let on = n < 2 || svc == YT || (svc == 5 && n == 3);
                                (n, if on { ui::button_width(name) + 4 } else { 0 })
                            });
                            let all: i32 = row.iter().map(|b| b.1).sum();
                            let room = inner - if w >= 460 { 72 } else { 0 } - turn;
                            let fit = |width: i32| width * room.min(all) / all;
                            let before = row.iter().filter(|b| b.0 < index).map(|b| b.1).sum();
                            x = INSET + fit(before);
                            cw = fit(row[index as usize].1) - 4;
                            cw > 0
                        }
                        31 => {
                            x = w - INSET - cw - turn;
                            lyrics && w >= 460
                        }
                        60 => {
                            x = INSET;
                            cw = wide;
                            ch = art_height;
                            media
                        }
                        269 | 295 => {
                            y = top + 4 + (y - 269);
                            x = INSET + 2;
                            cw = wide - 4;
                            if ch == 24 && y == top + 4 && self.thumbs.shown.get() {
                                cw -= 62
                            }
                            true
                        }
                        // The thumbs, at the end of the song's name.
                        270 => {
                            y = top + 5;
                            x = INSET + wide - if x < 430 { 56 } else { 26 };
                            self.thumbs.shown.get()
                        }
                        320 => {
                            (x, y) = (left, words);
                            (cw, ch) = (square, square);
                            lyrics
                        }
                        468 => {
                            y = below;
                            ch = 23;
                            let (offset, width) = if square < 338 {
                                match x {
                                    6 => (0, 22),
                                    38 => (23, 44),
                                    96 => (91, 44),
                                    148 => (68, 22),
                                    180 => (136, 88),
                                    _ => (225, 55),
                                }
                            } else {
                                (x - 6, cw)
                            };
                            x = left + offset;
                            cw = width;
                            lyrics
                        }
                        _ => true,
                    };
                    y += lead;
                    child.set_visible(show);
                }
                _ => {}
            }
            child.set_size_request(cw.max(1), ch.max(1));
            panel.fixed.move_(child, x, y);
        }
        panel.fixed.move_(&panel.grip, w - 18, h - 18);
        self.views[i].set_size_request(w, h);
        if i == 3 {
            self.fit_tabs(w);
            self.lib.place_footer();
            self.fit_service_name()
        }
        self.windows[i].resize(w, h);
        self.views[i].queue_draw();
        if matches!(i, 0 | 4) {
            self.apply_window_shapes();
        }
    }
}
