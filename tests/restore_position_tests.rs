mod common;

use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use hedaya::audio::restore_position::{
    decide_seek, pending_from_saved, persisted_position_ms, previous_action,
    restored_after_previous, PendingRestore, PreviousAction,
};
use hedaya::audio::{iterate_main_context, PlaybackController, Queue};
use hedaya::database::tracks::{self, TrackSort};
use hedaya::library::scanner::Scanner;
use hedaya::models::{PlaybackState, Track};

use common::{env_dirs, sample_track, temp_db, write_wav};

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(())).lock().unwrap()
}

fn persist_production_state(
    db: &hedaya::database::Database,
    player: &PlaybackController,
    pending: PendingRestore,
) -> (Option<i64>, u64, PendingRestore) {
    let current = player.current_track().map(|track| track.id);
    let pending = pending.reconcile(current);
    let saved = persisted_position_ms(player.position_ms(), pending, current);
    db.with_conn(|conn| {
        if let Some(track_id) = current {
            tracks::set_state(conn, "last_track_id", &track_id.to_string())?;
        } else {
            tracks::set_state(conn, "last_track_id", "")?;
        }
        tracks::set_state(conn, "last_position_ms", &saved.to_string())?;
        Ok(())
    })
    .unwrap();
    (current, saved, pending)
}

fn load_saved(db: &hedaya::database::Database) -> (Option<i64>, u64) {
    db.with_conn(|conn| {
        let track_id =
            tracks::get_state(conn, "last_track_id")?.and_then(|value| value.parse().ok());
        let position = tracks::get_state(conn, "last_position_ms")?
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        Ok((track_id, position))
    })
    .unwrap()
}

fn idle_player(tracks: Vec<Track>, start_id: i64) -> (PlaybackController, PendingRestore) {
    let (_dir, db) = temp_db();
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db, tx).unwrap();
    player.queue.replace(tracks, Some(start_id));
    let pending = PendingRestore::for_track(start_id, 12_000);
    (player, pending)
}

fn scanned_library() -> (tempfile::TempDir, hedaya::database::Database, Vec<Track>) {
    std::env::set_var("HEDAYA_AUDIO_SINK", "fakesink sync=true");
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("music");
    std::fs::create_dir_all(&music).unwrap();
    write_wav(&music.join("track-a.wav"), 440.0, 0.4);
    write_wav(&music.join("track-b.wav"), 660.0, 0.4);
    write_wav(&music.join("track-c.wav"), 880.0, 0.4);
    let db = hedaya::database::Database::open(root.path().join("hedaya.db")).unwrap();
    Scanner::new(db.clone())
        .scan_folder(&music, |_| {})
        .unwrap();
    let tracks = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap();
    (root, db, tracks)
}

#[test]
fn failed_seek_keeps_restored_position_and_persists_it() {
    let _guard = lock();
    let (_dir, db) = temp_db();
    db.with_conn(|conn| tracks::set_state(conn, "last_position_ms", "12000"))
        .unwrap();

    let pending = PendingRestore::for_track(1, 12_000);
    let decision = decide_seek(pending, Some(1), 0, 4_000, false, false);
    assert_eq!(decision.pending, pending);
    assert_eq!(decision.displayed_position_ms, 12_000);
    assert!(!decision.notify_seeked);

    let saved = persisted_position_ms(0, decision.pending, Some(1));
    db.with_conn(|conn| tracks::set_state(conn, "last_position_ms", &saved.to_string()))
        .unwrap();
    assert_eq!(load_saved(&db).1, 12_000);
}

#[test]
fn closing_without_play_preserves_saved_position() {
    let _guard = lock();
    let (_dir, db) = temp_db();
    let tracks = vec![sample_track(1, "A"), sample_track(2, "B")];
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db.clone(), tx).unwrap();
    player.queue.replace(tracks, Some(1));
    let pending = pending_from_saved(Some(1), 9_500, player.current_track().map(|track| track.id));

    assert!(pending.applies_to(Some(1)));
    assert_eq!(
        pending.effective_position_ms(player.position_ms(), Some(1)),
        9_500
    );
    let (_, saved, kept) = persist_production_state(&db, &player, pending);
    assert_eq!(kept, pending);
    assert_eq!(saved, 9_500);
    assert_eq!(load_saved(&db), (Some(1), 9_500));
}

