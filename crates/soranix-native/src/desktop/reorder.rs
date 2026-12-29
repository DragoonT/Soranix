//! Songs of the user's own playlists get another place: shown right away, and saved at the
//! service behind it, one move after the other.
//!
//! Spotify counts places, so every row knows its real one: songs that can't be shown take one as
//! well. YouTube Music, and Spotify without Premium, have a name for each entry of a list.
use super::*;
use std::collections::{HashSet, VecDeque};
use std::time::Instant;

/// Where a row is in the playlist it came from.
#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    At(usize),
    Name(String),
}
/// Some songs from one place on go in front of another one: from, before, how many.
type Step = (usize, usize, usize);
/// More separate requests than this for one move are not made.
const MOST: usize = 10;
/// So long after a look at the list or a change Spotify's places are surely the same.
const SURE: Duration = Duration::from_secs(120);
const CHANGED: &str = "This playlist was changed somewhere else. Here it is again: please try once more.";

#[derive(Clone)]
pub(super) enum Way {
    /// Spotify, by place. The song that has to be at the first one, to be sure.
    Places(Vec<Step>, (usize, String)),
    /// By name: these go in front of that one, or to the end.
    Names(Vec<String>, Option<String>),
    /// By name behind the last row that is loaded: more songs follow.
    Behind(Vec<String>, String),
    /// The services that go by songs.
    Songs(Vec<Value>),
}
struct Job {
    svc: usize,
    id: String,
    look: usize,
    way: Way,
    /// The list before this move, if it has to be put back.
    before: Vec<Track>,
}
#[derive(Default)]
pub(super) struct Moves {
    line: RefCell<VecDeque<Job>>,
    busy: Cell<bool>,
    /// Places are known to be right: of which list, in which look at it, since when.
    sure: RefCell<Option<(String, usize, Instant)>>,
}
impl Moves {
    fn push(&self, job: Job) {
        self.line.borrow_mut().push_back(job);
    }
    fn take_next(&self) -> Option<(Job, bool)> {
        if self.busy.get() {
            return None;
        }
        let job = self.line.borrow_mut().pop_front()?;
        self.busy.set(true);
        let sure = self.sure.borrow().as_ref().is_some_and(|(id, at, since)| {
            *id == job.id && *at == job.look && since.elapsed() < SURE
        });
        Some((job, sure))
    }
    fn finish_ok(&self, id: String, look: usize) -> bool {
        self.busy.set(false);
        self.sure.replace(Some((id, look, Instant::now())));
        self.line.borrow().is_empty()
    }
    fn finish_err(
        &self,
        job: Job,
        there: bool,
        current_look: usize,
        changed: bool,
    ) -> Option<Vec<Track>> {
        self.busy.set(false);
        self.sure.take();
        let restore = (there && !changed).then_some(current_look);
        let mut before = (restore == Some(job.look)).then_some(job.before);
        self.line.borrow_mut().retain_mut(|j| {
            if (j.svc, &j.id) != (job.svc, &job.id) {
                return true;
            }
            // A reopened view may already show a later move that is about to be discarded.
            if before.is_none() && restore == Some(j.look) {
                before = Some(std::mem::take(&mut j.before));
            }
            false
        });
        before
    }
}

