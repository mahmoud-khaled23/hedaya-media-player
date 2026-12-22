/// Format a count with the matching singular or plural noun.
pub fn count_label(count: i64, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}

/// Choose the playback position that should be shown or saved for one track.
///
/// After launch Hedaya restores the previous position without starting playback,
/// so the audio engine still reports zero until Play applies that position.
/// Callers must use this only after confirming that the pending position belongs
/// to the current track. A seek is applied only after the engine has an active
/// stream. Until then the restored position stays pending and is what Hedaya
/// shows and saves for that same track.
pub fn position_to_keep(engine_position_ms: u64, restored_position_ms: u64) -> u64 {
    if restored_position_ms > 0 && engine_position_ms == 0 {
        restored_position_ms
    } else {
        engine_position_ms
    }
}

#[cfg(test)]
mod tests {
    use super::{count_label, position_to_keep};

    #[test]
    fn count_label_uses_singular_for_one() {
        assert_eq!(count_label(1, "track", "tracks"), "1 track");
        assert_eq!(count_label(2, "track", "tracks"), "2 tracks");
        assert_eq!(count_label(0, "album", "albums"), "0 albums");
    }

    #[test]
    fn restored_position_is_kept_until_playback_moves() {
        assert_eq!(position_to_keep(0, 1800), 1800);
        assert_eq!(position_to_keep(640, 1800), 640);
        assert_eq!(position_to_keep(0, 0), 0);
    }
}