#[test]
fn successful_seek_clears_pending_restored_position() {
    let _guard = lock();
    let pending = PendingRestore::for_track(1, 12_000);
    let decision = decide_seek(pending, Some(1), 800, 4_000, true, true);
    assert_eq!(decision.pending, PendingRestore::none());
    assert_eq!(decision.displayed_position_ms, 4_000);
    assert!(decision.notify_seeked);
    assert_eq!(
        persisted_position_ms(4_000, decision.pending, Some(1)),
        4_000
    );
}

#[test]
fn restored_track_keeps_its_position_while_it_remains_current() {
    let _guard = lock();
    let tracks = vec![sample_track(1, "A"), sample_track(2, "B")];
    let (player, pending) = idle_player(tracks, 1);
    let current = player.current_track().map(|track| track.id);
    assert_eq!(current, Some(1));
    assert!(pending.applies_to(current));
    assert_eq!(
        pending.effective_position_ms(player.position_ms(), current),
        12_000
    );
    assert_eq!(pending.seek_target_ms(current), Some(12_000));
    assert_eq!(
        persisted_position_ms(player.position_ms(), pending, current),
        12_000
    );
}

#[test]
fn changing_current_track_invalidates_the_pending_position() {
    let _guard = lock();
    let mut queue = Queue::new();
    queue.replace(vec![sample_track(1, "A"), sample_track(2, "B")], Some(1));
    let pending = PendingRestore::for_track(1, 12_000);
    assert_eq!(pending.effective_position_ms(0, Some(1)), 12_000);

    queue.jump_to_track_id(2).unwrap();
    let current = queue.current_track().map(|track| track.id);
    let pending = pending.reconcile(current);
    assert_eq!(current, Some(2));
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(pending.effective_position_ms(0, current), 0);
    assert_eq!(persisted_position_ms(0, pending, current), 0);
}

#[test]
fn queue_removal_of_restored_current_item_cannot_transfer_position() {
    let _guard = lock();
    let (_root, db, tracks) = scanned_library();
    let start = tracks[0].id;
    let next = tracks[1].id;
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db.clone(), tx).unwrap();
    player.queue.replace(tracks, Some(start));
    let pending = PendingRestore::for_track(start, 12_000);

    let index = player.queue.current_index().unwrap();
    player.remove_queue_index(index);
    let (current, saved, pending) = persist_production_state(&db, &player, pending);

    assert_eq!(current, Some(next));
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(saved, 0);
    assert_eq!(pending.seek_target_ms(current), None);
    assert_eq!(load_saved(&db), (Some(next), 0));
}

#[test]
fn library_removal_of_restored_track_cannot_transfer_position() {
    let _guard = lock();
    let (_root, db, tracks) = scanned_library();
    let start = tracks[0].clone();
    let next_id = tracks[1].id;
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db.clone(), tx).unwrap();
    player.queue.replace(tracks, Some(start.id));
    let pending = PendingRestore::for_track(start.id, 12_000);

    db.with_conn(|conn| tracks::remove_tracks_from_library(conn, &[start.id]))
        .unwrap();
    player.drop_missing_tracks();
    let (current, saved, pending) = persist_production_state(&db, &player, pending);

    assert_eq!(current, Some(next_id));
    assert_ne!(current, Some(start.id));
    assert_eq!(pending, PendingRestore::none());
    assert_ne!(saved, 12_000);
    assert_eq!(
        pending.effective_position_ms(player.position_ms(), current),
        player.position_ms()
    );
    assert_eq!(load_saved(&db).0, Some(next_id));
    assert_ne!(load_saved(&db).1, 12_000);
    assert!(std::path::Path::new(&start.path).exists());
    assert!(
        matches!(player.state(), PlaybackState::Idle | PlaybackState::Stopped),
        "removing the restored track while stopped must not start the next track"
    );
}

