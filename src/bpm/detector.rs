use std::path::Path;

use tracing::debug;

use crate::fingerprint::decoder::decode_to_pcm;

/// Frame hop in samples (at 11,025 Hz → ~11.6 ms per frame, ~86 fps).
const HOP: usize = 128;
/// Energy window: look back this many hops when computing RMS.
const WIN_HOPS: usize = 4;

const BPM_MIN: f32 = 60.0;
const BPM_MAX: f32 = 200.0;

/// If the detected BPM is at or below this value, the half-time check runs.
const HALFTIME_DETECT_MAX: f32 = 90.0;
/// Only double the BPM if the result falls in this range.
const HALFTIME_RESULT_MIN: f32 = 110.0;
const HALFTIME_RESULT_MAX: f32 = 175.0;
/// Minimum ratio AC(half_lag) / AC(lag) required to accept the doubling.
///
/// Rationale: if the true beat is at the shorter period, it should still
/// register a meaningful autocorrelation even if the half-time component is
/// stronger.  Empirically, genuine half-time detections have ratios ≥ 0.40;
/// tracks that are legitimately slow (or have a 3:2-ratio error) tend to be
/// lower.
const HALFTIME_RATIO_MIN: f32 = 0.40;

/// Analyse an audio file and return the estimated BPM, or `None` on failure.
///
/// Algorithm:
///   1. Decode to mono i16 at 11,025 Hz (reuses the Chromaprint decoder).
///   2. Build an onset-strength envelope: half-wave-rectified RMS energy flux.
///   3. Autocorrelate the envelope over lags that correspond to [60, 200] BPM.
///   4. Pick the lag with the highest autocorrelation.
///   5. Half-time correction: if the detected BPM ≤ 90, check whether the
///      double-tempo lag has a significant autocorrelation (≥ 40% of the
///      best-lag value) and the doubled BPM falls in [110, 175].  If so,
///      the detector locked onto a kick-to-kick half-time period; use the
///      doubled BPM instead.
pub fn analyse_bpm(path: &Path) -> Option<f32> {
    let pcm = decode_to_pcm(path)
        .map_err(|e| debug!("BPM decode failed for {}: {e}", path.display()))
        .ok()?;

    if pcm.len() < HOP * 64 {
        debug!("Track too short for BPM analysis: {}", path.display());
        return None;
    }

    let onset = onset_envelope(&pcm);
    let frame_rate = 11_025.0_f32 / HOP as f32; // ≈ 86.1 fps

    let lag_min = (frame_rate * 60.0 / BPM_MAX).floor() as usize;
    let lag_max = (frame_rate * 60.0 / BPM_MIN).ceil() as usize;

    if lag_max >= onset.len() {
        return None;
    }

    let (best_lag, best_ac) = (lag_min..=lag_max)
        .filter_map(|lag| {
            let ac = autocorr(&onset, lag);
            if ac.is_finite() { Some((lag, ac)) } else { None }
        })
        .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap())?;

    let final_lag = halftime_correct(best_lag, best_ac, lag_min, &onset, frame_rate);
    let raw_bpm = frame_rate * 60.0 / final_lag as f32;
    let bpm = raw_bpm.round();

    debug!(
        "BPM analysis for {}: {bpm} (lag={final_lag}, raw={raw_bpm:.2}{})",
        path.display(),
        if final_lag != best_lag {
            format!(", corrected from lag={best_lag} / {:.1} BPM", frame_rate * 60.0 / best_lag as f32)
        } else {
            String::new()
        }
    );

    Some(bpm)
}

/// Half-time correction.
///
/// Energy-based onset detection frequently locks onto the kick-to-kick period
/// (half the true beat tempo) when the kick falls only on beats 1 and 3 of a
/// 4/4 bar — a pattern ubiquitous in house, techno, and hip-hop.
///
/// We check the two lags nearest to `lag / 2` (floor and ceil).  If the
/// better of those has autocorrelation ≥ `HALFTIME_RATIO_MIN × best_ac`, AND
/// doubling the BPM lands in the typical dance-music range, we accept the
/// correction.  The range guard [110, 175] prevents false doubles on the
/// 3:2-ratio errors (e.g. 88 → 176) that appear for some tracks.
fn halftime_correct(
    lag: usize,
    best_ac: f32,
    lag_min: usize,
    onset: &[f32],
    frame_rate: f32,
) -> usize {
    let bpm = frame_rate * 60.0 / lag as f32;
    if bpm > HALFTIME_DETECT_MAX {
        return lag; // Detected tempo is not suspiciously slow.
    }

    let double_bpm = bpm * 2.0;
    if !(HALFTIME_RESULT_MIN..=HALFTIME_RESULT_MAX).contains(&double_bpm) {
        return lag; // Doubled tempo outside the expected range.
    }

    // Check both floor and ceil of lag/2 to avoid integer-rounding artifacts.
    let candidates = [lag / 2, (lag + 1) / 2];
    let best_half = candidates
        .iter()
        .copied()
        .filter(|&h| h >= lag_min)
        .map(|h| (h, autocorr(onset, h)))
        .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap());

    if let Some((half_lag, half_ac)) = best_half {
        let ratio = if best_ac > 0.0 { half_ac / best_ac } else { 0.0 };
        debug!(
            "Half-time check: detected {bpm:.1} BPM (lag={lag}), \
             double-tempo lag={half_lag}, ratio={ratio:.3}"
        );
        if ratio >= HALFTIME_RATIO_MIN {
            return half_lag;
        }
    }

    lag
}

/// Build the onset-strength envelope from mono i16 samples.
///
/// For each hop-sized frame we compute the RMS energy averaged over a short
/// window of frames, then take the positive difference (half-wave rectify) to
/// isolate onsets.  The result is a time series with one value per hop.
fn onset_envelope(samples: &[i16]) -> Vec<f32> {
    // Compute per-hop RMS energy.
    let rms: Vec<f32> = samples
        .chunks(HOP)
        .map(|chunk| {
            let sum_sq: f64 = chunk.iter().map(|&s| {
                let f = s as f64 / i16::MAX as f64;
                f * f
            }).sum();
            (sum_sq / chunk.len() as f64).sqrt() as f32
        })
        .collect();

    if rms.len() < WIN_HOPS + 1 {
        return Vec::new();
    }

    // Smooth with a simple causal mean window, then half-wave rectify.
    let mut onset = Vec::with_capacity(rms.len());
    let mut prev_smooth = 0f32;

    for i in 0..rms.len() {
        let start = i.saturating_sub(WIN_HOPS);
        let window = &rms[start..=i];
        let smooth: f32 = window.iter().sum::<f32>() / window.len() as f32;
        let flux = (smooth - prev_smooth).max(0.0);
        onset.push(flux);
        prev_smooth = smooth;
    }

    onset
}

/// Normalised autocorrelation of `signal` at the given `lag`.
fn autocorr(signal: &[f32], lag: usize) -> f32 {
    let n = signal.len().saturating_sub(lag);
    if n == 0 {
        return 0.0;
    }
    signal[..n]
        .iter()
        .zip(&signal[lag..])
        .map(|(&a, &b)| a * b)
        .sum::<f32>()
        / n as f32
}
