//! What a script of the skin sees: the things of its window, and the player as Windows Media Player
//! showed it. Whatever isn't in here isn't there for it.
use super::{
    run::{method, Host, Val, World},
    *,
};

/// A window of the skin as its scripts see it.
pub struct See<'a> {
    pub w: &'a mut Wmz,
    pub v: usize,
}
#[rustfmt::skip]
const STATES: &[&str] = &[
    "osundefined", "osplaylistchanging", "osplaylistlocating", "osplaylistconnecting", "osplaylistloading", "osplaylistopening",
    "osplaylistopennomedia", "osplaylistchanged", "osmediachanging", "osmedialocating", "osmediaconnecting", "osmedialoading",
    "osmediaopening", "osmediaopen", "osbegincodecacquisition", "osendcodecacquisition", "osbeginlicenseacquisition",
    "osendlicenseacquisition", "osbeginindividualization", "osendindividualization", "osmediawaiting", "osopeningunknownurl",
];
#[rustfmt::skip]
const PLAYS: &[&str] = &[
    "psundefined", "psstopped", "pspaused", "psplaying", "psscanforward", "psscanreverse", "psbuffering", "pswaiting", "psmediaended",
    "pstransitioning", "psready", "psreconnecting",
];
fn anything(k: &str) -> bool {
    matches!(k, "moveto" | "slideto" | "movesizeto" | "alphablendto" | "setcolumnresizemode" | "focus")
}
/// What only some things can do.
fn own(tag: &str, k: &str) -> bool {
    match tag {
        "effects" => matches!(
            k,
            "effecttitle" | "presettitle" | "effecttype" | "next" | "previous" | "nexteffect" | "previouseffect" | "nextpreset" | "previouspreset" | "settings"
        ),
        "equalizersettings" => {
            matches!(k, "presettitle" | "speakername" | "reset" | "nextpreset" | "previouspreset" | "nextspeakertype" | "gainlevels")
        }
        "videosettings" => k == "reset",
        "listbox" => matches!(k, "appenditem" | "deleteall" | "getitem" | "insertitem"),
        "popup" => matches!(k, "appenditem" | "deleteall" | "getitem" | "insertitem" | "show"),
        "view" => matches!(k, "close" | "minimize" | "returntomediacenter" | "size" | "maximize" | "restore" | "focusobject"),
        _ => false,
    }
}
/// What the player's things can do.
fn host_can(h: Host, k: &str) -> bool {
    match h {
        Host::Now | Host::Row(_) => matches!(
            k,
            "getiteminfo" | "setiteminfo" | "getattributename" | "isidentical" | "isreadonlyitem" | "getiteminfobyatom" | "getmarkername" | "getmarkertime"
        ),
        Host::List => matches!(k, "item" | "getiteminfo" | "attributename" | "setiteminfo" | "clear" | "isidentical"),
        Host::Empty => matches!(k, "item" | "getattributestringcollection" | "getiteminfo"),
        Host::Controls => matches!(
            k,
            "play" | "pause" | "stop" | "next" | "previous" | "fastforward" | "fastreverse" | "isavailable" | "playitem" | "step"
        ),
        Host::Settings => matches!(k, "isavailable" | "getmode" | "setmode"),
        Host::Network => matches!(k, "getproxysettings" | "getproxyname"),
        Host::Drive => k == "eject",
        Host::Drives => matches!(k, "item" | "getbydrivespecifier"),
        Host::Library => matches!(
            k,
            "item" | "getall" | "getbyattribute" | "getbyname" | "getmediaatom" | "getbyauthor" | "getbyalbum" | "getbygenre" | "add" | "setdeleted"
                | "isdeleted" | "newplaylist" | "getbydrivespecifier"
        ),
        Host::Player => matches!(k, "launchurl" | "close" | "openplayer" | "newplaylist" | "newmedia"),
        Host::Dvd => k == "isavailable",
        Host::Error => matches!(k, "clearerrorqueue" | "webhelp" | "item"),
        Host::Theme => matches!(
            k,
            "loadpreference" | "savepreference" | "openview" | "openviewrelative" | "closeview" | "opendialog" | "playsound" | "loadstring" | "logstring"
                | "showhelp" | "showerrordialog"
        ),
        Host::Thing(_) | Host::Event | Host::Center | Host::Captions => false,
    }
}
fn known(k: &str) -> Val {
    let at = STATES.iter().position(|s| *s == k).or_else(|| PLAYS.iter().position(|s| *s == k));
    at.map_or(Val::Undef, |i| Val::Num(i as f64))
}
impl World for See<'_> {
    fn name(&mut self, id: &str) -> Val {
        let k = id.to_lowercase();
        let v = self.w.view(self.v);
        if let Some(o) = v.ids.get(&k) {
            return Val::Host(Host::Thing(*o));
        }
        match k.as_str() {
            "view" => Val::Host(Host::Thing(v.o)),
            "event" => Val::Host(Host::Event),
            "player" => Val::Host(Host::Player),
            "theme" => Val::Host(Host::Theme),
            "mediacenter" => Val::Host(Host::Center),
            k => known(k),
        }
    }
    fn get(&mut self, h: Host, k: &str) -> Val {
        match h {
            Host::Thing(o) => self.w.get(o, k),
            Host::Event => self.event(k),
            h if host_can(h, k) => method(h, k),
            h => self.w.host_get(h, k),
        }
    }
    fn set(&mut self, h: Host, k: &str, v: Val) {
        let w = &mut *self.w;
        match (h, k) {
            (Host::Thing(o), _) => w.put(o, k, v),
            (Host::Controls, "currentposition") => w.seek(num(&v)),
            (Host::Settings, "volume") => w.volume(num(&v)),
            (Host::Settings, "mute") if (w.now.vol == 0.) != is(&v) => w.act("mute"),
            (Host::Settings, "balance") => w.balance(num(&v)),
            (Host::Theme, "currentviewid") => w.later("go", &text(&v)),
            (Host::Center, "effectpreset") => w.look_set(&v),
            (Host::Center, _) if w.center.len() < 60 || w.center.contains_key(k) => {
                let v = if matches!(v, Val::Obj(_) | Val::Host(_)) { "".into() } else { v };
                w.center.insert(k.into(), v);
            }
            _ => {}
        }
    }
    fn call(&mut self, h: Host, k: &str, a: &[Val]) -> Val {
        match h {
            Host::Thing(o) => self.w.call(o, k, a),
            h => self.w.host_call(h, k, a),
        }
    }
    fn title(&self, h: Host) -> String {
        match h {
            Host::Thing(o) => {
                let o = &self.w.things[o];
                if o.id.is_empty() { o.tag.clone() } else { o.id.clone() }
            }
            _ => "[object]".into(),
        }
    }
    fn random(&mut self) -> f64 {
        if self.w.seed == 0 {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            self.w.seed = now.map_or(7, |t| t.as_nanos() as u64) | 1
        }
        let s = &mut self.w.seed;
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        (*s >> 11) as f64 / (1u64 << 53) as f64
    }
}
impl See<'_> {
    fn event(&mut self, k: &str) -> Val {
        let screen = self.w.screen;
        let v = self.w.view(self.v);
        Val::Num(match k {
            "clientx" | "x" | "screenx" => v.mouse.0,
            "clienty" | "y" | "screeny" => v.mouse.1,
            "offsetx" => v.inner.0,
            "offsety" => v.inner.1,
            "screenwidth" => screen.0,
            "screenheight" => screen.1,
            "keycode" => 0.,
            "button" => 1.,
            "shiftkey" | "ctrlkey" | "altkey" => return false.into(),
            "srcelement" => return v.src.map_or(Val::Null, |o| Val::Host(Host::Thing(o))),
            "fromelement" | "toelement" => return Val::Null,
            _ => return Val::Undef,
        })
    }
}
impl Wmz {
    pub(super) fn center() -> IndexMap<String, Val> {
        let all: [(&str, Val); 7] = [
            ("effecttype", "Bars".into()),
            ("videozoom", 100f64.into()),
            ("videostretchtofit", true.into()),
            ("videoshrinktofit", true.into()),
            ("contrastmode", false.into()),
            ("showeffects", true.into()),
            ("showtitles", true.into()),
        ];
        all.into_iter().map(|(k, v)| (k.into(), v)).collect()
    }