/// The rows in their new order. None: nothing changes.
fn order(n: usize, picked: &[usize], before: usize) -> Option<Vec<usize>> {
    let mut picked: Vec<usize> = picked.iter().copied().filter(|i| *i < n).collect();
    picked.sort_unstable();
    picked.dedup();
    let rest = |r: std::ops::Range<usize>| r.filter(|i| picked.binary_search(i).is_err()).collect::<Vec<_>>();
    let before = before.min(n);
    let mut new = rest(0..before);
    new.extend(&picked);
    new.extend(rest(before..n));
    (!new.iter().copied().eq(0..n)).then_some(new)
}
/// How places are moved: one run of neighbours at a time.
fn steps(mut places: Vec<usize>, to: usize) -> Vec<Step> {
    places.sort_unstable();
    let mut runs: Vec<(usize, usize)> = vec![];
    for p in places {
        match runs.last_mut() {
            Some((from, n)) if *from + *n == p => *n += 1,
            _ => runs.push((p, 1)),
        }
    }
    let mut out = vec![];
    // (those above go down, the nearest first; then those below come up behind them)
    let mut end = to;
    for &(from, n) in runs.iter().rev().filter(|r| r.0 < to) {
        if from + n != end {
            out.push((from, end, n))
        }
        end -= n
    }
    let mut start = to;
    for &(from, n) in runs.iter().filter(|r| r.0 >= to) {
        if from != start {
            out.push((from, start, n))
        }
        start += n
    }
    out
}
/// Where a place is after a step.
fn after(p: usize, (from, before, n): Step) -> usize {
    if (from..from + n).contains(&p) {
        let to = if before > from { before - n } else { before };
        to + p - from
    } else if (from + n..before).contains(&p) {
        p - n
    } else if (before..from).contains(&p) {
        p + n
    } else {
        p
    }
}
/// What has to be asked for, and the rows afterwards.
fn plan(old: &[Track], new: &[usize], picked: &[usize], before: usize, more: bool) -> std::result::Result<(Way, Vec<Track>), &'static str> {
    const NOT_IN: &str = "This song isn't a part of the playlist";
    let picked: Vec<usize> = (0..old.len()).filter(|i| picked.contains(i)).collect();
    let next = (before..old.len()).find(|i| !picked.contains(i));
    let next = next.and_then(|i| old[i].spot.clone());
    let spots: Option<Vec<Spot>> = picked.iter().map(|i| old[*i].spot.clone()).collect();
    let spots = spots.ok_or(NOT_IN)?;
    let mut rows: Vec<Track> = new.iter().map(|i| old[*i].clone()).collect();
    let mut places = vec![];
    let mut names = vec![];
    for s in spots {
        match s {
            Spot::At(n) => places.push(n),
            Spot::Name(s) => names.push(s),
        }
    }
    if names.is_empty() {
        let last = old.iter().filter_map(|t| match t.spot {
            Some(Spot::At(n)) => Some(n + 1),
            _ => None,
        });
        let to = match next {
            Some(Spot::At(n)) => n,
            _ => last.max().ok_or(NOT_IN)?,
        };
        let steps = steps(places, to);
        if steps.len() > MOST {
            return Err("These songs are in too many places. Move fewer of them at a time.");
        }
        let first = steps.first().ok_or(NOT_IN)?.0;
        let song = old.iter().find(|t| t.spot == Some(Spot::At(first))).ok_or(NOT_IN)?;
        let check = (first, spotify::address(song));
        for t in &mut rows {
            if let Some(Spot::At(n)) = &mut t.spot {
                *n = steps.iter().fold(*n, |n, s| after(n, *s))
            }
        }
        return Ok((Way::Places(steps, check), rows));
    }
    let way = match next {
        Some(Spot::Name(next)) => Way::Names(names, Some(next)),
        _ if !more => Way::Names(names, None),
        _ => {
            let left = old.iter().enumerate().filter(|(i, _)| !picked.contains(i));
            let last = left.filter_map(|(_, t)| match &t.spot {
                Some(Spot::Name(s)) => Some(s.clone()),
                _ => None,
            });
            Way::Behind(names, last.last().ok_or(NOT_IN)?)
        }
    };
    Ok((way, rows))
}

