pub mod copy;
pub mod move_files;
pub mod symlink;

use std::path::Path;

use anyhow::Result;
use indicatif::{ProgressBar, ProgressStyle};
use tracing::{info, warn};

use crate::organise::{OutputOp, SidecarKind};
use crate::report::ExecutionReport;

/// Execute all planned output operations, returning a summary report.
pub fn execute_plan(ops: Vec<OutputOp>) -> ExecutionReport {
    let pb = ProgressBar::new(ops.len() as u64);
    pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} {msg}",
        )
        .unwrap()
        .progress_chars("#>-"),
    );

    let mut report = ExecutionReport::default();

    for op in ops {
        match &op {
            OutputOp::Symlink { src, dst } => {
                pb.set_message(format!("symlink {}", short(dst)));
                match ensure_parent(dst).and_then(|_| symlink::create_symlink(src, dst)) {
                    Ok(_) => report.succeeded += 1,
                    Err(e) => {
                        warn!("Symlink failed: {e}");
                        report.errors.push(format!("{}: {e}", src.display()));
                    }
                }
            }
            OutputOp::Copy { src, dst } => {
                pb.set_message(format!("copy {}", short(dst)));
                match ensure_parent(dst).and_then(|_| copy::copy_file(src, dst)) {
                    Ok(_) => report.succeeded += 1,
                    Err(e) => {
                        warn!("Copy failed: {e}");
                        report.errors.push(format!("{}: {e}", src.display()));
                    }
                }
            }
            OutputOp::Move { src, dst } => {
                pb.set_message(format!("move {}", short(dst)));
                match ensure_parent(dst).and_then(|_| move_files::move_file(src, dst)) {
                    Ok(_) => report.succeeded += 1,
                    Err(e) => {
                        warn!("Move failed: {e}");
                        report.errors.push(format!("{}: {e}", src.display()));
                    }
                }
            }
            OutputOp::SidecarOp { src, dst, inner_op } => {
                pb.set_message(format!("sidecar {}", short(dst)));
                let result = ensure_parent(dst).and_then(|_| match inner_op {
                    SidecarKind::Symlink => symlink::create_symlink(src, dst),
                    SidecarKind::Copy => copy::copy_file(src, dst),
                    SidecarKind::Move => move_files::move_file(src, dst),
                });
                match result {
                    Ok(_) => report.succeeded += 1,
                    Err(e) => {
                        warn!("Sidecar op failed: {e}");
                        report.errors.push(format!("{}: {e}", src.display()));
                    }
                }
            }
            OutputOp::SkipDuplicate { path, kept_at } => {
                info!("Skipping duplicate {} (keeping {})", path.display(), kept_at.display());
                report.skipped += 1;
            }
        }
        pb.inc(1);
    }

    pb.finish_with_message("Done.");
    report
}

fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                anyhow::anyhow!("Failed to create directory {}: {e}", parent.display())
            })?;
        }
    }
    Ok(())
}

fn short(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("?")
        .to_owned()
}
