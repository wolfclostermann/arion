//! MusicBrainz genre + subgenre lookup.
//!
//! Queries `GET /ws/2/recording/{mbid}?inc=genres+tags&fmt=json`.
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
