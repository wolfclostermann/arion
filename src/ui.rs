//! Interactive menu-driven UI for Arion.
//!
//! Launched automatically when arion is run with no arguments.
//! Uses inquire (Select / Text / Confirm) for all prompts — the same
//! dependency already used by the interactive wizard in config.rs.

use std::path::PathBuf;

use anyhow::Result;
use inquire::{Confirm, Select, Text};

use crate::cli::{LayoutPreset, NamingStrategy, OpMode, TargetFs, ZipMode};
use crate::config::Config;

// ── State ─────────────────────────────────────────────────────────────────────

/// All configurable settings, held in memory across menu visits.
struct UiState {
    inputs: Vec<PathBuf>,
    output: Option<PathBuf>,
    layout: LayoutPreset,
    op_mode: OpMode,
    naming: NamingStrategy,
    fs: TargetFs,
    threshold: f32,
    analyse_bpm: bool,
    lookup_genre: bool,
    write_tags: bool,
    acoustid_key: Option<String>,
    genre_depth: u8,
    zip_mode: ZipMode,
    traktor_library: Option<PathBuf>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            inputs: Vec::new(),
            output: None,
            layout: LayoutPreset::Playlist,
            op_mode: OpMode::Symlink,
            naming: NamingStrategy::BuildFromTags,
            fs: TargetFs::Default,
            threshold: 0.90,
            analyse_bpm: false,
            lookup_genre: false,
            write_tags: false,
            acoustid_key: None,
            genre_depth: 1,
            zip_mode: ZipMode::Keep,
            traktor_library: None,
        }
    }
}

impl UiState {
    /// Build a `Config` for a full scan + organise run.
    /// Returns an error with a helpful message if required fields are missing.
    fn to_config(&self) -> Result<Config> {
        self.to_config_inner(false)
    }

    /// Build a `Config` for a tags-only run (BPM / genre enrichment, no organise).
    /// Output directory is not required in this mode.
    fn to_config_tags_only(&self) -> Result<Config> {
        self.to_config_inner(true)
    }

    fn to_config_inner(&self, skip_organise: bool) -> Result<Config> {
        if self.inputs.is_empty() {
            anyhow::bail!("No input paths configured — go to Settings → Input paths.");
        }
        let output = if skip_organise {
            // Output is unused in tags-only mode; supply a placeholder.
            self.output.clone().unwrap_or_else(|| PathBuf::from("/tmp/.arion-tags-only"))
        } else {
            self.output.clone().ok_or_else(|| {
                anyhow::anyhow!("No output directory configured — go to Settings → Output directory.")
            })?
        };
        Ok(Config {
            inputs: self.inputs.clone(),
            output,
            op_mode: self.op_mode.clone(),
            layout: self.layout.clone(),
            naming: self.naming.clone(),
            zip_mode: self.zip_mode.clone(),
            fs: self.fs.clone(),
            threshold: self.threshold.clamp(0.0, 1.0),
            report: None,
            verbose: false,
            analyse_bpm: self.analyse_bpm || skip_organise && self.analyse_bpm,
            write_tags: self.write_tags,
            bpm_test: false,
            acoustid_key: self.acoustid_key.clone(),
            lookup_genre: self.lookup_genre,
            genre_depth: self.genre_depth,
            traktor_library: self.traktor_library.clone(),
            skip_organise,
        })
    }
}

// ── Entry point ───────────────────────────────────────────────────────────────

pub fn run_ui() -> Result<()> {
    println!();
    println!("  Arion  —  DJ Library Manager");
    println!();

    let mut state = UiState::default();

    loop {
        let choice = Select::new(
            "Main menu",
            vec![
                "Scan & organise library",
                "Analyse BPM",
                "Look up genres",
                "Settings",
                "Quit",
            ],
        )
        .prompt()?;

        match choice {
            "Scan & organise library" => {
                if let Err(e) = scan_menu(&state) {
                    eprintln!("  Error: {e}");
                }
            }
            "Analyse BPM" => {
                if let Err(e) = bpm_menu(&mut state) {
                    eprintln!("  Error: {e}");
                }
            }
            "Look up genres" => {
                if let Err(e) = genre_menu(&mut state) {
                    eprintln!("  Error: {e}");
                }
            }
            "Settings" => {
                if let Err(e) = settings_menu(&mut state) {
                    eprintln!("  Error: {e}");
                }
            }
            "Quit" => break,
            _ => {}
        }
    }

    Ok(())
}

