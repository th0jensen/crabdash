//! Logs open in Bless, an external pager with Ghostty's VT engine, when it is
//! installed; otherwise in the built-in viewer. Running it as a program keeps
//! libghostty out of this build.
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

use std::path::PathBuf;

/// The Bless executable, if this machine has one.
pub fn find() -> Option<PathBuf> {
    platform::find()
}

/// Shows `text` in Bless until it quits. The caller has left its own UI.
pub fn page(bless: &std::path::Path, text: &str) -> anyhow::Result<()> {
    platform::page(bless, text)
}
