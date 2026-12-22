use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use hedaya::audio::events::PlayerCommand;
use hedaya::audio::restore_position::mpris_can_seek;
use hedaya::models::PlaybackState;
use hedaya::mpris::{start_mpris, MprisSnapshot};

fn ensure_isolated_session(test_name: &str) -> bool {
    if std::env::var("HEDAYA_MPRIS_TEST_BUS").ok().as_deref() == Some("1") {
        assert!(
            std::env::var("DBUS_SESSION_BUS_ADDRESS").is_ok(),
            "isolated MPRIS test started without a session bus"
        );
        return true;
    }

    let exe = std::env::current_exe().expect("test binary path");
    let status = Command::new("dbus-run-session")
        .arg("--")
        .arg(exe)
        .arg("--exact")
        .arg(test_name)
        .arg("--nocapture")
        .env("HEDAYA_MPRIS_TEST_BUS", "1")
        .status()
        .unwrap_or_else(|err| panic!("dbus-run-session is required for MPRIS tests: {err}"));
    assert!(
        status.success(),
        "isolated MPRIS test {test_name} failed with {status}"
    );
    // The parent only launches the test on a private bus. Returning false keeps
    // the parent from talking to the desktop session, and lets later tests run.
    false
}

fn wait_for_registration() {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let listed = Command::new("playerctl")
            .arg("--list-all")
            .output()
            .expect("playerctl unavailable");
        let names = String::from_utf8_lossy(&listed.stdout);
        if names.split_whitespace().any(|name| name == "hedaya") {
            let owner = Command::new("gdbus")
                .args([
                    "call",
                    "--session",
                    "--dest",
                    "org.freedesktop.DBus",
                    "--object-path",
                    "/org/freedesktop/DBus",
                    "--method",
                    "org.freedesktop.DBus.GetConnectionUnixProcessID",
                    "org.mpris.MediaPlayer2.hedaya",
                ])
                .output()
                .expect("gdbus unavailable");
            let owner_text = String::from_utf8_lossy(&owner.stdout);
            let pid = owner_text
                .split("uint32 ")
                .nth(1)
                .unwrap_or_default()
                .chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect::<String>();
            assert!(
                owner.status.success(),
                "Hedaya MPRIS name is listed but has no owner: {owner_text}"
            );
            assert_eq!(
                pid,
                std::process::id().to_string(),
                "MPRIS name is owned by another process: {owner_text}"
            );
            return;
        }
        if Instant::now() >= deadline {
            panic!("Hedaya MPRIS name was not registered on the isolated session bus: {names}");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn mpris_property(name: &str) -> String {
    let output = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.mpris.MediaPlayer2.hedaya",
            "--object-path",
            "/org/mpris/MediaPlayer2",
            "--method",
            "org.freedesktop.DBus.Properties.Get",
            "org.mpris.MediaPlayer2.Player",
            name,
        ])
        .output()
        .expect("gdbus unavailable");
    assert!(
        output.status.success(),
        "failed to read MPRIS {name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn sample_track() -> hedaya::models::Track {
    hedaya::models::Track {
        id: 7,
        path: "/tmp/hedaya-mpris.wav".into(),
        title: "MPRIS Title".into(),
        artist: "MPRIS Artist".into(),
        album: "MPRIS Album".into(),
        album_artist: "MPRIS Artist".into(),
        track_number: Some(1),
        disc_number: Some(1),
        duration_ms: 10_000,
        format: "WAV".into(),
        artwork_path: None,
        file_size: 1,
        modified_at: 1,
        date_added: 1,
        favorite: false,
        last_played: 0,
    }
}

fn snapshot(
    state: PlaybackState,
    track: Option<hedaya::models::Track>,
    can_seek: bool,
) -> MprisSnapshot {
    MprisSnapshot {
        state,
        track,
        position_ms: 1500,
        duration_ms: 10_000,
        volume: 0.5,
        can_next: true,
        can_prev: true,
        can_seek,
        shuffle: false,
        repeat: "off".into(),
    }
}

#[test]
fn mpris_registers_and_accepts_commands() {
    if !ensure_isolated_session("mpris_registers_and_accepts_commands") {
        return;
    }

    let (tx, rx) = async_channel::unbounded();
    let handle = start_mpris(tx).unwrap_or_else(|err| {
        panic!("MPRIS failed to start: {err}");
    });

    let mut track = sample_track();
    handle.update(snapshot(
        PlaybackState::Paused,
        Some(track.clone()),
        mpris_can_seek(PlaybackState::Paused, true),
    ));
    wait_for_registration();

    let status = Command::new("playerctl")
        .args(["-p", "hedaya", "status"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&status.stdout).trim(), "Paused");

    let metadata = Command::new("playerctl")
        .args(["-p", "hedaya", "metadata"])
        .output()
        .unwrap();
    let metadata = String::from_utf8_lossy(&metadata.stdout);
    assert!(metadata.contains("MPRIS Title"), "metadata: {metadata}");
    assert!(metadata.contains("MPRIS Artist"), "metadata: {metadata}");

    let position = Command::new("playerctl")
        .args(["-p", "hedaya", "position"])
        .output()
        .unwrap();
    let position: f64 = String::from_utf8_lossy(&position.stdout)
        .trim()
        .parse()
        .unwrap();
    assert!((position - 1.5).abs() < 0.2, "position was {position}");

    track.title = "Updated Title".into();
    handle.update(snapshot(
        PlaybackState::Playing,
        Some(track),
        mpris_can_seek(PlaybackState::Playing, true),
    ));
    thread::sleep(Duration::from_millis(200));
    let status = Command::new("playerctl")
        .args(["-p", "hedaya", "status"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&status.stdout).trim(), "Playing");
    let metadata = Command::new("playerctl")
        .args(["-p", "hedaya", "metadata", "xesam:title"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&metadata.stdout).trim(),
        "Updated Title"
    );

    let _ = Command::new("playerctl")
        .args(["-p", "hedaya", "pause"])
        .status();
    let received = rx.recv_blocking();
    assert!(matches!(received, Ok(PlayerCommand::Pause)));
}

#[test]
fn mpris_can_seek_follows_playback_state() {
    if !ensure_isolated_session("mpris_can_seek_follows_playback_state") {
        return;
    }

    let (tx, _rx) = async_channel::unbounded();
    let handle = start_mpris(tx).unwrap_or_else(|err| {
        panic!("MPRIS failed to start: {err}");
    });
    handle.update(snapshot(PlaybackState::Idle, None, false));
    wait_for_registration();

    let track = sample_track();
    let cases = [
        (PlaybackState::Stopped, true, false, "Stopped"),
        (PlaybackState::Loading, true, true, "Playing"),
        (PlaybackState::Playing, true, true, "Playing"),
        (PlaybackState::Paused, true, true, "Paused"),
        (PlaybackState::Error, true, false, "Stopped"),
        (PlaybackState::Idle, false, false, "Stopped"),
    ];
    for (state, has_track, expect_seek, expect_status) in cases {
        let can_seek = mpris_can_seek(state, has_track);
        assert_eq!(can_seek, expect_seek, "helper CanSeek for {state:?}");
        handle.update(snapshot(state, has_track.then(|| track.clone()), can_seek));
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let reported = mpris_property("CanSeek");
            let status = mpris_property("PlaybackStatus");
            let seek_ok = if expect_seek {
                reported.contains("true")
            } else {
                reported.contains("false")
            };
            if seek_ok && status.contains(expect_status) {
                break;
            }
            if Instant::now() >= deadline {
                panic!(
                    "CanSeek/status did not settle for {state:?}: CanSeek={reported} Status={status}"
                );
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

#[test]
fn mpris_start_fails_gracefully_without_crashing() {
    if !ensure_isolated_session("mpris_start_fails_gracefully_without_crashing") {
        return;
    }
    let (tx, _rx) = async_channel::unbounded();
    let handle = start_mpris(tx).unwrap_or_else(|err| {
        panic!("MPRIS failed to start: {err}");
    });
    handle.update(snapshot(PlaybackState::Stopped, None, false));
    wait_for_registration();
}
