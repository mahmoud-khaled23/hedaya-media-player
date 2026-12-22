use crate::audio::queue::Queue;
use crate::models::{RepeatMode, Track};

/// Decide which track should be armed for a gapless hand-off.
/// This must stay cheap: it runs from application state, never from SQLite.
pub fn next_gapless_track(queue: &Queue) -> Option<Track> {
    match queue.repeat() {
        RepeatMode::One => queue.current_track().cloned(),
        RepeatMode::All | RepeatMode::Off => queue.peek_next().cloned(),
    }
}

pub fn should_arm_gapless(queue: &Queue) -> bool {
    next_gapless_track(queue).is_some()
}
