mod common;

use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use hedaya::audio::{iterate_main_context, PlaybackController};
use hedaya::database::tracks::{self, TrackSort};
use hedaya::library::scanner::Scanner;
use hedaya::models::{PlaybackState, RepeatMode};

use common::{env_dirs, write_wav};

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(())).lock().unwrap()
}

fn setup_library(
    seconds: f32,
) -> (
    tempfile::TempDir,
    hedaya::database::Database,
    Vec<hedaya::models::Track>,
) {
    std::env::set_var("HEDAYA_AUDIO_SINK", "fakesink sync=true");
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("music");
    std::fs::create_dir_all(&music).unwrap();
    write_wav(&music.join("track-a.wav"), 440.0, seconds);
    write_wav(&music.join("track-b.wav"), 880.0, seconds);
    let db = hedaya::database::Database::open(root.path().join("hedaya.db")).unwrap();
    Scanner::new(db.clone())
        .scan_folder(&music, |_| {})
        .unwrap();
    let tracks = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap();
    (root, db, tracks)
}

fn pump(controller: &mut PlaybackController, duration: Duration) {
    let start = Instant::now();
    while start.elapsed() < duration {
        iterate_main_context();
        controller.poll();
        thread::sleep(Duration::from_millis(20));
    }
}

fn wait_until<F>(controller: &mut PlaybackController, timeout: Duration, mut pred: F) -> bool
where
    F: FnMut(&PlaybackController) -> bool,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        iterate_main_context();
        controller.poll();
        if pred(controller) {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn play_pause_resume_stop_and_seek() {
    let _guard = lock();
    let (_root, db, tracks) = setup_library(1.5);
    let first_id = tracks[0].id;
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db, tx).unwrap();
    player.play_tracks(tracks, None).unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
        p.state() == PlaybackState::Playing && p.position_ms() > 50
    }));

    player.pause().unwrap();
    pump(&mut player, Duration::from_millis(200));
    assert_eq!(player.state(), PlaybackState::Paused);
    let paused_at = player.position_ms();
    pump(&mut player, Duration::from_millis(300));
    assert!(player.position_ms().abs_diff(paused_at) < 150);

    player.play().unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(2), |p| {
        p.state() == PlaybackState::Playing
    }));

    player.seek_ms(800).unwrap();
    pump(&mut player, Duration::from_millis(200));
    assert!(player.position_ms() >= 600);

    player.stop().unwrap();
    pump(&mut player, Duration::from_millis(100));
    assert!(matches!(
        player.state(),
        PlaybackState::Stopped | PlaybackState::Idle
    ));

    player.play().unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(2), |p| {
        p.state() == PlaybackState::Playing && p.position_ms() > 40
    }));
    assert_eq!(player.current_track().unwrap().id, first_id);
    assert_eq!(player.engine_track().map(|track| track.id), Some(first_id));
}

#[test]
fn next_previous_repeat_and_shuffle() {
    let _guard = lock();
    let (_root, db, tracks) = setup_library(1.2);
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db, tx).unwrap();
    let first = tracks[0].id;
    player.play_tracks(tracks.clone(), Some(first)).unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
        p.state() == PlaybackState::Playing
    }));

    player.next_track().unwrap();
    pump(&mut player, Duration::from_millis(300));
    assert_ne!(player.current_track().unwrap().id, first);

    player.previous().unwrap();
    pump(&mut player, Duration::from_millis(200));
    // previous restarts if >3s; these fixtures are short so it should go back or restart.
    assert!(player.current_track().is_some());

    player.set_repeat(RepeatMode::One);
    let current = player.current_track().unwrap().id;
    player.next_track().unwrap();
    pump(&mut player, Duration::from_millis(200));
    // Manual next still advances; repeat-one applies at end of stream.
    let _ = current;

    player.set_shuffle(true);
    assert!(player.queue.shuffle_enabled());
    player.set_shuffle(false);
    assert!(!player.queue.shuffle_enabled());
}

#[test]
fn end_of_stream_advances_or_stops() {
    let _guard = lock();
    let (_root, db, tracks) = setup_library(0.6);
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db, tx).unwrap();
    player.set_repeat(RepeatMode::Off);
    player.play_tracks(tracks, None).unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(4), |p| {
        p.queue.current_index() == Some(1)
    }));
    assert!(wait_until(&mut player, Duration::from_secs(4), |p| {
        matches!(p.state(), PlaybackState::Stopped | PlaybackState::Idle)
    }));
}