// ── Top-level actions ─────────────────────────────────────────────────────────

fn scan_menu(state: &UiState) -> Result<()> {
    println!();
    print_summary(state);
    println!();

    if state.inputs.is_empty() {
        println!("  No input paths configured — go to Settings first.");
        return Ok(());
    }
    if state.output.is_none() {
        println!("  No output directory configured — go to Settings first.");
        return Ok(());
    }

    loop {
        let choice = Select::new(
            "Run mode:",
            vec![
                "Preview  (symlink — no files moved or copied)",
                "Copy files to output directory",
                "MOVE files to output directory  ⚠  destructive",
                "← Back",
            ],
        )
        .prompt()?;

        match choice {
            "Preview  (symlink — no files moved or copied)" => {
                let mut cfg = state.to_config()?;
                cfg.op_mode = OpMode::Symlink;
                crate::run_pipeline(cfg)?;
            }
            "Copy files to output directory" => {
                let mut cfg = state.to_config()?;
                cfg.op_mode = OpMode::Copy;
                crate::run_pipeline(cfg)?;
            }
            "MOVE files to output directory  ⚠  destructive" => {
                println!();
                println!("  WARNING: Move mode relocates your original files.");
                println!("  This cannot be undone.");
                let confirmed = Confirm::new("Are you sure you want to move files?")
                    .with_default(false)
                    .prompt()?;
                if confirmed {
                    let mut cfg = state.to_config()?;
                    cfg.op_mode = OpMode::Move;
                    crate::run_pipeline(cfg)?;
                }
            }
            _ => break,
        }
    }

    Ok(())
}

fn bpm_menu(state: &mut UiState) -> Result<()> {
    println!();
    if state.inputs.is_empty() {
        println!("  No input paths configured — go to Settings first.");
        return Ok(());
    }

    loop {
        println!();
        println!("  Inputs      {}", fmt_paths(&state.inputs));
        println!("  Write tags  {}", on_off(state.write_tags));
        println!();

        let choice = Select::new(
            "BPM analysis:",
            vec![
                "Run BPM analysis",
                if state.write_tags { "Write tags: on  (toggle off)" } else { "Write tags: off  (toggle on)" },
                "← Back",
            ],
        )
        .prompt()?;

        match choice {
            "Run BPM analysis" => {
                let mut cfg = state.to_config_tags_only()?;
                cfg.analyse_bpm = true;
                crate::run_pipeline(cfg)?;
            }
            _ if choice.starts_with("Write tags") => {
                state.write_tags = !state.write_tags;
            }
            _ => break,
        }
    }

    Ok(())
}

fn genre_menu(state: &mut UiState) -> Result<()> {
    println!();
    if state.inputs.is_empty() {
        println!("  No input paths configured — go to Settings first.");
        return Ok(());
    }

    loop {
        println!();
        println!("  Inputs       {}", fmt_paths(&state.inputs));
        println!("  AcoustID key {}", fmt_key(state.acoustid_key.as_deref()));
        println!("  Write tags   {}", on_off(state.write_tags));
        println!();

        let choice = Select::new(
            "Genre lookup:",
            vec![
                "Run genre lookup",
                "Set AcoustID key",
                if state.write_tags { "Write tags: on  (toggle off)" } else { "Write tags: off  (toggle on)" },
                "← Back",
            ],
        )
        .prompt()?;

        match choice {
            "Run genre lookup" => {
                let mut cfg = state.to_config_tags_only()?;
                cfg.lookup_genre = true;
                crate::run_pipeline(cfg)?;
            }
            "Set AcoustID key" => set_acoustid_key(state)?,
            _ if choice.starts_with("Write tags") => {
                state.write_tags = !state.write_tags;
            }
            _ => break,
        }
    }

    Ok(())
}

// ── Settings menu ─────────────────────────────────────────────────────────────

