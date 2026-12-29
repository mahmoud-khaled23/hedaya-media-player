use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gstreamer as gst;
use gstreamer::prelude::*;

use crate::audio::events::EngineEvent;
use crate::models::{PlaybackState, Track};
use crate::utils::paths::file_uri;

struct GaplessArm {
    uri: String,
    track: Track,
}

struct SharedEngine {
    next: Mutex<Option<GaplessArm>>,
    current_track: Mutex<Option<Track>>,
    pending_transition: Mutex<Option<Track>>,
    generation: AtomicU64,
}

pub struct AudioEngine {
    playbin: gst::Element,
    shared: Arc<SharedEngine>,
    event_tx: async_channel::Sender<EngineEvent>,
    state: PlaybackState,
    volume: f64,
    bus_watch: Option<gst::bus::BusWatchGuard>,
    eos_flag: Arc<AtomicBool>,
    error_flag: Arc<AtomicBool>,
    accept_errors: Arc<AtomicBool>,
    provisional_error: Arc<AtomicBool>,
    arm_errors_after_polls: u8,
}

impl AudioEngine {
    pub fn new(event_tx: async_channel::Sender<EngineEvent>) -> anyhow::Result<Self> {
        gst::init()?;
        let playbin = gst::ElementFactory::make("playbin")
            .name("hedaya-playbin")
            .build()
            .map_err(|e| anyhow::anyhow!("failed to create GStreamer playbin: {e}"))?;

        if let Ok(sink_desc) = std::env::var("HEDAYA_AUDIO_SINK") {
            if !sink_desc.trim().is_empty() {
                match gst::parse::bin_from_description(&sink_desc, true) {
                    Ok(sink) => {
                        playbin.set_property("audio-sink", &sink);
                        tracing::info!("using custom audio sink: {sink_desc}");
                    }
                    Err(err) => {
                        tracing::warn!("invalid HEDAYA_AUDIO_SINK '{sink_desc}': {err}");
                    }
                }
            }
        }

        let shared = Arc::new(SharedEngine {
            next: Mutex::new(None),
            current_track: Mutex::new(None),
            pending_transition: Mutex::new(None),
            generation: AtomicU64::new(0),
        });

        {
            let shared = shared.clone();
            playbin.connect("about-to-finish", false, move |values| {
                let playbin = values[0].get::<gst::Element>().ok()?;
                let armed = shared.next.lock().ok().and_then(|mut slot| slot.take());
                if let Some(arm) = armed {
                    tracing::debug!("gapless: arming next URI {}", arm.uri);
                    playbin.set_property("uri", &arm.uri);
                    if let Ok(mut pending) = shared.pending_transition.lock() {
                        *pending = Some(arm.track.clone());
                    }
                }
                None
            });
        }

        let mut engine = Self {
            playbin,
            shared,
            event_tx,
            state: PlaybackState::Idle,
            volume: 1.0,
            bus_watch: None,
            eos_flag: Arc::new(AtomicBool::new(false)),
            error_flag: Arc::new(AtomicBool::new(false)),
            accept_errors: Arc::new(AtomicBool::new(true)),
            provisional_error: Arc::new(AtomicBool::new(false)),
            arm_errors_after_polls: 0,
        };
        engine.attach_bus_watch()?;
        engine.set_volume(1.0);
        Ok(engine)
    }

    pub fn state(&self) -> PlaybackState {
        self.state
    }

    pub fn volume(&self) -> f64 {
        self.volume
    }

    pub fn current_track(&self) -> Option<Track> {
        self.shared
            .current_track
            .lock()
            .ok()
            .and_then(|g| g.clone())
    }

    pub fn arm_next(&self, track: Option<Track>) {
        let mut slot = match self.shared.next.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        *slot = track.and_then(|track| match file_uri(std::path::Path::new(&track.path)) {
            Ok(uri) => Some(GaplessArm { uri, track }),
            Err(err) => {
                tracing::warn!("cannot arm gapless URI: {err}");
                None
            }
        });
    }

