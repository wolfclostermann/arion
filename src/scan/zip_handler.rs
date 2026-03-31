use std::path::Path;

use anyhow::Result;

use crate::error::ScanError;
use crate::scan::media_file::{AUDIO_EXTENSIONS, CDG_EXTENSION, ZipPair};

/// Inspect a ZIP archive and return a `ZipPair` if it contains exactly one
/// audio file and one CDG file with matching stems.  Returns `None` if the
/// ZIP does not look like a karaoke archive.
pub fn inspect_zip(path: &Path) -> Result<Option<ZipPair>, ScanError> {
    let file = std::fs::File::open(path).map_err(|e| ScanError::Io {
        path: path.display().to_string(),
        source: e,
    })?;

    let mut archive = zip::ZipArchive::new(file).map_err(|e| ScanError::Zip {
        path: path.display().to_string(),
        source: e,
    })?;

    let mut audio_name: Option<String> = None;
    let mut cdg_name: Option<String> = None;

    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| ScanError::Zip {
            path: path.display().to_string(),
            source: e,
        })?;

        let name = entry.name().to_lowercase();
        // Skip directory entries and __MACOSX resource-fork dirs.
        if name.ends_with('/') || name.contains("__macosx") {
            continue;
        }

        let entry_path = Path::new(entry.name());
        let ext = entry_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        if ext == CDG_EXTENSION {
            if cdg_name.is_some() {
                // More than one CDG — not a simple karaoke ZIP.
                return Ok(None);
            }
            cdg_name = Some(entry.name().to_string());
        } else if AUDIO_EXTENSIONS.contains(&ext.as_str()) {
            if audio_name.is_some() {
                return Ok(None);
            }
            audio_name = Some(entry.name().to_string());
        }
    }

    match (audio_name, cdg_name) {
        (Some(audio), Some(cdg)) => {
            // Verify the stems match (case-insensitive).
            let audio_stem = Path::new(&audio)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            let cdg_stem = Path::new(&cdg)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();

            if audio_stem == cdg_stem {
                Ok(Some(ZipPair {
                    audio_name: audio,
                    cdg_name: cdg,
                }))
            } else {
                Ok(None)
            }
        }
        _ => Ok(None),
    }
}
