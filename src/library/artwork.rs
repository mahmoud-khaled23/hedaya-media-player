use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

use crate::utils::paths;

pub fn cache_artwork(key: &str, bytes: &[u8], mime: Option<&str>) -> anyhow::Result<PathBuf> {
    paths::ensure_dirs()?;
    let ext = extension_for(mime, bytes);
    let mut hasher = Sha256::new();
    hasher.update(key.as_bytes());
    hasher.update(bytes);
    let name = format!("{}.{}", hex::encode(hasher.finalize()), ext);
    let dest = paths::artwork_cache_dir().join(name);
    if dest.exists() {
        return Ok(dest);
    }
    let tmp = dest.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, &dest)?;
    Ok(dest)
}

pub fn existing_artwork(path: &Path) -> Option<PathBuf> {
    if path.exists() {
        Some(path.to_path_buf())
    } else {
        None
    }
}

/// Returns a cached, downscaled PNG thumbnail for `path` at `size` pixels.
/// Thumbnails live under the cache directory and are keyed by path, file
/// metadata, and requested size so a changed cover refreshes automatically.
pub fn thumbnail(path: &Path, size: u32) -> Option<PathBuf> {
    if size == 0 || !path.exists() {
        return None;
    }
    let dir = paths::thumbnail_cache_dir();
    fs::create_dir_all(&dir).ok()?;
    let meta = fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut hasher = Sha256::new();
    hasher.update(path.to_string_lossy().as_bytes());
    hasher.update(modified.to_le_bytes());
    hasher.update(meta.len().to_le_bytes());
    hasher.update(size.to_le_bytes());
    let dest = dir.join(format!("{}.png", hex::encode(hasher.finalize())));
    if dest.exists() {
        return Some(dest);
    }
    let dimension = size.min(i32::MAX as u32) as i32;
    let pixbuf = gdk_pixbuf::Pixbuf::from_file_at_scale(path, dimension, dimension, false).ok()?;
    let bytes = pixbuf.save_to_bufferv("png", &[]).ok()?;
    let tmp = dest.with_extension("tmp");
    fs::write(&tmp, &bytes).ok()?;
    if fs::rename(&tmp, &dest).is_err() {
        let _ = fs::remove_file(&tmp);
        return dest.exists().then_some(dest);
    }
    Some(dest)
}

/// Best-effort path for display: cached thumbnail, else original file.
pub fn display_artwork(path: &Path, size: u32) -> Option<PathBuf> {
    thumbnail(path, size).or_else(|| existing_artwork(path))
}

fn extension_for(mime: Option<&str>, bytes: &[u8]) -> &'static str {
    if let Some(mime) = mime {
        let mime = mime.to_ascii_lowercase();
        if mime.contains("png") {
            return "png";
        }
        if mime.contains("jpeg") || mime.contains("jpg") {
            return "jpg";
        }
        if mime.contains("webp") {
            return "webp";
        }
        if mime.contains("gif") {
            return "gif";
        }
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        "img"
    }
}
