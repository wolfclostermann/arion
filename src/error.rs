use thiserror::Error;

#[derive(Debug, Error)]
pub enum ScanError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("ZIP error at {path}: {source}")]
    Zip {
        path: String,
        #[source]
        source: zip::result::ZipError,
    },
}

#[derive(Debug, Error)]
pub enum MetadataError {
    #[error("Failed to read tags from {path}: {source}")]
    Lofty {
        path: String,
        #[source]
        source: lofty::error::LoftyError,
    },
}

#[derive(Debug, Error)]
pub enum FingerprintError {
    #[error("Failed to decode audio from {path}: {reason}")]
    Decode { path: String, reason: String },
    #[error("Track too short to fingerprint: {path} ({duration_secs:.1}s)")]
    TooShort { path: String, duration_secs: f32 },
}

#[derive(Debug, Error)]
pub enum OutputError {
    #[error("Failed to create symlink {src} -> {dst}: {source}")]
    Symlink {
        src: String,
        dst: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Failed to copy {src} -> {dst}: {source}")]
    Copy {
        src: String,
        dst: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Failed to move {src} -> {dst}: {source}")]
    Move {
        src: String,
        dst: String,
        #[source]
        source: std::io::Error,
    },
    #[error("Failed to create directory {path}: {source}")]
    MkDir {
        path: String,
        #[source]
        source: std::io::Error,
    },
}
