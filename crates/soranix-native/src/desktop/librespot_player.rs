// Native Spotify Premium audio streaming via librespot, feeding decoded F32LE
// PCM into Soranix's GStreamer playbin (appsrc://) so EQ, balance, soft-volume,
// spectrum analyzer, oscilloscope, and all 17 visualizers work natively.
use gstreamer::{self as gst, prelude::*};
use librespot_core::{
    authentication::Credentials, cache::Cache, config::SessionConfig, session::Session, SpotifyUri,
};
use librespot_playback::{
    audio_backend::{Sink, SinkError, SinkResult},
    config::{Bitrate, PlayerConfig},
    convert::Converter,
    decoder::AudioPacket,
    mixer::NoOpVolume,
    player::{Player, PlayerEvent},
};
use std::{collections::VecDeque, path::Path};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub(super) struct LibrespotClock {
    pub active: bool,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub updated_at: Instant,
}

/// The folder of the songs that were played.
const SONGS: &str = "songs";
pub fn clear_songs(cache_dir: &Path) {
    let _ = std::fs::remove_dir_all(cache_dir.join(SONGS));
}

impl Default for LibrespotClock {
    fn default() -> Self {
        Self {
            active: false,
            playing: false,
            position_ms: 0,
            duration_ms: 0,
            updated_at: Instant::now(),
        }
    }
}

