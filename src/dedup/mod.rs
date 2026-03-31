pub mod comparator;
pub mod resolver;

use serde::{Deserialize, Serialize};

use crate::fingerprint::Fingerprint;
use crate::metadata::TrackMeta;
use crate::scan::MediaFile;

/// A media file enriched with metadata and a fingerprint.
#[derive(Debug, Clone)]
pub struct EnrichedFile {
    pub media: MediaFile,
    pub meta: TrackMeta,
    pub fingerprint: Option<Fingerprint>,
}

/// How duplicates were identified.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MatchMethod {
    /// Chromaprint acoustic similarity above threshold.
    Chromaprint,
    /// Identical file hash (exact byte duplicate).
    FileHash,
    /// Same artist + title + duration within tolerance (last resort).
    MetadataOnly,
}

/// A group of files that are considered duplicates of each other.
#[derive(Debug)]
pub struct DedupGroup {
    /// The file selected as the authoritative copy to keep.
    pub canonical: EnrichedFile,
    /// Files that duplicate the canonical and should be skipped/removed.
    pub duplicates: Vec<EnrichedFile>,
    /// Similarity score of the closest duplicate match (0.0–1.0).
    pub similarity: f32,
    pub match_method: MatchMethod,
}

/// Output of the deduplication phase.
#[derive(Debug)]
pub struct DedupReport {
    /// Groups of duplicate files.
    pub groups: Vec<DedupGroup>,
    /// Files that are unique (no duplicate found).
    pub unique: Vec<EnrichedFile>,
}

impl DedupReport {
    pub fn total_duplicates(&self) -> usize {
        self.groups.iter().map(|g| g.duplicates.len()).sum()
    }
}
