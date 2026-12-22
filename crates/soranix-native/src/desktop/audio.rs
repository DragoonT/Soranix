use super::queue::Track;
use gstreamer::{self as gst, prelude::*, ClockTime, State};

#[cfg(not(target_endian = "little"))]
compile_error!("The sound is handled as little-endian floats");
fn bytes_as_samples(bytes: &mut [u8]) -> (&mut [u8], &mut [f32], &mut [u8]) {
    // SAFETY: every bit pattern is a valid f32, and align_to_mut only hands out the aligned
    // middle part.
    unsafe { bytes.align_to_mut::<f32>() }
}

pub struct Audio {
    pub wave: std::sync::Arc<std::sync::Mutex<Vec<f32>>>,
    pub appsrc: std::sync::Arc<std::sync::Mutex<Option<gst::Element>>>,
    pub player: gst::Element,
    pub state: State,
    /// Preamp, equalizer and balance; the streaming thread reads it for every buffer.
    pub tone: super::equalizer::Shared,
}
impl Audio {
    pub fn new(test: bool) -> Result<Self, Box<dyn std::error::Error>> {
        let player = gst::ElementFactory::make("playbin").build()?;
        player.set_property_from_str("flags", "audio+soft-volume+buffering");
        let appsrc = std::sync::Arc::new(std::sync::Mutex::new(None));
        let appsrc_setup = appsrc.clone();
        player.connect("source-setup", false, move |values| {
            if let Ok(src) = values[1].get::<gst::Element>() {
                if src.find_property("user-agent").is_some() {
                    src.set_property(
                        "user-agent",
                        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                    );
                }
                if src.factory().is_some_and(|f| f.name() == "appsrc") {
                    let caps = gst::Caps::builder("audio/x-raw")
                        .field("format", "F32LE")
                        .field("layout", "interleaved")
                        .field("rate", 44100i32)
                        .field("channels", 2i32)
                        .build();
                    src.set_property("caps", &caps);
                    src.set_property_from_str("format", "time");
                    src.set_property_from_str("stream-type", "stream");
                    src.set_property("is-live", false);
                    src.set_property("block", true);
                    src.set_property("max-bytes", 352_800u64);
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
        let (samples, wanted) = (wave.clone(), tone.clone());
        let filter = std::sync::Mutex::new(super::equalizer::Filter::default());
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
            appsrc,
            player,
            state: State::Null,
            tone,
        })
    }
    pub fn set(&mut self, state: State) -> Result<(), gst::StateChangeError> {
        if state == State::Null {
            let old = self.appsrc.lock().unwrap().take();
            if let Some(src) = old {
                let _ = src.emit_by_name::<gst::FlowReturn>("end-of-stream", &[]);
            }
        }
        self.player.set_state(state)?;
        self.state = state;
        Ok(())
    }
    pub fn load(&mut self, track: &Track) -> Result<(), gst::StateChangeError> {
        self.set(State::Null)?;
        self.player.set_property("uri", track.uri.as_str());
        self.set(State::Playing)
    }
    pub fn load_pcm(
        &mut self,
    ) -> Result<std::sync::Arc<std::sync::Mutex<Option<gst::Element>>>, gst::StateChangeError> {
        self.set(State::Null)?;
        *self.appsrc.lock().unwrap() = None;
        self.player.set_property("uri", "appsrc://");
        self.set(State::Playing)?;
        Ok(self.appsrc.clone())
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
    pub fn time(&self) -> (u64, u64) {
        let pos = self
            .player
            .query_position::<ClockTime>()
            .unwrap_or_default();
        let len = self
            .player
            .query_duration::<ClockTime>()
            .unwrap_or_default();
        (pos.nseconds(), len.nseconds().max(1))
    }
    pub fn seek(&self, f: f64) -> bool {
        let len = self.time().1;
        len > 1
            && self
                .player
                .seek_simple(
                    gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT,
                    ClockTime::from_nseconds((len as f64 * f.clamp(0., 1.)) as u64),
                )
                .is_ok()
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        let _ = self.set(State::Null);
    }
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

// Match the classic analyzer's logarithmic spacing, release and peak hold.
/// The time between two pictures of the analyser and the visualizer. How far their bars fall
/// and move with each picture is meant for this.
pub(super) const FRAME: std::time::Duration = std::time::Duration::from_micros(33_333);
#[derive(Default)]
pub(super) struct MiniMeter {
    pub bars: [f32; 19],
    pub peaks: [f32; 19],
}
impl MiniMeter {
    pub fn update(&mut self, db: &[f32; 256]) {
        let edge = |i: usize| (2. * (179_f64 / 2.).powf(i as f64 / 19.)).floor() as usize;
        for i in 0..19 {
            let lo = edge(i);
            let hi = edge(i + 1).max(lo + 1);
            let level = db[lo..hi].iter().copied().fold(-100., f32::max);
            let target = ((level + 100.) / 70. * 255. / 230.).clamp(0., 1.);
            self.bars[i] = target.max(self.bars[i] - 0.06);
            self.peaks[i] = self.bars[i].max(self.peaks[i] - 0.012);
        }
    }
}

#[test]
fn mini_meter_releases_peaks_more_slowly_than_bars() {
    let mut meter = MiniMeter::default();
    let mut db = [-100.; 256];
    db[50] = -24.;
    meter.update(&db);
    let i = meter.bars.iter().position(|v| *v == 1.).unwrap();
    assert_eq!(meter.bars.iter().filter(|v| **v > 0.).count(), 1);
    meter.update(&[-100.; 256]);
    assert!(meter.peaks[i] > meter.bars[i]);
    for _ in 0..100 {
        meter.update(&[-100.; 256])
    }
    assert_eq!(meter.peaks, [0.; 19]);
}
