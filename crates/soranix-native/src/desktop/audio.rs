use super::queue::Track;
use super::scope::Scope;
use gstreamer::{self as gst, prelude::*, ClockTime, State};

#[cfg(all(test, windows))]
#[path = "audio_perf.rs"]
mod perf;

#[cfg(not(target_endian = "little"))]
compile_error!("The sound is handled as little-endian floats");
fn bytes_as_samples(bytes: &mut [u8]) -> (&mut [u8], &mut [f32], &mut [u8]) {
    // SAFETY: every bit pattern is a valid f32, and align_to_mut only hands out the aligned
    // middle part.
    unsafe { bytes.align_to_mut::<f32>() }
}

/// How long before it is played a piece of the song gets its equalizer: a slider is heard that
/// much later. It has to cover for a busy computer.
const LEAD: i64 = 100_000_000;
/// Behind the equalizer GStreamer lets more than a second gather, in a queue of its own and in
/// the output, whatever that is told. So the song waits in front of it, until it is its turn.
#[derive(Default)]
struct Turn {
    /// Where the song goes on from, while it gets ready to play.
    first: Option<i64>,
    /// The time the speakers were seen at last, and since when. They start only once their
    /// buffer is full, and until then nothing may wait for them.
    seen: Option<(i64, std::time::Instant)>,
    runs: bool,
}
impl Turn {
    fn wait(&mut self, player: &gst::glib::WeakRef<gst::Element>, pad: &gst::Pad, at: ClockTime) {
        let Some(event) = pad.sticky_event::<gst::event::Segment>(0) else {
            return;
        };
        let times = event.segment().downcast_ref::<ClockTime>();
        let Some(at) = times.and_then(|t| t.to_running_time(at)) else {
            return;
        };
        let at = at.nseconds() as i64;
        // (a jump or the end of the song calls it off)
        while !pad.pad_flags().contains(gst::PadFlags::FLUSHING) {
            let Some(player) = player.upgrade() else {
                return;
            };
            let time = |t: Option<ClockTime>| t.map_or(0, |t| t.nseconds() as i64);
            let now = if player.pending_state() != State::VoidPending {
                // It starts only once it has got something.
                (self.seen, self.runs) = (None, false);
                *self.first.get_or_insert(at)
            } else if player.current_state() == State::Playing {
                self.first = None;
                let Some(clock) = player.clock() else {
                    return;
                };
                let now = clock.time().nseconds() as i64 - time(player.base_time());
                match self.seen {
                    Some((at, since)) if at == now => {
                        // (or they stopped: another output, for one)
                        self.runs &= since.elapsed().as_millis() < 300
                    }
                    last => {
                        self.runs = last.is_some();
                        self.seen = Some((now, std::time::Instant::now()))
                    }
                }
                if !self.runs {
                    return;
                }
                now
            } else {
                self.first = None;
                (self.seen, self.runs) = (None, false);
                time(player.start_time())
            };
            let early = at - now - LEAD;
            // (a radio station's own times may be anything)
            if early <= 0 || early > 10_000_000_000 {
                return;
            }
            drop(player);
            let nap = early.min(5_000_000) as u64;
            std::thread::sleep(std::time::Duration::from_nanos(nap))
        }
        *self = Self::default()
    }
}

