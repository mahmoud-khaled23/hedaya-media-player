mod common;

use hedaya::audio::Queue;
use hedaya::models::RepeatMode;

use common::sample_track;

#[test]
fn shuffle_preserves_original_order_when_disabled() {
    let mut queue = Queue::new();
    queue.replace(
        vec![
            sample_track(1, "A"),
            sample_track(2, "B"),
            sample_track(3, "C"),
            sample_track(4, "D"),
        ],
        Some(1),
    );
    queue.set_shuffle(true);
    assert!(queue.shuffle_enabled());
    queue.set_shuffle(false);
    let titles: Vec<_> = queue
        .playback_tracks()
        .into_iter()
        .map(|t| t.title)
        .collect();
    assert_eq!(titles, vec!["A", "B", "C", "D"]);
    assert_eq!(queue.current_track().unwrap().title, "A");
}

#[test]
fn repeat_all_wraps_and_repeat_one_stays() {
    let mut queue = Queue::new();
    queue.replace(vec![sample_track(1, "A"), sample_track(2, "B")], Some(2));
    queue.set_repeat(RepeatMode::All);
    assert_eq!(queue.advance().unwrap().title, "A");
    queue.set_repeat(RepeatMode::One);
    assert_eq!(queue.advance().unwrap().title, "A");
}

#[test]
fn play_next_inserts_after_current() {
    let mut queue = Queue::new();
    queue.replace(vec![sample_track(1, "A"), sample_track(2, "C")], Some(1));
    queue.play_next(sample_track(3, "B"));
    let titles: Vec<_> = queue
        .playback_tracks()
        .into_iter()
        .map(|t| t.title)
        .collect();
    assert_eq!(titles, vec!["A", "B", "C"]);
}
