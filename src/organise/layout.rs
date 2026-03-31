use std::path::{Path, PathBuf};

use crate::cli::{LayoutPreset, NamingStrategy, TargetFs};
use crate::dedup::EnrichedFile;
use crate::organise::naming::{build_stem, sanitise_component};

/// Compute the destination path (relative to the output root) for a file.
pub fn destination_path(
    file: &EnrichedFile,
    preset: &LayoutPreset,
    naming: &NamingStrategy,
    fs: &TargetFs,
    output_root: &Path,
) -> PathBuf {
    let ext = file
        .media
        .path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let stem = build_stem(&file.media, &file.meta, naming, fs);
    let filename = format!("{}.{}", stem, ext);

    let dir = layout_dir(file, preset, fs);
    output_root.join(dir).join(filename)
}

/// Compute the CDG sidecar destination path, mirroring the audio file's
/// destination but with a .cdg extension.
pub fn cdg_destination_path(audio_dst: &Path) -> PathBuf {
    audio_dst.with_extension("cdg")
}

/// Compute the directory components for a given layout preset.
fn layout_dir(file: &EnrichedFile, preset: &LayoutPreset, fs: &TargetFs) -> PathBuf {
    let meta = &file.meta;

    match preset {
        LayoutPreset::Flat => PathBuf::new(),

        LayoutPreset::ArtistAlbum => {
            let artist = sanitise_component(meta.artist_or_unknown(), fs);
            let album = sanitise_component(meta.album_or_unknown(), fs);
            PathBuf::from(artist).join(album)
        }

        LayoutPreset::AlbumArtist => {
            let album = sanitise_component(meta.album_or_unknown(), fs);
            let artist = sanitise_component(meta.artist_or_unknown(), fs);
            PathBuf::from(album).join(artist)
        }

        LayoutPreset::GenreBpm => {
            let genre = sanitise_component(meta.genre_or_unknown(), fs);
            let bpm = sanitise_component(&meta.bpm_bucket(), fs);
            PathBuf::from(genre).join(bpm)
        }

        LayoutPreset::Playlist => {
            let genre = sanitise_component(meta.genre_or_unknown(), fs);
            PathBuf::from(genre)
        }
    }
}
