//! AcoustID + MusicBrainz reference BPM lookup.
//!
//! Flow:
//!   1. Encode a raw Chromaprint `Vec<u32>` into the compressed base64url format
//!      the AcoustID web service expects.
//!   2. POST to api.acoustid.org to get a MusicBrainz Recording ID.
//!   3. GET the recording from musicbrainz.org and look for a BPM tag.
//!
//! Rate limits (per each service's ToS):
//!   AcoustID:    3 req/s  → callers should sleep ≥ 334 ms between calls.
//!   MusicBrainz: 1 req/s  → callers should sleep ≥ 1 000 ms between calls.
//!
//! These are enforced externally in the tester (sequential loop with sleeps).

use std::time::Duration;

use serde::Deserialize;
use tracing::debug;

// ── Chromaprint fingerprint encoding ─────────────────────────────────────────

/// Encode a raw Chromaprint fingerprint (`Vec<u32>` from rusty-chromaprint
/// `preset_test2`) into the compressed base64url string the AcoustID API
/// expects.
///
/// Algorithm (from Chromaprint's `FingerprintCompressor`):
///   1. XOR-delta: xored[0] = fp[0], xored[i] = fp[i] ^ fp[i-1].
///   2. For each of the 32 bit planes:
///        Walk the XOR array.  For each position where that bit is 1, record
///        the gap from the previous such position (starting from −1 so the
///        first gap is 1-indexed).  Write each gap with the exception-aware
///        3-bit coder (repeated 0b111 groups for values ≥ 7).  End each plane
///        with a gap of 0 (decoder breaks on 0).
///   3. Prepend a 4-byte header: [version=2, size>>16, size>>8, size&0xFF].
///   4. Base64url-encode without padding.
pub fn encode_fingerprint(fp: &[u32]) -> String {
    if fp.is_empty() {
        return String::new();
    }

    // Step 1 — XOR delta.
    let mut xored = vec![0u32; fp.len()];
    xored[0] = fp[0];
    for i in 1..fp.len() {
        xored[i] = fp[i] ^ fp[i - 1];
    }

    // Step 2 — Pack bits.
    let mut w = BitWriter::default();
    for bit in 0u32..32 {
        let mut last: i64 = -1;
        for (i, &val) in xored.iter().enumerate() {
            if (val >> bit) & 1 == 1 {
                // gap = distance from last set position (−1 = "before start")
                let gap = i as i64 - last;
                w.write_exception_aware(gap as usize);
                last = i as i64;
            }
        }
        w.write_exception_aware(0); // end-of-plane sentinel
    }

    // Step 3 — Header + payload.
    let n = fp.len();
    let mut raw = vec![
        2u8, // version = algorithm(TEST2=1) + 1 = 2
        ((n >> 16) & 0xFF) as u8,
        ((n >> 8) & 0xFF) as u8,
        (n & 0xFF) as u8,
    ];
    raw.extend_from_slice(&w.finish());

    // Step 4 — Base64url (no padding).
    base64url_encode(&raw)
}

/// Bit writer with exception-aware 3-bit variable-length coder.
#[derive(Default)]
struct BitWriter {
    buf: u64,
    buf_bits: usize,
    out: Vec<u8>,
}

impl BitWriter {
    fn write_bits(&mut self, val: u64, nbits: usize) {
        self.buf |= val << self.buf_bits;
        self.buf_bits += nbits;
        while self.buf_bits >= 8 {
            self.out.push((self.buf & 0xFF) as u8);
            self.buf >>= 8;
            self.buf_bits -= 8;
        }
    }

    /// Write `val` using repeated 3-bit groups; groups of 7 (0b111) signal
    /// "add 7 and keep reading", a final group < 7 terminates.
    fn write_exception_aware(&mut self, mut val: usize) {
        const MAX: usize = 7;
        while val >= MAX {
            self.write_bits(MAX as u64, 3);
            val -= MAX;
        }
        self.write_bits(val as u64, 3);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.buf_bits > 0 {
            self.out.push((self.buf & 0xFF) as u8);
        }
        self.out
    }
}

