use crate::config::PREVIOUS_RESTART_MS;
use crate::models::PlaybackState;
use crate::utils::text::position_to_keep;

/// A saved playback position that belongs to one track.
///
/// After launch Hedaya restores this position without starting playback. The
/// position may be shown, applied, or saved only while that same track is still
/// current. A later current-track change drops the pending value so the next
/// track cannot inherit it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PendingRestore {
    track_id: Option<i64>,
    position_ms: u64,
}

impl PendingRestore {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn for_track(track_id: i64, position_ms: u64) -> Self {
        if position_ms == 0 {
            Self::none()
        } else {
            Self {
                track_id: Some(track_id),
                position_ms,
            }
        }
    }

    pub fn track_id(self) -> Option<i64> {
        self.track_id
    }

    pub fn position_ms(self) -> u64 {
        self.position_ms
    }

    pub fn is_pending(self) -> bool {
        self.position_ms > 0 && self.track_id.is_some()
    }

    pub fn applies_to(self, current_track_id: Option<i64>) -> bool {
        self.is_pending() && self.track_id == current_track_id
    }

    /// Keep the pending position only while its track is still current.
    pub fn reconcile(self, current_track_id: Option<i64>) -> Self {
        if self.applies_to(current_track_id) {
            self
        } else {
            Self::none()
        }
    }

    pub fn effective_position_ms(
        self,
        engine_position_ms: u64,
        current_track_id: Option<i64>,
    ) -> u64 {
        let pending = self.reconcile(current_track_id);
        if pending.applies_to(current_track_id) {
            position_to_keep(engine_position_ms, pending.position_ms)
        } else {
            engine_position_ms
        }
    }

    /// Position that Play may seek to for the current track.
    pub fn seek_target_ms(self, current_track_id: Option<i64>) -> Option<u64> {
        let pending = self.reconcile(current_track_id);
        pending
            .applies_to(current_track_id)
            .then_some(pending.position_ms)
    }
}

/// Rebuild a pending restore from persisted state.
///
/// The saved position is kept only when it belongs to the track that is current
/// after queue restoration.
pub fn pending_from_saved(
    last_track_id: Option<i64>,
    last_position_ms: u64,
    current_track_id: Option<i64>,
) -> PendingRestore {
    match last_track_id {
        Some(track_id) => {
            PendingRestore::for_track(track_id, last_position_ms).reconcile(current_track_id)
        }
        None => PendingRestore::none(),
    }
}

/// Outcome of a seek request against the restored-position state.
///
/// While the engine has no active stream, Hedaya leaves the seek slider disabled
/// and treats the seek as unsuccessful. The pending restored position stays in
/// place, and MPRIS does not receive a Seeked notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeekDecision {
    pub pending: PendingRestore,
    pub displayed_position_ms: u64,
    pub notify_seeked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviousAction {
    RestartCurrent,
    PreviousTrack,
}

pub fn engine_can_seek(state: PlaybackState) -> bool {
    state.is_active()
}

/// MPRIS CanSeek matches the seek paths Hedaya actually accepts.
pub fn mpris_can_seek(state: PlaybackState, has_track: bool) -> bool {
    has_track && engine_can_seek(state)
}

/// Decide what happens after a seek attempt.
///
/// The pending restored position is cleared only when the engine accepted the
/// seek. A failed or unavailable seek keeps the pending position for the same
/// track, keeps the displayed position on the restored value when the engine is
/// still at zero, and does not authorize an MPRIS Seeked notification.
pub fn decide_seek(
    pending: PendingRestore,
    current_track_id: Option<i64>,
    engine_position_ms: u64,
    requested_ms: u64,
    engine_active: bool,
    seek_succeeded: bool,
) -> SeekDecision {
    let pending = pending.reconcile(current_track_id);
    if engine_active && seek_succeeded {
        SeekDecision {
            pending: PendingRestore::none(),
            displayed_position_ms: requested_ms,
            notify_seeked: true,
        }
    } else {
        SeekDecision {
            pending,
            displayed_position_ms: pending
                .effective_position_ms(engine_position_ms, current_track_id),
            notify_seeked: false,
        }
    }
}

pub fn persisted_position_ms(
    engine_position_ms: u64,
    pending: PendingRestore,
    current_track_id: Option<i64>,
) -> u64 {
    pending.effective_position_ms(engine_position_ms, current_track_id)
}

/// Relative seek step used by the transport controls and keyboard shortcuts.
pub const RELATIVE_SEEK_STEP_MS: i64 = 10_000;

/// Target position for a relative seek, clamped to the known track bounds.
///
/// Returns `None` when the duration is unavailable, so callers never issue an
/// unconstrained seek against a stream whose length is unknown.
pub fn relative_seek_target(current_ms: u64, delta_ms: i64, duration_ms: u64) -> Option<u64> {
    if duration_ms == 0 {
        return None;
    }
    let current = i128::from(current_ms.min(duration_ms));
    let target = (current + i128::from(delta_ms)).clamp(0, i128::from(duration_ms));
    Some(target as u64)
}