fn settings_menu(state: &mut UiState) -> Result<()> {
    loop {
        println!();
        print_summary(state);
        println!();

        let choice = Select::new(
            "Settings — select to change:",
            vec![
                "Input paths",
                "Output directory",
                "Layout",
                "Operation mode",
                "Duplicate threshold",
                "BPM analysis",
                "Genre lookup",
                "Write tags",
                "AcoustID key",
                "Genre folder depth",
                "Target filesystem",
                "← Back",
            ],
        )
        .prompt()?;

        match choice {
            "Input paths"        => set_input_paths(state)?,
            "Output directory"   => set_output(state)?,
            "Layout"             => set_layout(state)?,
            "Operation mode"     => set_op_mode(state)?,
            "Duplicate threshold"=> set_threshold(state)?,
            "BPM analysis"       => { state.analyse_bpm = !state.analyse_bpm; }
            "Genre lookup"       => {
                state.lookup_genre = !state.lookup_genre;
                if state.lookup_genre && state.acoustid_key.is_none() {
                    println!("  Note: AcoustID key is not set — genre lookup will be skipped until it is.");
                }
            }
            "Write tags"         => { state.write_tags = !state.write_tags; }
            "AcoustID key"       => set_acoustid_key(state)?,
            "Genre folder depth" => set_genre_depth(state)?,
            "Target filesystem"  => set_target_fs(state)?,
            _                    => break,
        }
    }
    Ok(())
}

// ── Settings summary ──────────────────────────────────────────────────────────

fn print_summary(state: &UiState) {
    println!("  Input paths       {}", fmt_paths(&state.inputs));
    println!("  Output directory  {}", fmt_path_opt(state.output.as_deref()));
    println!("  Layout            {}", state.layout.description());
    println!("  Operation mode    {}", state.op_mode.label());
    println!("  Dup. threshold    {:.2}", state.threshold);
    println!("  BPM analysis      {}", on_off(state.analyse_bpm));
    println!("  Genre lookup      {}", on_off(state.lookup_genre));
    println!("  Write tags        {}", on_off(state.write_tags));
    println!("  AcoustID key      {}", fmt_key(state.acoustid_key.as_deref()));
    println!("  Genre depth       {}", state.genre_depth);
    println!(
        "  Target FS         {}",
        match state.fs {
            TargetFs::Default => "default (APFS / HFS+ / ext4)",
            TargetFs::Fat32   => "FAT32 (CDJ USB drives)",
        }
    );
}

// ── Individual setting editors ────────────────────────────────────────────────

fn set_input_paths(state: &mut UiState) -> Result<()> {
    loop {
        let mut options: Vec<String> = state
            .inputs
            .iter()
            .map(|p| format!("Remove  {}", p.display()))
            .collect();
        options.push("Add a path".to_owned());
        options.push("← Done".to_owned());

        let choice = Select::new("Input paths:", options).prompt()?;

        if choice == "← Done" {
            break;
        } else if choice == "Add a path" {
            let raw = Text::new("Path to scan (file or directory):").prompt()?;
            let p = PathBuf::from(raw.trim());
            if p.exists() {
                state.inputs.push(p);
            } else {
                println!("  Path does not exist: {}", p.display());
            }
        } else if let Some(stripped) = choice.strip_prefix("Remove  ") {
            let p = PathBuf::from(stripped);
            state.inputs.retain(|i| i != &p);
        }
    }
    Ok(())
}

fn set_output(state: &mut UiState) -> Result<()> {
    let current = state
        .output
        .as_deref()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let raw = Text::new("Output directory:")
        .with_initial_value(&current)
        .prompt()?;
    state.output = Some(PathBuf::from(raw.trim()));
    Ok(())
}

fn set_layout(state: &mut UiState) -> Result<()> {
    let choices = vec![
        LayoutPreset::Flat,
        LayoutPreset::ArtistAlbum,
        LayoutPreset::AlbumArtist,
        LayoutPreset::GenreBpm,
        LayoutPreset::Playlist,
    ];
    let labels: Vec<&str> = choices.iter().map(|l| l.description()).collect();
    let cursor = choices
        .iter()
        .position(|c| std::mem::discriminant(c) == std::mem::discriminant(&state.layout))
        .unwrap_or(0);
    let selected = Select::new("Directory layout:", labels.clone())
        .with_starting_cursor(cursor)
        .prompt()?;
    if let Some(idx) = labels.iter().position(|&l| l == selected) {
        state.layout = choices[idx].clone();
    }
    Ok(())
}

