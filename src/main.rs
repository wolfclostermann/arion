mod bpm;
mod cli;
mod config;
mod dedup;
mod error;
mod fingerprint;
mod genre;
mod metadata;
mod organise;
mod output;
mod report;
mod scan;
mod ui;

use anyhow::Result;
use clap::Parser;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use rayon::prelude::*;
use tracing::info;

use crate::bpm::acoustid::acoustid_lookup;
use crate::bpm::tester::{print_report, run_bpm_test};
use crate::bpm::traktor::{find_traktor_library, load_traktor_library};
use crate::bpm::{analyse_bpm, write_bpm_tag};
use crate::cli::Args;
use crate::config::Config;
use crate::dedup::comparator::find_duplicates;
use crate::dedup::EnrichedFile;
use crate::fingerprint::{fingerprint_file, Fingerprint};
use crate::genre::cache::{default_cache_path, GenreCache};
use crate::genre::{musicbrainz_genres, musicbrainz_search, write_genre_tag, GenreInfo};
use crate::metadata::read_metadata;
use crate::organise::build_plan;
use crate::output::execute_plan;
use crate::report::RunReport;
use crate::scan::media_file::MediaKind;
use crate::scan::scan_paths;

fn main() -> Result<()> {
    let args = Args::parse();

    // No input paths and not in BPM-test mode → launch interactive UI.
    if args.inputs.is_empty() && !args.bpm_test {
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::new("warn"))
            .with_writer(std::io::stderr)
            .init();
        return ui::run_ui();
    }

    // ── CLI mode ─────────────────────────────────────────────────────────────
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

    run_pipeline(config)
}

