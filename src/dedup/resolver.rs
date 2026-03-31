use crate::dedup::EnrichedFile;

/// Choose the index of the canonical (best quality) file within a group of
/// duplicates.
///
/// Priority (higher wins):
///   1. Has a CDG sidecar (karaoke completeness)
///   2. Higher bitrate proxy: larger file size relative to duration
///   3. More complete metadata (fewer None fields)
///   4. Larger raw file size
///   5. Earlier modification time (older = more likely the original)
pub fn pick_canonical(members: &[EnrichedFile]) -> usize {
    members
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            canonical_score(a)
                .partial_cmp(&canonical_score(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, _)| i)
        .unwrap_or(0)
}

fn canonical_score(f: &EnrichedFile) -> f64 {
    let mut score = 0.0f64;

    // CDG sidecar present: strongly prefer this copy for karaoke libraries.
    if f.media.cdg_sidecar.is_some() || f.media.kind == crate::scan::media_file::MediaKind::KaraokeZip {
        score += 1_000_000.0;
    }

    // Bitrate proxy: bytes per second of audio.
    if f.meta.duration_secs > 0.0 {
        score += (f.media.size_bytes as f64 / f.meta.duration_secs as f64) * 0.001;
    } else {
        score += f.media.size_bytes as f64 * 0.0001;
    }

    // Metadata completeness: count populated tag fields.
    let meta_score = [
        f.meta.title.is_some(),
        f.meta.artist.is_some(),
        f.meta.album.is_some(),
        f.meta.genre.is_some(),
        f.meta.bpm.is_some(),
        f.meta.year.is_some(),
        f.meta.remixer.is_some(),
        f.meta.track_number.is_some(),
    ]
    .iter()
    .filter(|&&b| b)
    .count();
    score += meta_score as f64 * 100.0;

    // Prefer earlier mtime (using elapsed as a tiebreaker — lower elapsed = older).
    if let Ok(elapsed) = f.media.modified.elapsed() {
        // Subtract to prefer older files (more elapsed = higher score here).
        score += (elapsed.as_secs() as f64) * 0.000_001;
    }

    score
}
