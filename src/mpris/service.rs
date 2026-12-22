use std::sync::{Arc, Mutex};

use zbus::object_server::SignalEmitter;
use zbus::{interface, Connection};

use crate::audio::events::PlayerCommand;
use crate::config::{APP_ID, APP_NAME, MPRIS_BUS_NAME, MPRIS_OBJECT_PATH};
use crate::models::{PlaybackState, Track};
use crate::mpris::metadata::metadata_for;

#[derive(Debug, Clone, Copy)]
enum MprisNotice {
    Properties,
    Seeked(i64),
}

#[derive(Debug, Clone)]
pub struct MprisSnapshot {
    pub state: PlaybackState,
    pub track: Option<Track>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f64,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    pub shuffle: bool,
    pub repeat: String,
}

impl Default for MprisSnapshot {
    fn default() -> Self {
        Self {
            state: PlaybackState::Idle,
            track: None,
            position_ms: 0,
            duration_ms: 0,
            volume: 1.0,
            can_next: false,
            can_prev: false,
            can_seek: false,
            shuffle: false,
            repeat: "off".into(),
        }
    }
}

#[derive(Clone)]
pub struct MprisHandle {
    snapshot: Arc<Mutex<MprisSnapshot>>,
    commands: async_channel::Sender<PlayerCommand>,
    notices: async_channel::Sender<MprisNotice>,
}

impl MprisHandle {
    pub fn update(&self, snapshot: MprisSnapshot) {
        let changed = if let Ok(mut guard) = self.snapshot.lock() {
            let changed = properties_changed(&guard, &snapshot);
            *guard = snapshot;
            changed
        } else {
            false
        };
        if changed {
            let _ = self.notices.try_send(MprisNotice::Properties);
        }
    }

    pub fn notify_seeked(&self, position_ms: u64) {
        let _ = self
            .notices
            .try_send(MprisNotice::Seeked((position_ms as i64) * 1000));
    }

    pub fn snapshot(&self) -> MprisSnapshot {
        self.snapshot.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

struct RootInterface {
    commands: async_channel::Sender<PlayerCommand>,
}

#[interface(name = "org.mpris.MediaPlayer2")]
impl RootInterface {
    fn raise(&self) {
        let _ = self.commands.send_blocking(PlayerCommand::Raise);
    }

    fn quit(&self) {
        let _ = self.commands.send_blocking(PlayerCommand::Quit);
    }

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        APP_NAME
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        APP_ID
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        vec!["file".into()]
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        vec![
            "audio/mpeg".into(),
            "audio/flac".into(),
            "audio/ogg".into(),
            "audio/x-wav".into(),
            "audio/opus".into(),
            "audio/aac".into(),
            "audio/mp4".into(),
        ]
    }
}

struct PlayerInterface {
    handle: MprisHandle,
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl PlayerInterface {
    fn next(&self) {
        let _ = self.handle.commands.send_blocking(PlayerCommand::Next);
    }

    fn previous(&self) {
        let _ = self.handle.commands.send_blocking(PlayerCommand::Previous);
    }

    fn pause(&self) {
        let _ = self.handle.commands.send_blocking(PlayerCommand::Pause);
    }

    fn play_pause(&self) {
        let _ = self.handle.commands.send_blocking(PlayerCommand::PlayPause);
    }

    fn stop(&self) {
        let _ = self.handle.commands.send_blocking(PlayerCommand::Stop);
    }

    fn play(&self) {
        let _ = self.handle.commands.send_blocking(PlayerCommand::Play);
    }

    fn seek(&self, offset: i64) {
        let _ = self
            .handle
            .commands
            .send_blocking(PlayerCommand::SeekRelativeUs(offset));
    }

    fn set_position(&self, _track_id: zbus::zvariant::ObjectPath<'_>, position: i64) {
        let ms = (position.max(0) / 1000) as u64;
        let _ = self
            .handle
            .commands
            .send_blocking(PlayerCommand::SeekMs(ms));
    }

    fn open_uri(&self, _uri: String) {}

    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.handle.snapshot().state.as_mpris().to_string()
    }

    #[zbus(property)]
    fn metadata(&self) -> std::collections::HashMap<String, zbus::zvariant::OwnedValue> {
        metadata_for(self.handle.snapshot().track.as_ref())
    }

