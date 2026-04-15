//! Persistent JSON cache for genre lookups, keyed by MusicBrainz recording ID.
//!
//! Stored at `~/.cache/arion/genre_cache.json` by default.  Loading always
//! succeeds (returns an empty cache on any I/O or parse error).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::debug;

use super::GenreInfo;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct GenreCache {
    entries: HashMap<String, GenreInfo>,
}

impl GenreCache {
    /// Load from disk.  Returns an empty cache on any error.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
                debug!("Genre cache parse error ({e}), starting fresh");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    /// Persist to disk, creating parent directories as needed.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn get(&self, mbid: &str) -> Option<&GenreInfo> {
        self.entries.get(mbid)
    }

    pub fn insert(&mut self, mbid: String, info: GenreInfo) {
        self.entries.insert(mbid, info);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

/// Default cache location: `~/.cache/arion/genre_cache.json`.
pub fn default_cache_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".cache").join("arion").join("genre_cache.json")
}
