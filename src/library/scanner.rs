use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use walkdir::WalkDir;

use crate::database::tracks;
use crate::database::Database;
use crate::library::metadata;
use crate::models::Track;

#[derive(Debug, Clone)]
pub struct ScanProgress {
    pub folder: String,
    pub discovered: u64,
    pub processed: u64,
    pub current: String,
    pub finished: bool,
    pub cancelled: bool,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct Scanner {
    db: Database,
    cancel: Arc<AtomicBool>,
}

impl Scanner {
    pub fn new(db: Database) -> Self {
        Self {
            db,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn reset_cancel(&self) {
        self.cancel.store(false, Ordering::SeqCst);
    }

    pub fn scan_folder<F>(&self, folder: &Path, mut on_progress: F) -> anyhow::Result<ScanProgress>
    where
        F: FnMut(ScanProgress),
    {
        let folder = folder
            .canonicalize()
            .unwrap_or_else(|_| folder.to_path_buf());
        if !folder.is_dir() {
            anyhow::bail!("music folder does not exist: {}", folder.display());
        }

        self.db
            .with_conn(|conn| tracks::add_folder(conn, &folder.to_string_lossy()))?;

        let files = discover_audio_files(&folder, &self.cancel);
        if self.cancel.load(Ordering::SeqCst) {
            let progress = ScanProgress {
                folder: folder.to_string_lossy().to_string(),
                discovered: files.len() as u64,
                processed: 0,
                current: String::new(),
                finished: true,
                cancelled: true,
                error: None,
            };
            on_progress(progress.clone());
            return Ok(progress);
        }

        let discovered = files.len() as u64;
        let mut processed = 0u64;
        let mut seen_paths = HashSet::new();
        let mut new_tracks: Vec<Track> = Vec::new();

        for file in files {
            if self.cancel.load(Ordering::SeqCst) {
                break;
            }
            processed += 1;
            let current = file.to_string_lossy().to_string();
            on_progress(ScanProgress {
                folder: folder.to_string_lossy().to_string(),
                discovered,
                processed,
                current: current.clone(),
                finished: false,
                cancelled: false,
                error: None,
            });

            match self.index_file(&file) {
                Ok(Some(track)) => {
                    seen_paths.insert(track.path.clone());
                    new_tracks.push(track);
                }
                Ok(None) => {
                    if let Ok(abs) = file.canonicalize() {
                        seen_paths.insert(abs.to_string_lossy().to_string());
                    }
                }
                Err(err) => {
                    tracing::warn!("skipping {}: {err}", file.display());
                }
            }
        }

        if !self.cancel.load(Ordering::SeqCst) {
            self.reconcile_missing(&folder, &seen_paths, &new_tracks)?;
            self.db
                .with_conn(|conn| tracks::mark_folder_scanned(conn, &folder.to_string_lossy()))?;
        }

        let progress = ScanProgress {
            folder: folder.to_string_lossy().to_string(),
            discovered,
            processed,
            current: String::new(),
            finished: true,
            cancelled: self.cancel.load(Ordering::SeqCst),
            error: None,
        };
        on_progress(progress.clone());
        Ok(progress)
    }

    pub fn import_file(&self, file: &Path) -> anyhow::Result<Option<Track>> {
        let abs = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
        let path_str = abs.to_string_lossy().to_string();
        self.db
            .with_conn(|conn| tracks::clear_exclusion(conn, &path_str))?;
        self.index_file_inner(&abs, false)
    }

    fn index_file(&self, file: &Path) -> anyhow::Result<Option<Track>> {
        self.index_file_inner(file, true)
    }

    fn index_file_inner(
        &self,
        file: &Path,
        honor_exclusions: bool,
    ) -> anyhow::Result<Option<Track>> {
        let abs = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
        let path_str = abs.to_string_lossy().to_string();
        if honor_exclusions
            && self
                .db
                .with_conn(|conn| tracks::is_excluded(conn, &path_str))?
        {
            return Ok(None);
        }
        let meta = std::fs::metadata(&abs)?;
        let file_size = meta.len() as i64;
        let modified_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let existing = self
            .db
            .with_conn(|conn| tracks::fingerprint(conn, &path_str))?;
        if let Some((_id, old_size, old_mtime)) = existing {
            if old_size == file_size && old_mtime == modified_at {
                return Ok(None);
            }
        }

        let mut track = metadata::read_track(&abs)?;
        let id = self
            .db
            .with_conn(|conn| tracks::upsert_track(conn, &track))?;
        track.id = id;
        Ok(Some(track))
    }

    fn reconcile_missing(
        &self,
        folder: &Path,
        seen_paths: &HashSet<String>,
        indexed_now: &[Track],
    ) -> anyhow::Result<()> {
        let folder_str = folder.to_string_lossy().to_string();
        let existing = self
            .db
            .with_conn(|conn| tracks::tracks_under_folder(conn, &folder_str))?;

        let mut unmatched_new: HashMap<(i64, u64), Vec<&Track>> = HashMap::new();
        for track in indexed_now {
            unmatched_new
                .entry((track.file_size, track.duration_ms))
                .or_default()
                .push(track);
        }

        for track in existing {
            if seen_paths.contains(&track.path) {
                continue;
            }
            if Path::new(&track.path).exists() {
                continue;
            }

            let key = (track.file_size, track.duration_ms);
            let moved = unmatched_new.get_mut(&key).and_then(|candidates| {
                if candidates.len() == 1 {
                    Some(candidates.remove(0).path.clone())
                } else {
                    None
                }
            });

            if let Some(new_path) = moved {
                tracing::info!("detected moved file {} -> {}", track.path, new_path);
                self.db.with_conn(|conn| {
                    if let Some(duplicate) = tracks::get_track_by_path(conn, &new_path)? {
                        if duplicate.id != track.id {
                            tracks::delete_track(conn, duplicate.id)?;
                        }
                    }
                    tracks::update_path(conn, track.id, &new_path)
                })?;
            } else {
                tracing::info!("removing missing track {}", track.path);
                self.db
                    .with_conn(|conn| tracks::delete_track(conn, track.id))?;
            }
        }
        Ok(())
    }
}

pub fn discover_audio_files(folder: &Path, cancel: &AtomicBool) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in WalkDir::new(folder).follow_links(false).into_iter() {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let Ok(entry) = entry else {
            continue;
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if metadata::is_supported_path(path) {
            files.push(path.to_path_buf());
        }
    }
    files.sort();
    files
}
