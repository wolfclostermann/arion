mod cli;
mod config;
mod dedup;
mod error;
mod fingerprint;
mod metadata;
mod organise;
mod output;
mod report;
mod scan;

use anyhow::Result;
use clap::Parser;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use rayon::prelude::*;
use tracing::info;

use crate::cli::Args;
use crate::config::Config;
use crate::dedup::comparator::find_duplicates;
use crate::dedup::EnrichedFile;
use crate::fingerprint::fingerprint_file;
use crate::metadata::read_metadata;
use crate::organise::build_plan;
use crate::output::execute_plan;
use crate::report::RunReport;
use crate::scan::media_file::MediaKind;
use crate::scan::scan_paths;

fn main() -> Result<()> {
    let args = Args::parse();

    // Initialise tracing.
    let log_level = if args.verbose { "debug" } else { "warn" };
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(log_level)),
        )
        .with_writer(std::io::stderr)
        .init();

    let config = Config::resolve(args)?;

    info!("Output: {}", config.output.display());
    info!("Layout: {:?}", config.layout);
    info!("Mode:   {}", config.op_mode.label());

    // ── Phase 1: Scan ────────────────────────────────────────────────────────
    eprintln!("Scanning input paths…");
    let files = scan_paths(&config.inputs)?;
    let files_scanned = files.len();
    eprintln!("  Found {} files.", files_scanned);

    // ── Phase 2: Metadata + Fingerprint (parallel) ───────────────────────────
    let mp = MultiProgress::new();
    let pb = mp.add(ProgressBar::new(files_scanned as u64));
    pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.cyan} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} {msg}",
        )
        .unwrap()
        .progress_chars("█▉▊▋▌▍▎▏ "),
    );
    pb.set_message("Analysing…");

    let enriched: Vec<EnrichedFile> = files
        .into_par_iter()
        .map(|media| {
            // CDG sidecars have no audio to fingerprint.
            let meta = if media.kind == MediaKind::CdgSidecar {
                metadata::TrackMeta::from_filename(&media.path)
            } else {
                read_metadata(&media.path)
            };

            let fp = if media.kind == MediaKind::CdgSidecar
                || media.kind == MediaKind::KaraokeVideo
            {
                None
            } else {
                fingerprint_file(&media.path, meta.duration_secs).ok()
            };

            pb.inc(1);
            EnrichedFile {
                media,
                meta,
                fingerprint: fp,
            }
        })
        .collect();

    pb.finish_with_message("Analysis complete.");

    // ── Phase 3: Deduplication ───────────────────────────────────────────────
    eprintln!("Finding duplicates…");
    let dedup_report = find_duplicates(enriched, config.threshold);
    eprintln!(
        "  {} duplicate group(s) found ({} duplicate file(s)).",
        dedup_report.groups.len(),
        dedup_report.total_duplicates(),
    );

    // ── Phase 4: Plan + Execute ───────────────────────────────────────────────
    let ops = build_plan(&dedup_report, &config);
    eprintln!("Executing {} operation(s) in {} mode…", ops.len(), config.op_mode.label());
    let exec_report = execute_plan(ops);

    // ── Phase 5: Report ───────────────────────────────────────────────────────
    let run_report = RunReport::build(files_scanned, &dedup_report, &exec_report);
    run_report.print_summary();

    if let Some(report_path) = &config.report {
        run_report.write_json(report_path)?;
        eprintln!("Report written to {}", report_path.display());
    }

    if !exec_report.errors.is_empty() {
        std::process::exit(1);
    }

    Ok(())
}
