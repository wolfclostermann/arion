//! Traktor Pro `collection.nml` parser.
//!
//! Streams the XML and extracts `(absolute_path, bpm)` pairs from every
//! `<ENTRY>` that has both a `<LOCATION>` and a `<TEMPO BPM="...">` element.
//!
//! # Path reconstruction
//!
//! Traktor encodes paths as:
//!   `VOLUME="Macintosh HD"  DIR="/:Users/:wolf/:Music/:"  FILE="track.mp3"`
//!
//! The DIR segments are separated by `/:`.  For `VOLUME="Macintosh HD"` (or
//! any name that equals the current boot volume) the path root is `/`.
//! For any other volume we assume `/Volumes/<VOLUME>`.  External drives not
//! currently mounted will simply produce no matches in the lookup map.

use std::collections::HashMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use anyhow::Result;
use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::debug;

// ── Public API ────────────────────────────────────────────────────────────────

/// Parse a Traktor `collection.nml` file.
///
/// Returns a map from the absolute audio file path to Traktor's analysed BPM.
/// Entries without a `<TEMPO>` element (i.e. never analysed by Traktor) are
/// omitted.
pub fn load_traktor_library(nml_path: &Path) -> Result<HashMap<PathBuf, f32>> {
    let file = std::fs::File::open(nml_path)?;
    let mut xml = Reader::from_reader(BufReader::new(file));
    xml.config_mut().trim_text(true);

    let mut map = HashMap::new();
    let mut buf = Vec::new();

    // Per-entry state, reset on each <ENTRY>.
    let mut in_entry = false;
    let mut current_path: Option<PathBuf> = None;
    let mut current_bpm: Option<f32> = None;

    loop {
        match xml.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.name().as_ref() {
                b"ENTRY" => {
                    in_entry = true;
                    current_path = None;
                    current_bpm = None;
                }
                b"LOCATION" if in_entry => {
                    if let Some(path) = extract_location(e) {
                        current_path = Some(path);
                    }
                }
                b"TEMPO" if in_entry => {
                    current_bpm = extract_tempo(e);
                }
                _ => {}
            },

            // The NML uses explicit closing tags (e.g. <TEMPO ...></TEMPO>) but
            // handle self-closing variants just in case.
            Ok(Event::Empty(ref e)) => match e.name().as_ref() {
                b"LOCATION" if in_entry => {
                    if let Some(path) = extract_location(e) {
                        current_path = Some(path);
                    }
                }
                b"TEMPO" if in_entry => {
                    current_bpm = extract_tempo(e);
                }
                _ => {}
            },

            Ok(Event::End(ref e)) => {
                if e.name().as_ref() == b"ENTRY" && in_entry {
                    if let (Some(path), Some(bpm)) =
                        (current_path.take(), current_bpm.take())
                    {
                        debug!("Traktor: {} → {:.3} BPM", path.display(), bpm);
                        map.insert(path, bpm);
                    }
                    in_entry = false;
                }
            }

            Ok(Event::Eof) => break,

            Err(e) => {
                return Err(anyhow::anyhow!(
                    "XML parse error in {}: {e}",
                    nml_path.display()
                ))
            }

            _ => {}
        }
        buf.clear();
    }

    Ok(map)
}

/// Try to find a Traktor `collection.nml` automatically.
///
/// Searches `$HOME/Documents/Native Instruments/` for any `collection.nml`
/// file up to two directories deep and returns the most recently modified one.
pub fn find_traktor_library() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let ni_dir = PathBuf::from(home)
        .join("Documents")
        .join("Native Instruments");

    if !ni_dir.exists() {
        return None;
    }

    // Depth-2 search: NI/<Traktor version>/collection.nml
    let mut best: Option<(PathBuf, std::time::SystemTime)> = None;
    if let Ok(entries) = std::fs::read_dir(&ni_dir) {
        for entry in entries.flatten() {
            let candidate = entry.path().join("collection.nml");
            if candidate.exists() {
                if let Ok(meta) = candidate.metadata() {
                    let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                    let is_newer = best
                        .as_ref()
                        .map(|(_, t)| mtime > *t)
                        .unwrap_or(true);
                    if is_newer {
                        best = Some((candidate, mtime));
                    }
                }
            }
        }
    }

    best.map(|(path, _)| path)
}

// ── Internal helpers ──────────────────────────────────────────────────────────

/// Extract the absolute path from a `<LOCATION>` start or empty element.
fn extract_location<'a>(e: &quick_xml::events::BytesStart<'a>) -> Option<PathBuf> {
    let mut volume = String::new();
    let mut dir = String::new();
    let mut file = String::new();

    for attr in e.attributes().flatten() {
        match attr.key.as_ref() {
            b"VOLUME" => volume = attr.unescape_value().ok()?.into_owned(),
            b"DIR" => dir = attr.unescape_value().ok()?.into_owned(),
            b"FILE" => file = attr.unescape_value().ok()?.into_owned(),
            _ => {}
        }
    }

    if file.is_empty() {
        return None;
    }

    Some(reconstruct_path(&volume, &dir, &file))
}

/// Extract the BPM from a `<TEMPO>` element.  Returns `None` if the BPM
/// attribute is absent or non-positive (unanalysed tracks sometimes have
/// `BPM="0.000000"`).
fn extract_tempo<'a>(e: &quick_xml::events::BytesStart<'a>) -> Option<f32> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref() == b"BPM" {
            let val = attr.unescape_value().ok()?;
            let bpm: f32 = val.parse().ok()?;
            if bpm > 0.0 {
                return Some(bpm);
            }
        }
    }
    None
}

/// Convert Traktor's VOLUME + DIR + FILE to an absolute `PathBuf`.
///
/// DIR uses `/:` as a path-separator prefix: `"/:Users/:wolf/:Music/:"`
/// splits into `["", "Users", "wolf", "Music", ""]` which we filter to
/// `["Users", "wolf", "Music"]` and join under the appropriate root.
fn reconstruct_path(volume: &str, dir: &str, file: &str) -> PathBuf {
    // Determine the volume root.
    let root: PathBuf = if volume.is_empty() || volume == "Macintosh HD" {
        PathBuf::from("/")
    } else {
        // External drive — assume it's mounted under /Volumes.
        PathBuf::from("/Volumes").join(volume)
    };

    // Parse the DIR segments.
    let mut path = root;
    for segment in dir.split("/:").filter(|s| !s.is_empty()) {
        path.push(segment);
    }
    path.push(file);
    path
}
