use std::path::Path;

use anyhow::Result;

pub fn copy_file(src: &Path, dst: &Path) -> Result<()> {
    // Skip if destination already exists with identical size (resumable).
    if dst.exists() {
        let src_size = std::fs::metadata(src)?.len();
        let dst_size = std::fs::metadata(dst)?.len();
        if src_size == dst_size {
            return Ok(());
        }
    }
    std::fs::copy(src, dst)?;
    Ok(())
}
