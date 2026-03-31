use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::dedup::DedupReport;

/// Summary of the execution phase.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ExecutionReport {
    pub succeeded: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

/// The full run report written to JSON (if --report is set).
#[derive(Debug, Serialize, Deserialize)]
pub struct RunReport {
    pub files_scanned: usize,
    pub duplicate_groups: usize,
    pub duplicates_found: usize,
    pub unique_files: usize,
    pub operations_succeeded: usize,
    pub operations_skipped: usize,
    pub errors: Vec<String>,
}

impl RunReport {
    pub fn build(
        files_scanned: usize,
        dedup: &DedupReport,
        exec: &ExecutionReport,
    ) -> Self {
        RunReport {
            files_scanned,
            duplicate_groups: dedup.groups.len(),
            duplicates_found: dedup.total_duplicates(),
            unique_files: dedup.unique.len(),
            operations_succeeded: exec.succeeded,
            operations_skipped: exec.skipped,
            errors: exec.errors.clone(),
        }
    }

    pub fn print_summary(&self) {
        println!("\n── Arion Summary ──────────────────────────────");
        println!("  Files scanned:       {}", self.files_scanned);
        println!("  Duplicate groups:    {}", self.duplicate_groups);
        println!("  Duplicates found:    {}", self.duplicates_found);
        println!("  Unique files:        {}", self.unique_files);
        println!("  Operations done:     {}", self.operations_succeeded);
        println!("  Duplicates skipped:  {}", self.operations_skipped);
        if !self.errors.is_empty() {
            println!("  Errors ({}):", self.errors.len());
            for e in &self.errors {
                println!("    ✗ {}", e);
            }
        }
        println!("────────────────────────────────────────────────\n");
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }
}
