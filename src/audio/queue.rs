use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

use crate::models::{RepeatMode, Track};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct QueueSnapshot {
    tracks: Vec<Track>,
    order: Vec<usize>,
    current: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
}

#[derive(Debug, Clone)]
pub struct Queue {
    tracks: Vec<Track>,
    /// Playback order as indices into `tracks`. When shuffle is off this is 0..n.
    order: Vec<usize>,
    /// Index into `order`.
    current: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

impl Queue {
    pub fn new() -> Self {
        Self {
            tracks: Vec::new(),
            order: Vec::new(),
            current: None,
            shuffle: false,
            repeat: RepeatMode::Off,
        }
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// Refreshes cached favorite flags from the database so queue rows match
    /// the rest of the library after a favorite toggle.
    pub fn sync_favorites(&mut self, favorite_ids: &std::collections::HashSet<i64>) {
        for track in &mut self.tracks {
            track.favorite = favorite_ids.contains(&track.id);
        }
    }

    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn shuffle_enabled(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.repeat = repeat;
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn current_track(&self) -> Option<&Track> {
        let order_idx = self.current?;
        let track_idx = *self.order.get(order_idx)?;
        self.tracks.get(track_idx)
    }

    pub fn playback_tracks(&self) -> Vec<Track> {
        self.order
            .iter()
            .filter_map(|idx| self.tracks.get(*idx).cloned())
            .collect()
    }

    pub fn replace(&mut self, tracks: Vec<Track>, start_id: Option<i64>) {
        self.tracks = tracks;
        self.rebuild_order(false);
        self.current = if self.tracks.is_empty() {
            None
        } else if let Some(id) = start_id {
            self.order
                .iter()
                .position(|idx| self.tracks[*idx].id == id)
                .or(Some(0))
        } else {
            Some(0)
        };
        if self.shuffle {
            self.reshuffle_preserving_current();
        }
    }

    pub fn append(&mut self, tracks: impl IntoIterator<Item = Track>) {
        let was_empty = self.tracks.is_empty();
        for track in tracks {
            if self.tracks.iter().any(|t| t.id == track.id) {
                continue;
            }
            let idx = self.tracks.len();
            self.tracks.push(track);
            if self.shuffle {
                let insert_at = if self.order.is_empty() {
                    0
                } else {
                    rand::random_range(0..=self.order.len())
                };
                self.order.insert(insert_at, idx);
                if let Some(current) = self.current {
                    if insert_at <= current {
                        self.current = Some(current + 1);
                    }
                }
            } else {
                self.order.push(idx);
            }
        }
        if was_empty && !self.tracks.is_empty() && self.current.is_none() {
            self.current = Some(0);
        }
    }

    pub fn play_next(&mut self, track: Track) {
        if let Some(existing) = self.tracks.iter().position(|t| t.id == track.id) {
            self.remove_track_index(existing);
        }
        let idx = self.tracks.len();
        self.tracks.push(track);
        let insert_at = self.current.map(|c| c + 1).unwrap_or(0);
        self.order.insert(insert_at.min(self.order.len()), idx);
        if self.current.is_none() {
            self.current = Some(0);
        }
    }

    pub fn remove_at_playback_index(&mut self, playback_index: usize) -> Option<Track> {
        if playback_index >= self.order.len() {
            return None;
        }
        let track_idx = self.order[playback_index];
        let removed = self.tracks.get(track_idx).cloned();
        self.remove_track_index(track_idx);
        removed
    }

    pub fn clear(&mut self) {
        self.tracks.clear();
        self.order.clear();
        self.current = None;
    }

    pub fn move_playback_item(&mut self, from: usize, to: usize) {
        if from >= self.order.len() || to >= self.order.len() || from == to {
            return;
        }
        let item = self.order.remove(from);
        self.order.insert(to, item);
        if let Some(current) = self.current {
            self.current = Some(if current == from {
                to
            } else if from < current && to >= current {
                current - 1
            } else if from > current && to <= current {
                current + 1
            } else {
                current
            });
        }
    }

    pub fn set_shuffle(&mut self, enabled: bool) {
        if self.shuffle == enabled {
            return;
        }
        self.shuffle = enabled;
        if enabled {
            self.reshuffle_preserving_current();
        } else {
            let current_id = self.current_track().map(|t| t.id);
            self.rebuild_order(false);
            self.current = current_id
                .and_then(|id| self.order.iter().position(|idx| self.tracks[*idx].id == id));
        }
    }

    pub fn toggle_shuffle(&mut self) -> bool {
        self.set_shuffle(!self.shuffle);
        self.shuffle
    }

    pub fn peek_next(&self) -> Option<&Track> {
        let current = self.current?;
        if current + 1 < self.order.len() {
            let idx = self.order[current + 1];
            self.tracks.get(idx)
        } else if self.repeat == RepeatMode::All && !self.order.is_empty() {
            let idx = self.order[0];
            self.tracks.get(idx)
        } else {
            None
        }
    }

    pub fn advance(&mut self) -> Option<Track> {
        if self.order.is_empty() {
            self.current = None;
            return None;
        }
        match self.repeat {
            RepeatMode::One => self.current_track().cloned(),
            RepeatMode::All => {
                let next = self
                    .current
                    .map(|c| (c + 1) % self.order.len())
                    .unwrap_or(0);
                self.current = Some(next);
                self.current_track().cloned()
            }
            RepeatMode::Off => {
                let current = self.current.unwrap_or(0);
                if current + 1 < self.order.len() {
                    self.current = Some(current + 1);
                    self.current_track().cloned()
                } else {
                    None
                }
            }
        }
    }

    pub fn retreat(&mut self) -> Option<Track> {
        if self.order.is_empty() {
            self.current = None;
            return None;
        }
        let current = self.current.unwrap_or(0);
        if current == 0 {
            if self.repeat == RepeatMode::All {
                self.current = Some(self.order.len() - 1);
            } else {
                self.current = Some(0);
            }
        } else {
            self.current = Some(current - 1);
        }
        self.current_track().cloned()
    }

    pub fn jump_to_track_id(&mut self, track_id: i64) -> Option<Track> {
        let pos = self
            .order
            .iter()
            .position(|idx| self.tracks.get(*idx).map(|t| t.id) == Some(track_id))?;
        self.current = Some(pos);
        self.current_track().cloned()
    }

    pub fn remove_missing_ids(&mut self, existing: &std::collections::HashSet<i64>) {
        let current_id = self.current_track().map(|t| t.id);
        self.tracks.retain(|t| existing.contains(&t.id));
        self.rebuild_order(self.shuffle);
        self.current =
            current_id.and_then(|id| self.order.iter().position(|idx| self.tracks[*idx].id == id));
        if self.current.is_none() && !self.order.is_empty() {
            self.current = Some(0);
        }
    }

    pub fn snapshot_json(&self) -> anyhow::Result<String> {
        let snap = QueueSnapshot {
            tracks: self.tracks.clone(),
            order: self.order.clone(),
            current: self.current,
            shuffle: self.shuffle,
            repeat: self.repeat,
        };
        Ok(serde_json::to_string(&snap)?)
    }

    pub fn restore_json(json: &str) -> anyhow::Result<Self> {
        let snap: QueueSnapshot = serde_json::from_str(json)?;
        Ok(Self {
            tracks: snap.tracks,
            order: snap.order,
            current: snap.current,
            shuffle: snap.shuffle,
            repeat: snap.repeat,
        })
    }

    fn rebuild_order(&mut self, shuffle: bool) {
        self.order = (0..self.tracks.len()).collect();
        if shuffle {
            self.order.shuffle(&mut rand::rng());
        }
    }

    fn reshuffle_preserving_current(&mut self) {
        if self.tracks.is_empty() {
            self.order.clear();
            self.current = None;
            return;
        }
        let current_track_idx = self
            .current
            .and_then(|c| self.order.get(c).copied())
            .unwrap_or(0);
        self.order = (0..self.tracks.len()).collect();
        self.order.shuffle(&mut rand::rng());
        if let Some(pos) = self.order.iter().position(|idx| *idx == current_track_idx) {
            self.order.swap(0, pos);
        }
        self.current = Some(0);
    }

    fn remove_track_index(&mut self, track_idx: usize) {
        if track_idx >= self.tracks.len() {
            return;
        }
        let playback_pos = self.order.iter().position(|idx| *idx == track_idx);
        self.tracks.remove(track_idx);
        self.order.retain(|idx| *idx != track_idx);
        for idx in &mut self.order {
            if *idx > track_idx {
                *idx -= 1;
            }
        }
        if self.order.is_empty() {
            self.current = None;
            return;
        }
        if let (Some(current), Some(removed_pos)) = (self.current, playback_pos) {
            if removed_pos < current {
                self.current = Some(current - 1);
            } else if removed_pos == current {
                self.current = Some(current.min(self.order.len() - 1));
            }
        }
    }
}
