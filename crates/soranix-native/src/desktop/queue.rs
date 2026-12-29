use rand::seq::SliceRandom;
use std::path::Path;
use url::Url;

#[derive(Clone, Debug)]
pub struct Track {
    pub service: usize,
    pub id: String,
    /// A single-video link asks for this recording even when there is a matching song.
    pub exact_video: bool,
    pub kind: String,
    pub artist: String,
    /// Each one with its Spotify id, when there are several.
    pub artists: Vec<(String, String)>,
    pub album: String,
    pub dur: u64,
    pub title: String,
    pub cover: String,
    /// A small version of the cover for list rows, when the service has one.
    pub thumb: String,
    /// The Pandora station a song came from: its next songs are asked for with this.
    pub station: String,
    pub uri: Url,
    /// Liked, starred or a favorite there, when the service said.
    pub starred: Option<bool>,
    /// The page on the service's site, when it gave one.
    pub link: String,
    /// What a music file says about its place in an album.
    pub file: Option<std::sync::Arc<super::local::Facts>>,
    /// Its place in the user's own playlist it was opened from.
    pub spot: Option<super::reorder::Spot>,
    /// When this entry was added to the open list, if the service supplied it.
    pub added: Option<i64>,
    /// A playlist that the signed-in user made, when the service said so.
    pub mine: bool,
}

impl Track {
    pub fn empty() -> Self {
        Self {
            service: 0,
            id: String::new(),
            exact_video: false,
            kind: "track".into(),
            artist: String::new(),
            artists: vec![],
            album: String::new(),
            dur: 0,
            title: String::new(),
            cover: String::new(),
            thumb: String::new(),
            station: String::new(),
            uri: Url::parse("about:blank").unwrap(),
            starred: None,
            link: String::new(),
            file: None,
            spot: None,
            added: None,
            mine: false,
        }
    }
    /// All artists of a Spotify song that has several, each with its id. A song that was kept by
    /// an older Soranix has names only.
    pub fn singers(&self) -> Vec<(String, String)> {
        if self.service != super::SP || self.kind != "track" || self.episode() {
            return vec![];
        }
        if !self.artists.is_empty() {
            return self.artists.clone();
        }
        let names: Vec<_> = self.artist.split(", ").map(str::trim).filter(|n| !n.is_empty()).collect();
        let several = names.len() > 1;
        names.into_iter().filter(|_| several).map(|n| (String::new(), n.into())).collect()
    }
    /// An episode of a Spotify podcast.
    pub fn episode(&self) -> bool {
        self.service == super::SP && self.uri.path().starts_with("/episode/")
    }
    /// A radio station: it has no end.
    pub fn live(&self) -> bool {
        match self.service {
            3 => true,
            4 => self.id.starts_with('s'),
            0 => self.kind == "track" && self.dur == 0 && self.uri.scheme().starts_with("http"),
            _ => false,
        }
    }
    pub fn key(&self) -> Option<String> {
        if self.service != 0 {
            Some(format!("{}:{}", self.service, self.id))
        } else if self.uri.scheme() == "file" {
            Some(self.uri.to_string())
        } else {
            None
        }
    }
    pub fn label(&self) -> String {
        if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} – {}", self.artist, self.title)
        }
    }
    pub fn file(path: &Path) -> Option<Self> {
        let title = path.file_name()?.to_string_lossy().into_owned();
        Some(Self {
            title,
            uri: Url::from_file_path(path).ok()?,
            ..Self::empty()
        })
    }
    pub fn stream(input: &str) -> Option<Self> {
        let uri = Url::parse(input.trim()).ok()?;
        if !matches!(uri.scheme(), "https" | "http")
            || !uri.username().is_empty()
            || uri.password().is_some()
        {
            return None;
        }
        Some(Self {
            title: uri.host_str()?.into(),
            uri,
            ..Self::empty()
        })
    }
}

