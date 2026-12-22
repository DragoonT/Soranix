//! Mixed playlists: lists of Soranix's own, with songs of every service. And what there is to
//! know about one song.
use super::*;

/// The op of a list that is one of these playlists (see `Library::source_of`).
pub(super) const MIX: &str = "mix";

/// A name nobody uses yet: "Party", then "Party (2)".
pub(super) fn free_name(taken: &[MixedPlaylist], name: &str) -> String {
    let free = |n: &str| taken.iter().all(|m| m.name != n);
    if free(name) {
        return name.into();
    }
    (2..)
        .map(|i| format!("{name} ({i})"))
        .find(|n| free(n))
        .unwrap()
}
/// (Files have no id of their own.)
fn same(s: &SavedTrack, t: &Track) -> bool {
    s.service == t.service && s.id == t.id && (t.service != 0 || s.uri == t.uri.as_str())
}
/// Move one song up (-1) or down (1) in a list. The place it has now, if it moved.
fn shift(songs: &mut [SavedTrack], at: usize, by: isize) -> Option<usize> {
    let to = at.checked_add_signed(by).filter(|to| *to < songs.len())?;
    songs.swap(at, to);
    Some(to)
}
impl App {
    fn change_mix<T>(&self, name: &str, f: impl FnOnce(&mut MixedPlaylist) -> T) -> Option<T> {
        let done = {
            let mut cfg = self.cfg.borrow_mut();
            cfg.mixed_playlists
                .iter_mut()
                .find(|m| m.name == name)
                .map(f)
        };
        self.save();
        done
    }
    pub(super) fn add_to_mix(&self, name: &str, songs: &[Track]) {
        self.change_mix(name, |m| {
            m.tracks.extend(songs.iter().map(SavedTrack::from_track))
        });
    }
    /// Keeps songs under a new name, and gives the name it got.
    pub(super) fn new_mix(self: &Rc<Self>, name: &str, songs: &[Track]) -> String {
        let name = {
            let mut cfg = self.cfg.borrow_mut();
            let name = free_name(&cfg.mixed_playlists, name);
            cfg.mixed_playlists.push(MixedPlaylist {
                name: name.clone(),
                tracks: songs.iter().map(SavedTrack::from_track).collect(),
            });
            name
        };
        self.save();
        self.mixes_changed();
        name
    }
    /// The side bar again, after a mixed playlist came, went or got another name.
    fn mixes_changed(self: &Rc<Self>) {
        match self.svc() {
            SP => self.render_sp_sidebar(),
            _ => self.pack_mixed_playlists(),
        }
    }
    /// Asks for a name and keeps songs under it; the name it got.
    pub(super) fn ask_mix(self: &Rc<Self>, songs: &[Track]) -> Option<String> {
        let v = self.prompt("New list", &["Playlist name"], false)?;
        let name = v[0].as_str().unwrap_or("").trim();
        (!name.is_empty()).then(|| self.new_mix(name, songs))
    }
    /// Moves a song of a list up (-1) or down (1), or takes it out. Its new place.
    pub(super) fn change_song(
        self: &Rc<Self>,
        name: &str,
        row: usize,
        by: Option<isize>,
    ) -> Option<usize> {
        let to = self.change_mix(name, |m| match by {
            _ if row >= m.tracks.len() => None,
            Some(by) => shift(&mut m.tracks, row, by),
            None => {
                m.tracks.remove(row);
                m.tracks.len().checked_sub(1).map(|last| row.min(last))
            }
        });
        if self.lib.open_mix().as_deref() == Some(name) {
            self.open_mixed_playlist(name)
        }
        to.flatten()
    }
    /// The new name, when it got one.
    pub(super) fn rename_mix(self: &Rc<Self>, name: &str) -> Option<String> {
        let title = format!("Rename {name}");
        let v = self.prompt_with_values(&title, &["New name"], false, &[name])?;
        let new = v[0].as_str().unwrap_or("").trim().to_owned();
        if new.is_empty() || new == name {
            return None;
        }
        let new = free_name(&self.cfg.borrow().mixed_playlists, &new);
        self.change_mix(name, |m| m.name.clone_from(&new));
        self.mixes_changed();
        if self.lib.open_mix().as_deref() == Some(name) {
            self.open_mixed_playlist(&new)
        }
        self.status(&format!("Renamed to {new}"));
        Some(new)
    }
    pub(super) fn delete_mix(self: &Rc<Self>, name: &str) {
        if !self.confirm(&format!(
            "Delete the mixed playlist \"{name}\"? This can't be undone."
        )) {
            return;
        }
        self.cfg
            .borrow_mut()
            .mixed_playlists
            .retain(|m| m.name != name);
        self.save();
        self.mixes_changed();
        self.status(&format!("Deleted {name}"))
    }
    /// The menu of a mixed playlist in the side bar.
    pub(super) fn mix_menu(self: &Rc<Self>, name: &str) {
        let mut items: Actions = vec![];
        let (a, n) = (self.clone(), name.to_owned());
        items.push(("Open".into(), Box::new(move || a.open_mixed_playlist(&n))));
        for (k, label) in ["Play", "Add to queue", "Add to Soranix playlist"]
            .iter()
            .enumerate()
        {
            let (a, n) = (self.clone(), name.to_owned());
            items.push((
                label.to_string(),
                Box::new(move || {
                    let songs = a.mix_songs(&n);
                    match (songs.is_empty(), k) {
                        (true, _) => a.status("This playlist is empty"),
                        (_, 0) => a.play_apart(songs, Some(0)),
                        (_, 1) => a.queue_tracks(songs),
                        _ => a.add_to_list(songs),
                    }
                }),
            ));
        }
        self.mix_edits(&mut items, name);
        menu(items)
    }
    fn mix_edits(self: &Rc<Self>, items: &mut Actions, name: &str) {
        let (a, n) = (self.clone(), name.to_owned());
        items.push((
            "Rename…".into(),
            Box::new(move || {
                a.rename_mix(&n);
            }),
        ));
        let (a, n) = (self.clone(), name.to_owned());
        items.push(("Delete…".into(), Box::new(move || a.delete_mix(&n))));
    }
    pub(super) fn mix_songs(&self, name: &str) -> Vec<Track> {
        let cfg = self.cfg.borrow();
        cfg.mixed_playlists
            .iter()
            .find(|m| m.name == name)
            .map(|m| m.tracks.iter().filter_map(SavedTrack::to_track).collect())
            .unwrap_or_default()
    }
    pub(super) fn open_mixed_playlist(self: &Rc<Self>, name: &str) {
        let rows = self.mix_songs(name);
        self.lib.request_id();
        let count = rows.len();
        self.lib.show(rows, name);
        self.lib.count.set_text("Mixed playlist");
        self.lib.is_mix(name);
        self.status(&match count {
            0 => "Empty. Right-click any song, then Add to mixed playlist.".into(),
            1 => "1 item".into(),
            n => format!("{n} items"),
        });
    }
    /// What can be done with the songs picked in the mixed playlist that is open.
    pub(super) fn mix_items(self: &Rc<Self>, items: &mut Actions, songs: &[Track]) {
        let Some(name) = self.lib.open_mix() else {
            return;
        };
        if !songs.is_empty() {
            let (a, n, gone) = (self.clone(), name.clone(), songs.to_vec());
            items.push((
                "Remove from this playlist".into(),
                Box::new(move || {
                    a.change_mix(&n, |m| {
                        m.tracks.retain(|s| !gone.iter().any(|t| same(s, t)))
                    });
                    a.open_mixed_playlist(&n)
                }),
            ));
        }
        if let [one] = songs {
            // (the same song can be in it twice: the picked row is the one that moves)
            let row = self.lib.table.selected().first().copied().unwrap_or(0);
            for (label, by) in [("Move up", -1), ("Move down", 1)] {
                let (a, n, t) = (self.clone(), name.clone(), one.clone());
                items.push((
                    label.into(),
                    Box::new(move || {
                        let place = a.change_mix(&n, |m| {
                            let here = m.tracks.get(row).filter(|s| same(s, &t));
                            let first = || m.tracks.iter().position(|s| same(s, &t));
                            let at = here.map(|_| row).or_else(first)?;
                            shift(&mut m.tracks, at, by)
                        });
                        if let Some(row) = place.flatten() {
                            a.open_mixed_playlist(&n);
                            a.lib.table.select(row)
                        }
                    }),
                ));
            }
        }
        self.mix_edits(items, &name)
    }
    /// "Song info": what the player knows about a song, without asking anybody.
    pub(super) fn song_info(self: &Rc<Self>, t: &Track) {
        const COVER: i32 = 142;
        let mut lines = vec![t.title.clone()];
        if !t.artist.is_empty() {
            lines.push(t.artist.clone())
        }
        lines.push(String::new());
        let mut row = |name: &str, value: String| {
            if !value.is_empty() && value != "0" {
                lines.push(format!("{name}: {value}"))
            }
        };
        row("Album", t.album.clone());
        let file = t.uri.to_file_path().ok().filter(|_| t.service == 0);
        let tags = file
            .as_ref()
            .and_then(|f| soranix_core::local_tags::read_tags(f, false).ok());
        if let Some(tags) = &tags {
            if tags.album_artist != t.artist {
                row("Album artist", tags.album_artist.clone())
            }
            row("Year", tags.year.to_string());
            let disc = match tags.disc {
                0 | 1 => String::new(),
                n => format!("  (disc {n})"),
            };
            if tags.track > 0 {
                row("Track", format!("{}{disc}", tags.track))
            }
        }
        row("Length", duration(t.dur));
        if let Some(tags) = &tags {
            let mut sound = vec![tags.fmt.to_uppercase()];
            if tags.kbps > 0 {
                sound.push(format!("{} kbps", tags.kbps))
            }
            if tags.khz > 0 {
                // (Hz in some files, kHz in others)
                let khz = tags.khz as f64 / if tags.khz > 1000 { 1000. } else { 1. };
                sound.push(format!("{khz} kHz"))
            }
            row("Format", sound.join(", "));
        }
        row("Service", NAMES[t.service].to_string());
        let link = controls::page_of(t);
        row("Link", link.clone().unwrap_or_default());
        let free = t.service == SP && (self.spotify_is_free_mode() || !self.spotify_connected());
        if free {
            row("Sound", "YouTube Music".into())
        }
        if let Some(f) = &file {
            row("File", f.display().to_string())
        }
        let d = gtk::MessageDialog::new(
            Some(&self.windows[0]),
            gtk::DialogFlags::MODAL,
            gtk::MessageType::Info,
            gtk::ButtonsType::None,
            &lines.join("\n"),
        );
        d.set_title("Song info");
        if let Some(label) = d.message_area().downcast_ref::<gtk::Container>() {
            for w in label.children() {
                if let Some(l) = w.downcast_ref::<gtk::Label>() {
                    l.set_selectable(true)
                }
            }
        }
        if let Some(row) = d.message_area().parent().and_downcast::<gtk::Box>() {
            // The song's cover, in place of the "i".
            for w in row.children() {
                w.set_visible(!w.is::<gtk::Image>())
            }
            let cover = gtk::Image::new();
            cover.set_valign(gtk::Align::Start);
            row.pack_start(&cover, false, false, 0);
            row.reorder_child(&cover, 0);
            let (s, t, cover) = (self.services.clone(), t.clone(), cover.downgrade());
            let read = async move { s.small(&t, COVER as u32).await };
            self.services.task(read, move |rgb| {
                if let (Some(pic), Some(rgb)) = (cover.upgrade(), rgb) {
                    pic.set_from_pixbuf(Some(&skin::small_pixbuf(&rgb, COVER)));
                    pic.show()
                }
            });
        }
        use gtk::ResponseType::{Close, Other};
        if free {
            d.add_button("Wrong song? Pick another", Other(1));
        }
        if file.is_some() {
            d.add_button("Show in folder", Other(2));
        }
        if link.is_some() {
            d.add_button("Copy link", Other(3));
        }
        d.add_button("Close", Close);
        d.set_default_response(Close);
        extras::dress(&d);
        let answer = d.run();
        d.hide();
        d.close();
        match (answer, file, link) {
            (Other(1), ..) => self.pick_match(t),
            (Other(2), Some(f), _) => self.show_in_folder(&f),
            (Other(3), _, Some(l)) => {
                controls::copy(&l);
                self.flash("LINK COPIED", 1500)
            }
            _ => {}
        }
    }
}
#[test]
fn names_and_places() {
    let song = |id: &str| {
        SavedTrack::from_track(&Track {
            id: id.into(),
            ..Track::empty()
        })
    };
    let list = |name: &str| MixedPlaylist {
        name: name.into(),
        tracks: vec![song("a"), song("b"), song("c")],
    };
    let taken = [list("Party"), list("Party (2)")];
    assert_eq!(free_name(&taken, "Party"), "Party (3)");
    assert_eq!(free_name(&taken, "Calm"), "Calm");
    let mut m = list("x");
    assert_eq!(shift(&mut m.tracks, 0, -1), None);
    assert_eq!(shift(&mut m.tracks, 0, 1), Some(1));
    assert_eq!(shift(&mut m.tracks, 2, 1), None);
    let ids: Vec<_> = m.tracks.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["b", "a", "c"]);
}
