use rand::seq::SliceRandom;
use std::path::Path;
use url::Url;

#[derive(Clone, Debug)]
pub struct Track {
    pub service: usize,
    pub id: String,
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
}

impl Track {
    pub fn empty() -> Self {
        Self {
            service: 0,
            id: String::new(),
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
    /// Songs added with "Add to queue" that wait right after the cursor.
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
    pub fn current_mut(&mut self) -> Option<&mut Track> {
        self.version = fresh();
        match self.detached {
            Some(ref mut t) => Some(t),
            None => self.tracks.get_mut(*self.order.get(self.cursor)?),
        }
    }
    /// Let go of a removed song that is not playing.
    pub fn settle(&mut self) {
        self.detached = None;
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
        let n = tracks.len();
        if self.order.is_empty() {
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
            + self.queued)
            .min(self.tracks.len());
        let at = (self.cursor + lead + self.queued).min(self.order.len());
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
        rows.retain(|r| !self.tracks.iter().any(|t| t.id == r.id));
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
    /// How many of the songs that come next were added with "Add to queue".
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
        let first = self.cursor + usize::from(self.detached.is_none());
        let n = self.order.len().saturating_sub(first);
        if from >= n || to >= n || from == to {
            return;
        }
        if self.shuffle {
            self.version = fresh();
            let row = self.order.remove(first + from);
            self.order.insert(first + to, row);
        } else {
            let (row, spot) = (self.order[first + from], self.order[first + to]);
            self.move_rows(&[row], if to > from { spot + 1 } else { spot })
        }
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
        !self.upcoming().is_empty() || self.repeat && self.order.len() > 1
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
            self.jump(row)
        }
    }
    /// Move to a song without changing what follows it.
    pub fn jump(&mut self, row: usize) {
        if let Some(pos) = self.order.iter().position(|&i| i == row) {
            self.detached = None;
            self.queued = 0;
            self.cursor = pos
        }
    }
    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        self.queued = 0;
        let Some(&index) = self.order.get(self.cursor) else {
            return;
        };
        if self.shuffle {
            self.order.swap(0, self.cursor);
            self.order[1..].shuffle(&mut rand::thread_rng());
            self.cursor = 0;
        } else {
            self.order.sort_unstable();
            self.cursor = index;
        }
    }
    /// Rebuild the list from `rows` (old positions, each at most once): sorting, moving and
    /// removing. The current song stays current, and a removed one plays to its end.
    pub fn arrange(&mut self, rows: &[usize]) {
        self.version = fresh();
        let queued = self.upcoming()[..self.queued()].to_vec();
        let current = self.order.get(self.cursor).copied();
        let mut to = vec![None; self.tracks.len()];
        for (new, &old) in rows.iter().enumerate() {
            to[old] = Some(new)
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
        self.tracks = rows.iter().filter_map(|&i| old[i].take()).collect();
        self.order = if self.shuffle {
            self.order.iter().filter_map(|&i| to[i]).collect()
        } else {
            (0..self.tracks.len()).collect()
        };
        self.cursor = stand
            .and_then(|s| self.order.iter().position(|&i| i == s))
            .unwrap_or(self.order.len());
        // The added songs that still come right after it.
        let queued: Vec<usize> = queued.iter().filter_map(|&i| to[i]).collect();
        let next = self.upcoming().iter();
        self.queued = next.take_while(|i| queued.contains(i)).count();
    }
    pub fn remove(&mut self, rows: &[usize]) {
        let keep: Vec<_> = (0..self.tracks.len())
            .filter(|i| !rows.contains(i))
            .collect();
        self.arrange(&keep)
    }
    /// Drag songs in the list: `rows` go in front of `before` (the end when it is the length).
    pub fn move_rows(&mut self, rows: &[usize], before: usize) {
        let n = self.tracks.len();
        let picked: Vec<_> = (0..n).filter(|i| rows.contains(i)).collect();
        let mut list: Vec<_> = (0..before.min(n)).filter(|i| !rows.contains(i)).collect();
        list.extend(&picked);
        list.extend((before.min(n)..n).filter(|i| !rows.contains(i)));
        self.arrange(&list)
    }
    pub fn dedupe(&mut self) -> usize {
        let mut seen = std::collections::HashSet::new();
        let keep: Vec<_> = (0..self.tracks.len())
            .filter(|&i| self.tracks[i].key().is_none_or(|k| seen.insert(k)))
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
                self.queued = self.queued.saturating_sub(1);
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
