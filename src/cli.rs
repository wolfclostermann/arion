use std::path::PathBuf;

use clap::{Parser, ValueEnum};

/// Arion — deduplicate and organise a DJ or music library.
///
/// Three operation modes are available:
///
///   --symlink  Create symlinks in the output directory. Originals are never
///              touched. Use this to preview the result before committing.
///
///   --copy     Copy files to the output directory. Originals are preserved.
///
///   --move     Move files to the output directory. THIS IS DESTRUCTIVE.
///              Original files will be relocated. You will be asked to confirm.
#[derive(Debug, Parser)]
#[command(name = "arion", version, about, long_about = None)]
pub struct Args {
    /// One or more input paths (files or directories) to scan.
    /// If omitted, the interactive UI is launched.
    #[arg(value_name = "INPUT")]
    pub inputs: Vec<PathBuf>,

    /// Destination directory for organised output.
    #[arg(short, long, value_name = "DIR")]
    pub output: Option<PathBuf>,

    /// Operation mode (default: symlink).
    #[arg(long, group = "mode", default_value = "symlink")]
    pub op_mode: OpMode,

    /// Directory layout preset.
    #[arg(short, long, value_name = "LAYOUT")]
    pub layout: Option<LayoutPreset>,

    /// Filename naming strategy.
    #[arg(long, value_name = "NAMING", default_value = "build-from-tags")]
    pub naming: NamingStrategy,

    /// How to handle ZIP archives containing MP3+G karaoke pairs.
    #[arg(long, value_name = "MODE", default_value = "keep")]
    pub zip_mode: ZipMode,

    /// Target filesystem — tightens filename sanitisation rules.
    #[arg(long, value_name = "FS", default_value = "default")]
    pub fs: TargetFs,

    /// Similarity threshold for duplicate detection (0.0–1.0).
    /// 0.90 is a safe default. Lower values catch more (with more false positives);
    /// raise toward 1.0 for stricter exact-copy-only detection.
    #[arg(long, value_name = "THRESHOLD", default_value_t = 0.90)]
    pub threshold: f32,

    /// Write a JSON report to this path after completion.
    #[arg(long, value_name = "FILE")]
    pub report: Option<PathBuf>,

    /// Analyse audio to detect BPM for tracks that are missing a BPM tag.
    /// Adds a second decode pass per file; expect roughly 2× scan time.
    #[arg(long)]
    pub analyse_bpm: bool,

    /// Write computed BPM values back into each file's tags.
    /// Only takes effect when combined with --analyse-bpm.
    /// This modifies the original files in-place.
    #[arg(long)]
    pub write_tags: bool,

    /// Run BPM test mode: detect BPM on every file, compare against existing
    /// tags, and print an accuracy report.  Exits after the report — the
    /// organise phase is skipped.  Implies --analyse-bpm.
    #[arg(long)]
    pub bpm_test: bool,

    /// AcoustID API key.  Required for --lookup-genre and for --bpm-test genre
    /// enrichment.  Free keys at https://acoustid.org/login.
    #[arg(long, value_name = "KEY")]
    pub acoustid_key: Option<String>,

    /// Look up genre and subgenre via AcoustID + MusicBrainz for tracks that
    /// are missing a genre tag.  Requires --acoustid-key.  Results are cached
    /// at ~/.cache/arion/genre_cache.json to avoid repeat queries.
    #[arg(long)]
    pub lookup_genre: bool,

    /// Number of genre folder levels to create in genre-based layouts
    /// (--layout genre-bpm or playlist).
    ///
    ///   1 (default): Genre/files
    ///   2:           Genre/Subgenre/files
    ///   3:           Genre/Subgenre/SubSubgenre/files
    #[arg(long, value_name = "N", default_value_t = 1)]
    pub genre_depth: u8,

    /// Path to a Traktor `collection.nml` file.  Traktor's beat-grid BPMs are
    /// used as the primary source of truth in --bpm-test, and as the preferred
    /// BPM source (skipping audio detection) in --analyse-bpm.
    /// If omitted, arion searches ~/Documents/Native Instruments/ automatically.
    #[arg(long, value_name = "FILE")]
    pub traktor_library: Option<PathBuf>,

    /// Enable verbose logging.
    #[arg(short, long)]
    pub verbose: bool,

    /// Run in interactive wizard mode (prompts for missing options).
    #[arg(short, long)]
    pub interactive: bool,
}

#[derive(Debug, Clone, ValueEnum, PartialEq, Eq)]
pub enum OpMode {
    /// Create symlinks in output dir; originals untouched.
    Symlink,
    /// Copy files to output dir; originals preserved.
    Copy,
    /// Move files to output dir. DESTRUCTIVE — originals will be relocated.
    Move,
}

#[derive(Debug, Clone, ValueEnum, PartialEq, Eq)]
pub enum LayoutPreset {
    /// All files in one flat directory.
    Flat,
    /// Artist / Album / files
    ArtistAlbum,
    /// Album / Artist / files
    AlbumArtist,
    /// Genre / BPM-range / files  (5 BPM buckets)
    GenreBpm,
    /// Genre (playlist) / files  — flat within genre
    Playlist,
}

#[derive(Debug, Clone, ValueEnum, PartialEq, Eq)]
pub enum NamingStrategy {
    /// Build filename from tags: Artist - Title (Remixer Remix).ext
    BuildFromTags,
    /// Keep the original filename; only reorganise into directories.
    Preserve,
}

#[derive(Debug, Clone, ValueEnum, PartialEq, Eq)]
pub enum ZipMode {
    /// Keep ZIP archives intact in the output directory.
    Keep,
    /// Extract the MP3+G pair out of the ZIP into the output directory.
    Extract,
}

#[derive(Debug, Clone, ValueEnum, PartialEq, Eq)]
pub enum TargetFs {
    /// Default: APFS/HFS+/ext4 rules.
    Default,
    /// FAT32: stricter forbidden-character set (for CDJ USB drives).
    Fat32,
}

impl OpMode {
    pub fn label(&self) -> &'static str {
        match self {
            OpMode::Symlink => "symlink (dry-run)",
            OpMode::Copy => "copy",
            OpMode::Move => "MOVE (destructive)",
        }
    }
}

impl LayoutPreset {
    pub fn description(&self) -> &'static str {
        match self {
            LayoutPreset::Flat => "Flat — all files in one directory",
            LayoutPreset::ArtistAlbum => "Artist / Album / files",
            LayoutPreset::AlbumArtist => "Album / Artist / files",
            LayoutPreset::GenreBpm => "Genre / BPM-range / files (5 BPM buckets)",
            LayoutPreset::Playlist => "Playlist (Genre) / files — flat within genre",
        }
    }
}
