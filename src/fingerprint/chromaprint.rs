use rusty_chromaprint::{Configuration, Fingerprinter, match_fingerprints};

use crate::fingerprint::decoder::TARGET_SAMPLE_RATE;

/// Minimum matched duration (seconds) required to consider a segment match valid.
const MIN_MATCH_SECS: f32 = 20.0;

pub fn config() -> Configuration {
    Configuration::preset_test2()
}

/// Compute a Chromaprint fingerprint from raw mono PCM samples at
/// `TARGET_SAMPLE_RATE` Hz.
pub fn fingerprint_pcm(samples: &[i16]) -> Vec<u32> {
    let cfg = config();
    let mut printer = Fingerprinter::new(&cfg);
    printer
        .start(TARGET_SAMPLE_RATE, 1)
        .expect("Fingerprinter::start should not fail for valid sample rate");
    printer.consume(samples);
    printer.finish();
    printer.fingerprint().to_vec()
}

/// Compare two Chromaprint fingerprints using alignment-aware segment matching.
///
/// Returns a similarity score in [0.0, 1.0]:
///   1.0 = perfect match
///   0.0 = no match
///
/// The segment `score` field is a mean bit-error-rate per item (0.0–32.0).
/// We invert and normalise: similarity = 1.0 - (best_segment_score / 32.0).
///
/// A segment must cover at least `MIN_MATCH_SECS` of audio to count. This
/// prevents short accidental matches and handles tracks with intros/outros.
pub fn compare(a: &[u32], b: &[u32]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }

    let cfg = config();
    let item_secs = cfg.item_duration_in_seconds();

    let segments = match match_fingerprints(a, b, &cfg) {
        Ok(s) => s,
        Err(_) => return naive_compare(a, b),
    };

    // Take the best (lowest score = most similar) segment that is long enough.
    let best_score = segments
        .iter()
        .filter(|s| s.items_count as f32 * item_secs >= MIN_MATCH_SECS)
        .map(|s| s.score)
        .fold(f64::INFINITY, f64::min);

    if best_score.is_infinite() {
        // No segment long enough — fall back to naive if both are short tracks.
        return naive_compare(a, b);
    }

    // Convert bit-error-rate (0–32) to similarity (0–1).
    1.0 - (best_score / 32.0) as f32
}

/// Naive aligned bit-XOR comparison — used as fallback for very long
/// fingerprints (where match_fingerprints errors) or short tracks.
fn naive_compare(a: &[u32], b: &[u32]) -> f32 {
    let len = a.len().min(b.len());
    if len == 0 {
        return 0.0;
    }
    let mut matching_bits = 0u32;
    for i in 0..len {
        matching_bits += (a[i] ^ b[i]).count_zeros();
    }
    matching_bits as f32 / (len * 32) as f32
}
