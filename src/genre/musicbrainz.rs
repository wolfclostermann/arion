//! MusicBrainz genre + subgenre lookup.
//!
//! Two entry points:
//!
//! * `musicbrainz_genres(mbid)` — fetch genres for a known Recording ID.
//!   Queries `GET /ws/2/recording/{mbid}?inc=genres+tags&fmt=json`.
//!
//! * `musicbrainz_search(artist, title)` — text-search for a Recording ID
//!   using artist + title metadata.  No AcoustID key required.
//!   Queries `GET /ws/2/recording/?query=…&limit=5&fmt=json`.
//!
//! Genre strategy:
//!   - Primary   = MB genre with the highest community-vote count.
//!   - Subgenres = all remaining MB genres (count ≥ 1), in vote order.
//!     If none, fall back to folksonomy tags that don't repeat the primary.
//!
//! Rate limit: MusicBrainz asks for ≤ 1 req/s; callers must sleep ≥ 1 100 ms
//! between calls.

use std::time::Duration;

use serde::Deserialize;
use tracing::debug;

use super::GenreInfo;

#[derive(Debug, Deserialize)]
struct MbRecording {
    genres: Option<Vec<MbGenre>>,
    tags: Option<Vec<MbTag>>,
}

#[derive(Debug, Deserialize)]
struct MbGenre {
    name: String,
    count: u32,
}

#[derive(Debug, Deserialize)]
struct MbTag {
    name: String,
    count: u32,
}

/// Query MusicBrainz for the genre + subgenre list of a recording.
///
/// Returns `None` if the call fails or the recording has no genre data.
pub fn musicbrainz_genres(mbid: &str) -> Option<GenreInfo> {
    let url = format!(
        "https://musicbrainz.org/ws/2/recording/{}?inc=genres+tags&fmt=json",
        mbid
    );

    let rec: MbRecording = ureq::get(&url)
        .set(
            "User-Agent",
            concat!(
                "arion/",
                env!("CARGO_PKG_VERSION"),
                " ( https://github.com/arion )"
            ),
        )
        .timeout(Duration::from_secs(10))
        .call()
        .ok()?
        .into_json()
        .ok()?;

    debug!("MB genres for {mbid}: {:?}", rec.genres);

    // Sort genres by vote count, descending.
    let mut genres = rec.genres.unwrap_or_default();
    genres.sort_by(|a, b| b.count.cmp(&a.count));

    let primary = genres.first()?.name.clone();

    // Subgenres: remaining MB genres with at least one vote.
    let subgenres_from_genres: Vec<String> = genres[1..]
        .iter()
        .filter(|g| g.count >= 1)
        .map(|g| g.name.clone())
        .collect();

    let subgenres = if !subgenres_from_genres.is_empty() {
        subgenres_from_genres
    } else {
        // Fall back to folksonomy tags that are not a repeat of the primary genre.
        let primary_lower = primary.to_lowercase();
        let mut tags = rec.tags.unwrap_or_default();
        tags.sort_by(|a, b| b.count.cmp(&a.count));
        tags.into_iter()
            .filter(|t| {
                let n = t.name.to_lowercase();
                n != primary_lower
                    && !primary_lower.contains(&n)
                    && !n.contains(&primary_lower)
                    // Skip pure-BPM tags ("128", "128bpm").
                    && !n.trim_end_matches("bpm").trim().chars().all(|c| c.is_ascii_digit())
            })
            .map(|t| t.name)
            .collect()
    };

    Some(GenreInfo { genre: primary, subgenres })
}

// ── Text search ───────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct MbSearchResponse {
    recordings: Option<Vec<MbSearchRecording>>,
}

#[derive(Debug, Deserialize)]
struct MbSearchRecording {
    id: String,
    score: u32,
}

