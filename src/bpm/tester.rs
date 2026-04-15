//! BPM test mode: detect BPM on every file and compare against ground truth.
//!
//! Ground-truth priority (highest → lowest):
//!   1. Traktor library BPM  — beat-grid precision, most authoritative.
//!   2. File tag BPM         — user-assigned or importer value.
//!   3. AcoustID → MusicBrainz — optional, sparse external reference.

use std::collections::HashMap;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use rayon::prelude::*;

use crate::bpm::acoustid::{acoustid_lookup, musicbrainz_bpm};
use crate::bpm::detector::analyse_bpm;
use crate::dedup::EnrichedFile;
use crate::fingerprint::Fingerprint;

// ── Data types ────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub struct TestEntry {
    pub path: PathBuf,
    /// BPM from the Traktor collection (highest authority).
    pub traktor_bpm: Option<f32>,
    /// BPM stored in the file's own tags.
    pub tag_bpm: Option<f32>,
    /// BPM detected by our algorithm.
    pub detected_bpm: Option<f32>,
    /// BPM from AcoustID → MusicBrainz (last-resort external reference).
    pub reference_bpm: Option<f32>,
}

impl TestEntry {
    /// Best available ground truth: Traktor > tag > AcoustID.
    pub fn truth(&self) -> Option<f32> {
        self.traktor_bpm.or(self.tag_bpm).or(self.reference_bpm)
    }

    /// Which source provided the ground truth.
    pub fn truth_source(&self) -> &'static str {
        if self.traktor_bpm.is_some() {
            "traktor"
        } else if self.tag_bpm.is_some() {
            "tag"
        } else if self.reference_bpm.is_some() {
            "acoustid"
        } else {
            "-"
        }
    }

    /// Absolute error between detected and the best available ground truth.
    pub fn error(&self) -> Option<f32> {
        Some((self.detected_bpm? - self.truth()?).abs())
    }
}

// ── Main entry point ──────────────────────────────────────────────────────────

/// Run BPM detection on every audio file, compare results against ground
/// truth (Traktor → tag → AcoustID), and return one entry per file.
///
/// `traktor_bpms`: map from absolute path to Traktor's analysed BPM.  May be
/// empty if `--traktor-library` was not supplied.
pub fn run_bpm_test(
    enriched: &[EnrichedFile],
    traktor_bpms: &HashMap<PathBuf, f32>,
    acoustid_key: Option<&str>,
) -> Vec<TestEntry> {
    // Phase A — detect BPM in parallel for all audio files (forces re-detection
    // even for files that already have a BPM tag, so we can measure accuracy).
    eprintln!(
        "Detecting BPM for {} file(s) (re-decodes all audio)…",
        enriched.len()
    );

    let mut entries: Vec<TestEntry> = enriched
        .par_iter()
        .map(|ef| {
            let detected = analyse_bpm(&ef.media.path);
            TestEntry {
                path: ef.media.path.clone(),
                traktor_bpm: traktor_bpms.get(&ef.media.path).copied(),
                tag_bpm: ef.meta.bpm,
                detected_bpm: detected,
                reference_bpm: None,
            }
        })
        .collect();

    // Phase B — AcoustID + MusicBrainz lookups (sequential, rate-limited).
    // Only for files that have neither a Traktor BPM nor a file-tag BPM, so
    // we don't burn API quota on things we already have ground truth for.
    if let Some(key) = acoustid_key {
        let needs_reference: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.traktor_bpm.is_none() && e.tag_bpm.is_none())
            .map(|(i, _)| i)
            .collect();

        if !needs_reference.is_empty() {
            eprintln!(
                "Looking up {} file(s) via AcoustID (no Traktor/tag BPM)…",
                needs_reference.len()
            );
        }

        for idx in needs_reference {
            let ef = &enriched[idx];
            let fp_raw = match &ef.fingerprint {
                Some(Fingerprint::Chromaprint(v)) => v,
                _ => continue,
            };

            thread::sleep(Duration::from_millis(334)); // ≤ 3 req/s
            let mbid = match acoustid_lookup(fp_raw, ef.meta.duration_secs, key) {
                Some(id) => id,
                None => continue,
            };

            thread::sleep(Duration::from_millis(1_000)); // ≤ 1 req/s
            if let Some(bpm) = musicbrainz_bpm(&mbid) {
                entries[idx].reference_bpm = Some(bpm);
            }
        }
    }

    entries
}

// ── Report ────────────────────────────────────────────────────────────────────

