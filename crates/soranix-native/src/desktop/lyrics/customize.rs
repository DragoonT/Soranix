//! "Customize lyrics": the themes and the ways a line comes in, with lyrics that show them.
use super::{motion, *};

/// Lyrics of our own, for the preview.
const SAMPLE: [&str; 8] = [
    "This is how your lyrics look",
    "Every line comes in its own way",
    "Pick a theme, pick an animation",
    "Watch the words light up one by one",
    "Some lines are a little longer, so that you see how they are wrapped",
    "Short ones too",
    "Press Apply when you like it",
    "And back to the start we go",
];
/// How long each of them is sung, in milliseconds.
const EACH: i64 = 2400;

/// The names to choose from, one of them picked.
fn choices(names: &[(&'static str, String)], picked: &str) -> (gtk::TreeView, gtk::ScrolledWindow) {
    let store = gtk::ListStore::new(&[glib::Type::STRING; 2]);
    for (name, shown) in names {
        store.insert_with_values(None, &[(0, name), (1, shown)]);
    }
    let list = gtk::TreeView::with_model(&store);
    list.set_widget_name("skin-list");
    list.set_headers_visible(false);
    list.set_enable_search(false);
    let (column, cell) = (gtk::TreeViewColumn::new(), gtk::CellRendererText::new());
    cell.set_padding(5, 3);
    gtk::prelude::TreeViewColumnExt::pack_start(&column, &cell, true);
    gtk::prelude::TreeViewColumnExt::add_attribute(&column, &cell, "text", 1);
    list.append_column(&column);
    let scroll = ui::scroller();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.add(&list);
    if let Some(at) = names.iter().position(|n| n.0 == picked) {
        let path = gtk::TreePath::from_indicesv(&[at as i32]);
        list.selection().select_path(&path);
        // (once it has its size)
        list.connect_map(move |l| l.scroll_to_cell(Some(&path), None::<&gtk::TreeViewColumn>, true, 0.4, 0.));
    }
    (list, scroll)
}
fn picked(list: &gtk::TreeView) -> Option<String> {
    let (model, at) = list.selection().selected()?;
    model.value(&at, 0).get().ok()
}
impl App {
    pub(in super::super) fn customize_lyrics(self: &Rc<Self>) {
        const NAME: &str = "CUSTOMIZE LYRICS";
        if let Some(d) = lists::shown(NAME) {
            return d.present();
        }
        let w = lists::Rows::new(self, NAME, 640, 430);
        let language = self.language();
        w.d.set_title(&popup::tr(language, NAME));
        let own = |name: &'static str| (name, popup::tr(language, name));
        let classic = self.p.borrow().classic;
        let themes: Vec<_> = THEMES.into_iter().filter(|n| *n != "Skin" || !classic).map(own).collect();
        let motions: Vec<_> = motion::ALL.into_iter().map(|m| own(m.1)).collect();
        let (theme, theme_box) = choices(&themes, self.lyrics_theme());
        let motion = motion::named(&self.cfg.borrow().lyrics_motion);
        let motion = motion::ALL.iter().find(|m| m.0 == motion).map_or("", |m| m.1);
        let (moves, moves_box) = choices(&motions, motion);

        let head = |text: &str| {
            let l = gtk::Label::new(Some(&popup::tr(language, text)));
            l.set_widget_name("song-info-head");
            l.set_xalign(0.);
            l
        };
        let side = gtk::Box::new(gtk::Orientation::Vertical, 4);
        side.set_size_request(190, -1);
        side.pack_start(&head("Theme"), false, false, 0);
        side.pack_start(&theme_box, true, true, 0);
        side.pack_start(&head("Animation"), false, false, 2);
        side.pack_start(&moves_box, true, true, 0);

        // The preview: the same lyrics as in Now Playing, with a song of their own.
        let view: Rc<view::View> = Default::default();
        let scroll = ui::scroller();
        scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::External);
        let since = Rc::new(Cell::new((Instant::now(), 0i64)));
        let at = since.clone();
        view.build(&scroll, &gtk::Label::new(None), move |row| {
            at.set((Instant::now(), row as i64 * EACH))
        });
        let lines: Vec<_> = (0..).zip(SAMPLE)
            .map(|(i, line)| ((i + 1) * EACH, popup::tr(language, line)))
            .collect();
        view.set(&lines, &gtk::Label::new(None));
        let preview = gtk::Box::new(gtk::Orientation::Vertical, 4);
        preview.pack_start(&head("Preview"), false, false, 0);
        preview.pack_start(&scroll, true, true, 0);

        let (a, v, t, m, at) = (Rc::downgrade(self), Rc::downgrade(&view), theme.clone(), moves.clone(), since.clone());
        let wear = Rc::new(move |again: bool| {
            let (Some(a), Some(v)) = (a.upgrade(), v.upgrade()) else { return };
            if let Some(name) = picked(&t) {
                v.set_theme(&name, a.lyrics_skin())
            }
            if let Some(name) = picked(&m) {
                v.set_motion(motion::named(&name))
            }
            if again {
                // On to the next line at once, to see it come in.
                let (from, start) = at.get();
                let now = start + from.elapsed().as_millis() as i64;
                at.set((Instant::now(), (now / EACH + 1) * EACH))
            }
        });
        wear(false);
        for list in [&theme, &moves] {
            let (wear, moving) = (wear.clone(), *list == moves);
            list.selection().connect_changed(move |_| wear(moving));
        }
        let v = Rc::downgrade(&view);
        view.each_frame(move || {
            let Some(v) = v.upgrade() else { return glib::ControlFlow::Break };
            let (from, start) = since.get();
            let ms = start + from.elapsed().as_millis() as i64;
            let row = (ms / EACH) as usize;
            if row > SAMPLE.len() {
                since.set((Instant::now(), EACH));
                v.restart();
                return glib::ControlFlow::Continue;
            }
            let fill = fill_index(&v.text(row), ms % EACH, Some(EACH));
            v.step(row, fill, Some(EACH));
            glib::ControlFlow::Continue
        });

        let body = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        body.set_margin(6);
        body.pack_start(&side, false, false, 0);
        body.pack_start(&preview, true, true, 0);
        w.d.content_area().pack_start(&body, true, true, 0);

        let a = self.clone();
        let (t, m) = (theme.clone(), moves.clone());
        let apply = Rc::new(move || {
            {
                let mut cfg = a.cfg.borrow_mut();
                if let Some(name) = picked(&t) {
                    cfg.lyrics_theme = name
                }
                if let Some(name) = picked(&m) {
                    cfg.lyrics_motion = name
                }
            }
            a.apply_lyrics_theme();
            a.save();
            a.say(&popup::tr(a.language(), "Lyrics look saved"), 2000)
        });
        // (a double click is as good as the button)
        for list in [&theme, &moves] {
            let apply = apply.clone();
            list.connect_row_activated(move |_, _, _| apply());
        }
        w.button("Apply", "Use this look for the lyrics in Now Playing", move || apply());
        let d = w.d.clone();
        w.button("Close", "Close   (Esc)", move || d.close());
        w.d.content_area().pack_start(&w.buttons, false, false, 0);
        // It lives as long as its window.
        let kept = RefCell::new(Some(view));
        w.d.connect_destroy(move |_| {
            kept.take();
        });
        w.d.show_all()
    }
}