impl App {
    /// The open playlist whose songs can be moved: a list of the user's, in its real order.
    pub(super) fn open_to_move(&self) -> Option<String> {
        if self.lib.sorted.get() {
            return None;
        }
        self.own_open()
    }
    fn own_open(&self) -> Option<String> {
        match self.svc() {
            6 => None,
            svc @ (SP | YT) => {
                let list = self.lib.opened().filter(|t| t.service == svc && t.kind == "playlist")?;
                let own = match svc {
                    SP => self.spotify_connected() && self.lib.sp_own.borrow().contains(&list.id),
                    _ => yt_login::name().is_some(),
                };
                let known = || self.lib.rows.borrow().iter().any(|t| t.spot.is_some());
                (own && known()).then_some(list.id)
            }
            _ => Some(self.open_own_list()?.0),
        }
    }
    /// Songs dragged in the open playlist.
    pub(super) fn move_in_list(self: &Rc<Self>, picked: &[usize], before: usize) {
        let Some(id) = self.open_to_move() else {
            return;
        };
        let svc = self.svc();
        let old = self.lib.rows.borrow().clone();
        let Some(new) = order(old.len(), picked, before) else {
            return;
        };
        let (way, rows) = if matches!(svc, SP | YT) {
            let more = self.lib.next.borrow().is_some();
            match plan(&old, &new, picked, before, more) {
                Ok(plan) => plan,
                Err(e) => return self.status(e),
            }
        } else {
            let mut picked: Vec<usize> = picked.iter().copied().filter(|i| *i < old.len()).collect();
            picked.sort_unstable();
            picked.dedup();
            let ids: Vec<&String> = picked.iter().map(|i| &old[*i].id).collect();
            let next = (before..old.len()).find(|i| !picked.contains(i)).map(|i| &old[i].id);
            let args = vec![json!(id), json!(ids), json!({ "before": next })];
            (Way::Songs(args), new.iter().map(|i| old[*i].clone()).collect())
        };
        let look = self.lib.look();
        self.lib.moved(&new, rows);
        let first = new.iter().position(|i| picked.contains(i)).unwrap_or(0);
        let picks = self.lib.table.tree.selection();
        picks.unselect_all();
        let count = picked
            .iter()
            .copied()
            .filter(|i| *i < old.len())
            .collect::<HashSet<_>>()
            .len();
        for row in first..first + count {
            picks.select_path(&gtk::TreePath::from_indicesv(&[row as i32]))
        }
        self.moves.push(Job { svc, id, look, way, before: old });
        self.save_moves()
    }
    /// The moves that wait are saved, the oldest first.
    fn save_moves(self: &Rc<Self>) {
        let Some((job, sure)) = self.moves.take_next() else {
            return;
        };
        self.status("Saving the playlist's order…");
        let (a, s, tok, login) = (
            self.clone(),
            self.services.clone(),
            self.sp_creds(),
            self.catalog.login.get(),
        );
        let (svc, id, way) = (job.svc, job.id.clone(), job.way.clone());
        self.services.task(
            async move {
                let why = |e: &str| (e.to_owned(), e == CHANGED);
                match way {
                    Way::Songs(args) => {
                        let done = s.dispatch(svc, "moveInPlaylist", args).await;
                        done.map(|_| None).map_err(|e| (services::explain(&e), false))
                    }
                    way if svc == YT => ytm::rearrange(&id, way).await.map(|_| None).map_err(why),
                    way => {
                        let tok = tok.ok_or_else(|| why("Connect to Spotify first"))?;
                        spotify::rearrange(&tok, &id, way, sure).await.map_err(why)
                    }
                }
            },
            move |res| {
                let there = a.svc() == job.svc && a.own_open().is_some_and(|i| i == job.id);
                match res {
                    Ok(fresh) => {
                        if a.catalog.login.get() == login {
                            a.fresh_token(fresh);
                        }
                        if a.moves.finish_ok(job.id, job.look) {
                            a.status("Playlist order saved")
                        }
                    }
                    Err((e, changed)) => {
                        if let Some(before) = a.moves.finish_err(job, there, a.lib.look(), changed) {
                            a.lib.table.tree.selection().unselect_all();
                            a.lib.rearranged(before)
                        } else if there && changed {
                            a.refresh()
                        }
                        a.flash("THE NEW ORDER WAS NOT SAVED", 2500);
                        a.status(&e)
                    }
                }
                a.save_moves()
            },
        )
    }
}