fn set_op_mode(state: &mut UiState) -> Result<()> {
    let choices = [
        ("symlink (dry-run) — create symlinks, originals untouched", OpMode::Symlink),
        ("copy — copy files, originals preserved", OpMode::Copy),
        ("MOVE — relocate originals  ⚠  DESTRUCTIVE", OpMode::Move),
    ];
    let labels: Vec<&str> = choices.iter().map(|(l, _)| *l).collect();
    let cursor = choices
        .iter()
        .position(|(_, m)| std::mem::discriminant(m) == std::mem::discriminant(&state.op_mode))
        .unwrap_or(0);
    let selected = Select::new("Operation mode:", labels.clone())
        .with_starting_cursor(cursor)
        .prompt()?;
    if let Some(idx) = labels.iter().position(|&l| l == selected) {
        state.op_mode = choices[idx].1.clone();
    }
    Ok(())
}

fn set_threshold(state: &mut UiState) -> Result<()> {
    let raw = Text::new("Duplicate similarity threshold (0.0 – 1.0):")
        .with_initial_value(&format!("{:.2}", state.threshold))
        .prompt()?;
    match raw.trim().parse::<f32>() {
        Ok(v) => state.threshold = v.clamp(0.0, 1.0),
        Err(_) => println!("  Invalid value — keeping {:.2}", state.threshold),
    }
    Ok(())
}

fn set_acoustid_key(state: &mut UiState) -> Result<()> {
    let current = state.acoustid_key.as_deref().unwrap_or("");
    let raw = Text::new("AcoustID API key (leave empty to clear):")
        .with_initial_value(current)
        .prompt()?;
    let t = raw.trim().to_owned();
    state.acoustid_key = if t.is_empty() { None } else { Some(t) };
    Ok(())
}

fn set_genre_depth(state: &mut UiState) -> Result<()> {
    let choices = [
        ("1 — Genre / files", 1u8),
        ("2 — Genre / Subgenre / files", 2),
        ("3 — Genre / Subgenre / Sub-subgenre / files", 3),
    ];
    let labels: Vec<&str> = choices.iter().map(|(l, _)| *l).collect();
    let cursor = choices
        .iter()
        .position(|(_, d)| *d == state.genre_depth)
        .unwrap_or(0);
    let selected = Select::new("Genre folder depth:", labels.clone())
        .with_starting_cursor(cursor)
        .prompt()?;
    if let Some(idx) = labels.iter().position(|&l| l == selected) {
        state.genre_depth = choices[idx].1;
    }
    Ok(())
}

fn set_target_fs(state: &mut UiState) -> Result<()> {
    let choices = [
        ("default  (APFS / HFS+ / ext4)", TargetFs::Default),
        ("FAT32    (CDJ USB drives)", TargetFs::Fat32),
    ];
    let labels: Vec<&str> = choices.iter().map(|(l, _)| *l).collect();
    let cursor = choices
        .iter()
        .position(|(_, f)| std::mem::discriminant(f) == std::mem::discriminant(&state.fs))
        .unwrap_or(0);
    let selected = Select::new("Target filesystem:", labels.clone())
        .with_starting_cursor(cursor)
        .prompt()?;
    if let Some(idx) = labels.iter().position(|&l| l == selected) {
        state.fs = choices[idx].1.clone();
    }
    Ok(())
}

// ── Display helpers ───────────────────────────────────────────────────────────

fn fmt_paths(paths: &[PathBuf]) -> String {
    match paths.len() {
        0 => "not set".to_owned(),
        1 => paths[0].display().to_string(),
        n => format!("{}  (+{} more)", paths[0].display(), n - 1),
    }
}

fn fmt_path_opt(p: Option<&std::path::Path>) -> String {
    p.map(|p| p.display().to_string())
        .unwrap_or_else(|| "not set".to_owned())
}

fn fmt_key(key: Option<&str>) -> String {
    match key {
        None => "not set".to_owned(),
        Some(k) if k.len() <= 4 => "****".to_owned(),
        Some(k) => format!("{}****", &k[..4]),
    }
}

fn on_off(v: bool) -> &'static str {
    if v { "on" } else { "off" }
}
