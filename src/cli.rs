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
    #[arg(required = true, value_name = "INPUT")]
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
    /// Uses Chromaprint segment matching: 0.65 catches different encodes/rips
    /// of the same master; raise toward 1.0 for stricter exact-copy detection.
    #[arg(long, value_name = "THRESHOLD", default_value_t = 0.65)]
    pub threshold: f32,

    /// Write a JSON report to this path after completion.
    #[arg(long, value_name = "FILE")]
    pub report: Option<PathBuf>,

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
