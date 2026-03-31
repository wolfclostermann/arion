use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;
use tracing::{debug, warn};
use walkdir::WalkDir;

use crate::scan::media_file::{
    AUDIO_EXTENSIONS, CDG_EXTENSION, VIDEO_EXTENSIONS, MediaFile, MediaKind,
};
use crate::scan::zip_handler::inspect_zip;

/// Walk all input paths and return a flat list of recognised media files.
///
/// CDG sidecars are paired with their audio file at this stage: if a .cdg
/// exists next to an audio file with the same stem, the audio file's
/// `cdg_sidecar` field is populated and the CDG is emitted as a
/// `MediaKind::CdgSidecar` entry (so it can be tracked but skipped during
/// fingerprinting).
pub fn scan_paths(inputs: &[PathBuf]) -> Result<Vec<MediaFile>> {
    // First pass: collect all file paths organised by directory.
    // key = parent dir, value = list of (stem_lowercase, full_path, ext_lowercase)
    let mut by_dir: HashMap<PathBuf, Vec<(String, PathBuf, String)>> = HashMap::new();

    for input in inputs {
        if input.is_file() {
            collect_file(input, &mut by_dir);
        } else {
            for entry in WalkDir::new(input)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| {
                    e.map_err(|err| {
                        warn!("Walk error: {err}");
                    })
                    .ok()
                })
            {
                if entry.file_type().is_file() {
                    collect_file(entry.path(), &mut by_dir);
                }
            }
        }
    }

    // Second pass: build MediaFile entries, pairing CDG sidecars with audio.
    let mut results: Vec<MediaFile> = Vec::new();

    for (_dir, entries) in &by_dir {
        // Build a lookup: stem → audio path (for CDG pairing).
        let mut audio_by_stem: HashMap<String, PathBuf> = HashMap::new();
        for (stem, path, ext) in entries {
            if AUDIO_EXTENSIONS.contains(&ext.as_str()) {
                audio_by_stem.insert(stem.clone(), path.clone());
            }
        }

        // Build a lookup: stem → cdg path.
        let mut cdg_by_stem: HashMap<String, PathBuf> = HashMap::new();
        for (stem, path, ext) in entries {
            if ext == CDG_EXTENSION {
                cdg_by_stem.insert(stem.clone(), path.clone());
            }
        }

        for (stem, path, ext) in entries {
            let meta = match std::fs::metadata(path) {
                Ok(m) => m,
                Err(e) => {
                    warn!("Cannot stat {}: {e}", path.display());
                    continue;
                }
            };
            let size_bytes = meta.len();
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);

            if AUDIO_EXTENSIONS.contains(&ext.as_str()) {
                let cdg_sidecar = cdg_by_stem.get(stem).cloned();
                results.push(MediaFile {
                    path: path.clone(),
                    kind: MediaKind::Audio,
                    cdg_sidecar,
                    zip_contents: None,
                    size_bytes,
                    modified,
                });
            } else if VIDEO_EXTENSIONS.contains(&ext.as_str()) {
                results.push(MediaFile {
                    path: path.clone(),
                    kind: MediaKind::KaraokeVideo,
                    cdg_sidecar: None,
                    zip_contents: None,
                    size_bytes,
                    modified,
                });
            } else if ext == CDG_EXTENSION {
                // Emit as sidecar only — it will be driven by its audio pair.
                results.push(MediaFile {
                    path: path.clone(),
                    kind: MediaKind::CdgSidecar,
                    cdg_sidecar: None,
                    zip_contents: None,
                    size_bytes,
                    modified,
                });
            } else if ext == "zip" {
                match inspect_zip(path) {
                    Ok(Some(pair)) => {
                        debug!("ZIP karaoke detected: {}", path.display());
                        results.push(MediaFile {
                            path: path.clone(),
                            kind: MediaKind::KaraokeZip,
                            cdg_sidecar: None,
                            zip_contents: Some(pair),
                            size_bytes,
                            modified,
                        });
                    }
                    Ok(None) => {
                        debug!("Skipping non-karaoke ZIP: {}", path.display());
                    }
                    Err(e) => {
                        warn!("Could not inspect ZIP {}: {e}", path.display());
                    }
                }
            }
        }
    }

    results.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(results)
}

fn collect_file(
    path: &Path,
    by_dir: &mut HashMap<PathBuf, Vec<(String, PathBuf, String)>>,
) {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let is_known = AUDIO_EXTENSIONS.contains(&ext.as_str())
        || VIDEO_EXTENSIONS.contains(&ext.as_str())
        || ext == CDG_EXTENSION
        || ext == "zip";

    if !is_known {
        return;
    }

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
    by_dir
        .entry(dir)
        .or_default()
        .push((stem, path.to_path_buf(), ext));
}