    #[zbus(property)]
    fn position(&self) -> i64 {
        (self.handle.snapshot().position_ms as i64) * 1000
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.handle.snapshot().volume
    }

    #[zbus(property)]
    fn set_volume(&self, volume: f64) {
        let _ = self
            .handle
            .commands
            .send_blocking(PlayerCommand::SetVolume(volume.clamp(0.0, 1.0)));
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.handle.snapshot().can_next
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.handle.snapshot().can_prev
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.handle.snapshot().can_seek
    }

    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;
}

pub fn start_mpris(commands: async_channel::Sender<PlayerCommand>) -> anyhow::Result<MprisHandle> {
    let (notice_tx, notice_rx) = async_channel::unbounded();
    let handle = MprisHandle {
        snapshot: Arc::new(Mutex::new(MprisSnapshot::default())),
        commands: commands.clone(),
        notices: notice_tx,
    };
    let thread_handle = handle.clone();

    std::thread::Builder::new()
        .name("hedaya-mpris".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(err) => {
                    tracing::error!("failed to start MPRIS runtime: {err}");
                    return;
                }
            };
            runtime.block_on(async move {
                if let Err(err) = serve(thread_handle, notice_rx).await {
                    tracing::warn!("MPRIS unavailable: {err}");
                }
            });
        })?;

    Ok(handle)
}

async fn serve(
    handle: MprisHandle,
    notices: async_channel::Receiver<MprisNotice>,
) -> anyhow::Result<()> {
    let root = RootInterface {
        commands: handle.commands.clone(),
    };
    let player = PlayerInterface {
        handle: handle.clone(),
    };

    let conn = zbus::connection::Builder::session()?
        .name(MPRIS_BUS_NAME)?
        .serve_at(MPRIS_OBJECT_PATH, root)?
        .serve_at(MPRIS_OBJECT_PATH, player)?
        .build()
        .await?;

    tracing::info!("MPRIS registered as {MPRIS_BUS_NAME}");
    let mut last = handle.snapshot();
    while let Ok(notice) = notices.recv().await {
        if let Err(err) = dispatch_notice(&conn, &handle, &mut last, notice).await {
            tracing::warn!("MPRIS notification failed: {err}");
        }
    }
    Ok(())
}

async fn dispatch_notice(
    conn: &Connection,
    handle: &MprisHandle,
    last: &mut MprisSnapshot,
    notice: MprisNotice,
) -> zbus::Result<()> {
    let iface = conn
        .object_server()
        .interface::<_, PlayerInterface>(MPRIS_OBJECT_PATH)
        .await?;
    match notice {
        MprisNotice::Properties => {
            let snap = handle.snapshot();
            let player = iface.get().await;
            let emitter = iface.signal_emitter();
            if last.state != snap.state {
                player.playback_status_changed(emitter).await?;
            }
            if track_identity(last.track.as_ref()) != track_identity(snap.track.as_ref()) {
                player.metadata_changed(emitter).await?;
            }
            if (last.volume - snap.volume).abs() > f64::EPSILON {
                player.volume_changed(emitter).await?;
            }
            if last.can_next != snap.can_next {
                player.can_go_next_changed(emitter).await?;
            }
            if last.can_prev != snap.can_prev {
                player.can_go_previous_changed(emitter).await?;
            }
            if last.can_seek != snap.can_seek {
                player.can_seek_changed(emitter).await?;
            }
            *last = snap;
        }
        MprisNotice::Seeked(position) => {
            PlayerInterface::seeked(iface.signal_emitter(), position).await?;
        }
    }
    Ok(())
}

fn properties_changed(previous: &MprisSnapshot, next: &MprisSnapshot) -> bool {
    previous.state != next.state
        || track_identity(previous.track.as_ref()) != track_identity(next.track.as_ref())
        || (previous.volume - next.volume).abs() > f64::EPSILON
        || previous.can_next != next.can_next
        || previous.can_prev != next.can_prev
        || previous.can_seek != next.can_seek
        || previous.track.is_some() != next.track.is_some()
}

fn track_identity(track: Option<&Track>) -> Option<(i64, &str, &str, &str)> {
    track.map(|track| {
        (
            track.id,
            track.title.as_str(),
            track.artist.as_str(),
            track.album.as_str(),
        )
    })
}