#[test]
fn clearing_the_queue_cannot_leave_a_stale_position() {
    let _guard = lock();
    let (_root, db, tracks) = scanned_library();
    let start = tracks[0].id;
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db.clone(), tx).unwrap();
    player.queue.replace(tracks.clone(), Some(start));
    let pending = PendingRestore::for_track(start, 12_000);

    player.clear_queue();
    let (current, saved, pending) = persist_production_state(&db, &player, pending);
    assert!(player.queue.is_empty());
    assert_eq!(current, None);
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(saved, 0);
    assert_eq!(pending.seek_target_ms(current), None);

    player.queue.replace(tracks, Some(start));
    let restored = pending_from_saved(Some(start), saved, player.current_track().map(|t| t.id));
    assert_eq!(restored, PendingRestore::none());
    assert_eq!(
        restored.effective_position_ms(player.position_ms(), Some(start)),
        0
    );
}

#[test]
fn failed_restore_seek_cannot_pass_the_old_position_to_the_next_track() {
    let _guard = lock();
    let (_root, db, tracks) = scanned_library();
    let start = tracks[0].id;
    let next = tracks[1].id;
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db.clone(), tx).unwrap();
    player.queue.replace(tracks, Some(start));
    let pending = PendingRestore::for_track(start, 12_000);

    let failed = decide_seek(pending, Some(start), 0, 12_000, true, false);
    assert_eq!(failed.pending, pending);
    assert!(!failed.notify_seeked);

    player.next_track().unwrap();
    let (current, saved, pending) = persist_production_state(&db, &player, failed.pending);
    assert_eq!(current, Some(next));
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(saved, 0);
    assert_eq!(pending.seek_target_ms(current), None);
}

#[test]
fn closing_after_a_current_track_change_persists_the_new_state() {
    let _guard = lock();
    let (_root, db, tracks) = scanned_library();
    let start = tracks[0].id;
    let next = tracks[1].id;
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db.clone(), tx).unwrap();
    player.queue.replace(tracks, Some(start));
    let pending = PendingRestore::for_track(start, 12_000);

    player.next_track().unwrap();
    let (current, saved, pending) = persist_production_state(&db, &player, pending);
    assert_eq!(current, Some(next));
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(saved, 0);
    assert_eq!(load_saved(&db), (Some(next), 0));
}

#[test]
fn gapless_transition_does_not_inherit_another_tracks_pending_position() {
    let _guard = lock();
    let tracks = vec![
        sample_track(1, "A"),
        sample_track(2, "B"),
        sample_track(3, "C"),
    ];
    let (_dir, db) = temp_db();
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db.clone(), tx).unwrap();
    player.queue.replace(tracks.clone(), Some(1));
    let pending = PendingRestore::for_track(1, 12_000);
    let failed = decide_seek(pending, Some(1), 0, 12_000, true, false);
    assert_eq!(failed.pending.seek_target_ms(Some(1)), Some(12_000));

    // Gapless TrackChanged updates the queue to the stream that actually started.
    player.on_track_changed_from_engine(&tracks[1]);
    let (current, saved, pending) = persist_production_state(&db, &player, failed.pending);
    assert_eq!(current, Some(2));
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(saved, 0);
    assert_eq!(pending.effective_position_ms(0, current), 0);
}

#[test]
fn previous_uses_restored_position_while_original_track_remains_current() {
    let _guard = lock();
    let mut queue = Queue::new();
    queue.replace(
        vec![
            sample_track(1, "A"),
            sample_track(2, "B"),
            sample_track(3, "C"),
        ],
        Some(2),
    );
    let pending = PendingRestore::for_track(2, 4_500);
    let current = queue.current_track().map(|track| track.id);
    let effective = pending.effective_position_ms(0, current);
    assert_eq!(effective, 4_500);
    assert_eq!(previous_action(effective), PreviousAction::RestartCurrent);
    assert_eq!(
        restored_after_previous(
            PreviousAction::RestartCurrent,
            pending,
            current,
            false,
            false
        ),
        PendingRestore::none()
    );
    assert_eq!(queue.current_track().unwrap().title, "B");

    let near_start = PendingRestore::for_track(2, 1_500);
    let effective = near_start.effective_position_ms(0, current);
    assert_eq!(previous_action(effective), PreviousAction::PreviousTrack);
    assert_eq!(
        restored_after_previous(
            PreviousAction::PreviousTrack,
            near_start,
            current,
            false,
            false
        ),
        PendingRestore::none()
    );
}

