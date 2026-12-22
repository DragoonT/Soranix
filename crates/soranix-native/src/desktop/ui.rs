use super::*;
use gtk::{cairo, CellRendererText, ListStore, ScrolledWindow, TreeView, TreeViewColumn};
pub struct Table {
    pub tree: TreeView,
    pub scroll: ScrolledWindow,
    model: ListStore,
    full: bool,
    /// What the rows show, to change only those that differ.
    shown: RefCell<Vec<Row>>,
    current: Rc<Cell<Option<usize>>>,
    /// The skin's colours for the rows and for the song that plays.
    tint: Rc<RefCell<Option<[String; 2]>>>,
}
#[derive(Clone, PartialEq)]
struct Row {
    service: usize,
    dur: u64,
    text: [String; 3],
    /// Which picture belongs to it.
    pic: String,
}
pub fn duration(ms: u64) -> String {
    let s = ms / 1000;
    match (s / 3600, s / 60 % 60, s % 60) {
        _ if ms == 0 => String::new(),
        (0, m, s) => format!("{m}:{s:02}"),
        (h, m, s) => format!("{h}:{m:02}:{s:02}"),
    }
}
impl Table {
    pub fn new(full: bool) -> Self {
        let mut types = vec![String::static_type(); 5];
        types.push(gtk::gdk_pixbuf::Pixbuf::static_type());
        types.push(String::static_type());
        let model = ListStore::new(&types);
        let tree = TreeView::with_model(&model);
        let current = Rc::new(Cell::new(None));
        let tint: Rc<RefCell<Option<[String; 2]>>> = Default::default();
        if !full {
            tree.set_widget_name("playlist");
        }
        tree.set_headers_visible(full);
        tree.set_enable_search(false);
        tree.selection().set_mode(gtk::SelectionMode::Multiple);
        let widths = if full {
            [72, 110, 112, 110, 65]
        } else {
            [22, 370, 0, 0, 60]
        };
        for (i, name) in ["#", "Title", "Artist", "Album", "Time"].iter().enumerate() {
            if widths[i] == 0 {
                continue;
            }
            let col = TreeViewColumn::new();
            if full && i == 0 {
                let image = gtk::CellRendererPixbuf::new();
                image.set_fixed_size(32, 21);
                gtk::prelude::TreeViewColumnExt::pack_start(&col, &image, false);
                gtk::prelude::TreeViewColumnExt::add_attribute(&col, &image, "pixbuf", 5);
            }
            let r = CellRendererText::new();
            r.set_ypad(1);
            r.set_ellipsize(gtk::pango::EllipsizeMode::End);
            if i == 0 || i == 4 {
                r.set_xalign(1.)
            }
            gtk::prelude::TreeViewColumnExt::pack_start(&col, &r, true);
            let (now, tint) = (current.clone(), tint.clone());
            gtk::prelude::TreeViewColumnExt::set_cell_data_func(
                &col,
                &r,
                Some(Box::new(move |_, cell, model, iter| {
                    // Numbers come from the row's place: moving a row changes no other row.
                    let row = model.path(iter).and_then(|p| p.indices().first().copied());
                    if i == 0 {
                        let n = row.unwrap_or(0) + 1;
                        let dot = if full { "" } else { "." };
                        cell.set_property("text", format!("{n}{dot}"));
                    } else {
                        let text: Option<String> = model.value(iter, i as i32).get().ok().flatten();
                        cell.set_property("text", text.unwrap_or_default());
                    }
                    if !full {
                        let on = now.get().is_some() && row.map(|r| r as usize) == now.get();
                        if let Some(own) = &*tint.borrow() {
                            cell.set_property("foreground", &own[on as usize]);
                        } else if on {
                            cell.set_property("foreground", "#ffffff");
                        } else {
                            let c: Option<String> = model.value(iter, 6).get().ok().flatten();
                            cell.set_property("foreground", c.unwrap_or_default());
                        }
                    }
                })),
            );
            col.set_title(name);
            col.set_sizing(gtk::TreeViewColumnSizing::Fixed);
            col.set_fixed_width(widths[i]);
            col.set_resizable(full);
            if i == 1 || (full && (i == 2 || i == 3)) {
                col.set_expand(true)
            }
            tree.append_column(&col);
        }
        // The numbers need their room again once the list has the window's font.
        let list = model.clone();
        tree.connect_style_updated(move |tree| {
            Self::fit_numbers(tree, full, list.iter_n_children(None) as usize)
        });
        // Every row is as high as the first one, so long lists need no measuring.
        tree.set_fixed_height_mode(true);
        let scroll = ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.add(&tree);
        Self {
            tree,
            scroll,
            model,
            full,
            shown: Default::default(),
            current,
            tint,
        }
    }
    pub fn fill(&self, ts: &[Track]) {
        self.fill_indices(ts, &(0..ts.len()).collect::<Vec<_>>())
    }
    fn row(&self, t: &Track) -> Row {
        let name = if self.full {
            t.title.clone()
        } else {
            t.label()
        };
        let small = if t.thumb.is_empty() {
            &t.cover
        } else {
            &t.thumb
        };
        Row {
            service: t.service,
            dur: t.dur,
            text: [name, t.artist.clone(), t.album.clone()],
            pic: small.clone(),
        }
    }
    fn values(row: &Row) -> [(u32, String); 5] {
        let [name, artist, album] = row.text.clone();
        let color = COLORS.get(row.service).copied().unwrap_or(COLORS[0]);
        [
            (1, name),
            (2, artist),
            (3, album),
            (4, duration(row.dur)),
            (6, color.into()),
        ]
    }
    /// Room for the highest number in front of the rows.
    fn fit_numbers(tree: &TreeView, full: bool, rows: usize) {
        let widest = "0".repeat(rows.to_string().len()) + if full { "" } else { "." };
        let text = tree.create_pango_layout(Some(&widest)).pixel_size().0;
        let least = if full { 32 + text + 12 } else { text + 8 };
        if let Some(col) = tree.column(0) {
            let width = least.max(if full { 72 } else { 22 });
            // (a wider one is the user's own choice)
            if col.fixed_width() < width || (!full && col.fixed_width() != width) {
                col.set_fixed_width(width)
            }
        }
    }
    /// Show these songs. Only the rows between the part that stayed the same at the top and
    /// the part that stayed the same at the bottom are written.
    pub fn fill_indices(&self, ts: &[Track], indices: &[usize]) {
        let rows: Vec<Row> = indices.iter().map(|&i| self.row(&ts[i])).collect();
        Self::fit_numbers(&self.tree, self.full, rows.len());
        let mut shown = self.shown.borrow_mut();
        let top = shown.iter().zip(&rows).take_while(|(a, b)| a == b).count();
        let end = shown[top..]
            .iter()
            .rev()
            .zip(rows[top..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let (gone, new) = (shown.len() - top - end, &rows[top..rows.len() - end]);
        if let ([row], 1) = (new, gone) {
            // One song got other tags: written in place, or the row would lose its selection.
            if let Some(iter) = self.model.iter_nth_child(None, top as i32) {
                for (c, v) in Self::values(row) {
                    self.model.set_value(&iter, c, &v.to_value());
                }
                if shown[top].pic != row.pic {
                    let none = None::<gtk::gdk_pixbuf::Pixbuf>;
                    self.model.set_value(&iter, 5, &none.to_value());
                }
            }
            *shown = rows;
            return;
        }
        // For a whole new list it is faster to work on the model while nothing shows it.
        let swap = gone + new.len() > 200;
        if swap {
            self.tree.set_model(gtk::TreeModel::NONE);
        }
        if gone == shown.len() {
            self.model.clear();
        } else if let Some(iter) = self.model.iter_nth_child(None, top as i32) {
            for _ in 0..gone {
                if !self.model.remove(&iter) {
                    break;
                }
            }
        }
        for (i, row) in new.iter().enumerate() {
            let v = Self::values(row);
            let v = v
                .each_ref()
                .map(|(c, s)| (*c, s as &dyn glib::value::ToValue));
            self.model.insert_with_values(Some((top + i) as u32), &v);
        }
        if swap {
            self.tree.set_model(Some(&self.model));
        }
        *shown = rows;
    }
    /// Change the text of one row.
    pub fn set_row(&self, i: usize, t: &Track) {
        let row = self.row(t);
        if let Some(iter) = self.model.iter_nth_child(None, i as i32) {
            for (c, v) in Self::values(&row) {
                self.model.set_value(&iter, c, &v.to_value());
            }
            if let Some(old) = self.shown.borrow_mut().get_mut(i) {
                *old = row
            }
        }
    }
    pub fn set_picture(&self, i: usize, pic: &gtk::gdk_pixbuf::Pixbuf) {
        if let Some(iter) = self.model.iter_nth_child(None, i as i32) {
            self.model.set_value(&iter, 5, &pic.to_value());
        }
    }
    pub fn set_tint(&self, colors: Option<[String; 2]>) {
        if *self.tint.borrow() != colors {
            self.tint.replace(colors);
            self.tree.queue_draw()
        }
    }
    pub fn current(&self) -> Option<usize> {
        self.current.get()
    }
    pub fn set_current(&self, i: Option<usize>) {
        if self.current.replace(i) != i {
            self.tree.queue_draw()
        }
    }
    pub fn selected(&self) -> Vec<usize> {
        self.tree
            .selection()
            .selected_rows()
            .0
            .iter()
            .filter_map(|p| p.indices().first().map(|i| *i as usize))
            .collect()
    }
    pub fn select(&self, i: usize) {
        self.tree.selection().unselect_all();
        let path = gtk::TreePath::from_indicesv(&[i as i32]);
        self.tree.selection().select_path(&path);
        self.tree
            .scroll_to_cell(Some(&path), TreeViewColumn::NONE, false, 0., 0.)
    }
}
pub fn button(label: &str, f: impl Fn() + 'static) -> gtk::Button {
    let b = plain_button(label, f);
    classic_button(&b);
    b
}
pub fn plain_button(label: &str, f: impl Fn() + 'static) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    b.connect_clicked(move |_| f());
    b
}
pub fn put(container: &gtk::Fixed, widget: &impl IsA<gtk::Widget>, x: i32, y: i32, w: i32, h: i32) {
    widget.set_size_request(w, h);
    container.put(widget, x, y)
}
pub fn menu(actions: Vec<(String, Box<dyn Fn()>)>) {
    popup::show(built(actions))
}
pub fn built(actions: Vec<(String, Box<dyn Fn()>)>) -> gtk::Menu {
    let m = popup::popup();
    for (name, cb) in actions {
        let item = gtk::MenuItem::with_label(&name);
        item.connect_activate(move |_| cb());
        m.append(&item)
    }
    m
}
pub type Actions = Vec<(String, Box<dyn Fn()>)>;
pub fn frame(p: &Player, c: &cairo::Context, title: &str, w: i32, h: i32) {
    if p.classic && w > 275 {
        return super::classic::frame(p, c, title, w, h);
    }
    let pal = skin::palette(&p.art);
    let rgb = |[r, g, b]: [u8; 3]| (r as f64 / 255., g as f64 / 255., b as f64 / 255.);
    if p.art.contains_key("gen") {
        let b = skin::blitter(&p.art, c);
        for i in (0..w).step_by(25) {
            b("gen", 104, 0, 25, 20, i, 0);
            b("gen", 127, 72, 25, 14, i, h - 14)
        }
        for i in (20..h - 14).step_by(29) {
            b("gen", 127, 42, 11, 29, 0, i);
            b("gen", 139, 42, 8, 29, w - 8, i)
        }
        b("gen", 0, 0, 25, 20, 0, 0);
        b("gen", 130, 0, 25, 20, w - 25, 0);
        b("gen", 0, 42, 125, 14, 0, h - 14);
        b("gen", 0, 57, 125, 14, w - 125, h - 14);
        b("gen", 148, 42, 9, 9, w - 11, 3);
        c.select_font_face("Arial", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        c.set_font_size(if w > 275 { 14. } else { 9. });
        let width = c.text_extents(title).map(|t| t.width()).unwrap_or(100.);
        let x = (w as f64 - width) / 2.;
        let (pr, pg, pb) = rgb(pal.panel);
        c.set_source_rgb(pr * 0.72, pg * 0.72, pb * 0.72);
        c.rectangle(x - 6., 1., width + 12., if w > 275 { 20. } else { 12. });
        let _ = c.fill();
        let (lr, lg, lb) = rgb(pal.label);
        c.set_source_rgb(lr, lg, lb);
        c.move_to(x, if w > 275 { 16. } else { 12. });
        let _ = c.show_text(title);
        return;
    }
    // Skin has no gen.bmp: draw a matching beveled frame from its sampled palette.
    let (pr, pg, pb) = rgb(pal.panel);
    let (hr, hg, hb) = rgb(pal.head);
    let (hir, hig, hib) = rgb(pal.border_hi);
    let (lor, log, lob) = rgb(pal.border_lo);
    let (lr, lg, lb) = rgb(pal.label);
    let wf = w as f64;
    let hf = h as f64;
    // Outer body fill (titlebar + rails + bottom bar)
    c.set_source_rgb(pr, pg, pb);
    c.rectangle(0., 0., wf, 20.);
    c.rectangle(0., 20., 11., (hf - 34.).max(0.));
    c.rectangle(wf - 8., 20., 8., (hf - 34.).max(0.));
    c.rectangle(0., hf - 14., wf, 14.);
    let _ = c.fill();
    // Titlebar subtle gradient
    let grad = cairo::LinearGradient::new(0., 0., 0., 20.);
    grad.add_color_stop_rgb(0., hir * 0.85, hig * 0.85, hib * 0.85);
    grad.add_color_stop_rgb(0.45, hr, hg, hb);
    grad.add_color_stop_rgb(1., lor * 0.9, log * 0.9, lob * 0.9);
    let _ = c.set_source(&grad);
    c.rectangle(1., 1., wf - 2., 18.);
    let _ = c.fill();
    // Outer 3D bevel
    c.set_line_width(1.);
    c.set_source_rgb(hir, hig, hib);
    c.move_to(0.5, hf - 0.5);
    c.line_to(0.5, 0.5);
    c.line_to(wf - 0.5, 0.5);
    let _ = c.stroke();
    c.set_source_rgb(lor, log, lob);
    c.move_to(wf - 0.5, 0.5);
    c.line_to(wf - 0.5, hf - 0.5);
    c.line_to(0.5, hf - 0.5);
    let _ = c.stroke();
    // Title text + Winamp-style decorative horizontal bars
    c.select_font_face("Arial", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    c.set_font_size(if w > 275 { 13. } else { 9. });
    let width = c.text_extents(title).map(|t| t.width()).unwrap_or(100.);
    let tx = (wf - width) / 2.;
    for (x0, x1) in [(12., tx - 10.), (tx + width + 10., wf - 18.)] {
        if x1 > x0 + 6. {
            for dy in [6.5, 10.5, 14.5] {
                c.set_source_rgb(hir, hig, hib);
                c.move_to(x0, dy);
                c.line_to(x1, dy);
                let _ = c.stroke();
                c.set_source_rgb(lor, log, lob);
                c.move_to(x0, dy + 1.);
                c.line_to(x1, dy + 1.);
                let _ = c.stroke();
            }
        }
    }
    c.set_source_rgb(lr, lg, lb);
    c.move_to(tx, if w > 275 { 15. } else { 12. });
    let _ = c.show_text(title);
    // Beveled close button at (w - 11, 3, 9, 9)
    let bx = wf - 12.;
    c.set_source_rgb(pr, pg, pb);
    c.rectangle(bx, 4., 9., 9.);
    let _ = c.fill();
    c.set_source_rgb(hir, hig, hib);
    c.rectangle(bx + 0.5, 4.5, 8., 8.);
    let _ = c.stroke();
    c.set_source_rgb(lr, lg, lb);
    c.move_to(bx + 2.5, 6.5);
    c.line_to(bx + 6.5, 10.5);
    c.move_to(bx + 6.5, 6.5);
    c.line_to(bx + 2.5, 10.5);
    let _ = c.stroke();
}
pub fn workarea() -> gtk::gdk::Rectangle {
    gtk::gdk::Display::default()
        .and_then(|d| d.primary_monitor().or_else(|| d.monitor(0)))
        .map(|m| m.workarea())
        .unwrap_or_else(|| gtk::gdk::Rectangle::new(0, 0, 1366, 768))
}
/// The screen a rectangle is on (the most of it), or the nearest one: its usable part.
pub(super) fn area_at(x: i32, y: i32, w: i32, h: i32) -> gtk::gdk::Rectangle {
    let Some(d) = gtk::gdk::Display::default() else {
        return workarea();
    };
    (0..d.n_monitors())
        .filter_map(|n| d.monitor(n))
        .map(|m| m.workarea())
        .max_by_key(|r| {
            let wide = (x + w).min(r.x() + r.width()) - x.max(r.x());
            let high = (y + h).min(r.y() + r.height()) - y.max(r.y());
            if wide > 0 && high > 0 {
                wide as i64 * high as i64
            } else {
                // Off this screen: the further, the less it counts.
                wide.min(0) as i64 + high.min(0) as i64
            }
        })
        .unwrap_or_else(workarea)
}
impl App {
    pub(super) fn area_of(&self, i: usize) -> gtk::gdk::Rectangle {
        let w = &self.windows[i];
        if !w.is_visible() {
            return workarea();
        }
        let (x, y) = w.position();
        area_at(
            x,
            y,
            self.views[i].width_request(),
            self.views[i].height_request(),
        )
    }
    /// A screen was unplugged or got another size: bring back windows nobody can reach.
    pub(super) fn rescue(&self) {
        for (i, w) in self.windows.iter().enumerate() {
            if !w.is_visible() {
                continue;
            }
            let (x, y) = w.position();
            let (wide, high) = (
                self.views[i].width_request(),
                self.views[i].height_request(),
            );
            let r = area_at(x, y, wide, high);
            // The title bar has to stay in reach of the mouse.
            let seen = (x + wide).min(r.x() + r.width()) - x.max(r.x());
            if seen < 60 || y < r.y() || y > r.y() + r.height() - 20 {
                w.move_(
                    x.clamp(r.x(), r.x() + (r.width() - wide).max(0)),
                    y.clamp(r.y(), r.y() + (r.height() - high).max(0)),
                )
            }
        }
    }
    pub fn apply_window_shapes(&self) {
        let p = self.p.borrow();
        let rolled = self.rolls.borrow();
        for (idx, polys, base_h) in [
            (
                0usize,
                if p.shaded {
                    &p.regions.windowshade
                } else {
                    &p.regions.normal
                },
                if p.shaded { 14 } else { 116 },
            ),
            (
                4usize,
                if rolled.contains_key(&4) {
                    &p.regions.equalizer_ws
                } else {
                    &p.regions.equalizer
                },
                if rolled.contains_key(&4) { 14 } else { 116 },
            ),
        ] {
            let Some(win) = self.windows.get(idx) else {
                continue;
            };
            let w = self.views[idx].width_request();
            let h = self.views[idx].height_request();
            let shape = skin::build_shape_region(polys, 275, base_h, w, h);
            win.shape_combine_region(shape.as_ref());
            win.input_shape_combine_region(shape.as_ref());
        }
    }
    pub fn theme(&self) {
        self.apply_lyrics_theme();
        let p = self.p.borrow();
        let pal = skin::palette(&p.art);
        let css = include_str!("player.css")
            .replace(
                "CLASSIC_PANEL",
                if p.classic {
                    "linear-gradient(#39394e,#242536)"
                } else {
                    "PANEL"
                },
            )
            .replace(
                "CLASSIC_BUTTON",
                if p.classic {
                    "linear-gradient(#c2c2d2,#8b8ca3)"
                } else {
                    "HEADBG"
                },
            )
            .replace("CLASSIC_INK", if p.classic { "#1b2031" } else { "LABEL" })
            .replace("ACCENT", COLORS[p.service])
            .replace("PANEL", &skin::hex(pal.panel))
            .replace("FIELD", &skin::hex(pal.field))
            .replace("HEADBG", &skin::hex(pal.head))
            .replace("LABEL", &skin::hex(pal.label))
            .replace("SELECTED", &skin::hex(pal.selected));
        let mut css = css;
        let own = (!p.classic).then(|| p.art.list());
        let tint = own.map(|l| [skin::hex(l.normal), skin::hex(l.current)]);
        if let Some(l) = own {
            let [normal, current, back, selected] =
                [l.normal, l.current, l.back, l.selected].map(skin::hex);
            let [text, field, picked] = p.art.items().map(skin::hex);
            let label = skin::hex(pal.label);
            css.push_str(&format!(
                "#native treeview {{background:{field};color:{text};}}
#native treeview:selected {{background:{picked};color:{text};}}
#native #sidebar button {{background:{field};color:{text};}}
#native #sidebar button:hover, #native #sidebar button#active {{background:{picked};color:{text};}}
#native treeview#playlist {{background:{back};color:{normal};}}
#native treeview#playlist:selected {{background:{selected};color:{normal};}}
#native #heading, #native #song, #native #artist, #native #status {{color:{label};}}
#native #sidebar #status {{color:{text};}}
#native #Skin {{background:{back};color:{normal};}}
#corner {{background:{back};border-color:{normal};}}
#corner-title {{color:{current};}}
#corner-text {{color:{normal};}}
"
            ))
        }
        drop(p);
        self.playlist.set_tint(tint.clone());
        self.next.set_tint(tint);
        if let Err(e) = self.css.load_from_data(css.as_bytes()) {
            eprintln!("{e}")
        }
        self.apply_window_shapes();
        self.redraw();
    }
    pub fn layout(&self, restore: bool) {
        if !restore {
            self.rolls.borrow_mut().clear();
            self.p.borrow_mut().shaded = false;
            self.panels.borrow()[&0].grip.show();
        }
        let cfg = self.cfg.borrow();
        let screen = workarea();
        let (x, y) = (screen.x() + 10, screen.y() + 10);
        let right = x + 562;
        let defaults = [
            (x, y),
            (right, y + 480),
            (x, y + 476),
            (right, y),
            (x, y + 238),
            (right + 490, y + 480),
            (right, y + 480),
        ];
        let visible = [
            true,
            false,
            true,
            true,
            true,
            self.library_width >= 1020 && screen.height() >= 798,
            screen.height() >= 980,
        ];
        // Older previews stored six windows with Up Next in the equalizer slot.
        let restore = restore && cfg.positions.len() == self.windows.len();
        for (i, w) in self.windows.iter().enumerate() {
            let size = if restore {
                cfg.sizes.get(i).copied()
            } else {
                None
            };
            let (sw, sh) = size.unwrap_or(
                [
                    (550, 232),
                    (550, 232),
                    (550, self.playlist_height),
                    (self.library_width, 470),
                    (550, 232),
                    (550, 308),
                    (480, 500),
                ][i],
            );
            let (l, t) = if restore {
                cfg.positions[i]
            } else {
                defaults[i]
            };
            self.resize_panel(i, sw, sh);
            let (width, height) = (
                self.views[i].width_request(),
                self.views[i].height_request(),
            );
            let screen = area_at(l, t, width, height);
            let l = l.clamp(screen.x(), screen.x() + (screen.width() - width).max(0));
            let t = t.clamp(screen.y(), screen.y() + (screen.height() - height).max(0));
            self.hidden_pos.borrow_mut().insert(i, (l, t));
            w.move_(l, t);
            w.child().unwrap().show_all();
            if i == 3 && self.lib.sp_login.visible.get() {
                self.set_sp_login_visible(true);
            }
            if i == 6 {
                self.reflow_now();
            }
            w.set_visible(
                i == 0
                    || if restore {
                        cfg.visible.get(i).copied().unwrap_or(visible[i])
                    } else {
                        visible[i]
                    },
            );
            if restore && cfg.rolled.contains(&i) {
                self.shade(i);
            }
        }
        let mut p = self.p.borrow_mut();
        p.list_visible = self.windows[2].is_visible();
        p.eq_visible = self.windows[4].is_visible();
        drop(p);
        self.apply_window_shapes();
    }
    pub fn setup(self: &Rc<Self>) {
        self.connect_window_group();
        if let Some(screen) = gtk::gdk::Screen::default() {
            let weak = Rc::downgrade(self);
            screen.connect_monitors_changed(move |_| {
                let weak = weak.clone();
                glib::timeout_add_local_once(Duration::from_millis(600), move || {
                    if let Some(a) = weak.upgrade() {
                        a.rescue()
                    }
                });
            });
        }
        for (i, w) in self.windows.iter().enumerate() {
            let a = self.clone();
            let weak = Rc::downgrade(self);
            w.connect_configure_event(move |w, _| {
                if w.is_mapped() {
                    if let Some(a) = weak.upgrade() {
                        a.hidden_pos.borrow_mut().insert(i, w.position());
                    }
                }
                false
            });
            let weak = Rc::downgrade(self);
            w.connect_show(move |w| {
                if let Some(a) = weak.upgrade() {
                    if let Some((x, y)) = a.hidden_pos.borrow().get(&i).copied() {
                        w.move_(x, y)
                    }
                }
            });
            w.drag_dest_set(
                gtk::DestDefaults::ALL,
                &["text/uri-list", "text/plain", "UTF8_STRING"]
                    .map(|kind| gtk::TargetEntry::new(kind, gtk::TargetFlags::OTHER_APP, 0)),
                gtk::gdk::DragAction::COPY,
            );
            w.connect_drag_data_received(move |_, _, _, _, data, _, _| {
                let mut files = vec![];
                if let Some(text) = data.text() {
                    match links::parse(&text) {
                        Some(link) => a.play_link(link),
                        None => a.flash("NOT A MUSIC LINK SORANIX KNOWS", 2500),
                    }
                    return;
                }
                for uri in data.uris() {
                    if let Some(link) = links::parse(&uri) {
                        a.play_link(link);
                        return;
                    }
                    let Some(path) = url::Url::parse(&uri)
                        .ok()
                        .and_then(|url| url.to_file_path().ok())
                    else {
                        continue;
                    };
                    if path.is_dir() {
                        files.push(path)
                    } else if path.is_file() {
                        if path
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("wsz"))
                        {
                            a.import_skin(&path)
                        } else if import::is_list(&path) {
                            a.import_list(Some(&path));
                            return;
                        } else {
                            files.push(path)
                        }
                    }
                }
                if !files.is_empty() {
                    // On the playlist they are added. Elsewhere they play when the library is
                    // My music, so that nothing else is thrown out.
                    let how = if i == 2 || a.svc() != 0 {
                        local::Take::Append
                    } else {
                        local::Take::Play
                    };
                    a.take_local(files, how)
                }
            });
            let a = self.clone();
            w.connect_delete_event(move |_, _| {
                if i == 0 {
                    a.close_player()
                } else {
                    a.toggle(i)
                }
                glib::Propagation::Stop
            });
            let a = self.clone();
            w.connect_key_press_event(move |_, e| a.key(i, e));
            let v = &self.views[i];
            let fixed = gtk::Fixed::new();
            let mut input = v.clone();
            if i == 6 {
                // Only the skinned frame sets the window size. Long titles and lyrics
                // must never increase the top-level requisition beyond the drawn frame.
                let overlay = gtk::Overlay::new();
                overlay.add(v);
                overlay.add_overlay(&fixed);
                // The controls overlay owns the input window above the frame.
                // Put a transparent title strip above it for the shared drag/X handlers.
                input = gtk::DrawingArea::new();
                input.set_valign(gtk::Align::Start);
                input.set_height_request(26);
                input.set_app_paintable(true);
                overlay.add_overlay(&input);
                w.add(&overlay);
            } else {
                fixed.put(v, 0, 0);
                w.add(&fixed);
            }
            let a = self.clone();
            // The window's frame, drawn once for its size and skin: it costs more than
            // everything inside it.
            let kept: RefCell<Option<([i32; 3], cairo::Surface)>> = Default::default();
            v.connect_draw(move |view, c| {
                let (width, height) = (view.width_request(), view.height_request());
                let p = a.p.borrow();
                let frame = |c: &cairo::Context, title: &str| {
                    let key = [width, height, p.look];
                    let mut kept = kept.borrow_mut();
                    if kept.as_ref().is_none_or(|k| k.0 != key) {
                        let alpha = cairo::Content::ColorAlpha;
                        let new = c.target().create_similar(alpha, width, height);
                        let Ok(new) = new else {
                            return ui::frame(&p, c, title, width, height);
                        };
                        if let Ok(c) = cairo::Context::new(&new) {
                            ui::frame(&p, &c, title, width, height)
                        }
                        *kept = Some((key, new));
                    }
                    if let Some((_, frame)) = kept.as_ref() {
                        let _ = c.set_source_surface(frame, 0., 0.);
                        let _ = c.paint();
                    }
                };
                let _ = c.save();
                match i {
                    0 => {
                        let z = width as f64 / 550.;
                        c.scale(z, z);
                        p.draw(c);
                        if !p.shaded {
                            skin::options(c, a.cfg.borrow().on_top, width >= 550)
                        }
                    }
                    1 => {
                        c.scale(2., 2.);
                        ui::frame(&p, c, "SORANIX UP NEXT", 275, 116)
                    }
                    2 => skin::playlist(&p, c, width / 2, height.max(222) / 2 - 38),
                    3 => frame(c, "SORANIX LIBRARY"),
                    4 => skin::equalizer(&p, c),
                    6 => frame(c, "SORANIX NOW PLAYING"),
                    _ => {
                        frame(c, "VISUALIZER");
                        a.draw_visual(&p, c, width, height);
                    }
                }
                let _ = c.restore();
                if matches!(i, 0 | 2 | 3 | 5 | 6)
                    && !(i == 0 && p.shaded)
                    && !a.rolls.borrow().contains_key(&i)
                {
                    resize::draw_grip(&p, c, width, height);
                }
                glib::Propagation::Stop
            });
            match i {
                1 => {
                    put(&fixed, &self.next.scroll, 25, 40, 503, 138);
                    let a = self.clone();
                    put(
                        &fixed,
                        &button("RELOAD", move || a.refresh_queue()),
                        25,
                        182,
                        88,
                        24,
                    );
                    let a = self.clone();
                    put(
                        &fixed,
                        &button("ADD", move || a.windows[3].present()),
                        119,
                        182,
                        56,
                        24,
                    );
                    let a = self.clone();
                    put(
                        &fixed,
                        &button("QUEUE", move || a.queue_window()),
                        181,
                        182,
                        76,
                        24,
                    );
                }
                2 => put(
                    &fixed,
                    &self.playlist.scroll,
                    24,
                    30,
                    512,
                    self.playlist_height - 106,
                ),
                3 => self.library_layout(&fixed),
                6 => self.song_layout(&fixed),
                5 => {
                    for (j, label) in ["PREV", "NEXT", "RANDOM"].iter().enumerate() {
                        let a = self.clone();
                        put(
                            &fixed,
                            &button(label, move || {
                                a.cycle_visual(j);
                            }),
                            14 + j as i32 * 61,
                            276,
                            if j == 2 { 80 } else { 56 },
                            22,
                        );
                    }
                }
                _ => {}
            }
            if matches!(i, 0 | 2 | 3 | 5 | 6) {
                self.install_grip(i, &fixed);
            }
            let v = &input;
            v.add_events(
                gtk::gdk::EventMask::BUTTON_PRESS_MASK
                    | gtk::gdk::EventMask::BUTTON_RELEASE_MASK
                    | gtk::gdk::EventMask::BUTTON1_MOTION_MASK,
            );
            let a = self.clone();
            v.connect_button_press_event(move |_, e| {
                let (x, y) = e.position();
                let scale = if i == 0 {
                    550. / a.views[0].width_request() as f64
                } else {
                    1.
                };
                let (x, y) = ((x * scale) as i32, (y * scale) as i32);
                let w = &a.windows[i];
                if i == 0
                    && !a.p.borrow().shaded
                    && (20..38).contains(&x)
                    && (48..124).contains(&y)
                    && e.button() == 1
                {
                    if e.event_type() == gtk::gdk::EventType::ButtonPress {
                        a.player_option((y - 48) * 5 / 76)
                    }
                    return glib::Propagation::Stop;
                }
                if e.button() == 3 {
                    if i == 0 && (48..=196).contains(&x) && (86..=126).contains(&y) {
                        a.mini_menu()
                    } else if i == 5 {
                        a.visual_menu()
                    } else if i == 0 && (222..=532).contains(&x) && (42..=78).contains(&y) {
                        let row = a.p.borrow().queue.index();
                        match row {
                            Some(row) => a.song_menu(vec![row], true),
                            None => a.menu(),
                        }
                    } else {
                        a.menu();
                    }
                    return glib::Propagation::Stop;
                }
                if i == 0 && e.button() == 1 && (48..=196).contains(&x) && (86..=126).contains(&y) {
                    let serial = a.mini_click.get().wrapping_add(1);
                    a.mini_click.set(serial);
                    if e.event_type() == gtk::gdk::EventType::DoubleButtonPress {
                        a.toggle(5)
                    } else if e.event_type() == gtk::gdk::EventType::ButtonPress {
                        let app = a.clone();
                        glib::timeout_add_local_once(Duration::from_millis(260), move || {
                            if app.mini_click.get() == serial {
                                let mut p = app.p.borrow_mut();
                                p.mini_vis = (p.mini_vis + 1) % 3;
                                drop(p);
                                app.views[0].queue_draw();
                            }
                        });
                    }
                    return glib::Propagation::Stop;
                }
                if y < [28, 40, 30, 26, 28, 26, 26][i] {
                    if x > (if i == 0 { 550 } else { w.size().0 })
                        - if matches!(i, 3 | 5 | 6) { 22 } else { 24 }
                    {
                        if i == 0 {
                            a.close_player()
                        } else {
                            a.toggle(i)
                        }
                    } else if i == 0 && x < 36 {
                        a.menu()
                    } else if i == 0
                        && a.p.borrow().shaded
                        && (336..=488).contains(&x)
                        && e.button() == 1
                    {
                        // Rolled up: the small buttons and the seek bar of the strip.
                        if e.event_type() == gtk::gdk::EventType::ButtonPress {
                            if x < 452 {
                                a.transport(match x / 2 {
                                    ..=176 => 0,
                                    177..=186 => 1,
                                    187..=195 => 2,
                                    196..=204 => 3,
                                    205..=214 => 4,
                                    _ => 5,
                                })
                            } else {
                                a.click(0, x / 2, y / 2, false)
                            }
                        }
                    } else if i == 0 && x >= 506
                        || matches!(i, 2 | 4) && x > w.size().0 - 50
                        || e.event_type() == gtk::gdk::EventType::DoubleButtonPress
                    {
                        a.drag.take();
                        a.shade(i);
                    } else if i == 0 && x >= 486 {
                        a.minimize_group();
                    } else if e.button() == 1 {
                        a.begin_drag(i, e);
                    }
                } else {
                    if i == 4 && e.event_type() == gtk::gdk::EventType::DoubleButtonPress {
                        if let controls::Grab::Band(n) = a.grab_at(4, x / 2, y / 2) {
                            a.controls.grab.set(controls::Grab::None);
                            a.set_band(n, 0.)
                        }
                    }
                    // GTK also sends synthetic double/triple presses after the physical press.
                    if e.event_type() != gtk::gdk::EventType::ButtonPress {
                        return glib::Propagation::Stop;
                    }
                    a.click(i, x / 2, y / 2, false)
                }
                glib::Propagation::Stop
            });
            let a = self.clone();
            v.add_events(gtk::gdk::EventMask::SCROLL_MASK);
            v.connect_scroll_event(move |_, e| {
                let sign = match e.direction() {
                    gtk::gdk::ScrollDirection::Up => 1.,
                    gtk::gdk::ScrollDirection::Down => -1.,
                    _ => return glib::Propagation::Proceed,
                };
                let z = if i == 0 {
                    275. / a.views[0].width_request() as f64
                } else {
                    0.5
                };
                let (x, y) = e.position();
                match a.grab_at(i, (x * z) as i32, (y * z) as i32) {
                    controls::Grab::Band(n) => {
                        let now = a.p.borrow().gains[n];
                        a.set_band(n, now + sign)
                    }
                    controls::Grab::Balance => {
                        let now = a.p.borrow().balance;
                        a.set_balance(now + sign as f32 * 0.1);
                        a.redraw()
                    }
                    _ if i == 0 => {
                        let now = a.p.borrow().vol;
                        a.set_volume(now + sign * 0.05)
                    }
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            });
            let a = self.clone();
            v.connect_button_release_event(move |_, _| {
                a.drag.take();
                a.slide_end();
                glib::Propagation::Proceed
            });
            let a = self.clone();
            v.connect_motion_notify_event(move |_, e| {
                if !e.state().contains(gtk::gdk::ModifierType::BUTTON1_MASK) {
                    return glib::Propagation::Proceed;
                }
                if a.move_drag(e.root()) {
                    return glib::Propagation::Stop;
                }
                let (x, y) = e.position();
                let z = if i == 0 {
                    275. / a.views[0].width_request() as f64
                } else {
                    0.5
                };
                a.click(i, (x * z) as i32, (y * z) as i32, true);
                glib::Propagation::Stop
            });
        }
        // An empty playlist says how songs get in it. (Drawn after the list, not below it.)
        let a = Rc::downgrade(self);
        self.playlist.tree.connect_local("draw", true, move |v| {
            let empty = |a: &Rc<App>| a.p.borrow().list().tracks.is_empty();
            if let (Some(a), Ok(tree), Ok(c)) = (a.upgrade().filter(empty), v[0].get(), v[1].get())
            {
                a.draw_hint(&tree, &c)
            }
            Some(false.to_value())
        });
        for (i, t) in [&self.playlist, &self.next].iter().enumerate() {
            let a = self.clone();
            t.tree.connect_row_activated(move |_, path, _| {
                let row = path.indices()[0] as usize;
                let index = if i == 0 {
                    Some(row)
                } else {
                    a.p.borrow().queue.upcoming().get(row).copied()
                };
                if let Some(index) = index {
                    // In "Up next" the songs after the one picked stay as they are listed.
                    a.play_row(index, i == 1)
                }
            });
            let a = self.clone();
            if i == 0 {
                self.drag_from(t, false)
            }
            t.tree.connect_button_press_event(move |tree, e| {
                if e.button() != 3 {
                    return glib::Propagation::Proceed;
                }
                let (x, y) = e.position();
                let Some((Some(path), _, _, _)) = tree.path_at_pos(x as i32, y as i32) else {
                    return glib::Propagation::Proceed;
                };
                let row = path.indices()[0] as usize;
                let rows = if i == 0 {
                    let picked = tree.selection();
                    if !picked.path_is_selected(&path) {
                        picked.unselect_all();
                        picked.select_path(&path)
                    }
                    a.playlist.selected()
                } else {
                    a.p.borrow()
                        .queue
                        .upcoming()
                        .get(row)
                        .copied()
                        .into_iter()
                        .collect()
                };
                a.song_menu(rows, i == 1);
                glib::Propagation::Stop
            });
        }
    }
    fn draw_hint(&self, tree: &gtk::TreeView, c: &gtk::cairo::Context) {
        let text = "Playlist is empty. Press ADD or Eject to open your library.";
        let text = popup::tr(self.language(), text).replacen(". ", ".\n", 1);
        let l = tree.create_pango_layout(Some(&text));
        l.set_alignment(gtk::pango::Alignment::Center);
        let (w, h) = l.pixel_size();
        let x = (tree.allocated_width() - w) as f64 / 2.;
        let y = (tree.allocated_height() - h) as f64 / 2.5;
        gtk::render_layout(&tree.style_context(), c, x, y.max(4.), &l);
    }
    pub(super) fn set_volume(self: &Rc<Self>, v: f64) {
        let v = v.clamp(0., 1.);
        let mut p = self.p.borrow_mut();
        p.vol = v;
        p.apply();
        let external = p.external.is_some();
        drop(p);
        self.flash(&format!("VOLUME: {:.0}%", v * 100.), 1000);
        self.redraw();
        if !external && !self.catalog.has_connect_device() {
            return;
        }
        // Another program or device plays: tell it once the slider rests, not at every pixel.
        let n = self.controls.volume_serial.get().wrapping_add(1);
        self.controls.volume_serial.set(n);
        let a = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(150), move || {
            if a.controls.volume_serial.get() == n && !a.external_command("Volume", Some(v)) {
                a.spotify_web_command("Volume", Some(v));
            }
        });
    }
    pub(super) fn seek_to(self: &Rc<Self>, f: f64) {
        let f = f.clamp(0., 1.);
        if !self.librespot_command("Seek", Some(f))
            && !self.external_command("Seek", Some(f))
            && !self.spotify_web_command("Seek", Some(f))
        {
            self.p.borrow().a.seek(f);
        }
    }
    pub(super) fn transport(self: &Rc<Self>, n: i32) {
        let (state, external, sp_connect, solo, pos) = {
            let p = self.p.borrow();
            (
                p.state(),
                p.external.is_some(),
                self.catalog.has_connect_device(),
                p.queue.tracks.len() == 1,
                p.time().0,
            )
        };
        match n {
            0 if pos > 3_000_000_000 => self.seek_to(0.),
            0 | 4 if (external || sp_connect) && solo => {
                let act = if n == 0 { "Previous" } else { "Next" };
                if !self.external_command(act, None) {
                    self.spotify_web_command(act, None);
                }
            }
            0 | 4 => self.advance(n == 0, false),
            1 if state == State::Playing => self.seek_to(0.),
            1 if external || sp_connect => {
                if !self.external_command("Play", None) {
                    self.spotify_web_command("Play", None);
                }
            }
            1 if state == State::Paused => self.pause(),
            1 if self.librespot_command("Play", None) => {}
            1 => {
                // The song picked in the playlist, or the one it stands on, whatever service
                // it is from: a mixed playlist plays in the order it is shown.
                self.failures.set(0);
                let old = self.cfg.borrow_mut().cue.take();
                let empty = {
                    let p = self.p.borrow();
                    p.queue.tracks.is_empty() && p.list().tracks.is_empty()
                };
                if empty {
                    if let Some((file, pos)) = old {
                        if let Some(t) = Track::file(&file) {
                            self.replace(vec![t], Some(0));
                            self.resume_at.set(Some(pos / 1_000_000));
                            return;
                        }
                    }
                    self.status("The playlist is empty. Pick something in the library.");
                    return;
                }
                let picked = self.playlist.selected().first().copied();
                {
                    let mut p = self.p.borrow_mut();
                    let same = p.own.is_none() && picked == p.queue.index();
                    let picked = picked.filter(|_| !same);
                    if let Some(row) = picked.or((p.queue.tracks.is_empty()).then_some(0)) {
                        p.back_to_list();
                        p.queue.select(row);
                        self.resume_at.set(None);
                    }
                }
                self.play();
            }
            2 => self.pause(),
            3 => {
                self.resume_at.set(None);
                if !self.external_command("Stop", None) {
                    self.spotify_web_command("Stop", None);
                }
                self.stop();
            }
            _ => self.toggle(3),
        }
    }
    fn mini_menu(self: &Rc<Self>) {
        let a = self;
        let mut actions: Vec<(String, Box<dyn Fn()>)> = vec![];
        for (k, label) in ["Spectrum analyzer (bars)", "Oscilloscope", "Off"]
            .iter()
            .enumerate()
        {
            let app = a.clone();
            let prefix = if a.p.borrow().mini_vis as usize == k {
                "✓ "
            } else {
                ""
            };
            actions.push((
                format!("{prefix}{label}"),
                Box::new(move || {
                    app.p.borrow_mut().mini_vis = k as u8;
                    app.views[0].queue_draw()
                }),
            ));
        }
        menu(actions)
    }
    fn player_option(self: &Rc<Self>, index: i32) {
        match index {
            0 => self.options_menu(),
            1 => self.toggle_top(),
            2 => {
                let now = self.p.borrow().queue.current().cloned();
                match now {
                    Some(t) => self.song_info(&t),
                    None => self.flash("NOTHING IS PLAYING", 1500),
                }
            }
            3 => self.toggle_double(),
            _ => self.mini_menu(),
        }
    }
    fn click(self: &Rc<Self>, i: usize, x: i32, y: i32, drag: bool) {
        if i == 5 && !drag {
            self.cycle_visual(1);
            return;
        }
        if !drag {
            self.controls.grab.set(self.grab_at(i, x, y));
        }
        if self.controls.grab.get() != controls::Grab::None {
            self.slide(x, y);
            return;
        }
        if drag {
            return;
        }
        if i == 4 {
            if (17..=31).contains(&y) {
                if x >= 215 {
                    self.presets()
                } else {
                    let mut p = self.p.borrow_mut();
                    if (14..40).contains(&x) {
                        p.enabled = !p.enabled;
                        self.flash(
                            if p.enabled {
                                "EQUALIZER: ON"
                            } else {
                                "EQUALIZER: OFF"
                            },
                            1200,
                        )
                    } else if (40..73).contains(&x) {
                        p.auto = !p.auto;
                        let mut cfg = self.cfg.borrow_mut();
                        if !p.auto {
                            p.gains = cfg.base_eq;
                            p.enabled = cfg.base_on.unwrap_or(p.enabled);
                        } else {
                            cfg.base_eq = p.gains;
                            cfg.base_on = Some(p.enabled);
                        }
                        drop(cfg);
                        self.flash(
                            if p.auto {
                                "EQ AUTO: SETTINGS KEPT FOR EACH SONG"
                            } else {
                                "EQ AUTO: OFF"
                            },
                            2000,
                        )
                    }
                    p.apply();
                    self.remember_eq(&p);
                    self.redraw()
                }
            }
            return;
        }
        if i == 2 && y >= self.views[2].height_request() / 2 - 38 {
            if self.p.borrow().classic {
                let w = self.views[2].width_request() / 2;
                let dy = y - (self.views[2].height_request() / 2 - 38);
                if (10..=27).contains(&dy) {
                    match x {
                        13..=33 => self.files(false),
                        38..=58 => self.remove_selected(),
                        63..=83 => self.playlist.tree.selection().select_all(),
                        88..=108 => self.misc_menu(),
                        x if (w - 53..=w - 33).contains(&x) => self.my_lists(),
                        x if (w - 28..=w - 8).contains(&x) => self.list_menu(),
                        x if dy >= 20 && (w - 150..w - 90).contains(&x) => {
                            self.transport((x - w + 150) / 10)
                        }
                        _ => {}
                    }
                }
                return;
            }
            let x = if x >= 125 {
                x - (self.views[2].width_request() / 2 - 275)
            } else {
                x
            };
            match x {
                14..=37 => self.files(false),
                43..=66 => self.remove_selected(),
                72..=95 => self.playlist.tree.selection().select_all(),
                101..=125 => self.misc_menu(),
                230..=255 => self.list_menu(),
                128..=187 => self.transport((x - 128) / 10),
                _ => {}
            }
            return;
        }
        if i != 0 {
            return;
        }
        match (x, y) {
            (18..=130, 90..=105) if self.p.borrow().classic => self.transport((x - 18) / 23),
            (38..=100, 25..=42) => {
                let on = self.p.borrow().remaining;
                self.set_time_mode(!on)
            }
            (16..=130, 88..=106) => self.transport((x - 16) / 23),
            (136..=158, 88..=106) => self.transport(5),
            (164..=209, 89..=104) => {
                let on = self.p.borrow().queue.shuffle;
                self.set_shuffle(!on)
            }
            (210..=238, 89..=104) => self.cycle_repeat(),
            (219..=241, 58..=70) => self.toggle(4),
            (242..=264, 58..=70) => self.toggle(2),
            (244..=274, 83..=115) => self.services_menu(),
            (107..=266, 21..=39) => self.player_option(2),
            (10..=104, 22..=64) => self.toggle(5),
            _ => {}
        }
        self.redraw()
    }
    /// Take the picked songs out of the playlist. The one that plays plays to its end.
    pub(super) fn remove_selected(&self) {
        self.remove_rows(&self.playlist.selected(), false)
    }
    /// Take rows out of the playlist, or out of what plays (`next`).
    pub(super) fn remove_rows(&self, rows: &[usize], next: bool) {
        if rows.is_empty() {
            return;
        }
        {
            let mut p = self.p.borrow_mut();
            let still = p.state() == State::Null || (p.own.is_some() && !next);
            let list = if next { &mut p.queue } else { p.list_mut() };
            let idle = still && !list.index().is_none_or(|i| !rows.contains(&i));
            list.remove(rows);
            if idle {
                // It does not play: do not hold on to a song that is no longer in the list.
                list.settle();
            }
        }
        self.playlist.tree.selection().unselect_all();
        self.refresh_queue()
    }
}

// Share the Now Playing face while keeping GTK's button, accelerator and accessibility behavior.
pub fn classic_button(b: &gtk::Button) {
    b.style_context().add_class("silver");
    b.connect_draw(|b, c| {
        let w = b.allocated_width();
        let h = b.allocated_height();
        let flags = b.state_flags();
        let down = flags.contains(gtk::StateFlags::ACTIVE);
        let lit = matches!(b.widget_name().as_str(), "now-lit" | "active") || down;
        let rect = |x: i32, y: i32, width: i32, height: i32, rgb: u32| {
            c.set_source_rgb(
                (rgb >> 16) as f64 / 255.,
                ((rgb >> 8) & 255) as f64 / 255.,
                (rgb & 255) as f64 / 255.,
            );
            c.rectangle(x as f64, y as f64, width as f64, height as f64);
            let _ = c.fill();
        };
        let (hi, lo) = if down {
            (0x525868, 0xf7fdff)
        } else {
            (0xf7fdff, 0x525868)
        };
        rect(0, 0, w, h, lo);
        rect(0, 0, w - 2, h - 2, hi);
        rect(
            2,
            2,
            w - 4,
            h - 4,
            if b.has_visible_focus() {
                0x334577
            } else {
                0x8995aa
            },
        );
        rect(
            4,
            4,
            w - 8,
            h - 8,
            if flags.contains(gtk::StateFlags::PRELIGHT) {
                0xe6f4ff
            } else {
                0xc6d2e1
            },
        );
        let caption = b
            .label()
            .unwrap_or_default()
            .trim_start_matches('_')
            .to_uppercase();
        let shift = if down { 1 } else { 0 };
        let icon = caption.chars().count() == 1;
        let left = if icon {
            5
        } else {
            if w < 60 {
                14
            } else {
                18
            }
        };
        if !icon {
            let size = if w < 60 { 6 } else { 8 };
            let y = (h - size) / 2 + shift;
            let x = left - size - 3 + shift;
            rect(x, y, size, size, 0x4d5766);
            rect(
                x + 2,
                y + 2,
                size - 2,
                size - 2,
                if lit { 0x72ff39 } else { 0x323444 },
            );
        }
        let available = (w - left - if icon { 5 } else { 8 }).max(1) as f64;
        let _ = c.save();
        c.rectangle(4., 4., (w - 8) as f64, (h - 8) as f64);
        c.clip();
        if b.is_sensitive() {
            c.set_source_rgb(0.16, 0.21, 0.28)
        } else {
            c.set_source_rgb(0.49, 0.53, 0.58)
        }
        if caption.chars().all(|ch| font::glyph(ch).is_some()) {
            let width = skin::glyph_width(&caption).max(1) as f64;
            let sx = (available / width).min(2.);
            let sy = if h >= 18 { 2. } else { 1. };
            let pad = if icon {
                ((available - width * sx) / 2.).round()
            } else {
                0.
            };
            c.translate(
                (left + shift) as f64 + pad,
                ((h as f64 - 5. * sy) / 2.).floor() + shift as f64,
            );
            c.scale(sx, sy);
            skin::display(c, &caption, 0, 0);
        } else {
            c.set_font_size(11.);
            if let Ok(ext) = c.text_extents(&caption) {
                c.translate((left + shift) as f64, ((h + 8) / 2 + shift) as f64);
                c.scale((available / ext.x_advance().max(1.)).min(1.), 1.);
                c.move_to(0., 0.);
                let _ = c.show_text(&caption);
            }
        }
        let _ = c.restore();
        glib::Propagation::Stop
    });
}

pub(super) fn classic_responses(dialog: &gtk::Dialog) {
    for id in [
        gtk::ResponseType::Close,
        gtk::ResponseType::Accept,
        gtk::ResponseType::Cancel,
        gtk::ResponseType::Yes,
        gtk::ResponseType::No,
        gtk::ResponseType::Other(1),
        gtk::ResponseType::Other(2),
        gtk::ResponseType::Other(3),
    ] {
        if let Some(b) = dialog
            .widget_for_response(id)
            .and_then(|w| w.downcast::<gtk::Button>().ok())
        {
            classic_button(&b);
        }
    }
}
