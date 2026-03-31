use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::dedup::{DedupReport, MatchMethod};

/// Summary of the execution phase.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ExecutionReport {
    pub succeeded: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

/// Confidence band for a duplicate match.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    /// score ≥ 0.95 — almost certainly the same recording.
    High,
    /// score 0.85–0.95 — very likely the same song, possibly different mix or version.
    Medium,
    /// score < 0.85 — possible duplicate; verify manually before acting.
    Low,
}

/// One duplicate group in the JSON report.
#[derive(Debug, Serialize, Deserialize)]
pub struct DuplicateGroupEntry {
    /// The file that will be kept (canonical copy).
    pub kept: String,
    /// Display label for the canonical: "Artist - Title" where available.
    pub kept_label: String,
    /// Files identified as duplicates of `kept`.
    pub duplicates: Vec<String>,
    pub similarity: f32,
    pub confidence: Confidence,
    pub method: MatchMethod,
}

/// A file that is missing one or more key metadata fields.
#[derive(Debug, Serialize, Deserialize)]
pub struct NeedsReviewEntry {
    pub path: String,
    /// Which fields are absent or fell back to "Unknown …".
    pub missing: Vec<String>,
}

/// The full run report written to JSON (if --report is set).
#[derive(Debug, Serialize, Deserialize)]
pub struct RunReport {
    // ── Summary counts ──────────────────────────────────────────────────────
    pub files_scanned: usize,
    pub duplicate_groups: usize,
    pub duplicates_found: usize,
    pub unique_files: usize,
    pub operations_succeeded: usize,
    pub operations_skipped: usize,
    pub errors: Vec<String>,

    // ── Detail lists ────────────────────────────────────────────────────────
    /// Every duplicate group with canonical path and duplicate paths.
    pub duplicates: Vec<DuplicateGroupEntry>,
    /// Files with missing artist, title, album, BPM, or genre tags.
    pub needs_review: Vec<NeedsReviewEntry>,
}

impl RunReport {
    pub fn build(
        files_scanned: usize,
        dedup: &DedupReport,
        exec: &ExecutionReport,
    ) -> Self {
        let duplicates = dedup
            .groups
            .iter()
            .map(|g| {
                let label = match (&g.canonical.meta.artist, &g.canonical.meta.title) {
                    (Some(a), Some(t)) => format!("{} - {}", a, t),
                    (Some(a), None) => a.clone(),
                    (None, Some(t)) => t.clone(),
                    (None, None) => g
                        .canonical
                        .media
                        .path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("?")
                        .to_owned(),
                };
                let confidence = if g.similarity >= 0.95 {
                    Confidence::High
                } else if g.similarity >= 0.85 {
                    Confidence::Medium
                } else {
                    Confidence::Low
                };
                DuplicateGroupEntry {
                    kept: g.canonical.media.path.display().to_string(),
                    kept_label: label,
                    duplicates: g
                        .duplicates
                        .iter()
                        .map(|d| d.media.path.display().to_string())
                        .collect(),
                    similarity: g.similarity,
                    confidence,
                    method: g.match_method.clone(),
                }
            })
            .collect();

        // Collect all files (canonical copies + uniques) and flag missing tags.
        let all_files = dedup
            .groups
            .iter()
            .map(|g| &g.canonical)
            .chain(dedup.unique.iter());

        let needs_review: Vec<NeedsReviewEntry> = all_files
            .filter_map(|f| {
                let mut missing = Vec::new();
                if f.meta.artist.is_none() {
                    missing.push("artist".to_owned());
                }
                if f.meta.title.is_none() {
                    missing.push("title".to_owned());
                }
                if f.meta.album.is_none() {
                    missing.push("album".to_owned());
                }
                if f.meta.genre.is_none() {
                    missing.push("genre".to_owned());
                }
                if f.meta.bpm.is_none() {
                    missing.push("bpm".to_owned());
                }
                if missing.is_empty() {
                    None
                } else {
                    Some(NeedsReviewEntry {
                        path: f.media.path.display().to_string(),
                        missing,
                    })
                }
            })
            .collect();

        RunReport {
            files_scanned,
            duplicate_groups: dedup.groups.len(),
            duplicates_found: dedup.total_duplicates(),
            unique_files: dedup.unique.len(),
            operations_succeeded: exec.succeeded,
            operations_skipped: exec.skipped,
            errors: exec.errors.clone(),
            duplicates,
            needs_review,
        }
    }

    pub fn print_summary(&self) {
        let high = self.duplicates.iter().filter(|d| matches!(d.confidence, Confidence::High)).count();
        let medium = self.duplicates.iter().filter(|d| matches!(d.confidence, Confidence::Medium)).count();
        let low = self.duplicates.iter().filter(|d| matches!(d.confidence, Confidence::Low)).count();

        println!("\n── Arion Summary ──────────────────────────────");
        println!("  Files scanned:       {}", self.files_scanned);
        println!("  Duplicate groups:    {}  (high: {}  medium: {}  low: {})", self.duplicate_groups, high, medium, low);
        println!("  Duplicates found:    {}", self.duplicates_found);
        println!("  Unique files:        {}", self.unique_files);
        println!("  Operations done:     {}", self.operations_succeeded);
        println!("  Duplicates skipped:  {}", self.operations_skipped);
        println!("  Needs review:        {}", self.needs_review.len());
        if !self.errors.is_empty() {
            println!("  Errors ({}):", self.errors.len());
            for e in &self.errors {
                println!("    ✗ {}", e);
            }
        }
        println!("────────────────────────────────────────────────\n");
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }
}
