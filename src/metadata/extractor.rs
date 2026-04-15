use std::path::Path;

use lofty::file::TaggedFileExt;
use lofty::prelude::*;
use lofty::tag::ItemKey;
use tracing::debug;

use crate::metadata::TrackMeta;

/// Read tag metadata from an audio file. Returns a partially-populated
/// `TrackMeta` on tag errors (missing tags are simply `None`).
pub fn read_metadata(path: &Path) -> TrackMeta {
    let tagged = match lofty::read_from_path(path) {
        Ok(t) => t,
        Err(e) => {
            debug!("No tags readable from {}: {e}", path.display());
            return TrackMeta::from_filename(path);
        }
    };

    // Use the primary tag if present, otherwise try any available tag.
    let tag = match tagged.primary_tag().or_else(|| tagged.first_tag()) {
        Some(t) => t,
        None => {
            return TrackMeta::from_filename(path);
        }
    };

    let title = tag.get_string(&ItemKey::TrackTitle).map(str::to_owned);
    let artist = tag.get_string(&ItemKey::TrackArtist).map(str::to_owned);
    let album = tag.get_string(&ItemKey::AlbumTitle).map(str::to_owned);
    let album_artist = tag.get_string(&ItemKey::AlbumArtist).map(str::to_owned);
    let genre = tag.get_string(&ItemKey::Genre).map(str::to_owned);
    let remixer = tag.get_string(&ItemKey::Remixer).map(str::to_owned);
    let composer = tag.get_string(&ItemKey::Composer).map(str::to_owned);
    let year = tag
        .get_string(&ItemKey::Year)
        .and_then(|s| s.parse::<u32>().ok());
    let track_number = tag
        .get_string(&ItemKey::TrackNumber)
        .and_then(|s| s.parse::<u32>().ok());
    let bpm = tag
        .get_string(&ItemKey::Bpm)
        .and_then(|s| s.parse::<f32>().ok());
    let comment = tag.get_string(&ItemKey::Comment).map(str::to_owned);

    // Duration from properties (more reliable than tags).
    let duration_secs = tagged
        .properties()
        .duration()
        .as_secs_f32();

    // Effective artist: prefer TrackArtist, fall back to AlbumArtist.
    let effective_artist = artist.clone().or_else(|| album_artist.clone());

    TrackMeta {
        title: title.or_else(|| filename_stem(path)),
        artist: effective_artist,
        album,
        album_artist,
        genre,
        subgenres: Vec::new(),
        remixer,
        composer,
        bpm,
        year,
        track_number,
        comment,
        duration_secs,
    }
}

fn filename_stem(path: &Path) -> Option<String> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_owned)
}
