use std::path::Path;

use anyhow::Result;

pub fn create_symlink(src: &Path, dst: &Path) -> Result<()> {
    // If a symlink/file already exists at the destination, remove it first.
    if dst.exists() || dst.symlink_metadata().is_ok() {
        std::fs::remove_file(dst)?;
    }
    symlink::symlink_file(src, dst)?;
    Ok(())
}
