use super::*;
use gtk::cairo;
use local::Take;
use std::collections::{HashMap, HashSet};
/// How far from the right edge the buttons beside the page's title begin.
pub(super) const HEADER_RIGHT: i32 = 144;
pub struct SpotifyLogin {
    pub(super) scroll: gtk::ScrolledWindow,
    tab_free: gtk::Button,
    tab_prem: gtk::Button,
    pane_free: gtk::Box,
    pane_prem: gtk::Box,
    free_btn: gtk::Button,
    free_cancel: gtk::Button,
    dc_toggle: gtk::Button,
    dc_box: gtk::Box,
    dc_entry: gtk::Entry,
    dc_connect: gtk::Button,
    prem_direct_btn: gtk::Button,
    cid_toggle: gtk::Button,
    cid_box: gtk::Box,
    cid_entry: gtk::Entry,
    prem_btn: gtk::Button,
    #[cfg(windows)]
    pub(super) soloist: soloist::Setup,
    err: gtk::Label,
    pub(super) visible: Cell<bool>,
    free_tab: Cell<bool>,
    dc_shown: Cell<bool>,
    cid_shown: Cell<bool>,
}
impl SpotifyLogin {
    fn new() -> Self {
        let scroll = ui::scroller();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_widget_name("sp-login-scroll");
        scroll.set_no_show_all(true);

        let tab_free = gtk::Button::with_label("Spotify Free (YouTube audio)");
        let tab_prem = gtk::Button::with_label("Spotify Premium");
        let pane_free = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let pane_prem = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let free_btn = gtk::Button::with_label("Sign in with Spotify Free");
        free_btn.set_widget_name("sp-free-btn");
        free_btn.set_halign(gtk::Align::Start);

        let free_cancel = gtk::Button::with_label("Cancel");
        free_cancel.set_widget_name("sp-copy-btn");
        free_cancel.set_halign(gtk::Align::Start);
        free_cancel.set_no_show_all(true);

        let dc_toggle = gtk::Button::with_label("Or paste sp_dc cookie manually");
        dc_toggle.set_widget_name("sp-login-link");
        dc_toggle.set_relief(gtk::ReliefStyle::None);
        dc_toggle.set_halign(gtk::Align::Start);

        let dc_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        dc_box.set_no_show_all(true);
        let dc_entry = gtk::Entry::new();
        dc_entry.set_widget_name("sp-dc-entry");
        dc_entry.set_placeholder_text(Some("Paste sp_dc cookie value"));
        dc_entry.set_visibility(false);
        dc_entry.set_hexpand(true);
        let dc_connect = gtk::Button::with_label("Connect");
        dc_connect.set_widget_name("sp-dc-connect");

        let prem_direct_btn =
            gtk::Button::with_label("Connect Spotify");
        prem_direct_btn.set_widget_name("sp-free-btn");
        prem_direct_btn.set_halign(gtk::Align::Start);

        let cid_toggle = gtk::Button::with_label("Use my own Developer Client ID");
        cid_toggle.set_widget_name("sp-login-link");
        cid_toggle.set_relief(gtk::ReliefStyle::None);
        cid_toggle.set_halign(gtk::Align::Start);

        let cid_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        cid_box.set_no_show_all(true);

        let cid_entry = gtk::Entry::new();
        cid_entry.set_widget_name("sp-cid-entry");
        cid_entry.set_placeholder_text(Some("Client ID"));
        cid_entry.set_hexpand(true);
        let prem_btn = gtk::Button::with_label(if cfg!(windows) { "Save" } else { "Connect" });
        prem_btn.set_widget_name("sp-prem-btn");

        let err = gtk::Label::new(None);
        err.set_widget_name("sp-login-err");
        err.set_xalign(0.);
        err.set_line_wrap(true);
        err.set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
        err.set_max_width_chars(1);
        err.set_selectable(true);

        Self {
            scroll,
            tab_free,
            tab_prem,
            pane_free,
            pane_prem,
            free_btn,
            free_cancel,
            dc_toggle,
            dc_box,
            dc_entry,
            dc_connect,
            prem_direct_btn,
            cid_toggle,
            cid_box,
            cid_entry,
            prem_btn,
            #[cfg(windows)]
            soloist: soloist::Setup::new(),
            err,
            visible: Cell::new(false),
            free_tab: Cell::new(true),
            dc_shown: Cell::new(false),
            // (on Windows it is one of the steps)
            cid_shown: Cell::new(cfg!(windows)),
        }
    }
}

/// The heading of the page a service opens with.
pub(super) const DISCOVER: &str = "Discover new music";

/// How many covers are fetched side by side.
const AT_ONCE: usize = 6;

/// A card that waits for its picture.
type Card = (glib::WeakRef<gtk::Image>, Track);
/// A shelf of the Discover page: its title, its items and what to ask for the rest of it
/// (the shelf's id and where the next page starts).
type NdShelf = (String, Vec<Track>, Option<(String, Option<String>)>);

/// The call a list came from: for its next page, and to load it anew.
#[derive(Clone)]
struct Source {
    op: &'static str,
    args: Vec<Value>,
    name: String,
    cover: Option<String>,
    album: Option<String>,
}
impl Source {
    /// The call for the page that starts at `next`.
    fn page(&self, next: &str) -> Vec<Value> {
        let at = match self.op {
            "allSongs" | "liked" | "wave" => 0,
            "findPage" => 2,
            _ => 1,
        };
        let mut args = self.args.clone();
        args.resize(args.len().max(at + 1), Value::Null);
        args[at] = json!(next);
        args
    }

    fn for_refresh(self, previous: Option<Self>) -> Self {
        // A continuation extends the current view. Refresh still starts where that view began.
        previous.unwrap_or(self)
    }
}

#[test]
fn library_refresh_starts_from_the_first_page_after_loading_more() {
    let first = Source {
        op: "findPage",
        args: vec![json!("river"), json!("albums"), Value::Null],
        name: "Search: river".into(),
        cover: None,
        album: None,
    }
    .for_refresh(None);
    let page_two = Source { args: first.page("50"), ..first.clone() };
    assert_eq!(page_two.args[2], json!("50"));
    let refresh = page_two.for_refresh(Some(first));
    let page_three = Source { args: refresh.page("100"), ..refresh.clone() };
    let refresh = page_three.for_refresh(Some(refresh));
    assert_eq!(refresh.args, [json!("river"), json!("albums"), Value::Null]);
    assert_eq!(refresh.page("150")[2], json!("150"));
}

fn append_results(rows: &mut Vec<Track>, mut more: Vec<Track>) {
    let seen: HashSet<_> = rows.iter().map(|t| (t.kind.as_str(), t.id.as_str())).collect();
    more.retain(|t| !seen.contains(&(t.kind.as_str(), t.id.as_str())));
    rows.extend(more);
}

#[test]
fn later_library_results_keep_items_with_the_same_id_of_another_kind() {
    let result = |kind: &str, id: &str| Track {
        service: 1,
        kind: kind.into(),
        id: id.into(),
        ..Track::empty()
    };
    let mut rows = vec![result("album", "17")];
    append_results(
        &mut rows,
        vec![result("album", "17"), result("track", "17"), result("track", "42")],
    );
    let keys: Vec<_> = rows.iter().map(|t| (t.kind.as_str(), t.id.as_str())).collect();
    assert_eq!(keys, [("album", "17"), ("track", "17"), ("track", "42")]);
}

/// A page of the library to come back to.
struct View {
    rows: Vec<Track>,
    heading: String,
    page: Option<&'static str>,
    message: bool,
    count: String,
    cards: bool,
    sorted: bool,
    /// By what, and turned round?
    order: (usize, bool),
    next: Option<String>,
    source: Option<Source>,
    shelf: usize,
    tabs: Vec<gtk::Widget>,
}

pub struct Library {
    language: Cell<usize>,
    page: Cell<Option<&'static str>>,
    search_button: gtk::Button,
    commands: RefCell<Vec<gtk::Button>>,
    message: gtk::Label,
    source_of: RefCell<Option<Source>>,
    /// The service that list came from.
    shown_for: Cell<usize>,
    /// The mixed playlists in the side bar: songs can be dropped on them.
    pub(super) mixes: RefCell<Vec<(gtk::Button, String)>>,
    /// The words typed in the search box, as commands to check the results with.
    asked: RefCell<Option<searchcmd::Search>>,
    /// The cards that are on the page, and their pictures.
    cards: RefCell<Vec<(String, glib::WeakRef<gtk::Image>)>>,
    card_covers: RefCell<Vec<Card>>,
    pending_card_covers: Cell<usize>,
    tabs: gtk::Box,
    pages: gtk::Stack,
    grid: gtk::FlowBox,
    shelves: RefCell<ytm::Shelves>,
    pub(super) nd_shelves: RefCell<Vec<NdShelf>>,
    nd_shelf_idx: Cell<usize>,
    /// The download button, only there for services that give their files.
    save: RefCell<Option<gtk::Button>>,
    nd_account: RefCell<Option<String>>,
    pub(super) playlist_heading: RefCell<Option<gtk::Label>>,
    pub(super) sp_login: SpotifyLogin,
    lib_widgets: RefCell<Vec<gtk::Widget>>,
    pub(super) sp_chips: gtk::Grid,
    pub(super) sp_filter: RefCell<Option<&'static str>>,
    pub(super) sp_account: RefCell<Option<String>>,
    pub(super) yt_playlists: RefCell<Vec<Track>>,
    /// The service that shows only the playlists the user made. (Spotify has `sp_filter`)
    pub(super) by_you: Cell<Option<usize>>,
    pub(super) sc_signing_in: RefCell<Option<sc_login::Waiting>>,
    pub(super) yt_signing_in: RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>,
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub(super) ym_signing_in: RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>,
    pub(super) sp_playlists: RefCell<Vec<Track>>,
    /// The account's id, and the playlists it may change.
    pub(super) sp_user: RefCell<Option<String>>,
    pub(super) sp_own: RefCell<HashSet<String>>,
    /// The playlists the user made, without the ones others let them change.
    pub(super) sp_mine: RefCell<HashSet<String>>,
    /// Collaboration settings only for playlists owned by this account.
    pub(super) sp_collaboration: RefCell<HashMap<String, bool>>,
    pub(super) sp_collaboration_pending: RefCell<HashSet<String>>,
    pub(super) sp_collaboration_version: Cell<u64>,
    pub(super) sp_albums: RefCell<Option<Vec<Track>>>,
    pub(super) sp_artists: RefCell<Option<Vec<Track>>>,
    pub(super) sp_shows: RefCell<Option<Vec<Track>>>,
    cards_mode: Cell<bool>,
    pub(super) sort_desc: Cell<bool>,
    /// The songs of a sorted list in the list's own order.
    own_order: RefCell<Option<Vec<String>>>,
    pub table: Table,
    pub status: gtk::Label,
    pub(super) heading: gtk::Label,
    pub(super) count: gtk::Label,
    pub(super) query: gtk::Entry,
    source: gtk::Button,
    /// Beside the service's name: Discord on or off, and a new playlist.
    pub(super) discord: std::cell::OnceCell<gtk::Button>,
    pub(super) plus: std::cell::OnceCell<gtk::Button>,
    left: gtk::Button,
    right: gtk::Button,
    pub(super) side: gtk::Box,
    pub(super) playlist_box: gtk::Box,
    pub(super) playlist_version: Cell<u64>,
    pub all: RefCell<Vec<Track>>,
    pub rows: RefCell<Vec<Track>>,
    /// The playlists of the service, and the albums and artists with a star there.
    pub(super) lists: RefCell<(usize, Vec<Value>)>,
    pub(super) stars: RefCell<Option<(usize, HashSet<String>)>>,
    /// The user's own playlists in the side bar: songs can be dropped on them.
    pub(super) own_lists: RefCell<Vec<(gtk::Button, String, String)>>,
    mix_widgets: RefCell<Vec<gtk::Widget>>,
    /// The search box finds songs in the open list.
    within: Cell<bool>,
    /// The user sorted the list: this isn't the playlist's own order.
    pub(super) sorted: Cell<bool>,
    pub(super) local_turn: Cell<usize>,
    pub(super) local_takes: RefCell<Vec<local::PendingTake>>,
    serial: Cell<usize>,
    pending_cover: Cell<usize>,
    requested: RefCell<HashSet<usize>>,
    generation: Cell<u64>,
    pub(super) sortby: Cell<usize>,
    pub(super) filter: RefCell<String>,
    pub(super) next: RefCell<Option<String>>,
    history: RefCell<Vec<View>>,
    /// Pages left with "back", for "forward".
    ahead: RefCell<Vec<View>>,
}
/// Where downloads go unless another folder is picked: "Soranix Downloads" in the music folder.
pub(super) fn download_dir() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Music)
        .unwrap_or_else(root)
        .join("Soranix Downloads")
}
fn label() -> gtk::Label {
    let l = gtk::Label::new(None);
    l.set_xalign(0.);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_max_width_chars(1);
    l
}

const FOOTER_BUTTONS: [(&str, i32, i32); 3] =
    [("Play", 54, 6), ("Enqueue", 83, 7), ("More", 60, 5)];

fn footer_caption(language: usize, name: &str) -> String {
    popup::tr(language, if name == "Play" && language == 3 { "PLAY" } else { name })
}

fn footer_width(c: &cairo::Context, caption: &str, original: i32, language: usize) -> i32 {
    if language == 0 {
        return original;
    }
    let caption = caption.to_uppercase();
    let width = if caption.chars().all(|ch| font::glyph(ch).is_some()) {
        skin::glyph_width(&caption) * 2
    } else {
        skin::Words::new(c, &caption, 11., false).width.ceil() as i32
    };
    // Leave room for the lamp, the right border and the pressed offset.
    original.max(width + 24)
}

