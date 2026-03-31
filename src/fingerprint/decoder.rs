use std::path::Path;

use anyhow::Result;
use symphonia::core::audio::{AudioBufferRef, Signal};
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use tracing::debug;

use crate::error::FingerprintError;

/// Target sample rate expected by Chromaprint.
pub const TARGET_SAMPLE_RATE: u32 = 11_025;

/// Maximum number of seconds to decode for fingerprinting.
const MAX_DECODE_SECS: f64 = 120.0;

/// Decode an audio file to mono PCM samples at `TARGET_SAMPLE_RATE` Hz.
/// Returns up to `MAX_DECODE_SECS` seconds of samples.
pub fn decode_to_pcm(path: &Path) -> Result<Vec<i16>, FingerprintError> {
    let file = std::fs::File::open(path).map_err(|e| FingerprintError::Decode {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;

    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| FingerprintError::Decode {
            path: path.display().to_string(),
            reason: format!("probe failed: {e}"),
        })?;

    let mut format = probed.format;

    // Find the first audio track.
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL)
        .ok_or_else(|| FingerprintError::Decode {
            path: path.display().to_string(),
            reason: "no audio track found".to_string(),
        })?;

    let track_id = track.id;
    let codec_params = track.codec_params.clone();
    let source_rate = codec_params.sample_rate.unwrap_or(44_100);
    let channels = codec_params
        .channels
        .map(|c| c.count())
        .unwrap_or(2)
        .max(1) as u32;

    let mut decoder = symphonia::default::get_codecs()
        .make(&codec_params, &DecoderOptions::default())
        .map_err(|e| FingerprintError::Decode {
            path: path.display().to_string(),
            reason: format!("codec init failed: {e}"),
        })?;

    let max_samples = (MAX_DECODE_SECS * source_rate as f64) as usize * channels as usize;
    let mut raw_mono: Vec<f32> = Vec::with_capacity(max_samples / channels as usize);

    'decode: loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(symphonia::core::errors::Error::IoError(e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break 'decode;
            }
            Err(e) => {
                debug!("Packet read error for {}: {e}", path.display());
                break 'decode;
            }
        };

        if packet.track_id() != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(e) => {
                debug!("Decode error for {}: {e}", path.display());
                continue;
            }
        };

        mix_to_mono_f32(&decoded, &mut raw_mono, channels);

        if raw_mono.len() >= max_samples / channels as usize {
            break 'decode;
        }
    }

    if raw_mono.is_empty() {
        return Err(FingerprintError::Decode {
            path: path.display().to_string(),
            reason: "no samples decoded".to_string(),
        });
    }

    // Resample to TARGET_SAMPLE_RATE using linear interpolation.
    let resampled = resample_linear(&raw_mono, source_rate, TARGET_SAMPLE_RATE);

    // Convert f32 → i16.
    let pcm: Vec<i16> = resampled
        .into_iter()
        .map(|s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
        .collect();

    Ok(pcm)
}

/// Mix a Symphonia `AudioBufferRef` down to mono f32 samples, appending to
/// `out`.  Handles any number of channels by averaging.
fn mix_to_mono_f32(buf: &AudioBufferRef<'_>, out: &mut Vec<f32>, channels: u32) {
    match buf {
        AudioBufferRef::F32(b) => {
            let len = b.frames();
            for frame in 0..len {
                let mut sum = 0f32;
                for ch in 0..channels as usize {
                    sum += b.chan(ch)[frame];
                }
                out.push(sum / channels as f32);
            }
        }
        AudioBufferRef::S16(b) => {
            let len = b.frames();
            for frame in 0..len {
                let mut sum = 0f32;
                for ch in 0..channels as usize {
                    sum += b.chan(ch)[frame] as f32 / i16::MAX as f32;
                }
                out.push(sum / channels as f32);
            }
        }
        AudioBufferRef::S32(b) => {
            let len = b.frames();
            for frame in 0..len {
                let mut sum = 0f32;
                for ch in 0..channels as usize {
                    sum += b.chan(ch)[frame] as f32 / i32::MAX as f32;
                }
                out.push(sum / channels as f32);
            }
        }
        AudioBufferRef::U8(b) => {
            let len = b.frames();
            for frame in 0..len {
                let mut sum = 0f32;
                for ch in 0..channels as usize {
                    sum += (b.chan(ch)[frame] as f32 - 128.0) / 128.0;
                }
                out.push(sum / channels as f32);
            }
        }
        // Other bit depths: convert via f64 for accuracy.
        AudioBufferRef::S24(b) => {
            let len = b.frames();
            for frame in 0..len {
                let mut sum = 0f32;
                for ch in 0..channels as usize {
                    sum += b.chan(ch)[frame].0 as f32 / 8_388_607.0;
                }
                out.push(sum / channels as f32);
            }
        }
        _ => {
            // Unsupported sample format — skip silently; the buffer stays
            // empty for this packet and we'll hit TooShort downstream.
        }
    }
}

/// Linear resampling from `from_rate` Hz to `to_rate` Hz.
fn resample_linear(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate {
        return samples.to_vec();
    }
    let ratio = from_rate as f64 / to_rate as f64;
    let out_len = ((samples.len() as f64) / ratio).ceil() as usize;
    let mut out = Vec::with_capacity(out_len);

    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos as usize;
        let frac = (pos - idx as f64) as f32;
        let s0 = samples.get(idx).copied().unwrap_or(0.0);
        let s1 = samples.get(idx + 1).copied().unwrap_or(0.0);
        out.push(s0 + frac * (s1 - s0));
    }

    out
}
