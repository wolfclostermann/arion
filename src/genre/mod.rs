pub mod cache;
mod musicbrainz;

use std::path::Path;

use serde::{Deserialize, Serialize};

pub use musicbrainz::{musicbrainz_genres, musicbrainz_search};

/// Genre + ordered subgenre list for a track.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenreInfo {
    pub genre: String,
    /// Subgenres in descending vote order.
    pub subgenres: Vec<String>,
}

impl GenreInfo {
    /// Format as the value to write to the GENRE ID3 tag:
    ///
    ///   `"Drum And Bass"`               — no subgenres
    ///   `"Drum And Bass - Liquid, Neurofunk"` — with subgenres
    pub fn tag_value(&self) -> String {
        if self.subgenres.is_empty() {
            self.genre.clone()
        } else {
            format!("{} - {}", self.genre, self.subgenres.join(", "))
        }
    }
}

/// Write a genre string to the audio file's primary tag in-place.
pub fn write_genre_tag(path: &Path, genre_str: &str) -> anyhow::Result<()> {
    use anyhow::Context;
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::prelude::*;
    use lofty::tag::ItemKey;

    let mut tagged = lofty::read_from_path(path)
        .with_context(|| format!("reading tags from {}", path.display()))?;

    let has_primary = tagged.primary_tag().is_some();
    let tag = if has_primary {
        tagged.primary_tag_mut().unwrap()
    } else {
        tagged
            .first_tag_mut()
            .with_context(|| format!("no writable tag found in {}", path.display()))?
    };

    tag.insert_text(ItemKey::Genre, genre_str.to_owned());

    tagged
        .save_to_path(path, WriteOptions::default())
        .with_context(|| format!("saving tags to {}", path.display()))?;

    tracing::debug!("Wrote genre '{}' to {}", genre_str, path.display());
    Ok(())
}
