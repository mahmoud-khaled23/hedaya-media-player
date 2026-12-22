use std::fs;
use std::path::{Path, PathBuf};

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