#[test]
fn previous_after_restored_position_beyond_three_seconds_restarts_track() {
    let _guard = lock();
    let mut queue = Queue::new();
    queue.replace(
        vec![
            sample_track(1, "A"),
            sample_track(2, "B"),
            sample_track(3, "C"),
        ],
        Some(2),
    );
    let pending = PendingRestore::for_track(2, 4_500);
    let current = queue.current_track().map(|track| track.id);
    let effective = pending.effective_position_ms(0, current);
    assert_eq!(previous_action(effective), PreviousAction::RestartCurrent);
    let restored = restored_after_previous(
        PreviousAction::RestartCurrent,
        pending,
        current,
        false,
        false,
    );
    assert_eq!(queue.current_track().unwrap().title, "B");
    assert_eq!(restored, PendingRestore::none());
    assert_eq!(persisted_position_ms(0, restored, current), 0);
}

#[test]
fn previous_near_the_beginning_moves_to_the_previous_track() {
    let _guard = lock();
    let mut queue = Queue::new();
    queue.replace(
        vec![
            sample_track(1, "A"),
            sample_track(2, "B"),
            sample_track(3, "C"),
        ],
        Some(2),
    );
    let pending = PendingRestore::for_track(2, 1_500);
    let current = queue.current_track().map(|track| track.id);
    assert_eq!(
        previous_action(pending.effective_position_ms(0, current)),
        PreviousAction::PreviousTrack
    );
    let restored = restored_after_previous(
        PreviousAction::PreviousTrack,
        pending,
        current,
        false,
        false,
    );
    assert_eq!(restored, PendingRestore::none());
    assert_eq!(queue.retreat().unwrap().title, "A");
    assert_eq!(queue.current_track().unwrap().title, "A");
}

#[test]
fn failed_seek_does_not_generate_mpris_seeked_notification() {
    let _guard = lock();
    let pending = PendingRestore::for_track(1, 7_000);
    let stopped = decide_seek(pending, Some(1), 0, 2_000, false, false);
    let rejected = decide_seek(PendingRestore::none(), Some(1), 2_500, 2_000, true, false);
    assert!(!stopped.notify_seeked);
    assert!(!rejected.notify_seeked);

    let accepted = decide_seek(PendingRestore::none(), Some(1), 2_500, 2_000, true, true);
    assert!(accepted.notify_seeked);
}

#[test]
fn saved_restore_is_ignored_when_startup_current_track_differs() {
    let _guard = lock();
    let pending = pending_from_saved(Some(1), 12_000, Some(2));
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(pending.effective_position_ms(0, Some(2)), 0);
}

fn wait_until<F>(player: &mut PlaybackController, timeout: Duration, mut pred: F) -> bool
where
    F: FnMut(&PlaybackController) -> bool,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        iterate_main_context();
        player.poll();
        if pred(player) {
            return true;
        }
        thread::sleep(Duration::from_millis(15));
    }
    false
}

#[test]
fn clearing_the_queue_during_playback_drops_track_identity() {
    let _guard = lock();
    let (_root, db, tracks) = scanned_library();
    let start = tracks[0].id;
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db.clone(), tx).unwrap();
    player.play_tracks(tracks, Some(start)).unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
        p.state() == PlaybackState::Playing
    }));
    let pending = PendingRestore::for_track(start, 12_000);

    player.clear_queue();
    let (current, saved, pending) = persist_production_state(&db, &player, pending);
    assert!(player.queue.is_empty());
    assert_eq!(player.engine_track(), None);
    assert_eq!(current, None);
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(saved, 0);
    assert_eq!(load_saved(&db), (None, 0));
}