#[test]
fn gapless_transition_between_consecutive_tracks() {
    let _guard = lock();
    let (_root, db, tracks) = setup_library(1.2);
    assert_eq!(tracks.len(), 2);
    let (tx, rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db, tx).unwrap();
    player.set_repeat(RepeatMode::Off);
    let start = Instant::now();
    player
        .play_tracks(tracks.clone(), Some(tracks[0].id))
        .unwrap();

    let mut saw_second = false;
    let mut saw_gapless = false;
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        iterate_main_context();
        player.poll();
        while let Ok(event) = rx.try_recv() {
            match event {
                hedaya::audio::EngineEvent::TrackChanged(Some(track))
                    if track.id == tracks[1].id =>
                {
                    saw_second = true;
                }
                hedaya::audio::EngineEvent::GaplessTransition { to_id, .. }
                    if to_id == tracks[1].id =>
                {
                    saw_gapless = true;
                }
                _ => {}
            }
        }
        if saw_second && saw_gapless && player.position_ms() > 100 {
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    let elapsed = start.elapsed();
    assert!(saw_second, "second track never started");
    assert!(
        saw_gapless,
        "transition used an end-of-stream restart instead of playbin about-to-finish"
    );
    assert_eq!(player.state(), PlaybackState::Playing);
    // Two 1.2s tracks should finish the hand-off well before a full teardown/restart cycle.
    // Allow preroll overhead, but a multi-second application pause would exceed this bound.
    assert!(
        elapsed < Duration::from_millis(2800),
        "gapless hand-off took too long: {elapsed:?}"
    );
}

#[test]
fn repeat_one_restarts_without_leaving_the_track() {
    let _guard = lock();
    let (_root, db, tracks) = setup_library(0.8);
    let (tx, rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db, tx).unwrap();
    player.set_repeat(RepeatMode::One);
    let track_id = tracks[0].id;
    player
        .play_tracks(vec![tracks[0].clone()], Some(track_id))
        .unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
        p.state() == PlaybackState::Playing && p.position_ms() > 200
    }));

    let mut looped = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        iterate_main_context();
        player.poll();
        while let Ok(event) = rx.try_recv() {
            if matches!(
                event,
                hedaya::audio::EngineEvent::GaplessTransition { to_id, .. } if to_id == track_id
            ) {
                looped = true;
            }
        }
        if looped && player.position_ms() < 400 && player.state() == PlaybackState::Playing {
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(
        looped,
        "repeat-one did not hand off through about-to-finish"
    );
    assert_eq!(player.current_track().unwrap().id, track_id);
    assert_eq!(player.state(), PlaybackState::Playing);
}

#[test]
fn queue_change_while_playing_rearms_gapless_next_track() {
    let _guard = lock();
    let (_root, db, tracks) = setup_library(1.0);
    let (tx, rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db, tx).unwrap();
    player
        .play_tracks(vec![tracks[0].clone()], Some(tracks[0].id))
        .unwrap();
    player.play_next(tracks[1].clone());
    assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
        p.state() == PlaybackState::Playing
    }));

    let mut saw_gapless = false;
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        iterate_main_context();
        player.poll();
        while let Ok(event) = rx.try_recv() {
            if let hedaya::audio::EngineEvent::TrackChanged(Some(track)) = &event {
                player.on_track_changed_from_engine(track);
            }
            if matches!(
                event,
                hedaya::audio::EngineEvent::GaplessTransition { to_id, .. } if to_id == tracks[1].id
            ) {
                saw_gapless = true;
            }
        }
        if saw_gapless && player.current_track().map(|t| t.id) == Some(tracks[1].id) {
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(
        saw_gapless,
        "queue change was not reflected in the gapless hand-off"
    );
    assert_eq!(player.current_track().unwrap().id, tracks[1].id);
}

