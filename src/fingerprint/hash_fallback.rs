use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

/// Compute a SHA-256 hash of the raw file bytes.  Used as a fallback when
/// Chromaprint decoding is not possible (e.g. very short files, CDG sidecars,
/// or unsupported formats).
pub fn file_hash(path: &Path) -> anyhow::Result<[u8; 32]> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().into())
}