pub fn print_report(entries: &[TestEntry]) {
    let comparable: Vec<&TestEntry> =
        entries.iter().filter(|e| e.truth().is_some()).collect();
    let no_truth = entries.len() - comparable.len();

    // ── Per-file table ───────────────────────────────────────────────────────
    if !comparable.is_empty() {
        eprintln!(
            "\n{:<55}  {:>9}  {:>8}  {:>6}  {}",
            "File", "Truth BPM", "Detected", "Error", "Source"
        );
        eprintln!("{}", "-".repeat(97));

        for e in &comparable {
            let filename = e.path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
            let truth_str = fmt_bpm_precise(e.truth());
            let det_str = fmt_bpm(e.detected_bpm);
            let err_str = match e.error() {
                Some(err) => {
                    let signed = if e.detected_bpm.unwrap_or(0.0) >= e.truth().unwrap_or(0.0) {
                        err
                    } else {
                        -err
                    };
                    format!("{:+.1}", signed)
                }
                None => "N/A".to_owned(),
            };

            eprintln!(
                "{:<55}  {:>9}  {:>8}  {:>6}  {}",
                truncate(filename, 55),
                truth_str,
                det_str,
                err_str,
                e.truth_source(),
            );
        }
    }

    // ── Summary statistics ───────────────────────────────────────────────────
    let errors: Vec<f32> = comparable.iter().filter_map(|e| e.error()).collect();

    let traktor_count = entries.iter().filter(|e| e.traktor_bpm.is_some()).count();
    let tag_only_count = entries
        .iter()
        .filter(|e| e.traktor_bpm.is_none() && e.tag_bpm.is_some())
        .count();
    let acoustid_count = entries.iter().filter(|e| e.reference_bpm.is_some()).count();
    let detected_count = entries.iter().filter(|e| e.detected_bpm.is_some()).count();

    eprintln!("\n{}", "=".repeat(60));
    eprintln!("BPM Test Summary");
    eprintln!("{}", "=".repeat(60));
    eprintln!("  Files scanned           : {}", entries.len());
    eprintln!("  Ground truth breakdown:");
    if traktor_count > 0 {
        eprintln!("    Traktor library       : {}", traktor_count);
    }
    if tag_only_count > 0 {
        eprintln!("    File tags (no Traktor): {}", tag_only_count);
    }
    if acoustid_count > 0 {
        eprintln!("    AcoustID / MusicBrainz: {}", acoustid_count);
    }
    eprintln!("    No reference          : {}", no_truth);
    eprintln!(
        "  Detection rate          : {}/{} ({:.1}%)",
        detected_count,
        entries.len(),
        pct(detected_count, entries.len()),
    );

    if errors.is_empty() {
        eprintln!("\n  (no comparable pairs — cannot compute accuracy)");
        return;
    }

    let n = errors.len() as f32;
    let mae = errors.iter().sum::<f32>() / n;
    let rmse = (errors.iter().map(|e| e * e).sum::<f32>() / n).sqrt();

    let exact   = errors.iter().filter(|&&e| e < 0.5).count();
    let within1 = errors.iter().filter(|&&e| e <= 1.0).count();
    let within2 = errors.iter().filter(|&&e| e <= 2.0).count();
    let within5 = errors.iter().filter(|&&e| e <= 5.0).count();

    // Double/half-time errors: detected is ~2× or ~0.5× the truth.
    let double_time = comparable
        .iter()
        .filter(|e| {
            if let (Some(truth), Some(det)) = (e.truth(), e.detected_bpm) {
                (det - truth * 2.0).abs() < 2.0 || (det * 2.0 - truth).abs() < 2.0
            } else {
                false
            }
        })
        .count();

    eprintln!("\n  Accuracy vs ground truth ({} comparable files):", comparable.len());
    eprintln!("    Exact match  (< 0.5)  : {:>5} ({:.1}%)", exact,   pct(exact,   comparable.len()));
    eprintln!("    Within ±1 BPM         : {:>5} ({:.1}%)", within1, pct(within1, comparable.len()));
    eprintln!("    Within ±2 BPM         : {:>5} ({:.1}%)", within2, pct(within2, comparable.len()));
    eprintln!("    Within ±5 BPM         : {:>5} ({:.1}%)", within5, pct(within5, comparable.len()));
    eprintln!("    Double/half-time off  : {:>5} ({:.1}%)", double_time, pct(double_time, comparable.len()));
    eprintln!("    Mean absolute error   : {:.2} BPM", mae);
    eprintln!("    RMSE                  : {:.2} BPM", rmse);

    // Top outliers.
    let mut outliers: Vec<(&TestEntry, f32)> = comparable
        .iter()
        .filter_map(|e| e.error().map(|err| (*e, err)))
        .collect();
    outliers.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

    if !outliers.is_empty() {
        eprintln!("\n  Largest errors (top 10):");
        for (e, err) in outliers.iter().take(10) {
            let filename = e.path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
            eprintln!(
                "    {:>6.1} BPM  truth={:<8}  det={:<6}  [{}]  {}",
                err,
                fmt_bpm_precise(e.truth()),
                fmt_bpm(e.detected_bpm),
                e.truth_source(),
                truncate(filename, 46),
            );
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Format a BPM as a rounded integer string (our detector resolution).
fn fmt_bpm(v: Option<f32>) -> String {
    match v {
        Some(b) => format!("{:.0}", b),
        None => "-".to_owned(),
    }
}

/// Format a BPM preserving up to 3 decimal places (for Traktor's grid values).
fn fmt_bpm_precise(v: Option<f32>) -> String {
    match v {
        Some(b) => {
            if (b - b.round()).abs() < 0.0005 {
                format!("{:.0}", b)
            } else {
                format!("{:.3}", b)
            }
        }
        None => "-".to_owned(),
    }
}

fn pct(n: usize, total: usize) -> f32 {
    if total == 0 { 0.0 } else { n as f32 / total as f32 * 100.0 }
}

fn truncate(s: &str, max: usize) -> &str {
    if s.len() <= max { s } else { &s[..max] }
}
