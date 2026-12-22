use std::path::{Path, PathBuf};

use crate::library::metadata;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropKind {
    AudioFile,
    Folder,
    Unsupported,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassifiedDrop {
    pub path: PathBuf,
    pub kind: DropKind,
    pub reason: Option<String>,
}

/// Classify dropped paths without moving, renaming, or modifying them.
pub fn classify_drop_paths(paths: &[PathBuf]) -> Vec<ClassifiedDrop> {
    paths.iter().map(|path| classify_one(path)).collect()
}

pub fn classify_one(path: &Path) -> ClassifiedDrop {
    if !path.exists() {
        return ClassifiedDrop {
            path: path.to_path_buf(),
            kind: DropKind::Missing,
            reason: Some(format!("{} does not exist", path.display())),
        };
    }
    if path.is_dir() {
        if std::fs::read_dir(path).is_err() {
            return ClassifiedDrop {
                path: path.to_path_buf(),
                kind: DropKind::Unsupported,
                reason: Some(format!("{} cannot be read", path.display())),
            };
        }
        return ClassifiedDrop {
            path: path.to_path_buf(),
            kind: DropKind::Folder,
            reason: None,
        };
    }
    if path.is_file() && metadata::is_supported_path(path) {
        if std::fs::File::open(path).is_err() {
            return ClassifiedDrop {
                path: path.to_path_buf(),
                kind: DropKind::Unsupported,
                reason: Some(format!("{} cannot be read", path.display())),
            };
        }
        return ClassifiedDrop {
            path: path.to_path_buf(),
            kind: DropKind::AudioFile,
            reason: None,
        };
    }
    ClassifiedDrop {
        path: path.to_path_buf(),
        kind: DropKind::Unsupported,
        reason: Some(format!(
            "{} is not a supported audio file or folder",
            path.display()
        )),
    }
}

pub fn encode_track_ids(ids: &[i64]) -> String {
    let joined = ids
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    format!("hedaya-tracks:{joined}")
}

pub fn encode_queue_index(index: usize) -> String {
    format!("hedaya-queue:{index}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DragPayload {
    Tracks(Vec<i64>),
    QueueIndex(usize),
}

pub fn decode_drag_payload(payload: &str) -> Option<DragPayload> {
    if let Some(rest) = payload.strip_prefix("hedaya-tracks:") {
        let mut ids = Vec::new();
        for part in rest.split(',') {
            if part.is_empty() {
                continue;
            }
            ids.push(part.parse().ok()?);
        }
        if ids.is_empty() {
            return None;
        }
        return Some(DragPayload::Tracks(ids));
    }
    if let Some(rest) = payload.strip_prefix("hedaya-queue:") {
        let index = rest.parse().ok()?;
        return Some(DragPayload::QueueIndex(index));
    }
    None
}
