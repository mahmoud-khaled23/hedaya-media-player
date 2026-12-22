use std::collections::HashSet;
use std::path::Path;

use crate::audio::engine::AudioEngine;
use crate::audio::events::EngineEvent;
use crate::audio::gapless::next_gapless_track;
use crate::audio::queue::Queue;
use crate::config::PREVIOUS_RESTART_MS;
use crate::database::history;
use crate::database::tracks;
use crate::database::Database;
use crate::models::{PlaybackState, RepeatMode, Track};

pub struct PlaybackController {
    pub queue: Queue,
    engine: AudioEngine,
    db: Database,
    last_error: Option<String>,
}

impl PlaybackController {
    pub fn new(db: Database, event_tx: async_channel::Sender<EngineEvent>) -> anyhow::Result<Self> {
        Ok(Self {
            queue: Queue::new(),
            engine: AudioEngine::new(event_tx)?,
            db,
            last_error: None,
        })
    }

    pub fn state(&self) -> PlaybackState {
        self.engine.state()
    }

    pub fn volume(&self) -> f64 {
        self.engine.volume()
    }

    pub fn queue_track(&self) -> Option<Track> {
        self.queue.current_track().cloned()
    }

    pub fn engine_track(&self) -> Option<Track> {
        self.engine.current_track()
    }

    /// Track identity used for display, restore, MPRIS, Previous, and persistence.
    ///
    /// A loaded engine stream wins over the queue. Gapless playback can start the
    /// next stream before the UI processes `TrackChanged`, and the restored
    /// position must follow the stream that is actually loaded. Before any stream
    /// is loaded, including the initial Idle restore, the queue selection is used.
    pub fn current_track(&self) -> Option<Track> {
        self.engine
            .current_track()
            .or_else(|| self.queue.current_track().cloned())
    }

    pub fn position_ms(&self) -> u64 {
        self.engine.position_ms()
    }

    pub fn duration_ms(&self) -> u64 {
        self.engine.duration_ms()
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn play_tracks(&mut self, tracks: Vec<Track>, start_id: Option<i64>) -> anyhow::Result<()> {
        if tracks.is_empty() {
            anyhow::bail!("no tracks to play");
        }
        let start = start_id.or_else(|| tracks.first().map(|t| t.id));
        self.queue.replace(tracks, start);
        self.start_current()
    }

    pub fn play_track_now(&mut self, track: Track) -> anyhow::Result<()> {
        if self.queue.jump_to_track_id(track.id).is_some() {
            return self.start_current();
        }
        self.queue.replace(vec![track.clone()], Some(track.id));
        self.start_current()
    }

    pub fn enqueue(&mut self, tracks: Vec<Track>) {
        self.queue.append(tracks);
        self.arm_gapless();
    }

    pub fn remove_queue_index(&mut self, index: usize) {
        let removing_current = self.queue.current_index() == Some(index);
        let was_active = matches!(
            self.state(),
            PlaybackState::Playing | PlaybackState::Loading | PlaybackState::Paused
        );
        self.queue.remove_at_playback_index(index);
        if self.queue.is_empty() {
            let _ = self.engine.unload();
            return;
        }
        if removing_current {
            if was_active {
                let _ = self.start_current();
            } else {
                // The removed item may still be loaded after Stop. Drop that
                // stream so the newly selected queue item stays current and
                // Play does not resume the removed track.
                let _ = self.engine.unload();
            }
        } else {
            self.arm_gapless();
        }
    }

    pub fn move_queue_item(&mut self, from: usize, to: usize) {
        self.queue.move_playback_item(from, to);
        self.arm_gapless();
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear();
        let _ = self.engine.unload();
    }

    pub fn arm_gapless_now(&self) {
        self.arm_gapless();
    }

    pub fn play_next(&mut self, track: Track) {
        self.queue.play_next(track);
        self.arm_gapless();
    }

    pub fn play_next_many(&mut self, tracks: Vec<Track>) {
        for track in tracks.into_iter().rev() {
            self.queue.play_next(track);
        }
        self.arm_gapless();
    }

    pub fn play(&mut self) -> anyhow::Result<()> {
        match self.engine.state() {
            PlaybackState::Paused => self.engine.play(),
            PlaybackState::Stopped => {
                if let Some(track) = self.engine.current_track() {
                    let _ = self.queue.jump_to_track_id(track.id);
                }
                self.engine.play()?;
                self.arm_gapless();
                Ok(())
            }
            PlaybackState::Idle | PlaybackState::Error => {
                if self.queue.current_track().is_some() {
                    self.start_current()
                } else {
                    Ok(())
                }
            }
            PlaybackState::Playing | PlaybackState::Loading => Ok(()),
        }
    }

    pub fn pause(&mut self) -> anyhow::Result<()> {
        self.engine.pause()
    }

    pub fn play_pause(&mut self) -> anyhow::Result<()> {
        match self.engine.state() {
            PlaybackState::Playing | PlaybackState::Loading => self.pause(),
            _ => self.play(),
        }
    }

    pub fn stop(&mut self) -> anyhow::Result<()> {
        self.engine.stop()
    }

    pub fn next_track(&mut self) -> anyhow::Result<()> {
        if self.queue.is_empty() {
            return Ok(());
        }
        if self.queue.advance().is_some() {
            self.start_current()
        } else {
            self.engine.stop()?;
            Ok(())
        }
    }

    pub fn previous(&mut self) -> anyhow::Result<()> {
        self.previous_at(self.engine.position_ms())
    }

    pub fn previous_at(&mut self, position_ms: u64) -> anyhow::Result<()> {
        if position_ms > PREVIOUS_RESTART_MS {
            return self.engine.seek_ms(0);
        }
        if self.queue.retreat().is_some() {
            self.start_current()
        } else {
            Ok(())
        }
    }

    pub fn seek_ms(&mut self, position_ms: u64) -> anyhow::Result<()> {
        self.engine.seek_ms(position_ms)
    }

    pub fn set_volume(&mut self, volume: f64) {
        self.engine.set_volume(volume);
    }

    pub fn set_shuffle(&mut self, enabled: bool) {
        self.queue.set_shuffle(enabled);
        self.arm_gapless();
    }

    pub fn toggle_shuffle(&mut self) -> bool {
        let enabled = self.queue.toggle_shuffle();
        self.arm_gapless();
        enabled
    }

    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.queue.set_repeat(repeat);
        self.arm_gapless();
    }

