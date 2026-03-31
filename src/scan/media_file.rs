use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

/// The kind of media file detected during scanning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    /// Standard audio file: MP3, FLAC, WAV, AAC, OGG.
    Audio,
    /// MP4 video file used as a karaoke track. Treated as a single atomic file.
    KaraokeVideo,
    /// CD+G sidecar (.cdg). Always travels with its audio stem — never processed alone.
    CdgSidecar,
    /// ZIP archive containing exactly one audio file + one .cdg with matching stems.
    KaraokeZip,
}

/// The contents detected inside a karaoke ZIP.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZipPair {
    /// Filename of the audio file inside the ZIP.
    pub audio_name: String,
    /// Filename of the .cdg file inside the ZIP.
    pub cdg_name: String,
}

/// A single media item discovered during the scan phase.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaFile {
    /// Absolute path to this file.
    pub path: PathBuf,
    pub kind: MediaKind,
    /// For `Audio` files: path to the paired .cdg sidecar, if one exists alongside.
    pub cdg_sidecar: Option<PathBuf>,
    /// For `KaraokeZip` files: the pair of filenames found inside.
    pub zip_contents: Option<ZipPair>,
    pub size_bytes: u64,
    pub modified: SystemTime,
}

impl MediaFile {
    /// Returns true if this file has an associated CDG sidecar (either as a
    /// field or because it IS a CDG sidecar itself).
    pub fn has_cdg(&self) -> bool {
        self.kind == MediaKind::CdgSidecar || self.cdg_sidecar.is_some()
    }

    /// Returns the file extension (lowercase), or empty string if none.
    pub fn extension(&self) -> String {
        self.path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase()
    }
}

/// Extensions treated as decodable audio.
pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "wav", "aac", "m4a", "ogg", "opus"];

/// Extensions treated as karaoke video.
pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "m4v"];

/// The CDG sidecar extension.
pub const CDG_EXTENSION: &str = "cdg";