pub fn previous_action(effective_position_ms: u64) -> PreviousAction {
    if effective_position_ms > PREVIOUS_RESTART_MS {
        PreviousAction::RestartCurrent
    } else {
        PreviousAction::PreviousTrack
    }
}

/// Pending restore after Previous.
///
/// Moving to another track clears the pending restore. Restarting the current
/// track clears it when the engine had no stream, because the resume point is
/// now the start, or when the restart seek succeeded. A failed restart seek
/// keeps the pending position for the same track.
pub fn restored_after_previous(
    action: PreviousAction,
    pending: PendingRestore,
    current_track_id: Option<i64>,
    engine_active: bool,
    restart_seek_succeeded: bool,
) -> PendingRestore {
    let pending = pending.reconcile(current_track_id);
    match action {
        PreviousAction::PreviousTrack => PendingRestore::none(),
        PreviousAction::RestartCurrent if !engine_active || restart_seek_succeeded => {
            PendingRestore::none()
        }
        PreviousAction::RestartCurrent => pending,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending_a(position_ms: u64) -> PendingRestore {
        PendingRestore::for_track(1, position_ms)
    }

    #[test]
    fn failed_seek_keeps_pending_restored_position() {
        let decision = decide_seek(pending_a(12_000), Some(1), 0, 4_000, false, false);
        assert_eq!(decision.pending, pending_a(12_000));
        assert_eq!(decision.displayed_position_ms, 12_000);
        assert!(!decision.notify_seeked);
    }

    #[test]
    fn successful_seek_clears_pending_restored_position() {
        let decision = decide_seek(pending_a(12_000), Some(1), 0, 4_000, true, true);
        assert_eq!(decision.pending, PendingRestore::none());
        assert_eq!(decision.displayed_position_ms, 4_000);
        assert!(decision.notify_seeked);
    }

    #[test]
    fn failed_seek_does_not_authorize_seeked_notification() {
        let inactive = decide_seek(pending_a(8_000), Some(1), 0, 1_000, false, false);
        let rejected = decide_seek(pending_a(8_000), Some(1), 500, 1_000, true, false);
        assert!(!inactive.notify_seeked);
        assert!(!rejected.notify_seeked);
        assert_eq!(rejected.pending, pending_a(8_000));
    }

    #[test]
    fn previous_beyond_three_seconds_restarts_current_track() {
        assert_eq!(previous_action(3_001), PreviousAction::RestartCurrent);
        assert_eq!(
            restored_after_previous(
                PreviousAction::RestartCurrent,
                pending_a(4_500),
                Some(1),
                false,
                false
            ),
            PendingRestore::none()
        );
    }

    #[test]
    fn previous_near_the_beginning_keeps_previous_track_behavior() {
        assert_eq!(previous_action(3_000), PreviousAction::PreviousTrack);
        assert_eq!(previous_action(0), PreviousAction::PreviousTrack);
        assert_eq!(
            restored_after_previous(
                PreviousAction::PreviousTrack,
                pending_a(1_500),
                Some(1),
                false,
                false
            ),
            PendingRestore::none()
        );
    }

    #[test]
    fn pending_restore_applies_only_to_its_own_track() {
        let pending = pending_a(12_000);
        assert!(pending.applies_to(Some(1)));
        assert!(!pending.applies_to(Some(2)));
        assert_eq!(pending.effective_position_ms(0, Some(1)), 12_000);
        assert_eq!(pending.effective_position_ms(0, Some(2)), 0);
        assert_eq!(pending.seek_target_ms(Some(1)), Some(12_000));
        assert_eq!(pending.seek_target_ms(Some(2)), None);
    }

    #[test]
    fn relative_seek_moves_by_ten_seconds_inside_bounds() {
        assert_eq!(
            relative_seek_target(30_000, RELATIVE_SEEK_STEP_MS, 180_000),
            Some(40_000)
        );
        assert_eq!(
            relative_seek_target(30_000, -RELATIVE_SEEK_STEP_MS, 180_000),
            Some(20_000)
        );
    }

    #[test]
    fn relative_seek_clamps_at_start_and_end() {
        assert_eq!(
            relative_seek_target(3_500, -RELATIVE_SEEK_STEP_MS, 180_000),
            Some(0)
        );
        assert_eq!(
            relative_seek_target(175_000, RELATIVE_SEEK_STEP_MS, 180_000),
            Some(180_000)
        );
        assert_eq!(
            relative_seek_target(0, RELATIVE_SEEK_STEP_MS, 8_000),
            Some(8_000)
        );
    }

    #[test]
    fn relative_seek_is_unavailable_without_duration() {
        assert_eq!(relative_seek_target(5_000, RELATIVE_SEEK_STEP_MS, 0), None);
        assert_eq!(relative_seek_target(0, -RELATIVE_SEEK_STEP_MS, 0), None);
    }
}
