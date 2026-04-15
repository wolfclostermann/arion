pub mod layout;
pub mod naming;

use std::path::PathBuf;

use crate::cli::OpMode;
use crate::config::Config;
use crate::dedup::{DedupReport, EnrichedFile};
use crate::scan::media_file::MediaKind;

/// A single file operation to be executed in the output phase.
#[derive(Debug)]
pub enum OutputOp {
    Symlink {
        src: PathBuf,
        dst: PathBuf,
    },
    Copy {
        src: PathBuf,
        dst: PathBuf,
    },
    Move {
        src: PathBuf,
        dst: PathBuf,
    },
    /// A CDG sidecar that accompanies an audio file being placed.
    SidecarOp {
        src: PathBuf,
        dst: PathBuf,
        inner_op: SidecarKind,
    },
    /// Skip a duplicate file (record only — no filesystem action).
    SkipDuplicate {
        path: PathBuf,
        kept_at: PathBuf,
    },
}

#[derive(Debug)]
pub enum SidecarKind {
    Symlink,
    Copy,
    Move,
}

/// Build the full list of output operations from the dedup report.
pub fn build_plan(report: &DedupReport, config: &Config) -> Vec<OutputOp> {
    let mut ops: Vec<OutputOp> = Vec::new();

    // Unique files.
    for file in &report.unique {
        emit_ops(file, config, &mut ops);
    }

    // Canonical files from duplicate groups.
    for group in &report.groups {
        emit_ops(&group.canonical, config, &mut ops);

        // Record skipped duplicates.
        let canonical_dst = layout::destination_path(
            &group.canonical,
            &config.layout,
            &config.naming,
            &config.fs,
            &config.output,
            config.genre_depth,
        );
        for dup in &group.duplicates {
            ops.push(OutputOp::SkipDuplicate {
                path: dup.media.path.clone(),
                kept_at: canonical_dst.clone(),
            });
        }
    }

    ops
}

fn emit_ops(file: &EnrichedFile, config: &Config, ops: &mut Vec<OutputOp>) {
    // ZIPs handled as atomic files — skip CDG logic.
    if file.media.kind == MediaKind::KaraokeZip {
        let dst = layout::destination_path(file, &config.layout, &config.naming, &config.fs, &config.output, config.genre_depth);
        ops.push(make_op(&config.op_mode, file.media.path.clone(), dst));
        return;
    }

    // CDG sidecars are driven by their audio pair — skip standalone.
    if file.media.kind == MediaKind::CdgSidecar {
        return;
    }

    let audio_dst = layout::destination_path(
        file,
        &config.layout,
        &config.naming,
        &config.fs,
        &config.output,
        config.genre_depth,
    );
    ops.push(make_op(&config.op_mode, file.media.path.clone(), audio_dst.clone()));

    // Pair CDG sidecar if present.
    if let Some(cdg_src) = &file.media.cdg_sidecar {
        let cdg_dst = layout::cdg_destination_path(&audio_dst);
        let sidecar_kind = match &config.op_mode {
            OpMode::Symlink => SidecarKind::Symlink,
            OpMode::Copy => SidecarKind::Copy,
            OpMode::Move => SidecarKind::Move,
        };
        ops.push(OutputOp::SidecarOp {
            src: cdg_src.clone(),
            dst: cdg_dst,
            inner_op: sidecar_kind,
        });
    }
}

fn make_op(mode: &OpMode, src: PathBuf, dst: PathBuf) -> OutputOp {
    match mode {
        OpMode::Symlink => OutputOp::Symlink { src, dst },
        OpMode::Copy => OutputOp::Copy { src, dst },
        OpMode::Move => OutputOp::Move { src, dst },
    }
}
