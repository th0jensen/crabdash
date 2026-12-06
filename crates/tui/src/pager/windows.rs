use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

/// Bless needs a Unix terminal; Windows uses the built-in viewer.
pub fn find() -> Option<PathBuf> {
    None
}

pub fn page(_bless: &Path, _text: &str) -> Result<()> {
    bail!("Bless isn't available on Windows")
}
