use std::path::PathBuf;

use anyhow::{bail, Result};
use inquire::{Confirm, Select, Text};
use serde::Deserialize;

use crate::cli::{Args, LayoutPreset, NamingStrategy, OpMode, TargetFs, ZipMode};

/// Optional persistent settings read from `~/.config/arion/config.toml`.
///
/// All fields are optional — the file need not exist, and missing keys are
/// simply left as `None`.  CLI flags always take precedence.
#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    acoustid_key: Option<String>,
}

impl FileConfig {
    fn load() -> Self {
        let Some(mut path) = dirs_next() else { return Self::default() };
        path.push("arion");
        path.push("config.toml");
        let Ok(text) = std::fs::read_to_string(&path) else { return Self::default() };
        toml::from_str(&text).unwrap_or_default()
    }
}

/// Returns `~/.config` on all platforms, or `None` if it can't be determined.
fn dirs_next() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                let mut p = PathBuf::from(h);
                p.push(".config");
                p
            })
        })
}

/// Fully-resolved runtime configuration, assembled from CLI args and (if
/// --interactive) from interactive prompts.
#[derive(Debug)]
pub struct Config {
    pub inputs: Vec<PathBuf>,
    pub output: PathBuf,
    pub op_mode: OpMode,
    pub layout: LayoutPreset,
    pub naming: NamingStrategy,
    pub zip_mode: ZipMode,
    pub fs: TargetFs,
    pub threshold: f32,
    pub report: Option<PathBuf>,
    pub verbose: bool,
    pub analyse_bpm: bool,
    pub write_tags: bool,
    pub bpm_test: bool,
    pub acoustid_key: Option<String>,
    /// Look up genre + subgenre via AcoustID → MusicBrainz.
    pub lookup_genre: bool,
    /// Number of folder levels for genre-based layouts (1 = genre only, 2 = genre/subgenre, …).
    pub genre_depth: u8,
    /// Resolved path to a Traktor collection.nml (explicit or auto-detected).
    pub traktor_library: Option<PathBuf>,
    /// When true, stop after tag enrichment (BPM / genre) and skip dedup + organise.
    /// Used by the interactive UI for standalone tag-enrichment runs.
    pub skip_organise: bool,
}

impl Config {
    pub fn resolve(args: Args) -> Result<Self> {
        let file_cfg = FileConfig::load();

        // CLI flag takes precedence; fall back to config file value.
        let acoustid_key = args.acoustid_key.or(file_cfg.acoustid_key);

        let interactive = args.interactive || args.output.is_none() || args.layout.is_none();

        let output = match args.output {
            Some(p) => p,
            None => {
                if interactive {
                    let raw = Text::new("Output directory:")
                        .prompt()?;
                    PathBuf::from(raw)
                } else {
                    bail!("--output is required (or run with --interactive)");
                }
            }
        };

        let layout = match args.layout {
            Some(l) => l,
            None => {
                if interactive {
                    prompt_layout()?
                } else {
                    bail!("--layout is required (or run with --interactive)");
                }
            }
        };

        let op_mode = if interactive && args.op_mode == OpMode::Symlink {
            // Only re-prompt if the user hasn't explicitly set a mode.
            // (default_value means it always has *some* value, so we check
            // whether the user typed it explicitly via a flag elsewhere;
            // for simplicity we always offer the prompt in interactive mode.)
            prompt_op_mode()?
        } else {
            args.op_mode
        };

        // Destructive mode: mandatory confirmation.
        if op_mode == OpMode::Move {
            let confirmed = Confirm::new(
                "⚠️  DANGER: Move mode will relocate your original files. \
                 This cannot be undone. Are you sure?",
            )
            .with_default(false)
            .prompt()?;
            if !confirmed {
                bail!("Move mode cancelled by user.");
            }
        }

        Ok(Config {
            inputs: args.inputs,
            output,
            op_mode,
            layout,
            naming: args.naming,
            zip_mode: args.zip_mode,
            fs: args.fs,
            threshold: args.threshold.clamp(0.0, 1.0),
            report: args.report,
            verbose: args.verbose,
            analyse_bpm: args.analyse_bpm || args.bpm_test,
            write_tags: args.write_tags,
            bpm_test: args.bpm_test,
            acoustid_key,
            lookup_genre: args.lookup_genre,
            genre_depth: args.genre_depth.max(1),
            traktor_library: args.traktor_library,
            skip_organise: false,
        })
    }
}

fn prompt_layout() -> Result<LayoutPreset> {
    let choices = vec![
        LayoutPreset::Flat,
        LayoutPreset::ArtistAlbum,
        LayoutPreset::AlbumArtist,
        LayoutPreset::GenreBpm,
        LayoutPreset::Playlist,
    ];
    let labels: Vec<&str> = choices.iter().map(|l| l.description()).collect();
    let idx = Select::new("Directory layout:", labels.clone())
        .prompt()
        .map(|selected| labels.iter().position(|&l| l == selected).unwrap())?;
    Ok(choices[idx].clone())
}

fn prompt_op_mode() -> Result<OpMode> {
    let choices = vec![
        ("symlink (dry-run) — create symlinks, originals untouched", OpMode::Symlink),
        ("copy — copy files, originals preserved", OpMode::Copy),
        ("MOVE — relocate originals [DESTRUCTIVE]", OpMode::Move),
    ];
    let labels: Vec<&str> = choices.iter().map(|(l, _)| *l).collect();
    let idx = Select::new("Operation mode:", labels.clone())
        .prompt()
        .map(|selected| labels.iter().position(|&l| l == selected).unwrap())?;
    Ok(choices[idx].1.clone())
}
