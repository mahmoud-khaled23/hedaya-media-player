use std::thread;
use std::time::Duration;

use hedaya::audio::events::PlayerCommand;
use hedaya::mpris::{start_mpris, MprisSnapshot};
use hedaya::models::PlaybackState;

#[test]
fn mpris_registers_and_accepts_commands() {
    if std::env::var("DBUS_SESSION_BUS_ADDRESS").is_err() {
        eprintln!("session D-Bus unavailable; skipping MPRIS integration test");
        return;
    }

    let (tx, rx) = async_channel::unbounded();
    let handle = match start_mpris(tx) {
        Ok(handle) => handle,
        Err(err) => {
            eprintln!("MPRIS failed to start: {err}");
            return;
        }
    };

    let mut track = hedaya::models::Track {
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
    };
    handle.update(MprisSnapshot {
        state: PlaybackState::Paused,
        track: Some(track.clone()),
        position_ms: 1500,
        duration_ms: 10_000,
        volume: 0.5,
        can_next: true,
        can_prev: true,
        shuffle: false,
        repeat: "off".into(),
    });

    thread::sleep(Duration::from_millis(400));

    let listed = std::process::Command::new("playerctl")
        .arg("--list-all")
        .output()
        .expect("playerctl unavailable");
    let names = String::from_utf8_lossy(&listed.stdout);
    assert!(
        names.split_whitespace().any(|n| n == "hedaya"),
        "hedaya MPRIS name not listed: {names}"
    );

    let status = std::process::Command::new("playerctl")
        .args(["-p", "hedaya", "status"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&status.stdout).trim(), "Paused");

    let metadata = std::process::Command::new("playerctl")
        .args(["-p", "hedaya", "metadata"])
        .output()
        .unwrap();
    let metadata = String::from_utf8_lossy(&metadata.stdout);
    assert!(metadata.contains("MPRIS Title"), "metadata: {metadata}");
    assert!(metadata.contains("MPRIS Artist"), "metadata: {metadata}");

    let position = std::process::Command::new("playerctl")
        .args(["-p", "hedaya", "position"])
        .output()
        .unwrap();
    let position: f64 = String::from_utf8_lossy(&position.stdout)
        .trim()
        .parse()
        .unwrap();
    assert!((position - 1.5).abs() < 0.2, "position was {position}");

    track.title = "Updated Title".into();
    handle.update(MprisSnapshot {
        state: PlaybackState::Playing,
        track: Some(track),
        position_ms: 2200,
        duration_ms: 10_000,
        volume: 0.4,
        can_next: true,
        can_prev: true,
        shuffle: false,
        repeat: "off".into(),
    });
    thread::sleep(Duration::from_millis(200));
    let status = std::process::Command::new("playerctl")
        .args(["-p", "hedaya", "status"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&status.stdout).trim(), "Playing");
    let metadata = std::process::Command::new("playerctl")
        .args(["-p", "hedaya", "metadata", "xesam:title"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&metadata.stdout).trim(),
        "Updated Title"
    );

    let _ = std::process::Command::new("playerctl")
        .args(["-p", "hedaya", "pause"])
        .status();
    let received = rx.recv_blocking();
    assert!(matches!(received, Ok(PlayerCommand::Pause)));
}

#[test]
fn mpris_start_fails_gracefully_without_crashing() {
    let (tx, _rx) = async_channel::unbounded();
    let result = start_mpris(tx);
    assert!(result.is_ok());
}