/// After a jump, the song from exactly there on. Files can be entered only at some places (those
/// of YouTube every ten seconds), and the player would begin at the last one before it.
fn begins_at(event: &gst::Event, to: u64) -> Option<gst::Event> {
    let gst::EventView::Segment(old) = event.view() else {
        return None;
    };
    let mut times = old.segment().downcast_ref::<ClockTime>()?.clone();
    let early = to.checked_sub(times.time()?.nseconds())?;
    // What is left out has to come over the network as well. In a mix of an hour nobody sees the
    // difference: a pixel of the slider is longer.
    let pixel = times.duration().map_or(0, |all| all.nseconds() / 219);
    if early <= pixel || early > 15_000_000_000 || times.rate() != 1. {
        return None;
    }
    let start = times.start()? + ClockTime::from_nseconds(early);
    times.set_start(start);
    times.set_position(start);
    times.set_time(ClockTime::from_nseconds(to));
    Some(gst::event::Segment::builder(&times).seqnum(event.seqnum()).build())
}
fn before_start(pad: &gst::Pad, sound: &gst::BufferRef) -> bool {
    let ends = || {
        let event = pad.sticky_event::<gst::event::Segment>(0)?;
        let start = event.segment().downcast_ref::<ClockTime>()?.start()?;
        Some(sound.pts()? + sound.duration()? <= start)
    };
    ends().unwrap_or(false)
}
/// The rate of `load_live`.
pub const LIVE_RATE: i32 = 48000;
pub struct Audio {
    pub wave: std::sync::Arc<std::sync::Mutex<Vec<f32>>>,
    scope: std::sync::Arc<std::sync::Mutex<Scope>>,
    pub appsrc: std::sync::Arc<std::sync::Mutex<Option<gst::Element>>>,
    pub player: gst::Element,
    pub state: State,
    /// The next sound comes from another program as it plays: nothing may wait.
    live: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Where the song jumps to, how long it is and since when. Until it is there, the player
    /// knows no position.
    jump: std::cell::Cell<Option<(u64, u64, std::time::Instant)>>,
    replacing: std::cell::Cell<bool>,
    /// The same place for the streaming thread, or `u64::MAX`.
    goal: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// The last place where sound was heard, and when it came there.
    moved: std::cell::Cell<Option<(u64, std::time::Instant)>>,
    asked: std::cell::Cell<Option<Asked>>,
    /// The output that was picked, or the system's own choice.
    sink: Option<gst::Element>,
    /// The short way to the speakers, while `live`.
    #[cfg(windows)]
    speaker: Option<super::tap::Speaker>,
    /// Preamp, equalizer and balance; the streaming thread reads it for every buffer.
    pub tone: super::equalizer::Shared,
}
impl Audio {
    pub fn new(test: bool) -> Result<Self, Box<dyn std::error::Error>> {
        let player = gst::ElementFactory::make("playbin").build()?;
        player.set_property_from_str("flags", "audio+soft-volume+buffering");
        if let Some(bin) = player.downcast_ref::<gst::Bin>() {
            bin.connect_deep_element_added(|_, _, e| {
                // The queue behind the equalizer fills up while the sound card wakes up.
                if e.name() == "aqueue" {
                    e.set_property("max-size-time", 40_000_000u64)
                }
            });
        }
        let appsrc = std::sync::Arc::new(std::sync::Mutex::new(None));
        let appsrc_setup = appsrc.clone();
        let live = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let live_setup = live.clone();
        player.connect("source-setup", false, move |values| {
            if let Ok(src) = values[1].get::<gst::Element>() {
                if src.find_property("user-agent").is_some() {
                    src.set_property(
                        "user-agent",
                        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                    );
                }
                if src.factory().is_some_and(|f| f.name() == "appsrc") {
                    let now = live_setup.load(std::sync::atomic::Ordering::Relaxed);
                    let caps = gst::Caps::builder("audio/x-raw")
                        .field("format", "F32LE")
                        .field("layout", "interleaved")
                        .field("rate", if now { LIVE_RATE } else { 44100i32 })
                        .field("channels", 2i32)
                        .build();
                    src.set_property("caps", &caps);
                    src.set_property_from_str("format", "time");
                    src.set_property_from_str("stream-type", "stream");
                    src.set_property("is-live", now);
                    src.set_property("block", !now);
                    src.set_property("max-bytes", 352_800u64);
                    if now {
                        // What is late is dropped; it must never pile up into a delay.
                        src.set_property("do-timestamp", true);
                        src.set_property("max-time", 60_000_000u64);
                        src.set_property_from_str("leaky-type", "downstream");
                    }
                    *appsrc_setup.lock().unwrap() = Some(src);
                }
            }
            None
        });
        if test {
            let sink = gst::ElementFactory::make("fakesink")
                .property("sync", true)
                .build()?;
            player.set_property("audio-sink", sink);
        }
        let wave = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let tone = super::equalizer::Shared::default();
        // Decoded sound comes in as 32-bit floats, whatever the file holds. The equalizer
        // works on it where it is, and the meters see what is heard.
        let bin = gst::Bin::new();
        let convert = gst::ElementFactory::make("audioconvert").build()?;
        let format = gst::ElementFactory::make("capsfilter")
            .property(
                "caps",
                gst::Caps::builder("audio/x-raw")
                    .field("format", "F32LE")
                    .field("layout", "interleaved")
                    .build(),
            )
            .build()?;
        let mut elements = vec![convert, format];
        if let Ok(spectrum) = gst::ElementFactory::make("spectrum")
            .property("bands", 256u32)
            .property("threshold", -100i32)
            .property("interval", FRAME.as_nanos() as u64)
            .build()
        {
            elements.push(spectrum)
        }
        bin.add_many(&elements)?;
        gst::Element::link_many(&elements)?;
        for (element, name) in [(&elements[0], "sink"), (elements.last().unwrap(), "src")] {
            let pad = element.static_pad(name).ok_or("Missing audio filter pad")?;
            bin.add_pad(&gst::GhostPad::with_target(&pad)?)?;
        }
        let pad = elements[1]
            .static_pad("src")
            .ok_or("Missing audio filter pad")?;
        let scope = std::sync::Arc::new(std::sync::Mutex::new(Scope::default()));
        let (samples, wanted, seen) = (wave.clone(), tone.clone(), scope.clone());
        let filter = std::sync::Mutex::new(super::equalizer::Filter::default());
        let turn = std::sync::Mutex::new(Turn::default());
        let (whole, at_once) = (player.downgrade(), live.clone());
        let goal = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(u64::MAX));
        let to = goal.clone();
        // (in front of it, as a pad keeps what it was given before a probe has changed it)
        let front = elements[1]
            .static_pad("sink")
            .ok_or("Missing audio filter pad")?;
        front.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
            let to = to.load(std::sync::atomic::Ordering::Relaxed);
            if let Some(gst::PadProbeData::Event(event)) = &mut info.data {
                if let Some(exact) = begins_at(event, to) {
                    *event = exact
                }
            }
            gst::PadProbeReturn::Ok
        });
        pad.add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
            let format = pad.current_caps().and_then(|caps| {
                let s = caps.structure(0)?;
                let rate = s.get::<i32>("rate").ok()?;
                let channels = s.get::<i32>("channels").ok()?;
                Some((rate.max(1) as u32, channels.clamp(1, 64) as usize))
            });
            let (Some((rate, channels)), Some(buffer)) = (format, info.buffer_mut()) else {
                return gst::PadProbeReturn::Ok;
            };
            if before_start(pad, buffer) {
                return gst::PadProbeReturn::Drop;
            }
            if let (Some(at), Ok(mut turn)) = (buffer.pts(), turn.lock()) {
                if !at_once.load(std::sync::atomic::Ordering::Relaxed) {
                    turn.wait(&whole, pad, at)
                }
            }
            let tone = wanted.lock().map(|t| *t).unwrap_or_default();
            if let Ok(mut filter) = filter.lock() {
                if !filter.idle(tone, rate, channels) {
                    if let Ok(mut map) = buffer.make_mut().map_writable() {
                        // Buffers of F32LE sound are aligned for it; if one were not, it
                        // would pass through as it is.
                        if let (&mut [], sound, &mut []) = bytes_as_samples(&mut map) {
                            filter.run(sound)
                        }
                    }
                }
            }
            if let (Ok(map), Ok(mut scope)) = (buffer.map_readable(), seen.lock()) {
                let at = buffer.pts().and_then(|at| {
                    let event = pad.sticky_event::<gst::event::Segment>(0)?;
                    let times = event.segment().downcast_ref::<ClockTime>()?;
                    times.to_stream_time(at)
                });
                let one = |b: &[u8]| f32::from_le_bytes(b.try_into().unwrap());
                let mix = |f: &[u8]| {
                    let sum: f32 = f.chunks_exact(4).map(one).sum();
                    let v = sum / channels as f32;
                    if v.is_finite() { v.clamp(-1., 1.) } else { 0. }
                };
                let sound = map.chunks_exact(4 * channels).map(mix);
                scope.push(at.map(|at| at.nseconds()), rate, sound)
            }
            if let (Ok(map), Ok(mut target)) = (buffer.map_readable(), samples.try_lock()) {
                target.clear();
                target.extend(
                    map.chunks_exact(4 * channels)
                        .take(512)
                        .map(|b| f32::from_le_bytes(b[..4].try_into().unwrap()).clamp(-1., 1.)),
                )
            }
            gst::PadProbeReturn::Ok
        });
        player.set_property("audio-filter", bin);
        Ok(Self {
            wave,
            scope,
            appsrc,
            player,
            state: State::Null,
            live,
            jump: Default::default(),
            replacing: Default::default(),
            goal,
            moved: Default::default(),
            asked: Default::default(),
            sink: None,
            #[cfg(windows)]
            speaker: None,
            tone,
        })
    }
    pub fn set(&mut self, state: State) -> Result<(), gst::StateChangeError> {
        if state == State::Null {
            self.jump.take();
            self.goal.store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
            let old = self.appsrc.lock().unwrap().take();
            if let Some(src) = old {
                let _ = src.emit_by_name::<gst::FlowReturn>("end-of-stream", &[]);
            }
        }
        self.asked.take();
        self.player.set_state(state)?;
        self.replacing.set(false);
        #[cfg(windows)]
        if state == State::Null {
            self.speaker = None
        }
        self.state = state;
        Ok(())
    }
    pub fn load(&mut self, track: &Track) -> Result<(), gst::StateChangeError> {
        self.set(State::Null)?;
        self.patient();
        self.player.set_property("uri", track.uri.as_str());
        self.set(State::Playing)
    }
    pub fn play_state(&mut self, state: State) -> Result<(), gst::StateChangeError> {
        if self.replacing.get() {
            // Let the pending seek finish before the replacement starts to play.
            self.asked.take();
            self.state = state;
            return Ok(());
        }
        self.set(state)
    }
    /// Another sound for the song that plays (its video's, or its own again), from the same place
    /// on. It is silent until `arrived`; the clock stays where it was. `to`, `len`: nanoseconds.
    pub fn load_at(&mut self, uri: &str, to: u64, len: u64) -> Result<(), gst::StateChangeError> {
        let state = self.state;
        self.set(State::Null)?;
        self.patient();
        self.player.set_property("uri", uri);
        self.player.set_state(State::Paused)?;
        self.replacing.set(true);
        self.jump
            .set(Some((to, len.max(1), std::time::Instant::now())));
        self.state = state;
        Ok(())
    }
    /// Goes to that place once the new sound is there. Ask again while it says no.
    pub fn arrived(&self, to: u64) -> bool {
        let (_, now, next) = self.player.state(ClockTime::ZERO);
        if now < State::Paused || next != State::VoidPending {
            return false;
        }
        // (moved on the way)
        let to = self.jump.take().map_or(to, |j| j.0);
        let len = self.player.query_duration::<ClockTime>();
        let len = len.map_or(0, |l| l.nseconds());
        // (a much shorter version is over by then: that one from its beginning)
        if to > 0 && len > to + 3_000_000_000 {
            self.seek(to as f64 / len as f64);
        }
        self.replacing.set(false);
        let _ = self.player.set_state(self.state);
        true
    }
    /// Keep the requested state and displayed position while a fresh stream is fetched.
    pub fn wait_for_stream(&mut self, to: u64, len: u64) {
        let state = self.state;
        let _ = self.set(State::Null);
        self.state = state;
        self.show_jump(to, len);
    }
    pub fn show_jump(&self, to: u64, len: u64) {
        self.jump.set(Some((to, len.max(1), std::time::Instant::now())));
    }
    pub fn prerolled(&self) -> bool {
        let (result, state, pending) = self.player.state(ClockTime::ZERO);
        result.is_ok() && state >= State::Paused && pending == State::VoidPending
    }
    pub fn confirmed_time(&self) -> (Option<u64>, Option<u64>) {
        (
            self.player.query_position::<ClockTime>().map(ClockTime::nseconds),
            self.player.query_duration::<ClockTime>().map(ClockTime::nseconds),
        )
    }
    /// Seek while paused so the replacement cannot play its first buffers.
    pub fn seek_replacement(&self, to: u64) -> bool {
        // Fresh preroll can start at zero without a range request. A prior seek may have moved it.
        if to == 0 && self.goal.load(std::sync::atomic::Ordering::Relaxed) == u64::MAX {
            return true;
        }
        let (_, len) = self.confirmed_time();
        if len.is_some_and(|len| to > len) {
            return false;
        }
        self.goal.store(to, std::sync::atomic::Ordering::Relaxed);
        self.player.seek_simple(
            gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
            ClockTime::from_nseconds(to),
        ).is_ok()
    }
    /// How many kilobits a second of this song has, from its size: many files don't say it
    /// themselves (YouTube's). `len`: nanoseconds. 0: nobody knows.
    pub fn rate_by_size(&self, len: u64) -> u32 {
        let said = |key: &str| self.player.property::<Option<String>>(key);
        let Some(uri) = said("current-uri").or_else(|| said("uri")) else {
            return 0;
        };
        rate_by_size(&uri, len, || {
            let size = self.player.query_duration::<gst::format::Bytes>();
            size.map(|b| b.into())
        })
    }
    pub fn load_pcm(
        &mut self,
    ) -> Result<std::sync::Arc<std::sync::Mutex<Option<gst::Element>>>, gst::StateChangeError> {
        self.set(State::Null)?;
        self.patient();
        *self.appsrc.lock().unwrap() = None;
        self.player.set_property("uri", "appsrc://");
        self.set(State::Playing)?;
        Ok(self.appsrc.clone())
    }
    /// Plays what is pushed right away, as 48 kHz stereo floats. GStreamer's own sinks add up to
    /// a tenth of a second, so the sound leaves it after the equalizer and the volume.
    #[cfg(windows)]
    pub fn load_live(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.set(State::Null)?;
        let device = self
            .sink
            .as_ref()
            .filter(|s| s.find_property("device").is_some())
            .and_then(|s| s.property_value("device").get::<String>().ok());
        let speaker = super::tap::Speaker::open(device)?;
        let out = gst::ElementFactory::make("appsink")
            .property("sync", false)
            .property("async", false)
            .property("emit-signals", true)
            .property("max-buffers", 8u32)
            .property("drop", true)
            .property(
                "caps",
                gst::Caps::builder("audio/x-raw")
                    .field("format", "F32LE")
                    .field("layout", "interleaved")
                    .field("rate", LIVE_RATE)
                    .field("channels", 2i32)
                    .build(),
            )
            .build()?;
        let to = speaker.queue();
        out.connect("new-sample", false, move |v| {
            let sample = v[0]
                .get::<gst::Element>()
                .ok()?
                .emit_by_name::<Option<gst::Sample>>("pull-sample", &[])?;
            if let Some(map) = sample.buffer().and_then(|b| b.map_readable().ok()) {
                to.push(
                    map.chunks_exact(4)
                        .map(|b| f32::from_le_bytes(b.try_into().unwrap())),
                )
            }
            Some(gst::FlowReturn::Ok.to_value())
        });
        self.speaker = Some(speaker);
        self.live.store(true, std::sync::atomic::Ordering::Relaxed);
        self.player.set_property("audio-sink", out);
        *self.appsrc.lock().unwrap() = None;
        self.player.set_property("uri", "appsrc://");
        self.set(State::Playing)?;
        Ok(())
    }
    pub fn is_live(&self) -> bool {
        self.state != State::Null && self.live.load(std::sync::atomic::Ordering::Relaxed)
    }
    /// Another output, or the system's own choice. Only while nothing plays.
    pub fn choose_sink(&mut self, sink: Option<gst::Element>) {
        self.sink = sink;
        self.player.set_property("audio-sink", &self.sink)
    }
    /// Change the output and keep the position of a playing file or stream.
    pub fn use_sink(&mut self, sink: Option<gst::Element>, seekable: bool) {
        let state = self.state;
        if state == State::Null {
            self.choose_sink(sink);
            return;
        }
        let replacing = self.replacing.get();
        let at = if seekable && !replacing {
            self.player.query_position::<ClockTime>()
        } else {
            None
        };
        let _ = self.player.set_state(State::Null);
        self.choose_sink(sink);
        // The song/video swap still has to seek before resuming on this output.
        let _ = self.player.set_state(if replacing { State::Paused } else { state });
        if let Some(at) = at {
            let _ = self.player.state(ClockTime::from_seconds(3));
            let _ = self.player.seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE, at);
        }
    }
    /// Back to the usual output, for everything that comes from a file or the network.
    fn patient(&mut self) {
        if self.live.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.player.set_property("audio-sink", &self.sink)
        }
    }
    pub fn flush_pcm(&self) {
        if let Some(src) = self.appsrc.lock().unwrap().clone() {
            src.send_event(gst::event::FlushStart::new());
            src.send_event(gst::event::FlushStop::new(true));
        }
    }
    pub fn volume(&self, v: f64) {
        self.player.set_property("volume", v)
    }
    /// Where the song is and how long it is, as far as the player knows. That question goes
    /// through all of its parts, and every moving picture has it, many times a second: while the
    /// song plays it is asked now and then, and in between the time is counted on.
    fn clock(&self) -> (Option<u64>, Option<u64>) {
        let ask = || {
            let at = self.player.query_position::<ClockTime>().map(ClockTime::nseconds);
            (at, self.player.query_duration::<ClockTime>().map(ClockTime::nseconds))
        };
        if self.state != State::Playing {
            self.asked.take();
            return ask();
        }
        let before = self.asked.get();
        if let Some(a) = before.filter(|a| a.when.elapsed() < Asked::LASTS) {
            return (a.now(), a.long);
        }
        let (at, long) = ask();
        if at.unwrap_or(0) == 0 {
            // (it begins, or a jump is not done yet: a moment later all this can be different)
            self.asked.take();
            return (at, long);
        }
        // (it stands still while the network is too slow)
        let moves = before.is_none_or(|b| b.at != at);
        self.asked.set(Some(Asked { at, long, moves, when: std::time::Instant::now() }));
        (at, long)
    }
    /// The sound that is coming out of the speakers now, and its rate.
    pub fn heard(&self) -> (Vec<f32>, u32) {
        // (a live one has next to no way to go)
        let now = if self.is_live() { None } else { self.clock().0 };
        let scope = self.scope.lock().unwrap();
        (scope.around(now), scope.rate())
    }
    /// The same, or None when nothing comes out: paused, or the network is too slow.
    pub fn sounding(&self) -> Option<(Vec<f32>, u32)> {
        if self.state != State::Playing {
            return None;
        }
        let (mark, end) = {
            let scope = self.scope.lock().unwrap();
            (scope.count(), scope.end())
        };
        let mark = if self.is_live() {
            mark
        } else {
            let at = self.clock().0?;
            if end.is_some_and(|end| at > end + 100_000_000) {
                return None;
            }
            at
        };
        let now = std::time::Instant::now();
        match self.moved.get() {
            Some((last, at)) if last == mark => {
                if now.duration_since(at).as_millis() > 150 {
                    return None;
                }
            }
            _ => self.moved.set(Some((mark, now))),
        }
        let (sound, rate) = self.heard();
        (!sound.is_empty()).then_some((sound, rate))
    }
    pub fn forget_sound(&self) {
        self.asked.take();
        self.wave.lock().unwrap().clear();
        self.scope.lock().unwrap().clear()
    }
    pub fn time(&self) -> (u64, u64) {
        let (pos, len) = self.clock();
        let (pos, len) = (pos.unwrap_or_default(), len.unwrap_or_default().max(1));
        match self.jump.get() {
            Some((to, all, since)) if pos == 0 && since.elapsed().as_secs() < 20 => {
                (to, all.max(len))
            }
            Some(_) => {
                self.jump.take();
                (pos, len)
            }
            None => (pos, len),
        }
    }
    /// False when this sound can only be played from its beginning.
    pub fn can_jump(&self) -> bool {
        let mut ask = gst::query::Seeking::new(gst::Format::Time);
        !self.player.query(&mut ask) || ask.result().0
    }
    pub fn seek(&self, f: f64) -> bool {
        self.asked.take();
        let len = self.time().1;
        let to = (len as f64 * f.clamp(0., 1.)) as u64;
        if len > 1 {
            self.goal.store(to, std::sync::atomic::Ordering::Relaxed)
        }
        let flags = gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT;
        let done = len > 1
            && self
                .player
                .seek_simple(flags, ClockTime::from_nseconds(to))
                .is_ok();
        self.asked.take();
        if done {
            self.show_jump(to, len)
        } else {
            self.goal.store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        }
        done
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        let _ = self.set(State::Null);
    }
}

