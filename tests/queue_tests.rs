mod common;

use std::collections::HashSet;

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

fn titles(queue: &Queue) -> Vec<String> {
    queue
        .playback_tracks()
        .into_iter()
        .map(|track| track.title)
        .collect()
}

fn filled_queue() -> Queue {
    let mut queue = Queue::new();
    queue.replace(
        vec![
            sample_track(1, "A"),
            sample_track(2, "B"),
            sample_track(3, "C"),
            sample_track(4, "D"),
            sample_track(5, "E"),
        ],
        Some(3),
    );
    queue
}

#[test]
fn queue_reorder_moves_beginning_end_adjacent_and_across() {
    let mut queue = filled_queue();
    assert_eq!(queue.current_track().unwrap().title, "C");

    queue.move_playback_item(0, 4);
    assert_eq!(titles(&queue), vec!["B", "C", "D", "E", "A"]);
    assert_eq!(queue.current_track().unwrap().title, "C");

    queue.move_playback_item(4, 0);
    assert_eq!(titles(&queue), vec!["A", "B", "C", "D", "E"]);
    assert_eq!(queue.current_track().unwrap().title, "C");

    queue.move_playback_item(1, 2);
    assert_eq!(titles(&queue), vec!["A", "C", "B", "D", "E"]);
    assert_eq!(queue.current_track().unwrap().title, "C");
    assert_eq!(queue.current_index(), Some(1));

    queue.move_playback_item(1, 4);
    assert_eq!(titles(&queue), vec!["A", "B", "D", "E", "C"]);
    assert_eq!(queue.current_track().unwrap().title, "C");
    assert_eq!(queue.current_index(), Some(4));
}

#[test]
fn queue_reorder_keeps_current_track_and_ignores_invalid_moves() {
    let mut queue = filled_queue();
    let before = titles(&queue);
    queue.move_playback_item(2, 0);
    assert_eq!(titles(&queue), vec!["C", "A", "B", "D", "E"]);
    assert_eq!(queue.current_track().unwrap().title, "C");
    assert_eq!(queue.current_index(), Some(0));

    queue.move_playback_item(99, 0);
    queue.move_playback_item(0, 99);
    queue.move_playback_item(1, 1);
    assert_eq!(titles(&queue), vec!["C", "A", "B", "D", "E"]);
    assert_eq!(queue.current_track().unwrap().title, "C");

    let mut unchanged = filled_queue();
    unchanged.move_playback_item(8, 1);
    assert_eq!(titles(&unchanged), before);
}

#[test]
fn queue_reorder_follows_shuffle_playback_order() {
    let mut queue = filled_queue();
    queue.set_shuffle(true);
    let shuffled = titles(&queue);
    let current = queue.current_track().unwrap().title.clone();
    assert_eq!(current, "C");
    assert_eq!(shuffled.len(), 5);

    queue.move_playback_item(0, 4);
    let mut expected = shuffled.clone();
    let moved = expected.remove(0);
    expected.push(moved);
    assert_eq!(titles(&queue), expected);
    assert_eq!(queue.current_track().unwrap().title, "C");

    let from = titles(&queue)
        .iter()
        .position(|title| title == "C")
        .unwrap();
    queue.move_playback_item(from, 0);
    assert_eq!(queue.current_track().unwrap().title, "C");
    assert_eq!(queue.current_index(), Some(0));
    assert_eq!(titles(&queue)[0], "C");

    queue.set_shuffle(false);
    assert_eq!(queue.current_track().unwrap().title, "C");
    let restored = titles(&queue);
    assert_eq!(restored.len(), 5);
    assert!(restored.contains(&"A".to_string()));
}

#[test]
fn queue_restore_json_keeps_current_track() {
    let json = r#"{"tracks":[{"id":1,"path":"/tmp/keep-one.wav","title":"Keep One","artist":"Artist A","album":"Album A","album_artist":"Artist A","track_number":1,"disc_number":1,"duration_ms":1000,"format":"WAV","artwork_path":null,"file_size":1,"modified_at":1,"date_added":1,"favorite":false,"last_played":0},{"id":2,"path":"/tmp/keep-two.wav","title":"Keep Two","artist":"Artist B","album":"Album B","album_artist":"Artist B","track_number":2,"disc_number":1,"duration_ms":1000,"format":"WAV","artwork_path":null,"file_size":1,"modified_at":1,"date_added":1,"favorite":false,"last_played":0}],"order":[0,1],"current":1,"shuffle":false,"repeat":"Off"}"#;
    let queue = Queue::restore_json(json).expect("queue json should restore");
    assert_eq!(queue.current_track().unwrap().title, "Keep Two");
    assert_eq!(queue.len(), 2);
}

#[test]
fn sync_favorites_updates_cached_queue_tracks() {
    let mut queue = Queue::new();
    queue.replace(
        vec![
            sample_track(1, "A"),
            sample_track(2, "B"),
            sample_track(3, "C"),
        ],
        Some(1),
    );
    queue.sync_favorites(&HashSet::from([2]));
    assert!(!queue.tracks()[0].favorite);
    assert!(queue.tracks()[1].favorite);
    assert!(!queue.tracks()[2].favorite);

    queue.sync_favorites(&HashSet::from([1, 3]));
    assert!(queue.tracks()[0].favorite);
    assert!(!queue.tracks()[1].favorite);
    assert!(queue.tracks()[2].favorite);
    assert!(queue.current_track().unwrap().favorite);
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