/// Is every place of a list still what it was? For Spotify, before the first move.
pub(super) fn still_there(items: &Value, song: &str) -> std::result::Result<(), &'static str> {
    let row = &items["items"][0];
    let uri = ["item", "track"].iter().find_map(|k| row[*k]["uri"].as_str());
    // (another version of a song has another address in some countries)
    let linked = ["item", "track"].iter().find_map(|k| row[*k]["linked_from"]["uri"].as_str());
    if uri == Some(song) || linked == Some(song) {
        Ok(())
    } else {
        Err(CHANGED)
    }
}
/// Each entry of a list once.
pub(super) fn no_twins(rows: &mut Vec<Track>) {
    let mut seen = HashSet::new();
    rows.retain(|t| match &t.spot {
        Some(Spot::Name(n)) => seen.insert(n.clone()),
        _ => true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(id: &str, spot: Option<Spot>) -> Track {
        Track { service: SP, id: id.into(), title: id.into(), spot, ..Track::empty() }
    }
    /// What the service does with a step.
    fn play(list: &mut Vec<usize>, (from, before, n): Step) {
        let part: Vec<usize> = list.drain(from..from + n).collect();
        let to = if before > from { before - n } else { before };
        list.splice(to..to, part);
    }
    #[test]
    fn every_move_ends_where_it_was_dropped() {
        // All ways to pick some of seven songs, and to drop them somewhere; two of them hidden.
        let real: Vec<usize> = vec![0, 1, 3, 4, 5, 7, 8];
        let rows: Vec<Track> = real.iter().map(|n| song(&n.to_string(), Some(Spot::At(*n)))).collect();
        let mut moved = 0;
        for mask in 1u32..1 << rows.len() {
            let picked: Vec<usize> = (0..rows.len()).filter(|i| mask >> i & 1 == 1).collect();
            for before in 0..=rows.len() {
                let Some(new) = order(rows.len(), &picked, before) else { continue };
                let (way, then) = match plan(&rows, &new, &picked, before, true) {
                    Ok(p) => p,
                    Err(e) => panic!("{picked:?} {before}: {e}"),
                };
                let Way::Places(steps, _) = way else { panic!() };
                let mut list: Vec<usize> = (0..10).collect();
                steps.iter().for_each(|s| play(&mut list, *s));
                let seen: Vec<usize> = list.iter().copied().filter(|n| real.contains(n)).collect();
                let want: Vec<usize> = new.iter().map(|i| real[*i]).collect();
                assert_eq!(seen, want, "{picked:?} before {before}");
                // and every row knows its new place
                for t in &then {
                    let Some(Spot::At(at)) = t.spot else { panic!() };
                    assert_eq!(list[at].to_string(), t.id)
                }
                moved += 1
            }
        }
        assert!(moved > 500)
    }
    #[test]
    fn a_drop_at_its_own_place_asks_for_nothing() {
        assert_eq!([order(5, &[2], 2), order(5, &[2], 3), order(5, &[1, 2], 2)], [None, None, None]);
        assert_eq!(order(5, &[2], 0), Some(vec![2, 0, 1, 3, 4]));
        assert_eq!(order(4, &[3, 0], 2), Some(vec![1, 0, 3, 2]));
        assert_eq!(steps(vec![2, 3, 4], 9), [(2, 9, 3)]);
    }
    #[test]
    fn entries_with_names() {
        let list: Vec<Track> =
            ["a", "b", "c", "b"].iter().zip(["1", "2", "3", "4"]).map(|(id, n)| song(id, Some(Spot::Name(n.into())))).collect();
        let go = |picked: &[usize], before: usize, more: bool| {
            let new = order(4, picked, before).unwrap();
            plan(&list, &new, picked, before, more).map(|(w, _)| w)
        };
        // (the second "b", not the first)
        assert!(matches!(go(&[3], 0, false), Ok(Way::Names(n, Some(to))) if n == ["4"] && to == "1"));
        assert!(matches!(go(&[0], 4, false), Ok(Way::Names(n, None)) if n == ["1"]));
        assert!(matches!(go(&[0], 4, true), Ok(Way::Behind(n, last)) if n == ["1"] && last == "4"));
        // YouTube's suggestions below the list are not in it
        let mut list = list.clone();
        list.push(song("d", None));
        let new = order(5, &[4], 0).unwrap();
        assert!(plan(&list, &new, &[4], 0, false).is_err());
        let new = order(5, &[0], 4).unwrap();
        assert!(matches!(plan(&list, &new, &[0], 4, false), Ok((Way::Names(_, None), _))));
    }
    #[test]
    fn a_song_that_is_not_there_any_more_stops_the_move() {
        let at = |v: Value| still_there(&json!({"items": [v]}), "spotify:track:a");
        assert!(at(json!({"item": {"uri": "spotify:track:a"}})).is_ok());
        assert!(at(json!({"track": {"uri": "x", "linked_from": {"uri": "spotify:track:a"}}})).is_ok());
        assert_eq!(at(json!({"item": {"uri": "spotify:track:b"}})), Err(CHANGED));
        assert_eq!(still_there(&json!({"items": []}), "x"), Err(CHANGED));
    }
    #[test]
    fn failed_move_restores_a_reopened_views_discarded_order() {
        let m = Moves::default();
        let job = |look, ids: &[&str]| Job {
            svc: SP,
            id: "the-playlist".into(),
            look,
            way: Way::Songs(vec![]),
            before: ids.iter().map(|id| song(id, None)).collect(),
        };
        m.push(job(1, &["a", "b"]));
        let (in_flight, _) = m.take_next().unwrap();
        // The reopened view has fresh rows. It shows two moves that are still waiting to save.
        m.push(job(2, &["c", "a", "b"]));
        m.push(job(2, &["b", "c", "a"]));
        let restored = m.finish_err(in_flight, true, 2, false).unwrap();
        assert_eq!(restored.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["c", "a", "b"]);
        assert!(m.take_next().is_none());
    }
    #[test]
    fn failed_moves_restore_their_own_playlist_and_ignore_reloaded_views() {
        let rows = |ids: &[&str]| ids.iter().map(|id| song(id, None)).collect::<Vec<_>>();
        let ids = |list: Vec<Track>| list.into_iter().map(|t| t.id).collect::<Vec<_>>();
        let m = Moves::default();
        // Move in playlist A while in-flight, then switch to playlist B and move there too.
        m.push(Job { svc: SP, id: "pl-a".into(), look: 1, way: Way::Songs(vec![]), before: rows(&["a1", "a2"]) });
        m.push(Job { svc: SP, id: "pl-a".into(), look: 1, way: Way::Songs(vec![]), before: rows(&["a2", "a1"]) });
        m.push(Job { svc: SP, id: "pl-b".into(), look: 2, way: Way::Songs(vec![]), before: rows(&["b1", "b2"]) });

        let (first, sure) = m.take_next().unwrap();
        assert!(!sure);
        assert!(m.take_next().is_none(), "only one save runs at a time");
        // First move on A fails while user is already on B: second move on A is dropped, B stays queued.
        assert!(m.finish_err(first, false, 2, false).is_none());

        let (second, sure) = m.take_next().unwrap();
        assert_eq!((second.id.as_str(), second.look, sure), ("pl-b", 2, false));
        // If B fails while still on look 2, it restores B's rows (never A's).
        let back = m.finish_err(second, true, 2, false).unwrap();
        assert_eq!(ids(back), ["b1", "b2"]);

        // If B was reloaded (look moved on to 3) before the failure arrives, do not overwrite it.
        m.push(Job { svc: SP, id: "pl-b".into(), look: 2, way: Way::Songs(vec![]), before: rows(&["b1", "b2"]) });
        let (stale, _) = m.take_next().unwrap();
        assert!(m.finish_err(stale, true, 3, false).is_none());

        // Succeeding on move 1 then failing on move 2 of the same playlist restores move 2's before.
        m.push(Job { svc: SP, id: "pl-c".into(), look: 4, way: Way::Songs(vec![]), before: rows(&["c1", "c2", "c3"]) });
        m.push(Job { svc: SP, id: "pl-c".into(), look: 4, way: Way::Songs(vec![]), before: rows(&["c2", "c1", "c3"]) });
        let (one, _) = m.take_next().unwrap();
        assert!(!m.finish_ok(one.id, one.look));
        let (two, sure) = m.take_next().unwrap();
        assert!(sure);
        let back = m.finish_err(two, true, 4, false).unwrap();
        assert_eq!(ids(back), ["c2", "c1", "c3"]);
    }
}