#[test]
fn library_footer_text_fits_at_full_size_in_every_language() {
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).unwrap();
    let c = cairo::Context::new(&surface).unwrap();
    for language in 0..5 {
        let mut x = 212;
        for (name, original, gap) in FOOTER_BUTTONS {
            let caption = footer_caption(language, name);
            let w = footer_width(&c, &caption, original, language);
            if language == 0 {
                assert_eq!((caption.as_str(), w), (name, original));
            }
            let caption = caption.to_uppercase();
            let pixels = caption.chars().all(|ch| font::glyph(ch).is_some());
            let text_width = if pixels {
                (skin::glyph_width(&caption) * 2) as f64
            } else {
                skin::Words::new(&c, &caption, 11., false).width
            };
            let left = if w < 60 { 14 } else { 18 };
            assert!((w - left - 5) as f64 >= text_width, "{caption} at {w}px");
            x += w + gap;
        }
        assert!(x + 21 < 720, "no room for status in language {language}");
    }
    assert_eq!(footer_caption(3, "Play").to_uppercase(), "ИГРАТЬ");
    assert_eq!(footer_caption(3, "More").to_uppercase(), "ЕЩЁ");
}
#[test]
#[ignore = "GTK needs a display"]
fn the_footer_keeps_its_words_and_its_place_in_a_window_of_any_size() {
    gtk::init().unwrap();
    let (list, fixed) = (Library::new(), gtk::Fixed::new());
    for _ in FOOTER_BUTTONS {
        let b = gtk::Button::new();
        fixed.put(&b, 212, 641);
        list.commands.borrow_mut().push(b);
    }
    // As the window's resize leaves them: English places, 200 dots lower and 100 wider.
    fixed.put(&list.status, 212 + 215, 641);
    list.status.set_size_request(720 - 212 - 236 + 100, 23);
    let widths = || list.commands.borrow().iter().map(|b| b.width_request()).collect::<Vec<_>>();
    let spot = |w: &gtk::Widget| (fixed.child_property::<i32>(w, "x"), fixed.child_property::<i32>(w, "y"));
    list.place_footer();
    assert_eq!(widths(), [54, 83, 60]);
    assert_eq!(spot(list.status.upcast_ref()), (212 + 215, 641));
    for language in [3, 2, 3, 0] {
        list.language.set(language);
        list.place_footer();
        assert!(list.commands.borrow().iter().all(|b| spot(b.upcast_ref()).1 == 641));
        let at = spot(list.status.upcast_ref()).0;
        assert_eq!(at + list.status.width_request(), 799, "language {language}");
        assert_eq!(widths() == [54, 83, 60], language == 0);
    }
}
impl Library {
    pub fn new() -> Self {
        let sp_chips = gtk::Grid::new();
        sp_chips.set_column_homogeneous(true);
        sp_chips.set_row_homogeneous(true);
        sp_chips.set_column_spacing(3);
        sp_chips.set_row_spacing(3);
        sp_chips.set_widget_name("sp-chips");
        sp_chips.set_no_show_all(true);
        Self {
            source_of: Default::default(),
            shown_for: Default::default(),
            mixes: Default::default(),
            asked: Default::default(),
            cards: Default::default(),
            card_covers: Default::default(),
            pending_card_covers: Cell::new(0),
            tabs: gtk::Box::new(gtk::Orientation::Horizontal, 3),
            pages: gtk::Stack::new(),
            grid: gtk::FlowBox::new(),
            shelves: Default::default(),
            nd_shelves: Default::default(),
            nd_shelf_idx: Cell::new(0),
            save: Default::default(),
            nd_account: Default::default(),
            playlist_heading: Default::default(),
            sp_login: SpotifyLogin::new(),
            lib_widgets: Default::default(),
            sp_chips,
            sp_filter: Default::default(),
            sp_account: Default::default(),
            yt_playlists: Default::default(),
            by_you: Default::default(),
            sc_signing_in: Default::default(),
            yt_signing_in: Default::default(),
            ym_signing_in: Default::default(),
            sp_playlists: Default::default(),
            sp_user: Default::default(),
            sp_own: Default::default(),
            sp_mine: Default::default(),
            sp_collaboration: Default::default(),
            sp_collaboration_pending: Default::default(),
            sp_collaboration_version: Cell::new(0),
            sp_albums: Default::default(),
            sp_artists: Default::default(),
            sp_shows: Default::default(),
            cards_mode: Cell::new(false),
            sort_desc: Cell::new(false),
            own_order: Default::default(),
            table: Table::new(true),
            playlist_box: gtk::Box::new(gtk::Orientation::Vertical, 0),
            playlist_version: Cell::new(0),
            pending_cover: Cell::new(0),
            requested: RefCell::new(HashSet::new()),
            generation: Cell::new(0),
            status: label(),
            heading: label(),
            language: Cell::new(0),
            page: Cell::new(None),
            search_button: gtk::Button::new(),
            commands: Default::default(),
            message: gtk::Label::new(None),
            count: label(),
            query: gtk::Entry::new(),
            source: gtk::Button::new(),
            discord: Default::default(),
            plus: Default::default(),
            left: gtk::Button::new(),
            right: gtk::Button::new(),
            side: gtk::Box::new(gtk::Orientation::Vertical, 0),
            all: Default::default(),
            rows: Default::default(),
            lists: Default::default(),
            stars: Default::default(),
            own_lists: Default::default(),
            mix_widgets: Default::default(),
            within: Default::default(),
            sorted: Default::default(),
            local_turn: Default::default(),
            local_takes: Default::default(),
            serial: Cell::new(0),
            sortby: Cell::new(0),
            filter: RefCell::new(String::new()),
            next: Default::default(),
            history: Default::default(),
            ahead: Default::default(),
        }
    }
    pub(super) fn is_current(&self, id: usize) -> bool {
        self.serial.get() == id
    }
    pub(super) fn request_id(&self) -> usize {
        let id = self.serial.get() + 1;
        self.serial.set(id);
        id
    }
    /// The next page came: the same list, longer.
    pub(super) fn show_longer(&self, mut rows: Vec<Track>, heading: &str) {
        let sorted = self.sorted.get();
        let page = self.page.get();
        let own = self.own_order.take().map(|order| {
            own_order_again(&mut rows, order);
            rows.iter().map(key_of).collect()
        });
        if sorted {
            sort_songs(&mut rows, self.sortby.get(), self.sort_desc.get());
        }
        self.show(rows, heading);
        self.own_order.replace(own);
        if let Some(page) = page {
            self.label_page(page);
        }
        self.sorted.set(sorted);
        self.show_order()
    }
    /// The buttons under the list, each as wide as its word, and the status in the room that is
    /// left. Goes by where the status stands now, so it is right in a window of any size.
    pub(super) fn place_footer(&self) {
        let Some(fixed) = self.status.parent().and_downcast::<gtk::Fixed>() else { return };
        let place = |w: &gtk::Widget| (fixed.child_property::<i32>(w, "x"), fixed.child_property::<i32>(w, "y"));
        let (status_x, y) = place(self.status.upcast_ref());
        let right = status_x + self.status.width_request();
        let commands = self.commands.borrow();
        let Some(first) = commands.first() else { return };
        let mut x = place(first.upcast_ref()).0;
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1);
        let c = surface.and_then(|s| cairo::Context::new(&s)).ok();
        let language = self.language.get();
        for (button, (name, original, gap)) in commands.iter().zip(FOOTER_BUTTONS) {
            let caption = footer_caption(language, name);
            let width = c.as_ref().map_or(original, |c| footer_width(c, &caption, original, language));
            button.set_label(&caption);
            button.set_size_request(width, 23);
            fixed.move_(button, x, y);
            x += width + gap;
        }
        // (in English this is where it always stood)
        self.status.set_size_request((right - x).max(1), 23);
        fixed.move_(&self.status, x, y);
    }
    pub(super) fn title(&self) -> glib::GString {
        self.page.get().map_or_else(|| self.heading.text(), Into::into)
    }
    pub(super) fn label_page(&self, name: &'static str) {
        self.page.set(Some(name));
        self.heading.set_text(&popup::tr(self.language.get(), name));
    }
    pub(super) fn show_page(&self, rows: Vec<Track>, name: &'static str) {
        self.show(rows, name);
        self.label_page(name);
    }
    fn show_bookmarks(&self, rows: Vec<Track>, name: &'static str) {
        self.request_id();
        self.show_page(rows, name);
    }
    fn yandex_discover_message(&self) {
        self.message.set_text(&popup::tr(self.language.get(), YANDEX_DISCOVER_SIGN_IN));
        self.pages.set_visible_child_name("message");
        self.count.set_text("");
        self.status.set_text("");
    }
    /// Changes whenever a list is opened or gets longer.
    pub(super) fn look(&self) -> usize {
        self.serial.get()
    }
    pub(super) fn rows_version(&self) -> u64 {
        self.generation.get()
    }
    pub(super) fn show(&self, rows: Vec<Track>, heading: &str) {
        self.within.set(false);
        self.sorted.set(false);
        self.own_order.take();
        self.cards_mode.set(false);
        self.card_covers.borrow_mut().clear();
        self.tabs.hide();
        self.pages.set_visible_child_name("rows");
        self.next.take();
        self.source_of.take();
        self.requested.borrow_mut().clear();
        self.generation.set(self.generation.get() + 1);
        self.page.set(None);
        self.heading.set_text(heading);
        self.count.set_text(&format!(
            "{} {}",
            rows.len(),
            if rows.len() == 1 { "item" } else { "items" }
        ));
        self.table.fill(&rows);
        self.show_order();
        self.rows.replace(rows);
        if self.rows.borrow().is_empty() {
            self.status.set_text("No results")
        } else {
            self.status.set_text("")
        }
    }
    /// Remember which Spotify or YouTube Music list is shown and where it goes on.
    pub(super) fn came_from(&self, item: &Track, next: Option<String>) {
        self.next.replace(next);
        self.source_of.replace(Some(Source {
            op: "list",
            args: vec![json!(item.service), json!(item.kind), json!(item.id)],
            name: item.title.clone(),
            cover: Some(item.cover.clone()),
            album: None,
        }));
    }
    /// A page of My music is shown.
    pub(super) fn is_local(&self, kind: &str, id: &str) {
        self.source_of.replace(Some(Source {
            op: "local",
            args: vec![json!(kind), json!(id)],
            name: self.title().into(),
            cover: None,
            album: None,
        }));
        self.show_order()
    }
    /// The arrow beside the name of the column this list is sorted by.
    pub(super) fn show_order(&self) {
        // The songs on this computer come sorted, but an album keeps its own order, and 4 is the
        // file name there: no column has it.
        let local = || {
            self.sortby.get() != 4
                && self.source_of.borrow().as_ref().is_some_and(|s| {
                    s.op == "local" && s.args.first().and_then(Value::as_str) != Some("album")
                })
        };
        let by = (self.sorted.get() || local()).then(|| (self.sortby.get(), self.sort_desc.get()));
        self.table.show_order(by)
    }
    pub(super) fn local_page(&self) -> Option<(String, String)> {
        let s = self.source_of.borrow();
        let s = s.as_ref().filter(|s| s.op == "local")?;
        Some((s.args[0].as_str()?.into(), s.args[1].as_str()?.into()))
    }
    /// The open playlist got another name.
    pub(super) fn renamed(&self, id: &str, new: &str) {
        let mut s = self.source_of.borrow_mut();
        let open = s.as_mut().filter(|s| s.op == "playlist");
        if let Some(s) = open.filter(|s| s.args.first().and_then(Value::as_str) == Some(id)) {
            s.name = new.into();
            self.page.set(None);
            self.heading.set_text(new)
        }
    }
    /// The same songs in another order: the page stays what it is.
    pub(super) fn rearranged(&self, rows: Vec<Track>) {
        self.requested.borrow_mut().clear();
        self.generation.set(self.generation.get() + 1);
        self.table.fill(&rows);
        self.rows.replace(rows);
    }
    /// Some songs were dragged: `order` says which row each one was.
    pub(super) fn moved(&self, order: &[usize], rows: Vec<Track>) {
        self.requested.borrow_mut().clear();
        self.generation.set(self.generation.get() + 1);
        self.table.reorder(order);
        self.rows.replace(rows);
    }
    /// These songs have a star now, or none.
    pub(super) fn starred(&self, ids: &[String], on: bool) {
        for t in self.rows.borrow_mut().iter_mut() {
            if t.kind == "track" && ids.contains(&t.id) {
                t.starred = Some(on)
            }
        }
    }
    /// The mixed playlist with this name is shown.
    pub(super) fn is_mix(&self, name: &str) {
        self.source_of.replace(Some(Source {
            op: mixes::MIX,
            args: vec![],
            name: name.into(),
            cover: None,
            album: None,
        }));
    }
    pub(super) fn open_mix(&self) -> Option<String> {
        let s = self.source_of.borrow();
        Some(s.as_ref().filter(|s| s.op == mixes::MIX)?.name.clone())
    }
    /// The Spotify or YouTube Music list that is shown.
    pub(super) fn opened(&self) -> Option<Track> {
        let s = self.source_of.borrow();
        let s = s.as_ref().filter(|s| s.op == "list")?;
        Some(Track {
            service: s.args[0].as_u64()? as usize,
            kind: s.args[1].as_str()?.into(),
            id: s.args[2].as_str()?.into(),
            title: s.name.clone(),
            cover: s.cover.clone().unwrap_or_default(),
            ..Track::empty()
        })
    }
    pub(super) fn shows_all_songs(&self) -> bool {
        self.source_of.borrow().as_ref().is_some_and(|s| s.op == "allSongs")
    }
    pub(super) fn is_wave(&self) -> bool {
        self.source_of.borrow().as_ref().is_some_and(|s| s.op == "wave")
    }
    /// The playlist, album or liked list that is shown.
    pub(super) fn shown_list(&self) -> Option<Track> {
        if let Some(t) = self.opened() {
            return Some(t);
        }
        let s = self.source_of.borrow();
        let s = s.as_ref()?;
        let text = |i: usize| s.args.get(i).and_then(Value::as_str).unwrap_or("");
        let (service, kind, id) = match (s.op, text(0)) {
            ("local", "all") => (0, "liked", "liked"),
            ("local", "album") => (0, "album", text(1)),
            ("local", _) => return None,
            (op @ ("playlist" | "album"), id) => (self.shown_for.get(), op, id),
            ("liked", _) => (self.shown_for.get(), "liked", "liked"),
            _ => return None,
        };
        Some(Track {
            service,
            kind: kind.into(),
            id: id.into(),
            title: s.name.clone(),
            cover: s.cover.clone().unwrap_or_default(),
            ..Track::empty()
        })
    }
    pub(super) fn replace_link_metadata(&self, t: &Track) {
        if !matches!(self.title().as_str(), "Track link" | "Track links") {
            return;
        }
        let mut rows = self.rows.borrow_mut();
        if let Some(i) = rows.iter().position(|row| row.key() == t.key()) {
            rows[i] = t.clone();
            self.table.set_row(i, t);
        }
    }
    pub(super) fn refresh_covers(&self) {
        self.requested.borrow_mut().clear();
        self.generation.set(self.generation.get() + 1);
        self.table.fill(&self.rows.borrow());
    }
    pub(super) fn clear_cache(&self) {
        self.request_id();
        self.history.borrow_mut().clear();
        self.shelves.borrow_mut().clear();
        self.show_page(vec![], "Library");
    }
    pub(super) fn selected(&self) -> Vec<Track> {
        let rows = self.rows.borrow();
        self.table
            .selected()
            .into_iter()
            .filter_map(|i| rows.get(i).cloned())
            .collect()
    }
    /// What is picked, or the whole list when nothing is.
    pub(super) fn picked_or_all(&self) -> Vec<Track> {
        let picked = self.selected();
        if picked.is_empty() {
            return self.rows.borrow().clone();
        }
        picked
    }
}
fn key_of(t: &Track) -> String {
    format!("{} {} {} {:?}", t.service, t.id, t.uri, t.spot)
}
/// What a click on a column does to a list that is sorted like `now`: by it, then the other way
/// round, then the list's own order again (None), when that is known.
fn clicked(now: Option<(usize, bool)>, col: usize, own: bool) -> Option<(usize, bool)> {
    match now {
        Some((by, false)) if by == col => Some((col, true)),
        Some((by, true)) if by == col && own => None,
        _ => Some((col, false)),
    }
}
/// Puts songs back in the order of `own`. Those that are new stay behind the others.
fn own_order_again(rows: &mut [Track], own: Vec<String>) {
    let mut places: std::collections::HashMap<String, std::collections::VecDeque<usize>> = Default::default();
    for (i, key) in own.into_iter().enumerate() {
        places.entry(key).or_default().push_back(i)
    }
    // (a song that is there twice takes its places one after the other)
    rows.sort_by_cached_key(|t| places.get_mut(&key_of(t)).and_then(|p| p.pop_front()).unwrap_or(usize::MAX))
}
#[test]
fn the_third_click_gives_the_lists_own_order() {
    assert_eq!(clicked(None, 0, false), Some((0, false)));
    assert_eq!(clicked(Some((0, false)), 0, true), Some((0, true)));
    assert_eq!(clicked(Some((0, true)), 0, true), None);
    assert_eq!(clicked(Some((0, true)), 0, false), Some((0, false)), "an order nobody knows");
    assert_eq!(clicked(Some((0, true)), 2, true), Some((2, false)));
    let song = |id: &str| Track { service: SP, id: id.into(), title: id.into(), ..Track::empty() };
    let mut rows = ["c", "a", "b", "a"].map(song).to_vec();
    let own = rows.iter().map(key_of).collect();
    sort_songs(&mut rows, 0, true);
    rows.retain(|t| t.id != "b");
    rows.insert(0, song("new"));
    own_order_again(&mut rows, own);
    let ids: Vec<_> = rows.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["c", "a", "a", "new"]);
}
#[test]
fn year_sort_keeps_unknown_albums_last_in_both_directions() {
    let album = |subtitle: &str| Track { kind: "album".into(), artist: subtitle.into(), ..Track::empty() };
    let mut rows = ["Artist • 2012", "No year", "Artist • 1994", "Another artist • 1994"].map(album);
    sort_songs(&mut rows, 4, false);
    assert_eq!(rows.each_ref().map(|t| t.artist.as_str()), [
        "Artist • 1994", "Another artist • 1994", "Artist • 2012", "No year",
    ]);
    sort_songs(&mut rows, 4, true);
    assert_eq!(rows.each_ref().map(|t| t.artist.as_str()), [
        "Artist • 2012", "Artist • 1994", "Another artist • 1994", "No year",
    ]);
}
/// Fits tab widths into the available row width without dividing by zero or producing negatives.
fn tab_widths(widths: &[i32], room: i32) -> Vec<i32> {
    let room = room.max(1);
    let all: i64 = widths.iter().map(|&w| i64::from(w.max(1))).sum();
    widths
        .iter()
        .map(|&wide| {
            let wide = wide.max(1);
            if all > i64::from(room) {
                ((i64::from(wide) * i64::from(room)) / all).max(1) as i32
            } else {
                wide
            }
        })
        .collect()
}

#[test]
fn tab_widths_stay_positive_without_panicking_when_narrow_or_empty() {
    assert_eq!(tab_widths(&[], -10), Vec::<i32>::new());
    assert_eq!(tab_widths(&[80, 100], 300), vec![80, 100]);
    assert_eq!(tab_widths(&[100, 100, 100], 150), vec![50, 50, 50]);
    assert_eq!(tab_widths(&[100, 100], -20), vec![1, 1]);
    assert_eq!(tab_widths(&[0, 0], -5), vec![1, 1]);
}

#[test]
fn date_added_sorts_real_instants_and_keeps_undated_songs_last() {
    let song = |id: &str, date: Value| Track {
        id: id.into(),
        added: catalog::added_at(&date),
        ..Track::empty()
    };
    let mut rows = [
        song("unknown", json!({"added_at": "invalid"})),
        song("new", json!({"addedAt": {"isoString": "2026-01-01T07:30:00Z"}})),
        song("old", json!({"added_at": "2026-01-01T08:00:00+02:00"})),
        song("also unknown", json!({})),
    ];
    sort_songs(&mut rows, 5, false);
    assert_eq!(rows.each_ref().map(|t| t.id.as_str()), ["old", "new", "unknown", "also unknown"]);
    sort_songs(&mut rows, 5, true);
    assert_eq!(rows.each_ref().map(|t| t.id.as_str()), ["new", "old", "unknown", "also unknown"]);
}
#[test]
#[ignore = "GTK needs a display"]
fn library_translates_pages_and_keeps_added_date_order_as_rows_arrive() {
    gtk::init().unwrap();
    let list = Library::new();
    list.pages.add_named(&list.table.scroll, "rows");
    list.language.set(3);
    let pending_search = list.request_id();
    list.show_bookmarks(vec![], "Favorites");
    assert!(!list.is_current(pending_search));
    assert_ne!(list.heading.text(), "Favorites");
    assert_eq!(list.title(), "Favorites");
    list.show(vec![], "Favorites");
    assert_eq!(list.heading.text(), "Favorites");

    let row = |id: &str, added| Track { id: id.into(), added, ..Track::empty() };
    let mut rows = vec![row("first", Some(1)), row("unknown", None)];
    list.show(rows.clone(), "A playlist");
    assert!(list.table.tree.column(6).unwrap().is_visible());
    list.own_order.replace(Some(rows.iter().map(key_of).collect()));
    list.sorted.set(true);
    list.sortby.set(5);
    list.sort_desc.set(true);
    rows.push(row("most recent", Some(2)));
    list.show_longer(rows, "A playlist");
    let arrows = || {
        let arrow = |c: gtk::TreeViewColumn| {
            let arrow = c.widget()?.downcast::<gtk::Box>().ok()?.children().pop()?;
            Some(arrow.is_visible().then(|| arrow.widget_name().to_string()))
        };
        list.table.tree.columns().into_iter().filter_map(arrow).collect::<Vec<_>>()
    };
    let down = Some("down".to_string());
    assert_eq!(arrows(), [None, None, None, None, None, down], "sorted by the date, newest first");
    let ids = |rows: &[Track]| rows.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
    let mut rows = list.rows.take();
    assert_eq!(ids(&rows), ["most recent", "first", "unknown"]);
    own_order_again(&mut rows, list.own_order.take().unwrap());
    assert_eq!(ids(&rows), ["first", "unknown", "most recent"]);
}
/// By title, artist, album, time, release year or the date added. Equal rows keep their order.
pub(super) fn sort_songs(rows: &mut [Track], by: usize, desc: bool) {
    sort_song_items(rows, by, desc, |t| t)
}
fn sort_song_items<T>(rows: &mut [T], by: usize, desc: bool, song: impl Fn(&T) -> &Track) {
    use std::cmp::Reverse;
    let text = |t: &Track| match by {
        0 => t.title.to_lowercase(),
        1 => t.artist.to_lowercase(),
        _ => t.album.to_lowercase(),
    };
    match (by, desc) {
        (0..=2, false) => rows.sort_by_cached_key(|t| text(song(t))),
        (0..=2, true) => rows.sort_by_cached_key(|t| Reverse(text(song(t)))),
        (4, _) => rows.sort_by_cached_key(|t| {
            let year = searchcmd::album_year(song(t));
            (year.is_none(), year.map_or(0, |y| if desc { u32::MAX - y } else { y }))
        }),
        (5, false) => rows.sort_by_key(|t| (song(t).added.is_none(), song(t).added)),
        (5, true) => rows.sort_by_key(|t| (song(t).added.is_none(), Reverse(song(t).added))),
        (_, false) => rows.sort_by_key(|t| song(t).dur),
        (_, true) => rows.sort_by_key(|t| Reverse(song(t).dur)),
    }
}
fn song_order(rows: &[Track], by: usize, desc: bool) -> (Vec<usize>, Vec<Track>) {
    let mut songs: Vec<_> = rows.iter().enumerate().collect();
    sort_song_items(&mut songs, by, desc, |(_, t)| t);
    songs.into_iter().map(|(i, t)| (i, t.clone())).unzip()
}

fn list_hits(rows: &[Track], words: &[&str]) -> Vec<usize> {
    use std::borrow::Cow;
    use unicode_normalization::UnicodeNormalization;

    let words: Vec<_> = words.iter().map(|&word| {
        if word.is_ascii() {
            Cow::Borrowed(word)
        } else {
            Cow::Owned(word.nfc().collect::<String>())
        }
    }).collect();
    let mut text = String::new();
    rows.iter().enumerate().filter_map(|(i, t)| {
        text.clear();
        text.push_str(&t.title);
        text.push(' ');
        text.push_str(&t.artist);
        text.push(' ');
        text.push_str(&t.album);
        let lower;
        let text = if text.is_ascii() {
            text.make_ascii_lowercase();
            text.as_str()
        } else {
            lower = text.to_lowercase().nfc().collect::<String>();
            &lower
        };
        words.iter().all(|w| text.contains(w.as_ref())).then_some(i)
    }).collect()
}

enum ListFind {
    AtOrAfter,
    Next,
    Previous,
}

const LIST_FIND_HINT: &str = "Enter for next, Shift+Enter for previous, Esc to clear";

/// Match indices are in the order of the displayed rows.
fn list_match_index(hits: &[usize], selected: Option<usize>, direction: ListFind) -> Option<usize> {
    let last = hits.len().checked_sub(1)?;
    let index = match (selected, direction) {
        (None, ListFind::Previous) => last,
        (None, _) => 0,
        (Some(row), ListFind::Previous) => hits.partition_point(|i| *i < row).checked_sub(1).unwrap_or(last),
        (Some(row), ListFind::Next) => hits.iter().position(|i| *i > row).unwrap_or(0),
        (Some(row), ListFind::AtOrAfter) => hits.iter().position(|i| *i >= row).unwrap_or(0),
    };
    Some(index)
}

#[test]
fn list_search_matches_all_words_and_keeps_unicode_lowercase() {
    let rows = [
        Track { title: "Night Song".into(), artist: "Heavy Band".into(), ..Track::empty() },
        Track { title: "ΟΣ".into(), artist: "Björk".into(), album: "Café".into(), ..Track::empty() },
        Track { title: "Night Song".into(), artist: "Other Band".into(), ..Track::empty() },
    ];
    assert_eq!(list_hits(&rows, &["night", "heavy"]), [0]);
    assert_eq!(list_hits(&rows, &["ος", "björk", "café"]), [1]);
    assert_eq!(list_hits(&rows, &["song heavy"]), [0]);
    assert!(list_hits(&rows, &["οσ"]).is_empty());
}

#[test]
fn list_search_matches_both_unicode_forms_of_the_same_accent() {
    let rows = [
        Track { title: "Cafe\u{301}".into(), artist: "Björk".into(), ..Track::empty() },
        Track { title: "Cafe".into(), artist: "Bjork".into(), ..Track::empty() },
    ];
    assert_eq!(list_hits(&rows, &["café", "bjo\u{308}rk"]), [0]);
    assert_eq!(list_hits(&rows, &["cafe\u{301}", "björk"]), [0]);
}

#[test]
fn list_search_moves_in_both_directions_and_wraps() {
    use ListFind::*;
    let hits = [2, 5, 9];
    assert_eq!(list_match_index(&hits, None, Next), Some(0));
    assert_eq!(list_match_index(&hits, None, Previous), Some(2));
    assert_eq!(list_match_index(&hits, Some(5), AtOrAfter), Some(1));
    assert_eq!(list_match_index(&hits, Some(5), Next), Some(2));
    assert_eq!(list_match_index(&hits, Some(5), Previous), Some(0));
    assert_eq!(list_match_index(&hits, Some(7), Previous), Some(1));
    assert_eq!(list_match_index(&hits, Some(9), Next), Some(0));
    assert_eq!(list_match_index(&hits, Some(2), Previous), Some(2));
    assert_eq!(list_match_index(&hits, Some(10), AtOrAfter), Some(0));
    assert_eq!(list_match_index(&[5], Some(5), Previous), Some(0));
    assert_eq!(list_match_index(&[], Some(5), Previous), None);
}

