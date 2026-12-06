use anyhow::{Context, Result, bail};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// `$CRABDASH_BLESS`, then `bless` or `bls` beside this binary, on PATH, or in
/// the places the Rex plugin and cargo install it.
pub fn find() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("CRABDASH_BLESS").filter(|path| !path.is_empty()) {
        return Some(PathBuf::from(path)).filter(|path| path.is_file());
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        dirs.push(dir);
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".local/bin"));
        dirs.push(home.join(".cargo/bin"));
    }
    dirs.iter()
        .flat_map(|dir| [dir.join("bless"), dir.join("bls")])
        .find(|path| is_bless(path))
}

/// macOS ships an unrelated /usr/sbin/bless, so only accept one that isn't it.
fn is_bless(path: &Path) -> bool {
    path.is_file() && !path.starts_with("/usr/sbin") && !path.starts_with("/sbin")
}

pub fn page(bless: &Path, text: &str) -> Result<()> {
    let mut child = Command::new(bless)
        .stdin(Stdio::piped())
        .spawn()
        .with_context(|| format!("Couldn't run {}", bless.display()))?;
    // Bless reads all input before it opens, so write it all then wait.
    let written = child
        .stdin
        .take()
        .context("Bless has no input")?
        .write_all(text.as_bytes());
    let status = child.wait()?;
    written.context("Couldn't send logs to Bless")?;
    if !status.success() {
        bail!("Bless exited with {status}");
    }
    Ok(())
}
