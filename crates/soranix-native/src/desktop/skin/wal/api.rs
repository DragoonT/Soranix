//! The calls a script may make. Whatever isn't here does nothing: there is no way to files, to the
//! network or to other programs, and none may be added.
use super::{
    low,
    maki::{holds, Cell, Val},
    model::{Go, Row, Wal},
    num,
};
use crate::desktop::skin::{js, picture::round};

/// Those that don't belong to a thing.
fn free(n: &str) -> bool {
    matches!(
        n,
        "messagebox" | "integertostring" | "getskinname" | "getprivateint" | "getmode" | "getskipped" | "getvolume" | "getplayitemlength"
            | "getposition2" | "getstatus" | "getplayitemdisplaytitle" | "getplayitemstring" | "getsonginfotext" | "getleftvumeter"
            | "getrightvumeter" | "geteqpreamp" | "geteq" | "showcurrentlyplayingentry" | "windowmenu" | "getplaylistlength"
            | "getplaylistindex" | "gettimeofday" | "getruntimeversion" | "isdesktopalphaavailable" | "istransparencyavailable"
            | "istransparencysafe" | "islayoutanimationsafe" | "isappactive" | "isvideo" | "isvideofullscreen" | "hasvideosupport"
            | "isminimized" | "iskeydown" | "isloading" | "debugstring" | "getviewportwidth" | "getviewportheight" | "getmonitorwidth"
            | "getmonitorheight" | "getviewportleft" | "getviewporttop" | "getmouseposx" | "getmouseposy"
    )
}
impl Wal {
    /// `None`: the answer comes later (a menu).
    pub(super) fn call(&mut self, p: usize, on: &Val, n: &str, a: &[Val]) -> Option<Cell> {
        if n.starts_with("on") || n.starts_with("fx_on") {
            let v = self.tell_val(on, n, a).v;
            return Some(if v == Val::Null { 0f64.into() } else { v.into() });
        }
        let at = |i: usize| a.get(i).unwrap_or(&Val::Null);
        let word = |i: usize| match at(i) {
            Val::Null => "null".to_owned(),
            v => v.say(),
        };
        let thing = |o: Option<usize>| Cell::from(o.map_or(Val::Null, Val::Obj));
        let zero = Some(Cell::from(0.));
        let o = match on.obj() {
            Some(o) => o,
            None if free(n) => self.live.sys,
            None => return zero,
        };
        let system = self.objs[o].tag == "system";
        let now = self.live.now.clone();
        Some(match n {
            // finding things
            "getscriptgroup" => thing(self.live.progs[p].group),
            "getcontainer" => {
                let name = if system { Some(low(&at(0).say())) } else { self.objs[self.top(o)].win.map(|w| self.live.wins[w].cont.clone()) };
                thing(name.and_then(|n| self.live.boxes.get(&n).copied()))
            }
            "getlayout" => {
                let l = self.objs[o].win.map(|w| self.live.wins[w].o);
                thing(l.filter(|l| low(&at(0).say()) == self.objs[*l].id))
            }
            "getcurlayout" => thing(self.objs[o].win.map(|w| self.live.wins[w].o)),
            "getparentlayout" | "gettopparent" => thing(Some(self.top(o))),
            "getparent" => thing(self.objs[o].p),
            "findobject" | "getobject" => thing(self.get(o, &at(0).say())),
            "enumchildren" => {
                let i = at(0).n();
                thing((i >= 0. && i.fract() == 0.).then(|| self.objs[o].kids.get(i as usize).copied()).flatten())
            }
            "getnumchildren" => (self.objs[o].kids.len() as f64).into(),
            "getid" => {
                let me = &self.objs[o];
                Val::from(me.full("id").unwrap_or(&me.id)).into()
            }
            "getparam" => Val::from(self.live.progs[p].param.as_str()).into(),
            "getname" => Val::from(self.objs[o].get("name").unwrap_or("")).into(),
            // how they look
            "show" | "hide" => {
                self.show(o, n == "show");
                return zero;
            }
            "isvisible" => self.objs[o].vis.into(),
            "isinvalid" => {
                let me = &self.objs[o];
                let image = me.get("image").unwrap_or("").to_owned();
                (matches!(me.tag.as_str(), "animatedlayer" | "layer") && self.pic(&image).is_none()).into()
            }
            "setalpha" => {
                self.objs[o].alpha = num(Some(&at(0).say())).clamp(0., 255.);
                return zero;
            }
            "getalpha" => self.objs[o].alpha.into(),
            "setxmlparam" => {
                let v = at(1).say();
                self.set(o, &at(0).say(), &v);
                self.objs[o].vis_colors = None;
                self.moved(o);
                if low(&at(0).say()) == "text" {
                    self.tell(o, "ontextchanged", &[word(1).into()]);
                }
                return zero;
            }
            "getxmlparam" => Val::from(self.objs[o].get(&low(&at(0).say())).unwrap_or("")).into(),
            "settext" => {
                let t = at(0).say();
                self.objs[o].text = Some(t.clone());
                self.tell(o, "ontextchanged", &[t.into()]);
                return zero;
            }
            "gettext" => Val::from(self.value(o, &now)).into(),
            "setalternatetext" => {
                self.objs[o].alt = Some(at(0).say());
                return zero;
            }
            "gettextwidth" => self.text_width(o, &now).into(),
            "getautowidth" => (self.text_width(o, &now) + 4.).into(),
            // where they are
            "resize" => {
                if self.objs[o].p.is_some() {
                    for k in ["relatx", "relaty", "relatw", "relath", "fitparent"] {
                        self.objs[o].a.insert(k.into(), "0".into());
                    }
                    for (i, k) in ["x", "y", "w", "h"].iter().enumerate() {
                        self.set(o, k, &js::text(round(at(i).num())))
                    }
                    self.moved(o)
                }
                return zero;
            }
            "getleft" => self.at(o).0.into(),
            "gettop" => self.at(o).1.into(),
            "getwidth" | "getguiw" => self.place(o)[2].into(),
            "getheight" | "getguih" => self.place(o)[3].into(),
            "getguix" => self.place(o)[0].into(),
            "getguiy" => self.place(o)[1].into(),
            "clienttoscreenx" | "clienttoscreeny" | "screentoclientx" | "screentoclienty" => at(0).clone().into(),
            "settargetx" | "settargety" | "settargetw" | "settargeth" | "settargeta" => {
                let k = "xywha".find(&n[9..]).unwrap_or(0);
                let aim = &mut self.objs[o].aim;
                aim.retain(|t| t.0 != k);
                aim.push((k, at(0).n()));
                return zero;
            }
            "settargetspeed" => {
                self.objs[o].took = Some(at(0).n().clamp(0., 20.));
                return zero;
            }
            "gototarget" => {
                if self.objs[o].p.is_some() && !self.objs[o].aim.is_empty() {
                    let [x, y, w, h] = self.place(o);
                    let me = &mut self.objs[o];
                    let to = std::mem::take(&mut me.aim);
                    me.go = Some(Go { start: now.clock, ms: me.took.unwrap_or(1.) * 1000., from: [x, y, w, h, me.alpha], to })
                }
                return zero;
            }
            "canceltarget" => {
                self.objs[o].go = None;
                return zero;
            }
            "isgoingtotarget" => self.objs[o].go.is_some().into(),
            // the player's buttons (only while you click)
            "play" | "stop" | "pause" | "next" | "previous" | "eject" if system => {
                if self.hand() {
                    self.act_with(n, None, None)
                }
                return zero;
            }
            // pictures that move, buttons, sliders, the visualizer
            "play" => {
                let me = &mut self.objs[o];
                if me.tag == "animatedlayer" {
                    me.run = true;
                    me.frame = me.f0.unwrap_or(0.);
                    me.since = Some(now.clock)
                }
                return zero;
            }
            "stop" | "pause" => {
                if n == "stop" && self.objs[o].tag == "timer" {
                    self.timer(o, false)
                } else {
                    self.objs[o].run = false
                }
                return zero;
            }
            "setenabled" | "next" | "previous" | "eject" => return zero,
            "setstartframe" => {
                self.objs[o].f0 = Some(at(0).n());
                return zero;
            }
            "setendframe" => {
                self.objs[o].f1 = Some(at(0).n());
                return zero;
            }
            "setspeed" => {
                self.objs[o].speed = at(0).n();
                return zero;
            }
            "setautoreplay" => {
                self.objs[o].again = at(0).yes();
                return zero;
            }
            "gotoframe" => {
                self.objs[o].frame = at(0).n();
                return zero;
            }
            "getlength" => self.frames(o).into(),
            "getcurframe" => round(self.objs[o].frame).into(),
            "isplaying" => self.objs[o].run.into(),
            "getstartframe" => self.objs[o].f0.unwrap_or(0.).into(),
            "getendframe" => match self.objs[o].f1 {
                Some(f) => f.into(),
                None => (self.frames(o) - 1.).into(),
            },
            "getactivated" => f64::from(u8::from(self.state(o, &now) != 0)).into(),
            "setactivated" => {
                let on = at(0).yes();
                if (self.objs[o].on != 0) != on {
                    self.objs[o].on = i32::from(on);
                    self.tell(o, "ontoggle", &[Val::Num(f64::from(u8::from(on)))]);
                }
                return zero;
            }
            "getcurcfgval" => (self.state(o, &now) as f64).into(),
            "leftclick" => {
                self.press(o);
                return zero;
            }
            "getposition" => round(self.slid(o, &now) * 255.).into(),
            "setposition" => {
                self.objs[o].val = Some((at(0).n() / 255.).clamp(0., 1.));
                return zero;
            }
            "setmode" => {
                let mode = [2, 0, 1][Some(at(0).n()).filter(|n| *n == 1. || *n == 2.).unwrap_or(0.) as usize];
                self.vis_mode(mode);
                return zero;
            }
            "getmode" => [1., 2., 0.][now.vis_mode.min(2) as usize].into(),
            // timers, menus, lists, maps
            "setdelay" => {
                let ms = Some(at(0).n()).filter(|n| *n != 0.).unwrap_or(1000.).max(20.);
                self.objs[o].ms = ms;
                if self.objs[o].due.is_some() {
                    self.timer(o, true)
                }
                return zero;
            }
            "getdelay" => self.objs[o].ms.into(),
            "start" => {
                if self.objs[o].tag == "timer" {
                    self.timer(o, true)
                }
                return zero;
            }
            "isrunning" => self.objs[o].due.is_some().into(),
            "getskipped" => 0f64.into(),
            "addcommand" | "addseparator" | "addsubmenu" | "additem" => {
                let row = match n {
                    "addcommand" => Some(Row::Say { label: word(0), id: at(1).n(), check: at(2).yes(), off: at(3).yes() }),
                    "addseparator" => Some(Row::Line),
                    "additem" => (self.objs[o].tag == "list").then(|| Row::Thing(at(0).clone())),
                    _ => at(0).obj().filter(|m| holds(&self.objs[*m])).map(|of| Row::More { label: word(1), of }),
                };
                let me = &mut self.objs[o];
                let most = if n == "additem" { 2000 } else { 200 };
                if let Some(row) = row.filter(|_| holds(me) && me.items.len() < most) {
                    me.items.push(row)
                }
                return zero;
            }
            "getnumcommands" | "getnumitems" => (self.objs[o].items.len() as f64).into(),
            "popatmouse" | "popatxy" => {
                if self.menu(o) {
                    return None;
                }
                (-1f64).into()
            }
            "enumitem" => {
                let i = at(0).n();
                match self.objs[o].items.get(i as usize).filter(|_| i >= 0. && i.fract() == 0.) {
                    Some(Row::Thing(v)) if *v != Val::Null => v.clone().into(),
                    _ => 0f64.into(),
                }
            }
            "removeall" => {
                self.objs[o].items.clear();
                return zero;
            }
            "removeitem" => {
                let (i, items) = (at(0).n().trunc(), &mut self.objs[o].items);
                let i = if i < 0. { (items.len() as f64 + i).max(0.) } else { i } as usize;
                if i < items.len() {
                    items.remove(i);
                }
                return zero;
            }
            "finditem" => {
                let is = |r: &Row| matches!(r, Row::Thing(v) if v == at(0));
                self.objs[o].items.iter().position(is).map_or(-1., |i| i as f64).into()
            }
            "loadmap" => {
                self.objs[o].map = self.pic(&at(0).say());
                return zero;
            }
            "inregion" | "getvalue" => {
                let (x, y) = (js::int(at(0).n()), js::int(at(1).n()));
                let px = self.objs[o].map.as_ref().filter(|m| x >= 0 && y >= 0 && x < m.w && y < m.h).map(|m| {
                    let i = (y as usize * m.w as usize + x as usize) * 4;
                    (m.px[i], m.px[i + 3])
                });
                match px {
                    Some((red, _)) if n == "getvalue" => (red as f64).into(),
                    Some((_, a)) if a > 0 => 1f64.into(),
                    _ => 0f64.into(),
                }
            }
            // the player
            "getvolume" => round(now.vol * 2.55).into(),
            "setvolume" => {
                if self.hand() {
                    self.volume(at(0).n() / 2.55)
                }
                return zero;
            }
            "getplayitemlength" => if now.has() { round(now.dur) } else { 0. }.into(),
            "getposition2" => now.pos.into(),
            "getstatus" => match now.state {
                super::draw::State::Playing => 1f64,
                super::draw::State::Paused => -1.,
                super::draw::State::Stopped => 0.,
            }
            .into(),
            "getplayitemdisplaytitle" | "getplayitemstring" => Val::from(now.song(false)).into(),
            "getplayitemmetadatastring" => Val::from(match low(&at(0).say()).as_str() {
                "title" => now.name.as_str(),
                "artist" => &now.artist,
                "album" => &now.album,
                _ => "",
            })
            .into(),
            "getsonginfotext" => Val::from(now.info()).into(),
            "getleftvumeter" | "getrightvumeter" => round(now.loud * 255.).into(),
            "geteqband" => {
                let i = at(0).n();
                let band = (i >= 0. && i.fract() == 0.)
                    .then(|| (i as usize).checked_add(1).and_then(|idx| now.eq.get(idx)))
                    .flatten();
                round(band.copied().unwrap_or(0.) / 12. * 127.).into()
            }
            "geteqpreamp" => round(now.eq[0] / 12. * 127.).into(),
            "geteq" => f64::from(u8::from(now.eq_on)).into(),
            "showcurrentlyplayingentry" => {
                self.live.acts.push(super::live::Act::SongInfo);
                return zero;
            }
            "windowmenu" => {
                if self.hand() {
                    self.live.acts.push(super::live::Act::MainMenu)
                }
                return zero;
            }
            "getplaylistlength" => (now.list.0 as f64).into(),
            "getplaylistindex" => (now.list.1 as f64).into(),
            // numbers and words
            "integertostring" => Val::from(js::text(at(0).n().trunc())).into(),
            "stringtointeger" => Some(js::parse_int(&word(0))).filter(|n| !n.is_nan()).unwrap_or(0.).into(),
            "floattostring" => Val::from(js::fixed(at(0).n(), js::int(at(1).n()).clamp(0, 10) as usize)).into(),
            "stringtofloat" => Some(js::parse_float(&word(0))).filter(|n| !n.is_nan()).unwrap_or(0.).into(),
            "integertotime" | "integertolongtime" => Val::from(super::draw::minutes(at(0).n().max(0.))).into(),
            "strlen" => (js::len(&word(0)) as f64).into(),
            "strleft" => Val::from(js::slice(&word(0), 0, at(1).n().max(0.) as usize)).into(),
            "strright" => {
                let (s, n) = (word(0), at(1).n());
                let len = js::len(&s);
                Val::from(if n >= 1. { js::slice(&s, len.saturating_sub(n as usize), len) } else { String::new() }).into()
            }
            "strmid" => {
                let (s, from, n) = (word(0), at(1).n().trunc(), at(2).n().max(0.) as usize);
                let len = js::len(&s);
                let from = if from < 0. { (len as f64 + from).max(0.) } else { from } as usize;
                Val::from(js::slice(&s, from, from.saturating_add(n))).into()
            }
            "strlower" => Val::from(word(0).to_lowercase()).into(),
            "strupper" => Val::from(word(0).to_uppercase()).into(),
            "strsearch" => (js::find(&word(0).to_lowercase(), &word(1).to_lowercase(), 0) as f64).into(),
            "gettoken" => {
                let (s, by, i) = (word(0), word(1), at(2).n());
                let by = if by.is_empty() { "\0".into() } else { by };
                let part = (i >= 0. && i.fract() == 0.).then(|| s.split(by.as_str()).nth(i as usize)).flatten();
                Val::from(part.unwrap_or("")).into()
            }
            "random" => {
                let most = Some(at(0).n()).filter(|n| *n != 0.).unwrap_or(1.).max(1.);
                (self.live.random() * most).floor().into()
            }
            "frac" => (at(0).num() - at(0).num().trunc()).into(),
            "sin" => at(0).num().sin().into(),
            "cos" => at(0).num().cos().into(),
            "translate" => Val::from(at(0).say()).into(),
            "gettimeofday" => (js::int(round(now.clock)) as f64).into(),
            // Winamp itself, and what the skin wants kept (numbers and short words, by skin)
            "getruntimeversion" => 5.666.into(),
            "getskinname" => Val::from(self.name.rsplit_once('.').map_or(self.name.as_str(), |n| n.0)).into(),
            "isdesktopalphaavailable" | "istransparencyavailable" | "istransparencysafe" | "islayoutanimationsafe" | "isappactive" => 1f64.into(),
            "isvideo" | "isvideofullscreen" | "hasvideosupport" | "isminimized" | "iskeydown" | "isloading" | "messagebox" | "debugstring" => {
                return zero;
            }
            "getviewportwidth" | "getmonitorwidth" => round(self.live.screen.0).into(),
            "getviewportheight" | "getmonitorheight" => round(self.live.screen.1).into(),
            "getviewportleft" | "getviewporttop" => return zero,
            "getmouseposx" => self.live.mouse.0.into(),
            "getmouseposy" => self.live.mouse.1.into(),
            "getprivateint" | "getprivatestring" => {
                let kept = self.live.kept.get(&format!("{}/{}", word(0), word(1))).cloned();
                match kept {
                    Some(v @ Val::Num(_)) if n == "getprivateint" => v.into(),
                    Some(v @ Val::Str(_)) if n == "getprivatestring" => v.into(),
                    _ => at(2).clone().into(),
                }
            }
            "setprivateint" | "setprivatestring" => {
                let k = js::slice(&format!("{}/{}", word(0), word(1)), 0, 120);
                let v = if n == "setprivateint" { Val::Num(at(2).n().trunc()) } else { js::slice(&word(2), 0, 200).into() };
                self.live.keep(&k, v);
                return zero;
            }
            "newitem" | "getitembyguid" | "getitem" => self.named_thing("cfg", word(0), "").into(),
            "newattribute" | "getattribute" => {
                let id = format!("{}/{}", self.objs[o].id, word(0));
                let was = if n == "newattribute" { at(1).say() } else { String::new() };
                self.named_thing("attr", id, &was).into()
            }
            "getdata" => {
                let me = &self.objs[o];
                let kept = self.live.kept.get(&me.id).map(Val::say);
                Val::from(if me.tag == "attr" { kept.unwrap_or(me.was.clone()) } else { String::new() }).into()
            }
            "setdata" => {
                if self.objs[o].tag == "attr" {
                    let id = self.objs[o].id.clone();
                    self.live.keep(&id, js::slice(&word(0), 0, 200).into());
                    self.tell(o, "ondatachanged", &[]);
                }
                return zero;
            }
            "switchtolayout" => {
                if let Some(w) = self.objs[o].win.filter(|_| self.hand()) {
                    let cont = self.live.wins[w].cont.clone();
                    self.switch(&cont, &at(0).say());
                }
                return zero;
            }
            _ => {
                #[cfg(test)]
                if !self.live.said.iter().any(|s| s == n) {
                    self.live.said.push(n.into())
                }
                return zero;
            }
        })
    }
    fn named_thing(&mut self, tag: &str, id: String, was: &str) -> Val {
        if !self.has_room() {
            return Val::Null;
        }
        let o = self.made(tag);
        self.objs[o].id = id;
        self.objs[o].was = was.into();
        Val::Obj(o)
    }
    fn show(&mut self, o: usize, on: bool) {
        if self.objs[o].vis != on {
            self.objs[o].vis = on;
            self.tell(o, "onsetvisible", &[Val::Num(f64::from(u8::from(on)))]);
        }
    }
    /// A script's own menu, where the mouse is. `false`: there is none to show.
    fn menu(&mut self, o: usize) -> bool {
        use super::live::{Act, Item};
        fn rows(w: &Wal, o: usize, deep: usize) -> Vec<Item> {
            let row = |r: &Row| match r {
                Row::Line => Item::Line,
                Row::Say { label, id, check, off } => Item::Say { label: label.clone(), id: *id, check: *check, off: *off },
                Row::More { label, of } if deep <= 6 => Item::More { label: label.clone(), rows: rows(w, *of, deep + 1) },
                Row::More { label, .. } => Item::Say { label: label.clone(), id: -1., check: false, off: true },
                Row::Thing(v) => Item::Say { label: v.say(), id: -1., check: false, off: true },
            };
            w.objs[o].items.iter().map(row).collect()
        }
        if !self.hand() || self.objs[o].items.is_empty() {
            return false;
        }
        let all = rows(self, o, 0);
        self.live.acts.push(Act::Menu(all));
        true
    }
}
