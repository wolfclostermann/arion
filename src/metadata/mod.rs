pub mod extractor;

pub use extractor::read_metadata;

use std::path::Path;

use serde::{Deserialize, Serialize};

/// All tag fields relevant to DJ library organisation.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrackMeta {
    pub title: Option<String>,
    /// Main performing artist (TPE1 / ©ART / ARTIST).
    pub artist: Option<String>,
    pub album: Option<String>,
    /// Album-level artist (TPE2 / aART / ALBUMARTIST) — used when artist is
    /// "Various Artists" etc.
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    /// Remixer / interpreted-by (TPE4).  May or may not be embedded in the
    /// title string already.
    pub remixer: Option<String>,
    /// Composer / original artist (TCOM).  Present in some DJ tag conventions.
    pub composer: Option<String>,
    pub bpm: Option<f32>,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub comment: Option<String>,
    /// Duration in seconds derived from audio properties (not a tag).
    pub duration_secs: f32,
}

impl TrackMeta {
    /// Minimal metadata derived purely from the filename when no tags are
    /// present (e.g. CDG sidecars).
    pub fn from_filename(path: &Path) -> Self {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_owned);

        // Attempt to split "Artist - Title" convention.
        let (artist, title) = stem
            .as_deref()
            .and_then(|s| s.split_once(" - "))
            .map(|(a, t)| (Some(a.to_owned()), Some(t.to_owned())))
            .unwrap_or((None, stem));

        Self {
            title,
            artist,
            ..Default::default()
        }
    }

    /// Returns a BPM bucket label like "120-125 BPM", or "Unknown BPM".
    pub fn bpm_bucket(&self) -> String {
        match self.bpm {
            Some(bpm) if bpm > 0.0 => {
                let lower = ((bpm / 5.0).floor() as u32) * 5;
                format!("{}-{} BPM", lower, lower + 5)
            }
            _ => "Unknown BPM".to_owned(),
        }
    }

    /// Returns the genre or a fallback string.
    pub fn genre_or_unknown(&self) -> &str {
        self.genre.as_deref().unwrap_or("Unknown Genre")
    }

    /// Returns the artist or a fallback string.
    pub fn artist_or_unknown(&self) -> &str {
        self.artist.as_deref().unwrap_or("Unknown Artist")
    }

    /// Returns the album or a fallback string.
    pub fn album_or_unknown(&self) -> &str {
        self.album.as_deref().unwrap_or("Unknown Album")
    }
}