/// A number no list had before: two lists are never taken for the same one.
fn fresh() -> u64 {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
#[derive(Default)]
pub struct Queue {
    pub tracks: Vec<Track>,
    order: Vec<usize>,
    cursor: usize,
    /// The song that plays was taken out of the list: it plays on, and `cursor` is
    /// already at the song that comes after it.
    detached: Option<Track>,
    /// Songs added to the queue that wait right after the cursor.
    queued: usize,
    /// Changes with the list, so it is only written to disk when it differs.
    pub version: u64,
    /// Changes when a new list takes the place of the old one.
    stamp: u64,
    pub repeat: bool,
    pub one: bool,
    pub shuffle: bool,
}
impl Queue {
    /// A list with these songs that is played the way `like` is: shuffled, repeated or neither.
    pub fn beside(like: &Queue, tracks: Vec<Track>) -> Self {
        let mut q = Queue {
            repeat: like.repeat,
            one: like.one,
            shuffle: like.shuffle,
            ..Default::default()
        };
        q.replace(tracks);
        q
    }
    /// Shuffle and repeat as they are set by now.
    pub fn like(&mut self, other: &Queue) {
        self.repeat = other.repeat;
        self.one = other.one;
        if self.shuffle != other.shuffle {
            self.toggle_shuffle()
        }
    }
    pub fn index(&self) -> Option<usize> {
        if self.detached.is_some() {
            return None;
        }
        self.order.get(self.cursor).copied()
    }
    pub fn current(&self) -> Option<&Track> {
        self.detached
            .as_ref()
            .or_else(|| self.tracks.get(*self.order.get(self.cursor)?))
    }
    pub fn duration(&self) -> u64 {
        self.tracks.iter().map(|t| t.dur).fold(0, u64::saturating_add)
    }
    pub fn touch(&mut self) {
        self.version = fresh();
    }
    pub fn current_mut(&mut self) -> Option<&mut Track> {
        self.version = fresh();
        match self.detached {
            Some(ref mut t) => Some(t),
            None => self.tracks.get_mut(*self.order.get(self.cursor)?),
        }
    }
    /// Let go of a removed song that is not playing.
    pub fn settle(&mut self) {
        if self.detached.take().is_some() {
            self.queued = self.queued.saturating_sub(1);
        }
        if self.cursor >= self.order.len() {
            self.cursor = 0
        }
    }
    /// This song plays, and the list goes on where it stands once it is over.
    pub fn hold(&mut self, now: Track) {
        self.detached = Some(now)
    }
    /// The row to come back to at the next start.
    pub fn place(&self) -> Option<usize> {
        self.order.get(self.cursor).copied()
    }
    pub fn stamp(&self) -> u64 {
        self.stamp
    }
    pub fn replace(&mut self, tracks: Vec<Track>) {
        self.version = fresh();
        self.stamp = fresh();
        self.detached = None;
        self.queued = 0;
        self.tracks = tracks;
        self.order = (0..self.tracks.len()).collect();
        self.cursor = 0;
        if self.shuffle {
            self.order.shuffle(&mut rand::thread_rng());
        }
    }
    pub fn append(&mut self, tracks: Vec<Track>) {
        self.version = fresh();
        let start = self.tracks.len();
        self.tracks.extend(tracks);
        self.order.extend(start..self.tracks.len());
        if self.shuffle {
            self.order[start..].shuffle(&mut rand::thread_rng());
        }
    }
    /// "Add to queue": after the current song and whatever was queued before.
    pub fn play_next(&mut self, tracks: Vec<Track>) {
        self.insert_queued(tracks, self.queued);
    }
    /// Put songs immediately after the current song, ahead of anything already queued.
    pub fn queue_first(&mut self, tracks: Vec<Track>) -> bool {
        if tracks.is_empty() || self.current().is_none() {
            return false;
        }
        self.insert_queued(tracks, 0);
        true
    }
    fn insert_queued(&mut self, tracks: Vec<Track>, after: usize) {
        let n = tracks.len();
        if self.order.is_empty() && self.detached.is_none() {
            self.append(tracks);
            return;
        }
        self.version = fresh();
        let lead = usize::from(self.detached.is_none());
        let row = (self
            .order
            .get(self.cursor)
            .copied()
            .unwrap_or(self.tracks.len())
            + lead
            + after)
            .min(self.tracks.len());
        let at = (self.cursor + lead + after).min(self.order.len());
        self.tracks.splice(row..row, tracks);
        for i in &mut self.order {
            if *i >= row {
                *i += n
            }
        }
        self.order.splice(at..at, row..row + n);
        self.queued += n;
    }
    /// Puts `rows` in the place of the current song and the ones right after it that are `old`.
    /// Songs that are in the list already are left out; false when nothing is new.
    pub fn renew(&mut self, mut rows: Vec<Track>, old: impl Fn(&Track) -> bool) -> bool {
        let Some(at) = self.index() else {
            return false;
        };
        {
            let have: std::collections::HashSet<&str> =
                self.tracks.iter().map(|t| t.id.as_str()).collect();
            rows.retain(|r| !have.contains(r.id.as_str()));
        }
        if rows.is_empty() {
            return false;
        }
        let gone = self.tracks[at..].iter().take_while(|t| old(t)).count();
        let gone = at..at + gone.max(1);
        let n = rows.len();
        self.version = fresh();
        self.queued = 0;
        self.tracks.splice(gone.clone(), rows);
        let moved = |list: &[usize]| -> Vec<usize> {
            let stay = list.iter().copied().filter(|i| !gone.contains(i));
            stay.map(|i| if i < at { i } else { i + n - gone.len() })
                .collect()
        };
        let mut order = moved(&self.order[..self.cursor]);
        let after = moved(&self.order[self.cursor..]);
        self.cursor = order.len();
        order.extend(at..at + n);
        order.extend(after);
        self.order = order;
        true
    }
    /// How many of the songs that come next were added to the queue.
    pub fn queued(&self) -> usize {
        self.queued.min(self.upcoming().len())
    }
    /// Take those out again.
    pub fn clear_queued(&mut self) -> usize {
        let next = self.upcoming()[..self.queued()].to_vec();
        self.remove(&next);
        next.len()
    }
    /// Move a song that comes next: `from` and `to` count from the one after the current song.
    pub fn move_next(&mut self, from: usize, to: usize) {
        let cursor = self.cursor;
        let first = cursor + usize::from(self.detached.is_none());
        let n = self.order.len().saturating_sub(first);
        if from >= n || to >= n || from == to {
            return;
        }
        let queued = self.queued();
        if self.shuffle {
            self.version = fresh();
            let row = self.order.remove(first + from);
            self.order.insert(first + to, row);
        } else {
            let (row, spot) = (self.order[first + from], self.order[first + to]);
            self.move_rows(&[row], if to > from { spot + 1 } else { spot });
            // While a removed song plays, the first upcoming slot can now hold a different song.
            self.cursor = cursor;
        }
        // Keep the leading run of added songs, just as a Playlist reorder does.
        self.queued = match (from < queued, to < queued) {
            (true, false) => queued - 1,
            (false, true) => to,
            _ => queued,
        };
    }
    pub fn upcoming(&self) -> &[usize] {
        let from = self.cursor + usize::from(self.detached.is_none());
        self.order.get(from..).unwrap_or_default()
    }
    /// The song `advance(false, true)` goes to.
    pub fn follows(&self) -> Option<&Track> {
        if self.one && self.current().is_some() {
            return self.current();
        }
        let n = self.order.len();
        let next = self.cursor + usize::from(self.detached.is_none());
        if n == 0 || (next >= n && !self.repeat) {
            return None;
        }
        self.tracks.get(self.order[next % n])
    }
    /// Whether another song follows this one, also when that one plays over and over.
    pub fn goes_on(&self) -> bool {
        // A detached song is outside the list, so even a sole row is a different song.
        let current_in_list = usize::from(self.detached.is_none());
        !self.upcoming().is_empty() || self.repeat && self.order.len() > current_in_list
    }
    /// Move past a song that failed to play, unless no other song remains.
    pub fn skip_broken(&mut self) -> bool {
        self.goes_on() && self.advance(false, false)
    }
    /// The user picks a song. With shuffle on, a new pass over the whole list starts there:
    /// jumping inside the old order would leave out every song before it.
    pub fn select(&mut self, row: usize) {
        if row >= self.tracks.len() {
            return;
        }
        if self.shuffle {
            self.detached = None;
            self.queued = 0;
            self.order.retain(|&i| i != row);
            self.order.shuffle(&mut rand::thread_rng());
            self.order.insert(0, row);
            self.cursor = 0;
        } else {
            self.jump(row);
            self.queued = 0;
        }
    }
    /// Move to a song without changing what follows it.
    pub fn jump(&mut self, row: usize) {
        if let Some(pos) = self.order.iter().position(|&i| i == row) {
            // Only the queued songs at or before the destination are consumed.
            let first = self.cursor + usize::from(self.detached.is_none());
            self.queued = if pos >= self.cursor {
                (first + self.queued()).saturating_sub(pos + 1)
            } else {
                0
            };
            self.detached = None;
            self.cursor = pos
        }
    }
    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        self.queued = 0;
        let index = self.order.get(self.cursor).copied();
        if self.shuffle {
            if index.is_some() {
                self.order.swap(0, self.cursor);
                self.order[1..].shuffle(&mut rand::thread_rng());
                self.cursor = 0;
            } else {
                self.order.shuffle(&mut rand::thread_rng());
            }
        } else {
            self.order.sort_unstable();
            self.cursor = index.unwrap_or(self.order.len());
        }
    }
    /// Rebuild the list from `rows` (old positions, each at most once): sorting, moving and
    /// removing. The current song stays current, and a removed one plays to its end.
    pub fn arrange(&mut self, rows: &[usize]) {
        self.version = fresh();
        let queued = self.upcoming()[..self.queued()].to_vec();
        let current = self.order.get(self.cursor).copied();
        let n = self.tracks.len();
        let mut to = vec![None; n];
        let mut clean = Vec::with_capacity(rows.len().min(n));
        for &old in rows {
            if old < n && to[old].is_none() {
                to[old] = Some(clean.len());
                clean.push(old);
            }
        }
        if let Some(cur) = current.filter(|&c| to[c].is_none()) {
            if self.detached.is_none() {
                self.detached = Some(self.tracks[cur].clone())
            }
        }
        // The song to stand on: the current one, or the first later one that is still here.
        let stand = self
            .order
            .get(self.cursor..)
            .unwrap_or_default()
            .iter()
            .find_map(|&i| to[i]);
        let mut old: Vec<Option<Track>> = std::mem::take(&mut self.tracks)
            .into_iter()
            .map(Some)
            .collect();
        self.tracks = clean.iter().filter_map(|&i| old[i].take()).collect();
        self.order = if self.shuffle {
            self.order.iter().filter_map(|&i| to[i]).collect()
        } else {
            (0..self.tracks.len()).collect()
        };
        self.cursor = stand
            .and_then(|s| self.order.iter().position(|&i| i == s))
            .unwrap_or(self.order.len());
        // The added songs that still come right after it.
        let mut is_queued = vec![false; self.tracks.len()];
        for &i in &queued {
            if let Some(new) = to[i] {
                is_queued[new] = true;
            }
        }
        self.queued = self.upcoming().iter().take_while(|&&i| is_queued[i]).count();
    }
    pub fn remove(&mut self, rows: &[usize]) {
        let n = self.tracks.len();
        let mut gone = vec![false; n];
        for &i in rows {
            if i < n {
                gone[i] = true;
            }
        }
        let keep: Vec<_> = (0..n).filter(|&i| !gone[i]).collect();
        self.arrange(&keep)
    }
    /// Drag songs in the list: `rows` go in front of `before` (the end when it is the length).
    pub fn move_rows(&mut self, rows: &[usize], before: usize) {
        let n = self.tracks.len();
        let before = before.min(n);
        let mut take = vec![false; n];
        for &i in rows {
            if i < n {
                take[i] = true;
            }
        }
        let mut list = Vec::with_capacity(n);
        list.extend((0..before).filter(|&i| !take[i]));
        list.extend((0..n).filter(|&i| take[i]));
        list.extend((before..n).filter(|&i| !take[i]));
        self.arrange(&list)
    }
    pub fn dedupe(&mut self) -> usize {
        let mut seen = std::collections::HashSet::new();
        let keep: Vec<_> = (0..self.tracks.len())
            .filter(|&i| {
                let t = &self.tracks[i];
                t.key().is_none_or(|k| seen.insert((k, t.service == super::YT && t.exact_video)))
            })
            .collect();
        let gone = self.tracks.len() - keep.len();
        if gone > 0 {
            self.arrange(&keep)
        }
        gone
    }
    pub fn sort_by<K: Ord>(&mut self, key: impl Fn(&Track) -> K) {
        let mut rows: Vec<_> = (0..self.tracks.len()).collect();
        rows.sort_by_cached_key(|&i| key(&self.tracks[i]));
        self.arrange(&rows)
    }
    pub fn randomize(&mut self) {
        let mut rows: Vec<_> = (0..self.tracks.len()).collect();
        rows.shuffle(&mut rand::thread_rng());
        self.arrange(&rows)
    }
    pub fn reverse(&mut self) {
        let rows: Vec<_> = (0..self.tracks.len()).rev().collect();
        self.arrange(&rows)
    }
    // Manual navigation wraps. End-of-track wraps only with repeat enabled.
    pub fn advance(&mut self, backwards: bool, automatic: bool) -> bool {
        if automatic && self.one && self.current().is_some() {
            return true;
        }
        let n = self.order.len();
        if self.detached.is_some() && n > 0 {
            if backwards || self.cursor < n || !automatic || self.repeat {
                self.detached = None;
                self.queued = if backwards {
                    0
                } else {
                    self.queued.saturating_sub(1)
                };
                self.cursor = if backwards {
                    self.cursor + n - 1
                } else {
                    self.cursor
                } % n;
                return true;
            }
            return false;
        }
        if n == 0 || (automatic && !self.repeat && self.cursor + 1 >= n) {
            return false;
        }
        self.queued = if backwards {
            0
        } else {
            self.queued.saturating_sub(1)
        };
        self.cursor = (self.cursor + if backwards { n - 1 } else { 1 }) % n;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_current_row_follows_the_playing_occurrence() {
        let song = Track { title: "Same song".into(), ..Track::empty() };
        let other = Track { title: "Other song".into(), ..Track::empty() };
        let mut q = Queue::default();
        assert_eq!(q.index(), None);
        q.replace(vec![song.clone(), other, song]);
        q.select(2);
        q.toggle_shuffle();
        assert_eq!(q.index(), Some(2));
        q.arrange(&[1, 2, 0]);
        assert_eq!(q.index(), Some(1));
        q.arrange(&[0, 2]);
        assert_eq!(q.current().unwrap().title, "Same song");
        assert_eq!(q.tracks[1].title, "Same song");
        assert_eq!(q.index(), None);
    }
    fn tracks() -> Vec<Track> {
        (0..4)
            .map(|n| {
                // A Windows path needs its drive to become an address.
                let root = if cfg!(windows) { "C:/" } else { "/" };
                Track::file(Path::new(&format!("{root}track {n}.wav"))).unwrap()
            })
            .collect()
    }
    fn names(q: &Queue) -> String {
        q.tracks.iter().map(|t| &t.title[6..7]).collect()
    }
    fn playing(q: &Queue) -> &str {
        &q.current().unwrap().title[6..7]
    }
    fn rest(q: &Queue) -> String {
        q.upcoming()
            .iter()
            .map(|&i| &q.tracks[i].title[6..7])
            .collect()
    }
    #[test]
    fn the_song_that_follows_is_known_before() {
        for (repeat, one, shuffle) in [(false, false, false), (true, false, true), (false, true, false)] {
            let mut q = Queue::default();
            q.shuffle = shuffle;
            q.replace(tracks());
            (q.repeat, q.one) = (repeat, one);
            for _ in 0..9 {
                let said = q.follows().map(|t| t.title.clone());
                let more = q.advance(false, true);
                assert_eq!(said, q.current().filter(|_| more).map(|t| t.title.clone()));
                if !more {
                    break;
                }
            }
        }
    }
    #[test]
    fn songs_that_come_next_move_and_go() {
        for shuffled in [false, true] {
            let mut q = Queue::default();
            q.replace(tracks());
            if shuffled {
                q.toggle_shuffle()
            }
            let was = rest(&q);
            let now = playing(&q).to_owned();
            q.move_next(2, 0);
            let want = format!("{}{}{}", &was[2..3], &was[0..1], &was[1..2]);
            assert_eq!((rest(&q), playing(&q)), (want, now.as_str()));
            q.move_next(0, 2);
            assert_eq!(rest(&q), was);
            // songs that were added to the queue can be told from the rest
            q.play_next(tracks()[..2].to_vec());
            assert_eq!((q.queued(), rest(&q).len()), (2, 5));
            q.move_next(0, 1);
            assert_eq!(q.queued(), 2);
            let first = q.upcoming()[0];
            q.remove(&[first]);
            assert_eq!(q.queued(), 1);
            assert_eq!(q.clear_queued(), 1);
            assert_eq!((rest(&q), playing(&q)), (was, now.as_str()));
        }
    }
    #[test]
    fn moving_an_ordinary_song_earlier_does_not_make_clear_queue_remove_it() {
        for shuffle in [false, true] {
            let song = |title: &str| Track {
                title: title.into(),
                ..Track::empty()
            };
            let mut q = Queue::default();
            q.replace(vec![song("Playing"), song("Ordinary")]);
            if shuffle {
                q.toggle_shuffle();
            }
            q.play_next(vec![song("Added first"), song("Added second")]);
            q.move_next(2, 1);
            assert_eq!(
                q.upcoming().iter().map(|&i| q.tracks[i].title.as_str()).collect::<Vec<_>>(),
                ["Added first", "Ordinary", "Added second"]
            );
            assert_eq!(q.clear_queued(), 1, "shuffle: {shuffle}");
            assert_eq!(
                q.upcoming().iter().map(|&i| q.tracks[i].title.as_str()).collect::<Vec<_>>(),
                ["Ordinary", "Added second"]
            );

            q.play_next(vec![song("Queued first"), song("Queued second")]);
            q.move_next(0, 2);
            assert_eq!(q.clear_queued(), 1, "shuffle: {shuffle}");
            assert_eq!(
                q.upcoming().iter().map(|&i| q.tracks[i].title.as_str()).collect::<Vec<_>>(),
                ["Ordinary", "Queued first", "Added second"]
            );
        }
    }
    #[test]
    fn turning_shuffle_off_at_the_end_restores_the_order_for_repeat() {
        let mut q = Queue::default();
        q.replace(tracks());
        q.shuffle = true;
        // A deterministic shuffled pass ending on the fourth row.
        q.order = vec![2, 1, 0, 3];
        q.cursor = 3;
        q.remove(&[3]);
        q.repeat = true;

        q.toggle_shuffle();
        assert_eq!(playing(&q), "3");
        assert_eq!(q.follows().map(|t| t.title.as_str()), Some("track 0.wav"));
        assert!(q.advance(false, true));
        assert_eq!(playing(&q), "0");
        assert_eq!(rest(&q), "12");
    }

    #[test]
    fn a_list_beside_the_playlist() {
        let mut own = Queue::default();
        own.replace(tracks());
        own.repeat = true;
        let mut other = Queue::beside(&own, tracks()[..2].to_vec());
        assert!(other.repeat && !other.shuffle);
        assert_ne!((own.version, own.stamp()), (other.version, other.stamp()));
        other.toggle_shuffle();
        other.repeat = false;
        own.like(&other);
        assert!(own.shuffle && !own.repeat);
        assert_eq!(names(&own), "0123");
    }
    #[test]
    fn a_list_goes_on_after_a_song_from_elsewhere() {
        let mut q = Queue::default();
        q.replace(tracks());
        q.select(1);
        let mut other = tracks().remove(3);
        other.title = "track 9.wav".into();
        q.hold(other);
        assert_eq!((playing(&q), rest(&q).as_str(), q.index()), ("9", "123", None));
        assert!(q.advance(false, true));
        assert_eq!((playing(&q), q.index()), ("1", Some(1)));
    }
    #[test]
    fn picking_a_song_while_shuffled_still_plays_all_the_others() {
        for _ in 0..50 {
            let mut q = Queue::default();
            q.replace(tracks());
            q.toggle_shuffle();
            q.select(3);
            assert_eq!(playing(&q), "3");
            let mut seen = vec![3];
            while q.advance(false, true) {
                seen.push(q.index().unwrap())
            }
            seen.sort();
            assert_eq!(seen, vec![0, 1, 2, 3]);
        }
    }
    #[test]
    fn queued_songs_play_next_in_the_order_they_were_added() {
        for shuffle in [false, true] {
            let mut q = Queue::default();
            let extra = |n: usize| {
                let mut t = tracks().remove(0);
                t.title = format!("track {n}.wav");
                vec![t]
            };
            q.replace(tracks());
            if shuffle {
                q.toggle_shuffle();
            }
            q.play_next(extra(8));
            q.play_next(extra(9));
            assert_eq!(playing(&q), "0");
            assert!(q.advance(false, true));
            assert_eq!(playing(&q), "8");
            q.play_next(extra(7));
            q.advance(false, true);
            assert_eq!(playing(&q), "9");
            q.advance(false, true);
            assert_eq!(playing(&q), "7");
            let mut left: Vec<char> = rest(&q).chars().collect();
            left.sort();
            assert_eq!(left, ['1', '2', '3']);
        }
        let mut q = Queue::default();
        q.play_next(tracks());
        assert_eq!((names(&q).as_str(), playing(&q)), ("0123", "0"));
    }
    #[test]
    fn adding_to_the_front_preserves_the_selection_order_and_the_old_queue() {
        let songs = tracks();
        for (shuffle, detached) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut q = Queue::default();
            q.replace(songs.clone());
            if shuffle {
                q.toggle_shuffle();
            }
            if detached {
                q.remove(&[0]);
            }
            let ordinary = rest(&q);
            q.play_next(vec![songs[3].clone()]);
            assert!(q.queue_first(vec![songs[2].clone(), songs[1].clone()]));
            q.play_next(vec![songs[2].clone()]);
            assert_eq!(playing(&q), "0");
            assert_eq!(rest(&q), format!("2132{ordinary}"));
            assert_eq!(q.queued(), 4);
            assert!(q.advance(false, true));
            assert_eq!(playing(&q), "2");
            assert_eq!(q.clear_queued(), 3);
            assert_eq!(rest(&q), ordinary);
        }
        let mut q = Queue::default();
        assert!(!q.queue_first(songs));
        assert!(q.tracks.is_empty());
    }
    #[test]
    fn jumping_to_an_upcoming_song_keeps_the_rest_of_the_queued_songs() {
        for (shuffle, detached) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut q = Queue::default();
            q.replace(tracks()[..1].to_vec());
            q.shuffle = shuffle;
            if detached {
                q.remove(&[0]);
            }
            q.play_next(tracks()[1..].to_vec());

            q.jump(q.upcoming()[1]);
            assert_eq!(playing(&q), "2");
            assert_eq!(q.queued(), 1, "track 3 should still be queued");
            q.play_next(tracks()[..1].to_vec());
            assert_eq!(rest(&q), "30");
            assert_eq!(q.clear_queued(), 2);
        }
    }
    #[test]
    fn adding_to_the_queue_after_removing_every_row_keeps_the_requested_order() {
        for shuffle in [false, true] {
            let mut q = Queue::default();
            q.replace(tracks()[..1].to_vec());
            q.shuffle = shuffle;
            q.remove(&[0]);
            q.play_next(tracks()[1..3].to_vec());
            q.play_next(tracks()[3..].to_vec());

            assert_eq!(playing(&q), "0");
            assert_eq!(q.queued(), 3);
            assert_eq!(rest(&q), "123");
            assert!(q.advance(false, true));
            assert_eq!(playing(&q), "1");
            assert_eq!(q.queued(), 2);
        }
    }
    #[test]
    fn removing_the_playing_song_lets_it_finish() {
        let mut q = Queue::default();
        q.replace(tracks());
        q.select(1);
        q.remove(&[1, 2]);
        assert_eq!(
            (names(&q).as_str(), playing(&q), q.index()),
            ("03", "1", None)
        );
        assert_eq!(rest(&q), "3");
        assert!(q.advance(false, true));
        assert_eq!(playing(&q), "3");
        q.remove(&[1]);
        assert!(!q.advance(false, true), "nothing comes after the last song");
        assert!(q.advance(true, false));
        assert_eq!(playing(&q), "0");
        q.remove(&[0]);
        assert_eq!(playing(&q), "0");
        assert!(!q.advance(false, false));
        assert!(!q.advance(true, false));
    }
    #[test]
    fn moving_the_next_song_while_a_removed_song_plays_keeps_every_upcoming_song() {
        let mut q = Queue::default();
        q.replace(tracks());
        q.select(1);
        q.remove(&[1]);
        assert_eq!(rest(&q), "23");
        q.move_next(0, 1);
        assert_eq!(playing(&q), "1");
        assert_eq!(rest(&q), "32");
        assert!(q.advance(false, true));
        assert_eq!(playing(&q), "3");
        assert!(q.advance(false, true));
        assert_eq!(playing(&q), "2");

        let mut q = Queue::default();
        let songs = tracks();
        q.replace(songs[..2].to_vec());
        q.play_next(songs[2..].to_vec());
        q.remove(&[0]);
        q.move_next(0, 2);
        assert_eq!(rest(&q), "312");
        assert_eq!(q.queued(), 1);
        assert_eq!(q.clear_queued(), 1);
        assert_eq!(rest(&q), "12");
        q.move_next(1, 0);
        assert_eq!(rest(&q), "21");
    }
    #[test]
    fn setting_aside_a_playlist_consumes_only_its_new_current_queued_song() {
        let mut q = Queue::default();
        let songs = tracks();
        q.replace(songs[..2].to_vec());
        q.play_next(songs[2..].to_vec());
        q.remove(&[0]);
        assert_eq!(rest(&q), "231");

        q.settle();
        q.settle();
        assert_eq!(playing(&q), "2");
        assert_eq!(q.queued(), 1);
        assert_eq!(q.clear_queued(), 1);
        assert_eq!(names(&q), "21");
    }
    #[test]
    fn sorting_moving_and_removing_keep_the_current_song() {
        let mut q = Queue::default();
        q.replace(tracks());
        q.select(2);
        q.reverse();
        assert_eq!(
            (names(&q).as_str(), playing(&q), rest(&q).as_str()),
            ("3210", "2", "10")
        );
        q.move_rows(&[0, 3], 2);
        assert_eq!((names(&q).as_str(), playing(&q)), ("2301", "2"));
        q.move_rows(&[0], 4);
        assert_eq!(
            (names(&q).as_str(), playing(&q), rest(&q).as_str()),
            ("3012", "2", "")
        );
        q.sort_by(|t| t.title.clone());
        assert_eq!((names(&q).as_str(), playing(&q)), ("0123", "2"));
        q.append(tracks());
        assert_eq!(q.dedupe(), 4);
        assert_eq!((names(&q).as_str(), playing(&q)), ("0123", "2"));
        q.toggle_shuffle();
        q.remove(&[0]);
        assert_eq!(playing(&q), "2");
        assert_eq!(rest(&q).len(), 2);
        q.randomize();
        assert_eq!(playing(&q), "2");
    }
    #[test]
    fn duplicate_removal_keeps_exact_video_and_catalog_playback() {
        let catalog = Track { service: super::super::YT, id: "video".into(), ..Track::empty() };
        let exact = Track { exact_video: true, ..catalog.clone() };
        let mut q = Queue::default();
        q.replace(vec![catalog.clone(), exact.clone(), catalog, exact]);
        assert_eq!(q.dedupe(), 2);
        assert_eq!(q.tracks.iter().map(|t| t.exact_video).collect::<Vec<_>>(), [false, true]);
    }
    #[test]
    fn repeat_one_stays_until_the_user_skips() {
        let mut q = Queue::default();
        q.replace(tracks());
        q.one = true;
        assert!(q.advance(false, true));
        assert_eq!(playing(&q), "0");
        assert!(q.advance(false, false));
        assert_eq!(playing(&q), "1");
    }
    #[test]
    fn a_broken_last_song_leads_to_the_first_with_repeat() {
        let mut q = Queue::default();
        q.replace(tracks());
        assert!(q.goes_on());
        q.select(3);
        assert!(!q.goes_on(), "the list is over");
        q.repeat = true;
        assert!(q.goes_on());
        assert!(q.advance(false, false));
        assert_eq!(playing(&q), "0");
        // One song alone has nothing to go on with.
        q.replace(tracks()[..1].to_vec());
        assert!(!q.goes_on());
    }
    #[test]
    fn skip_broken_stops_when_no_other_song_remains() {
        let mut q = Queue::default();
        q.replace(tracks()[..2].to_vec());
        q.one = true;
        assert!(q.skip_broken());
        assert_eq!(playing(&q), "1");
        // At the end without repeat, do not wrap back to an earlier song.
        assert!(!q.skip_broken());
        assert_eq!(playing(&q), "1");
        // If the remaining songs are removed during the failure delay, do not replay the sole row.
        q.repeat = true;
        q.remove(&[0]);
        assert!(!q.skip_broken());
        assert_eq!(playing(&q), "1");
        q.replace(vec![]);
        assert!(!q.skip_broken());
    }
    #[test]
    fn a_failed_removed_song_can_wrap_to_the_only_remaining_row() {
        let mut q = Queue::default();
        q.replace(tracks()[..2].to_vec());
        q.select(1);
        q.remove(&[1]);
        assert!(!q.skip_broken());
        q.repeat = true;
        assert!(q.skip_broken());
        assert_eq!(playing(&q), "0");
        assert!(!q.skip_broken());
    }
    #[test]
    fn five_thousand_songs_keep_their_places() {
        let mut q = Queue::default();
        q.replace((0..5000).map(|id| Track { id: id.to_string(), ..Track::empty() }).collect());
        for i in 0..5000 {
            assert_eq!(q.current().unwrap().id, i.to_string());
            assert_eq!(q.upcoming().len(), 4999 - i);
            assert_eq!(q.advance(false, true), i < 4999);
        }
        q.repeat = true;
        assert!(q.advance(false, true));
        assert_eq!(q.current().unwrap().id, "0");
    }
    #[test]
    fn end_and_repeat() {
        let mut q = Queue::default();
        assert!(!q.advance(true, false));
        q.replace(tracks());
        q.advance(true, false);
        assert_eq!(q.index(), Some(3));
        assert!(!q.advance(false, true));
        q.repeat = true;
        assert!(q.advance(false, true));
        assert_eq!(q.index(), Some(0));
    }
    #[test]
    fn shuffle_preserves_current_and_visits_every_track() {
        let mut q = Queue::default();
        q.replace(tracks());
        q.select(2);
        q.toggle_shuffle();
        assert_eq!(q.index(), Some(2));
        let mut seen = vec![2];
        while q.advance(false, true) {
            seen.push(q.index().unwrap())
        }
        seen.sort();
        assert_eq!(seen, vec![0, 1, 2, 3]);
        let last = q.index();
        q.toggle_shuffle();
        assert_eq!(q.index(), last);
    }
    #[test]
    fn previous_from_a_detached_song_clears_queued_count() {
        let mut q = Queue::default();
        q.replace(tracks());
        q.remove(&[0]);
        q.play_next(tracks()[..2].to_vec());
        assert_eq!(q.queued(), 2);
        let before = q.version;
        q.touch();
        assert_ne!(q.version, before);
        assert!(q.advance(true, false));
        assert_eq!(q.queued(), 0);
    }
    #[test]
    fn bulk_remove_move_and_malformed_arrange_stay_fast_and_safe() {
        let make = |n: usize| Track {
            id: n.to_string(),
            title: format!("song {n}"),
            ..Track::empty()
        };
        let mut q = Queue::default();
        q.replace((0..5000).map(make).collect());
        q.select(2500);
        q.play_next((5000..6000).map(make).collect());
        assert_eq!(q.queued(), 1000);
        let drop_even: Vec<usize> = (0..6000).step_by(2).filter(|&i| i != 2500).collect();
        q.remove(&drop_even);
        assert_eq!(q.current().unwrap().id, "2500");
        assert_eq!(q.queued(), 500);
        let move_half: Vec<usize> = (0..q.tracks.len()).step_by(2).collect();
        q.move_rows(&move_half, 10);
        assert_eq!(q.current().unwrap().id, "2500");
        // Out-of-bounds and duplicate indices never panic or desynchronize `order`.
        let mut small = Queue::default();
        small.replace(tracks());
        small.select(1);
        small.arrange(&[2, 2, 99, 0]);
        assert_eq!(names(&small), "20");
        assert_eq!(playing(&small), "1");
        assert_eq!(rest(&small), "20");
        small.remove(&[99, 0]);
        assert_eq!(names(&small), "0");
        small.move_rows(&[99, 0], 99);
        assert_eq!(names(&small), "0");
    }
    #[test]
    fn stream_uses_only_http_and_redacts_query() {
        assert!(Track::stream("file:///tmp/foo").is_none());
        assert!(Track::stream("https://user:pass@example.com/").is_none());
        assert_eq!(
            Track::stream("https://example.com/live?key=private")
                .unwrap()
                .title,
            "example.com"
        );
    }
}