#[test]
fn another_sound_goes_on_at_the_same_place() {
    gst::init().unwrap();
    let wav = |secs: u32| {
        use std::io::Write;
        let mut file = tempfile::Builder::new().suffix(".wav").tempfile().unwrap();
        let size = secs * 16000;
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(size + 36).to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt ").unwrap();
        for n in [16u32, 0x10001, 8000, 16000, 0x100002] {
            file.write_all(&n.to_le_bytes()).unwrap();
        }
        file.write_all(b"data").unwrap();
        file.write_all(&size.to_le_bytes()).unwrap();
        file.write_all(&vec![0; size as usize]).unwrap();
        file
    };
    let (song, video, short) = (wav(60), wav(90), wav(10));
    let uri = |f: &tempfile::NamedTempFile| Track::file(f.path()).unwrap().uri;
    let mut a = Audio::new(true).unwrap();
    a.load(&Track::file(song.path()).unwrap()).unwrap();
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    let to = 30_000_000_000;
    let mut go = |f, state: State| {
        a.set(state).unwrap();
        a.load_at(uri(f).as_str(), to, 60_000_000_000).unwrap();
        assert_eq!((a.time().0, a.state), (to, state));
        for _ in 0..500 {
            if a.arrived(to) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10))
        }
        a.player.state(ClockTime::from_seconds(5)).0.unwrap();
        assert_eq!(a.player.current_state(), state);
        a.time()
    };
    let (at, len) = go(&video, State::Playing);
    assert_eq!(len, 90_000_000_000);
    assert!((to..to + 1_000_000_000).contains(&at), "{at}");
    // Paused it stays paused.
    let (at, len) = go(&song, State::Paused);
    assert_eq!(len, 60_000_000_000);
    assert!(at.abs_diff(to) < 200_000_000, "{at}");
    // That one is over by then.
    assert!(go(&short, State::Playing).0 < 1_000_000_000);

    // Play pressed before a song/video switch finishes must wait for the replacement's seek.
    a.set(State::Paused).unwrap();
    a.load_at(uri(&video).as_str(), to, 60_000_000_000).unwrap();
    a.play_state(State::Playing).unwrap();
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert_eq!(a.player.current_state(), State::Paused);
    assert_eq!(a.state, State::Playing);

    // Changing the output during the same swap must also wait at the paused preroll.
    let sink = gst::ElementFactory::make("fakesink")
        .property("sync", true)
        .build()
        .unwrap();
    a.use_sink(Some(sink.clone()), true);
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert_eq!(a.player.property::<gst::Element>("audio-sink"), sink);
    assert_eq!(a.player.current_state(), State::Paused);
    assert_eq!((a.time().0, a.state), (to, State::Playing));

    assert!(a.arrived(to));
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert_eq!(a.player.current_state(), State::Playing);
    assert!((to..to + 1_000_000_000).contains(&a.time().0));
}
#[test]
fn local_playback_with_silent_sink() {
    use std::io::Write;
    gst::init().unwrap();
    let mut file = tempfile::Builder::new().suffix(".wav").tempfile().unwrap();
    // Two seconds of mono 8 kHz, signed 16-bit PCM.
    file.write_all(b"RIFF").unwrap();
    file.write_all(&32036_u32.to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    for n in [16u32, 0x10001, 8000, 16000, 0x100002] {
        file.write_all(&n.to_le_bytes()).unwrap();
    }
    file.write_all(b"data").unwrap();
    file.write_all(&32000_u32.to_le_bytes()).unwrap();
    file.write_all(&[0; 32000]).unwrap();
    let mut a = Audio::new(true).unwrap();
    a.load(&Track::file(file.path()).unwrap()).unwrap();
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert_eq!(a.time().1, 2_000_000_000);
    a.set(State::Paused).unwrap();
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert!(a.seek(0.5));
    a.volume(0.25);
    assert!((a.player.property::<f64>("volume") - 0.25).abs() < 0.001);
    a.set(State::Playing).unwrap();
    let msg = a
        .player
        .bus()
        .unwrap()
        .timed_pop_filtered(
            ClockTime::from_seconds(5),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        )
        .unwrap();
    assert_eq!(msg.type_(), gst::MessageType::Eos);
}

#[test]
fn pcm_appsrc_playback_with_silent_sink() {
    gst::init().unwrap();
    let mut a = Audio::new(true).unwrap();
    let slot = a.load_pcm().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let src = loop {
        if let Some(el) = slot.lock().unwrap().clone() {
            break el;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "appsrc was not set up"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let mut buf = gst::Buffer::with_size(4096 * 4 * 2).unwrap();
    {
        let mut map = buf.get_mut().unwrap().map_writable().unwrap();
        map.as_mut_slice().fill(0);
    }
    let flow = src.emit_by_name::<gst::FlowReturn>("push-buffer", &[&buf]);
    assert_eq!(flow, gst::FlowReturn::Ok);
    let eos_flow = src.emit_by_name::<gst::FlowReturn>("end-of-stream", &[]);
    assert_eq!(eos_flow, gst::FlowReturn::Ok);
    let msg = a
        .player
        .bus()
        .unwrap()
        .timed_pop_filtered(
            ClockTime::from_seconds(5),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        )
        .unwrap();
    assert_eq!(msg.type_(), gst::MessageType::Eos);
}

#[cfg(test)]
fn signal_file(secs: u32, sample: impl Fn(usize) -> i16) -> tempfile::NamedTempFile {
    use std::io::Write;
    let mut file = tempfile::Builder::new().suffix(".wav").tempfile().unwrap();
    let size = secs * 16000;
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(size + 36).to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    for n in [16u32, 0x10001, 8000, 16000, 0x100002] {
        file.write_all(&n.to_le_bytes()).unwrap();
    }
    file.write_all(b"data").unwrap();
    file.write_all(&size.to_le_bytes()).unwrap();
    let bytes = (0..size as usize / 2).flat_map(|i| sample(i).to_le_bytes()).collect::<Vec<_>>();
    file.write_all(&bytes).unwrap();
    file
}

#[cfg(test)]
fn silent_output(a: &mut Audio, sync: bool) -> std::sync::mpsc::Receiver<(u64, Vec<f32>)> {
    let (send, recv) = std::sync::mpsc::sync_channel(8);
    let sink = gst::ElementFactory::make("fakesink")
        .property("sync", sync)
        .property("signal-handoffs", true)
        .build().unwrap();
    sink.connect("handoff", false, move |v| {
        let buf = v[1].get::<gst::Buffer>().unwrap();
        let map = buf.map_readable().unwrap();
        let samples = map.as_slice().chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let _ = send.try_send((buf.pts().unwrap_or(ClockTime::ZERO).nseconds(), samples));
        None
    });
    a.choose_sink(Some(sink));
    recv
}

#[test]
fn native_eos_loads_the_queue_rows_first_buffer() {
    use super::queue::Queue;
    use std::time::Duration;
    gst::init().unwrap();
    let (a_wav, b_wav, c_wav) = (signal_file(1, |_| 8192), signal_file(1, |_| -8192), signal_file(1, |_| 16384));
    let mut a = Audio::new(true).unwrap();
    let played = silent_output(&mut a, false);
    let bus = a.player.bus().unwrap();
    let play = |a: &mut Audio, t: &Track, value: f32| {
        while played.try_recv().is_ok() {}
        a.load(t).unwrap();
        let (_, samples) = played.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!((samples[0] - value).abs() < 0.0001, "{}", samples[0]);
        let end = bus.timed_pop_filtered(ClockTime::from_seconds(5), &[gst::MessageType::Eos, gst::MessageType::Error]).unwrap();
        assert_eq!(end.type_(), gst::MessageType::Eos);
    };
    for mixed in [false, true] {
        let mut rows = [&a_wav, &b_wav].map(|file| Track::file(file.path()).unwrap());
        rows[0].service = super::YT;
        rows[1].service = if mixed { 1 } else { super::YT };
        let mut q = Queue::default();
        q.replace(rows.to_vec());
        play(&mut a, q.current().unwrap(), 0.25);
        assert!(q.advance(false, true));
        assert_eq!(q.index(), Some(1));
        play(&mut a, q.current().unwrap(), -0.25);
        assert!(!q.advance(false, true));
        q.repeat = true;
        assert!(q.advance(false, true));
        play(&mut a, q.current().unwrap(), 0.25);
        q.one = true;
        assert!(q.advance(false, true));
        assert_eq!(q.index(), Some(0));
        q.toggle_shuffle();
        q.play_next(vec![rows[0].clone(), Track::file(c_wav.path()).unwrap()]);
        assert!(q.advance(false, false));
        assert_ne!(q.index(), Some(0));
        play(&mut a, q.current().unwrap(), 0.25);
        q.one = false;
        assert!(q.advance(false, true));
        play(&mut a, q.current().unwrap(), 0.5);
    }
}

#[test]
#[ignore = "manual timing using a loopback server and a silent sink"]
fn measure_loopback_first_buffer() {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    gst::init().unwrap();
    let mut audio = Audio::new(true).unwrap();
    eprintln!("GStreamer init and silent audio setup: {:.2?}", start.elapsed());
    let dir = tempfile::tempdir().unwrap();
    let wav = signal_file(2, |_| 8192);
    std::fs::copy(wav.path(), dir.path().join("song.wav")).unwrap();
    let port = serve(dir.path().to_path_buf(), None);
    let track = Track::stream(&format!("http://127.0.0.1:{port}/song.wav")).unwrap();
    audio.player.connect("source-setup", false, |v| {
        let src = v[1].get::<gst::Element>().unwrap();
        if src.find_property("proxy").is_some() {
            src.set_property("proxy", Option::<&str>::None);
        }
        None
    });
    let played = silent_output(&mut audio, true);
    let bus = audio.player.bus().unwrap();
    let mut times = Vec::new();
    for _ in 0..21 {
        audio.set(State::Null).unwrap();
        while played.try_recv().is_ok() {}
        let start = Instant::now();
        audio.load(&track).unwrap();
        let (pts, samples) = played.recv_timeout(Duration::from_secs(5)).unwrap();
        times.push(start.elapsed());
        assert_eq!(pts, 0);
        assert!((samples[0] - 0.25).abs() < 0.0001);
        assert!(bus.pop_filtered(&[gst::MessageType::Error]).is_none());
    }
    eprintln!("first loopback load: {:.2?}", times[0]);
    times[1..].sort_unstable();
    eprintln!("loopback load to silent sink: {:.2?} median, {:.2?} min, {:.2?} max",
        times[11], times[1], times[20]);
}

#[test]
fn fresh_stream_prerolls_and_seeks_before_the_first_audible_buffer() {
    use std::time::Duration;
    gst::init().unwrap();
    let wav = signal_file(4, |i| if i < 16000 { 8192 } else { -16384 });
    let t = Track::file(wav.path()).unwrap();
    let mut a = Audio::new(true).unwrap();
    let played = silent_output(&mut a, true);
    a.load(&t).unwrap();
    assert!(played.recv_timeout(Duration::from_secs(5)).is_ok());
    a.set(State::Paused).unwrap();
    let to = 2_500_000_000;
    a.wait_for_stream(to, 4_000_000_000);
    while played.try_recv().is_ok() {}
    a.load_at(t.uri.as_str(), to, 4_000_000_000).unwrap();
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert!(a.prerolled() && a.seek_replacement(to));
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert!(a.prerolled() && super::reached_seek(a.confirmed_time().0, to));
    assert_eq!(a.state, State::Paused);
    assert!(played.recv_timeout(Duration::from_millis(100)).is_err());
    assert!(!a.seek_replacement(10_000_000_000));
    a.set(State::Playing).unwrap();
    let (pts, samples) = played.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(pts >= to && (samples[0] + 0.5).abs() < 0.0001, "{pts}, {}", samples[0]);
}

#[test]
fn a_replacement_can_seek_back_to_zero_before_resuming() {
    use std::time::Duration;
    gst::init().unwrap();
    let wav = signal_file(4, |i| if i < 16000 { 8192 } else { -16384 });
    let t = Track::file(wav.path()).unwrap();
    let mut a = Audio::new(true).unwrap();
    let played = silent_output(&mut a, true);
    let to = 2_500_000_000;
    let len = 4_000_000_000;
    a.load(&t).unwrap();
    assert!(played.recv_timeout(Duration::from_secs(5)).is_ok());
    a.wait_for_stream(to, len);
    while played.try_recv().is_ok() {}
    a.load_at(t.uri.as_str(), to, len).unwrap();
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert!(a.prerolled() && a.seek_replacement(to));
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert!(super::reached_seek(a.confirmed_time().0, to));
    assert!(a.seek_replacement(0));
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert_eq!(a.confirmed_time().0, Some(0));
    assert!(played.try_recv().is_err());
    a.set(State::Playing).unwrap();
    let (pts, samples) = played.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(pts, 0);
    assert!((samples[0] - 0.25).abs() < 0.0001);
}

#[test]
fn a_refused_range_can_resume_from_a_fresh_loopback_stream() {
    use std::time::Duration;
    gst::init().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let long = signal_file(90, |i| if i < 40 * 8000 { 8192 } else { -16384 });
    for name in ["old.wav", "fresh.wav"] {
        std::fs::copy(long.path(), dir.path().join(name)).unwrap();
    }
    let port = serve(dir.path().to_path_buf(), Some("/old.wav"));
    let uri = |name| format!("http://127.0.0.1:{port}/{name}");
    let mut t = Track::empty();
    t.uri = uri("old.wav").parse().unwrap();
    let mut a = Audio::new(true).unwrap();
    a.player.set_property_from_str("flags", "audio+soft-volume");
    a.player.connect("source-setup", false, |v| {
        let src = v[1].get::<gst::Element>().unwrap();
        // The fixture is local even when the developer's environment has an HTTP proxy.
        if src.find_property("proxy").is_some() {
            src.set_property("proxy", Option::<&str>::None);
        }
        None
    });
    let played = silent_output(&mut a, true);
    let bus = a.player.bus().unwrap();
    a.load(&t).unwrap();
    assert!(played.recv_timeout(Duration::from_secs(5)).is_ok());
    a.set(State::Paused).unwrap();
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    if a.seek(2. / 3.) {
        let end = bus.timed_pop_filtered(ClockTime::from_seconds(5), &[gst::MessageType::Error]);
        assert!(end.is_some(), "the source did not surface the refused range");
    }
    let to = 60_000_000_000;
    a.wait_for_stream(to, 90_000_000_000);
    while played.try_recv().is_ok() {}
    a.load_at(&uri("fresh.wav"), to, 90_000_000_000).unwrap();
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert!(a.prerolled() && a.seek_replacement(to));
    a.player.state(ClockTime::from_seconds(5)).0.unwrap();
    assert!(a.prerolled() && super::reached_seek(a.confirmed_time().0, to));
    assert!(played.try_recv().is_err());
    a.set(State::Playing).unwrap();
    let (pts, samples) = played.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(pts >= to && (samples[0] + 0.5).abs() < 0.0001, "{pts}, {}", samples[0]);
}

#[test]
fn equalizer_uses_renegotiated_caps_in_the_audio_pad() {
    use std::time::{Duration, Instant};
    gst::init().unwrap();
    let mut a = Audio::new(true).unwrap();
    let heard = silent_output(&mut a, true);
    {
        let mut tone = a.tone.lock().unwrap();
        tone.on = true;
        tone.gains[5] = 6.;
        tone.gains[8] = 12.;
    }
    let slot = a.load_pcm().unwrap();
    let until = Instant::now() + Duration::from_secs(3);
    let src = loop {
        if let Some(src) = slot.lock().unwrap().clone() {
            break src;
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(10));
    };
    for (i, (rate, channels, hz)) in [(48000, 2, 12000.), (16000, 1, 1000.), (48000, 2, 12000.)].into_iter().enumerate() {
        src.set_property("caps", gst::Caps::builder("audio/x-raw")
            .field("format", "F32LE").field("layout", "interleaved")
            .field("rate", rate).field("channels", channels).build());
        let pts = ClockTime::from_mseconds(i as u64 * 100);
        let bytes = (0..rate / 10).flat_map(|n| {
            let v = (std::f64::consts::TAU * hz * f64::from(n) / f64::from(rate)).sin() as f32 * 0.01;
            std::iter::repeat_n(v.to_le_bytes(), channels as usize).flatten()
        }).collect::<Vec<_>>();
        let mut buf = gst::Buffer::from_mut_slice(bytes);
        let b = buf.get_mut().unwrap();
        b.set_pts(pts);
        b.set_duration(ClockTime::from_mseconds(100));
        assert_eq!(src.emit_by_name::<gst::FlowReturn>("push-buffer", &[&buf]), gst::FlowReturn::Ok);
        let (at, samples) = heard.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(at, pts.nseconds());
        assert!(samples.iter().all(|v| v.is_finite()));
        let peak = samples[samples.len() / 2..].iter().fold(0f32, |p, v| p.max(v.abs()));
        let range = if rate == 16000 { 0.018..0.022 } else { 0.032..0.045 };
        assert!(range.contains(&peak), "{rate} Hz: {peak}");
    }
}

// Match the classic analyzer's logarithmic spacing, release and peak hold.
/// What the player said about the time, and when.
#[derive(Clone, Copy)]
struct Asked {
    at: Option<u64>,
    long: Option<u64>,
    moves: bool,
    when: std::time::Instant,
}
impl Asked {
    const LASTS: std::time::Duration = std::time::Duration::from_millis(120);
    fn now(&self) -> Option<u64> {
        let since = if self.moves { self.when.elapsed().as_nanos() as u64 } else { 0 };
        // (never past the end)
        self.at.map(|at| (at + since).min(self.long.filter(|l| *l > 0).unwrap_or(u64::MAX).max(at)))
    }
}
/// The time between two pictures of the analyser and the visualizer. How far their bars fall
/// and move with each picture is meant for this.
pub(super) const FRAME: std::time::Duration = std::time::Duration::from_micros(33_333);
/// The small visualizer in the player. It has its own pace and the visualizer window has nothing
/// to do with it.
pub(super) struct MiniMeter {
    pub bars: [f32; 19],
    pub peaks: [f32; 19],
    /// The line, -1 to 1 for each pixel.
    pub line: [f32; 76],
    /// How long each peak still stays up, in seconds.
    stay: [f32; 19],
    /// How loud the line's sound has been lately.
    loud: f32,
}
impl Default for MiniMeter {
    fn default() -> Self {
        Self { bars: [0.; 19], peaks: [0.; 19], line: [0.; 76], stay: [0.; 19], loud: 0. }
    }
}
impl MiniMeter {
    /// The picture `past` seconds after the last one. Without sound everything sinks.
    pub fn step(&mut self, sound: Option<(&[f32], u32)>, past: f32) {
        let past = past.clamp(0.001, 0.1);
        let mut to = [0f32; 19];
        let mut line = None;
        if let Some((sound, rate)) = sound {
            let fine = super::scope::bars(&super::scope::tones(sound), rate, 57);
            for (to, three) in to.iter_mut().zip(fine.chunks(3)) {
                let top = three.iter().copied().fold(0., f64::max);
                let mid = three.iter().sum::<f64>() / 3.;
                // Loud music fills the scale up to about here, with room for the beats above it.
                *to = (((top + mid) / 2. - 0.27) / 0.6).clamp(0., 1.) as f32
            }
            line = Some(self.wave(sound, past))
        }
        let near = |time: f32| 1. - (-past / time).exp();
        for i in 0..19 {
            let bar = &mut self.bars[i];
            if to[i] > *bar {
                *bar += (to[i] - *bar) * near(0.03)
            } else {
                *bar = to[i].max(*bar - 1.5 * past)
            }
            if *bar >= self.peaks[i] {
                (self.peaks[i], self.stay[i]) = (*bar, 0.35)
            } else if self.stay[i] > 0. {
                self.stay[i] -= past
            } else {
                self.peaks[i] = bar.max(self.peaks[i] - 0.6 * past)
            }
        }
        for (i, now) in self.line.iter_mut().enumerate() {
            let to = line.as_ref().map_or(0., |l| l[i]);
            *now += (to - *now) * near(if line.is_some() { 0.025 } else { 0.09 });
            if now.abs() < 0.01 && line.is_none() {
                *now = 0.
            }
        }
    }
    /// A calm line out of the sound: without the highest tones, which are only noise at this
    /// size, and beginning where a wave begins, so that it doesn't jump about.
    fn wave(&mut self, sound: &[f32], past: f32) -> [f32; 76] {
        const STEP: usize = 14;
        const SOFT: usize = 20;
        let mut sum = vec![0f32; sound.len() + 1];
        for (i, v) in sound.iter().enumerate() {
            sum[i + 1] = sum[i] + v
        }
        let soft: Vec<f32> = (0..sound.len().saturating_sub(SOFT))
            .map(|i| (sum[i + SOFT] - sum[i]) / SOFT as f32)
            .collect();
        let spare = soft.len().saturating_sub(76 * STEP);
        // (the steepest way up through the middle)
        let rise = |i: &usize| soft[*i + SOFT] - soft[*i];
        let from = (0..spare.saturating_sub(SOFT))
            .filter(|i| soft[*i + SOFT / 2 - 1] <= 0. && soft[*i + SOFT / 2] > 0.)
            .max_by(|a, b| rise(a).total_cmp(&rise(b)))
            .map_or(0, |i| i + SOFT / 2);
        let top = soft.iter().fold(0f32, |m, v| m.max(v.abs()));
        let time = if top > self.loud { 0.05 } else { 1.5 };
        self.loud += (top - self.loud) * (1. - (-past / time).exp());
        // Quiet music gets a smaller line, but not none.
        let size = 0.85 / self.loud.max(0.12);
        std::array::from_fn(|x| {
            let part = soft.get(from + x * STEP..).unwrap_or(&[]);
            let n = part.len().clamp(1, STEP);
            (part.iter().take(STEP).sum::<f32>() / n as f32 * size).clamp(-1., 1.)
        })
    }
    /// Everything is down.
    pub fn still(&self) -> bool {
        self.peaks.iter().all(|p| *p <= 0.) && self.line.iter().all(|v| *v == 0.)
    }
}

#[test]
fn the_small_visualizer_moves_and_comes_to_rest() {
    let sound: Vec<f32> = (0..super::scope::SPAN)
        .map(|i| (i as f32 * 440. * std::f32::consts::TAU / 48000.).sin() * 0.3)
        .collect();
    let mut m = MiniMeter::default();
    assert!(m.still());
    let mut lines = vec![];
    for _ in 0..60 {
        m.step(Some((&sound, 48000)), 1. / 60.);
        lines.push(m.line)
    }
    // One tone: some bars next to each other, a line that goes both ways, both at rest.
    let up = m.bars.iter().filter(|b| **b > 0.3).count();
    assert!((1..6).contains(&up), "{:?}", m.bars);
    assert!(m.line.iter().any(|v| *v > 0.5) && m.line.iter().any(|v| *v < -0.5));
    assert!(m.line.iter().zip(&lines[50]).all(|(a, b)| (a - b).abs() < 0.05));
    let i = (0..19).max_by(|a, b| m.bars[*a].total_cmp(&m.bars[*b])).unwrap();
    let mut before = (m.bars[i], m.peaks[i]);
    for n in 0..240 {
        m.step(None, 1. / 60.);
        assert!(m.bars[i] <= before.0 && m.peaks[i] <= before.1);
        assert!(n != 20 || m.peaks[i] > m.bars[i] + 0.2, "the peak falls later");
        before = (m.bars[i], m.peaks[i])
    }
    assert!(m.still(), "{:?} {:?}", m.peaks, m.line);
}

/// Serves the files of a folder on this computer, as a music service would.
#[cfg(test)]
fn serve(dir: std::path::PathBuf, refuse_range: Option<&'static str>) -> u16 {
    use std::io::{Read, Write};
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = door.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut guest in door.incoming().flatten() {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let mut ask = vec![0; 8192];
                let n = guest.read(&mut ask).unwrap_or(0);
                let ask = String::from_utf8_lossy(&ask[..n]).to_string();
                let name = ask.split_whitespace().nth(1).unwrap_or("/");
                let Ok(all) = std::fs::read(dir.join(&name[1..])) else {
                    let _ = guest.write_all(b"HTTP/1.1 404 No\r\nContent-Length: 0\r\n\r\n");
                    return;
                };
                let from = ask
                    .to_lowercase()
                    .split("range: bytes=")
                    .nth(1)
                    .and_then(|r| r.split('-').next()?.parse::<usize>().ok())
                    .filter(|f| *f < all.len());
                if from.is_some_and(|f| f > 0) && refuse_range == Some(name) {
                    let _ = guest.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    return;
                }
                let (code, at) = from.map_or(("200 OK", 0), |f| ("206 Partial Content", f));
                let head = format!(
                    "HTTP/1.1 {code}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {at}-{}/{}\r\nConnection: close\r\n\r\n",
                    all.len() - at, all.len() - 1, all.len()
                );
                let _ = guest.write_all(head.as_bytes());
                let _ = guest.write_all(&all[at..]);
            });
        }
    });
    port
}
/// Needs GStreamer's encoders, which the program itself doesn't.
#[test]
#[ignore = "makes and plays sound files for some seconds"]
fn the_equalizer_shapes_what_the_music_services_send() {
    gst::init().unwrap();
    let dir = tempfile::tempdir().unwrap();
    for (name, chain) in [
        ("yt.webm", "audioresample ! audio/x-raw,rate=48000 ! opusenc ! webmmux"),
        ("yt.m4a", "fdkaacenc ! mp4mux faststart=true"),
        ("sc.mp3", "lamemp3enc ! mpegaudioparse"),
    ] {
        let to = dir.path().join(name).to_string_lossy().replace('\\', "/");
        let made = gst::parse::launch(&format!(
            "audiotestsrc num-buffers=600 freq=1000 volume=0.1 ! audio/x-raw,rate=44100,channels=2 ! audioconvert ! {chain} ! filesink location=\"{to}\""
        ))
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        made.set_state(State::Playing).unwrap();
        let end = made.bus().unwrap().timed_pop_filtered(
            ClockTime::from_seconds(20),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        );
        assert_eq!(end.unwrap().type_(), gst::MessageType::Eos, "{name}");
        made.set_state(State::Null).unwrap();
    }
    std::fs::write(
        dir.path().join("sc.m3u8"),
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:14\n#EXTINF:13.9,\nsc.mp3\n#EXT-X-ENDLIST\n",
    )
    .unwrap();
    let port = serve(dir.path().to_path_buf(), None);
    let plays: Vec<_> = ["yt.webm", "yt.m4a", "sc.mp3", "sc.m3u8"]
        .into_iter()
        .map(|name| {
            std::thread::spawn(move || {
                let mut a = Audio::new(true).unwrap();
                let mut t = Track::empty();
                t.uri = format!("http://127.0.0.1:{port}/{name}").parse().unwrap();
                a.load(&t).unwrap();
                a.player.state(ClockTime::from_seconds(10)).0.unwrap();
                // The loudest sample of a while: the tone's height.
                let height = |a: &Audio| {
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    let mut top = 0f32;
                    for _ in 0..30 {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                        let wave = a.wave.lock().unwrap();
                        top = wave.iter().fold(top, |m, v| m.max(v.abs()))
                    }
                    top
                };
                let set = |a: &Audio, on, db| {
                    let mut tone = a.tone.lock().unwrap();
                    tone.on = on;
                    tone.gains[5] = db
                };
                let flat = height(&a);
                assert!(flat > 0.05, "{name}: no sound ({flat})");
                let mut said = format!("{name}:");
                for (on, db, wish) in [(true, 12., 12.), (true, -12., -12.), (false, 12., 0.)] {
                    set(&a, on, db);
                    let got = 20. * (height(&a) / flat).log10();
                    said += &format!(" {db:+} dB, on {on} -> {got:+.1} dB;");
                    assert!((got - wish).abs() < 1., "{said}");
                }
                println!("{said}");
            })
        })
        .collect();
    for p in plays {
        p.join().unwrap()
    }
}
/// Real songs, the file and the pieces, through the real player.
#[test]
#[ignore = "plays from YouTube Music for some seconds"]
fn songs_from_youtube_music_play_and_seek() {
    gst::init().unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    // A song, an Arabic one and one made for children.
    for id in ["hWhgrA2dhrk", "UuADYIYRmA8", "1-iKwZKc7Ok"] {
        for pieces in [false, true] {
            let from = std::time::Instant::now();
            let url = rt.block_on(async {
                if pieces {
                    super::ytm::stream_fallback(id, 1).await
                } else {
                    super::ytm::stream(id).await
                }
            });
            let Some(url) = url else {
                panic!("{id} pieces {pieces}: nothing to play");
            };
            let found = from.elapsed();
            let mut a = Audio::new(true).unwrap();
            let mut t = Track::empty();
            let kind = if url.path().contains("playlist") { "pieces" } else { "file" };
            t.uri = url;
            a.load(&t).unwrap();
            let ready = a.player.state(ClockTime::from_seconds(12)).0.is_ok();
            let began = from.elapsed();
            let loud = |a: &Audio| {
                std::thread::sleep(std::time::Duration::from_millis(1500));
                let wave = a.wave.lock().unwrap();
                wave.iter().fold(0f32, |m, v| m.max(v.abs()))
            };
            let first = loud(&a);
            assert!(a.seek(0.6), "{id}: no jump");
            let _ = a.player.state(ClockTime::from_seconds(10));
            let later = loud(&a);
            let (pos, len) = a.time();
            println!(
                "{id} {kind}: address {found:.1?}, playing {began:.1?} ({ready}), sound {first:.2}, after the jump {later:.2} at {} of {} s",
                pos / 1_000_000_000, len / 1_000_000_000
            );
            let there = pos as f64 / len as f64;
            assert!((0.5..0.7).contains(&there), "{id}: jumped to {there:.2}");
            assert!(first > 0.001 && later > 0.001, "{id}: silent");
        }
    }
}
/// Plays real songs, silently, on the real output with every processor busy.
#[test]
#[ignore = "network and a sound card; for half a minute"]
fn real_songs_wait_for_their_turn() {
    gst::init().unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut a = Audio::new(false).unwrap();
    a.volume(0.);
    let busy = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let go = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    for _ in 0..std::thread::available_parallelism().map_or(8, |n| n.get()) {
        let (busy, go) = (busy.clone(), go.clone());
        std::thread::spawn(move || {
            while go.load(std::sync::atomic::Ordering::Relaxed) {
                if !busy.load(std::sync::atomic::Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                std::hint::black_box((0..10_000).sum::<u64>());
            }
        });
    }
    let mut late = vec![];
    for (id, attempt) in [("hWhgrA2dhrk", 0), ("UuADYIYRmA8", 1)] {
        let mut t = Track::empty();
        t.uri = rt
            .block_on(async {
                match attempt {
                    0 => super::ytm::stream(id).await,
                    n => super::ytm::stream_fallback(id, n).await,
                }
            })
            .unwrap();
        a.load(&t).unwrap();
        let _ = a.player.state(ClockTime::from_seconds(12));
        std::thread::sleep(std::time::Duration::from_millis(1500));
        for load in [false, true] {
            busy.store(load, std::sync::atomic::Ordering::Relaxed);
            let now = || a.player.query_position::<ClockTime>().unwrap_or_default().nseconds();
            let (from, began) = (now(), std::time::Instant::now());
            let mut ahead = vec![];
            while began.elapsed().as_millis() < 5000 {
                let at = now();
                let end = a.scope.lock().unwrap().end().unwrap_or(0);
                ahead.push((end as f64 - at as f64) / 1e6);
                std::thread::sleep(std::time::Duration::from_millis(3));
            }
            let lost = began.elapsed().as_secs_f64() * 1000. - (now() - from) as f64 / 1e6;
            ahead.sort_by(f64::total_cmp);
            let (least, middle, most) = (ahead[0], ahead[ahead.len() / 2], ahead[ahead.len() - 1]);
            println!("{id} busy {load}: heard after {middle:.0} ms (from {least:.0} to {most:.0}); {lost:.0} ms lost in 5 s");
            late.push((least, middle, lost));
        }
        busy.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    go.store(false, std::sync::atomic::Ordering::Relaxed);
    a.set(State::Null).unwrap();
    assert!(late.iter().all(|(least, ms, lost)| *least > 40. && *ms < 200. && *lost < 60.), "{late:?}");
}
/// Records what this program plays (too quiet to hear) while the equalizer is changed.
#[cfg(windows)]
#[test]
#[ignore = "needs a sound output; for ten seconds"]
fn a_slider_is_heard_right_away() {
    use std::time::{Duration, Instant};
    gst::init().unwrap();
    let dir = tempfile::tempdir().unwrap();
    for (name, chain) in [
        ("yt.webm", "audioresample ! audio/x-raw,rate=48000 ! opusenc ! webmmux"),
        ("sc.mp3", "lamemp3enc ! mpegaudioparse"),
    ] {
        let to = dir.path().join(name).to_string_lossy().replace('\\', "/");
        let made = gst::parse::launch(&format!(
            "audiotestsrc num-buffers=1300 freq=1000 volume=0.1 ! audio/x-raw,rate=44100,channels=2 ! audioconvert ! {chain} ! filesink location=\"{to}\""
        ))
        .unwrap();
        made.set_state(State::Playing).unwrap();
        let ends = [gst::MessageType::Eos, gst::MessageType::Error];
        let end = made.bus().unwrap().timed_pop_filtered(ClockTime::from_seconds(20), &ends);
        assert_eq!(end.unwrap().type_(), gst::MessageType::Eos, "{name}");
        made.set_state(State::Null).unwrap();
    }
    std::fs::write(
        dir.path().join("sc.m3u8"),
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:31\n#EXTINF:30.1,\nsc.mp3\n#EXT-X-ENDLIST\n",
    )
    .unwrap();
    let port = serve(dir.path().to_path_buf(), None);
    // Each 5 ms: when, and how loud.
    let came = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(Instant, f32)>::new()));
    let to = came.clone();
    let _tap = super::tap::listen(std::process::id(), move |x| {
        let (now, all) = (Instant::now(), x.len());
        let mut to = to.lock().unwrap();
        for (i, part) in x.chunks_exact(480).enumerate() {
            let back = (all - (i + 1) * 480) as f64 / 96_000.;
            let top = part.iter().fold(0f32, |m, v| m.max(v.abs()));
            to.push((now - Duration::from_secs_f64(back), top));
        }
    })
    .unwrap();
    let mut a = Audio::new(false).unwrap();
    a.volume(0.02);
    let tone = |pre: f64| super::equalizer::Tone {
        on: true,
        gains: std::array::from_fn(|i| if i == 0 { pre } else { 0. }),
        ..Default::default()
    };
    for name in ["yt.webm", "sc.mp3", "sc.m3u8"] {
        *a.tone.lock().unwrap() = tone(0.);
        let mut t = Track::empty();
        t.uri = format!("http://127.0.0.1:{port}/{name}").parse().unwrap();
        a.load(&t).unwrap();
        a.player.state(ClockTime::from_seconds(10)).0.unwrap();
        // (the sound card may take a moment to wake up)
        while a.time().0 < 1_500_000_000 {
            std::thread::sleep(Duration::from_millis(10));
        }
        came.lock().unwrap().clear();
        let mut delays = vec![];
        for i in 0..7 {
            if i == 4 {
                // The same right after a jump, and after a pause.
                assert!(a.seek(0.5));
                let _ = a.player.state(ClockTime::from_seconds(5));
                std::thread::sleep(Duration::from_millis(100));
                came.lock().unwrap().clear();
            }
            if i == 5 {
                a.set(State::Paused).unwrap();
                std::thread::sleep(Duration::from_millis(400));
                a.set(State::Playing).unwrap();
                std::thread::sleep(Duration::from_millis(100));
                came.lock().unwrap().clear();
            }
            let quiet = i % 2 == 0;
            let when = Instant::now();
            *a.tone.lock().unwrap() = tone(if quiet { -12. } else { 0. });
            // Right after a start the output still has its half a second, so there it takes longer.
            std::thread::sleep(Duration::from_millis(if i > 3 { 1200 } else { 450 }));
            let came = came.lock().unwrap();
            let heard = came.iter().find(|(at, v)| *at > when && (*v < 0.0011) == quiet);
            let heard = heard.unwrap_or_else(|| panic!("{name}: change {i} is not heard"));
            delays.push(heard.0.duration_since(when).as_millis());
        }
        let came = came.lock().unwrap();
        let holes = came.iter().filter(|(_, v)| *v < 0.0003).count();
        println!("{name}: heard after {delays:?} ms; {holes} holes in {} pieces", came.len());
        assert!(delays[..4].iter().chain(&delays[6..]).all(|d| *d < 220) && holes == 0);
        assert!(delays[4..6].iter().all(|d| *d < 800));
    }
    a.set(State::Null).unwrap();
}
/// The slider stays where it was let go, and the song goes on from exactly there.
#[test]
#[ignore = "needs the network and a sound output"]
fn a_jump_never_shows_the_beginning() {
    use std::time::{Duration, Instant};
    gst::init().unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut a = Audio::new(false).unwrap();
    a.volume(0.);
    for id in ["J7p4bzqLvCw", "UuADYIYRmA8", "pieces", "E6aGEXfyi_o"] {
        let mut t = Track::empty();
        t.uri = rt
            .block_on(async {
                match id {
                    "pieces" => super::ytm::stream_fallback("J7p4bzqLvCw", 1).await,
                    _ => super::ytm::stream(id).await,
                }
            })
            .unwrap();
        a.load(&t).unwrap();
        a.player.state(ClockTime::from_seconds(12)).0.unwrap();
        std::thread::sleep(Duration::from_millis(1200));
        let len = a.time().1;
        for f in [0.63, 0.21, 0.87] {
            assert!(a.seek(f), "{id}");
            let (start, to) = (Instant::now(), len as f64 * f / 1e6);
            let mut sound = None;
            while start.elapsed() < Duration::from_millis(1800) {
                let (pos, all) = a.time();
                let off = pos as f64 / 1e6 - to;
                let pixel = len as f64 / 219e6;
                assert!((-pixel - 30. ..1900.).contains(&off) && all == len, "{id}: {off} ms off, {all}");
                if sound.is_none() && a.jump.get().is_none() {
                    sound = Some(start.elapsed())
                }
                std::thread::sleep(Duration::from_millis(3));
            }
            let on = a.time().0 as f64 / 1e6 - to;
            println!("{id} {f}: goes on after {sound:.0?}, {on:.0} ms further on");
            assert!(on > 300. - len as f64 / 219e6, "{id}: it stands still");
        }
    }
    // The same while it is paused; it goes on from there.
    a.set(State::Paused).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let to = a.time().1 as f64 * 0.4;
    assert!(a.seek(0.4));
    std::thread::sleep(Duration::from_millis(1500));
    let pixel = a.time().1 as f64 / 219.;
    assert!((a.time().0 as f64 - to).abs() < pixel + 1e8, "paused: {}", a.time().0);
    a.set(State::Playing).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let on = a.time().0 as f64 - to;
    println!("after a pause {:.0} ms further on", on / 1e6);
    assert!((3e8 - pixel..1.7e9).contains(&on));
    // Back to the beginning.
    assert!(a.seek(0.));
    std::thread::sleep(Duration::from_millis(1800));
    assert!((3e8..1.9e9).contains(&(a.time().0 as f64)), "{}", a.time().0);
    // Twice at once, and a new song begins at its beginning.
    assert!(a.seek(0.2) && a.seek(0.5));
    assert_eq!(a.time().0, (a.time().1 as f64 * 0.5) as u64);
    a.set(State::Null).unwrap();
    assert_eq!(a.time().0, 0);
}
fn rate_by_size(uri: &str, len: u64, ask: impl Fn() -> Option<u64>) -> u32 {
    let Ok(url) = url::Url::parse(uri) else {
        return 0;
    };
    // (YouTube's addresses tell the file's bytes and its seconds)
    let said = |key: &str| {
        let found = url.query_pairs().find(|(k, _)| k == key);
        found.and_then(|(_, v)| v.parse::<f64>().ok()).filter(|v| *v > 0.)
    };
    let seconds = len as f64 / 1e9;
    let (bytes, seconds) = match url.scheme() {
        "file" => {
            let file = url.to_file_path().ok().and_then(|f| f.metadata().ok());
            (file.map(|f| f.len() as f64), seconds)
        }
        // (a list of pieces: its own size says nothing)
        _ if url.path().contains(".m3u8") => (None, seconds),
        _ => match (said("clen"), said("dur")) {
            (Some(bytes), Some(dur)) => (Some(bytes), dur),
            _ => (ask().map(|b| b as f64), seconds),
        },
    };
    let rate = bytes.filter(|_| seconds > 1.).map_or(0., |b| b * 8. / seconds / 1000.);
    if (16. ..=5000.).contains(&rate) {
        rate.round() as u32
    } else {
        0
    }
}
#[test]
fn a_files_size_tells_its_rate() {
    let none = || None;
    let you = "https://a.googlevideo.com/videoplayback?itag=251&clen=3433514&dur=212.061";
    assert_eq!(rate_by_size(you, 0, none), 130);
    assert_eq!(rate_by_size("https://a.b/song.mp3", 100_000_000_000, || Some(1_600_000)), 128);
    assert_eq!(rate_by_size("https://a.b/list.m3u8?x=1", 100_000_000_000, || Some(1_600_000)), 0);
    assert_eq!(rate_by_size("https://a.b/song", 0, || Some(1_600_000)), 0);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("kept song.webm");
    std::fs::write(&file, vec![0; 160_000]).unwrap();
    let kept = url::Url::from_file_path(&file).unwrap();
    assert_eq!(rate_by_size(kept.as_str(), 10_000_000_000, none), 128);
}
/// A server that ends the connection in the middle of a song, with the song's size told or not.
#[cfg(test)]
fn cut_off(song: Vec<u8>, keep: usize, told: bool) -> u16 {
    use std::io::{BufRead, BufReader, Write};
    let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = door.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut guest in door.incoming().flatten() {
            let ask = BufReader::new(&mut guest);
            for line in ask.lines().map_while(Result::ok) {
                if line.is_empty() {
                    break;
                }
            }
            let size = if told { format!("Content-Length: {}\r\n", song.len()) } else { String::new() };
            let _ = guest.write_all(format!(
                "HTTP/1.1 200 OK\r\n{size}Content-Type: audio/wav\r\nConnection: close\r\n\r\n"
            ).as_bytes());
            let _ = guest.write_all(&song[..keep]);
            // Let the decoder start playback before closing the socket.
            std::thread::sleep(std::time::Duration::from_millis(800));
            let _ = guest.shutdown(std::net::Shutdown::Write);
        }
    });
    port
}
/// What `App::broke_off` and `App::get_again` build on.
#[test]
#[ignore = "needs GLib's schemas (GSETTINGS_SCHEMA_DIR) and three seconds"]
fn how_a_cut_connection_is_told() {
    gst::init().unwrap();
    let size = 60u32 * 16000;
    let mut wav = b"RIFF".to_vec();
    wav.extend((size + 36).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    for n in [16u32, 0x10001, 8000, 16000, 0x100002] {
        wav.extend(n.to_le_bytes())
    }
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    wav.extend(vec![0u8; size as usize]);
    for told in [true, false] {
        let port = cut_off(wav.clone(), 3 * 16000, told);
        let mut a = Audio::new(true).unwrap();
        // Exercise the decoder even when the fixture never fills the normal network queue.
        a.player.set_property_from_str("flags", "audio+soft-volume");
        let mut t = Track::empty();
        t.uri = format!("http://127.0.0.1:{port}/a.wav").parse().unwrap();
        a.load(&t).unwrap();
        let mut heard = (0, 0);
        let end = (0..200).find_map(|_| {
            if a.time().0 > 0 {
                heard = a.time()
            }
            let ends = [gst::MessageType::Eos, gst::MessageType::Error];
            a.player.bus().unwrap().timed_pop_filtered(ClockTime::from_mseconds(50), &ends)
        });
        let end = end.expect("the truncated response did not end");
        match end.view() {
            gst::MessageView::Error(e) => {
                assert!(
                    heard.0 > 0,
                    "the response ended before audio played (Content-Length: {told}): {} {:?}",
                    e.error(),
                    e.debug(),
                );
            }
            gst::MessageView::Eos(_) if !told => {
                // An undeclared HTTP length can end cleanly. The WAV duration still exposes the cut.
                assert!(super::ended_early(heard, 0).is_some(), "{heard:?}");
                assert!(!a.can_jump());
            }
            _ => panic!("expected an error for a short response with Content-Length"),
        }
    }
}
