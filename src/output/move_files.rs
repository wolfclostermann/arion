use std::path::Path;

use anyhow::{Context, Result};
use tracing::debug;

pub fn move_file(src: &Path, dst: &Path) -> Result<()> {
    match std::fs::rename(src, dst) {
        Ok(_) => Ok(()),
        Err(e) if is_cross_device(&e) => {
            // Cross-device move: copy then delete original.
            debug!(
                "Cross-device rename detected; falling back to copy+delete: {}",
                src.display()
            );
            std::fs::copy(src, dst)
                .with_context(|| format!("copy {} -> {}", src.display(), dst.display()))?;

            // Verify copy succeeded before deleting.
            let src_size = std::fs::metadata(src)?.len();
            let dst_size = std::fs::metadata(dst)?.len();
            if src_size != dst_size {
                // Remove the partial copy and bail.
                let _ = std::fs::remove_file(dst);
                anyhow::bail!(
                    "Size mismatch after cross-device copy: {} ({} bytes) -> {} ({} bytes)",
                    src.display(),
                    src_size,
                    dst.display(),
                    dst_size
                );
            }

            std::fs::remove_file(src)
                .with_context(|| format!("remove original {}", src.display()))?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}

fn is_cross_device(e: &std::io::Error) -> bool {
    // EXDEV on Unix; Windows returns a different code but std normalises it.
    e.raw_os_error() == Some(libc::EXDEV)
}
