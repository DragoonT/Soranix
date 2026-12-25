//! My Wave for Yandex Music: playback refill, wave feedback, and the My Wave settings window
//! (mood, character, and language) wearing Soranix's title bar, buttons, and active skin.

use super::*;
use gtk::Orientation::{Horizontal, Vertical};
use std::collections::HashSet;

const WINDOW_NAME: &str = "MY WAVE SETTINGS";

const MOODS: [(&str, &str); 5] = [
    ("", "Any"),
    ("active", "Energetic"),
    ("fun", "Joyful"),
    ("calm", "Calm"),
    ("sad", "Sad"),
];
const CHARACTERS: [(&str, &str); 4] = [
    ("", "Any"),
    ("favorite", "Favorite"),
    ("discover", "Unfamiliar"),
    ("popular", "Popular"),
];
const LANGUAGES: [(&str, &str); 4] = [
    ("", "Any"),
    ("russian", "Russian"),
    ("not-russian", "Foreign"),
    ("without-words", "Instrumental"),
];

#[derive(Clone, Default)]
struct Picked {
    mood: String,
    character: String,
    language: String,
}

#[derive(Default)]
pub(super) struct Refill {
    serial: Cell<u64>,
    pending: Cell<Option<u64>>,
}
impl Refill {
    fn start(&self) -> Option<u64> {
        if self.pending.get().is_some() {
            return None;
        }
        let serial = self.serial.get().wrapping_add(1);
        self.serial.set(serial);
        self.pending.set(Some(serial));
        Some(serial)
    }
    fn finish(&self, serial: u64) -> bool {
        if self.pending.get() != Some(serial) {
            return false;
        }
        self.clear();
        true
    }
    pub(super) fn clear(&self) {
        self.pending.set(None);
    }
}

#[test]
fn a_previous_wave_cannot_finish_a_new_refill() {
    let refill = Refill::default();
    let old = refill.start().unwrap();
    assert!(refill.start().is_none());
    refill.clear();
    let new = refill.start().unwrap();
    assert!(!refill.finish(old));
    assert!(refill.start().is_none());
    assert!(refill.finish(new));
    assert!(refill.start().is_some());
}

fn mark_group(buttons: &[(String, gtk::Button)], current: &str) {
    for (val, b) in buttons {
        b.set_widget_name(if val == current { "active" } else { "" });
    }
}

fn build_group(
    parent: &gtk::Box,
    title: &str,
    options: &[(&str, &str)],
    lang: usize,
    on_pick: impl Fn(String) + 'static,
) -> Vec<(String, gtk::Button)> {
    let heading = gtk::Label::new(Some(&popup::tr(lang, title)));
    heading.set_widget_name("heading");
    heading.set_xalign(0.);
    heading.set_margin_top(6);
    parent.pack_start(&heading, false, false, 0);

    let row = gtk::Box::new(Horizontal, 4);
    row.set_widget_name("filters");
    let cb = Rc::new(on_pick);
    let mut out = Vec::with_capacity(options.len());
    for &(value, label) in options {
        let cb = cb.clone();
        let val = value.to_owned();
        let b = button(&popup::tr(lang, label), move || cb(val.clone()));
        row.pack_start(&b, false, false, 0);
        out.push((value.to_owned(), b));
    }
    parent.pack_start(&row, false, false, 2);
    out
}

impl App {
    pub(super) fn ym_wave_open(self: &Rc<Self>) {
        if !self.services.signed_in(YM) {
            self.lib.request_id();
            self.lib.show_page(vec![], "My Wave");
            self.status("Sign in to Yandex Music to listen to My Wave.");
            return;
        }
        self.remote("wave", vec![], "My Wave", false);
    }

