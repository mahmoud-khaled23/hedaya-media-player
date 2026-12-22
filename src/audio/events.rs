use crate::models::{PlaybackState, Track};

#[derive(Debug, Clone)]
pub enum EngineEvent {
    StateChanged(PlaybackState),
    TrackChanged(Option<Box<Track>>),
    Position { position_ms: u64, duration_ms: u64 },
    EndOfStream,
    Error(String),
    VolumeChanged(f64),
    GaplessTransition { from_id: Option<i64>, to_id: i64 },
}

#[derive(Debug, Clone)]
pub enum PlayerCommand {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
    SeekMs(u64),
    SeekRelativeUs(i64),
    SetVolume(f64),
    PlayTrack(i64),
    Raise,
    Quit,
}
