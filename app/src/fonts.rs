//! Bundled Fira Code faces, extracted to a writable directory at runtime.
//!
//! The graphics crate loads fonts from a directory on disk, and Android's
//! `load_system_fonts()` is unreliable, so the app ships the OFL Fira Code faces in
//! its binary and writes them into the app cache directory on first use, then points
//! `font_dir` there.

use std::io;
use std::path::PathBuf;

use crate::platform;

const REGULAR: &[u8] = include_bytes!("../assets/fonts/FiraCode-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../assets/fonts/FiraCode-Bold.ttf");

/// Ensures the bundled faces exist on disk and returns the directory holding them.
pub fn ensure_font_dir() -> io::Result<PathBuf> {
    let dir = platform::cache_base().join("openlabel-fonts");
    std::fs::create_dir_all(&dir)?;
    write_if_absent(&dir, "FiraCode-Regular.ttf", REGULAR)?;
    write_if_absent(&dir, "FiraCode-Bold.ttf", BOLD)?;
    Ok(dir)
}

fn write_if_absent(dir: &std::path::Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let path = dir.join(name);
    let up_to_date = matches!(path.metadata(), Ok(meta) if meta.len() == bytes.len() as u64);
    if !up_to_date {
        std::fs::write(&path, bytes)?;
    }
    Ok(())
}