#[test]
fn removing_the_last_queue_item_drops_track_identity() {
    let _guard = lock();
    let (_root, db, tracks) = scanned_library();
    let only = tracks[0].clone();
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db.clone(), tx).unwrap();

    player.queue.replace(vec![only.clone()], Some(only.id));
    let pending = PendingRestore::for_track(only.id, 12_000);
    player.remove_queue_index(0);
    let (current, saved, pending) = persist_production_state(&db, &player, pending);
    assert_eq!(current, None);
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(saved, 0);

    player
        .play_tracks(vec![only.clone()], Some(only.id))
        .unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
        p.state() == PlaybackState::Playing
    }));
    let pending = PendingRestore::for_track(only.id, 12_000);
    player.remove_queue_index(0);
    let (current, saved, pending) = persist_production_state(&db, &player, pending);
    assert!(player.queue.is_empty());
    assert_eq!(player.engine_track(), None);
    assert_eq!(current, None);
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(saved, 0);
    assert_eq!(load_saved(&db), (None, 0));

    player
        .play_tracks(vec![only.clone()], Some(only.id))
        .unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
        p.state() == PlaybackState::Playing
    }));
    player.stop().unwrap();
    let pending = PendingRestore::for_track(only.id, 12_000);
    player.remove_queue_index(0);
    let (current, saved, pending) = persist_production_state(&db, &player, pending);
    assert!(player.queue.is_empty());
    assert_eq!(player.engine_track(), None);
    assert_eq!(current, None);
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(saved, 0);
    assert_eq!(load_saved(&db), (None, 0));
}

#[test]
fn removing_the_stopped_current_item_selects_the_next_track_without_playing() {
    let _guard = lock();
    let (_root, db, tracks) = scanned_library();
    let first = tracks[0].clone();
    let second = tracks[1].id;
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db.clone(), tx).unwrap();
    player
        .play_tracks(tracks[..2].to_vec(), Some(first.id))
        .unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
        p.state() == PlaybackState::Playing
    }));
    player.stop().unwrap();
    let pending = PendingRestore::for_track(first.id, 12_000);
    player.remove_queue_index(0);
    let (current, saved, pending) = persist_production_state(&db, &player, pending);
    assert_eq!(current, Some(second));
    assert_eq!(player.engine_track(), None);
    assert_eq!(pending, PendingRestore::none());
    assert_eq!(saved, 0);
    assert!(matches!(
        player.state(),
        PlaybackState::Idle | PlaybackState::Stopped
    ));
}

#[test]
fn delayed_track_changed_cannot_apply_the_previous_restore_to_the_gapless_track() {
    let _guard = lock();
    std::env::set_var("HEDAYA_AUDIO_SINK", "fakesink sync=true");
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("music");
    std::fs::create_dir_all(&music).unwrap();
    write_wav(&music.join("track-a.wav"), 440.0, 1.2);
    write_wav(&music.join("track-b.wav"), 660.0, 1.2);
    let db = hedaya::database::Database::open(root.path().join("hedaya.db")).unwrap();
    Scanner::new(db.clone())
        .scan_folder(&music, |_| {})
        .unwrap();
    let tracks = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap();
    let first = tracks[0].id;
    let second = tracks[1].id;
    let (tx, rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db, tx).unwrap();
    player.set_repeat(hedaya::models::RepeatMode::Off);
    player.play_tracks(tracks, Some(first)).unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
        p.state() == PlaybackState::Playing
    }));

    let pending = PendingRestore::for_track(first, 12_000);
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut saw_engine_advance = false;
    while Instant::now() < deadline {
        iterate_main_context();
        player.poll();
        // Leave TrackChanged unprocessed so the queue can lag the engine.
        while rx.try_recv().is_ok() {}
        if player.engine_track().map(|track| track.id) == Some(second)
            && player.queue_track().map(|track| track.id) == Some(first)
        {
            saw_engine_advance = true;
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        saw_engine_advance,
        "engine did not start the next track before TrackChanged was processed"
    );
    let current = player.current_track().map(|track| track.id);
    assert_eq!(current, Some(second));
    assert_eq!(player.queue_track().map(|track| track.id), Some(first));
    assert_eq!(pending.seek_target_ms(current), None);
    assert_ne!(
        pending.effective_position_ms(player.position_ms(), current),
        12_000
    );
}