#[test]
fn sorted_library_rows_keep_their_original_indices() {
    let rows = ["Late", "Tied", "tied"].map(|title| Track {
        title: title.into(),
        added: (title == "Late").then_some(1),
        ..Track::empty()
    });
    let (order, sorted) = song_order(&rows, 0, true);
    assert_eq!(order, [1, 2, 0]);
    assert_eq!(sorted.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Tied", "tied", "Late"]);
    assert_eq!(song_order(&rows, 5, true).0, [0, 1, 2]);
}

#[test]
#[ignore = "manual timing on an unmapped GTK table"]
fn measure_library_5000() {
    use std::time::Instant;
    let start = Instant::now();
    gtk::init().unwrap();
    let table = Table::new(true);
    eprintln!("GTK init and Library table: {:.2?}", start.elapsed());
    let rows: Vec<_> = (0..5000).map(|i| Track {
        service: YT,
        id: i.to_string(),
        title: format!("Song {:04}", i * 997 % 5000),
        artist: format!("Artist {}", i % 51),
        album: format!("Album {}{}", i % 97, if i % 8 == 0 { " Café" } else { "" }),
        cover: format!("cover:{}", i % 97),
        dur: 123_400 + i as u64 * 100,
        added: Some(1_700_000_000 + i as i64 * 600),
        ..Track::empty()
    }).collect();
    let median = |name: &str, samples: &mut [Duration]| {
        samples.sort_unstable();
        eprintln!("{name}: {:.2?} median, {:.2?} min, {:.2?} max",
            samples[samples.len() / 2], samples[0], samples[samples.len() - 1]);
    };
    let (mut open, mut find, mut sort) = (vec![], vec![], vec![]);
    let picture = skin::small_pixbuf(&vec![128; 22 * 22 * 3], 22);
    for _ in 0..21 {
        let songs = rows.clone();
        table.fill(&[]);
        let start = Instant::now();
        table.fill(&songs);
        open.push(start.elapsed());
        table.set_picture(1, &picture);
        table.select(1);

        let start = Instant::now();
        let hits = list_hits(&songs, &["song", "artist 23", "café"]);
        find.push(start.elapsed());
        assert!(!hits.is_empty());

        let start = Instant::now();
        let (order, sorted) = song_order(&songs, 0, false);
        table.reorder(&order);
        sort.push(start.elapsed());
        assert_eq!(sorted[0].title, "Song 0000");
        assert_eq!(table.selected(), [997]);
        let model = table.tree.model().unwrap();
        let at = model.iter_nth_child(None, 997).unwrap();
        assert_eq!(model.value(&at, 1).get::<String>().unwrap(), "Song 0997");
        assert_eq!(model.value(&at, 5).get::<gtk::gdk_pixbuf::Pixbuf>().unwrap(), picture);
    }
    median("5000 rows, fill", &mut open);
    median("5000 rows, find", &mut find);
    median("5000 rows, sort and update", &mut sort);
}

/// The heading above Favorites and Recent.
const ACROSS: &str = "Across your services";
const YANDEX_DISCOVER_SIGN_IN: &str =
    "Connect Yandex Music from the Account section to see Discover.";
const SP_CHIPS: [(i32, i32, &str, &str); 4] = [
    (0, 0, "Playlists", "playlists"),
    (1, 0, "Podcasts", "podcasts"),
    (0, 1, "Albums", "albums"),
    (1, 1, "Artists", "artists"),
];
/// Under those, as wide as two of them.
const SP_MINE: (i32, i32, &str, &str) = (0, 2, "Playlists by you", "mine");
impl App {
    /// Read the titles of files in the playlist that are only known by their file names.
    pub(super) fn learn_files(self: &Rc<Self>) {
        let unknown = |t: &Track| t.service == 0 && t.dur == 0 && t.artist.is_empty();
        let files: Vec<PathBuf> = {
            let p = self.p.borrow();
            let apart = p.own.iter().flat_map(|q| &q.tracks);
            let new = p.queue.tracks.iter().chain(apart).filter(|t| unknown(t));
            new.filter_map(|t| t.uri.to_file_path().ok()).collect()
        };
        if files.is_empty() {
            return;
        }
        let a = self.clone();
        self.services.task(
            async move {
                let read = move || -> std::collections::HashMap<String, Track> {
                    let known = local::read_all(&files).into_iter();
                    known.map(|t| (t.uri.to_string(), t)).collect()
                };
                tokio::task::spawn_blocking(read).await.unwrap_or_default()
            },
            move |known| {
                {
                    let q = &mut a.p.borrow_mut().queue;
                    for t in q.tracks.iter_mut().filter(|t| unknown(t)) {
                        if let Some(k) = known.get(t.uri.as_str()) {
                            *t = k.clone()
                        }
                    }
                    q.touch();
                }
                a.refresh_queue()
            },
        )
    }
    // Fetch the thumbnails of the rows in view. Never attach an old result to a new search.
    fn next_thumbnail(self: &Rc<Self>) {
        let l = &self.lib;
        if !self.cfg.borrow().covers || !l.table.tree.is_mapped() {
            return;
        }
        let Some((first, last)) = l.table.tree.visible_range() else {
            return;
        };
        let (Some(start), Some(end)) = (
            first.indices().first().copied(),
            last.indices().first().copied(),
        ) else {
            return;
        };
        let (Ok(start), Ok(end)) = (usize::try_from(start), usize::try_from(end)) else {
            return;
        };
        let generation = l.generation.get();
        let rows = l.rows.borrow();
        let mut ready = vec![];
        for i in start..=end {
            if l.pending_cover.get() >= AT_ONCE {
                break;
            }
            let Some(track) = rows.get(i).filter(|t| services::has_picture(t)) else {
                continue;
            };
            if !l.requested.borrow_mut().insert(i) {
                continue;
            }
            if let Some(rgb) = self.services.small_now(track, 22) {
                ready.push((i, rgb));
                continue;
            }
            l.pending_cover.set(l.pending_cover.get() + 1);
            let (app, service, track) = (self.clone(), self.services.clone(), track.clone());
            self.services
                .task(async move { service.small(&track, 22).await }, move |rgb| {
                    let l = &app.lib;
                    l.pending_cover.set(l.pending_cover.get() - 1);
                    if let Some(rgb) = rgb.filter(|_| generation == l.generation.get()) {
                        l.table.set_picture(i, &skin::small_pixbuf(&rgb, 22));
                    }
                    app.next_thumbnail();
                });
        }
        drop(rows);
        if !ready.is_empty() {
            // This runs while the list is being drawn: change it right after that.
            let app = self.clone();
            glib::idle_add_local_once(move || {
                if generation == app.lib.generation.get() {
                    for (i, rgb) in ready {
                        app.lib.table.set_picture(i, &skin::small_pixbuf(&rgb, 22));
                    }
                }
            });
        }
    }
    pub fn library_layout(self: &Rc<Self>, f: &gtk::Fixed) {
        let l = &self.lib;
        let weak = Rc::downgrade(self);
        l.table.tree.connect_draw(move |_, _| {
            if let Some(a) = weak.upgrade() {
                a.next_thumbnail();
            }
            glib::Propagation::Proceed
        });
        let w = self.library_width;
        let x = if w >= 880 { 255 } else { 212 };
        let side = x - 16;
        l.heading.set_widget_name("heading");
        l.status.set_widget_name("status");
        l.status.set_xalign(1.);
        l.side.set_widget_name("sidebar");
        l.source.set_widget_name("service");
        for b in [&l.left, &l.right] {
            classic_button(b);
        }
        let header = gtk::Box::new(gtk::Orientation::Vertical, 0);
        header.set_widget_name("sidebar");
        put(f, &header, 6, 31, side, 74);
        // (both in the middle of their box, which is 34 high, or 74 with the row below)
        put(f, &l.source, 10, 35, side - 48, 26);
        let a = self.clone();
        l.source.connect_clicked(move |_| a.services_menu());
        let a = self.clone();
        put(f, &button("⟳", move || a.refresh()), side - 34, 35, 36, 26);
        self.list_buttons(f, side - 34);
        put(f, &l.left, 10, 66, side - 50, 26);
        put(f, &l.right, side - 34, 66, 36, 26);
        let a = self.clone();
        l.left.connect_clicked(move |_| a.files(true));
        let a = self.clone();
        l.right.connect_clicked(move |_| a.files(false));
        // Only the music on this computer has them: signing in and the rest are in the side bar.
        for b in [&l.left, &l.right] {
            let a = Rc::downgrade(self);
            b.connect_show(move |b| {
                if a.upgrade().is_some_and(|a| a.svc() != 0) {
                    b.hide()
                }
            });
        }
        for (col, row, chip_label, chip_key) in SP_CHIPS {
            let a = self.clone();
            let b = button(chip_label, move || a.toggle_sp_chip(chip_key));
            l.sp_chips.attach(&b, col, row, 1, 1);
        }
        let (col, row, label, key) = SP_MINE;
        let a = self.clone();
        let b = button(label, move || match a.svc() {
            SP => a.toggle_sp_chip(key),
            _ => a.toggle_by_you(),
        });
        l.sp_chips.attach(&b, col, row, 2, 1);
        let sidebar_wrap = gtk::Box::new(gtk::Orientation::Vertical, 2);
        sidebar_wrap.pack_start(&l.sp_chips, false, false, 0);
        let nav = ui::scroller();
        nav.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        nav.add(&l.side);
        sidebar_wrap.pack_start(&nav, true, true, 0);
        put(f, &sidebar_wrap, 6, 110, side, 354);
        let a = self.clone();
        put(f, &button("◀", move || a.back()), x, 31, 30, 27);
        put(f, &l.query, x + 36, 31, w - x - 154, 27);
        let a = self.clone();
        l.query.connect_activate(move |_| {
            if a.lib.within.get() {
                a.find_within(ListFind::Next)
            } else {
                a.find()
            }
        });
        let weak = Rc::downgrade(self);
        l.query.connect_changed(move |_| {
            if let Some(a) = weak.upgrade().filter(|a| a.lib.within.get()) {
                a.find_within(ListFind::AtOrAfter)
            }
        });
        let weak = Rc::downgrade(self);
        l.query.connect_key_press_event(move |query, event| {
            use glib::Propagation::{Proceed, Stop};
            use gtk::gdk::{keys::constants as key, ModifierType as Mod};
            let Some(a) = weak.upgrade().filter(|a| a.lib.within.get()) else {
                return Proceed;
            };
            let modifiers = event.state() & gtk::accelerator_get_default_mod_mask();
            match event.keyval() {
                key::Return | key::KP_Enter if modifiers == Mod::SHIFT_MASK => {
                    a.find_within(ListFind::Previous);
                    Stop
                }
                key::Escape if modifiers.is_empty() && !query.text().is_empty() => {
                    query.set_text("");
                    a.status(&popup::tr(a.language(), LIST_FIND_HINT));
                    Stop
                }
                _ => Proceed,
            }
        });
        let weak = Rc::downgrade(self);
        l.query.connect_focus_out_event(move |_, _| {
            if let Some(a) = weak.upgrade() {
                a.lib.within.set(false)
            }
            glib::Propagation::Proceed
        });
        let a = self.clone();
        classic_button(&l.search_button);
        l.search_button.connect_clicked(move |_| a.find());
        put(f, &l.search_button, w - 82, 31, 73, 27);
        let a = self.clone();
        put(
            f,
            &button("?", move || a.search_help()),
            w - 114,
            31,
            28,
            27,
        );
        put(f, &l.heading, x, 64, w - x - HEADER_RIGHT - 6, 18);
        put(f, &l.count, x, 81, w - x - HEADER_RIGHT - 6, 17);
        let a = self.clone();
        let download = button("↓", move || a.download_view());
        download.set_widget_name("download");
        download.set_tooltip_text(Some("Download this list, or the songs picked in it"));
        put(f, &download, w - HEADER_RIGHT, 66, 30, 26);
        let a = Rc::downgrade(self);
        download.connect_show(move |b| {
            if a.upgrade().is_some_and(|a| !download::service_can(a.svc())) {
                b.hide()
            }
        });
        l.save.replace(Some(download));
        let now = self.now_button();
        put(f, &now, w - 108, 66, 101, 26);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 3);
        l.tabs.set_widget_name("filters");
        content.pack_start(&l.tabs, false, false, 0);
        let sc = ui::scroller();
        sc.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        l.grid.set_selection_mode(gtk::SelectionMode::None);
        l.grid.set_min_children_per_line(1);
        l.grid.set_max_children_per_line(8);
        l.grid.set_valign(gtk::Align::Start);
        l.grid.set_widget_name("covers");
        let weak = Rc::downgrade(self);
        l.grid.connect_map(move |_| {
            if let Some(app) = weak.upgrade() {
                app.load_card_covers();
            }
        });
        sc.add(&l.grid);
        for list in [&l.table.scroll, &sc] {
            let weak = Rc::downgrade(self);
            list.connect_edge_reached(move |_, edge| {
                if let Some(a) = weak.upgrade().filter(|_| edge == gtk::PositionType::Bottom) {
                    a.load_more()
                }
            });
        }
        l.pages.add_named(&l.table.scroll, "rows");
        l.pages.add_named(&sc, "covers");
        l.message.set_line_wrap(true);
        l.message.set_max_width_chars(48);
        l.message.set_justify(gtk::Justification::Center);
        l.message.set_margin_start(12);
        l.message.set_margin_end(12);
        l.pages.add_named(&l.message, "message");
        content.pack_start(&l.pages, true, true, 0);
        put(f, &content, x, 101, w - x - 6, 334);
        let (play, queue, more) = (self.clone(), self.clone(), self.clone());
        let mut dx = 0;
        for ((_, width, gap), b) in FOOTER_BUTTONS.into_iter().zip([
            button("Play", move || play.use_rows(false)),
            button("Enqueue", move || queue.use_rows(true)),
            button("More", move || more.more()),
        ]) {
            put(f, &b, x + dx, 441, width, 23);
            l.commands.borrow_mut().push(b);
            dx += width + gap;
        }
        put(f, &l.status, x + 215, 441, w - x - 236, 23);
        let a = self.clone();
        l.table
            .tree
            .connect_row_activated(move |_, _, _| a.use_rows(false));
        let a = self.clone();
        self.drag_from(&l.table, true);
        l.table.tree.connect_button_press_event(move |tree, e| {
            if e.button() == 3 {
                let (x, y) = e.position();
                if let Some((Some(path), _, _, _)) = tree.path_at_pos(x as i32, y as i32) {
                    if !tree.selection().path_is_selected(&path) {
                        tree.selection().unselect_all();
                        tree.selection().select_path(&path)
                    }
                }
                a.more();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        for (i, c) in l.table.tree.columns().iter().enumerate().skip(1) {
            let a = self.clone();
            c.set_clickable(true);
            c.connect_clicked(move |_| {
                let col = i - 1;
                let l = &a.lib;
                let now = (l.sorted.get() || a.svc() == 0).then(|| (l.sortby.get(), l.sort_desc.get()));
                let has_own_order = l.own_order.borrow().is_some();
                let Some((by, back)) = clicked(now, col, has_own_order) else {
                    return a.unsort_rows();
                };
                l.sortby.set(by);
                l.sort_desc.set(back);
                a.sort_rows()
            });
        }
        l.lib_widgets.replace(
            f.children()
                .into_iter()
                .filter(|w| w != &self.views[3])
                .collect(),
        );
        self.build_sp_login(f, w);
    }
    fn build_sp_login(self: &Rc<Self>, f: &gtk::Fixed, w: i32) {
        let sl = &self.lib.sp_login;
        let inner = gtk::Box::new(gtk::Orientation::Vertical, 10);
        inner.set_widget_name("sp-login");
        inner.set_margin_top(16);
        inner.set_margin_bottom(16);
        inner.set_margin_start(22);
        inner.set_margin_end(22);

        let title = gtk::Label::new(Some("Connect your Spotify account"));
        title.set_widget_name("sp-login-title");
        title.set_xalign(0.);
        inner.pack_start(&title, false, false, 0);

        let modes = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        modes.set_widget_name("sp-login-modes");
        modes.set_homogeneous(true);
        let a = self.clone();
        sl.tab_free
            .connect_clicked(move |_| a.set_sp_login_tab(true));
        let a = self.clone();
        sl.tab_prem
            .connect_clicked(move |_| a.set_sp_login_tab(false));
        modes.pack_start(&sl.tab_free, true, true, 0);
        modes.pack_start(&sl.tab_prem, true, true, 0);
        inner.pack_start(&modes, false, false, 2);

        let note = |markup: &str| {
            let lb = gtk::Label::new(None);
            lb.set_markup(markup);
            lb.set_widget_name("sp-login-note");
            lb.set_xalign(0.);
            lb.set_line_wrap(true);
            lb.set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
            lb.set_max_width_chars(1);
            lb
        };

        // Free pane (sp_dc web session + YouTube Music audio)
        sl.pane_free.pack_start(
            &note("Use your Spotify library, playlists, Liked Songs and search with <b>no Premium</b> and <b>no Client ID</b>. Sound plays through YouTube Music."),
            false,
            false,
            0,
        );
        sl.pane_free.pack_start(
            &note("Signs in on Spotify's own web page ( <span background=\"#000000\" foreground=\"#00e000\" font_family=\"monospace\"> open.spotify.com </span> ); Soranix never sees your password. Works for both free and Premium accounts."),
            false,
            false,
            0,
        );
        let free_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let a = self.clone();
        sl.free_btn.connect_clicked(move |_| {
            a.connect_spotify_free_window();
        });
        let a = self.clone();
        sl.free_cancel.connect_clicked(move |_| {
            a.cancel_spotify_login();
        });
        free_row.pack_start(&sl.free_btn, false, false, 0);
        free_row.pack_start(&sl.free_cancel, false, false, 0);
        sl.pane_free.pack_start(&free_row, false, false, 2);

        let a = self.clone();
        sl.dc_toggle.connect_clicked(move |_| {
            let show = !a.lib.sp_login.dc_shown.get();
            a.lib.sp_login.dc_shown.set(show);
            if show {
                a.lib.sp_login.dc_box.set_no_show_all(false);
                a.lib.sp_login.dc_box.show_all();
                a.lib.sp_login.dc_box.set_no_show_all(true);
                a.lib.sp_login.dc_entry.grab_focus();
            } else {
                a.lib.sp_login.dc_box.hide();
            }
        });
        sl.pane_free.pack_start(&sl.dc_toggle, false, false, 0);

        sl.dc_box.pack_start(
            &note("Sign in on <b>open.spotify.com</b> in your browser, then copy the <b>sp_dc</b> cookie (F12 → Application / Storage → Cookies → open.spotify.com) and paste it below:"),
            false,
            false,
            0,
        );
        let dc_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let a = self.clone();
        sl.dc_entry.connect_activate(move |e| {
            a.connect_spotify_free(e.text().to_string());
        });
        let a = self.clone();
        sl.dc_connect.connect_clicked(move |_| {
            let txt = a.lib.sp_login.dc_entry.text().to_string();
            a.connect_spotify_free(txt);
        });
        dc_row.pack_start(&sl.dc_entry, true, true, 0);
        dc_row.pack_start(&sl.dc_connect, false, false, 0);
        sl.dc_box.pack_start(&dc_row, false, false, 0);
        sl.pane_free.pack_start(&sl.dc_box, false, false, 4);
        inner.pack_start(&sl.pane_free, false, false, 2);

        // Premium pane (Spotify's own player, or librespot; optional custom Developer Client ID)
        let a = self.clone();
        #[cfg(windows)]
        {
            sl.cid_box.set_no_show_all(false);
            sl.cid_entry.set_width_chars(8);
            sl.cid_entry.set_placeholder_text(Some(&popup::tr(self.language(), "Client ID")));
            sl.prem_btn.set_label(&popup::tr(self.language(), "Save"));
            sl.prem_direct_btn.connect_clicked(move |_| a.connect_with_client_id());
            self.build_soloist_setup(&sl.pane_prem, &note, &sl.cid_box, &sl.prem_direct_btn)
        }
        #[cfg(not(windows))]
        {
            sl.pane_prem.pack_start(
                &note("Click once and sign in with your Premium account on Spotify's page. Soranix does the rest and opens your library. It never sees your password."),
                false,
                false,
                0,
            );
            sl.prem_direct_btn
                .connect_clicked(move |_| a.connect_spotify_premium_direct());
            sl.pane_prem.pack_start(&sl.prem_direct_btn, false, false, 2);
            sl.pane_prem.pack_start(&sl.cid_toggle, false, false, 0);
            sl.pane_prem.pack_start(&sl.cid_box, false, false, 2);
        }

        let a = self.clone();
        sl.cid_toggle.connect_clicked(move |_| {
            let show = !a.lib.sp_login.cid_shown.get();
            a.lib.sp_login.cid_shown.set(show);
            if show {
                a.lib.sp_login.cid_box.set_no_show_all(false);
                a.lib.sp_login.cid_box.show_all();
                a.lib.sp_login.cid_box.set_no_show_all(true);
                a.lib.sp_login.cid_entry.grab_focus();
            } else {
                a.lib.sp_login.cid_box.hide();
            }
        });

        let lang = self.language();
        let note = |text| note(&popup::tr(lang, text));
        let dash = gtk::Button::with_label(&popup::tr(lang, "Open Spotify for Developers"));
        dash.set_widget_name("sp-login-link");
        dash.set_relief(gtk::ReliefStyle::None);
        dash.set_halign(gtk::Align::Start);
        let a = self.clone();
        dash.connect_clicked(move |_| {
            if !catalog::open("https://developer.spotify.com/dashboard") {
                a.status("Could not open browser");
            }
        });
        sl.cid_box.pack_start(&dash, false, false, 0);
        sl.cid_box.pack_start(&note("Click <b>Create app</b>. Enter an app name and description, then select <b>Web API</b>."), false, false, 0);

        sl.cid_box.pack_start(
            &note("• Add this <b>Redirect URI</b> exactly:"),
            false,
            false,
            0,
        );
        let code_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let code = gtk::Label::new(Some(spotify_auth::REDIRECT));
        code.set_widget_name("sp-login-code");
        code.set_selectable(true);
        code.set_xalign(0.);
        let copy = gtk::Button::with_label(&popup::tr(lang, "Copy"));
        copy.set_widget_name("sp-copy-btn");
        copy.connect_clicked(move |b| {
            let cb = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
            cb.set_text(spotify_auth::REDIRECT);
            b.set_label(&popup::tr(lang, "Copied!"));
            let weak = b.downgrade();
            glib::timeout_add_local_once(Duration::from_millis(1400), move || {
                if let Some(btn) = weak.upgrade() {
                    btn.set_label(&popup::tr(lang, "Copy"));
                }
            });
        });
        code_row.pack_start(&code, false, false, 0);
        code_row.pack_start(&copy, false, false, 0);
        sl.cid_box.pack_start(&code_row, false, false, 0);

        sl.cid_box.pack_start(
            &note("Save the app. Under <b>User Management</b>, add the email address for your Spotify account."),
            false,
            false,
            0,
        );
        sl.cid_box.pack_start(
            &note("Paste the app’s <b>Client ID</b> here and click <b>Save</b>."),
            false,
            false,
            0,
        );
        let cid_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let saved_cid = self.cfg.borrow().spotify_client_id.clone();
        if !saved_cid.is_empty() {
            sl.cid_entry.set_text(&saved_cid);
        } else if cfg!(windows) {
            if let Some(id) = spotify_auth::BUILTIN_SPOTIFY_CLIENT_ID {
                sl.cid_entry.set_text(id);
            }
        }
        let a = self.clone();
        sl.cid_entry.connect_activate(move |e| {
            #[cfg(windows)]
            a.save_client_id(&e.text());
            #[cfg(not(windows))]
            a.connect_spotify_premium(e.text().to_string());
        });
        let a = self.clone();
        sl.prem_btn.connect_clicked(move |_| {
            let cid = a.lib.sp_login.cid_entry.text().to_string();
            #[cfg(windows)]
            a.save_client_id(&cid);
            #[cfg(not(windows))]
            a.connect_spotify_premium(cid);
        });
        cid_row.pack_start(&sl.cid_entry, true, true, 0);
        cid_row.pack_start(&sl.prem_btn, false, false, 0);
        sl.cid_box.pack_start(&cid_row, false, false, 2);

        #[cfg(not(windows))]
        sl.cid_box.pack_start(
            &note("Needs Spotify Premium. Your login happens on Spotify's own page; this app never sees your password."),
            false,
            false,
            0,
        );
        inner.pack_start(&sl.pane_prem, false, false, 2);

        inner.pack_start(&sl.err, false, false, 4);

        let a = self.clone();
        sl.scroll.add_events(gtk::gdk::EventMask::BUTTON_PRESS_MASK);
        sl.scroll.connect_button_press_event(move |_, e| {
            if e.button() == 3 {
                a.menu();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        sl.scroll.add(&inner);
        put(f, &sl.scroll, 6, 26, w - 12, 430);
        sl.pane_prem.hide();
        sl.dc_box.hide();
        #[cfg(not(windows))]
        if !sl.cid_shown.get() {
            sl.cid_box.hide();
        }
        sl.free_cancel.hide();
        sl.tab_free.style_context().add_class("sp-tab-on");
    }
    pub(super) fn reveal_sp_dc_box(&self) {
        let sl = &self.lib.sp_login;
        sl.dc_shown.set(true);
        sl.dc_box.set_no_show_all(false);
        sl.dc_box.show_all();
        sl.dc_box.set_no_show_all(true);
        sl.dc_entry.grab_focus();
    }
    pub(super) fn set_sp_login_tab(self: &Rc<Self>, free: bool) {
        let sl = &self.lib.sp_login;
        sl.free_tab.set(free);
        let ctx_f = sl.tab_free.style_context();
        let ctx_p = sl.tab_prem.style_context();
        if free {
            ctx_f.add_class("sp-tab-on");
            ctx_p.remove_class("sp-tab-on");
            sl.pane_prem.hide();
            sl.pane_free.show();
            if sl.dc_shown.get() {
                sl.dc_box.set_no_show_all(false);
                sl.dc_box.show_all();
                sl.dc_box.set_no_show_all(true);
            } else {
                sl.dc_box.hide();
            }
        } else {
            ctx_p.add_class("sp-tab-on");
            ctx_f.remove_class("sp-tab-on");
            sl.pane_free.hide();
            sl.pane_prem.show_all();
            #[cfg(windows)]
            self.soloist_page();
            #[cfg(not(windows))]
            if sl.cid_shown.get() {
                sl.cid_box.set_no_show_all(false);
                sl.cid_box.show_all();
                sl.cid_box.set_no_show_all(true);
            } else {
                sl.cid_box.hide();
            }
        }
        sl.err.set_text("");
        self.cfg.borrow_mut().spotify_free = free;
        self.name_service();
    }
    pub(super) fn set_sp_login_visible(&self, visible: bool) {
        let sl = &self.lib.sp_login;
        sl.visible.set(visible);
        let sp_svc = self.svc() == SP;
        for w in self.lib.lib_widgets.borrow().iter() {
            if visible {
                w.hide();
            } else if w == self.lib.sp_chips.upcast_ref::<gtk::Widget>() {
                if sp_svc {
                    w.set_no_show_all(false);
                    w.show_all();
                    w.set_no_show_all(true);
                } else {
                    w.hide();
                }
            } else {
                w.show();
            }
        }
        if visible {
            sl.scroll.set_no_show_all(false);
            sl.scroll.show_all();
            sl.scroll.set_no_show_all(true);
            let free = sl.free_tab.get();
            if free {
                sl.pane_prem.hide();
                sl.pane_free.show();
                if sl.dc_shown.get() {
                    sl.dc_box.set_no_show_all(false);
                    sl.dc_box.show_all();
                    sl.dc_box.set_no_show_all(true);
                } else {
                    sl.dc_box.hide();
                }
            } else {
                sl.pane_free.hide();
                sl.pane_prem.show_all();
                #[cfg(not(windows))]
                if sl.cid_shown.get() {
                    sl.cid_box.set_no_show_all(false);
                    sl.cid_box.show_all();
                    sl.cid_box.set_no_show_all(true);
                } else {
                    sl.cid_box.hide();
                }
            }
        } else {
            sl.scroll.hide();
        }
        self.name_service();
    }
    pub(super) fn show_sp_login(self: &Rc<Self>, reason: Option<&str>) {
        let (free_cfg, saved_cid) = {
            let cfg = self.cfg.borrow();
            (cfg.spotify_free, cfg.spotify_client_id.clone())
        };
        if self.lib.sp_login.cid_entry.text().is_empty() && !saved_cid.is_empty() {
            self.lib.sp_login.cid_entry.set_text(&saved_cid);
        }
        self.set_sp_login_tab(free_cfg);
        #[cfg(windows)]
        self.soloist_page();
        self.set_sp_login_visible(true);
        self.set_sp_login_error(reason.unwrap_or(""));
    }
    pub(super) fn set_sp_login_error(&self, msg: &str) {
        self.lib.sp_login.err.set_text(&popup::tr(self.language(), msg));
    }
    pub(super) fn set_sp_login_busy(self: &Rc<Self>, busy: bool) {
        let sl = &self.lib.sp_login;
        sl.free_btn.set_sensitive(!busy);
        sl.dc_connect.set_sensitive(!busy);
        sl.prem_direct_btn.set_sensitive(!busy);
        sl.prem_btn.set_sensitive(!busy);
        sl.tab_free.set_sensitive(!busy);
        sl.tab_prem.set_sensitive(!busy);
        sl.dc_connect
            .set_label(if busy { "Checking…" } else { "Connect" });
        #[cfg(not(windows))]
        sl.prem_btn
            .set_label(if busy { "Connecting…" } else { "Connect" });
        if busy {
            sl.free_cancel.set_no_show_all(false);
            sl.free_cancel.show();
            sl.free_cancel.set_no_show_all(true);
        } else {
            sl.free_cancel.hide();
        }
        #[cfg(windows)]
        {
            sl.soloist.asking.set(busy);
            sl.soloist.browser.set(false);
            self.soloist_page()
        }
    }
    /// The list's own order again.
    fn unsort_rows(self: &Rc<Self>) {
        let Some(own) = self.lib.own_order.take() else {
            return;
        };
        let rows = {
            let mut rows = self.lib.rows.borrow_mut();
            own_order_again(&mut rows, own);
            rows.clone()
        };
        self.lib.requested.borrow_mut().clear();
        self.lib.generation.set(self.lib.generation.get() + 1);
        self.lib.sorted.set(false);
        self.lib.table.fill(&rows);
        self.lib.show_order()
    }
    fn sort_rows(self: &Rc<Self>) {
        let (i, desc) = (self.lib.sortby.get(), self.lib.sort_desc.get());
        let cards = self.lib.cards_mode.get();
        let local = self.svc() == 0 && i != 4 && !cards;
        if !cards && !local {
            let (order, rows) = {
                let rows = self.lib.rows.borrow();
                if !self.lib.sorted.get() {
                    self.lib.own_order.replace(Some(rows.iter().map(key_of).collect()));
                }
                song_order(&rows, i, desc)
            };
            self.lib.sorted.set(true);
            self.lib.moved(&order, rows);
            self.lib.show_order();
            return;
        }
        let rows = {
            let mut rows = self.lib.rows.borrow_mut();
            if local {
                self.cfg.borrow_mut().local_sort = (i, desc);
                local::sort(&mut rows, i, desc)
            } else {
                sort_songs(&mut rows, i, desc)
            }
            rows.clone()
        };
        self.lib.requested.borrow_mut().clear();
        self.lib.generation.set(self.lib.generation.get() + 1);
        if cards {
            let tabs_vis = self.lib.tabs.is_visible();
            let heading = self.lib.heading.text();
            let sub = self.lib.count.text().to_string();
            self.lib.request_id();
            self.render_cards_grid(&rows);
            self.lib.heading.set_text(&heading);
            self.lib.count.set_text(&sub);
            if tabs_vis {
                self.lib.tabs.show_all();
            }
        } else {
            self.lib.sorted.set(true);
            self.lib.table.fill(&rows);
            self.lib.show_order()
        }
    }
    pub fn svc(&self) -> usize {
        self.p.borrow().service
    }
    fn clear_playlists(&self) {
        let l = &self.lib;
        l.own_lists.borrow_mut().clear();
        l.playlist_version.set(l.playlist_version.get() + 1);
        for child in l.playlist_box.children() {
            l.playlist_box.remove(&child);
        }
    }
    pub(super) fn load_playlists(self: &Rc<Self>) {
        let svc = self.svc();
        if !matches!(svc, 1 | 2 | 5 | 6 | JF | YM) {
            return;
        }
        self.render_playlists();
        let generation = self.lib.playlist_version.get();
        let services = self.services.clone();
        let a = self.clone();
        self.services.task(
            async move { services.dispatch(svc, "playlists", vec![]).await },
            move |result| {
                if generation != a.lib.playlist_version.get() || a.svc() != svc {
                    return;
                }
                match result {
                    Ok(Value::Array(rows)) => {
                        a.lib.lists.replace((svc, rows));
                        a.render_playlists();
                        a.load_stars()
                    }
                    // (without a login there is nothing to tell: the page says so already)
                    Ok(_) | Err(soranix_core::error::CoreError::Auth(_)) => {}
                    Err(e) => {
                        let what = if svc == 6 { "stations" } else { "playlists" };
                        a.status(&format!(
                            "Could not load the {what}: {}",
                            services::explain(&e)
                        ))
                    }
                }
            },
        );
    }
    /// The playlists of the service in the side bar, as they were loaded last.
    pub(super) fn render_playlists(self: &Rc<Self>) {
        let svc = self.svc();
        self.clear_playlists();
        let rows: Vec<Value> = {
            let lists = self.lib.lists.borrow();
            let mine = lists.1.iter().filter(|_| lists.0 == svc);
            let made = self.lib.by_you.get() == Some(svc);
            mine.filter(|r| !(svc == 6 && r["quickMix"] == true))
                .filter(|r| !made || r["own"].as_bool() != Some(false))
                .cloned()
                .collect()
        };
        let text = |r: &Value, k: &str| r[k].as_str().unwrap_or("").to_owned();
        let rows = if svc == 6 {
            self.sort_stations(rows, |r| (text(r, "id"), text(r, "name")))
        } else {
            self.pinned_first(svc, rows, |r| text(r, "id"))
        };
        self.name_playlists(rows.len());
        let open = self.open_playlist().map(|p| p.0);
        for row in rows {
            let (id, title) = (text(&row, "id"), text(&row, "name"));
            if id.is_empty() || title.is_empty() {
                continue;
            }
            let app = self.clone();
            let b = plain_button(&self.pin_name(svc, &id, &title), {
                let (id, title) = (id.clone(), title.clone());
                let op = if svc == 5 && text(&row, "sub").starts_with("Album") {
                    "album"
                } else {
                    "playlist"
                };
                move || app.remote(op, vec![json!(id)], &title, false)
            });
            if open.as_ref() == Some(&id) {
                self.mark_active(&b)
            }
            if svc != 6 && row["own"].as_bool() != Some(false) {
                let own = (b.clone(), id, title);
                self.lib.own_lists.borrow_mut().push(own)
            }
            let app = self.clone();
            b.connect_button_press_event(move |_, e| {
                if e.button() != 3 {
                    return glib::Propagation::Proceed;
                }
                app.playlist_menu(svc, &row);
                glib::Propagation::Stop
            });
            b.set_margin_start(15);
            if let Some(label) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
                label.set_xalign(0.);
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                label.set_max_width_chars(1);
            }
            let app = self.clone();
            b.connect_clicked(move |b| app.mark_active(b));
            self.lib.playlist_box.pack_start(&b, false, false, 0);
        }
        self.lib.playlist_box.show_all();
        self.show_by_you();
    }
    /// The words above the playlists of the side bar.
    pub(super) fn name_playlists(&self, count: usize) {
        let l = &self.lib;
        let svc = self.svc();
        if let Some(h) = l.playlist_heading.borrow().as_ref() {
            let made = l.by_you.get() == Some(svc);
            let name = if svc == 6 {
                "Stations"
            } else if made {
                "Playlists by you"
            } else {
                "Playlists"
            };
            let name = popup::tr(self.language(), name);
            h.set_text(&match count {
                0 => name,
                n => format!("{name} ({n})"),
            });
            if made && count == 0 {
                let none = gtk::Label::new(Some(&popup::tr(self.language(), "No playlists made by you yet")));
                none.set_xalign(0.);
                none.set_margin_start(15);
                none.set_line_wrap(true);
                l.playlist_box.pack_start(&none, false, false, 0);
                l.playlist_box.show_all()
            }
        }
    }
    fn toggle_by_you(self: &Rc<Self>) {
        let svc = self.svc();
        let on = self.lib.by_you.get() == Some(svc);
        self.lib.by_you.set((!on).then_some(svc));
        if svc == YT {
            self.show_yt_playlists()
        } else {
            self.render_playlists()
        }
    }
    /// SoundCloud and YouTube Music have one button above the side bar, once there are playlists.
    /// While it is on, the side bar shows nothing else, as with Spotify.
    pub(super) fn show_by_you(&self) {
        let l = &self.lib;
        let svc = self.svc();
        if svc == SP {
            return;
        }
        let any = match svc {
            5 => self.services.sc_signed_in() && l.lists.borrow().0 == 5 && !l.lists.borrow().1.is_empty(),
            YT => yt_login::name().is_some() && !l.yt_playlists.borrow().is_empty(),
            _ => false,
        };
        let on = any && l.by_you.get() == Some(svc);
        if any {
            // (or the one button would be as high as all of Spotify's)
            l.sp_chips.set_row_homogeneous(false);
            for (col, row, ..) in SP_CHIPS {
                if let Some(b) = l.sp_chips.child_at(col, row) {
                    b.hide()
                }
            }
            let (col, row, label, _) = SP_MINE;
            if let Some(b) = l.sp_chips.child_at(col, row).and_then(|w| w.downcast::<gtk::Button>().ok()) {
                b.set_label(&popup::tr(self.language(), label));
                b.set_widget_name(if on { "active" } else { "chip" });
                b.show_all()
            }
            l.sp_chips.show()
        } else {
            l.sp_chips.hide()
        }
        let heading = l.playlist_heading.borrow().clone();
        for w in l.side.children() {
            let list = w == *l.playlist_box.upcast_ref::<gtk::Widget>()
                || heading.as_ref().is_some_and(|h| w == *h.upcast_ref::<gtk::Widget>());
            w.set_visible(list || !on)
        }
    }
    fn load_nd_account(self: &Rc<Self>) {
        let svc = self.svc();
        let services = self.services.clone();
        let a = self.clone();
        self.services.task(
            async move { services.dispatch(svc, "account", vec![]).await },
            move |result| {
                if a.svc() != svc {
                    return;
                }
                let handle = result
                    .ok()
                    .and_then(|v| v["handle"].as_str().map(String::from))
                    .filter(|s| !s.is_empty());
                let changed = *a.lib.nd_account.borrow() != handle;
                a.lib.nd_account.replace(handle.clone());
                if changed {
                    for w in a.lib.side.children() {
                        if let Ok(b) = w.downcast::<gtk::Button>() {
                            let label = b.label().unwrap_or_default();
                            if label.starts_with("Log out") || label == "Connect to your server" {
                                if let Some(h) = &handle {
                                    b.set_label(&format!("Log out {h}"));
                                } else {
                                    b.set_label("Connect to your server");
                                }
                            }
                        }
                    }
                }
            },
        );
    }
    pub(super) fn render_sp_sidebar(self: &Rc<Self>) {
        self.name_service();
        let l = &self.lib;
        let language = self.language();
        let tr = |text: &str| popup::tr(language, text);
        let counted = |name, n| format!("{} ({n})", tr(name));
        for child in l.side.children() {
            l.side.remove(&child);
        }
        for child in l.playlist_box.children() {
            l.playlist_box.remove(&child);
        }
        l.playlist_heading.take();
        let active_chip = *l.sp_filter.borrow();
        for (col, row, label, key) in SP_CHIPS.into_iter().chain([SP_MINE]) {
            if let Some(b) = l.sp_chips.child_at(col, row).and_then(|w| w.downcast::<gtk::Button>().ok()) {
                b.set_label(&tr(label));
                b.set_widget_name(if active_chip == Some(key) { "active" } else { "chip" });
            }
        }
        let add_header = |text: &str| -> gtk::Label {
            let h = gtk::Label::new(Some(&tr(text)));
            h.set_xalign(0.);
            h.set_margin_start(6);
            h.set_margin_top(6);
            h.set_widget_name("status");
            l.side.pack_start(&h, false, false, 0);
            h
        };
        let add_item = |label_text: String, cb: Box<dyn Fn()>| -> gtk::Button {
            let b = plain_button(&label_text, cb);
            let app = self.clone();
            b.connect_clicked(move |btn| app.mark_active(btn));
            b.set_halign(gtk::Align::Fill);
            if let Some(lb) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
                lb.set_xalign(0.);
                lb.set_ellipsize(gtk::pango::EllipsizeMode::End);
                lb.set_max_width_chars(1);
            }
            l.side.pack_start(&b, false, false, 0);
            b
        };
        if let Some(chip) = active_chip {
            match chip {
                "playlists" | "mine" => {
                    let mine = chip == "mine";
                    let mut pls = l.sp_playlists.borrow().clone();
                    if mine {
                        let made = l.sp_mine.borrow();
                        pls.retain(|p| made.contains(&p.id))
                    }
                    let pls = self.pinned_first(SP, pls, |p| p.id.clone());
                    let name = if mine { "Playlists by you" } else { "Playlists" };
                    let head = if pls.is_empty() {
                        name.into()
                    } else {
                        counted(name, pls.len())
                    };
                    add_header(&head);
                    if pls.is_empty() {
                        add_header(if mine { "No playlists made by you yet" } else { "No playlists yet" });
                    } else {
                        for p in pls {
                            let app = self.clone();
                            let item = p.clone();
                            let b = add_item(
                                self.pin_name(SP, &p.id, &p.title),
                                Box::new(move || app.spotify_browse(&item)),
                            );
                            self.playlist_button(&b, &p);
                        }
                    }
                }
                "albums" => match l.sp_albums.borrow().clone() {
                    None => {
                        add_header("Saved albums");
                        add_header("Loading…");
                    }
                    Some(items) => {
                        add_header(&counted("Saved albums", items.len()));
                        for al in items {
                            let app = self.clone();
                            add_item(al.title.clone(), Box::new(move || app.spotify_browse(&al)));
                        }
                    }
                },
                "artists" => match l.sp_artists.borrow().clone() {
                    None => {
                        add_header("Artists you follow");
                        add_header("Loading…");
                    }
                    Some(items) => {
                        add_header(&counted("Artists you follow", items.len()));
                        for ar in items {
                            let app = self.clone();
                            add_item(ar.title.clone(), Box::new(move || app.spotify_browse(&ar)));
                        }
                    }
                },
                "podcasts" => match l.sp_shows.borrow().clone() {
                    None => {
                        add_header("Your podcasts");
                        add_header("Loading…");
                    }
                    Some(items) => {
                        add_header(&counted("Your podcasts", items.len()));
                        for sh in items {
                            let app = self.clone();
                            add_item(sh.title.clone(), Box::new(move || app.spotify_browse(&sh)));
                        }
                    }
                },
                _ => {}
            }
            l.side.show_all();
            return;
        }
        add_header(ACROSS);
        for (name, favorites) in [("Favorites", true), ("Recent", false)] {
            let app = self.clone();
            add_item(tr(name), Box::new(move || app.open_kept(favorites)));
        }
        add_header("Find music");
        for entry in ["Search Spotify", "Discover new music", "Discover podcasts"] {
            let app = self.clone();
            add_item(tr(entry), Box::new(move || app.browse(entry)));
        }
        add_header("Your library");
        for entry in [
            "Liked Songs",
            "Recently Played",
            "Your Top Songs",
            "Your Top Artists",
            "Saved Albums",
        ] {
            let app = self.clone();
            let b = add_item(tr(entry), Box::new(move || app.browse(entry)));
            if entry == "Liked Songs" {
                b.set_widget_name("active");
                self.liked_button(&b, SP)
            }
        }
        let pls = l.sp_playlists.borrow().clone();
        let pls = self.pinned_first(SP, pls, |p| p.id.clone());
        let pl_title = if pls.is_empty() {
            "Playlists".into()
        } else {
            counted("Playlists", pls.len())
        };
        let h = add_header(&pl_title);
        l.playlist_heading.replace(Some(h));
        for p in &pls {
            let item = p.clone();
            let app = self.clone();
            let b = plain_button(&self.pin_name(SP, &p.id, &p.title), move || app.spotify_browse(&item));
            self.playlist_button(&b, p);
            b.set_margin_start(15);
            if let Some(lb) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
                lb.set_xalign(0.);
                lb.set_ellipsize(gtk::pango::EllipsizeMode::End);
                lb.set_max_width_chars(1);
            }
            let app = self.clone();
            b.connect_clicked(move |btn| app.mark_active(btn));
            l.playlist_box.pack_start(&b, false, false, 0);
        }
        l.side.pack_start(&l.playlist_box, false, false, 0);
        add_header("Account");
        if let Some(name) = l.sp_account.borrow().clone() {
            let app = self.clone();
            let b = add_item(
                format!("{} ({name})", tr("Log out")),
                Box::new(move || app.browse("Disconnect")),
            );
            b.set_tooltip_text(Some(self.spotify_auth_label()));
        } else {
            let app = self.clone();
            add_item(tr("Connect…"), Box::new(move || app.browse("Connect…")));
        }
        add_header("Shortcuts");
        for entry in ["Open track link…", "Settings"] {
            let app = self.clone();
            add_item(tr(entry), Box::new(move || app.browse(entry)));
        }
        self.pack_mixed_playlists();
        l.side.show_all();
    }
    fn playlist_button(self: &Rc<Self>, b: &gtk::Button, p: &Track) {
        let (a, p) = (Rc::downgrade(self), p.clone());
        b.connect_button_press_event(move |_, e| match a.upgrade() {
            Some(a) if e.button() == 3 => {
                a.spotify_playlist_menu(&p);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
    }
    fn toggle_sp_chip(self: &Rc<Self>, chip: &'static str) {
        let next = if *self.lib.sp_filter.borrow() == Some(chip) {
            None
        } else {
            Some(chip)
        };
        self.lib.sp_filter.replace(next);
        if let Some(c) = next {
            self.spotify_load_chip(c);
        }
        self.render_sp_sidebar();
    }
    pub(super) fn mark_active(&self, button: &gtk::Button) {
        for w in self
            .lib
            .side
            .children()
            .into_iter()
            .chain(self.lib.playlist_box.children())
        {
            if w.widget_name() == "active" {
                w.set_widget_name("section");
            }
        }
        button.set_widget_name("active");
    }
    /// Writes the service's name smaller when it is too long for the room beside the buttons.
    pub(super) fn fit_service_name(&self) {
        let b = &self.lib.source;
        let Some(label) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) else { return };
        let (style, state) = (b.style_context(), b.state_flags());
        let (pad, border) = (style.padding(state), style.border(state));
        let edges = pad.left + pad.right + border.left + border.right;
        // (a pixel for rounding, else its end could still be cut off)
        let room = b.width_request() - i32::from(edges) - 2;
        let text = label.create_pango_layout(Some(&label.text()));
        let mut list = gtk::pango::AttrList::new();
        // Letters stand on whole pixels, so a smaller text is measured, not worked out.
        for percent in (50..100).rev().step_by(3) {
            text.set_attributes(Some(&list));
            if text.pixel_size().0 <= room {
                break;
            }
            list = gtk::pango::AttrList::new();
            list.insert(gtk::pango::AttrFloat::new_scale(f64::from(percent) / 100.));
        }
        label.set_attributes(Some(&list))
    }
    /// The service's name above the side list. Spotify's also says which of its two ways is used.
    pub(super) fn name_service(&self) {
        let (svc, b) = (self.svc(), &self.lib.source);
        let name = match svc {
            SP => self.spotify_auth_label().into(),
            0 => popup::tr(self.language(), NAMES[0]),
            _ => NAMES[svc].to_owned(),
        };
        if b.label().is_some_and(|now| now == name) {
            return;
        }
        b.set_label(&name);
        if let Some(lb) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
            // (it makes room for the buttons beside it)
            lb.set_ellipsize(gtk::pango::EllipsizeMode::End);
            lb.set_xalign(0.)
        }
        self.fit_service_name()
    }
    pub(super) fn library_language(&self) {
        let l = &self.lib;
        let language = self.language();
        let tr = |text: &str| popup::tr(language, text);
        l.language.set(language);
        if let Some(page) = l.page.get() {
            l.label_page(page);
            if self.svc() == 0 && page == "All songs" {
                let n = l.rows.borrow().len();
                l.count.set_text(&local::local_song_count(language, n));
            }
        }
        self.name_service();
        if l.pages.visible_child_name().as_deref() == Some("message") {
            l.yandex_discover_message();
        }
        l.table.translate_headers(language);
        l.query.set_placeholder_text(Some(&tr(if matches!(self.svc(), SP | YT) {
            "Search or paste a track link…"
        } else {
            "Search songs, artists, albums, playlists..."
        })));
        l.left.set_label(&tr("Folder"));
        l.right.set_tooltip_text(Some(&tr("Open files")));
        l.search_button.set_label(&tr("Search"));
        l.place_footer();
    }
    pub fn service(self: &Rc<Self>, svc: usize) {
        self.clear_playlists();
        self.p.borrow_mut().service = svc;
        self.sync_now();
        let l = &self.lib;
        l.nd_account.take();
        l.playlist_heading.take();
        l.history.borrow_mut().clear();
        l.ahead.borrow_mut().clear();
        l.next.take();
        l.filter.borrow_mut().clear();
        l.query.set_text("");
        self.library_language();
        l.left.set_visible(svc == 0);
        if let Some(b) = &*l.save.borrow() {
            b.set_visible(download::service_can(svc))
        }
        l.right.set_label("+");
        l.right.set_visible(svc == 0);
        self.show_list_buttons();
        // (without them the side bar starts higher)
        if !self.rolls.borrow().contains_key(&3) {
            let v = &self.views[3];
            self.resize_panel(3, v.width_request(), v.height_request())
        }
        let (by, back) = match svc {
            0 => self.cfg.borrow().local_sort,
            _ => (0, false),
        };
        l.sortby.set(by.min(5));
        l.sort_desc.set(back);
        self.render_library_sidebar();
        if svc == YT {
            self.yt_playlists()
        }
        self.theme();
        self.reload()
    }
    pub(super) fn render_library_sidebar(self: &Rc<Self>) {
        let l = &self.lib;
        let svc = self.svc();
        let language = self.language();
        let tr = |text: &str| popup::tr(language, text);
        if svc == SP {
            l.sp_chips.set_row_homogeneous(true);
            l.sp_chips.set_no_show_all(false);
            l.sp_chips.show_all();
            l.sp_chips.set_no_show_all(true);
            self.render_sp_sidebar();
            return;
        }
        self.set_sp_login_visible(false);
        l.sp_chips.hide();
        l.playlist_heading.take();
        if let Some(old) = l.playlist_box.parent().and_then(|p| p.downcast::<gtk::Box>().ok()) {
            old.remove(&l.playlist_box);
        }
        for child in l.side.children() {
            l.side.remove(&child)
        }
        let entries: Vec<&'static str> = match svc {
            0 => vec![
                "My music",
                "All songs",
                "Albums",
                "Artists",
                "Favorite songs",
                "Recently played",
                "Folders",
                "Shortcuts",
                "Settings",
            ],
            1 | JF => vec![
                "Find music",
                if svc == 1 {
                    "Search Navidrome"
                } else {
                    "Search Jellyfin"
                },
                "Discover new music",
                "Your library",
                "All songs",
                "Starred songs",
                "Starred albums",
                "Starred artists",
                "Playlists",
                "Account",
                "Log out",
                "Settings",
            ],
            2 => vec![
                "Find music",
                "Search Plex",
                "Discover new music",
                "Your library",
                "Top rated songs",
                "Top rated albums",
                "Top rated artists",
                "Libraries",
                "Playlists",
                "Account",
                "Sign in with Plex.tv",
                "Connect with Server URL & Token",
                "Log out",
                "Settings",
            ],
            3 => vec![
                "Find music",
                "Search Radio",
                "Discover new music",
                "Your library",
                "Favorite stations",
                "Open stream",
                "Settings",
            ],
            4 => vec![
                "Find music",
                "Search TuneIn",
                "Discover new music",
                "Your library",
                "Favorite stations",
                "Browse TuneIn",
                "Trending",
                "Local radio",
                "Music",
                "News & talk",
                "Sports",
                "By location",
                "By language",
                "Podcasts",
                "Open stream",
                "Settings",
            ],
            5 if self.services.sc_signed_in() => vec![
                "Find music",
                "Search SoundCloud",
                "Discover new music",
                "Your library",
                "Likes",
                "Playlists",
                "Account",
                "Sign in again",
                "Log out",
                "Settings",
            ],
            // (at the top: without it there is nothing of one's own to show)
            5 => vec![
                "Account",
                "Sign in to SoundCloud",
                "Find music",
                "Search SoundCloud",
                "Discover new music",
                "Your library",
                "Likes",
                "Playlists",
                "Settings",
            ],
            6 => vec![
                "Find music",
                "Search Pandora",
                "Discover new music",
                "Your library",
                "Shuffle (all stations)",
                "Stations",
                "Account",
                "Sign in to Pandora",
                "Log out",
                "Settings",
            ],
            YT if yt_login::name().is_some() => vec![
                "Find music",
                "Search YouTube Music",
                "Discover new music",
                "Your library",
                "Liked Music",
                "Saved albums",
                "Favorite songs",
                "Recently played",
                "Playlists",
                "Account",
                "Log out",
                "Open track link…",
                "Settings",
            ],
            YT => vec![
                "Find music",
                "Search YouTube Music",
                "Discover new music",
                "Your library",
                "Favorite songs",
                "Recently played",
                "Account",
                "Sign in to YouTube Music",
                "Open track link…",
                "Settings",
            ],
            YM if self.services.signed_in(YM) => vec![
                "Find music",
                "Search Yandex Music",
                "Discover new music",
                "Your library",
                "My Wave",
                "My Wave settings…",
                "Liked songs",
                "Favorite artists",
                "Favorite albums",
                "Playlists",
                "Account",
                "Log out",
                "Settings",
            ],
            #[cfg(target_os = "linux")]
            YM => vec![
                "Account",
                "Paste token…",
                "Find music",
                "Search Yandex Music",
                "Discover new music",
                "Your library",
                "My Wave",
                "Liked songs",
                "Favorite artists",
                "Favorite albums",
                "Playlists",
                "Settings",
            ],
            #[cfg(not(target_os = "linux"))]
            YM => vec![
                "Account",
                "Sign in to Yandex Music",
                "Paste token…",
                "Find music",
                "Search Yandex Music",
                "Discover new music",
                "Your library",
                "My Wave",
                "Liked songs",
                "Favorite artists",
                "Favorite albums",
                "Playlists",
                "Settings",
            ],
            _ => vec!["Settings"],
        };
        let dl_dir = Some(download_dir());
        let folders = self.cfg.borrow().folders.clone();
        let dl_added = dl_dir
            .as_ref()
            .is_some_and(|d| folders.iter().any(|f| f == d));
        let pack_heading = |text: &str| {
            let h = gtk::Label::new(Some(&tr(text)));
            h.set_xalign(0.);
            h.set_margin_start(6);
            h.set_margin_top(6);
            h.set_widget_name("status");
            l.side.pack_start(&h, false, false, 0);
            h
        };
        let style_side_btn = |b: &gtk::Button| {
            let a = self.clone();
            b.connect_clicked(move |button| a.mark_active(button));
            b.set_halign(gtk::Align::Fill);
            if let Some(label) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
                label.set_xalign(0.);
                label.set_ellipsize(gtk::pango::EllipsizeMode::End);
                label.set_max_width_chars(1);
            }
            l.side.pack_start(b, false, false, 0);
        };
        let mut marked = false;
        for entry in [ACROSS, "Favorites", "Recent"].into_iter().chain(entries) {
            if svc == 0 && entry == "Folders" {
                let title = if folders.is_empty() {
                    "Folders".into()
                } else {
                    format!("{} ({})", tr("Folders"), folders.len())
                };
                pack_heading(&title);
                if folders.is_empty() {
                    let a = self.clone();
                    let b = plain_button(&tr("No folders yet — click Open folder"), move || {
                        a.files(true)
                    });
                    style_side_btn(&b);
                } else {
                    for folder in &folders {
                        let name = folder
                            .file_name()
                            .and_then(|s| s.to_str())
                            .map(str::to_owned)
                            .unwrap_or_else(|| folder.to_string_lossy().into_owned());
                        let (a, dir) = (self.clone(), folder.clone());
                        let b = plain_button(&name, move || {
                            a.local_page("dir", &dir.to_string_lossy())
                        });
                        b.set_tooltip_text(Some(&folder.to_string_lossy()));
                        let (a, dir) = (Rc::downgrade(self), folder.clone());
                        b.connect_button_press_event(move |_, e| match a.upgrade() {
                            Some(a) if e.button() == 3 => {
                                a.folder_menu(&dir);
                                glib::Propagation::Stop
                            }
                            _ => glib::Propagation::Proceed,
                        });
                        style_side_btn(&b);
                    }
                }
                continue;
            }
            if svc == 0 && entry == "Shortcuts" {
                pack_heading("Shortcuts");
                if !dl_added {
                    let a = self.clone();
                    let b = plain_button(&tr("+ Add Soranix downloads"), move || {
                        a.browse("+ Add Soranix downloads")
                    });
                    style_side_btn(&b);
                }
                continue;
            }
            if svc != 0 && entry == "Settings" {
                pack_heading("Shortcuts");
            }
            if matches!(
                entry,
                ACROSS | "My music" | "Find music" | "Your library" | "Browse TuneIn" | "Account"
            ) || (matches!(svc, 1 | 2 | 5 | YT | JF | YM) && entry == "Playlists")
                || (svc == 6 && entry == "Stations")
            {
                let h = pack_heading(entry);
                if (matches!(svc, 1 | 2 | 5 | YT | JF | YM) && entry == "Playlists")
                    || (svc == 6 && entry == "Stations")
                {
                    l.playlist_heading.replace(Some(h));
                    l.side.pack_start(&l.playlist_box, false, false, 0);
                } else if svc == 0 && entry == "My music" {
                    l.playlist_heading.replace(Some(h));
                    self.count_local()
                }
                continue;
            }
            let a = self.clone();
            let b = if matches!(svc, 1 | JF) && entry == "Log out" {
                let handle = l.nd_account.borrow().clone();
                let label = if let Some(h) = &handle {
                    format!("{} {h}", tr("Log out"))
                } else {
                    tr("Connect to your server")
                };
                plain_button(&label, move || {
                    if a.lib.nd_account.borrow().is_some() {
                        a.browse("Sign out");
                    } else {
                        a.login();
                    }
                })
            } else if svc == YT && entry == "Log out" {
                let name = yt_login::name().unwrap_or_default();
                plain_button(&format!("{} ({name})", tr("Log out")), move || a.yt_log_out())
            } else {
                plain_button(&tr(entry), move || a.browse(entry))
            };
            if matches!(
                entry,
                "Starred songs"
                    | "Top rated songs"
                    | "Favorite stations"
                    | "Likes"
                    | "Shuffle (all stations)"
                    | "Favorite songs"
                    | "Liked songs"
            ) || (svc == 0 && entry == "All songs")
            {
                if svc != 0 || entry == "All songs" {
                    self.liked_button(&b, svc)
                }
            }
            if !marked && matches!(entry, "All songs" | "Home" | "Discover new music") {
                marked = true; // the page the service opens with
                b.set_widget_name("active")
            }
            style_side_btn(&b);
        }
        self.pack_mixed_playlists();
    }
    /// Right-click on a liked list in the side bar.
    fn liked_button(self: &Rc<Self>, b: &gtk::Button, svc: usize) {
        let a = Rc::downgrade(self);
        b.connect_button_press_event(move |_, e| match a.upgrade() {
            Some(a) if e.button() == 3 => {
                let mut items: Actions = vec![];
                if matches!(svc, SP | YT) {
                    let (a, t) = (a.clone(), Track {
                        service: svc,
                        id: "liked".into(),
                        kind: "liked".into(),
                        title: "Liked Songs".into(),
                        ..Track::empty()
                    });
                    items.push((
                        "Download…".into(),
                        Box::new(move || {
                            a.with_songs(&t, |a, rows| a.download_songs(rows, Some("Liked Songs".into())))
                        }),
                    ))
                }
                a.favorite_item(&mut items, Some(kept::Kept::liked(svc)));
                menu(items);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
    }
    /// Draws the mixed playlists at the end of the side bar, in place of the ones there.
    pub(super) fn pack_mixed_playlists(self: &Rc<Self>) {
        let l = &self.lib;
        for w in l.mix_widgets.take() {
            if w.parent().as_ref() == Some(l.side.upcast_ref()) {
                l.side.remove(&w)
            }
        }
        let before = l.side.children().len();
        let mixes = self.cfg.borrow().mixed_playlists.clone();
        l.mixes.borrow_mut().clear();
        let mixed = popup::tr(self.language(), "Mixed playlists");
        let h = gtk::Label::new(Some(&if mixes.is_empty() {
            mixed
        } else {
            format!("{mixed} ({})", mixes.len())
        }));
        h.set_xalign(0.);
        h.set_margin_start(6);
        h.set_margin_top(6);
        h.set_widget_name("status");
        l.side.pack_start(&h, false, false, 0);
        for mix in mixes {
            let name = mix.name.clone();
            let app = self.clone();
            let b = plain_button(&mix.name, move || app.open_mixed_playlist(&name));
            l.mixes.borrow_mut().push((b.clone(), mix.name.clone()));
            let (app, name) = (Rc::downgrade(self), mix.name.clone());
            b.connect_button_press_event(move |_, e| match app.upgrade() {
                Some(a) if e.button() == 3 => {
                    a.mix_menu(&name);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            });
            b.set_margin_start(10);
            b.set_halign(gtk::Align::Fill);
            if let Some(lb) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
                lb.set_xalign(0.);
                lb.set_ellipsize(gtk::pango::EllipsizeMode::End);
                lb.set_max_width_chars(1);
            }
            let app = self.clone();
            b.connect_clicked(move |btn| app.mark_active(btn));
            l.side.pack_start(&b, false, false, 0);
        }
        let app = self.clone();
        let save_btn = plain_button(&popup::tr(self.language(), "+ Save queue as mix"), move || app.save_list());
        save_btn.set_halign(gtk::Align::Fill);
        if let Some(lb) = save_btn
            .child()
            .and_then(|w| w.downcast::<gtk::Label>().ok())
        {
            lb.set_xalign(0.);
        }
        l.side.pack_start(&save_btn, false, false, 0);
        l.mix_widgets.replace(l.side.children().split_off(before));
        l.side.show_all();
        self.show_by_you()
    }
    /// Ctrl+N: a new playlist where the music comes from, or a mixed one of Soranix's own.
    pub(super) fn new_playlist(self: &Rc<Self>) {
        if self.make_list() {
            return;
        }
        if !matches!(self.svc(), 1 | 2 | JF) {
            self.new_mixed_playlist(vec![]);
            return;
        }
        let Some(v) = self.prompt("New playlist", &["Playlist name"], false) else {
            return;
        };
        let name = v[0].as_str().unwrap_or("").trim().to_owned();
        if !name.is_empty() {
            self.act(
                "newPlaylist",
                vec![json!(name), json!([])],
                format!("Created {name}"),
                None,
            )
        }
    }
    /// To the search box: of the catalog, or to find a song in the list that is open.
    pub(super) fn focus_search(self: &Rc<Self>, list: bool) {
        self.windows[3].show();
        self.windows[3].present();
        let l = &self.lib;
        l.query.grab_focus();
        l.query.select_region(0, -1);
        let songs = !l.cards_mode.get() && !l.rows.borrow().is_empty();
        l.within.set(list && songs);
        if list && songs {
            self.status(&popup::tr(self.language(), LIST_FIND_HINT))
        } else if list {
            self.status("Open a list of songs to search inside it")
        }
    }
    /// Selects a matching song in the open list.
    fn find_within(&self, direction: ListFind) {
        let l = &self.lib;
        let words = l.query.text().to_lowercase();
        let words: Vec<&str> = words.split_whitespace().collect();
        if words.is_empty() {
            return;
        }
        let hits = list_hits(&l.rows.borrow(), &words);
        let selected = l.table.selected().first().copied();
        match list_match_index(&hits, selected, direction) {
            Some(at) => {
                l.table.select(hits[at]);
                self.status(&format!("{} of {} in this list", at + 1, hits.len()))
            }
            None => self.status("Nothing in this list matches"),
        }
    }
    /// Play the song of a link, without leaving the page that is open.
    fn new_mixed_playlist(self: &Rc<Self>, tracks: Vec<Track>) {
        let Some(input) = self.prompt("New mixed playlist", &["Playlist name"], false) else {
            return;
        };
        let name = input[0].as_str().unwrap_or("").trim().to_string();
        if name.is_empty() {
            return;
        }
        let name = self.new_mix(&name, &tracks);
        self.status(&format!("Created mixed playlist: {name}"));
    }
    pub(super) fn add_to_mixed_playlist(self: &Rc<Self>, tracks: Vec<Track>) {
        let names: Vec<String> = self
            .cfg
            .borrow()
            .mixed_playlists
            .iter()
            .map(|m| m.name.clone())
            .collect();
        let mut items: Actions = vec![];
        for name in names {
            let a = self.clone();
            let tr = tracks.clone();
            let n = name.clone();
            items.push((
                name,
                Box::new(move || {
                    a.add_to_mix(&n, &tr);
                    a.status(&format!("Added {} track(s) to {n}", tr.len()));
                }),
            ));
        }
        let a = self.clone();
        items.push((
            "+ New mixed playlist…".into(),
            Box::new(move || a.new_mixed_playlist(tracks.clone())),
        ));
        menu(items);
    }
    pub(super) fn browse(self: &Rc<Self>, name: &'static str) {
        match name {
            "Search YouTube Music"
            | "Search Navidrome"
            | "Search Jellyfin"
            | "Search Yandex Music"
            | "Search Spotify"
            | "Search Plex"
            | "Search Radio"
            | "Search TuneIn"
            | "Search SoundCloud"
            | "Search Pandora"
            | "Search catalog" => {
                self.lib.query.grab_focus();
                self.lib.query.select_region(0, -1);
            }
            "Discover new music" if self.svc() == YT => self.yt_discover(),
            "Sign in to YouTube Music" => self.yt_sign_in(),
            "Sign in to SoundCloud" | "Sign in again" => self.sc_sign_in(),
            "Sign in to Yandex Music" => self.ym_sign_in(),
            "Paste token…" if self.svc() == YM => self.ym_paste_token(false),
            "My Wave" if self.svc() == YM => self.ym_wave_open(),
            "My Wave settings…" if self.svc() == YM => self.ym_wave_settings(),
            "Liked songs" if self.svc() == YM => self.remote("liked", vec![], name, false),
            "Favorite albums" if self.svc() == YM => {
                self.remote("likedAlbums", vec![], name, false)
            }
            "Favorite artists" if self.svc() == YM => {
                self.remote("likedArtists", vec![], name, false)
            }
            "Saved albums" if self.svc() == YT => self.yt_albums(),
            "Liked Music" => self.open_item(&Track {
                service: YT,
                id: ytm::LIKED.into(),
                kind: "playlist".into(),
                title: name.into(),
                ..Track::empty()
            }),
            "Discover new music" if self.svc() == SP => self.spotify_discover(),
            "Discover new music" if matches!(self.svc(), 1..=6 | JF | YM) => self.svc_discover(),
            "Discover new music" => self.remote("home", vec![], name, false),
            "Discover podcasts" if self.svc() == SP => self.spotify_discover_podcasts("podcast"),
            "All songs" if matches!(self.svc(), 1 | JF) => {
                self.remote("allSongs", vec![Value::Null], "All songs", false)
            }
            "Starred songs"
            | "Top rated songs"
            | "Favorite stations"
            | "Likes"
            | "Shuffle (all stations)" => self.remote("liked", vec![], name, false),
            "Starred albums" | "Starred artists" | "Top rated albums" | "Top rated artists" => {
                self.remote("starredMore", vec![], name, false)
            }
            "Trending" if self.svc() == 4 => {
                self.remote("browse", vec![json!("c=trending")], name, false)
            }
            "Local radio" if self.svc() == 4 => {
                self.remote("browse", vec![json!("c=local")], name, false)
            }
            "Music" if self.svc() == 4 => {
                self.remote("browse", vec![json!("c=music")], name, false)
            }
            "News & talk" if self.svc() == 4 => {
                self.remote("browse", vec![json!("c=talk")], name, false)
            }
            "Sports" if self.svc() == 4 => {
                self.remote("browse", vec![json!("c=sports")], name, false)
            }
            "By location" if self.svc() == 4 => {
                self.remote("browse", vec![json!("id=r0")], name, false)
            }
            "By language" if self.svc() == 4 => {
                self.remote("browse", vec![json!("c=lang")], name, false)
            }
            "Podcasts" if self.svc() == 4 => {
                self.remote("browse", vec![json!("c=podcast")], name, false)
            }
            "Sign in with Plex.tv" => self.plex_browser(),
            "Connect with Server URL & Token" => self.connect_form(),
            "Sign in to Pandora" => self.login(),
            "Open track link…" => self.prompt_link(),
            "Connect…" => self.connect_catalog(),
            "Disconnect" => {
                self.disconnect_catalog();
                self.render_sp_sidebar();
                self.show_sp_login(Some("Logged out."));
            }
            "Liked Songs" => self.spotify_liked(None),
            "Recently Played" => self.spotify_recent(),
            "Your Top Songs" => self.spotify_top(false, "medium_term"),
            "Your Top Artists" => self.spotify_top(true, "medium_term"),
            "Saved Albums" => self.spotify_saved_albums(None),
            "Open stream" => self.open_stream(),
            "Settings" => self.settings(Some(true)),
            "+ Add Soranix downloads" => {
                let dir = download_dir();
                if std::fs::create_dir_all(&dir).is_ok() {
                    self.take_local(vec![dir], Take::Show)
                } else {
                    self.status("Could not make the downloads folder")
                }
            }
            "Sign out" | "Log out" => {
                self.stop();
                self.remote("logout", vec![], "Signed out", false)
            }
            "Music libraries" | "Libraries" => self.select_remote("sections", vec![]),
            "Playlists" => self.remote("playlists", vec![], name, false),
            "Favorites" => self.open_kept(true),
            "Recent" => self.open_kept(false),
            "Favorite songs" | "Recently played" if self.svc() == YT => {
                let c = self.cfg.borrow();
                let list = if name == "Favorite songs" {
                    &c.yt_favorites
                } else {
                    &c.yt_recent
                };
                let rows = list.iter().filter_map(ytm::Bookmark::track).collect();
                drop(c);
                self.lib.show_bookmarks(rows, name)
            }
            "Home" => self.reload(),
            "Recently played" | "Favorite songs" => {
                let rows = {
                    let cfg = self.cfg.borrow();
                    let paths = if name == "Recently played" {
                        &cfg.recent
                    } else {
                        &cfg.favorites
                    };
                    let all = self.lib.all.borrow();
                    paths
                        .iter()
                        .filter_map(|p| {
                            all.iter()
                                .find(|t| t.uri.to_file_path().ok().as_ref() == Some(p))
                                .cloned()
                        })
                        .collect()
                };
                self.lib.show_bookmarks(rows, name)
            }
            "All songs" if self.svc() == 0 => self.local_page("all", ""),
            "Albums" if self.svc() == 0 => self.local_page("albums", ""),
            "Artists" if self.svc() == 0 => self.local_page("artists", ""),
            "Albums" => self.search("albums", false),
            "Artists" => self.search("artists", false),
            _ => self.search("all", false),
        }
    }
    pub fn prompt_link(self: &Rc<Self>) {
        if let Some(v) = self.prompt(
            "Open link",
            &["Spotify, YouTube Music, SoundCloud, Yandex Music or Radio Browser link"],
            false,
        ) {
            match links::parse(v[0].as_str().unwrap_or("")) {
                Some(link) => self.play_link(link),
                None => self.status("That is not a music link Soranix knows"),
            }
        }
    }
    /// ADD URL: what a link leads to goes to the end of the playlist, and the song plays on.
    pub(super) fn add_link(self: &Rc<Self>) {
        let title = popup::tr(self.language(), "Add a link to the playlist");
        let about = popup::tr(self.language(), "Paste a link to a song, an album, a playlist or a radio station.");
        let Some(v) = self.ask(&title, &about, &[""], false, &[]) else { return };
        match links::pasted(v[0].as_str().unwrap_or("")) {
            Some(link) => self.take_link(link, true),
            None => self.flash("THAT IS NOT A MUSIC LINK SORANIX KNOWS", 2500),
        }
    }
    pub fn reload(self: &Rc<Self>) {
        self.lib.history.borrow_mut().clear();
        self.lib.next.take();
        if self.svc() == YT {
            self.yt_discover();
            return;
        }
        if matches!(self.svc(), 1..=6 | JF | YM) {
            self.svc_discover();
            return;
        }
        if self.svc() == SP {
            if self.spotify_connected() {
                self.set_sp_login_visible(false);
                self.spotify_bootstrap();
                self.spotify_liked(None);
            } else {
                self.lib.request_id();
                if !self.try_restore_spotify_session() {
                    self.show_sp_login(None);
                }
            }
            return;
        }
        if self.svc() != 0 {
            self.remote("home", vec![], "Discover new music", false);
            return;
        }
        self.reload_local(None)
    }
    /// Load what is on the page anew, without the answers kept from before.
    pub(super) fn refresh(self: &Rc<Self>) {
        self.services.forget_lists(self.svc());
        if self.svc() == SP {
            limit::answers().outdated()
        }
        let source = self.lib.source_of.borrow().clone();
        match source {
            Some(s) if s.op == mixes::MIX => self.open_mixed_playlist(&s.name),
            Some(s) if s.op == "local" => {
                self.flash("RESCANNING LOCAL MUSIC...", 1500);
                self.reload_local(self.lib.local_page())
            }
            Some(s) if s.op == "list" => match self.lib.opened() {
                Some(t) if t.kind != "liked" => self.open_item(&t),
                _ => self.reload(),
            },
            Some(s) if !matches!(self.svc(), 0 | SP | YT) => {
                self.load_playlists();
                self.remote_with_fallback(s.op, s.args, &s.name, false, s.cover, s.album)
            }
            _ => self.reload(),
        }
    }
    /// The page before the one that was opened last.
    pub(super) fn back(self: &Rc<Self>) {
        let Some(v) = self.lib.history.borrow_mut().pop() else {
            self.reload();
            return;
        };
        let here = self.view();
        self.open_view(v);
        self.lib.ahead.borrow_mut().push(here);
    }
    pub(super) fn forward(self: &Rc<Self>) {
        let Some(v) = self.lib.ahead.borrow_mut().pop() else {
            return;
        };
        let here = self.view();
        self.open_view(v);
        self.lib.history.borrow_mut().push(here);
    }
    fn open_view(self: &Rc<Self>, v: View) {
        let l = &self.lib;
        if v.cards {
            self.show_cards(v.rows, &v.heading, &v.count);
        } else {
            l.request_id();
            l.show(v.rows, &v.heading);
            l.sorted.set(v.sorted);
            l.count.set_text(&v.count);
        }
        if let Some(page) = v.page {
            l.label_page(page);
        }
        if v.message {
            l.yandex_discover_message();
        }
        l.next.replace(v.next);
        l.source_of.replace(v.source);
        // Another page may have been sorted since. (On this computer the order is a setting.)
        if v.sorted && self.svc() != 0 {
            l.sortby.set(v.order.0);
            l.sort_desc.set(v.order.1)
        }
        if v.order == (l.sortby.get(), l.sort_desc.get()) {
            l.show_order()
        }
        l.nd_shelf_idx.set(v.shelf);
        for child in l.tabs.children() {
            l.tabs.remove(&child);
        }
        if !v.tabs.is_empty() {
            for tab in v.tabs {
                l.tabs.pack_start(&tab, false, false, 0);
            }
            self.fit_tabs(self.views[3].width_request());
            l.tabs.show_all();
        }
    }
    pub(super) fn remember_view(&self) {
        let v = self.view();
        self.lib.ahead.borrow_mut().clear();
        self.lib.history.borrow_mut().push(v);
    }
    fn view(&self) -> View {
        let l = &self.lib;
        View {
            rows: l.rows.borrow().clone(),
            heading: l.title().into(),
            page: l.page.get(),
            message: l.pages.visible_child_name().as_deref() == Some("message"),
            count: l.count.text().into(),
            cards: l.cards_mode.get(),
            sorted: l.sorted.get(),
            order: (l.sortby.get(), l.sort_desc.get()),
            next: l.next.borrow().clone(),
            source: l.source_of.borrow().clone(),
            shelf: l.nd_shelf_idx.get(),
            tabs: if l.tabs.is_visible() {
                l.tabs.children()
            } else {
                vec![]
            },
        }
    }
    /// The next page of the list that is shown, if it has one.
    /// A list that doesn't fill the window can't be scrolled, so the next rows come by themselves.
    pub(super) fn fill_window(self: &Rc<Self>, serial: usize) {
        let app = Rc::downgrade(self);
        // (once the new rows have their place)
        glib::timeout_add_local_once(Duration::from_millis(150), move || {
            let Some(a) = app.upgrade().filter(|a| a.lib.is_current(serial)) else {
                return;
            };
            let shown = a.lib.pages.visible_child();
            let Some(list) = shown.and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok()) else {
                return;
            };
            let place = list.vadjustment();
            if list.is_mapped() && place.upper() <= place.page_size() + 1. {
                a.load_more()
            }
        });
    }
    fn load_more(self: &Rc<Self>) {
        let Some(next) = self.lib.next.borrow().clone() else {
            return;
        };
        match self.lib.opened() {
            Some(t) if t.service == YT => {
                self.yt_open(t, Some(next));
                return;
            }
            Some(t) if t.kind == "liked" => {
                self.spotify_liked(Some(next));
                return;
            }
            Some(t) => {
                self.spotify_open(t, Some(next));
                return;
            }
            None => {}
        }
        if matches!(self.svc(), SP | YT) {
            self.search("all", true);
            return;
        }
        if next == "shelf" {
            self.nd_load_more_shelf();
            return;
        }
        let source = self.lib.source_of.borrow().clone();
        if let Some(s) = source {
            self.remote_with_fallback(s.op, s.page(&next), &s.name, true, s.cover, s.album)
        }
    }
    /// Search for what is in the box, for the kind of results that was chosen last.
    fn find(self: &Rc<Self>) {
        let tab = self.lib.filter.borrow().clone();
        self.search(if tab.is_empty() { "all" } else { &tab }, false)
    }
    fn search(self: &Rc<Self>, filter: &str, more: bool) {
        let heading = self.lib.title().to_string();
        // (the box may hold something else by the time the end of the results is reached)
        let q = match heading.strip_prefix("Search: ").filter(|_| more) {
            Some(q) => q.to_owned(),
            None => self.lib.query.text().trim().to_owned(),
        };
        if let Some(link) = (!more).then(|| links::parse(&q)).flatten() {
            self.lib.query.set_text("");
            self.play_link(link);
            return;
        }
        if matches!(self.svc(), SP | YT) {
            let next = if more && self.svc() == SP {
                self.lib.next.borrow().clone()
            } else {
                None
            };
            if next.is_some() && heading == "Liked Songs" {
                self.spotify_liked(next);
                return;
            }
            if next.is_some() && heading == "Saved Albums" {
                self.spotify_saved_albums(next);
                return;
            }
            if q.is_empty() {
                self.reload()
            } else if q.contains("://") || q.starts_with("spotify:") {
                self.status("That is not a music link Soranix knows")
            } else {
                if self.svc() == YT {
                    let k = self.lib.filter.borrow().parse().unwrap_or(0);
                    self.yt_find(q, k, more)
                } else {
                    let saved_filter = self.lib.filter.borrow().clone();
                    let tab = match if more { saved_filter.as_str() } else { filter } {
                        "album" | "albums" => "album",
                        "artist" | "artists" => "artist",
                        "playlist" | "playlists" => "playlist",
                        "show" | "podcasts" => "show",
                        _ => "track",
                    };
                    self.spotify_search(q, tab, next)
                }
            }
            return;
        }
        let asked = searchcmd::Search::parse(&q);
        let words = asked.words();
        if self.svc() == 0 {
            if q.is_empty() {
                self.local_page("all", "");
                return;
            }
            let ask = words.to_lowercase();
            let rows = self
                .lib
                .all
                .borrow()
                .iter()
                .filter(|t| {
                    let text = format!("{} {} {}", t.label(), t.album, local::path_of(t));
                    let text = text.to_lowercase();
                    // Any order, and a song can match in more than one place.
                    ask.split_whitespace().all(|w| text.contains(w))
                })
                .cloned()
                .collect();
            let (mut rows, unused) = asked.keep(rows);
            local::sort(&mut rows, self.lib.sortby.get(), self.lib.sort_desc.get());
            self.lib.request_id();
            self.lib.show(rows, &format!("Local search: {q}"));
            let by = (self.lib.sortby.get(), self.lib.sort_desc.get());
            self.lib.table.show_order((by.0 != 4).then_some(by));
            if unused {
                self.status(searchcmd::NOTE)
            }
        } else if q.is_empty() {
            self.reload()
        } else {
            self.lib.filter.replace(filter.to_string());
            self.lib.asked.replace(asked.any().then_some(asked));
            self.remote(
                "findPage",
                vec![json!(words), json!(filter), Value::Null],
                &format!("Search: {q}"),
                false,
            )
        }
    }
    pub fn remote(self: &Rc<Self>, op: &'static str, args: Vec<Value>, name: &str, append: bool) {
        self.remote_with_fallback(op, args, name, append, None, None)
    }
    fn remote_with_fallback(
        self: &Rc<Self>,
        op: &'static str,
        args: Vec<Value>,
        name: &str,
        append: bool,
        fallback_cover: Option<String>,
        fallback_album: Option<String>,
    ) {
        let svc = self.svc();
        let s = self.services.clone();
        let a = self.clone();
        let id = self.lib.request_id();
        let name = name.to_string();
        let mut source = Source {
            op,
            args: args.clone(),
            name: name.clone(),
            cover: fallback_cover.clone(),
            album: fallback_album.clone(),
        };
        // Taken while the page loads, so reaching the end twice asks only once.
        let next_before = self.lib.next.take();
        if !append {
            self.lib.show(vec![], &name)
        }
        if op == "findPage" && !append {
            self.search_kinds()
        }
        self.status("Loading…");
        self.services.task(
            async move { s.dispatch(svc, op, args).await },
            move |result| {
                if id != a.lib.serial.get() {
                    return;
                }
                match result {
                    // (the side bar shows something else then)
                    Ok(_) if svc == 5 && matches!(op, "setLogin" | "logout") => {
                        a.forget_name(svc);
                        a.services.forget_lists(svc);
                        a.service(svc);
                        let out = op == "logout";
                        a.status(if out { "Signed out" } else { "Signed in to SoundCloud" })
                    }
                    Ok(_) if matches!(op, "setLogin" | "setSection") => a.reload(),
                    Ok(v) => {
                        let data = if op == "starredMore" {
                            &v[if name.ends_with("albums") {
                                "albums"
                            } else {
                                "artists"
                            }]
                        } else {
                            &v
                        };
                        let mut rows = services::items(svc, data);
                        let mut unused = false;
                        if op == "findPage" {
                            if let Some(asked) = a.lib.asked.borrow().as_ref() {
                                // (stations and playlists have no artist or year to check)
                                if matches!(svc, 3 | 4 | 6) || *a.lib.filter.borrow() == "playlists"
                                {
                                    unused = true
                                } else {
                                    (rows, unused) = asked.keep(rows)
                                }
                            }
                        }
                        if fallback_cover.is_some() || fallback_album.is_some() {
                            for r in &mut rows {
                                if r.cover.is_empty() {
                                    if let Some(c) = &fallback_cover {
                                        r.cover = c.clone();
                                    }
                                }
                                if r.album.is_empty() {
                                    if let Some(al) = &fallback_album {
                                        r.album = al.clone();
                                    }
                                }
                            }
                        }

                        if append {
                            let mut all = a.lib.rows.borrow().clone();
                            append_results(&mut all, rows);
                            rows = all;
                        }
                        let count = rows.len();
                        let songs = rows.iter().any(|r| r.kind == "track");
                        let show_as_cards = match op {
                            "starredMore" | "likedAlbums" | "likedArtists" => true,
                            "findPage" => !rows.is_empty() && !songs,
                            _ => {
                                svc == 4 && op == "browse" && rows.iter().any(|r| r.kind != "track")
                            }
                        };
                        // A station made just now: from here on it is one of the user's.
                        let new = |v: &Value| v.as_str().is_some_and(|s| s.starts_with("new:"));
                        let made = svc == 6 && op == "playlist" && source.args.iter().any(new);
                        if let Some(first) = rows.first().filter(|_| made) {
                            source.args = vec![json!(first.station)]
                        }
                        let previous = if append { a.lib.source_of.take() } else { None };
                        if show_as_cards {
                            a.show_cards(rows, &name, NAMES[svc]);
                        } else if append {
                            a.lib.show_longer(rows, &name);
                        } else {
                            a.lib.show(rows, &name);
                        }
                        a.lib.next.replace(v["next"].as_str().map(String::from));
                        a.lib.source_of.replace(
                            (op != "logout").then(|| source.for_refresh(previous)),
                        );
                        a.lib.shown_for.set(svc);
                        if op == "findPage" {
                            a.search_kinds()
                        }
                        if made {
                            a.load_playlists()
                        }
                        if matches!(svc, 1 | JF) && op != "logout" {
                            a.lib.count.set_text(NAMES[svc]);
                            if count == 0 && name.starts_with("Starred ") {
                                a.status(&format!(
                                    "No {} yet. Right-click an item → Star on {}.",
                                    name.to_lowercase(),
                                    NAMES[svc]
                                ));
                            } else {
                                a.status(&format!("{count} items"));
                            }
                        }
                        if unused {
                            a.status(searchcmd::NOTE)
                        }
                        if op == "logout" {
                            a.forget_name(svc);
                            a.lib.lists.take();
                            a.lib.by_you.take();
                            a.lib.nd_account.take();
                            a.clear_playlists();
                            if let Some(h) = a.lib.playlist_heading.borrow().as_ref() {
                                h.set_text(if svc == 6 { "Stations" } else { "Playlists" });
                            }
                            a.show_by_you();
                            if matches!(svc, 1 | JF | YM) {
                                a.service(svc);
                            }
                            a.status("Signed out")
                        }
                    }
                    Err(e) => {
                        if append {
                            // The page can be asked for again.
                            a.lib.next.replace(next_before);
                        } else {
                            a.lib.source_of.replace(Some(source));
                        }
                        let msg = match &e {
                            soranix_core::error::CoreError::Upstream(msg)
                                if msg.contains("certificate") =>
                            {
                                "The server certificate was rejected. Check its name and CA.".into()
                            }
                            e => services::explain(e),
                        };
                        a.status(&msg)
                    }
                }
            },
        )
    }
    pub fn use_rows(self: &Rc<Self>, enqueue: bool) {
        let mut rows = self.lib.picked_or_all();
        if enqueue {
            self.enqueue(rows);
            return;
        }
        let Some(t) = rows.first() else { return };
        if t.kind == "shared" {
            let key = t.id.clone();
            return self.play_kept(&key);
        }
        if t.kind != "track" {
            if t.service == 6
                && t.id.starts_with("new:")
                && !self.confirm("Create this Pandora station?")
            {
                return;
            }
            self.remember_view();
            self.open_item(t);
            return;
        }
        rows.retain(|t| t.kind == "track");
        // A song from a search: similar music follows it instead of the other results.
        let similar = rows.len() == 1
            && matches!(self.svc(), YT | SP)
            && !rows[0].episode()
            && self.cfg.borrow().radio
            && self.lib.title().starts_with("Search: ");
        if similar {
            self.play_apart(rows, None);
            self.mix_start()
        } else if rows.len() == 1 {
            let wave = self.svc() == YM && self.lib.is_wave();
            let index = self.lib.table.selected().first().copied().unwrap_or(0);
            let all = self.lib.rows.borrow().clone();
            let i = all.iter().take(index).filter(|t| t.kind == "track").count();
            self.note_page(i, &all);
            self.play_apart(
                all.iter().filter(|t| t.kind == "track").cloned().collect(),
                Some(i),
            );
            if wave {
                self.ym_wave_playing.set(true);
            } else {
                self.play_rest()
            }
        } else {
            let wave = self.svc() == YM && self.lib.is_wave();
            let whole = self.lib.selected().is_empty();
            if whole {
                self.note_page(0, &rows)
            }
            self.play_apart(rows, None);
            if wave {
                self.ym_wave_playing.set(true);
            } else if whole {
                self.play_rest()
            }
        }
    }
    /// The list that is open is played: "Recent" knows it from now on.
    fn note_page(&self, index: usize, rows: &[Track]) {
        if let Some(list) = self.lib.shown_list() {
            self.note_played(&list, index, rows)
        }
    }
    /// Show what is in an album, an artist or a playlist of any service.
    pub(super) fn open_item(self: &Rc<Self>, t: &Track) {
        if t.service == YT {
            self.yt_open(t.clone(), None);
            return;
        }
        if t.service == SP {
            self.spotify_browse(t);
            return;
        }
        if t.service == 0 {
            self.local_page(&t.kind, &t.id)
        } else {
            let op = open_op(t);
            let fallback_cover = (!t.cover.is_empty()).then(|| t.cover.clone());
            let fallback_album = (t.kind == "album").then(|| t.title.clone());
            self.remote_with_fallback(
                op,
                vec![json!(t.id)],
                &t.title,
                false,
                fallback_cover,
                fallback_album,
            )
        }
    }
    /// Add songs at the end of the playlist.
    pub(super) fn add_to_list(self: &Rc<Self>, mut rows: Vec<Track>) {
        rows.retain(|t| t.kind == "track");
        let n = rows.len();
        if n == 0 {
            self.status("No songs to add");
            return;
        }
        self.p.borrow_mut().queue.append(rows);
        self.refresh_queue();
        self.learn_files();
        let s = if n == 1 { "" } else { "s" };
        self.status(&format!("Added {n} song{s} to the playlist window."));
        self.flash(
            &format!("ADDED {n} SONG{} TO PLAYLIST", s.to_uppercase()),
            1800,
        )
    }
    pub(super) fn enqueue(self: &Rc<Self>, rows: Vec<Track>) {
        self.with_all(rows, |a, songs| a.add_to_list(songs))
    }
    /// Do something with songs; albums, artists and playlists are asked for theirs first,
    /// without leaving the page.
    pub(super) fn with_all(
        self: &Rc<Self>,
        rows: Vec<Track>,
        done: impl Fn(&Rc<Self>, Vec<Track>) + 'static,
    ) {
        let rows: Vec<Track> = rows.into_iter().map(|t| self.real_row(t)).collect();
        if rows.iter().all(|t| t.kind == "track") {
            done(self, rows);
            return;
        }
        if rows.iter().any(|t| t.id.starts_with("new:")) {
            self.status("Open it first, then add its songs");
            return;
        }
        if let [one] = &rows[..] {
            return self.with_songs(one, move |a, songs| done(a, songs));
        }
        let mut parts: Vec<Vec<Track>> = vec![];
        let mut ask = vec![];
        for t in rows {
            if t.kind == "track" {
                parts.push(vec![t]);
            } else if t.service == 0 {
                parts.push(self.local_songs(&t));
            } else {
                ask.push((parts.len(), t));
                parts.push(vec![]);
            }
        }
        if ask.is_empty() {
            done(self, parts.concat());
            return;
        }
        self.status("Loading…");
        let (a, s, tok) = (self.clone(), self.services.clone(), self.sp_creds());
        self.services.task(
            async move {
                let mut failed = None;
                for (i, t) in ask {
                    match songs_of(&s, tok.clone(), &t).await {
                        Ok(rows) => parts[i] = rows,
                        Err(e) => failed = Some(e),
                    }
                }
                (parts.concat(), failed)
            },
            move |(rows, failed)| match failed {
                Some(e) if rows.is_empty() => a.status(&e),
                _ => done(&a, rows),
            },
        );
    }
    /// Add songs after those already queued.
    pub(super) fn queue_tracks(self: &Rc<Self>, rows: Vec<Track>) {
        self.add_to_queue(rows, false);
    }
    pub(super) fn queue_tracks_first(self: &Rc<Self>, rows: Vec<Track>) {
        self.add_to_queue(rows, true);
    }
    fn add_to_queue(&self, rows: Vec<Track>, first: bool) {
        let n = rows.len();
        if n == 0 {
            self.status("No songs to add");
            return;
        }
        let mut p = self.p.borrow_mut();
        if first {
            if !p.queue.queue_first(rows) {
                return;
            }
        } else {
            p.queue.play_next(rows);
        }
        drop(p);
        self.refresh_queue();
        self.status(&format!(
            "Added {n} {} to queue",
            if n == 1 { "song" } else { "songs" }
        ))
    }
    /// Change something at a service without leaving the page. `again` is the list to load
    /// anew when it is the one shown.
    pub(super) fn act(
        self: &Rc<Self>,
        op: &'static str,
        args: Vec<Value>,
        done: String,
        again: Option<&'static str>,
    ) {
        let (svc, a, s) = (self.svc(), self.clone(), self.services.clone());
        self.services.task(
            async move { s.dispatch(svc, op, args).await },
            move |res| match res {
                Ok(_) => {
                    if a.svc() == svc {
                        if again.is_some_and(|h| a.lib.title() == h) {
                            a.refresh();
                        } else if op.contains("laylist") || op == "deleteStation" {
                            a.load_playlists();
                        }
                    }
                    a.status(&done)
                }
                Err(e) => a.status(&services::explain(&e)),
            },
        );
    }
    /// The playlist that is open, when it is one of the service's own.
    pub(super) fn open_playlist(&self) -> Option<(String, String)> {
        let s = self.lib.source_of.borrow();
        let s = s.as_ref().filter(|s| s.op == "playlist")?;
        Some((s.args.first()?.as_str()?.to_owned(), s.name.clone()))
    }
    fn change_playlist(self: &Rc<Self>, op: &'static str, args: Vec<Value>, done: &'static str) {
        let (svc, a, s) = (self.svc(), self.clone(), self.services.clone());
        let id = args[0].clone();
        self.services.task(
            async move { s.dispatch(svc, op, args).await },
            move |res| match res {
                Ok(_) => {
                    if a.svc() == svc && a.open_playlist().is_some_and(|(i, _)| json!(i) == id) {
                        a.refresh()
                    }
                    a.status(done)
                }
                Err(e) => a.status(&services::explain(&e)),
            },
        );
    }
    fn more(self: &Rc<Self>) {
        let svc = self.svc();
        let picked = self.lib.selected();
        let songs: Vec<Track> = picked
            .iter()
            .filter(|t| t.kind == "track")
            .cloned()
            .collect();
        if let Some(card) = picked.first().filter(|t| t.kind == "shared") {
            return self.kept_menu(&card.id);
        }
        let mut items: Actions = vec![];
        if self.lib.next.borrow().is_some() {
            let a = self.clone();
            items.push(("Load more".into(), Box::new(move || a.load_more())))
        }
        // One album, artist or playlist has a menu of its own.
        if let Some(one) = picked
            .first()
            .filter(|t| picked.len() == 1 && t.kind != "track")
        {
            self.whole_items(&mut items, one);
            if one.service == SP {
                self.spotify_items(&mut items, &picked, true)
            }
            let a = self.clone();
            items.push(("Player menu".into(), Box::new(move || a.menu())));
            if one.service == SP && one.kind == "playlist" {
                return self.show_spotify_playlist_menu(items);
            }
            return menu(items);
        }
        let has_song_selection = !songs.is_empty() && songs.len() == picked.len();
        let show_songs = |mut items, player_menu| {
            self.song_extras(&mut items, &songs);
            let m = built(items);
            let language = self.language();
            self.selection_length_item(&m, &songs, has_song_selection);
            if !songs.is_empty() {
                self.share_items(&m, &songs, has_song_selection);
                if has_song_selection {
                    let timer = self.sleep_items();
                    self.translate_menu(&timer);
                    popup::sub(&m, "Sleep timer", timer);
                } else {
                    let label = popup::tr(language, "Sleep timer…");
                    self.item(&m, &label, |a| popup::show(a.sleep_items()));
                }
            }
            if player_menu {
                let label = popup::tr(language, "Player menu");
                self.item(&m, &label, |a| a.menu());
            }
            if has_song_selection {
                self.watch_liked(&m, &songs);
                popup::best_first(&m, &songs);
                self.song_mnemonics(&m);
            }
            popup::show(m);
        };
        let a = self.clone();
        items.push(("Play".into(), Box::new(move || a.use_rows(false))));
        let a = self.clone();
        let selected_songs = has_song_selection.then(|| songs.clone());
        let queue_songs = selected_songs.clone();
        items.push((
            "Add to queue".into(),
            Box::new(move || {
                let rows = queue_songs.clone().unwrap_or_else(|| a.lib.picked_or_all());
                a.with_all(rows, |a, rows| a.queue_tracks(rows));
            }),
        ));
        if has_song_selection && self.p.borrow().queue.current().is_some() {
            let (a, rows) = (self.clone(), songs.clone());
            items.push((
                popup::tr(self.language(), "Add to front of queue"),
                Box::new(move || a.queue_tracks_first(rows.clone())),
            ));
        }
        let a = self.clone();
        items.push((
            "Add to Soranix playlist".into(),
            Box::new(move || {
                let rows = selected_songs.clone().unwrap_or_else(|| a.lib.picked_or_all());
                a.enqueue(rows);
            }),
        ));
        if !songs.is_empty() {
            let (a, tr) = (self.clone(), songs.clone());
            items.push((
                "Add to mixed playlist…".into(),
                Box::new(move || a.add_to_mixed_playlist(tr.clone())),
            ));
            let (a, tr) = (self.clone(), songs.clone());
            items.push((
                "New mixed playlist from selection…".into(),
                Box::new(move || a.new_mixed_playlist(tr.clone())),
            ));
        }
        if let [one] = &songs[..] {
            self.favorite_item(&mut items, kept::Kept::of(one))
        }
        if self.lib.open_mix().is_some() {
            self.mix_items(&mut items, &picked);
            return show_songs(items, false);
        }
        if svc == SP {
            self.spotify_items(&mut items, &picked, true);
            return show_songs(items, false);
        }
        if !songs.is_empty() {
            self.like_items(&mut items, &songs, svc)
        }
        if let Some(one) = songs.first().filter(|_| svc == 6 && songs.len() == 1) {
            let (a, id) = (self.clone(), one.id.clone());
            items.push((
                "I'm tired of this song (a month off)".into(),
                Box::new(move || {
                    let gone = id.clone();
                    a.change_list(6, "tired", vec![json!(id)], move |a| {
                        a.status("Pandora won't play it for a month");
                        a.skip_if_playing(&[gone])
                    })
                }),
            ));
        }
        let ids = self.selected_ids();
        if let Some((id, row)) = self.open_own_list() {
            if svc != 6 && !ids.is_empty() {
                for (label, to) in [
                    ("Move up", "up"),
                    ("Move down", "down"),
                    ("Move to top", "top"),
                    ("Move to bottom", "bottom"),
                ] {
                    let (a, id, ids) = (self.clone(), id.clone(), ids.clone());
                    items.push((
                        label.into(),
                        Box::new(move || {
                            a.change_playlist(
                                "moveInPlaylist",
                                vec![json!(id), json!(ids), json!(to)],
                                "Playlist order saved",
                            )
                        }),
                    ));
                }
                let (a, id, ids) = (self.clone(), id.clone(), ids.clone());
                items.push((
                    "Remove from this playlist".into(),
                    Box::new(move || {
                        a.change_playlist(
                            "removeFromPlaylist",
                            vec![json!(id), json!(ids)],
                            "Removed from the playlist",
                        )
                    }),
                ));
            }
            self.own_items(&mut items, svc, &row)
        }
        if matches!(svc, 1 | 2 | 5 | JF) && !ids.is_empty() {
            let (a, new) = (self.clone(), ids.clone());
            items.push((
                "Create playlist from selection…".into(),
                Box::new(move || {
                    if let Some(input) = a.prompt("New playlist", &["Playlist name"], false) {
                        let name = input[0].as_str().unwrap_or_default().trim().to_owned();
                        if !name.is_empty() {
                            a.act(
                                "newPlaylist",
                                vec![json!(name), json!(new)],
                                format!("Created {name}"),
                                None,
                            )
                        }
                    }
                }),
            ));
            let a = self.clone();
            items.push((
                "Add to playlist…".into(),
                Box::new(move || a.select_remote("playlists", ids.clone())),
            ));
        }
        show_songs(items, true)
    }
    /// A song that shall not play any more stops right away.
    fn skip_if_playing(self: &Rc<Self>, ids: &[String]) {
        let now = self.p.borrow().queue.current().map(|t| t.id.clone());
        if now.is_some_and(|id| ids.contains(&id)) {
            self.advance(false, false)
        }
    }
    /// What every service's songs have in their menu.
    fn song_extras(self: &Rc<Self>, items: &mut Actions, songs: &[Track]) {
        if songs.is_empty() {
            return;
        }
        self.download_item(items, songs);
        if let [one] = songs {
            if let Some(path) = one.uri.to_file_path().ok().filter(|_| one.service == 0) {
                let a = self.clone();
                items.push((
                    "Show in folder".into(),
                    Box::new(move || a.show_in_folder(&path)),
                ))
            }
            self.places_of(items, one);
            let (a, t) = (self.clone(), one.clone());
            items.push(("Song info…".into(), Box::new(move || a.song_info(&t))));
        }
        if self.lib.open_mix().is_none() {
            let files: Vec<PathBuf> = songs
                .iter()
                .filter(|t| t.service == 0)
                .filter_map(|t| t.uri.to_file_path().ok())
                .collect();
            if !files.is_empty() {
                let a = self.clone();
                items.push(("Remove from My music".into(), Box::new(move || a.take_out(&files))))
            }
        }
    }
    /// "Go to album", "Go to artist" and, for Spotify songs that play from YouTube Music, the
    /// choice of another one.
    pub(super) fn places_of(self: &Rc<Self>, items: &mut Actions, t: &Track) {
        // With several artists, each can be picked.
        let singers = t.singers();
        for (id, name) in &singers {
            let (a, mut one) = (self.clone(), catalog::sp_artist(id, name));
            if one.is_none() {
                one = Some(Track { artist: name.clone(), artists: vec![], ..t.clone() })
            }
            let label = format!("About the artist\t{}", name.replace('\t', " "));
            items.push((label, Box::new(move || {
                if let Some(t) = &one {
                    a.about_artist(t)
                }
            })))
        }
        if singers.is_empty() && !t.artist.is_empty() && !t.episode() && !matches!(t.service, 3 | 4) {
            let (a, t) = (self.clone(), t.clone());
            items.push((
                "About the artist…".into(),
                Box::new(move || a.about_artist(&t)),
            ));
        }
        if !matches!(t.service, 0 | 1 | 2 | YT | SP | JF | YM) || t.episode() {
            return;
        }
        for (label, album) in [("Go to album", true), ("Go to artist", false)] {
            let named = if album { &t.album } else { &t.artist };
            if named.is_empty() && t.service != YT {
                continue;
            }
            if !album && !singers.is_empty() {
                for (id, name) in &singers {
                    let (a, t, page) = (self.clone(), t.clone(), catalog::sp_artist(id, name));
                    let name = name.replace('\t', " ");
                    let label = format!("{label}\t{name}");
                    items.push((label, Box::new(move || match &page {
                        Some(page) => {
                            a.to_service(SP);
                            a.open_item(page)
                        }
                        None => a.go_to(&Track { artist: name.clone(), artists: vec![], ..t.clone() }, false),
                    })))
                }
                continue;
            }
            let (a, t) = (self.clone(), t.clone());
            items.push((label.into(), Box::new(move || a.go_to(&t, album))));
        }
        if t.service == SP && (self.spotify_is_free_mode() || !self.spotify_connected()) {
            let (a, t) = (self.clone(), t.clone());
            items.push((
                "Wrong song? Pick another…".into(),
                Box::new(move || a.pick_match(&t)),
            ));
        }
    }
    /// Like and unlike, in the words of the service.
    fn like_items(self: &Rc<Self>, items: &mut Actions, songs: &[Track], svc: usize) {
        if svc == YT {
            self.thumb_items(items, songs)
        }
        // (only the one that changes something, when the service told how it is)
        let cfg = self.cfg.borrow();
        let liked = |t: &Track| match svc {
            0 => {
                let path = t.uri.to_file_path().ok();
                Some(cfg.favorites.iter().any(|f| Some(f) == path.as_ref()))
            }
            YT => Some(ytm::Bookmark::holds(&cfg.yt_favorites, t)),
            _ => t.starred,
        };
        let all = |on: bool| songs.iter().all(|t| liked(t) == Some(on));
        for on in [true, false].into_iter().filter(|on| !all(*on)) {
            let label = match (svc, on) {
                (1 | JF, true) => format!("Star on {}", NAMES[svc]),
                (1 | JF, false) => format!("Unstar on {}", NAMES[svc]),
                (YM | 5, true) => "Add to Liked songs".into(),
                (YM | 5, false) => "Remove from Liked songs".into(),
                (6, true) => "Thumbs up".into(),
                (6, false) => "Thumbs down (never play it on this station)".into(),
                (_, true) => "Add to favorites".into(),
                (_, false) => "Remove from favorites".into(),
            };
            let (a, songs) = (self.clone(), songs.to_vec());
            items.push((label, Box::new(move || a.favorite(&songs, svc, on))))
        }
    }
    /// For songs in the playlist, whatever the library shows: like them, or put them in a list
    /// of their own service.
    pub(super) fn keep_items(self: &Rc<Self>, items: &mut Actions, songs: &[Track]) {
        let Some(svc) = songs.first().map(|t| t.service) else {
            return;
        };
        if songs.iter().any(|t| t.service != svc || t.kind != "track") {
            return;
        }
        if svc == SP {
            return self.spotify_items(items, songs, false);
        }
        if matches!(svc, 1 | 2 | 5 | 6 | JF | YM) && !self.services.signed_in(svc) {
            return;
        }
        self.like_items(items, songs, svc);
        if matches!(svc, 1 | 2 | 5 | JF) && self.svc() == svc {
            let a = self.clone();
            let ids: Vec<String> = songs.iter().map(|t| t.id.clone()).collect();
            items.push((
                format!("Add to {} playlist…", NAMES[svc]),
                Box::new(move || a.select_remote("playlists", ids.clone())),
            ));
        }
    }
    fn favorite(self: &Rc<Self>, tracks: &[Track], svc: usize, on: bool) {
        let shown = |name: &str| self.svc() == svc && self.lib.title() == name;
        match svc {
            YT => {
                let mut cfg = self.cfg.borrow_mut();
                for t in tracks {
                    ytm::Bookmark::update(&mut cfg.yt_favorites, t, on)
                }
                drop(cfg);
                if shown("Favorite songs") {
                    self.browse("Favorite songs")
                }
                self.status("Local favorites updated");
            }
            0 => {
                let mut cfg = self.cfg.borrow_mut();
                for path in tracks.iter().filter_map(|t| t.uri.to_file_path().ok()) {
                    cfg.favorites.retain(|p| p != &path);
                    if on {
                        cfg.favorites.push(path)
                    }
                }
                drop(cfg);
                if shown("Favorite songs") {
                    self.browse("Favorite songs")
                }
                self.status("Favorites updated")
            }
            _ => {
                let (done, list) = match (svc, on) {
                    (1 | JF, true) => ("Starred", "Starred songs"),
                    (1 | JF, false) => ("Unstarred", "Starred songs"),
                    (2, true) => ("Added to your top rated songs", "Top rated songs"),
                    (2, false) => ("Removed from your top rated songs", "Top rated songs"),
                    (6, true) => ("Thumbs up: Pandora plays more like it", ""),
                    (6, false) => ("Thumbs down: it won't play again", ""),
                    (5, true) => ("Added to your likes", "Likes"),
                    (5, false) => ("Removed from your likes", "Likes"),
                    (YM, true) => ("Added to Liked songs", "Liked songs"),
                    (YM, false) => ("Removed from Liked songs", "Liked songs"),
                    (_, true) => ("Added to your favorite stations", "Favorite stations"),
                    (_, false) => ("Removed from your favorite stations", "Favorite stations"),
                };
                let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
                let op = if on { "like" } else { "unlike" };
                let (a, s, args) = (self.clone(), self.services.clone(), vec![json!(ids)]);
                let ask = async move { s.dispatch(svc, op, args).await };
                self.services.task(ask, move |res| {
                    if let Err(e) = res {
                        return a.status(&services::explain(&e));
                    }
                    if a.svc() == svc {
                        a.lib.starred(&ids, on);
                        if a.lib.title() == list {
                            a.refresh()
                        }
                    }
                    a.status(done);
                    // As on Pandora itself: a song that gets a thumbs down stops right away.
                    if svc == 6 && !on {
                        a.skip_if_playing(&ids)
                    }
                })
            }
        }
    }
    fn selected_ids(&self) -> Vec<String> {
        self.lib
            .selected()
            .into_iter()
            .filter(|t| t.kind == "track")
            .map(|t| t.id)
            .collect()
    }
    fn select_remote(self: &Rc<Self>, op: &'static str, ids: Vec<String>) {
        let s = self.services.clone();
        let a = self.clone();
        let svc = self.svc();
        self.services.task(
            async move { s.dispatch(svc, op, vec![]).await },
            move |res| {
                if a.svc() != svc {
                    return;
                }
                let rows = match res {
                    Ok(Value::Array(rows)) => rows,
                    Ok(_) => return,
                    Err(e) => {
                        a.status(&services::explain(&e));
                        return;
                    }
                };
                let mut items: Actions = vec![];
                for row in rows {
                    if op == "playlists" && row["own"].as_bool() == Some(false) {
                        continue;
                    }
                    let Some(id) = row["id"].as_str().map(String::from) else {
                        continue;
                    };
                    let name = row["title"]
                        .as_str()
                        .or_else(|| row["name"].as_str())
                        .unwrap_or(&id)
                        .to_string();
                    let app = a.clone();
                    let ids = ids.clone();
                    let done = format!("Added to {name}");
                    items.push((
                        name,
                        Box::new(move || {
                            if app.svc() != svc {
                                return;
                            }
                            if op == "sections" {
                                app.remote("setSection", vec![json!(id)], "Music library", false)
                            } else {
                                app.act(
                                    "addToPlaylist",
                                    vec![json!(id), json!(ids)],
                                    done.clone(),
                                    None,
                                )
                            }
                        }),
                    ));
                }
                if items.is_empty() {
                    a.status("No editable lists available")
                } else {
                    menu(items)
                }
            },
        );
    }
    pub fn files(self: &Rc<Self>, folder: bool) {
        self.choose_files(folder, if folder { Take::Show } else { Take::Play })
    }
    pub(super) fn choose_files(self: &Rc<Self>, folder: bool, how: Take) {
        let d = gtk::FileChooserDialog::new(
            Some("Open music"),
            Some(self.front()),
            if folder {
                gtk::FileChooserAction::SelectFolder
            } else {
                gtk::FileChooserAction::Open
            },
        );
        d.set_select_multiple(!folder);
        d.add_buttons(&[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Open", gtk::ResponseType::Accept),
        ]);
        extras::dress_files(&d);
        if d.run() == gtk::ResponseType::Accept {
            self.take_local(d.filenames(), how)
        }
        d.close()
    }
}
/// The call that opens an item. TuneIn's folders hold more folders: they are browsed.
pub(super) fn open_op(t: &Track) -> &'static str {
    match t.kind.as_str() {
        "album" => "album",
        "artist" => "artist",
        "liked" => "liked",
        _ if t.service == 4 => "browse",
        _ => "playlist",
    }
}
/// The songs of an album, an artist or a playlist.
pub(super) async fn songs_of(
    s: &Services,
    tok: Option<catalog::Token>,
    t: &Track,
) -> Result<Vec<Track>, String> {
    let mut rows = if t.service == YT {
        ytm::songs(&t.id).await.map_err(String::from)?
    } else if t.service == SP {
        spotify::songs(tok, t).await.map_err(String::from)?
    } else {
        let v = s
            .dispatch(t.service, open_op(t), vec![json!(t.id)])
            .await
            .map_err(|e| services::explain(&e))?;
        services::items(t.service, &v)
    };
    rows.retain(|t| t.kind == "track");
    for r in &mut rows {
        if r.cover.is_empty() {
            r.cover = t.cover.clone();
        }
        if r.album.is_empty() && t.kind == "album" {
            r.album = t.title.clone();
        }
    }
    Ok(rows)
}
impl App {
    pub(super) fn show_tabs(
        self: &Rc<Self>,
        labels: Vec<String>,
        active: usize,
        on_click: impl Fn(usize) + 'static,
    ) {
        let l = &self.lib;
        for child in l.tabs.children() {
            l.tabs.remove(&child);
        }
        let cb = Rc::new(on_click);
        for (i, name) in labels.iter().enumerate() {
            let cb = cb.clone();
            let b = button(name, move || cb(i));
            if i == active {
                b.set_widget_name("active");
            }
            l.tabs.pack_start(&b, false, false, 0);
        }
        self.fit_tabs(self.views[3].width_request());
        l.tabs.show_all();
    }
    /// Many long names share the row, in a library this wide.
    pub(super) fn fit_tabs(&self, width: i32) {
        let tabs: Vec<_> = self.lib.tabs.children().into_iter()
            .filter_map(|w| w.downcast::<gtk::Button>().ok())
            .map(|b| (ui::button_width(&b.label().unwrap_or_default()), b))
            .collect();
        let x = if self.library_width >= 880 { 255 } else { 212 };
        let room = width
            .saturating_sub(x)
            .saturating_sub(6 + self.frame_sides().1)
            .saturating_sub(3i32.saturating_mul(i32::try_from(tabs.len()).unwrap_or(i32::MAX)));
        let widths: Vec<i32> = tabs.iter().map(|t| t.0).collect();
        for (wide, (_, b)) in tab_widths(&widths, room).into_iter().zip(&tabs) {
            // (the window would grow to what the name alone would like)
            if let Some(label) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) {
                label.set_max_width_chars(1)
            }
            b.set_size_request(wide, -1)
        }
    }
    /// The kinds of results the service can be searched for.
    fn search_kinds(self: &Rc<Self>) {
        let kinds = items::search_tabs(self.svc());
        if kinds.is_empty() {
            return;
        }
        let now = self.lib.filter.borrow().clone();
        let active = kinds.iter().position(|(k, _)| *k == now).unwrap_or(0);
        let a = self.clone();
        self.show_tabs(
            kinds.iter().map(|(_, label)| label.to_string()).collect(),
            active,
            move |i| a.search(kinds[i].0, false),
        );
    }
    fn svc_discover(self: &Rc<Self>) {
        let svc = self.svc();
        let id = self.lib.request_id();
        self.lib.show_page(vec![], "Discover new music");
        self.lib.nd_shelves.borrow_mut().clear();
        if svc == YM && !self.services.signed_in(YM) {
            self.lib.yandex_discover_message();
            return;
        }
        self.lib
            .count
            .set_text(&format!("Picked for you by {}", NAMES[svc]));
        self.status(&format!("Loading {}…", NAMES[svc]));
        self.load_playlists();
        if matches!(svc, 1 | JF) {
            self.load_nd_account();
        }
        let services = self.services.clone();
        let a = self.clone();
        self.services.task(
            async move { services.discover(svc).await },
            move |result| {
                if !a.lib.is_current(id) || a.svc() != svc {
                    return;
                }
                match result {
                    Ok((Value::Array(list), missing_albums)) => {
                        let note = "This server does not offer all album lists.";
                        let mut parsed: Vec<NdShelf> = list
                            .iter()
                            .filter_map(|s| {
                                let title = s["title"].as_str()?.to_owned();
                                let items = services::items(svc, &s["items"]);
                                let more = s
                                    .pointer("/more/id")
                                    .and_then(Value::as_str)
                                    .map(|id| (id.to_owned(), None));
                                // (SoundCloud's other tabs are asked for when they are looked at)
                                let some = !items.is_empty() || svc == 5 && more.is_some();
                                some.then_some((title, items, more))
                            })
                            .collect();
                        if parsed.is_empty() {
                            let flat = services::items(svc, &Value::Array(list));
                            if !flat.is_empty() {
                                parsed.push(("Discover new music".into(), flat, None));
                            }
                        }
                        if parsed.is_empty() {
                            a.lib.show_page(vec![], "Discover new music");
                            a.status(&popup::tr(a.language(), if missing_albums { note } else { "No items available" }));
                            return;
                        }
                        a.lib.nd_shelves.replace(parsed);
                        a.show_nd_shelf(0);
                        if missing_albums {
                            a.status(&popup::tr(a.language(), note));
                        }
                    }
                    Err(e) => a.status(&popup::tr(a.language(), &services::explain(&e))),
                    _ => a.status("Unable to load Discover."),
                }
            },
        );
    }
    fn show_nd_shelf(self: &Rc<Self>, index: usize) {
        let svc = self.svc();
        let shelves = self.lib.nd_shelves.borrow().clone();
        let Some((_, rows, more_id)) = shelves.get(index).cloned() else {
            return;
        };
        self.lib.nd_shelf_idx.set(index);
        let later = rows.is_empty() && more_id.is_some();
        self.show_cards(
            rows,
            "Discover new music",
            &format!("Picked for you by {}", NAMES[svc]),
        );
        if more_id.is_some() {
            self.lib.next.replace(Some("shelf".into()));
        }
        if shelves.len() > 1 {
            let a = self.clone();
            self.show_tabs(
                shelves.into_iter().map(|(t, _, _)| t).collect(),
                index,
                move |i| a.show_nd_shelf(i),
            );
        }
        if later {
            self.nd_load_more_shelf()
        }
    }
    fn nd_load_more_shelf(self: &Rc<Self>) {
        let svc = self.svc();
        let idx = self.lib.nd_shelf_idx.get();
        let more = self
            .lib
            .nd_shelves
            .borrow()
            .get(idx)
            .and_then(|s| s.2.clone());
        let Some((more_id, next)) = more else { return };
        let before = self.lib.next.take();
        let services = self.services.clone();
        let a = self.clone();
        let id = self.lib.request_id();
        self.status("Loading more…");
        self.services.task(
            async move {
                let args = vec![json!(more_id), Value::Null, json!(next)];
                let res = services.dispatch(svc, "shelfMore", args).await;
                (more_id, res)
            },
            move |(more_id, res)| {
                if !a.lib.is_current(id) || a.svc() != svc {
                    return;
                }
                match res {
                    Ok(v) => {
                        if let Some((_, items, more)) = a.lib.nd_shelves.borrow_mut().get_mut(idx) {
                            let seen: HashSet<String> =
                                items.iter().map(|t| t.id.clone()).collect();
                            let extra = services::items(svc, &v);
                            items.extend(extra.into_iter().filter(|t| !seen.contains(&t.id)));
                            *more = v["next"].as_str().map(|n| (more_id, Some(n.to_owned())));
                        }
                        a.show_nd_shelf(idx);
                    }
                    Err(e) => {
                        a.lib.next.replace(before);
                        a.status(&services::explain(&e));
                    }
                }
            },
        );
    }
    pub(super) fn show_cards(self: &Rc<Self>, rows: Vec<Track>, heading: &str, sub: &str) {
        let l = &self.lib;
        l.request_id();
        l.show(rows.clone(), heading);
        l.cards_mode.set(true);
        l.count.set_text(sub);
        self.status(&format!(
            "{} {}",
            rows.len(),
            if rows.len() == 1 { "item" } else { "items" }
        ));
        self.render_cards_grid(&rows);
    }
    pub(super) fn show_cards_page(self: &Rc<Self>, rows: Vec<Track>, name: &'static str, sub: &str) {
        self.show_cards(rows, name, sub);
        self.lib.label_page(name);
    }
    fn render_cards_grid(self: &Rc<Self>, rows: &[Track]) {
        let l = &self.lib;
        let key = |t: &Track| {
            let kept = t.kind == "shared"; // (these can get another picture)
            let picture = if kept {
                (&*t.cover, t.uri.as_str())
            } else {
                ("", "")
            };
            format!("{} {} {} {picture:?}", t.service, t.id, t.title)
        };
        // More of the same page: leave the cards that are there where they are.
        let there = l.cards.borrow().len();
        let same = there <= rows.len()
            && l.cards
                .borrow()
                .iter()
                .zip(rows)
                .all(|((k, _), t)| *k == key(t));
        let there = if same { there } else { 0 };
        if there == 0 {
            for child in l.grid.children() {
                l.grid.remove(&child);
            }
            l.cards.borrow_mut().clear();
        }
        for (i, t) in rows.iter().enumerate().skip(there) {
            let a = self.clone();
            let b = gtk::Button::new();
            b.connect_clicked(move |_| {
                a.lib.table.select(i);
                a.use_rows(false)
            });
            let a = self.clone();
            b.connect_button_press_event(move |_, e| {
                if e.button() == 3 {
                    a.lib.table.select(i);
                    a.more();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
            b.set_widget_name("card");
            b.set_tooltip_text(Some(&t.label()));
            let box_ = gtk::Box::new(gtk::Orientation::Vertical, 3);
            let art = gtk::Image::new();
            art.set_size_request(142, 142);
            box_.add(&art);
            let sub_text = if !t.artist.is_empty() {
                &t.artist
            } else {
                &t.album
            };
            for (value, name) in [(&t.title, "card-title"), (sub_text, "card-sub")] {
                let lb = label();
                lb.set_widget_name(name);
                lb.set_size_request(142, 16);
                lb.set_text(value);
                box_.add(&lb);
            }
            b.add(&box_);
            l.grid.insert(&b, -1);
            l.cards.borrow_mut().push((key(t), art.downgrade()));
        }
        l.grid.show_all();
        l.pages.set_visible_child_name("covers");
        let mut todo = vec![];
        for ((_, art), t) in l.cards.borrow().iter().zip(rows) {
            let Some(pic) = art.upgrade().filter(|p| p.pixbuf().is_none()) else {
                continue;
            };
            if let Some(rgb) = self.services.small_now(t, 142) {
                pic.set_from_pixbuf(Some(&skin::small_pixbuf(&rgb, 142)));
            } else if services::has_picture(t) {
                todo.push((art.clone(), t.clone()));
            } else if t.kind == "shared" {
                pic.set_from_pixbuf(kept::tile(t.service, 142).as_ref())
            }
        }
        todo.reverse();
        l.card_covers.replace(todo);
        self.load_card_covers();
    }
    fn yt_tabs(self: &Rc<Self>, labels: Vec<String>, active: usize, discover: bool) {
        let a = self.clone();
        self.show_tabs(labels, active, move |i| {
            if discover {
                a.show_shelf(i)
            } else {
                let q = a.lib.query.text().to_string();
                a.yt_find(q, i, false)
            }
        });
    }
    fn yt_discover(self: &Rc<Self>) {
        let id = self.lib.request_id();
        self.lib.show_page(vec![], "Discover new music");
        self.status("Loading YouTube Music…");
        self.lib.shelves.borrow_mut().clear();
        let a = self.clone();
        self.services.task(ytm::discover(), move |result| {
            if !a.lib.is_current(id) || a.svc() != YT {
                return;
            }
            match result {
                Ok(list) => {
                    a.lib.shelves.replace(list);
                    a.show_shelf(0);
                }
                Err(e) => a.status(e),
            }
        });
    }
    fn show_shelf(self: &Rc<Self>, index: usize) {
        let shelves = self.lib.shelves.borrow().clone();
        let Some((_, rows)) = shelves.get(index) else {
            return;
        };
        self.show_cards(rows.clone(), "Discover new music", "YouTube Music");
        self.yt_tabs(shelves.iter().map(|s| s.0.clone()).collect(), index, true);
    }
    fn load_card_covers(self: &Rc<Self>) {
        let l = &self.lib;
        let generation = l.generation.get();
        // Keep the waiting covers for when the grid maps again.
        while l.grid.is_mapped() && l.pending_card_covers.get() < AT_ONCE {
            let Some((image, t)) = l.card_covers.borrow_mut().pop() else {
                break;
            };
            l.pending_card_covers.set(l.pending_card_covers.get() + 1);
            let (weak, service) = (Rc::downgrade(self), self.services.clone());
            self.services.task(async move { service.small(&t, 142).await }, move |rgb| {
                let Some(app) = weak.upgrade() else { return };
                let l = &app.lib;
                l.pending_card_covers.set(l.pending_card_covers.get() - 1);
                if generation == l.generation.get() {
                    if let (Some(pic), Some(rgb)) = (image.upgrade(), rgb) {
                        pic.set_from_pixbuf(Some(&skin::small_pixbuf(&rgb, 142)));
                    }
                }
                app.load_card_covers();
            });
        }
    }
    fn yt_find(self: &Rc<Self>, q: String, filter: usize, append: bool) {
        let l = &self.lib;
        let id = l.request_id();
        let heading = format!("Search: {q}");
        let next = if append {
            l.next.take()
        } else {
            l.show(vec![], &heading);
            None
        };
        let before = next.clone();
        l.filter.replace(filter.to_string());
        self.yt_tabs(
            ytm::FILTERS.iter().map(|(s, _)| s.to_string()).collect(),
            filter,
            false,
        );
        self.status("Searching YouTube Music…");
        let asked = searchcmd::Search::parse(&q);
        let q = asked.words();
        for child in l.side.children() {
            if let Ok(b) = child.downcast::<gtk::Button>() {
                if b.label().as_deref() == Some("Search YouTube Music") {
                    self.mark_active(&b);
                }
            }
        }
        let a = self.clone();
        self.services
            .task(ytm::search(q, filter, next), move |result| {
                if !a.lib.is_current(id) || a.svc() != YT {
                    return;
                }
                match result {
                    Ok((rows, next)) => {
                        // (playlists have no artist or year to check)
                        let (mut rows, unused) = if filter == 5 {
                            (rows, false)
                        } else {
                            asked.keep(rows)
                        };
                        if append {
                            let mut old = a.lib.rows.take();
                            old.append(&mut rows);
                            rows = old;
                        }
                        let count = rows.len();
                        if append {
                            a.lib.show_longer(rows, &heading);
                        } else {
                            a.lib.show(rows, &heading);
                        }
                        a.lib.next.replace(next);
                        a.lib.count.set_text("YouTube Music");
                        a.yt_tabs(
                            ytm::FILTERS.iter().map(|(s, _)| s.to_string()).collect(),
                            filter,
                            false,
                        );
                        if unused {
                            a.status(searchcmd::NOTE)
                        } else {
                            a.status(&format!("{count} items"))
                        }
                    }
                    Err(e) => {
                        if append {
                            a.lib.next.replace(before);
                        }
                        a.status(e)
                    }
                }
            });
    }
    fn yt_open(self: &Rc<Self>, item: Track, next: Option<String>) {
        let id = self.lib.request_id();
        let (append, before) = (next.is_some(), next.clone());
        if append {
            self.lib.next.take();
        } else {
            self.lib.show(vec![], &item.title);
        }
        self.status("Loading…");
        let (a, ask) = (self.clone(), item.id.clone());
        self.services.task(
            async move { ytm::open(&ask, next.as_deref()).await },
            move |r| {
                if !a.lib.is_current(id) {
                    return;
                }
                match r {
                    Ok(list) => {
                        let mut rows = if append { a.lib.rows.take() } else { vec![] };
                        rows.extend(list.rows.into_iter().map(|mut row| {
                            if row.cover.is_empty() {
                                row.cover = item.cover.clone();
                            }
                            if item.kind == "album" && row.album.is_empty() {
                                row.album = item.title.clone();
                            }
                            row
                        }));
                        // (the next pages don't say whose list it is, the first one does)
                        let first = rows.first().is_some_and(|t| t.spot.is_some());
                        if !(first && item.kind == "playlist") {
                            rows.iter_mut().for_each(|t| t.spot = None)
                        }
                        reorder::no_twins(&mut rows);
                        if append {
                            a.lib.show_longer(rows, &item.title)
                        } else {
                            a.lib.show(rows, &item.title)
                        }
                        a.lib.came_from(&item, list.next)
                    }
                    Err(e) => {
                        a.lib.next.replace(before);
                        a.status(&popup::tr(a.language(), e))
                    }
                }
            },
        );
    }
    fn search_help(self: &Rc<Self>) {
        let mut entries: Actions = vec![];
        for (label, term) in [
            ("Only this artist", "artist:\"Nas\""),
            ("Only this album", "album:\"Illmatic\""),
            ("Only this song title", "track:\"One Love\""),
            ("A year", "year:1994"),
            ("Some years", "year:1990-1999"),
        ] {
            let a = self.clone();
            entries.push((
                format!("{label}: {term}"),
                Box::new(move || {
                    a.lib.query.set_text(term);
                    a.lib.query.grab_focus();
                    a.lib.query.select_region(0, -1);
                }),
            ));
        }
        menu(entries)
    }
}
