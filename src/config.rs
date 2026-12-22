use crate::utils::paths;

pub const APP_NAME: &str = "Hedaya";
pub const APP_ID: &str = "io.github.hedayaplayer.Hedaya";
pub const MPRIS_BUS_NAME: &str = "org.mpris.MediaPlayer2.hedaya";
pub const MPRIS_OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
pub const BINARY_NAME: &str = "hedaya";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const POSITION_POLL_MS: u32 = 250;
pub const PREVIOUS_RESTART_MS: u64 = 3_000;

pub fn ensure_user_dirs() -> anyhow::Result<()> {
    paths::ensure_dirs()
}
