use unicode_normalization::UnicodeNormalization;

use crate::cli::{NamingStrategy, TargetFs};
use crate::metadata::TrackMeta;
use crate::scan::MediaFile;

/// Build a filename stem (no extension) for a file.
///
/// With `BuildFromTags`: constructs `Artist - Title (Remixer Remix)` from tag
/// fields, carefully avoiding duplicate remix information.
/// With `Preserve`: returns the original filename stem unchanged.
pub fn build_stem(
    file: &MediaFile,
    meta: &TrackMeta,
    naming: &NamingStrategy,
    fs: &TargetFs,
) -> String {
    let raw = match naming {
        NamingStrategy::Preserve => file
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_owned(),
        NamingStrategy::BuildFromTags => build_from_tags(meta),
    };

    sanitise(&raw, fs)
}

/// Construct a filename stem from tag fields.
fn build_from_tags(meta: &TrackMeta) -> String {
    let artist = meta.artist.as_deref().unwrap_or("Unknown Artist");
    let title = meta.title.as_deref().unwrap_or("Unknown Title");

    // Check if a remixer tag exists and isn't already in the title string.
    let remix_suffix = meta.remixer.as_deref().and_then(|remixer| {
        let title_lower = title.to_lowercase();
        let remixer_lower = remixer.to_lowercase();
        // Avoid doubling up if title already says "... Remix" or contains the
        // remixer's name.
        if title_lower.contains(&remixer_lower)
            || title_lower.contains("remix")
            || title_lower.contains("edit")
            || title_lower.contains("mix")
        {
            None
        } else {
            Some(format!(" ({} Remix)", remixer))
        }
    });

    let full_title = match remix_suffix {
        Some(suffix) => format!("{}{}", title, suffix),
        None => title.to_owned(),
    };

    format!("{} - {}", artist, full_title)
}

/// Sanitise a filename component for the target filesystem.
///
/// - Normalises Unicode to NFC.
/// - Strips or replaces characters forbidden by the target filesystem.
/// - Trims leading/trailing whitespace and dots.
/// - Truncates to 240 bytes (leaving room for extensions).
pub fn sanitise(name: &str, fs: &TargetFs) -> String {
    // NFC normalisation keeps accented characters intact.
    let normalised: String = name.nfc().collect();

    let sanitised: String = normalised
        .chars()
        .map(|c| match fs {
            TargetFs::Default => sanitise_char_default(c),
            TargetFs::Fat32 => sanitise_char_fat32(c),
        })
        .collect();

    // Trim whitespace and leading dots.
    let trimmed = sanitised.trim().trim_start_matches('.');

    // Collapse multiple spaces.
    let collapsed = collapse_spaces(trimmed);

    // Truncate to 240 bytes (UTF-8 safe).
    truncate_utf8(&collapsed, 240)
}

/// Sanitise a path *component* (directory name), not a full filename.
pub fn sanitise_component(name: &str, fs: &TargetFs) -> String {
    sanitise(name, fs)
}

fn sanitise_char_default(c: char) -> char {
    match c {
        // Path separators and null byte are always forbidden.
        '/' | '\0' => '_',
        // Colon is forbidden on macOS inside filenames (it maps to '/').
        ':' => '-',
        c => c,
    }
}

fn sanitise_char_fat32(c: char) -> char {
    match c {
        '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0' => '_',
        c if (c as u32) < 32 => '_',
        c => c,
    }
}

fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for c in s.chars() {
        if c == ' ' {
            if !prev_space {
                out.push(c);
            }
            prev_space = true;
        } else {
            out.push(c);
            prev_space = false;
        }
    }
    out
}

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_remix_not_duplicated() {
        let meta = TrackMeta {
            artist: Some("Daft Punk".into()),
            title: Some("Get Lucky (Breakbot Remix)".into()),
            remixer: Some("Breakbot".into()),
            ..Default::default()
        };
        let stem = build_from_tags(&meta);
        assert_eq!(stem, "Daft Punk - Get Lucky (Breakbot Remix)");
        assert!(!stem.contains("Breakbot Remix) (Breakbot Remix)"));
    }

    #[test]
    fn test_remix_appended_when_missing_from_title() {
        let meta = TrackMeta {
            artist: Some("Daft Punk".into()),
            title: Some("Get Lucky".into()),
            remixer: Some("Breakbot".into()),
            ..Default::default()
        };
        let stem = build_from_tags(&meta);
        assert_eq!(stem, "Daft Punk - Get Lucky (Breakbot Remix)");
    }

    #[test]
    fn test_fat32_sanitise() {
        let result = sanitise("Artist: Name? / Track*", &TargetFs::Fat32);
        assert!(!result.contains(':'));
        assert!(!result.contains('?'));
        assert!(!result.contains('/'));
        assert!(!result.contains('*'));
    }
}
