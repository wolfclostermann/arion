pub mod chromaprint;
pub mod decoder;
pub mod hash_fallback;

use std::path::Path;

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::error::FingerprintError;

/// Minimum duration in seconds required for a reliable Chromaprint fingerprint.
const MIN_FINGERPRINT_SECS: f32 = 8.0;

/// The result of fingerprinting a file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Fingerprint {
    /// Full Chromaprint fingerprint (most reliable for duplicate detection).
    Chromaprint(Vec<u32>),
    /// SHA-256 of raw file bytes (fallback: exact duplicate detection only).
    FileHash([u8; 32]),
}

/// Compute a fingerprint for a file.  Tries Chromaprint first; falls back to
/// a file hash on short files or decode failures.
pub fn fingerprint_file(
    path: &Path,
    duration_secs: f32,
) -> Result<Fingerprint, FingerprintError> {
    if duration_secs > 0.0 && duration_secs < MIN_FINGERPRINT_SECS {
        warn!(
            "Track too short for Chromaprint ({:.1}s): {}",
            duration_secs,
            path.display()
        );
        return fallback_hash(path);
    }

    match decoder::decode_to_pcm(path) {
        Ok(pcm) => {
            debug!("Decoded {} samples for {}", pcm.len(), path.display());
            let fp = chromaprint::fingerprint_pcm(&pcm);
            Ok(Fingerprint::Chromaprint(fp))
        }
        Err(e) => {
            warn!("Chromaprint decode failed for {}: {e}", path.display());
            fallback_hash(path)
        }
    }
}

fn fallback_hash(path: &Path) -> Result<Fingerprint, FingerprintError> {
    hash_fallback::file_hash(path)
        .map(Fingerprint::FileHash)
        .map_err(|e| FingerprintError::Decode {
            path: path.display().to_string(),
            reason: format!("hash fallback failed: {e}"),
        })
}
