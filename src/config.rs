use std::path::PathBuf;

use anyhow::{bail, Result};
use inquire::{Confirm, Select, Text};

use crate::cli::{Args, LayoutPreset, NamingStrategy, OpMode, TargetFs, ZipMode};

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
}

impl Config {
    pub fn resolve(args: Args) -> Result<Self> {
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