/// Search MusicBrainz for candidate Recording IDs matching an artist + title.
///
/// Returns MBIDs in preference order (highest-confidence first, deduplicated).
/// The caller should try each one with `musicbrainz_genres` until it finds
/// genre data — many MB recordings exist as multiple versions with only one
/// having community votes attached.
///
/// Does **not** require an AcoustID key.
///
/// Search strategy (tried in order, candidates accumulated):
///   1. Full title as stored in the tag.
///   2. Base title with trailing parenthetical stripped — handles remix/remaster
///      suffixes like `(Fugitive's 80's Style Remix / Remastered 2013)`.
///   3. Base title with fuzzy matching (`~`) — catches minor spelling differences.
pub fn musicbrainz_search(artist: &str, title: &str) -> Vec<String> {
    // Strip leading track-number prefix ("02. Title" → "Title").
    let title = title
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start_matches(". ")
        .trim();

    let base_title = strip_parenthetical(title);

    // Build the list of (recording_query, use_fuzzy) attempts.
    let mut attempts: Vec<(&str, bool)> = Vec::new();
    attempts.push((title, false));
    if base_title != title {
        attempts.push((&base_title, false));
        attempts.push((&base_title, true));
    } else {
        attempts.push((title, true));
    }

    let mut seen = std::collections::HashSet::new();
    let mut candidates: Vec<String> = Vec::new();

    for (rec_query, fuzzy) in attempts {
        for mbid in mb_search_once(artist, rec_query, fuzzy) {
            if seen.insert(mbid.clone()) {
                candidates.push(mbid);
            }
        }
        if !candidates.is_empty() {
            // We have results; no need to try fuzzier queries.
            break;
        }
        // Respect MB rate limit between retries.
        std::thread::sleep(Duration::from_millis(1_100));
    }

    candidates
}

/// Strip the first parenthetical (or bracketed) suffix from a title.
///
/// `"Jumping All Over The World (Fugitive's 80's Style Remix / Remastered 2013)"`
/// → `"Jumping All Over The World"`
///
/// Only strips a trailing group — mid-title parens are left alone.
fn strip_parenthetical(title: &str) -> String {
    // Find the last '(' or '[' that is preceded only by whitespace up to end.
    let trimmed = title.trim_end();
    let last_char = trimmed.chars().last();
    if !matches!(last_char, Some(')') | Some(']')) {
        return trimmed.to_owned();
    }
    let opener = if last_char == Some(')') { '(' } else { '[' };
    if let Some(pos) = trimmed.rfind(opener) {
        trimmed[..pos].trim_end().to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn mb_search_once(artist: &str, title: &str, fuzzy: bool) -> Vec<String> {
    // Escape Lucene special characters that would break the query syntax.
    let esc = |s: &str| -> String {
        let specials = r#"+-&|!(){}[]^"~*?:\/"#;
        s.chars()
            .flat_map(|c| {
                if specials.contains(c) {
                    vec!['\\', c]
                } else {
                    vec![c]
                }
            })
            .collect()
    };

    let fuzzy_suffix = if fuzzy { "~" } else { "" };
    let query = format!(
        "artist:\"{}\" AND recording:\"{}\"{}",
        esc(artist),
        esc(title),
        fuzzy_suffix,
    );

    let url = format!(
        "https://musicbrainz.org/ws/2/recording/?query={}&limit=10&fmt=json",
        urlencoded(&query),
    );

    debug!("MB text search (fuzzy={fuzzy}): {url}");

    let resp: MbSearchResponse = match ureq::get(&url)
        .set(
            "User-Agent",
            concat!(
                "arion/",
                env!("CARGO_PKG_VERSION"),
                " ( https://github.com/arion )"
            ),
        )
        .timeout(Duration::from_secs(10))
        .call()
    {
        Ok(r) => match r.into_json() {
            Ok(j) => j,
            Err(e) => { debug!("MB search JSON parse error: {e}"); return vec![]; }
        },
        Err(e) => { debug!("MB search request failed: {e}"); return vec![]; }
    };

    let recordings = match resp.recordings {
        Some(r) => r,
        None => return vec![],
    };

    debug!(
        "MB text search results: {:?}",
        recordings.iter().map(|r| (&r.id, r.score)).collect::<Vec<_>>()
    );

    recordings
        .into_iter()
        .filter(|r| r.score >= 70)
        .map(|r| r.id)
        .collect()
}

/// Minimal percent-encoding for a query string value.
fn urlencoded(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9'
            | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
