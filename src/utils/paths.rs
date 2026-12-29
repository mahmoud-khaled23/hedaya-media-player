use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn override_dir(var: &str) -> Option<PathBuf> {
    env::var_os(var).map(PathBuf::from)
}

pub fn data_dir() -> PathBuf {
    override_dir("HEDAYA_DATA_DIR").unwrap_or_else(|| {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from(".local/share"))
            .join("hedaya")
    })
}

pub fn cache_dir() -> PathBuf {
    override_dir("HEDAYA_CACHE_DIR").unwrap_or_else(|| {
        dirs::cache_dir()
            .unwrap_or_else(|| PathBuf::from(".cache"))
            .join("hedaya")
    })
}

pub fn config_dir() -> PathBuf {
    override_dir("HEDAYA_CONFIG_DIR").unwrap_or_else(|| {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from(".config"))
            .join("hedaya")
    })
}

pub fn db_path() -> PathBuf {
    data_dir().join("hedaya.db")
}

pub fn artwork_cache_dir() -> PathBuf {
    cache_dir().join("artwork")
}

pub fn thumbnail_cache_dir() -> PathBuf {
    cache_dir().join("thumbnails")
}

pub fn ensure_dirs() -> anyhow::Result<()> {
    for dir in [
        data_dir(),
        cache_dir(),
        config_dir(),
        artwork_cache_dir(),
        thumbnail_cache_dir(),
    ] {
        fs::create_dir_all(&dir)?;
    }
    Ok(())
}

pub fn is_inside(path: &Path, folder: &Path) -> bool {
    path.starts_with(folder)
}

pub fn file_uri(path: &Path) -> anyhow::Result<String> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()?.join(path)
    };
    let uri = url::Url::from_file_path(&abs)
        .map_err(|_| anyhow::anyhow!("cannot convert path to URI: {}", abs.display()))?;
    Ok(uri.to_string())
}