    // ---- the player

    /// Only while you are clicking on the skin yourself, and never while its picture is made.
    pub(super) fn hand(&self) -> bool {
        self.live && self.player.is_some() && self.hand.is_some_and(|t| self.now.clock - t < 900.)
    }
    fn when(&mut self, act: Act) {
        if self.hand() {
            self.acts.push(act)
        }
    }
    pub(super) fn can(&self, what: &str) -> bool {
        let playing = self.now.state == State::Playing;
        match what {
            "play" => !playing,
            "pause" | "fastforward" | "fastreverse" => playing,
            "stop" | "currentposition" => self.now.state != State::Stopped,
            "next" | "previous" | "currentitem" | "volume" | "mute" | "balance" | "shuffle" | "loop" => true,
            _ => false,
        }
    }
    fn mode(&self, k: &str) -> bool {
        match k {
            "shuffle" => self.now.shuffle,
            "loop" => self.now.repeat,
            _ => false,
        }
    }
    pub(super) fn act(&mut self, what: &str) {
        let playing = self.now.state == State::Playing;
        match what {
            "play" if !playing => self.when(Act::Press("play")),
            "pause" if playing => self.when(Act::Press("pause")),
            "stop" => self.when(Act::Press("stop")),
            "next" => self.when(Act::Press("next")),
            "previous" => self.when(Act::Press("prev")),
            "eject" => self.when(Act::Press("eject")),
            "minimize" => self.when(Act::Minimize),
            "close" => self.leave(),
            "mute" => {
                self.when(Act::Mute);
                if self.hand() && self.now.vol > 0. {
                    self.now.vol = 0.
                }
            }
            "shuffle" => {
                self.when(Act::Shuffle);
                self.now.shuffle ^= self.hand()
            }
            "loop" => {
                self.when(Act::Repeat);
                self.now.repeat |= self.hand()
            }
            "fastforward" => self.seek(self.now.at + 10.),
            "fastreverse" => self.seek(self.now.at - 10.),
            "return" => self.when(Act::Open("lib")),
            _ => {}
        }
    }
    /// The skin closes the player. Media Player was gone then, but Soranix may only go to the tray.
    /// Many skins note "exit" for themselves and close when they next look at the note, so once back
    /// every click closed the player again: it closes once, and the skin starts afresh.
    pub(super) fn leave(&mut self) {
        if self.hand() && !self.left {
            self.left = true;
            self.hand = None;
            self.acts.push(Act::Leave)
        }
    }
    pub(super) fn seek(&mut self, s: f64) {
        let len = self.now.song.as_ref().map_or(0., |s| s.len);
        if self.hand() && len > 0. {
            let s = s.min(len - 0.5).max(0.);
            self.now.at = s;
            self.acts.push(Act::Seek(s / len, true))
        }
    }
    pub(super) fn volume(&mut self, v: f64) {
        if self.hand() {
            self.now.vol = v.clamp(0., 100.);
            self.acts.push(Act::Volume(self.now.vol))
        }
    }
    pub(super) fn balance(&mut self, v: f64) {
        if self.hand() {
            self.now.pan = crate::desktop::skin::picture::round(v).clamp(-100., 100.);
            self.acts.push(Act::Balance(self.now.pan))
        }
    }
    pub(super) fn look_next(&mut self, d: i64) {
        let n = self.now.looks.len() as i64;
        if self.hand() && n > 0 {
            self.now.look = (self.now.look as i64 + d).rem_euclid(n) as usize;
            self.acts.push(Act::Look(self.now.look))
        }
    }
    pub(super) fn look_set(&mut self, v: &Val) {
        let n = crate::desktop::skin::picture::round(num(v));
        if self.hand() && n >= 0. && (n as usize) < self.now.looks.len() && n as usize != self.now.look {
            self.now.look = n as usize;
            self.acts.push(Act::Look(self.now.look))
        }
    }
    fn preset_next(&mut self, d: i64) {
        let n = self.now.presets.len() as i64;
        if self.hand() && n > 0 {
            let i = (self.preset.map_or(-1, |p| p as i64) + d).rem_euclid(n) as usize;
            self.preset = Some(i);
            self.bands(self.now.presets[i].1)
        }
    }
    fn bands(&mut self, eq: [f64; 10]) {
        for (i, v) in eq.iter().enumerate() {
            if self.now.eq[i] != *v {
                self.acts.push(Act::Band(i + 1, *v))
            }
        }
        self.now.eq = eq
    }
    fn eq_get(&self, k: &str) -> Val {
        if let Some(n) = k.strip_prefix("gainlevel").filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
            let v = n.parse::<usize>().ok().and_then(|n| self.now.eq.get(n.wrapping_sub(1))).copied().unwrap_or(0.);
            return Val::Num(crate::desktop::skin::picture::round(v * 14. / 12. * 10.) / 10.);
        }
        match k {
            "bypass" => (!self.now.eq_on).into(),
            "enable" => self.now.eq_on.into(),
            "currentpresettitle" => self.preset.and_then(|p| self.now.presets.get(p)).map_or("Custom".into(), |p| p.0.as_str().into()),
            "currentpreset" => Val::Num(self.preset.unwrap_or(0) as f64),
            "presetcount" => Val::Num(self.now.presets.len() as f64),
            _ => Val::Undef,
        }
    }
    pub(super) fn eq_set(&mut self, k: &str, v: &Val) -> bool {
        if let Some(n) = k.strip_prefix("gainlevel").and_then(|n| n.parse::<usize>().ok()) {
            if (1..=10).contains(&n) && self.hand() {
                let v = (crate::desktop::skin::picture::round(num(v) * 12. / 14. * 10.) / 10.).clamp(-12., 12.);
                self.now.eq[n - 1] = v;
                self.acts.push(Act::Band(n, v))
            }
            return true;
        }
        if k != "bypass" && k != "enable" {
            return false;
        }
        if self.hand() && self.now.eq_on != ((k == "enable") == is(v)) {
            self.now.eq_on = !self.now.eq_on;
            self.acts.push(Act::EqOn)
        }
        true
    }
    pub(super) fn effects_get(&self, k: &str) -> Option<Val> {
        Some(match k {
            "currenteffecttitle" => "Soranix".into(),
            "currentpresettitle" => self.look_name(self.now.look),
            "currenteffect" => Val::Num(0.),
            "currentpreset" => Val::Num(self.now.look as f64),
            "currenteffecttype" => "Bars".into(),
            "currenteffectpresetcount" => Val::Num(self.now.looks.len() as f64),
            _ => return None,
        })
    }
    fn look_name(&self, i: usize) -> Val {
        self.now.looks.get(i).map_or("", String::as_str).into()
    }

    // ---- the things of the window

    pub(super) fn get(&mut self, o: usize, k: &str) -> Val {
        let tag = self.things[o].tag.clone();
        if anything(k) || own(&tag, k) {
            return method(Host::Thing(o), k);
        }
        let v = match tag.as_str() {
            "view" => match k {
                "screenx" | "screeny" => Val::Num(0.),
                "title" => {
                    let me = &self.things[o];
                    let own = me.v.get(k).filter(|v| !v.none()).map(text);
                    own.or_else(|| me.a.get(k).cloned()).unwrap_or_default().into()
                }
                "theme" => Val::Host(Host::Theme),
                "focusobjectid" => "".into(),
                "maximized" => false.into(),
                _ => Val::Undef,
            },
            "equalizersettings" => self.eq_get(k),
            "effects" => self.effects_get(k).unwrap_or(Val::Undef),
            "playlist" if k == "itemcount" => Val::Num(self.now.rows.len() as f64),
            _ => Val::Undef,
        };
        if !matches!(v, Val::Undef) {
            return v;
        }
        match k {
            "width" | "height" => return Val::Num(self.size(o, k)),
            "textwidth" => return Val::Num(self.text_width(o).ceil()),
            "id" => return self.things[o].id.as_str().into(),
            "value" if tag == "slider" && !self.has(o, k) => return Val::Num(self.auto(o)),
            _ => {}
        }
        let v = self.val(o, k);
        if !matches!(v, Val::Undef) {
            return v;
        }
        match (tag.as_str(), k) {
            ("videosettings", "brightness" | "contrast" | "saturation" | "hue") => Val::Num(0.),
            ("equalizersettings", "currentspeakername") => "Normal".into(),
            ("equalizersettings", "trubasslevel" | "wowlevel" | "splinetension" | "crossfadewindow") => Val::Num(0.),
            ("equalizersettings", "crossfade" | "normalization" | "enhancedaudio" | "enablesplinetension") => false.into(),
            ("listbox" | "popup", "itemcount") => Val::Num(self.things[o].items.len() as f64),
            ("listbox" | "popup", "selecteditem") => Val::Num(-1.),
            _ => start(k),
        }
    }
    pub(super) fn call(&mut self, o: usize, k: &str, a: &[Val]) -> Val {
        let n = |i: usize| a.get(i).map_or(0., num);
        let words = |i: usize| a.get(i).map_or("undefined".into(), said);
        let tag = self.things[o].tag.clone();
        match (tag.as_str(), k) {
            (_, "moveto" | "slideto") => self.glide(o, &[("left", n(0)), ("top", n(1))], n(2), "onendmove"),
            (_, "movesizeto") => {
                self.glide(o, &[("left", n(0)), ("top", n(1)), ("width", n(2)), ("height", n(3))], n(4), "onendmove")
            }
            (_, "alphablendto") => self.glide(o, &[("alphablend", n(0).clamp(0., 255.))], n(1), "onendalphablend"),
            ("effects", "effecttitle") => return "Soranix".into(),
            ("effects", "effecttype") => return "Bars".into(),
            ("effects", "presettitle") => return if n(0) < 0. { "".into() } else { self.look_name(n(0) as usize) },
            ("effects", "next" | "nexteffect" | "nextpreset") => self.look_next(1),
            ("effects", "previous" | "previouseffect" | "previouspreset") => self.look_next(-1),
            ("effects", "settings") => self.when(Act::Open("vz")),
            ("equalizersettings", "presettitle") => {
                let p = self.now.presets.get(n(0).max(0.) as usize).filter(|_| n(0) >= 0.);
                return p.map_or("", |p| p.0.as_str()).into();
            }
            ("equalizersettings", "speakername") => return "Normal".into(),
            ("equalizersettings", "reset") if self.hand() => self.bands([0.; 10]),
            ("equalizersettings", "nextpreset") => self.preset_next(1),
            ("equalizersettings", "previouspreset") => self.preset_next(-1),
            ("equalizersettings", "gainlevels") => {
                let i = a.first().map_or(1., |v| num_or(v, 1.));
                return self.get(o, &format!("gainlevel{}", js::text(i)));
            }
            ("listbox" | "popup", "getitem") => {
                let item = self.things[o].items.get(n(0).max(0.) as usize).filter(|_| n(0) >= 0.);
                return item.map_or("", String::as_str).into();
            }
            ("listbox" | "popup", _) => {
                let t = words(usize::from(k == "insertitem"));
                let items = &mut self.things[o].items;
                match k {
                    "deleteall" => items.clear(),
                    "appenditem" if items.len() < 500 => items.push(t),
                    "insertitem" if items.len() < 500 => items.insert((n(0).max(0.) as usize).min(items.len()), t),
                    _ => {}
                }
            }
            ("view", "minimize") => self.when(Act::Minimize),
            ("view", "returntomediacenter") => self.act("return"),
            ("view", "close") if self.hand() => {
                let v = self.things[o].view;
                if Some(v) == self.base || Some(v) == self.player {
                    self.leave()
                } else {
                    let id = self.view(v).id.clone();
                    self.later("close", &id)
                }
            }
            _ => {}
        }
        Val::Undef
    }

    // ---- the player's things

    /// A song that a script asked for: the one that plays, or one of the list.
    fn song(&self, h: Host) -> Option<Song> {
        let own = || self.now.song.clone();
        let Host::Row(i) = h else { return own() };
        let row = usize::try_from(i).ok().and_then(|i| self.now.rows.get(i));
        let row = row.map(|r| Song { name: r.name.clone(), artist: r.artist.clone(), len: r.len, ..Default::default() });
        if i == 0 { row.or_else(own) } else { row }
    }
    fn host_get(&mut self, h: Host, k: &str) -> Val {
        let now = &self.now;
        let n = |v: f64| Val::Num(v);
        let host = Val::Host;
        match (h, k) {
            (Host::Now | Host::Row(_), _) => {
                let song = self.song(h);
                match k {
                    "name" => song.map_or(String::new(), |s| s.name).into(),
                    "duration" => n(song.map_or(0., |s| s.len)),
                    "durationstring" => clock(song.map_or(0., |s| s.len)).into(),
                    "sourceurl" => "".into(),
                    "imagesourcewidth" | "imagesourceheight" | "attributecount" | "markercount" => n(0.),
                    _ => Val::Undef,
                }
            }
            (Host::List, "count") => n(if now.rows.is_empty() { u8::from(now.song.is_some()) as f64 } else { now.rows.len() as f64 }),
            (Host::List, "name") => "Soranix".into(),
            (Host::List, "attributecount") => n(0.),
            (Host::Empty, "count") => n(0.),
            (Host::Empty, "name") => "".into(),
            (Host::Controls, "currentposition") => n(now.at),
            (Host::Controls, "currentpositionstring") => clock(now.at).into(),
            (Host::Controls, "currentitem") => host(Host::Now),
            (Host::Controls, "currentmarker") => n(0.),
            (Host::Settings, "volume") => n(now.vol),
            (Host::Settings, "mute") => (now.vol == 0.).into(),
            (Host::Settings, "balance") => n(now.pan),
            (Host::Settings, "rate" | "playcount") => n(1.),
            (Host::Settings, "autostart") => true.into(),
            (Host::Settings, "enableerrordialogs" | "invokeurls") => false.into(),
            (Host::Settings, "baseurl" | "defaultframe") => "".into(),
            (Host::Network, "bufferingprogress" | "receptionquality") => n(100.),
            (Host::Network, "downloadprogress") => n(if now.state == State::Stopped { 0. } else { 100. }),
            (Host::Network, "bitrate") => n(if now.state == State::Playing { 320_000. } else { 0. }),
            (Host::Network, "bandwidth" | "maxbitrate") => n(320_000.),
            (Host::Network, "sourceprotocol") => "".into(),
            (
                Host::Network,
                "bufferingcount" | "lostpackets" | "receivedpackets" | "recoveredpackets" | "framerate" | "encodedframerate" | "framesskipped",
            ) => n(0.),
            (Host::Drive, "playlist") => host(Host::Empty),
            (Host::Drive, "drivespecifier") => "".into(),
            (Host::Drives | Host::Library, "count") => n(0.),
            (Host::Player, _) => self.player_get(k),
            (Host::Captions, "samifilename" | "samilang" | "samistyle" | "captioningid") => "".into(),
            (Host::Dvd, "domain") => "".into(),
            (Host::Error, "errorcount") => n(0.),
            (Host::Center, "effectpreset") => n(now.look as f64),
            (Host::Center, _) => self.center.get(k).cloned().unwrap_or(Val::Undef),
            (Host::Theme, "id" | "title" | "author") => self.theme.get(k).unwrap_or("").into(),
            (Host::Theme, "copyright") => "".into(),
            (Host::Theme, "currentviewid") => self.base.map_or(String::new(), |v| self.view(v).id.clone()).into(),
            _ => Val::Undef,
        }
    }
    fn player_get(&self, k: &str) -> Val {
        let now = &self.now;
        let song = now.song.as_ref();
        Val::Host(match k {
            "controls" => Host::Controls,
            "settings" => Host::Settings,
            "network" => Host::Network,
            "currentmedia" if song.is_none() => return Val::Null,
            "currentmedia" => Host::Now,
            "currentplaylist" => Host::List,
            "cdromcollection" => Host::Drives,
            "mediacollection" | "playlistcollection" => Host::Library,
            "closedcaption" => Host::Captions,
            "dvd" => Host::Dvd,
            "error" => Host::Error,
            "playstate" => return Val::Num(self.plays_now()),
            "openstate" => return Val::Num(if song.is_some() { 13. } else { 0. }),
            "status" => {
                return match now.state {
                    State::Playing => format!("Playing '{}': 320 K bits/second", song.map_or("", |s| &s.name)).into(),
                    State::Paused => "Paused".into(),
                    State::Stopped => "Stopped".into(),
                }
            }
            "url" => return if song.is_some() { "soranix" } else { "" }.into(),
            "versioninfo" => return "11.0.5721.5145".into(),
            "uimode" => return "custom".into(),
            "enabled" | "isonline" => return true.into(),
            "fullscreen" | "isremote" | "windowlessvideo" | "stretchtofit" => return false.into(),
            "playerapplication" => return Val::Null,
            _ => return Val::Undef,
        })
    }
    pub(super) fn plays_now(&self) -> f64 {
        match self.now.state {
            State::Stopped if self.now.song.is_some() => 1.,
            State::Stopped => 10.,
            State::Paused => 2.,
            State::Playing => 3.,
        }
    }
    fn host_call(&mut self, h: Host, k: &str, a: &[Val]) -> Val {
        let words = |i: usize| a.get(i).map_or("undefined".into(), said);
        let empty = Val::Host(Host::Empty);
        match (h, k) {
            (Host::Now | Host::Row(_), "getiteminfo") => {
                let k = words(0).to_lowercase();
                let Some(s) = self.song(h) else { return "".into() };
                match k.strip_prefix("wm/").unwrap_or(&k) {
                    "title" | "name" => s.name.into(),
                    "author" | "artist" | "albumartist" | "displayartist" => s.artist.into(),
                    "album" | "albumtitle" => s.album.into(),
                    "duration" => Val::Num(s.len),
                    "mediatype" => "audio".into(),
                    _ => "".into(),
                }
            }
            (Host::Now | Host::Row(_), "isidentical" | "isreadonlyitem") | (Host::List, "isidentical") => true.into(),
            (Host::Now | Host::Row(_), "getmarkertime") => Val::Num(0.),
            (Host::Now | Host::Row(_), "getattributename" | "getiteminfobyatom" | "getmarkername") => "".into(),
            (Host::List, "item") => Val::Host(Host::Row(a.first().map_or(0., num) as i32)),
            (Host::List, "getiteminfo") => if words(0).eq_ignore_ascii_case("title") { "Soranix" } else { "" }.into(),
            (Host::List, "attributename") | (Host::Empty, "getiteminfo") | (Host::Network, "getproxyname") => "".into(),
            (Host::Empty, "getattributestringcollection") => empty,
            (Host::Controls | Host::Settings, "isavailable") => self.can(&words(0).to_lowercase()).into(),
            (Host::Controls, _) => {
                self.act(k);
                Val::Undef
            }
            (Host::Settings, "getmode") => self.mode(&words(0).to_lowercase()).into(),
            (Host::Settings, "setmode") => {
                let k = words(0).to_lowercase();
                if self.mode(&k) != a.get(1).is_some_and(is) {
                    self.act(&k)
                }
                Val::Undef
            }
            (Host::Network, "getproxysettings") | (Host::Library, "getmediaatom") => Val::Num(0.),
            (Host::Drives, _) => Val::Host(Host::Drive),
            (Host::Library, "isdeleted") | (Host::Dvd, _) => false.into(),
            (Host::Library, "item" | "add" | "setdeleted" | "getbydrivespecifier") => Val::Undef,
            (Host::Library, _) | (Host::Player, "newplaylist") => empty,
            (Host::Player, "newmedia") => Val::Host(Host::Now),
            (Host::Theme, "loadpreference") => {
                let k = js::slice(&words(0).to_lowercase(), 0, 80);
                let all = if self.live { &self.kept } else { &self.told };
                all.get(&k).map_or("--", String::as_str).into()
            }
            (Host::Theme, "savepreference") => {
                let k = js::slice(&words(0).to_lowercase(), 0, 80);
                let v = js::slice(&a.get(1).map_or(String::new(), text), 0, 300);
                let all = if self.live { &mut self.kept } else { &mut self.told };
                if all.len() < 80 || all.contains_key(&k) {
                    all.insert(k, v);
                    self.changed |= self.live
                }
                Val::Undef
            }
            (Host::Theme, "openview" | "openviewrelative") => {
                self.later("open", &words(0));
                Val::Undef
            }
            (Host::Theme, "closeview") => {
                self.later("close", &words(0));
                Val::Undef
            }
            (Host::Theme, "opendialog") => {
                self.when(Act::Press("eject"));
                "".into()
            }
            (Host::Theme, "loadstring") => "".into(),
            _ => Val::Undef,
        }
    }
}