impl LibrespotClock {
    pub fn current_time_ns(&self) -> (u64, u64) {
        let mut pos = self.position_ms;
        if self.playing {
            pos = pos.saturating_add(self.updated_at.elapsed().as_millis() as u64);
        }
        if self.duration_ms > 0 {
            pos = pos.min(self.duration_ms);
        }
        (
            pos.saturating_mul(1_000_000),
            self.duration_ms.max(1).saturating_mul(1_000_000),
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum LibrespotUiEvent {
    EndOfTrack(u64),
    Unavailable(u64),
    Playing(u64),
    Paused(u64),
}

fn player_event(c: &mut LibrespotClock, ev: PlayerEvent, play_id: u64) -> Option<LibrespotUiEvent> {
    match ev {
        PlayerEvent::Playing { position_ms, .. }
        | PlayerEvent::PositionCorrection { position_ms, .. }
        | PlayerEvent::PositionChanged { position_ms, .. } => {
            let was_playing = c.playing;
            c.playing = true;
            c.position_ms = position_ms as u64;
            c.updated_at = Instant::now();
            (!was_playing).then_some(LibrespotUiEvent::Playing(play_id))
        }
        PlayerEvent::Seeked { position_ms, .. } => {
            c.position_ms = position_ms as u64;
            c.updated_at = Instant::now();
            None
        }
        PlayerEvent::Paused { position_ms, .. } => {
            c.playing = false;
            c.position_ms = position_ms as u64;
            c.updated_at = Instant::now();
            Some(LibrespotUiEvent::Paused(play_id))
        }
        PlayerEvent::EndOfTrack { .. } => {
            c.playing = false;
            Some(LibrespotUiEvent::EndOfTrack(play_id))
        }
        PlayerEvent::Unavailable { .. } => {
            c.active = false;
            c.playing = false;
            Some(LibrespotUiEvent::Unavailable(play_id))
        }
        _ => None,
    }
}

struct GstPcmSink {
    appsrc_slot: Arc<Mutex<Option<gst::Element>>>,
    stop_flag: Arc<AtomicBool>,
}

impl GstPcmSink {
    fn new(appsrc_slot: Arc<Mutex<Option<gst::Element>>>, stop_flag: Arc<AtomicBool>) -> Self {
        Self {
            appsrc_slot,
            stop_flag,
        }
    }
}

impl Sink for GstPcmSink {
    fn start(&mut self) -> SinkResult<()> {
        self.stop_flag.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn stop(&mut self) -> SinkResult<()> {
        self.stop_flag.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn write(&mut self, packet: AudioPacket, converter: &mut Converter) -> SinkResult<()> {
        if self.stop_flag.load(Ordering::SeqCst) {
            return Ok(());
        }
        let samples = match packet {
            AudioPacket::Samples(s) => s,
            AudioPacket::Raw(_) => return Ok(()),
        };
        if samples.is_empty() {
            return Ok(());
        }
        let f32s = converter.f64_to_f32(&samples);
        let mut bytes = Vec::with_capacity(f32s.len() * 4);
        for s in f32s {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        let src = loop {
            if self.stop_flag.load(Ordering::SeqCst) {
                return Ok(());
            }
            if let Some(el) = self.appsrc_slot.lock().unwrap().clone() {
                break el;
            }
            if Instant::now() >= deadline {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let mut buf =
            gst::Buffer::with_size(bytes.len()).map_err(|e| SinkError::OnWrite(e.to_string()))?;
        {
            let buf_ref = buf
                .get_mut()
                .ok_or_else(|| SinkError::OnWrite("Buffer not writable".into()))?;
            let mut map = buf_ref
                .map_writable()
                .map_err(|e| SinkError::OnWrite(e.to_string()))?;
            map.as_mut_slice().copy_from_slice(&bytes);
        }
        let flow = src.emit_by_name::<gst::FlowReturn>("push-buffer", &[&buf]);
        match flow {
            gst::FlowReturn::Ok | gst::FlowReturn::Flushing | gst::FlowReturn::Eos => Ok(()),
            other => Err(SinkError::OnWrite(format!("appsrc push failed: {other:?}"))),
        }
    }
}

type UiCallback = Box<dyn Fn(LibrespotUiEvent) + Send + Sync>;

#[derive(Default)]
struct PlayRequests {
    pending: VecDeque<Option<u64>>,
    current: Option<(u64, u64)>,
}

impl PlayRequests {
    fn load(&mut self, play_id: u64) {
        self.current = None;
        self.pending.push_back(Some(play_id));
    }

    fn stop(&mut self) {
        self.current = None;
        // Keep the slot so its acknowledgement can't be mistaken for a later load's.
        if let Some(last) = self.pending.back_mut() {
            *last = None;
        }
    }

    fn for_event(&mut self, ev: &PlayerEvent) -> Option<u64> {
        let backend_id = match ev {
            // Librespot acknowledges every load in command order, including a repeated URI.
            PlayerEvent::PlayRequestIdChanged { play_request_id } => {
                let play_id = self.pending.pop_front().flatten();
                if self.pending.is_empty() {
                    self.current = play_id.map(|id| (*play_request_id, id));
                }
                return None;
            }
            PlayerEvent::PositionChanged { play_request_id, .. } => *play_request_id,
            _ => ev.get_play_request_id()?,
        };
        let (current, play_id) = self.current?;
        (backend_id == current).then_some(play_id)
    }
}

struct NativePlayer {
    player: Arc<Player>,
    requests: Arc<Mutex<PlayRequests>>,
}

pub(super) struct LibrespotEngine {
    appsrc_slot: Arc<Mutex<Option<gst::Element>>>,
    stop_flag: Arc<AtomicBool>,
    epoch: AtomicU64,
    pub clock: Arc<Mutex<LibrespotClock>>,
    connect_lock: tokio::sync::Mutex<()>,
    session: Mutex<Option<Session>>,
    player: Mutex<Option<NativePlayer>>,
    ui_cb: Arc<Mutex<Option<UiCallback>>>,
}

impl LibrespotEngine {
    pub fn new(appsrc_slot: Arc<Mutex<Option<gst::Element>>>) -> Self {
        Self {
            appsrc_slot,
            stop_flag: Arc::new(AtomicBool::new(false)),
            epoch: AtomicU64::new(0),
            clock: Arc::new(Mutex::new(LibrespotClock::default())),
            connect_lock: tokio::sync::Mutex::new(()),
            session: Mutex::new(None),
            player: Mutex::new(None),
            ui_cb: Arc::new(Mutex::new(None)),
        }
    }

    fn is_current_epoch(&self, epoch: u64) -> bool {
        self.epoch.load(Ordering::SeqCst) == epoch
    }

    pub fn is_active(&self) -> bool {
        self.clock.lock().unwrap().active
    }

    pub fn set_ui_callback(&self, cb: impl Fn(LibrespotUiEvent) + Send + Sync + 'static) {
        *self.ui_cb.lock().unwrap() = Some(Box::new(cb));
    }

    /// The lasting sign-in that belongs to this access: what Spotify's apps hand to a player.
    /// Without `fresh` the one from last time will do.
    #[cfg(windows)]
    pub async fn lasting(
        access: &str,
        dir: &Path,
        fresh: bool,
    ) -> std::result::Result<Credentials, String> {
        let cache = Cache::new(Some(dir), None::<&Path>, None::<&Path>, None)
            .map_err(|e| e.to_string())?;
        if let Some(known) = cache.credentials().filter(|_| !fresh) {
            return Ok(known);
        }
        let session = Session::new(SessionConfig::default(), Some(cache.clone()));
        let login = session.connect(Credentials::with_access_token(access), true);
        let done = tokio::time::timeout(Duration::from_secs(20), login).await;
        session.shutdown();
        match done {
            Ok(Ok(())) => cache.credentials().ok_or("Spotify gave no lasting sign-in".into()),
            Ok(Err(e)) => Err(e.to_string()),
            Err(_) => Err("Spotify didn't answer".into()),
        }
    }

    pub async fn ensure_connected(
        &self,
        access_token: &str,
        cache_dir: &Path,
    ) -> std::result::Result<bool, String> {
        let epoch = self.epoch.load(Ordering::SeqCst);
        let _guard = self.connect_lock.lock().await;
        if !self.is_current_epoch(epoch) {
            return Err("Spotify disconnected".into());
        }
        if let Some(existing) = self.session.lock().unwrap().clone() {
            if !existing.is_invalid() && self.player.lock().unwrap().is_some() {
                return Ok(existing
                    .get_user_attribute("type")
                    .is_none_or(|kind| kind == "premium"));
            }
        }
        // (songs stay locked the way Spotify sends them; the oldest go first)
        let cache = Cache::new(
            Some(cache_dir),
            None::<&Path>,
            Some(&cache_dir.join(SONGS)),
            Some(1024 * 1024 * 1024),
        )
        .ok();
        let mut connected_session: Option<Session> = None;

        if !access_token.is_empty() {
            let s = Session::new(SessionConfig::default(), cache.clone());
            match s
                .connect(Credentials::with_access_token(access_token), true)
                .await
            {
                Ok(()) => connected_session = Some(s),
                Err(e) => {
                    s.shutdown();
                    if let Some(cached) = cache.as_ref().and_then(Cache::credentials) {
                        let s2 = Session::new(SessionConfig::default(), cache.clone());
                        if s2.connect(cached, true).await.is_ok() {
                            connected_session = Some(s2);
                        } else {
                            s2.shutdown();
                            return Err(format!("librespot login failed: {e}"));
                        }
                    } else {
                        return Err(format!("librespot login failed: {e}"));
                    }
                }
            }
        } else if let Some(cached) = cache.as_ref().and_then(Cache::credentials) {
            let s = Session::new(SessionConfig::default(), cache.clone());
            s.connect(cached, true)
                .await
                .map_err(|e| format!("librespot cached login failed: {e}"))?;
            connected_session = Some(s);
        }

        let Some(session) = connected_session else {
            return Err("No Spotify credentials available for librespot".into());
        };
        // Spotify tells the kind of account a moment after the login: asking too early made every
        // account look like a free one.
        let mut kind = None;
        for _ in 0..50 {
            kind = session.get_user_attribute("type");
            if kind.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if kind.is_some_and(|k| k != "premium") {
            session.shutdown();
            return Ok(false);
        }
        if !self.is_current_epoch(epoch) {
            session.shutdown();
            let _ = std::fs::remove_file(cache_dir.join("credentials.json"));
            return Err("Spotify disconnected".into());
        }

        let player_config = PlayerConfig {
            bitrate: Bitrate::Bitrate320,
            position_update_interval: Some(Duration::from_millis(500)),
            ..PlayerConfig::default()
        };
        let appsrc_clone = self.appsrc_slot.clone();
        let stop_clone = self.stop_flag.clone();
        let player = Player::new(
            player_config,
            session.clone(),
            Box::new(NoOpVolume),
            move || Box::new(GstPcmSink::new(appsrc_clone.clone(), stop_clone.clone())),
        );

        let mut events = player.get_player_event_channel();
        let clock = self.clock.clone();
        let requests = Arc::new(Mutex::new(PlayRequests::default()));
        let event_requests = requests.clone();
        let ui_cb = self.ui_cb.clone();
        tokio::spawn(async move {
            let emit = |ev: LibrespotUiEvent| {
                if let Some(cb) = ui_cb.lock().unwrap().as_ref() {
                    cb(ev);
                }
            };
            while let Some(ev) = events.recv().await {
                let event = {
                    let mut requests = event_requests.lock().unwrap();
                    let Some(id) = requests.for_event(&ev) else { continue };
                    player_event(&mut clock.lock().unwrap(), ev, id)
                };
                if let Some(event) = event {
                    emit(event);
                }
            }
        });

        let previous = {
            let mut slot = self.player.lock().unwrap();
            let mut sess = self.session.lock().unwrap();
            if !self.is_current_epoch(epoch) {
                drop(sess);
                drop(slot);
                player.stop();
                session.shutdown();
                let _ = std::fs::remove_file(cache_dir.join("credentials.json"));
                return Err("Spotify disconnected".into());
            }
            if let Some(old) = slot.as_ref() {
                old.requests.lock().unwrap().stop();
            }
            *sess = Some(session);
            slot.replace(NativePlayer { player, requests })
        };
        drop(previous);
        Ok(true)
    }

    pub fn load_track(
        &self,
        uri_str: &str,
        duration_ms: u64,
        play_id: u64,
    ) -> std::result::Result<(), String> {
        let uri = SpotifyUri::from_uri(uri_str).map_err(|e| format!("Invalid Spotify URI: {e}"))?;
        let slot = self.player.lock().unwrap();
        let player = slot
            .as_ref()
            .ok_or_else(|| "librespot player not initialized".to_string())?;
        let mut requests = player.requests.lock().unwrap();
        requests.load(play_id);
        self.stop_flag.store(false, Ordering::SeqCst);
        {
            let mut c = self.clock.lock().unwrap();
            c.active = true;
            c.playing = false;
            c.position_ms = 0;
            c.duration_ms = duration_ms;
            c.updated_at = Instant::now();
        }
        player.player.load(uri, true, 0);
        Ok(())
    }

    pub fn pause(&self) {
        if let Some(p) = self.player.lock().unwrap().as_ref() {
            p.player.pause();
        }
        let mut c = self.clock.lock().unwrap();
        if c.playing {
            c.position_ms = c
                .position_ms
                .saturating_add(c.updated_at.elapsed().as_millis() as u64);
            c.playing = false;
            c.updated_at = Instant::now();
        }
    }

    pub fn resume(&self) {
        self.stop_flag.store(false, Ordering::SeqCst);
        if let Some(p) = self.player.lock().unwrap().as_ref() {
            p.player.play();
        }
        let mut c = self.clock.lock().unwrap();
        c.playing = true;
        c.updated_at = Instant::now();
    }

    pub fn seek(&self, pos_ms: u32) {
        if let Some(p) = self.player.lock().unwrap().as_ref() {
            p.player.seek(pos_ms);
        }
        let mut c = self.clock.lock().unwrap();
        c.position_ms = pos_ms as u64;
        c.updated_at = Instant::now();
    }

    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        let slot = self.player.lock().unwrap();
        if let Some(p) = slot.as_ref() {
            p.requests.lock().unwrap().stop();
            p.player.stop();
        }
        let mut c = self.clock.lock().unwrap();
        c.active = false;
        c.playing = false;
        c.position_ms = 0;
        c.updated_at = Instant::now();
    }

    pub fn disconnect(&self, cache_dir: &Path) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        self.stop();
        let old_session = {
            let _old_player = self.player.lock().unwrap().take();
            self.session.lock().unwrap().take()
        };
        if let Some(s) = old_session {
            s.shutdown();
        }
        let _ = std::fs::remove_file(cache_dir.join("credentials.json"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paused_seek_moves_the_position_without_starting_the_clock() {
        let mut clock = LibrespotClock {
            active: true,
            ..Default::default()
        };
        let track_id = SpotifyUri::from_uri("spotify:track:4iV5W9uYEdYUVa79Axb7Rh").unwrap();
        let event = PlayerEvent::Seeked {
            play_request_id: 1,
            track_id,
            position_ms: 9000,
        };
        assert!(player_event(&mut clock, event, 7).is_none());
        assert!(!clock.playing);
        assert_eq!(clock.position_ms, 9000);
    }

    #[test]
    fn old_native_events_cannot_end_a_new_request_for_the_same_track() {
        let uri = SpotifyUri::from_uri("spotify:track:4iV5W9uYEdYUVa79Axb7Rh").unwrap();
        let changed = |play_request_id| PlayerEvent::PlayRequestIdChanged { play_request_id };
        let end = |play_request_id| PlayerEvent::EndOfTrack {
            play_request_id,
            track_id: uri.clone(),
        };
        let mut requests = PlayRequests::default();
        requests.load(7);
        requests.for_event(&changed(0));
        assert_eq!(requests.for_event(&end(0)), Some(7));

        requests.load(8);
        assert_eq!(requests.for_event(&end(0)), None);
        requests.stop();
        requests.load(9);
        requests.for_event(&changed(1));
        assert_eq!(requests.for_event(&end(1)), None);
        requests.for_event(&changed(2));
        assert_eq!(requests.for_event(&end(0)), None);
        assert_eq!(requests.for_event(&end(2)), Some(9));

        requests.stop();
        assert_eq!(requests.for_event(&end(2)), None);
    }

    #[test]
    fn clock_interpolates_and_clamps_to_duration() {
        let mut c = LibrespotClock {
            active: true,
            playing: false,
            position_ms: 12_345,
            duration_ms: 20_000,
            updated_at: Instant::now() - Duration::from_secs(5),
        };
        assert_eq!(c.current_time_ns(), (12_345_000_000, 20_000_000_000));

        c.playing = true;
        let (pos, len) = c.current_time_ns();
        assert_eq!(len, 20_000_000_000);
        assert!(pos >= 17_000_000_000 && pos <= 20_000_000_000);

        c.updated_at = Instant::now() - Duration::from_secs(30);
        assert_eq!(c.current_time_ns(), (20_000_000_000, 20_000_000_000));
    }

    #[test]
    fn spotify_uri_parsing_supports_tracks_and_episodes() {
        assert!(SpotifyUri::from_uri("spotify:track:4iV5W9uYEdYUVa79Axb7Rh").is_ok());
        assert!(SpotifyUri::from_uri("spotify:episode:512ojhOuo1ktJprKbVcKyQ").is_ok());
        assert!(SpotifyUri::from_uri("https://example.com/bad").is_err());
    }

    #[tokio::test]
    async fn disconnect_cancels_an_in_flight_connection() {
        let dir = tempfile::tempdir().unwrap();
        let engine = LibrespotEngine::new(Arc::new(Mutex::new(None)));
        let hold = engine.connect_lock.lock().await;
        let fut = engine.ensure_connected("", dir.path());
        tokio::pin!(fut);
        tokio::select! {
            biased;
            res = &mut fut => panic!("connect should wait for lock: {res:?}"),
            () = std::future::ready(()) => {}
        }
        engine.disconnect(dir.path());
        drop(hold);
        let err = fut.await.unwrap_err();
        assert_eq!(err, "Spotify disconnected");
        assert!(!engine.is_active());
    }
}
