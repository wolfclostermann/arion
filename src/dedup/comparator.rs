use tracing::debug;

use crate::dedup::{DedupGroup, DedupReport, EnrichedFile, MatchMethod};
use crate::fingerprint::Fingerprint;
use crate::fingerprint::chromaprint::compare as chromaprint_compare;

/// Maximum duration difference (seconds) to bother comparing two tracks.
const MAX_DURATION_DIFF_SECS: f32 = 10.0;

/// Find duplicate groups within a list of enriched files.
pub fn find_duplicates(files: Vec<EnrichedFile>, threshold: f32) -> DedupReport {
    let n = files.len();
    // Track which indices have been assigned to a group.
    let mut grouped = vec![false; n];
    let mut groups: Vec<DedupGroup> = Vec::new();

    for i in 0..n {
        if grouped[i] {
            continue;
        }

        let mut dup_indices: Vec<(usize, f32, MatchMethod)> = Vec::new();

        for j in (i + 1)..n {
            if grouped[j] {
                continue;
            }

            if let Some((score, method)) = similarity(&files[i], &files[j], threshold) {
                debug!(
                    "Duplicate found ({:.2}, {:?}): {} ≈ {}",
                    score,
                    method,
                    files[i].media.path.display(),
                    files[j].media.path.display()
                );
                dup_indices.push((j, score, method));
            }
        }

        if dup_indices.is_empty() {
            continue;
        }

        // Mark all members as grouped.
        grouped[i] = true;
        for (j, _, _) in &dup_indices {
            grouped[*j] = true;
        }

        // Collect all members, pick canonical via resolver.
        let mut members: Vec<EnrichedFile> = vec![files[i].clone()];
        let best_score = dup_indices
            .iter()
            .map(|(_, s, _)| *s)
            .fold(0.0f32, f32::max);
        let best_method = dup_indices
            .into_iter()
            .map(|(j, _, m)| {
                members.push(files[j].clone());
                m
            })
            .next()
            .unwrap_or(MatchMethod::MetadataOnly);

        let canonical_idx = super::resolver::pick_canonical(&members);
        let canonical = members.remove(canonical_idx);
        groups.push(DedupGroup {
            canonical,
            duplicates: members,
            similarity: best_score,
            match_method: best_method,
        });
    }

    let unique = files
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !grouped[*i])
        .map(|(_, f)| f)
        .collect();

    DedupReport { groups, unique }
}

/// Compute a similarity score between two files, returning `None` if they
/// are definitely not duplicates.
fn similarity(a: &EnrichedFile, b: &EnrichedFile, threshold: f32) -> Option<(f32, MatchMethod)> {
    // Quick reject: duration difference too large.
    if a.meta.duration_secs > 0.0
        && b.meta.duration_secs > 0.0
        && (a.meta.duration_secs - b.meta.duration_secs).abs() > MAX_DURATION_DIFF_SECS
    {
        return None;
    }

    match (&a.fingerprint, &b.fingerprint) {
        (Some(Fingerprint::Chromaprint(fa)), Some(Fingerprint::Chromaprint(fb))) => {
            let score = chromaprint_compare(fa, fb);
            if score >= threshold {
                Some((score, MatchMethod::Chromaprint))
            } else {
                None
            }
        }
        (Some(Fingerprint::FileHash(ha)), Some(Fingerprint::FileHash(hb))) => {
            if ha == hb {
                Some((1.0, MatchMethod::FileHash))
            } else {
                None
            }
        }
        _ => {
            // Mixed or missing fingerprints: fall back to metadata comparison.
            metadata_match(a, b)
        }
    }
}

/// Last-resort duplicate detection via metadata.
fn metadata_match(a: &EnrichedFile, b: &EnrichedFile) -> Option<(f32, MatchMethod)> {
    let title_a = a.meta.title.as_deref()?.to_lowercase();
    let title_b = b.meta.title.as_deref()?.to_lowercase();
    let artist_a = a.meta.artist.as_deref()?.to_lowercase();
    let artist_b = b.meta.artist.as_deref()?.to_lowercase();

    if title_a == title_b && artist_a == artist_b {
        let dur_diff = (a.meta.duration_secs - b.meta.duration_secs).abs();
        if dur_diff < 5.0 {
            return Some((0.95, MatchMethod::MetadataOnly));
        }
    }

    None
}