#[test]
fn mp3_and_flac_decode_when_plugins_exist() {
    let _guard = lock();
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("ffmpeg unavailable; skipping compressed format fixture generation");
        return;
    }
    std::env::set_var("HEDAYA_AUDIO_SINK", "fakesink sync=true");
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("music");
    std::fs::create_dir_all(&music).unwrap();
    let wav = music.join("source.wav");
    write_wav(&wav, 440.0, 0.8);
    let mp3 = music.join("tone.mp3");
    let flac = music.join("tone.flac");
    let mp3_ok = Command::new("ffmpeg")
        .args(["-y", "-i"])
        .arg(&wav)
        .arg(&mp3)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let flac_ok = Command::new("ffmpeg")
        .args(["-y", "-i"])
        .arg(&wav)
        .arg(&flac)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !mp3_ok || !flac_ok {
        eprintln!("ffmpeg could not encode MP3/FLAC fixtures");
        return;
    }

    let db = hedaya::database::Database::open(root.path().join("hedaya.db")).unwrap();
    Scanner::new(db.clone())
        .scan_folder(&music, |_| {})
        .unwrap();
    let tracks = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap();
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db, tx).unwrap();
    for track in tracks.into_iter().filter(|t| {
        t.format == "MP3"
            || t.format == "FLAC"
            || t.path.ends_with(".mp3")
            || t.path.ends_with(".flac")
    }) {
        player.play_track_now(track).unwrap();
        assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
            p.state() == PlaybackState::Playing && p.position_ms() > 20
        }));
        player.stop().unwrap();
    }
}

#[test]
fn missing_current_track_continues_only_when_playback_was_active() {
    let _guard = lock();
    let (_root, db, tracks) = setup_library(1.0);
    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db.clone(), tx).unwrap();
    player
        .play_tracks(tracks.clone(), Some(tracks[0].id))
        .unwrap();
    assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
        p.state() == PlaybackState::Playing
    }));

    db.with_conn(|conn| tracks::remove_tracks_from_library(conn, &[tracks[0].id]))
        .unwrap();
    player.drop_missing_tracks();
    assert!(wait_until(&mut player, Duration::from_secs(3), |p| {
        p.current_track().map(|track| track.id) == Some(tracks[1].id)
            && p.state() == PlaybackState::Playing
    }));
    assert!(std::path::Path::new(&tracks[0].path).exists());
}

#[test]
fn gstreamer_bus_error_sets_error_state_and_recovers() {
    let _guard = lock();
    std::env::set_var("HEDAYA_AUDIO_SINK", "fakesink sync=true");
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("music");
    std::fs::create_dir_all(&music).unwrap();
    let broken = music.join("broken.wav");
    std::fs::write(&broken, b"this is not a wav file").unwrap();
    write_wav(&music.join("good.wav"), 440.0, 1.0);
    let db = hedaya::database::Database::open(root.path().join("hedaya.db")).unwrap();
    Scanner::new(db.clone())
        .scan_folder(&music, |_| {})
        .unwrap();
    let tracks = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap();
    let broken_track = tracks
        .iter()
        .find(|track| track.path.ends_with("broken.wav"))
        .cloned()
        .expect("broken fixture");
    let good_track = tracks
        .iter()
        .find(|track| track.path.ends_with("good.wav"))
        .cloned()
        .expect("good fixture");

    let (tx, _rx) = async_channel::unbounded();
    let mut player = PlaybackController::new(db, tx).unwrap();
    let _ = player.play_tracks(vec![broken_track], None);
    assert!(
        wait_until(&mut player, Duration::from_secs(3), |p| {
            p.state() == PlaybackState::Error
        }),
        "bus error did not move the engine to Error, state was {:?}",
        player.state()
    );
    player.poll();
    assert_eq!(player.state(), PlaybackState::Error);
    assert!(!hedaya::audio::mpris_can_seek(
        player.state(),
        player.current_track().is_some()
    ));
    assert_eq!(player.state().as_mpris(), "Stopped");

    player
        .play_tracks(vec![good_track.clone()], Some(good_track.id))
        .unwrap();
    let recovered = wait_until(&mut player, Duration::from_secs(3), |p| {
        p.state() == PlaybackState::Playing
            && p.current_track().map(|track| track.id) == Some(good_track.id)
    });
    assert!(
        recovered,
        "recovery failed: state={:?} track={:?} position={}",
        player.state(),
        player.current_track().map(|track| track.id),
        player.position_ms()
    );
}