/// Base64url encode without padding (`=`).
fn base64url_encode(data: &[u8]) -> String {
    const CHARS: &[u8] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((data.len() * 4 + 2) / 3);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(CHARS[(n >> 18) as usize] as char);
        out.push(CHARS[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(CHARS[((n >> 6) & 0x3F) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(CHARS[(n & 0x3F) as usize] as char);
        }
    }
    out
}

// ── AcoustID API ──────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct AcoustIdResponse {
    status: String,
    results: Option<Vec<AcoustIdResult>>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdResult {
    score: f32,
    recordings: Option<Vec<AcoustIdRecording>>,
}

#[derive(Debug, Deserialize)]
struct AcoustIdRecording {
    id: String,
}

/// Query AcoustID and return the MusicBrainz Recording ID of the best match,
/// or `None` if the track is not recognised.
pub fn acoustid_lookup(
    fp: &[u32],
    duration_secs: f32,
    api_key: &str,
) -> Option<String> {
    let encoded = encode_fingerprint(fp);
    let duration = duration_secs.round() as u32;

    let url = "https://api.acoustid.org/v2/lookup";
    let body = format!(
        "client={}&duration={}&fingerprint={}&meta=recordings",
        urlenc(api_key),
        duration,
        urlenc(&encoded),
    );

    let http_resp = match ureq::post(url)
        .set("Content-Type", "application/x-www-form-urlencoded")
        .set("User-Agent", concat!("arion/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(10))
        .send_string(&body)
    {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            let body = r.into_string().unwrap_or_default();
            debug!("AcoustID HTTP {code}: {body}");
            return None;
        }
        Err(e) => {
            debug!("AcoustID request failed: {e}");
            return None;
        }
    };

    let resp: AcoustIdResponse = match http_resp.into_json() {
        Ok(r) => r,
        Err(e) => {
            debug!("AcoustID JSON parse error: {e}");
            return None;
        }
    };

    if resp.status != "ok" {
        debug!("AcoustID returned status: {}", resp.status);
        return None;
    }

    // Take the highest-scoring result that has at least one recording.
    let results = resp.results?;
    results
        .into_iter()
        .filter(|r| r.score > 0.5)
        .filter_map(|r| r.recordings?.into_iter().next())
        .next()
        .map(|rec| rec.id)
}

// ── MusicBrainz API ───────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct MbRecording {
    tags: Option<Vec<MbTag>>,
}

#[derive(Debug, Deserialize)]
struct MbTag {
    count: u32,
    name: String,
}

/// Query MusicBrainz for a recording's BPM, reading it from the folksonomy
/// tags (e.g. a tag named "128" or "bpm:128").
///
/// Coverage is sparse (~10–20 % of dance music), but when present it gives
/// an independent ground-truth value.
pub fn musicbrainz_bpm(mbid: &str) -> Option<f32> {
    let url = format!(
        "https://musicbrainz.org/ws/2/recording/{}?inc=tags&fmt=json",
        mbid
    );

    let rec: MbRecording = ureq::get(&url)
        .set("User-Agent", concat!("arion/", env!("CARGO_PKG_VERSION"), " ( https://github.com/arion )"))
        .timeout(Duration::from_secs(10))
        .call()
        .ok()?
        .into_json()
        .ok()?;

    let tags = rec.tags?;

    // Look for tags that look like a BPM number: "128", "bpm:128", "128bpm".
    tags.into_iter()
        .filter_map(|t| parse_bpm_tag(&t.name).map(|bpm| (t.count, bpm)))
        .max_by_key(|(count, _)| *count) // prefer the tag with most votes
        .map(|(_, bpm)| bpm)
}

/// Parse a tag name as a BPM value, accepting formats like "128", "bpm:128",
/// "128 bpm", "128bpm".  Returns `None` for non-BPM tags.
fn parse_bpm_tag(tag: &str) -> Option<f32> {
    let s = tag.trim().to_lowercase();
    let s = s
        .strip_prefix("bpm:")
        .or_else(|| s.strip_suffix("bpm"))
        .or_else(|| s.strip_suffix(" bpm"))
        .unwrap_or(&s);
    let bpm: f32 = s.trim().parse().ok()?;
    if (60.0..=220.0).contains(&bpm) {
        Some(bpm)
    } else {
        None
    }
}

/// Minimal percent-encoding for form values (encodes `+`, `&`, `=`, space, `/`).
fn urlenc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9'
            | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