    pub fn play_track(&mut self, track: &Track) -> anyhow::Result<()> {
        if !std::path::Path::new(&track.path).exists() {
            self.set_state(PlaybackState::Error);
            let msg = format!("File is missing: {}", track.path);
            self.emit(EngineEvent::Error(msg.clone()));
            anyhow::bail!(msg);
        }
        let uri = file_uri(std::path::Path::new(&track.path))?;
        self.set_state(PlaybackState::Loading);
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut current) = self.shared.current_track.lock() {
            *current = Some(track.clone());
        }
        if let Ok(mut pending) = self.shared.pending_transition.lock() {
            *pending = None;
        }

        // Drop errors from the previous stream and fully reset playbin so a
        // later valid track can start after a pipeline error.
        self.accept_errors.store(false, Ordering::SeqCst);
        self.provisional_error.store(false, Ordering::SeqCst);
        self.arm_errors_after_polls = 0;
        let _ = self.playbin.set_state(gst::State::Null);
        // The GTK main loop already owns the default context while it handles
        // playback commands. Iterating it here re-enters the loop and panics.
        // Tests run outside that loop, so they can flush pending bus messages
        // before the next track starts.
        let ctx = glib::MainContext::default();
        let drained = if ctx.is_owner() {
            false
        } else {
            while ctx.pending() {
                let _ = ctx.iteration(false);
            }
            true
        };
        self.error_flag.store(false, Ordering::SeqCst);
        self.playbin.set_property("uri", &uri);
        self.playbin
            .set_state(gst::State::Playing)
            .map_err(|e| anyhow::anyhow!("failed to start playback: {e}"))?;
        if drained {
            self.accept_errors.store(true, Ordering::SeqCst);
        } else {
            // Let the running main loop deliver reset errors before they can be
            // attributed to this track. poll() arms acceptance afterwards.
            self.arm_errors_after_polls = 2;
        }
        self.emit(EngineEvent::TrackChanged(Some(Box::new(track.clone()))));
        Ok(())
    }

    pub fn play(&mut self) -> anyhow::Result<()> {
        if self.current_track().is_none() {
            anyhow::bail!("nothing to play");
        }
        self.playbin
            .set_state(gst::State::Playing)
            .map_err(|e| anyhow::anyhow!("failed to resume playback: {e}"))?;
        self.set_state(PlaybackState::Playing);
        Ok(())
    }

    pub fn pause(&mut self) -> anyhow::Result<()> {
        if !matches!(self.state, PlaybackState::Playing | PlaybackState::Loading) {
            return Ok(());
        }
        self.playbin
            .set_state(gst::State::Paused)
            .map_err(|e| anyhow::anyhow!("failed to pause playback: {e}"))?;
        self.set_state(PlaybackState::Paused);
        Ok(())
    }

    pub fn stop(&mut self) -> anyhow::Result<()> {
        self.arm_errors_after_polls = 0;
        self.provisional_error.store(false, Ordering::SeqCst);
        self.accept_errors.store(true, Ordering::SeqCst);
        self.arm_next(None);
        // about-to-finish can replace the playbin URI with the next track
        // before that stream starts. Cancel that hand-off so Play resumes the
        // track that was actually stopped.
        if let Ok(mut pending) = self.shared.pending_transition.lock() {
            *pending = None;
        }
        let _ = self.playbin.set_state(gst::State::Ready);
        if let Some(track) = self.current_track() {
            if let Ok(uri) = file_uri(std::path::Path::new(&track.path)) {
                self.playbin.set_property("uri", &uri);
            }
            self.set_state(PlaybackState::Stopped);
        } else {
            self.set_state(PlaybackState::Idle);
        }
        Ok(())
    }

    /// Drop the loaded stream and its track identity.
    ///
    /// Used when the queue no longer has a current item, so display,
    /// persistence, and restore cannot keep an obsolete engine track.
    pub fn unload(&mut self) -> anyhow::Result<()> {
        self.arm_errors_after_polls = 0;
        self.provisional_error.store(false, Ordering::SeqCst);
        self.accept_errors.store(true, Ordering::SeqCst);
        self.arm_next(None);
        if let Ok(mut current) = self.shared.current_track.lock() {
            *current = None;
        }
        if let Ok(mut pending) = self.shared.pending_transition.lock() {
            *pending = None;
        }
        let _ = self.playbin.set_state(gst::State::Ready);
        self.set_state(PlaybackState::Idle);
        Ok(())
    }

    pub fn is_seekable(&self) -> bool {
        if !self.state.is_active() {
            return false;
        }
        let mut query = gst::query::Seeking::new(gst::Format::Time);
        self.playbin.query(&mut query);
        query.result().0
    }

    pub fn seek_ms(&mut self, position_ms: u64) -> anyhow::Result<()> {
        if !self.state.is_active() || !self.is_seekable() {
            anyhow::bail!("seek unavailable");
        }
        let pos = gst::ClockTime::from_mseconds(position_ms);
        self.playbin
            .seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT, pos)
            .map_err(|e| anyhow::anyhow!("seek failed: {e}"))?;
        self.emit_position();
        Ok(())
    }

    pub fn set_volume(&mut self, volume: f64) {
        self.volume = volume.clamp(0.0, 1.0);
        self.playbin.set_property("volume", self.volume);
        self.emit(EngineEvent::VolumeChanged(self.volume));
    }

    pub fn position_ms(&self) -> u64 {
        self.playbin
            .query_position::<gst::ClockTime>()
            .map(|t| t.mseconds())
            .unwrap_or(0)
    }

    pub fn duration_ms(&self) -> u64 {
        self.playbin
            .query_duration::<gst::ClockTime>()
            .map(|t| t.mseconds())
            .unwrap_or_else(|| self.current_track().map(|t| t.duration_ms).unwrap_or(0))
    }

    pub fn poll(&mut self) {
        if self.arm_errors_after_polls > 0 {
            self.arm_errors_after_polls -= 1;
            // Pending Playing is not enough: a stream that already failed can
            // still report a pending transition. Only a reached Playing/Paused
            // state means a provisional reset error can be ignored.
            let playing = self.pipeline_has_started();
            if playing || self.arm_errors_after_polls == 0 {
                let provisional = self.provisional_error.swap(false, Ordering::SeqCst);
                self.arm_errors_after_polls = 0;
                self.accept_errors.store(true, Ordering::SeqCst);
                if provisional && !playing {
                    self.error_flag.store(true, Ordering::SeqCst);
                }
            }
        }
        if self.take_error() {
            let _ = self.playbin.set_state(gst::State::Ready);
            self.set_state(PlaybackState::Error);
            return;
        }
        if matches!(self.state, PlaybackState::Playing | PlaybackState::Loading) {
            if self.state == PlaybackState::Loading {
                let (_, current, _) = self.playbin.state(gst::ClockTime::ZERO);
                if current == gst::State::Playing {
                    self.set_state(PlaybackState::Playing);
                }
            }
            self.emit_position();
        }
    }

    pub fn take_eos(&self) -> bool {
        self.eos_flag.swap(false, Ordering::SeqCst)
    }

    pub fn take_error(&self) -> bool {
        self.error_flag.swap(false, Ordering::SeqCst)
    }

    fn pipeline_has_started(&self) -> bool {
        let (_, current, _) = self.playbin.state(gst::ClockTime::ZERO);
        matches!(current, gst::State::Playing | gst::State::Paused)
    }

    fn emit_position(&self) {
        self.emit(EngineEvent::Position {
            position_ms: self.position_ms(),
            duration_ms: self.duration_ms(),
        });
    }

    fn set_state(&mut self, state: PlaybackState) {
        if self.state != state {
            self.state = state;
            self.emit(EngineEvent::StateChanged(state));
        }
    }

    fn emit(&self, event: EngineEvent) {
        if let Err(err) = self.event_tx.send_blocking(event) {
            tracing::warn!("playback event channel closed: {err}");
        }
    }

    fn attach_bus_watch(&mut self) -> anyhow::Result<()> {
        let bus = self
            .playbin
            .bus()
            .ok_or_else(|| anyhow::anyhow!("playbin has no bus"))?;
        let tx = self.event_tx.clone();
        let playbin = self.playbin.clone();
        let eos_flag = self.eos_flag.clone();
        let error_flag = self.error_flag.clone();
        let accept_errors = self.accept_errors.clone();
        let provisional_error = self.provisional_error.clone();
        let shared = self.shared.clone();

        let guard = bus.add_watch_local(move |_, msg| {
            use gst::MessageView;
            match msg.view() {
                MessageView::Eos(_) => {
                    eos_flag.store(true, Ordering::SeqCst);
                    let _ = tx.send_blocking(EngineEvent::EndOfStream);
                    let _ = tx.send_blocking(EngineEvent::StateChanged(PlaybackState::Stopped));
                }
                MessageView::Error(err) => {
                    let detail = err.error().to_string();
                    let debug_info = err
                        .debug()
                        .map(|value| value.to_string())
                        .unwrap_or_default();
                    let message = friendly_playback_error(&detail, &debug_info, &shared);
                    tracing::error!("GStreamer error: {detail} ({debug_info})");
                    if accept_errors.load(Ordering::SeqCst) {
                        error_flag.store(true, Ordering::SeqCst);
                        let _ = playbin.set_state(gst::State::Ready);
                        let _ = tx.send_blocking(EngineEvent::Error(message));
                        let _ = tx.send_blocking(EngineEvent::StateChanged(PlaybackState::Error));
                    } else {
                        provisional_error.store(true, Ordering::SeqCst);
                    }
                }
                MessageView::StateChanged(state)
                    if state.src().map(|s| s == &playbin).unwrap_or(false) =>
                {
                    if state.current() == gst::State::Playing {
                        let _ = tx.send_blocking(EngineEvent::StateChanged(PlaybackState::Playing));
                    }
                }
                MessageView::StreamStart(_) => {
                    if let Ok(mut pending) = shared.pending_transition.lock() {
                        if let Some(track) = pending.take() {
                            if let Ok(mut current) = shared.current_track.lock() {
                                *current = Some(track.clone());
                            }
                            let _ = tx.send_blocking(EngineEvent::TrackChanged(Some(Box::new(
                                track.clone(),
                            ))));
                            let _ = tx.send_blocking(EngineEvent::GaplessTransition {
                                from_id: None,
                                to_id: track.id,
                            });
                        }
                    }
                }
                MessageView::AsyncDone(_) | MessageView::DurationChanged(_) => {
                    let position = playbin
                        .query_position::<gst::ClockTime>()
                        .map(|t| t.mseconds())
                        .unwrap_or(0);
                    let duration = playbin
                        .query_duration::<gst::ClockTime>()
                        .map(|t| t.mseconds())
                        .unwrap_or(0);
                    let _ = tx.send_blocking(EngineEvent::Position {
                        position_ms: position,
                        duration_ms: duration,
                    });
                }
                _ => {}
            }
            glib::ControlFlow::Continue
        })?;
        self.bus_watch = Some(guard);
        Ok(())
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        let _ = self.playbin.set_state(gst::State::Null);
    }
}

fn friendly_playback_error(detail: &str, debug: &str, shared: &SharedEngine) -> String {
    let track = shared.current_track.lock().ok().and_then(|g| g.clone());
    let format = track
        .as_ref()
        .map(|t| t.format.clone())
        .unwrap_or_else(|| "audio".into());
    let path = track
        .as_ref()
        .map(|t| t.path.clone())
        .unwrap_or_else(|| "unknown file".into());
    let combined = format!("{detail} {debug}").to_ascii_lowercase();
    if combined.contains("no decoder")
        || combined.contains("missing plugin")
        || combined.contains("no suitable decoder")
        || combined.contains("not-linked")
    {
        format!(
            "Cannot play {format} file '{path}'. A GStreamer decoder plugin for this format is missing. Install the matching Fedora GStreamer plugins and try again. Hedaya will not download codecs automatically."
        )
    } else if combined.contains("no such file") || combined.contains("not found") {
        format!("Cannot play '{path}': the file is missing.")
    } else {
        format!("Playback failed for '{path}': {detail}")
    }
}
