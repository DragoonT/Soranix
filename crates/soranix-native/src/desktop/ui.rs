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
    tint: Rc<RefCell<Option<[String; 4]>>>,
}
#[derive(Clone, PartialEq)]
struct Row {
    service: usize,
    dur: u64,
    text: [String; 3],
    year: Option<u32>,
    added: Option<i64>,
    /// Which picture belongs to it.
    pic: String,
}
/// The date column uses UTC. Adjacent entries often share a day.
#[derive(Default)]
struct DateText(Option<(i64, glib::GString)>);
impl DateText {
    fn get(&mut self, added: Option<i64>) -> &str {
        let Some(ts) = added else { return "" };
        let day = ts.div_euclid(86_400);
        if self.0.as_ref().is_none_or(|(last, _)| *last != day) {
            let text = glib::DateTime::from_unix_utc(ts)
                .ok()
                .and_then(|date| date.format("%F").ok())
                .unwrap_or_default();
            self.0 = Some((day, text));
        }
        self.0.as_ref().map_or("", |(_, text)| text.as_str())
    }
}
#[test]
fn date_text_reuses_only_the_same_utc_day() {
    let mut date = DateText::default();
    assert_eq!(date.get(Some(-86_400)), "1969-12-31");
    assert_eq!(date.get(None), "");
    assert_eq!(date.get(Some(-1)), "1969-12-31");
    assert_eq!(date.get(Some(0)), "1970-01-01");
    assert_eq!(date.get(Some(86_400)), "1970-01-02");
    assert_eq!(date.get(Some(i64::MAX)), "");
    assert_eq!(date.get(Some(0)), "1970-01-01");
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
    /// The library's columns. Together they fit in it at its smallest.
    pub const COLUMNS: [i32; 5] = [72, 100, 100, 76, 60];
    const YEAR: i32 = 5;
    const YEAR_VALUE: u32 = 7;
    /// A whole date fits, and all the columns together still fit the narrowest library.
    const DATE: i32 = 92;
    const ADDED: i32 = 6;
    const ADDED_VALUE: u32 = 8;
    pub fn new(full: bool) -> Self {
        let mut types = vec![String::static_type(); 5];
        types.push(gtk::gdk_pixbuf::Pixbuf::static_type());
        types.push(String::static_type());
        types.push(String::static_type());
        types.push(String::static_type());
        let model = ListStore::new(&types);
        let tree = TreeView::with_model(&model);
        let current = Rc::new(Cell::new(None));
        let tint: Rc<RefCell<Option<[String; 4]>>> = Default::default();
        if !full {
            tree.set_widget_name("playlist");
        }
        tree.set_headers_visible(full);
        tree.set_enable_search(false);
        tree.selection().set_mode(gtk::SelectionMode::Multiple);
        let widths = if full {
            Self::COLUMNS
        } else {
            [22, 356, 0, 0, 74]
        };
        for (i, name) in Self::HEADERS.iter().enumerate() {
            let extra = i as i32 >= Self::YEAR;
            let width = widths.get(i).copied().unwrap_or(if full {
                if i as i32 == Self::YEAR { 64 } else { Self::DATE }
            } else {
                0
            });
            if width == 0 {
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
            if i == 0 || i >= 4 {
                r.set_xalign(1.)
            }
            gtk::prelude::TreeViewColumnExt::pack_start(&col, &r, true);
            let (now, tint) = (current.clone(), tint.clone());
            gtk::prelude::TreeViewColumnExt::set_cell_data_func(
                &col,
                &r,
                Some(Box::new(move |col, cell, model, iter| {
                    // Numbers come from the row's place: moving a row changes no other row.
                    let row = model.path(iter).and_then(|p| p.indices().first().copied());
                    if i == 0 {
                        let n = row.unwrap_or(0) + 1;
                        let dot = if full { "" } else { "." };
                        cell.set_property("text", format!("{n}{dot}"));
                    } else {
                        let col = if extra { i as i32 + 2 } else { i as i32 };
                        let text: Option<String> = model.value(iter, col).get().ok().flatten();
                        cell.set_property("text", text.unwrap_or_default());
                    }
                    if !full {
                        let on = now.get().is_some() && row.map(|r| r as usize) == now.get();
                        if let Some(own) = &*tint.borrow() {
                            let tree = col.tree_view().and_then(|t| t.downcast::<TreeView>().ok());
                            let picked = tree.is_some_and(|t| t.selection().iter_is_selected(iter));
                            let color = &own[on as usize + 2 * picked as usize];
                            cell.set_property("foreground", color);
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
            if full && i > 0 {
                Self::head(&col)
            }
            col.set_sizing(gtk::TreeViewColumnSizing::Fixed);
            col.set_fixed_width(width);
            col.set_resizable(full && !extra);
            col.set_visible(!extra);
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
        let scroll = ui::scroller();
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
        self.fill_rows(ts.iter())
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
            year: if self.full { searchcmd::album_year(t) } else { None },
            added: if self.full { t.added } else { None },
            pic: small.clone(),
        }
    }
    fn write_row(&self, row: &Row, date: &str, at: usize, iter: Option<&gtk::TreeIter>) {
        let [name, artist, album] = row.text.each_ref();
        let color = COLORS.get(row.service).copied().unwrap_or(COLORS[0]);
        let length = duration(row.dur);
        let year = row.year.map(|n| n.to_string()).unwrap_or_default();
        let values = [
            (1, name.as_str()),
            (2, artist.as_str()),
            (3, album.as_str()),
            (4, length.as_str()),
            (6, color),
            (Self::YEAR_VALUE, year.as_str()),
            (Self::ADDED_VALUE, date),
        ];
        let values = values.each_ref().map(|(c, v)| (*c, v as &dyn glib::value::ToValue));
        if let Some(iter) = iter {
            self.model.set(iter, &values);
        } else {
            self.model.insert_with_values(Some(at as u32), &values);
        }
    }
    fn show_extra_columns(&self, rows: &[Row]) {
        if let Some(year) = self.tree.column(Self::YEAR) {
            year.set_visible(rows.iter().any(|r| r.year.is_some()));
        }
        if let Some(added) = self.tree.column(Self::ADDED) {
            added.set_visible(rows.iter().any(|r| r.added.is_some()));
        }
    }
    pub(super) const HEADERS: [&'static str; 7] = ["#", "Title", "Artist", "Album", "Time", "Year", "Date added"];
    /// A column's name with room for the arrow of a sorted list beside it.
    fn head(col: &TreeViewColumn) {
        let name = gtk::Label::new(None);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let _ = col.bind_property("title", &name, "label").sync_create().build();
        let arrow = gtk::DrawingArea::new();
        arrow.set_size_request(7, 4);
        arrow.set_valign(gtk::Align::Center);
        arrow.set_no_show_all(true);
        arrow.connect_draw(|a, c| {
            let ink = a.style_context().color(a.state_flags());
            c.set_source_rgba(ink.red(), ink.green(), ink.blue(), ink.alpha());
            // (whole pixels, like the other small signs)
            for line in 0..4 {
                let y = if a.widget_name() == "down" { 3 - line } else { line };
                c.rectangle(f64::from(3 - line), f64::from(y), f64::from(2 * line + 1), 1.)
            }
            let _ = c.fill();
            glib::Propagation::Proceed
        });
        let both = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        both.pack_start(&name, false, true, 0);
        both.pack_start(&arrow, false, false, 0);
        both.show_all();
        col.set_widget(Some(&both))
    }
    /// The arrow stands at this column (0 is the title), and points down when its order is turned
    /// round. None: no arrow.
    pub(super) fn show_order(&self, by: Option<(usize, bool)>) {
        for (i, col) in self.tree.columns().iter().skip(1).enumerate() {
            let head = col.widget().and_then(|w| w.downcast::<gtk::Box>().ok());
            let Some(arrow) = head.and_then(|b| b.children().pop()) else { continue };
            arrow.set_widget_name(if by == Some((i, true)) { "down" } else { "up" });
            arrow.set_visible(by.is_some_and(|b| b.0 == i));
            arrow.queue_draw()
        }
    }
    pub(super) fn translate_headers(&self, language: usize) {
        for (column, name) in self.tree.columns().into_iter().zip(Self::HEADERS) {
            column.set_title(&popup::tr(language, name));
        }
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
                // (GTK does not take the room from the title, which has what is left over)
                if let Some(title) = tree.column(1).filter(|_| !full) {
                    title.set_fixed_width((title.fixed_width() + col.fixed_width() - width).max(1))
                }
                col.set_fixed_width(width)
            }
        }
    }
    /// Show these songs. Only the rows between the part that stayed the same at the top and
    /// the part that stayed the same at the bottom are written.
    pub fn fill_indices(&self, ts: &[Track], indices: &[usize]) {
        self.fill_rows(indices.iter().filter_map(|&i| ts.get(i)))
    }
    fn fill_rows<'a>(&self, tracks: impl Iterator<Item = &'a Track>) {
        let rows: Vec<_> = tracks.map(|t| self.row(t)).collect();
        self.show_extra_columns(&rows);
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
                self.write_row(row, DateText::default().get(row.added), top, Some(&iter));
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
        let mut date = DateText::default();
        for (i, row) in new.iter().enumerate() {
            self.write_row(row, date.get(row.added), top + i, None);
        }
        if swap {
            self.tree.set_model(Some(&self.model));
        }
        *shown = rows;
    }
    /// The same rows in another order. The view stays where it is, and so do the pictures.
    pub fn reorder(&self, order: &[usize]) {
        let mut shown = self.shown.borrow_mut();
        if shown.len() != order.len() || order.iter().any(|&i| i >= shown.len()) {
            return;
        }
        *shown = order.iter().map(|i| shown[*i].clone()).collect();
        drop(shown);
        let order: Vec<u32> = order.iter().map(|i| *i as u32).collect();
        self.model.reorder(&order)
    }
    /// Change the text of one row.
    pub fn set_row(&self, i: usize, t: &Track) {
        let row = self.row(t);
        if let Some(iter) = self.model.iter_nth_child(None, i as i32) {
            self.write_row(&row, DateText::default().get(row.added), i, Some(&iter));
            let mut shown = self.shown.borrow_mut();
            if let Some(old) = shown.get_mut(i) {
                *old = row
            }
            self.show_extra_columns(&shown);
        }
    }
    pub fn set_picture(&self, i: usize, pic: &gtk::gdk_pixbuf::Pixbuf) {
        if let Some(iter) = self.model.iter_nth_child(None, i as i32) {
            self.model.set_value(&iter, 5, &pic.to_value());
        }
    }
    pub fn set_tint(&self, colors: Option<[String; 4]>) {
        if *self.tint.borrow() != colors {
            self.tint.replace(colors);
            self.tree.queue_draw()
        }
    }
    pub(super) fn wear_like(&self, other: &Table) {
        self.scroll.set_policy(gtk::PolicyType::Never, other.scroll.vscrollbar_policy());
        self.set_tint(other.tint.borrow().clone());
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
/// A place that scrolls. The wheel moves it in one glide instead of in jumps.
pub fn scroller() -> ScrolledWindow {
    let sc = ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    let glide: Rc<Glide> = Default::default();
    sc.connect_scroll_event(move |sc, e| {
        let by = match e.direction() {
            gtk::gdk::ScrollDirection::Up => -1.,
            gtk::gdk::ScrollDirection::Down => 1.,
            gtk::gdk::ScrollDirection::Smooth => e.delta().1,
            _ => 0.,
        };
        let sideways = e.state().contains(gtk::gdk::ModifierType::SHIFT_MASK);
        if by == 0. || sideways || !glide.push(sc, by) {
            return glib::Propagation::Proceed;
        }
        glib::Propagation::Stop
    });
    for bar in [sc.vscrollbar(), sc.hscrollbar()].into_iter().flatten() {
        if let Ok(bar) = bar.downcast::<gtk::Scrollbar>() {
            skinned_scrollbar(&bar)
        }
    }
    sc
}
#[derive(Default)]
struct Glide {
    /// Where it goes.
    to: Cell<f64>,
    /// Where it is, finer than the pixels of the list.
    at: Cell<f64>,
    moves: Cell<bool>,
}
impl Glide {
    /// Go on by this many clicks of the wheel; touchpads send small parts of one.
    fn push(self: &Rc<Self>, sc: &ScrolledWindow, by: f64) -> bool {
        let adj = sc.vadjustment();
        let end = adj.upper() - adj.page_size();
        if end <= adj.lower() {
            return false;
        }
        let ahead = self.to.get() - self.at.get();
        // Turning back takes effect at once.
        if !self.moves.get() || ahead * by < 0. {
            self.at.set(adj.value());
            self.to.set(adj.value());
        }
        let step = (adj.page_size() / 4.).clamp(36., 96.);
        self.to.set((self.to.get() + by * step).clamp(adj.lower(), end));
        if self.moves.replace(true) {
            return true;
        }
        let (me, last) = (self.clone(), Cell::new(None));
        sc.add_tick_callback(move |_, clock| {
            let now = clock.frame_time();
            let past = last.replace(Some(now)).map_or(16_667, |l| now - l);
            // (the user took the scroll bar, or the list jumped to a song)
            let moved = (adj.value() - me.at.get()).abs() > 1.;
            // (or it got shorter)
            let to = me.to.get().min(adj.upper() - adj.page_size()).max(adj.lower());
            if moved {
                me.moves.set(false);
                return glib::ControlFlow::Break;
            }
            let part = 1. - (-(past.clamp(1, 100_000) as f64) / 60_000.).exp();
            let next = me.at.get() + (to - me.at.get()) * part;
            let there = (to - next).abs() < 0.4;
            me.at.set(if there { to } else { next });
            me.moves.set(!there);
            adj.set_value(me.at.get());
            if there {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
        true
    }
}
/// Counts the pictures while a long list is scrolled in a real window.
#[test]
#[ignore = "opens a window for some seconds"]
fn a_long_list_glides() {
    gtk::init().unwrap();
    let w = gtk::Window::new(gtk::WindowType::Toplevel);
    w.set_default_size(780, 340);
    let table = Table::new(true);
    let songs: Vec<_> = (0..3000)
        .map(|i| Track { title: format!("Song number {i}"), artist: "Somebody".into(), dur: 200_000, ..Track::empty() })
        .collect();
    table.fill(&songs);
    w.add(&table.scroll);
    w.show_all();
    // What GTK gets from a wheel (0) or from fingers on a touchpad (parts of a click).
    let wheel = |tree: &TreeView, by: f64| {
        use glib::translate::{ToGlibPtr, ToGlibPtrMut};
        let mut e = gtk::gdk::Event::new(gtk::gdk::EventType::Scroll);
        let seat = tree.display().default_seat().unwrap();
        e.set_device(seat.pointer().as_ref());
        // SAFETY: the event was made as a scroll event, and it owns the window it is given.
        unsafe {
            let raw: *mut gtk::gdk::ffi::GdkEvent = e.to_glib_none_mut().0;
            let raw = raw as *mut gtk::gdk::ffi::GdkEventScroll;
            (*raw).window = tree.bin_window().unwrap().to_glib_full();
            (*raw).direction = if by == 0. {
                gtk::gdk::ffi::GDK_SCROLL_DOWN
            } else {
                gtk::gdk::ffi::GDK_SCROLL_SMOOTH
            };
            (*raw).delta_y = by;
        }
        gtk::main_do_event(&mut e);
    };
    let seen: Rc<RefCell<Vec<(f64, f64)>>> = Default::default();
    let (from, log) = (std::time::Instant::now(), seen.clone());
    table.tree.connect_draw(move |tree, _| {
        log.borrow_mut().push((from.elapsed().as_secs_f64() * 1000., tree.vadjustment().unwrap().value()));
        glib::Propagation::Proceed
    });
    let (tree, n) = (table.tree.clone(), Cell::new(0));
    let place = |tree: &TreeView| tree.vadjustment().unwrap().value();
    let (clicks, touch) = (Rc::new(Cell::new(0.)), Rc::new(Cell::new(0.)));
    let (c, t) = (clicks.clone(), touch.clone());
    glib::timeout_add_local(Duration::from_millis(100), move || {
        n.set(n.get() + 1);
        if (10..30).contains(&n.get()) {
            wheel(&tree, 0.);
        }
        if n.get() == 38 {
            c.set(place(&tree));
            for _ in 0..10 {
                wheel(&tree, -0.1)
            }
        }
        if n.get() == 48 {
            t.set(place(&tree) - c.get());
            gtk::main_quit()
        }
        glib::ControlFlow::Continue
    });
    gtk::main();
    let seen = seen.borrow();
    let on: Vec<_> = seen.iter().filter(|s| (1100. ..2900.).contains(&s.0)).collect();
    let mut gaps: Vec<_> = on.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let mut steps: Vec<_> = on.windows(2).map(|w| w[1].1 - w[0].1).collect();
    gaps.sort_by(f64::total_cmp);
    steps.sort_by(f64::total_cmp);
    println!(
        "{} pictures in 1.8 s; time between them: middle {:.1}, 95% {:.1}, longest {:.1} ms; steps: middle {:.1}, largest {:.1} px; ends at {}",
        on.len(), gaps[gaps.len() / 2], gaps[gaps.len() * 95 / 100], gaps[gaps.len() - 1],
        steps[steps.len() / 2], steps[steps.len() - 1], seen.last().unwrap().1
    );
    println!("20 clicks: {} px; ten tenths of one back: {} px", clicks.get(), touch.get());
    assert!(on.len() > 80 && steps[0] >= 0.);
    assert!(clicks.get() > 1000. && (touch.get() + clicks.get() / 20.).abs() < 2.);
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
    popup::fill(&m, actions);
    m
}
pub type Actions = Vec<(String, Box<dyn Fn()>)>;
/// How high the title bars of the windows are, rolled up too.
pub(super) const BARS: [i32; 7] = [28, 40, 30, 26, 28, 26, 26];
/// `front`: it is the window in use; `close`: its X is held down.
pub fn frame(
    p: &Player,
    c: &cairo::Context,
    title: &str,
    (w, h): (i32, i32),
    [front, close]: [bool; 2],
) {
    if p.classic && w > 275 {
        return super::classic::frame(p, c, title, (w, h), [front, close]);
    }
    if skin::paint::frame(p, c, title, (w, h), front, close) {
        return;
    }
    let pal = skin::palette(&p.art);
    let rgb = |[r, g, b]: [u8; 3]| (r as f64 / 255., g as f64 / 255., b as f64 / 255.);
    // A skin without a frame, and none is made for it: a matching beveled frame from its sampled palette.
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
    let words = skin::Words::new(c, title, if w > 275 { 13. } else { 9. }, true);
    let width = words.width;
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
    words.show(c, tx, if w > 275 { 15. } else { 12. });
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
pub(super) fn workareas(d: &gtk::gdk::Display) -> impl Iterator<Item = gtk::gdk::Rectangle> + '_ {
    (0..d.n_monitors()).filter_map(|n| d.monitor(n).map(|m| m.workarea()))
        .filter(|r| r.width() > 0 && r.height() > 0)
}
/// The screen a rectangle is on (the most of it), or the nearest one: its usable part.
pub(super) fn area_at(x: i32, y: i32, w: i32, h: i32) -> gtk::gdk::Rectangle {
    gtk::gdk::Display::default()
        .and_then(|d| choose_area(workareas(&d), (x, y), (w, h)))
        .unwrap_or_else(workarea)
}
fn choose_area(
    areas: impl IntoIterator<Item = gtk::gdk::Rectangle>,
    (x, y): (i32, i32),
    (w, h): (i32, i32),
) -> Option<gtk::gdk::Rectangle> {
    let span = |a: i32, size: i32, b: i32, extent: i32| {
        let [a, size, b, extent] = [a, size, b, extent].map(i64::from);
        let overlap = (a + size).min(b + extent) - a.max(b);
        let gap = (a - b - extent).max(b - a - size).max(0);
        (overlap.max(0), i128::from(gap).pow(2))
    };
    areas.into_iter().enumerate().min_by_key(|(i, r)| {
        let (wide, dx) = span(x, w, r.x(), r.width());
        let (high, dy) = span(y, h, r.y(), r.height());
        (-wide * high, dx + dy, *i)
    }).map(|(_, r)| r)
}
pub(super) fn fit_position(
    (x, y): (i32, i32),
    (w, h): (i32, i32),
    r: gtk::gdk::Rectangle,
) -> (i32, i32) {
    let right = r.x() + r.width() - w;
    // When the window cannot get narrower, keep its title buttons and the corner in reach.
    let x = if right < r.x() { right } else { x.clamp(r.x(), right) };
    (x, y.clamp(r.y(), r.y() + (r.height() - h).max(0)))
}
fn compositor_moves(w: &gtk::Window) -> bool {
    w.display().type_().name().contains("Wayland")
}
#[test]
fn placement_fits_saved_windows_after_a_monitor_goes_away() {
    use gtk::gdk::Rectangle;
    let primary = Rectangle::new(0, 36, 1280, 684);
    let above_left = Rectangle::new(-960, -620, 900, 600);
    let areas = [primary, above_left];
    assert_eq!(choose_area(areas, (-700, -240), (900, 500)), Some(above_left));
    assert_eq!(choose_area(areas, (-100, 0), (80, 20)), Some(above_left));
    let at = (-700, -240);
    let size = (640, 380);
    assert_eq!(fit_position(at, size, choose_area([primary], at, size).unwrap()), (0, 36));
    assert_eq!(fit_position(at, (1600, 980), primary), (-320, 36));
    let right = Rectangle::new(42, 0, 42, 100);
    let left = Rectangle::new(-42, 0, 42, 100);
    assert_eq!(choose_area([left, right], (15, 5), (12, 10)), Some(left));
}
pub(super) fn fit_window(w: &gtk::Window, at: (i32, i32), size: (i32, i32)) {
    if compositor_moves(w) {
        return;
    }
    let to = fit_position(at, size, area_at(at.0, at.1, size.0, size.1));
    if to != w.position() {
        w.move_(to.0, to.1);
    }
}
/// The player's small visualizer, and its line with the song's name, in the player's own
/// 275 × 116 pixels.
fn on_visual(x: i32, y: i32) -> bool {
    (19..=104).contains(&x) && (43..=64).contains(&y)
}
fn on_title(x: i32, y: i32) -> bool {
    (107..=266).contains(&x) && (21..=39).contains(&y)
}
#[test]
fn clicks_on_the_display_dont_mix() {
    // The time, the visualizer under it, the letters beside them, the song's name.
    assert!(on_visual(24, 43) && on_visual(98, 63) && on_visual(104, 64));
    assert!(!on_visual(60, 42) && !on_visual(17, 50) && !on_visual(60, 72));
    assert!(on_title(111, 28) && on_title(266, 39) && !on_title(104, 30) && !on_title(150, 45));
    for (x, y) in [(107, 21), (266, 39), (19, 43), (104, 64)] {
        assert!(controls::button_at(0, false, x, y) == controls::Button::None)
    }
}
impl App {
    pub(super) fn area_of(&self, i: usize) -> gtk::gdk::Rectangle {
        let w = &self.windows[i];
        let (x, y) = if w.is_visible() {
            w.position()
        } else if let Some(at) = self.hidden_pos.borrow().get(&i) {
            *at
        } else {
            return workarea();
        };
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
            if w.is_visible() {
                self.fit_panel(i, w.position());
            }
        }
        for w in gtk::Window::list_toplevels().into_iter().filter_map(|w| w.downcast::<gtk::Window>().ok()) {
            if w.is_visible() && w.widget_name() == "native" && !self.windows.contains(&w)
                && self.milk_window() != Some(&w) && self.small_window() != Some(&w)
            {
                fit_window(&w, w.position(), w.size());
            }
        }
        if let Some(w) = self.small_window().filter(|w| w.is_visible()) {
            fit_window(w, w.position(), w.size());
        }
        if let Some(w) = self.milk_window().filter(|w| w.is_visible() && !self.milk.full.get()) {
            fit_window(w, w.position(), w.size());
        }
    }
    pub(super) fn fit_panel(&self, i: usize, at: (i32, i32)) {
        let w = &self.windows[i];
        if compositor_moves(w) {
            return;
        }
        let size = || (self.views[i].width_request(), self.views[i].height_request());
        let (wide, high) = size();
        let area = area_at(at.0, at.1, wide, high);
        if (wide > area.width() || high > area.height())
            && self.modern_place(i).is_none()
            && !self.rolls.borrow().contains_key(&i)
            && !(i == 0 && self.p.borrow().mini_bar())
        {
            self.resize_panel_on(i, wide, high, area);
        }
        let to = fit_position(at, size(), area);
        if to != w.position() {
            w.move_(to.0, to.1);
        }
    }
    pub(super) fn fit_saved_panel(&self, i: usize) {
        let at = self.hidden_pos.borrow().get(&i).copied();
        if let Some(at) = at {
            self.fit_panel(i, at);
        }
    }
    pub fn apply_window_shapes(&self) {
        let p = self.p.borrow();
        let (shapes, rolled) = (&p.art.look.shapes, self.rolls.borrow().contains_key(&4));
        for (i, up, whole, strip) in [
            (0, p.shaded, &shapes.normal, &shapes.windowshade),
            (4, rolled, &shapes.equalizer, &shapes.equalizer_ws),
        ] {
            let mut form = if up { (strip, 14) } else { (whole, 116) };
            if i == 0 && p.mini_bar() {
                form.1 = classic::MINI
            }
            let (rects, high) = form;
            let (view, win) = (&self.views[i], &self.windows[i]);
            let size = (view.width_request(), view.height_request());
            let own = self.modern_shape(i);
            let shape = own.unwrap_or_else(|| skin::shape(rects.as_ref(), (275, high), size));
            win.shape_combine_region(shape.as_ref());
            win.input_shape_combine_region(shape.as_ref());
        }
    }
    pub fn theme(&self) {
        {
            let mut p = self.p.borrow_mut();
            p.color = p.home();
        }
        self.apply_lyrics_theme();
        self.apply_comments_theme();
        self.milk_frame();
        let p = self.p.borrow();
        let pal = skin::palette(&p.art);
        let dress = |of: usize| {
            include_str!("player.css")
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
            .replace("LYR_INK", &skin::hex(lyrics::tint(0xf8, 0, of)))
            .replace("LYR_FOCUS", &skin::hex(lyrics::tint(0xaa, 0, of)))
            .replace("CLASSIC_INK", if p.classic { "#1b2031" } else { "LABEL" })
            .replace(
                "ACCENT",
                &if p.classic {
                    COLORS[of].to_owned()
                } else {
                    skin::hex(p.art.look.colors["lcdText"])
                },
            )
            .replace("PANEL", &skin::hex(pal.panel))
            .replace("FIELD", &skin::hex(pal.field))
            .replace("HEADBG", &skin::hex(pal.head))
            .replace("LABEL", &skin::hex(pal.label))
            .replace("SELECTED", &skin::hex(pal.selected))
        };
        let mut css = dress(p.color);
        let look = &p.art.look;
        let tint = (!p.classic).then(|| {
            ["plNormal", "plCurrent", "plSelText", "plSelCur"].map(|k| skin::hex(look.colors[k]))
        });
        if !p.classic {
            let mut own = include_str!("skin.css").to_owned();
            for (name, key) in [("@btnFace@", "btn"), ("@btnDFace@", "btnD"), ("@btnOnFace@", "btnOn")] {
                let face = p.art.get(key).map_or([128; 3], |b| b.face());
                own = own.replace(name, &skin::hex(face))
            }
            let font = look.font.as_ref();
            let font = font.map_or(String::new(), |f| format!("font-family:\"{f}\",Arial,sans-serif;"));
            own = own.replace("@plFont@", &font);
            for (name, c) in &look.colors.0 {
                own = own.replace(&format!("@{name}@"), &skin::hex(*c))
            }
            css.push_str(&own)
        }
        if let Some(f) = font::text_font() {
            css = f.wear(&css)
        }
        if p.classic && p.color != p.service {
            let mut own = dress(p.service);
            if let Some(f) = font::text_font() {
                own = f.wear(&own)
            }
            css.push_str(&for_library(&own))
        }
        // (the lyrics' themes have fonts of their own)
        css.push_str(include_str!("lyrics/themes.css"));
        if let Some(s) = gtk::Settings::default() {
            // (a skin's scrollbars have a place of their own beside the list)
            s.set_property("gtk-overlay-scrolling", p.classic)
        }
        // The groove of the playlist's handle is a part of the skin: always there.
        let bar = if p.classic {
            gtk::PolicyType::Automatic
        } else {
            gtk::PolicyType::Always
        };
        self.playlist.scroll.set_policy(gtk::PolicyType::Never, bar);
        drop(p);
        self.playlist.set_tint(tint);
        if let Some(up) = self.up_next.get() {
            up.table.wear_like(&self.playlist);
            up.caption(self.language());
        }
        if let Err(e) = self.css.load_from_data(css.as_bytes()) {
            eprintln!("{e}")
        }
        self.apply_window_shapes();
        for i in [2, 3, 5] {
            if !self.rolls.borrow().contains_key(&i) {
                let view = &self.views[i];
                self.resize_panel(i, view.width_request(), view.height_request());
            }
        }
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
        self.default_origin.set(if restore { None } else { Some((x, y)) });
        for (i, w) in self.windows.iter().enumerate() {
            if i == 1 {
                continue; // (no window: the playlist shows what comes next)
            }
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
            let screen = area_at(l, t, sw, sh);
            self.resize_panel_on(i, sw, sh, screen);
            let (width, height) = (
                self.views[i].width_request(),
                self.views[i].height_request(),
            );
            let (l, t) = fit_position((l, t), (width, height), screen);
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
    /// Repositions the default layout relative to window 0's actual position when the compositor
    /// shifts it away from a panel/bar (common on Wayland compositors under XWayland).
    fn realign_default_layout(&self, x: i32, y: i32) {
        let screen = area_at(x, y, 550, 232);
        let right = x + 562;
        let max_lib_w = (screen.x() + screen.width() - right - 10).clamp(720, self.library_width);
        let targets = [
            (x, y),
            (right, y + 480),
            (x, y + 476),
            (right, y),
            (x, y + 238),
            (right + 490, y + 480),
            (right, y + 480),
        ];
        for (i, w) in self.windows.iter().enumerate().skip(1) {
            if i == 1 {
                continue;
            }
            if i == 3 && self.views[3].width_request() > max_lib_w {
                self.resize_panel(3, max_lib_w, self.views[3].height_request());
            }
            let (width, height) = (
                self.views[i].width_request(),
                self.views[i].height_request(),
            );
            let (tx, ty) = targets[i];
            let l = tx.clamp(screen.x(), screen.x() + (screen.width() - width).max(0));
            let t = ty.clamp(screen.y(), screen.y() + (screen.height() - height).max(0));
            self.hidden_pos.borrow_mut().insert(i, (l, t));
            if w.is_visible() {
                w.move_(l, t);
            }
        }
    }
    pub fn setup(self: &Rc<Self>) {
        self.connect_window_group();
        self.playlist.scroll.set_widget_name("list-scroll");
        self.playlist_view.add(&self.playlist.scroll);
        self.playlist.scroll.show();
        self.show_playlist_view();
        for (w, view) in self.windows.iter().zip(&self.views) {
            // (a skin's title bar is dim in the windows you don't use)
            let view = view.clone();
            w.connect_is_active_notify(move |_| view.queue_draw());
        }
        let view = self.views[2].clone();
        let picked = self.playlist.tree.selection();
        picked.connect_changed(move |_| view.queue_draw());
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
                if w.is_mapped() && w.window().is_none_or(|win| !win.state().contains(gtk::gdk::WindowState::ICONIFIED)) {
                    if let Some(a) = weak.upgrade() {
                        let pos = w.position();
                        a.hidden_pos.borrow_mut().insert(i, pos);
                        if i == 0 {
                            if let Some((req_x, req_y)) = a.default_origin.get() {
                                let (dx, dy) = (pos.0 - req_x, pos.1 - req_y);
                                if dx != 0 || dy != 0 {
                                    a.default_origin.set(None);
                                    a.realign_default_layout(pos.0, pos.1);
                                }
                            }
                        }
                    }
                }
                false
            });
            if i == 0 {
                // Stop watching for initial WM offset once windows settle, so manual drags aren't affected.
                let weak = Rc::downgrade(self);
                w.connect_map(move |_| {
                    let weak = weak.clone();
                    glib::timeout_add_local_once(Duration::from_millis(800), move || {
                        if let Some(a) = weak.upgrade() {
                            if let Some((req_x, req_y)) = a.default_origin.take() {
                                let pos = a.windows[0].position();
                                if pos != (req_x, req_y) {
                                    a.realign_default_layout(pos.0, pos.1);
                                }
                            }
                        }
                    });
                });
            }
            let weak = Rc::downgrade(self);
            w.connect_show(move |_| {
                if let Some(a) = weak.upgrade() {
                    a.fit_saved_panel(i);
                }
            });
            w.drag_dest_set(
                gtk::DestDefaults::ALL,
                &["text/uri-list", "text/plain", "UTF8_STRING"]
                    .map(|kind| gtk::TargetEntry::new(kind, gtk::TargetFlags::OTHER_APP, 0)),
                gtk::gdk::DragAction::COPY,
            );
            w.connect_drag_data_received(move |_, _, _, _, data, _, _| {
                let (mut files, mut skins) = (vec![], vec![]);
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
                        if skin_browser::may_be(&path) {
                            skins.push(path)
                        } else if import::is_list(&path) {
                            a.import_list(Some(&path));
                            return;
                        } else {
                            files.push(path)
                        }
                    }
                }
                if !skins.is_empty() {
                    a.add_skins(skins)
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
            let kept: RefCell<Option<([i32; 4], cairo::Surface)>> = Default::default();
            v.connect_draw(move |view, c| {
                if a.draw_modern(i, c) {
                    return glib::Propagation::Stop;
                }
                let (width, height) = (view.width_request(), view.height_request());
                let p = a.p.borrow();
                let close = p.bar == Some((i, controls::Button::Close));
                let state = [a.windows[i].is_active(), close];
                let mut seen = skin::Seen {
                    front: state[0],
                    rolled: a.rolls.borrow().contains_key(&i),
                    on_top: a.cfg.borrow().on_top,
                    double: width >= 550,
                    picked: 0,
                    list_total: None,
                };
                let frame = |c: &cairo::Context, title: &str| {
                    let now = state[0] as i32 + 2 * close as i32;
                    let key = [width, height, p.look, now];
                    let mut kept = kept.borrow_mut();
                    if kept.as_ref().is_none_or(|k| k.0 != key) {
                        let alpha = cairo::Content::ColorAlpha;
                        let new = c.target().create_similar(alpha, width, height);
                        let Ok(new) = new else {
                            return ui::frame(&p, c, title, (width, height), state);
                        };
                        if let Ok(c) = cairo::Context::new(&new) {
                            ui::frame(&p, &c, title, (width, height), state)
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
                        p.draw(c, seen);
                        if !p.shaded && p.classic {
                            classic::letters(&p, c, seen.on_top, seen.double)
                        }
                    }
                    1 => {}
                    2 => {
                        let songs = &p.queue.tracks;
                        let picked = a.playlist_picks(&p.queue);
                        seen.picked = picked.iter().filter_map(|i| songs.get(*i))
                            .map(|t| t.dur).fold(0, u64::saturating_add);
                        seen.list_total = a.up_next_duration();
                        skin::playlist(&p, c, width / 2, height.max(222) / 2 - 38, seen)
                    }
                    3 => frame(c, "SORANIX LIBRARY"),
                    4 => skin::equalizer(&p, c, seen),
                    6 => frame(c, "SORANIX NOW PLAYING"),
                    _ => {
                        frame(c, "VISUALIZER");
                        a.draw_visual(&p, c, width, height);
                    }
                }
                let _ = c.restore();
                if matches!(i, 0 | 2 | 3 | 5 | 6)
                    && !(i == 0 && p.shaded)
                    && !seen.rolled
                    // (a skin's frame has its own marks in the corner)
                    && (p.classic || (i != 0 && p.art.look.bottom.is_none()))
                {
                    resize::draw_grip(&p, c, width, height);
                }
                glib::Propagation::Stop
            });
            match i {
                2 => put(
                    &fixed,
                    &self.playlist_view,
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
                if a.modern_press(i, e) {
                    return glib::Propagation::Stop;
                }
                let (x, y) = e.position();
                let scale = if i == 0 {
                    550. / a.views[0].width_request() as f64
                } else {
                    1.
                };
                let (x, y) = ((x * scale) as i32, (y * scale) as i32);
                let w = &a.windows[i];
                if i == 0 && y >= 28 && a.p.borrow().mini_bar() {
                    a.mini_press(e, x / 2, y / 2);
                    return glib::Propagation::Stop;
                }
                if e.button() == 3 {
                    if i == 0 && on_visual(x / 2, y / 2) {
                        a.mini_menu()
                    } else if i == 0 && a.p.borrow().logo_at(x / 2, y / 2) {
                        a.logo_ticks()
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
                if i == 0 && e.button() == 1 && on_visual(x / 2, y / 2) {
                    match e.event_type() {
                        gtk::gdk::EventType::ButtonPress => a.visual_click(),
                        gtk::gdk::EventType::DoubleButtonPress => a.visual_twice(),
                        _ => {}
                    }
                    return glib::Propagation::Stop;
                }
                if i == 4 && e.button() == 1 && a.rolls.borrow().contains_key(&4) {
                    if a.grab_at(4, x / 2, y / 2) != controls::Grab::None {
                        a.click(4, x / 2, y / 2, false);
                        return glib::Propagation::Stop;
                    }
                }
                if i != 0 && e.button() == 1 {
                    let b = a.bar_at(i, x / 2, y / 2);
                    if b != controls::Button::None {
                        if e.event_type() == gtk::gdk::EventType::ButtonPress {
                            a.button_down(i, b, (x / 2, y / 2))
                        }
                        return glib::Propagation::Stop;
                    }
                }
                let alt = e.state().contains(gtk::gdk::ModifierType::MOD1_MASK);
                if i == 0 && y < 28 && alt && (36..486).contains(&x) && a.p.borrow().art.look.has.egg {
                    if e.event_type() == gtk::gdk::EventType::ButtonPress {
                        let mut p = a.p.borrow_mut();
                        p.egg = !p.egg
                    }
                    a.views[0].queue_draw();
                    return glib::Propagation::Stop;
                }
                // (rolled up, the strip's own small buttons are between them)
                let small = i == 0 && a.p.borrow().mini_bar();
                let own = i == 0 && a.p.borrow().classic;
                let strip = i == 0 && a.p.borrow().shaded && !small && !own && (336..=488).contains(&x);
                if i == 0 && y < 28 && e.button() == 1 && !strip {
                    let b = a.button_here(0, x / 2, y / 2);
                    if b != controls::Button::None {
                        // (a quick second click isn't a double click on the title)
                        if e.event_type() == gtk::gdk::EventType::ButtonPress {
                            a.button_down(0, b, (x / 2, y / 2))
                        }
                        return glib::Propagation::Stop;
                    }
                }
                if y < BARS[i] {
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
                        && !own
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
                        if i == 0 && a.mini.borrow().is_some() {
                            a.mini_mode()
                        } else {
                            a.shade(i)
                        }
                    } else if i == 0 && x >= 486 {
                        a.mini_mode();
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
                    let twice = e.event_type() == gtk::gdk::EventType::DoubleButtonPress;
                    if i == 0 && e.button() == 1 && twice && on_title(x / 2, y / 2) {
                        a.player_option(2)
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
                if a.modern_wheel(i, e) {
                    return glib::Propagation::Stop;
                }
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
                let grab = a.grab_at(i, (x * z) as i32, (y * z) as i32);
                match grab {
                    controls::Grab::Band(n) => {
                        let now = a.p.borrow().gains[n];
                        a.set_band(n, now + sign)
                    }
                    controls::Grab::Balance | controls::Grab::BarBalance => {
                        let now = a.p.borrow().balance;
                        a.set_balance(now + sign as f32 * 0.1);
                        a.redraw()
                    }
                    controls::Grab::Seek => a.seek_by(sign),
                    _ if i == 0 && e.state().contains(gtk::gdk::ModifierType::SHIFT_MASK) => a.seek_by(sign),
                    _ if i == 0 || grab == controls::Grab::BarVolume => a.volume_by(sign),
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            });
            self.cursors_listen(i, v);
            if matches!(i, 0 | 4) {
                self.modern_listen(i, v)
            }
            if i == 0 {
                v.add_events(gtk::gdk::EventMask::POINTER_MOTION_MASK | gtk::gdk::EventMask::LEAVE_NOTIFY_MASK);
                let a = self.clone();
                v.connect_leave_notify_event(move |_, e| {
                    // (the switch opens: the mouse is still there)
                    if e.mode() == gtk::gdk::CrossingMode::Normal {
                        a.logo_over(false)
                    }
                    glib::Propagation::Proceed
                });
                v.set_has_tooltip(true);
                let a = self.clone();
                v.connect_query_tooltip(move |v, x, y, _, tip| {
                    let (x, y) = a.on_player((x as f64, y as f64));
                    if a.modern_place(0).is_some() {
                        return false;
                    }
                    let text = match a.button_here(0, x, y) {
                        controls::Button::Minimize => "Minimize",
                        controls::Button::Mini => "Mini mode (Ctrl+M)",
                        _ => "",
                    };
                    if !text.is_empty() {
                        tip.set_text(Some(&popup::tr(a.language(), text)));
                        return true;
                    }
                    if a.is_modern() || !a.p.borrow().logo_at(x, y) {
                        return false;
                    }
                    let z = v.width_request() as f64 / 275.;
                    let [x, y, side] = [247., 86., 23.].map(|n| (n * z) as i32);
                    tip.set_tip_area(&gtk::gdk::Rectangle::new(x, y, side, side));
                    tip.set_text(Some(&a.logo_says()));
                    true
                });
            }
            let a = self.clone();
            v.connect_button_release_event(move |_, e| {
                a.drag.take();
                if a.modern_release(i, e.position()) {
                    return glib::Propagation::Stop;
                }
                a.slide_end();
                a.button_up();
                glib::Propagation::Proceed
            });
            let a = self.clone();
            v.connect_motion_notify_event(move |_, e| {
                if a.modern_place(i).is_some() {
                    if !(e.state().contains(gtk::gdk::ModifierType::BUTTON1_MASK) && a.move_drag(e.root())) {
                        a.modern_move(i, e.position());
                    }
                    return glib::Propagation::Stop;
                }
                if i == 0 {
                    let (x, y) = a.on_player(e.position());
                    let over = a.p.borrow().logo_at(x, y);
                    a.logo_over(over)
                }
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
                let (x, y) = ((x * z).floor() as i32, (y * z).floor() as i32);
                if !a.button_drag(i, x, y) {
                    a.click(i, x, y, true)
                }
                glib::Propagation::Stop
            });
        }
        // An empty playlist says how songs get in it. (Drawn after the list, not below it.)
        let a = Rc::downgrade(self);
        self.playlist.tree.connect_local("draw", true, move |v| {
            let empty = |a: &Rc<App>| a.p.borrow().queue.tracks.is_empty();
            if let (Some(a), Ok(tree), Ok(c)) = (a.upgrade().filter(empty), v[0].get(), v[1].get())
            {
                a.draw_hint(&tree, &c)
            }
            Some(false.to_value())
        });
        let a = self.clone();
        let tree = &self.playlist.tree;
        tree.connect_row_activated(move |_, path, _| {
            if let Some(row) = path
                .indices()
                .first()
                .copied()
                .and_then(|i| usize::try_from(i).ok())
            {
                a.play_row(row, false);
            }
        });
        self.drag_from(&self.playlist, false);
        let a = self.clone();
        tree.connect_button_press_event(move |tree, e| {
            if e.button() != 3 {
                return glib::Propagation::Proceed;
            }
            let (x, y) = e.position();
            let Some((Some(path), _, _, _)) = tree.path_at_pos(x as i32, y as i32) else {
                return glib::Propagation::Proceed;
            };
            let picked = tree.selection();
            if !picked.path_is_selected(&path) {
                picked.unselect_all();
                picked.select_path(&path)
            }
            a.song_menu(a.playlist.selected(), false);
            glib::Propagation::Stop
        });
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
        // (through the equalizer the volume is Soranix's own)
        #[cfg(windows)]
        if let Some(s) = self.soloist_playing().filter(|s| s.direct()) {
            s.volume(v)
        }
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
        self.forget_goal();
        let paused_to = {
            let p = self.p.borrow();
            (p.state() == State::Paused).then(|| p.time().1).filter(|len| *len > 1)
                .map(|len| (len as f64 * f / 1_000_000.) as i64)
        };
        if !self.librespot_command("Seek", Some(f))
            && !self.external_command("Seek", Some(f))
            && !self.spotify_web_command("Seek", Some(f))
        {
            if self.youtube_active() {
                self.seek_youtube(f);
            } else {
                let p = self.p.borrow();
                p.a.seek(f);
                let len = p.a.time().1;
                // (the end may come before the next look at the clock)
                if len > 1 {
                    self.heard.set(((len as f64 * f) as u64, len))
                }
            }
        }
        if let Some(to) = paused_to {
            self.lyrics_seek(to);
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
            1 if self.catalog.opening(self.play_id.get()) => {
                // Pressing again would only start the wait anew.
                self.say("Still opening the Spotify app…", 8000)
            }
            // (an app that is gone has no song to go on with: then it starts below)
            1 if self.external_command("Play", None) => {}
            1 if state == State::Paused => self.pause(),
            1 if self.librespot_command("Play", None) => {}
            1 => {
                // The song picked in the playlist, or the one it stands on, whatever service
                // it is from: a mixed playlist plays in the order it is shown.
                self.failures.set(0);
                let old = self.cfg.borrow_mut().cue.take();
                let empty = {
                    let p = self.p.borrow();
                    p.queue.tracks.is_empty()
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
                let picked = self.playlist_picks(&self.p.borrow().queue).first().copied();
                if let Some(row) = picked.filter(|_| self.up_next_on()) {
                    return self.play_row(row, true);
                }
                {
                    let mut p = self.p.borrow_mut();
                    if let Some(row) = picked.filter(|_| picked != p.queue.index()) {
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
    /// A click on the small visualizer: its next look (bars, a line, off), once it is sure that
    /// no second click makes it a double-click.
    pub(super) fn visual_click(self: &Rc<Self>) {
        let turn = self.modern.click.get().wrapping_add(1);
        self.modern.click.set(turn);
        let a = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(260), move || {
            if a.modern.click.get() == turn {
                let was = a.p.borrow().mini_vis;
                a.mini_click.set(Some((std::time::Instant::now(), was)));
                a.show_visual((was + 1) % 3)
            }
        });
    }
    /// A double-click there: MilkDrop opens or closes, and the look stays.
    pub(super) fn visual_twice(self: &Rc<Self>) {
        self.modern.click.set(self.modern.click.get().wrapping_add(1));
        // (a slow one: the first click had changed the look already)
        if let Some((at, was)) = self.mini_click.take() {
            if at.elapsed() < Duration::from_millis(600) {
                self.show_visual(was)
            }
        }
        self.milkdrop()
    }
    fn show_visual(self: &Rc<Self>, look: u8) {
        self.p.borrow_mut().mini_vis = look;
        let name = ["VISUALIZER: BARS", "VISUALIZER: SCOPE", "VISUALIZER: OFF"][look as usize % 3];
        self.flash(name, 1500);
        self.modern_tick();
        self.views[0].queue_draw()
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
    pub(super) fn player_option(self: &Rc<Self>, index: i32) {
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
    /// A place of the player in its own 275 × 116 pixels.
    pub(super) fn on_player(&self, (x, y): (f64, f64)) -> (i32, i32) {
        let z = 275. / self.views[0].width_request().max(1) as f64;
        ((x * z).floor() as i32, (y * z).floor() as i32)
    }
    /// A press on the row of mini mode.
    fn mini_press(self: &Rc<Self>, e: &gtk::gdk::EventButton, x: i32, y: i32) {
        use gtk::gdk::EventType;
        let row = self.p.borrow().queue.index();
        let song = (39..=143).contains(&x) && y < 30;
        match (e.button(), row) {
            (1, _) => {}
            (3, Some(row)) if song => return self.song_menu(vec![row], true),
            (3, _) => return self.menu(),
            _ => return,
        }
        let button = self.button_here(0, x, y);
        let nothing = button == controls::Button::None && self.grab_at(0, x, y) == controls::Grab::None;
        match e.event_type() {
            EventType::DoubleButtonPress if song => {
                self.drag.take();
                self.mini_mode()
            }
            EventType::ButtonPress if nothing && (6..36).contains(&x) => {
                let on = self.p.borrow().remaining;
                self.set_time_mode(!on)
            }
            EventType::ButtonPress if nothing => self.begin_drag(0, e),
            EventType::ButtonPress => self.click(0, x, y, false),
            _ => {}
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
        let button = self.button_here(i, x, y);
        if button != controls::Button::None {
            self.button_down(i, button, (x, y));
            return;
        }
        self.press(i, x, y)
    }
    /// What is at this place does its work.
    pub(super) fn press(self: &Rc<Self>, i: usize, x: i32, y: i32) {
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
                            let of = p.queue.current().map_or(p.service, |t| t.service);
                            let own = cfg.service_eq.get(equalizer::home(of).0);
                            let (on, gains) = own.map_or((None, cfg.base_eq), |e| e.parts());
                            p.gains = gains.map(|v| v.clamp(-12., 12.));
                            p.enabled = on.or(cfg.base_on).unwrap_or(p.enabled);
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
                    drop(p);
                    self.eq_note();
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
                        38..=58 if self.up_next_on() => self.remove_selected(),
                        13..=33 => self.strip_menu(0),
                        38..=58 => self.strip_menu(1),
                        63..=83 => self.strip_menu(2),
                        88..=108 => self.strip_menu(3),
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
            let dy = y - (self.views[2].height_request() / 2 - 38);
            if dy < 6 {
                return;
            }
            // (LIST opens the whole menu: a skin's strip has room for three things)
            match x {
                43..=66 if self.up_next_on() => self.remove_selected(),
                14..=37 => self.strip_menu(0),
                43..=66 => self.strip_menu(1),
                72..=95 => self.strip_menu(2),
                101..=125 => self.strip_menu(3),
                230..=255 => self.list_menu(),
                128..=187 if dy >= 20 => self.transport((x - 128) / 10),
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
            _ => {}
        }
        self.redraw()
    }
    /// The small buttons over ADD, REM, SEL or MISC, as the skin draws them.
    fn strip_menu(self: &Rc<Self>, which: usize) {
        type Does = fn(&Rc<App>);
        let does: &[(&str, Does)] = match which {
            // ADD URL, ADD DIR, ADD FILE
            0 => &[
                ("Add a link to the playlist", |a| a.add_link()),
                ("Add a folder to the playlist", |a| a.choose_files(true, local::Take::Append)),
                ("Add files to the playlist", |a| a.choose_files(false, local::Take::Append)),
            ],
            // REM ALL, CROP, REM SEL, REM MISC
            1 => &[
                ("Clear playlist", |a| a.clear_playlist()),
                ("Keep only the selected songs", |a| {
                    let picked = a.playlist.selected();
                    if picked.is_empty() {
                        return a.flash("SELECT SONGS FIRST", 1500);
                    }
                    let all = a.p.borrow().queue.tracks.len();
                    let mut keep = vec![false; all];
                    for i in picked {
                        if i < all {
                            keep[i] = true;
                        }
                    }
                    let rows: Vec<usize> = (0..all).filter(|&i| !keep[i]).collect();
                    a.remove_rows(&rows)
                }),
                ("Remove the selected songs", |a| {
                    if a.playlist.selected().is_empty() {
                        return a.flash("SELECT SONGS FIRST", 1500);
                    }
                    a.remove_selected()
                }),
                ("Remove duplicates or missing files", |a| a.clean_menu()),
            ],
            // INV SEL, SEL ZERO, SEL ALL
            2 => &[
                ("Turn the selection round", |a| {
                    let table = a.playlist_table();
                    let (tree, picked) = (&table.tree, table.selected());
                    let s = tree.selection();
                    s.select_all();
                    for i in picked {
                        s.unselect_path(&gtk::TreePath::from_indicesv(&[i as i32]))
                    }
                }),
                ("Select none", |a| a.playlist_table().tree.selection().unselect_all()),
                ("Select all", |a| a.playlist_table().tree.selection().select_all()),
            ],
            // SORT LIST, FILE INF, MISC OPTS
            _ => &[
                ("Sort the playlist", |a| a.sort_menu()),
                ("Song info", |a| {
                    let picked = {
                        let p = a.p.borrow();
                        let rows = a.playlist_picks(&p.queue);
                        rows.first().and_then(|&i| p.queue.tracks.get(i)).cloned()
                    };
                    match picked {
                        Some(t) => a.song_info(&t),
                        None => a.player_option(2),
                    }
                }),
                ("List options", |a| a.list_menu()),
            ],
        };
        let m = gtk::Menu::new();
        m.set_widget_name("skin-strip");
        m.set_reserve_toggle_size(false);
        for (row, &(label, act)) in does.iter().enumerate() {
            let item = drawn_item();
            item.set_size_request(50, 36);
            item.set_tooltip_text(Some(&popup::tr(self.language(), label)));
            item.connect_draw(move |item, c| {
                let lit = item.state_flags().contains(gtk::StateFlags::PRELIGHT);
                bars::with(|p| {
                    c.scale(2., 2.);
                    skin::paint::strip(p, c, which, row, lit)
                });
                glib::Propagation::Stop
            });
            let a = Rc::downgrade(self);
            item.connect_activate(move |_| {
                // (after the strip is gone: some of them open a menu)
                let a = a.clone();
                glib::idle_add_local_once(move || {
                    if let Some(a) = a.upgrade() {
                        act(&a)
                    }
                });
            });
            m.append(&item)
        }
        m.show_all();
        let (w, h) = (self.views[2].width_request(), self.views[2].height_request());
        let own = self.p.borrow().classic;
        let strip = &skin::STRIPS[which];
        let x = match own {
            true => 24 + 50 * which as i32,
            false if strip.right => w - 2 * (strip.at + 22),
            false => 2 * strip.at,
        };
        let Some(win) = self.windows[2].window() else {
            return;
        };
        // Its lowest button lies over the one that opened it.
        let spot = gtk::gdk::Rectangle::new(x - 6, h - if own { 22 } else { 25 }, 50, 1);
        let from = gtk::gdk::Gravity::NorthWest;
        m.popup_at_rect(&win, &spot, from, gtk::gdk::Gravity::SouthWest, None);
    }
    /// Take the picked songs out of the playlist. The one that plays plays to its end.
    pub(super) fn remove_selected(&self) {
        let rows = self.playlist_picks(&self.p.borrow().queue);
        self.remove_rows(&rows)
    }
    pub(super) fn remove_rows(&self, rows: &[usize]) {
        if rows.is_empty() {
            return;
        }
        {
            let mut p = self.p.borrow_mut();
            let still = p.state() == State::Null;
            let idle = still && p.queue.index().is_some_and(|i| rows.contains(&i));
            p.queue.remove(rows);
            if idle {
                // It does not play: do not hold on to a song that is no longer in the list.
                p.queue.settle();
            }
        }
        self.playlist.tree.selection().unselect_all();
        self.refresh_queue()
    }
}

/// A menu item that is only drawn. GTK takes one with nothing in it for a line between others:
/// that can't be chosen.
fn drawn_item() -> gtk::MenuItem {
    let item = gtk::MenuItem::new();
    item.add(&gtk::Box::new(gtk::Orientation::Horizontal, 0));
    item
}
#[test]
#[ignore = "opens GTK"]
fn a_drawn_menu_item_can_be_chosen() {
    gtk::init().unwrap();
    let choose = |item: gtk::MenuItem| {
        let m = gtk::Menu::new();
        m.append(&item);
        m.show_all();
        m.select_first(false);
        m.selected_item().is_some()
    };
    assert!(choose(drawn_item()));
    assert!(!choose(gtk::MenuItem::new()));
}

pub(super) fn caption(b: &gtk::Button) -> String {
    let label = b.label().unwrap_or_default();
    label.trim_start_matches('_').to_uppercase()
}
/// The width a button needs for its lamp and its letters at their full size.
pub(super) fn button_width(caption: &str) -> i32 {
    let caption = caption.to_uppercase();
    let letters = caption.chars().map(|ch| {
        // (letters of other scripts come from a font of 11 pixels)
        font::glyph(ch).map_or(11, |g| (g.find('|').unwrap_or(3) as i32 + 1) * 2)
    });
    let width = letters.sum::<i32>() - 2;
    if caption.chars().count() == 1 {
        width + 14
    } else if width + 22 < 60 {
        width + 22
    } else {
        width + 26
    }
}
/// An arrow that goes round, in the middle of its button: too fine for the letters' few pixels.
fn refresh_icon(b: &gtk::Button, c: &cairo::Context, shift: i32, ink: (f64, f64, f64)) {
    const R: f64 = 5.5;
    let _ = c.save();
    c.translate((b.allocated_width() / 2 + shift) as f64, (b.allocated_height() / 2 + shift) as f64);
    c.set_source_rgb(ink.0, ink.1, ink.2);
    c.set_line_width(2.);
    // (from the arrow's head at the upper right, the long way round)
    let end = -0.7f64;
    c.new_path();
    c.arc(0., 0., R, 0.35, end + std::f64::consts::TAU);
    let _ = c.stroke();
    c.translate(R * end.cos(), R * end.sin());
    c.rotate(end + std::f64::consts::FRAC_PI_2);
    for (x, y) in [(-1., -4.2), (4.6, 0.), (-1., 4.2)] {
        c.line_to(x, y)
    }
    c.close_path();
    let _ = c.fill();
    let _ = c.restore();
}
/// An arrow into a tray, in the middle of its button.
fn download_icon(b: &gtk::Button, c: &cairo::Context, shift: i32, ink: (f64, f64, f64)) {
    let (x, y) = (b.allocated_width() / 2 + shift, b.allocated_height() / 2 + shift);
    c.set_source_rgb(ink.0, ink.1, ink.2);
    let bar = |dx: i32, dy: i32, w: i32, h: i32| {
        c.rectangle((x + dx) as f64, (y + dy) as f64, w as f64, h as f64);
        let _ = c.fill();
    };
    bar(-2, -7, 4, 5);
    for row in 0..5 {
        bar(row - 5, row - 2, 10 - 2 * row, 1)
    }
    bar(-7, 2, 2, 5);
    bar(5, 2, 2, 5);
    bar(-5, 5, 10, 2);
}
/// Discord's mark: its outline and the two eyes, in a box of 24.
#[rustfmt::skip]
const DISCORD: [&[(f64, f64)]; 3] = [
    &[(20.32, 4.37), (15.43, 2.85), (15.27, 3.15), (15.11, 3.47), (14.95, 3.8), (14.82, 4.1), (9.33, 4.1), (9.2, 3.8), (9.04, 3.47), (8.88, 3.15), (8.71, 2.85), (3.83, 4.37), (1.8, 7.85), (0.57, 11.29), (0.04, 14.69), (0.1, 18.06), (6.17, 21.12), (6.53, 20.61), (6.86, 20.09), (7.18, 19.55), (7.47, 19.), (6.94, 18.79), (6.42, 18.55), (5.92, 18.3), (5.43, 18.02), (5.56, 17.92), (5.68, 17.82), (5.81, 17.72), (5.93, 17.62), (8.93, 18.63), (11.98, 18.97), (15.02, 18.63), (17.99, 17.62), (18.11, 17.72), (18.24, 17.82), (18.36, 17.92), (18.49, 18.02), (18., 18.3), (17.49, 18.55), (16.98, 18.79), (16.45, 19.), (16.74, 19.55), (17.06, 20.09), (17.39, 20.61), (17.75, 21.12), (23.82, 18.06), (23.86, 14.3), (23.25, 10.78), (22.04, 7.48), (20.27, 4.37)],
    &[(8.02, 15.33), (7.18, 15.14), (6.5, 14.62), (6.03, 13.85), (5.86, 12.91), (6.03, 11.97), (6.49, 11.2), (7.18, 10.68), (8.02, 10.49), (8.87, 10.68), (9.56, 11.2), (10.02, 11.97), (10.18, 12.91), (10.01, 13.85), (9.55, 14.62), (8.86, 15.14), (8.02, 15.33)],
    &[(16., 15.33), (15.16, 15.14), (14.48, 14.62), (14.01, 13.85), (13.84, 12.91), (14.01, 11.97), (14.47, 11.2), (15.15, 10.68), (16., 10.49), (16.85, 10.68), (17.54, 11.2), (18., 11.97), (18.16, 12.91), (17.99, 13.85), (17.53, 14.62), (16.85, 15.14), (16., 15.33)],
];
fn discord_icon(b: &gtk::Button, c: &cairo::Context, shift: i32, ink: (f64, f64, f64)) {
    const SIZE: f64 = 17.;
    let _ = c.save();
    c.translate((b.allocated_width() / 2 + shift) as f64, (b.allocated_height() / 2 + shift) as f64);
    c.scale(SIZE / 24., SIZE / 24.);
    c.set_source_rgb(ink.0, ink.1, ink.2);
    c.set_fill_rule(cairo::FillRule::EvenOdd);
    c.new_path();
    for part in DISCORD {
        c.new_sub_path();
        for (x, y) in part {
            c.line_to(x - 12., y - 12.)
        }
        c.close_path()
    }
    let _ = c.fill();
    let _ = c.restore();
}
fn plus_icon(b: &gtk::Button, c: &cairo::Context, shift: i32, ink: (f64, f64, f64)) {
    let (x, y) = (b.allocated_width() / 2 + shift, b.allocated_height() / 2 + shift);
    c.set_source_rgb(ink.0, ink.1, ink.2);
    c.rectangle((x - 6) as f64, (y - 1) as f64, 12., 2.);
    c.rectangle((x - 1) as f64, (y - 6) as f64, 2., 12.);
    let _ = c.fill();
}
/// The button of Now Playing that puts the lyrics below the cover, or beside it: what one gets.
fn layout_icon(b: &gtk::Button, c: &cairo::Context, shift: i32, ink: (f64, f64, f64)) -> bool {
    if b.label().is_some_and(|l| l == "⟳") {
        refresh_icon(b, c, shift, ink);
        return true;
    }
    if b.label().is_some_and(|l| l == "+") {
        plus_icon(b, c, shift, ink);
        return true;
    }
    if b.label().is_some_and(|l| l == "Discord") {
        // (the light buttons have no other way to say that it is on)
        let blue = b.widget_name() == "active" && bars::with(|p| p.classic) == Some(true);
        discord_icon(b, c, shift, if blue { (0.35, 0.4, 0.95) } else { ink });
        return true;
    }
    if b.widget_name() == "download" {
        download_icon(b, c, shift, ink);
        return true;
    }
    let below = match b.widget_name().as_str() {
        "now-turn" => true,
        "now-turn-back" => false,
        _ => return false,
    };
    let (w, h) = (b.allocated_width(), b.allocated_height());
    let (iw, ih) = if below { (10, 15) } else { (16, 9) };
    let (x, y) = ((w - iw) / 2 + shift, (h - ih) / 2 + shift);
    c.set_source_rgb(ink.0, ink.1, ink.2);
    let bar = |x: i32, y: i32, w: i32, h: i32| {
        c.rectangle(x as f64, y as f64, w as f64, h as f64);
        let _ = c.fill();
    };
    // (the cover is a full square, the lyrics are lines)
    let (tx, ty) = if below {
        bar(x, y, 10, 8);
        (x, y + 10)
    } else {
        bar(x, y, 8, 9);
        (x + 10, y)
    };
    for line in 0..if below { 2 } else { 3 } {
        bar(tx, ty + line * if below { 3 } else { 4 }, if below { 10 } else { 6 }, if below { 2 } else { 1 })
    }
    true
}
// Share the Now Playing face while keeping GTK's button, accelerator and accessibility behavior.
pub fn classic_button(b: &gtk::Button) {
    b.style_context().add_class("silver");
    // As wide as its letters need, also when they change; `put` gives it a place of its own.
    let fit = |b: &gtk::Button| {
        if let Some(label) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
            label.set_ellipsize(gtk::pango::EllipsizeMode::End)
        }
        if b.height_request() == -1 {
            b.set_size_request(button_width(&caption(b)), -1)
        }
    };
    fit(b);
    b.connect_label_notify(fit);
    b.connect_draw(|b, c| {
        let skinned = bars::with(|p| !p.classic && skinned_button(p, b, c));
        if skinned == Some(true) {
            return glib::Propagation::Stop;
        }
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
        let shift = if down { 1 } else { 0 };
        if layout_icon(b, c, shift, (0.16, 0.21, 0.28)) {
            return glib::Propagation::Stop;
        }
        let caption = caption(b);
        let icon = caption.chars().count() == 1;
        let pixels = caption.chars().all(|ch| font::glyph(ch).is_some());
        // Every pixel of a letter is as wide as it is high.
        let big = if h >= 18 { 2 } else { 1 };
        let words = (!pixels).then(|| skin::Words::new(c, &caption, 11., false));
        let width = match &words {
            Some(words) => words.width.ceil() as i32,
            None => skin::glyph_width(&caption) * big,
        };
        // The little lamp goes first when it gets tight.
        let left = if w < 60 { 14 } else { 18 };
        let lamp = !icon && left + width + 4 <= w;
        let left = if lamp { left } else { ((w - width) / 2).max(5) };
        if lamp {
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
        } else if lit && !down && !icon {
            rect(4, h - 6, w - 8, 2, 0x4fc21f);
        }
        let _ = c.save();
        c.rectangle(4., 4., (w - 8) as f64, (h - 8) as f64);
        c.clip();
        if b.is_sensitive() {
            c.set_source_rgb(0.16, 0.21, 0.28)
        } else {
            c.set_source_rgb(0.49, 0.53, 0.58)
        }
        if pixels && left + width + 4 <= w {
            c.translate(
                (left + shift) as f64,
                ((h - 5 * big).div_euclid(2) + shift) as f64,
            );
            c.scale(big as f64, big as f64);
            skin::display(c, &caption, 0, 0);
        } else {
            // Too long: smaller letters, not narrower ones.
            let words = words.unwrap_or_else(|| skin::Words::new(c, &caption, 11., true));
            let room = (w - left - 5).max(1) as f64;
            let small = (room / words.width.max(1.)).min(1.);
            let y = (h as f64 + 8. * small) / 2. + shift as f64;
            c.translate((left + shift) as f64, y.round());
            c.scale(small, small);
            words.show(c, 0., 0.);
        }
        let _ = c.restore();
        glib::Propagation::Stop
    });
}

/// The same button on a skin: the skin's own, with its words in the middle.
pub(super) fn skinned_button(p: &Player, b: &gtk::Button, c: &cairo::Context) -> bool {
    let (w, h) = (b.allocated_width(), b.allocated_height());
    let flags = b.state_flags();
    let down = flags.contains(gtk::StateFlags::ACTIVE);
    let lit = matches!(b.widget_name().as_str(), "now-lit" | "active");
    let over = flags.contains(gtk::StateFlags::PRELIGHT);
    let ink = skin::paint::button(p, c, (w, h), [down, lit, over]);
    let ink = if b.is_sensitive() { ink } else { skin::paint::faint(p) };
    let [r, g, bl] = ink.map(|v| v as f64 / 255.);
    c.set_source_rgb(r, g, bl);
    if layout_icon(b, c, down as i32, (r, g, bl)) {
        return true;
    }
    let caption = caption(b);
    let big = if h >= 18 { 2 } else { 1 };
    let width = skin::glyph_width(&caption) * big;
    let pixels = caption.chars().all(|ch| font::glyph(ch).is_some());
    let shift = down as i32;
    let _ = c.save();
    c.rectangle(3., 3., (w - 6) as f64, (h - 6) as f64);
    c.clip();
    if pixels && width + 6 <= w {
        let y = (h - 5 * big).div_euclid(2) + shift;
        c.translate(((w - width) / 2 + shift) as f64, y as f64);
        c.scale(big as f64, big as f64);
        skin::display(c, &caption, 0, 0)
    } else {
        // (smaller letters when it is too long, not narrower ones)
        let words = skin::Words::new(c, &caption, 11., pixels);
        let small = ((w - 8).max(1) as f64 / words.width.max(1.)).min(1.);
        let x = ((w as f64 - words.width * small) / 2.).round();
        let y = (h as f64 + 8. * small) / 2. + shift as f64;
        c.translate(x + shift as f64, y.round());
        c.scale(small, small);
        words.show(c, 0., 0.)
    }
    let _ = c.restore();
    if b.has_visible_focus() {
        c.set_line_width(1.);
        c.set_dash(&[1., 1.], 0.);
        c.set_source_rgb(r, g, bl);
        c.rectangle(4.5, 4.5, (w - 9) as f64, (h - 9) as f64);
        let _ = c.stroke();
        c.set_dash(&[], 0.)
    }
    true
}
/// The scrollbars of a list are the skin's own.
fn skinned_scrollbar(bar: &gtk::Scrollbar) {
    bar.add_events(
        gtk::gdk::EventMask::BUTTON_PRESS_MASK | gtk::gdk::EventMask::BUTTON_RELEASE_MASK,
    );
    let hold = Rc::new(Cell::new(skin::Hold::None));
    let size = |bar: &gtk::Scrollbar| (bar.allocated_width(), bar.allocated_height());
    let handle = |bar: &gtk::Scrollbar| {
        let upright = bar.orientation() == gtk::Orientation::Vertical;
        (upright, bar.slider_range())
    };
    let held = hold.clone();
    bar.connect_button_press_event(move |bar, e| {
        let (upright, on) = handle(bar);
        let at = if upright { e.position().1 } else { e.position().0 } as i32;
        let (w, h) = size(bar);
        let (thick, long) = if upright { (w, h) } else { (h, w) };
        held.set(match at {
            _ if (on.0..on.1).contains(&at) => skin::Hold::Handle,
            _ if at < thick => skin::Hold::Less,
            _ if at >= long - thick => skin::Hold::More,
            _ => skin::Hold::None,
        });
        bar.queue_draw();
        glib::Propagation::Proceed
    });
    let held = hold.clone();
    bar.connect_button_release_event(move |bar, _| {
        held.set(skin::Hold::None);
        bar.queue_draw();
        glib::Propagation::Proceed
    });
    bar.connect_draw(move |bar, c| {
        let drawn = bars::with(|p| {
            if p.classic {
                return false;
            }
            let (upright, on) = handle(bar);
            let name = bar.parent().map(|p| p.widget_name().to_string());
            match name.as_deref() {
                Some("list-scroll") => {
                    skin::paint::list_scrollbar(p, c, size(bar), on, hold.get())
                }
                _ => skin::paint::scrollbar(p, c, size(bar), on, upright, true, hold.get()),
            }
            true
        });
        if drawn == Some(true) {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
}

/// The buttons with a place of their own show their letters at full size.
#[test]
fn letters_fit_the_buttons() {
    for (caption, room) in [
        ("PREV", 56), ("NEXT", 56), ("RANDOM", 80),
        ("Play", 54), ("Enqueue", 83), ("More", 60), ("Search", 73), ("Theme", 68),
        ("⟳", 36), ("◀", 30), ("?", 28),
    ] {
        assert!(button_width(caption) <= room, "{caption}: {}", button_width(caption));
    }
    // (without the lamp, in the narrowest library)
    for (caption, room) in [("Folder", 141), ("Sync", 44), ("Customize", 88), ("Search", 55)] {
        assert!(skin::glyph_width(&caption.to_uppercase()) * 2 + 9 <= room, "{caption}");
    }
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

/// The same style once more, for the library's window alone.
fn for_library(css: &str) -> String {
    css.split_inclusive('}')
        .filter(|rule| rule.contains("#native"))
        .map(|rule| rule.replace("#native", "#native.library"))
        .collect()
}
#[cfg(test)]
mod color_tests {
    use super::*;
    #[test]
    fn the_library_has_a_style_of_its_own() {
        let css = "#native a, #native b {color:red;}\n#corner {color:blue;}\n#native.c {top:0}";
        let own = for_library(css);
        assert_eq!(own, "#native.library a, #native.library b {color:red;}\n#native.library.c {top:0}");
        // Every rule that has the colour is one that the library can have for itself.
        for rule in include_str!("player.css").split_inclusive('}') {
            assert!(!rule.contains("ACCENT") || rule.contains("#native"), "{rule}")
        }
    }
    #[test]
    fn the_player_has_the_colour_of_its_song() {
        gstreamer::init().unwrap();
        let root = if cfg!(windows) { "C:/" } else { "/" };
        let song = |service| {
            let file = format!("{root}a{service}.wav");
            let mut t = Track::file(std::path::Path::new(&file)).unwrap();
            t.service = service;
            t
        };
        let mut p = Player::for_tests();
        p.queue = Queue::beside(&p.queue, vec![song(SP), song(5)]);
        p.service = YT;
        p.classic = true;
        assert_eq!(p.home(), YT);
        // Asked for, and playing: the song's, whatever the library shows.
        p.starting = Some(std::time::Instant::now());
        assert_eq!(p.home(), p.queue.current().unwrap().service);
        p.service = 5;
        assert_eq!(p.home(), p.queue.current().unwrap().service);
        p.starting = None;
        assert_eq!(p.home(), 5);
        for state in [State::Playing, State::Paused] {
            p.a.state = state;
            assert_eq!(p.home(), p.queue.current().unwrap().service)
        }
        // Another skin goes with the library, as it always did.
        p.classic = false;
        assert_eq!(p.home(), 5);
        p.classic = true;
        p.a.state = State::Null;
        assert_eq!(p.home(), 5)
    }
}

#[test]
#[ignore = "GTK needs a display"]
fn a_whole_date_and_its_heading_fit_their_column() {
    gtk::init().unwrap();
    let table = Table::new(true);
    let width = |text: &str| {
        let l = table.tree.create_pango_layout(None);
        l.set_markup(&format!("<span font='Arial 15px'>{text}</span>"));
        l.pixel_size().0
    };
    assert!(width("2026-12-25") + 10 <= Table::DATE);
    for language in 0..5 {
        let name = popup::tr(language, "Date added");
        assert!(width(&format!("<b>{name}</b>")) + 8 <= Table::DATE, "{name}");
    }
    assert!(Table::COLUMNS.iter().sum::<i32>() + Table::DATE <= 720 - 212 - 6);
}
