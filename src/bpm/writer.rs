use std::path::Path;

use anyhow::{Context, Result};
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::prelude::*;
use lofty::tag::ItemKey;
use tracing::debug;

/// Write a BPM value back to the audio file's primary tag.
///
/// The BPM is stored as a rounded integer string, which is the convention used
/// by Traktor, rekordbox, and most other DJ software.
pub fn write_bpm_tag(path: &Path, bpm: f32) -> Result<()> {
    let mut tagged = lofty::read_from_path(path)
        .with_context(|| format!("reading tags from {}", path.display()))?;

    // Avoid a double-mut-borrow: check primary first, then fall back.
    let has_primary = tagged.primary_tag().is_some();
    let tag = if has_primary {
        tagged.primary_tag_mut().unwrap()
    } else {
        tagged
            .first_tag_mut()
            .with_context(|| format!("no writable tag found in {}", path.display()))?
    };

    tag.insert_text(ItemKey::Bpm, format!("{}", bpm.round() as u32));

    tagged
        .save_to_path(path, WriteOptions::default())
        .with_context(|| format!("saving tags to {}", path.display()))?;

    debug!("Wrote BPM {:.0} to {}", bpm, path.display());
    Ok(())
}