/// Execute the full scan → enrich → dedup → organise pipeline.
///
/// When `config.skip_organise` is true, stops after tag enrichment (BPM /
/// genre) without running deduplication or the output phase.
pub fn run_pipeline(config: Config) -> Result<()> {
    // ── Phase 1: Scan ────────────────────────────────────────────────────────
    eprintln!("Scanning input paths…");
    let files = scan_paths(&config.inputs)?;
    let files_scanned = files.len();
    eprintln!("  Found {} files.", files_scanned);

    // ── Phase 1b: Load Traktor library (if available) ────────────────────────
    let traktor_library_path = config.traktor_library.clone().or_else(|| {
        if config.analyse_bpm || config.bpm_test {
            find_traktor_library()
        } else {
            None
        }
    });

    let traktor_bpms = if let Some(ref nml_path) = traktor_library_path {
        match load_traktor_library(nml_path) {
            Ok(map) => {
                eprintln!(
                    "  Loaded {} BPMs from Traktor library ({}).",
                    map.len(),
                    nml_path.display()
                );
                map
            }
            Err(e) => {
                eprintln!("  Warning: could not load Traktor library: {e}");
                std::collections::HashMap::new()
            }
        }
    } else {
        std::collections::HashMap::new()
    };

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
    pb.set_message(if config.analyse_bpm { "Analysing (+ BPM)…" } else { "Analysing…" });

    let mut enriched: Vec<EnrichedFile> = files
        .into_par_iter()
        .map(|media| {
            let mut meta = if media.kind == MediaKind::CdgSidecar {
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

            if config.analyse_bpm
                && !config.bpm_test
                && media.kind != MediaKind::CdgSidecar
                && media.kind != MediaKind::KaraokeVideo
            {
                if let Some(&traktor_bpm) = traktor_bpms.get(&media.path) {
                    meta.bpm = Some(traktor_bpm);
                } else if meta.bpm.is_none() {
                    if let Some(detected) = analyse_bpm(&media.path) {
                        if config.write_tags {
                            if let Err(e) = write_bpm_tag(&media.path, detected) {
                                tracing::warn!(
                                    "Failed to write BPM tag to {}: {e}",
                                    media.path.display()
                                );
                            }
                        }
                        meta.bpm = Some(detected);
                    }
                }
            }

            pb.inc(1);
            EnrichedFile { media, meta, fingerprint: fp }
        })
        .collect();

    pb.finish_with_message("Analysis complete.");

    if config.analyse_bpm {
        let filled = enriched.iter().filter(|f| f.meta.bpm.is_some()).count();
        eprintln!("  BPM present for {}/{} file(s).", filled, enriched.len());
    }

    // ── Phase 2.5: Genre lookup (sequential, rate-limited) ───────────────────
    if config.lookup_genre {
        let cache_path = default_cache_path();
        let mut cache = GenreCache::load(&cache_path);

        // Candidates: files missing a genre tag that we can attempt to look up.
        // For AcoustID we need a Chromaprint fingerprint; for the MB text-search
        // fallback we need at least artist + title metadata.
        let candidates: Vec<usize> = enriched
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                if f.meta.genre.is_some() {
                    return false;
                }
                // Can use AcoustID path.
                let has_fp = matches!(f.fingerprint, Some(Fingerprint::Chromaprint(_)));
                // Can use text-search fallback.
                let has_meta = f.meta.artist.is_some() && f.meta.title.is_some();
                has_fp || has_meta
            })
            .map(|(i, _)| i)
            .collect();

        if config.acoustid_key.is_none() {
            eprintln!(
                "  Note: AcoustID key not configured — \
                 using MusicBrainz text search as fallback (artist + title). \
                 Set --acoustid-key for fingerprint-based lookup."
            );
        }

        eprintln!(
            "Looking up genre for {}/{} file(s) missing a genre tag…",
            candidates.len(),
            enriched.len()
        );

        let mut looked_up = 0usize;
        let mut cache_hits = 0usize;
        let mut not_found = 0usize;

        for idx in candidates {
            let path = enriched[idx].media.path.clone();
            let duration = enriched[idx].meta.duration_secs;

            // Step 1: try AcoustID (fingerprint → MBID) if key is available.
            let mbid_from_acoustid: Option<String> = if let Some(api_key) = &config.acoustid_key {
                if let Some(Fingerprint::Chromaprint(ref fp)) = enriched[idx].fingerprint {
                    let id = acoustid_lookup(fp, duration, api_key);
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    id
                } else {
                    None
                }
            } else {
                None
            };

            // Step 2: build a list of candidate MBIDs to try.
            // AcoustID gives a single high-confidence match; MB text search
            // returns up to 10 candidates in score order.  We try each until
            // one has genre data, because many recordings exist as multiple
            // versions with community votes only on a subset.
            let mbid_candidates: Vec<String> = if let Some(id) = mbid_from_acoustid {
                vec![id]
            } else if let (Some(artist), Some(title)) =
                (&enriched[idx].meta.artist.clone(), &enriched[idx].meta.title.clone())
            {
                musicbrainz_search(artist, title)
            } else {
                vec![]
            };

            let genre_info: Option<GenreInfo> = if mbid_candidates.is_empty() {
                not_found += 1;
                None
            } else {
                let mut found: Option<GenreInfo> = None;
                for id in &mbid_candidates {
                    if let Some(cached) = cache.get(id) {
                        cache_hits += 1;
                        found = Some(cached.clone());
                        break;
                    }
                    let info = musicbrainz_genres(id);
                    std::thread::sleep(std::time::Duration::from_millis(1_100));
                    if let Some(ref i) = info {
                        cache.insert(id.clone(), i.clone());
                        looked_up += 1;
                        found = info;
                        break;
                    }
                }
                if found.is_none() {
                    not_found += 1;
                }
                found
            };

            if let Some(info) = genre_info {
                let tag_value = info.tag_value();
                enriched[idx].meta.genre = Some(tag_value.clone());
                enriched[idx].meta.subgenres = info.subgenres.clone();

                if config.write_tags {
                    if let Err(e) = write_genre_tag(&path, &tag_value) {
                        tracing::warn!(
                            "Failed to write genre tag to {}: {e}",
                            path.display()
                        );
                    }
                }
            }
        }

        if let Err(e) = cache.save(&cache_path) {
            tracing::warn!("Could not save genre cache: {e}");
        }

        let filled = enriched.iter().filter(|f| f.meta.genre.is_some()).count();
        eprintln!(
            "  Genre present for {}/{} file(s)  \
             ({looked_up} looked up, {cache_hits} from cache, {not_found} not found).",
            filled,
            enriched.len(),
        );
    }

    // ── BPM test mode (early exit) ────────────────────────────────────────────
    if config.bpm_test {
        let entries = run_bpm_test(&enriched, &traktor_bpms, config.acoustid_key.as_deref());
        print_report(&entries);
        return Ok(());
    }

    // ── Tag-only mode (early exit) ────────────────────────────────────────────
    if config.skip_organise {
        let bpm_filled = enriched.iter().filter(|f| f.meta.bpm.is_some()).count();
        let genre_filled = enriched.iter().filter(|f| f.meta.genre.is_some()).count();
        eprintln!("\n  Files processed:  {}", enriched.len());
        if config.analyse_bpm {
            eprintln!("  BPM present:      {}/{}", bpm_filled, enriched.len());
        }
        if config.lookup_genre {
            eprintln!("  Genre present:    {}/{}", genre_filled, enriched.len());
        }
        if config.write_tags {
            eprintln!("  Tags written to original files.");
        }
        return Ok(());
    }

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
