use rusty_chromaprint::{Configuration, Fingerprinter};

use crate::fingerprint::decoder::TARGET_SAMPLE_RATE;

/// Compute a Chromaprint fingerprint from raw mono PCM samples at
/// `TARGET_SAMPLE_RATE` Hz.
pub fn fingerprint_pcm(samples: &[i16]) -> Vec<u32> {
    let config = Configuration::preset_test2();
    let mut printer = Fingerprinter::new(&config);
    printer
        .start(TARGET_SAMPLE_RATE, 1)
        .expect("Fingerprinter::start should not fail for valid sample rate");
    printer.consume(samples);
    printer.finish();
    printer.fingerprint().to_vec()
}

/// Compare two Chromaprint fingerprints and return a similarity score in
/// [0.0, 1.0].  Uses the bit-error-rate of the fingerprint hashes.
pub fn compare(a: &[u32], b: &[u32]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let len = a.len().min(b.len());
    let mut matching_bits = 0u32;
    let total_bits = (len * 32) as u32;
    for i in 0..len {
        matching_bits += (a[i] ^ b[i]).count_zeros();
    }
    matching_bits as f32 / total_bits as f32
}
