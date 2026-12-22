use std::path::PathBuf;

use tracing_subscriber::EnvFilter;

use crate::config;
use crate::database::Database;
use crate::library::scanner::Scanner;
use crate::ui::window;

pub fn run() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    config::ensure_user_dirs()?;
    gstreamer::init()?;

    let mut args = std::env::args().skip(1);
    if let Some(flag) = args.next() {
        if flag == "--scan" {
            let folder = args
                .next()
                .map(PathBuf::from)
                .ok_or_else(|| anyhow::anyhow!("usage: hedaya --scan <folder>"))?;
            let db = Database::open_default()?;
            let progress = Scanner::new(db).scan_folder(&folder, |progress| {
                if progress.finished {
                    println!(
                        "Scanned {} files in {}",
                        progress.processed, progress.folder
                    );
                }
            })?;
            if progress.cancelled {
                anyhow::bail!("scan cancelled");
            }
            return Ok(());
        }
        if flag == "--help" || flag == "-h" {
            println!("Hedaya — lightweight native music player");
            println!("Usage: hedaya [--scan <folder>]");
            return Ok(());
        }
    }

    window::run_application()
}