    pub fn cycle_repeat(&mut self) -> RepeatMode {
        let next = self.queue.repeat().cycle();
        self.set_repeat(next);
        next
    }

    pub fn poll(&mut self) {
        self.engine.poll();
        if self.engine.state() == PlaybackState::Error {
            return;
        }
        if self.engine.take_eos() {
            if let Err(err) = self.handle_eos() {
                tracing::error!("end-of-stream handling failed: {err}");
            }
        }
    }

    pub fn on_track_changed_from_engine(&mut self, track: &Track) {
        let _ = self.queue.jump_to_track_id(track.id);
        self.arm_gapless();
        self.record_history(track.id);
    }

    fn record_history(&self, track_id: i64) {
        if let Err(err) = self
            .db
            .with_conn(|conn| history::record_play(conn, track_id).map(|_| ()))
        {
            tracing::warn!("failed to record playback history: {err}");
        }
    }

    pub fn drop_missing_tracks(&mut self) {
        let ids: HashSet<i64> = self
            .db
            .with_conn(|conn| {
                let mut set = HashSet::new();
                for track in self.queue.tracks() {
                    if tracks::get_track(conn, track.id)?.is_some()
                        && Path::new(&track.path).exists()
                    {
                        set.insert(track.id);
                    }
                }
                Ok(set)
            })
            .unwrap_or_default();
        let was_active = matches!(
            self.state(),
            PlaybackState::Playing | PlaybackState::Loading | PlaybackState::Paused
        );
        let current_missing = self
            .current_track()
            .map(|t| !ids.contains(&t.id))
            .unwrap_or(false);
        self.queue.remove_missing_ids(&ids);
        if current_missing {
            if self.queue.current_track().is_some() {
                if was_active {
                    let _ = self.start_current();
                } else {
                    // Keep the next queue item selected, but do not start it
                    // until Play. Unload the missing stream so restore identity
                    // cannot stay attached to the removed track.
                    let _ = self.engine.unload();
                }
            } else {
                let _ = self.engine.unload();
            }
        } else {
            self.arm_gapless();
        }
    }

    fn handle_eos(&mut self) -> anyhow::Result<()> {
        if self.queue.repeat() == RepeatMode::One {
            return self.start_current();
        }
        if self.queue.advance().is_some() {
            self.start_current()
        } else {
            self.engine.stop()
        }
    }

    fn start_current(&mut self) -> anyhow::Result<()> {
        let Some(track) = self.queue.current_track().cloned() else {
            self.engine.unload()?;
            return Ok(());
        };
        if !Path::new(&track.path).exists() {
            self.last_error = Some(format!("File is missing: {}", track.path));
            tracing::warn!("queued track missing: {}", track.path);
            if self.queue.advance().is_some() {
                return self.start_current();
            }
            self.engine.unload()?;
            anyhow::bail!("File is missing: {}", track.path);
        }
        match self.engine.play_track(&track) {
            Ok(()) => {
                self.last_error = None;
                self.arm_gapless();
                self.record_history(track.id);
                Ok(())
            }
            Err(err) => {
                self.last_error = Some(err.to_string());
                Err(err)
            }
        }
    }

    fn arm_gapless(&self) {
        self.engine.arm_next(next_gapless_track(&self.queue));
    }
}