    pub(super) fn ym_wave_settings(self: &Rc<Self>) {
        if !self.services.signed_in(YM) {
            self.status("Sign in to Yandex Music to change My Wave settings.");
            return;
        }
        if let Some(d) = lists::shown(WINDOW_NAME) {
            d.present();
            return;
        }
        let lang = self.language();
        let tr = |s: &str| popup::tr(lang, s);
        let w = lists::Rows::new(self, WINDOW_NAME, 460, 290);
        let body = gtk::Box::new(Vertical, 6);
        body.set_margin(8);

        let desc = gtk::Label::new(Some(&tr(
            "Tune what My Wave plays: pick a mood, character, and language.",
        )));
        desc.set_xalign(0.);
        desc.set_line_wrap(true);
        desc.set_max_width_chars(56);
        body.pack_start(&desc, false, false, 2);

        let state = Rc::new(RefCell::new(Picked::default()));
        let edited = Rc::new(Cell::new(false));
        let mood_btns: Rc<RefCell<Vec<(String, gtk::Button)>>> = Default::default();
        let char_btns: Rc<RefCell<Vec<(String, gtk::Button)>>> = Default::default();
        let lang_btns: Rc<RefCell<Vec<(String, gtk::Button)>>> = Default::default();

        let (st, mb, dirty) = (state.clone(), mood_btns.clone(), edited.clone());
        let m = build_group(&body, "Mood", &MOODS, lang, move |val| {
            dirty.set(true);
            st.borrow_mut().mood = val.clone();
            mark_group(&mb.borrow(), &val);
        });
        mark_group(&m, "");
        mood_btns.replace(m);

        let (st, cb, dirty) = (state.clone(), char_btns.clone(), edited.clone());
        let c = build_group(&body, "Character", &CHARACTERS, lang, move |val| {
            dirty.set(true);
            st.borrow_mut().character = val.clone();
            mark_group(&cb.borrow(), &val);
        });
        mark_group(&c, "");
        char_btns.replace(c);

        let (st, lb, dirty) = (state.clone(), lang_btns.clone(), edited.clone());
        let l = build_group(&body, "Language", &LANGUAGES, lang, move |val| {
            dirty.set(true);
            st.borrow_mut().language = val.clone();
            mark_group(&lb.borrow(), &val);
        });
        mark_group(&l, "");
        lang_btns.replace(l);

        // Load saved settings asynchronously so the dialog opens right away.
        {
            let (s, st, mb, cb, lb) = (
                self.services.clone(),
                state.clone(),
                mood_btns.clone(),
                char_btns.clone(),
                lang_btns.clone(),
            );
            let dlg = w.d.downgrade();
            let edited = edited.clone();
            self.services.task(
                async move { s.dispatch(YM, "getWaveSettings", vec![]).await },
                move |res| {
                    if dlg.upgrade().is_none() || edited.get() {
                        return;
                    }
                    if let Ok(v) = res {
                        let mood = v["moodEnergy"].as_str().unwrap_or("").to_owned();
                        let character = v["diversity"].as_str().unwrap_or("").to_owned();
                        let language = v["language"].as_str().unwrap_or("").to_owned();
                        mark_group(&mb.borrow(), &mood);
                        mark_group(&cb.borrow(), &character);
                        mark_group(&lb.borrow(), &language);
                        *st.borrow_mut() = Picked {
                            mood,
                            character,
                            language,
                        };
                    }
                },
            );
        }

        let (st, mb, cb, lb) = (
            state.clone(),
            mood_btns.clone(),
            char_btns.clone(),
            lang_btns.clone(),
        );
        w.button(&tr("Reset").to_uppercase(), &tr("Set all options back to Any"), move || {
            edited.set(true);
            *st.borrow_mut() = Picked::default();
            mark_group(&mb.borrow(), "");
            mark_group(&cb.borrow(), "");
            mark_group(&lb.borrow(), "");
        });

        let (a, st, dlg) = (self.clone(), state.clone(), w.d.downgrade());
        w.button(&tr("Apply").to_uppercase(), &tr("Save and refresh My Wave"), move || {
            let picked = st.borrow().clone();
            let payload = json!({
                "moodEnergy": picked.mood,
                "diversity": picked.character,
                "language": picked.language,
            });
            let (app, s, dlg) = (a.clone(), a.services.clone(), dlg.clone());
            a.status("Updating My Wave…");
            a.services.task(
                async move { s.dispatch(YM, "setWaveSettings", vec![payload]).await },
                move |res| match res {
                    Ok(_) => {
                        if let Some(d) = dlg.upgrade() {
                            d.close();
                        }
                        app.flash("MY WAVE UPDATED", 2000);
                        app.status("My Wave settings saved");
                        if app.svc() == YM && app.lib.is_wave() {
                            app.ym_wave_open();
                        }
                    }
                    Err(e) => app.status(&services::explain(&e)),
                },
            );
        });

        let dlg = w.d.downgrade();
        w.button(&tr("Close").to_uppercase(), &tr("Close"), move || {
            if let Some(d) = dlg.upgrade() {
                d.close();
            }
        });

        let area = w.d.content_area();
        area.pack_start(&body, true, true, 0);
        area.pack_start(&w.buttons, false, false, 0);
        w.d.show_all();
    }

    /// Sends trackStarted feedback and fetches the next My Wave batch when the queue runs low.
    pub(super) fn ym_wave_refill(self: &Rc<Self>, t: &Track) {
        if !self.ym_wave_playing.get() || t.service != YM {
            return;
        }
        let s = self.services.clone();
        let tid = t.id.clone();
        self.services.rt.spawn(async move {
            let _ = s
                .dispatch(YM, "waveFeedback", vec![json!("trackStarted"), json!(tid), json!(0.0)])
                .await;
        });

        let upcoming = self.p.borrow().queue.upcoming().len();
        if upcoming > 2 {
            return;
        }
        let Some(serial) = self.ym_wave_refill.start() else { return };
        let last_id = self
            .p
            .borrow()
            .queue
            .tracks
            .last()
            .map(|x| x.id.clone())
            .unwrap_or_else(|| t.id.clone());
        let (a, s) = (self.clone(), self.services.clone());
        self.services.task(
            async move { s.dispatch(YM, "wave", vec![json!(last_id)]).await },
            move |res| {
                if !a.ym_wave_refill.finish(serial) || !a.ym_wave_playing.get() {
                    return;
                }
                if let Ok(v) = res {
                    let mut rows = services::items(YM, &v);
                    let mut p = a.p.borrow_mut();
                    let mut queued: HashSet<_> = p.queue.tracks.iter()
                        .filter(|t| t.service == YM)
                        .map(|t| t.id.clone())
                        .collect();
                    rows.retain(|r| queued.insert(r.id.clone()));
                    if !rows.is_empty() {
                        p.queue.append(rows);
                        drop(p);
                        a.refresh_queue();
                    }
                }
            },
        );
    }

    /// Reports trackFinished or skip feedback when moving away from a My Wave track.
    pub(super) fn ym_wave_left(&self, finished: bool) {
        if !self.ym_wave_playing.get() {
            return;
        }
        let (track_id, played_sec) = {
            let p = self.p.borrow();
            let Some(t) = p.queue.current().filter(|t| t.service == YM) else {
                return;
            };
            let pos_sec = p.time().0 as f64 / 1_000_000_000.0;
            (t.id.clone(), pos_sec)
        };
        if track_id.is_empty() {
            return;
        }
        let kind = if finished { "trackFinished" } else { "skip" };
        let s = self.services.clone();
        self.services.rt.spawn(async move {
            let _ = s
                .dispatch(
                    YM,
                    "waveFeedback",
                    vec![json!(kind), json!(track_id), json!(played_sec)],
                )
                .await;
        });
    }
}
