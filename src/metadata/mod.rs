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
    /// Full genre tag value, e.g. `"Drum And Bass - Liquid, Neurofunk"`.
    /// Populated from existing tags or written by the genre lookup phase.
    pub genre: Option<String>,
    /// Subgenres in descending vote order, populated by the genre lookup phase.
    /// Not stored in tags directly — they are encoded into `genre` via
    /// `GenreInfo::tag_value()`.
    #[serde(default)]
    pub subgenres: Vec<String>,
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

    /// Returns the full genre tag value or a fallback string.
    pub fn genre_or_unknown(&self) -> &str {
        self.genre.as_deref().unwrap_or("Unknown Genre")
    }

    /// Returns only the primary genre name, stripping any ` - Subgenre` suffix.
    ///
    /// Use this for folder names so you get `"Drum And Bass"` rather than
    /// `"Drum And Bass - Liquid, Neurofunk"`.
    pub fn primary_genre(&self) -> &str {
        match &self.genre {
            None => "Unknown Genre",
            Some(g) => g.split(" - ").next().unwrap_or(g.as_str()),
        }
    }

    /// Build a list of folder-name components for genre-based directory layouts.
    ///
    /// `depth = 1` → `["Drum And Bass"]`
    /// `depth = 2` → `["Drum And Bass", "Liquid"]`
    /// `depth = 3` → `["Drum And Bass", "Liquid", "Neurofunk"]`
    ///
    /// Components beyond the available subgenres are filled with
    /// `"Unknown Subgenre"`.
    pub fn genre_folder_parts(&self, depth: u8) -> Vec<String> {
        let depth = depth.max(1) as usize;
        let mut parts = vec![self.primary_genre().to_owned()];
        for i in 1..depth {
            let sub = self
                .subgenres
                .get(i - 1)
                .map(|s| s.as_str())
                .unwrap_or("Unknown Subgenre");
            parts.push(sub.to_owned());
        }
        parts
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
