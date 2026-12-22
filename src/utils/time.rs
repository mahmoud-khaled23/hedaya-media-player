pub fn format_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let hours = total_secs / 3600;
    let minutes = (total_secs % 3600) / 60;
    let seconds = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Format a track duration for display.
///
/// Playback position keeps whole-second precision through [`format_ms`]. A known
/// positive duration shorter than one second is shown as `0:01` so it is not
/// mistaken for a missing or zero-length track. A missing duration is shown as
/// `0:00`.
pub fn format_duration_ms(duration_ms: Option<u64>) -> String {
    match duration_ms {
        Some(ms) if ms > 0 && ms < 1000 => format_ms(1000),
        Some(ms) => format_ms(ms),
        None => format_ms(0),
    }
}

pub fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn format_unix(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "Unknown time".into())
}

#[cfg(test)]
mod tests {
    use super::{format_duration_ms, format_ms};

    #[test]
    fn unknown_and_zero_durations_display_as_zero() {
        assert_eq!(format_duration_ms(None), "0:00");
        assert_eq!(format_duration_ms(Some(0)), "0:00");
    }

    #[test]
    fn positive_subsecond_duration_displays_as_one_second() {
        assert_eq!(format_duration_ms(Some(1)), "0:01");
        assert_eq!(format_duration_ms(Some(150)), "0:01");
        assert_eq!(format_duration_ms(Some(999)), "0:01");
    }

    #[test]
    fn whole_second_and_longer_durations_keep_normal_formatting() {
        assert_eq!(format_duration_ms(Some(1000)), "0:01");
        assert_eq!(format_duration_ms(Some(65_000)), "1:05");
        assert_eq!(format_duration_ms(Some(3_661_000)), "1:01:01");
        assert_eq!(format_duration_ms(Some(36_000_000)), "10:00:00");
    }

    #[test]
    fn playback_position_formatting_stays_whole_seconds() {
        assert_eq!(format_ms(0), "0:00");
        assert_eq!(format_ms(400), "0:00");
        assert_eq!(format_ms(1000), "0:01");
    }
}
