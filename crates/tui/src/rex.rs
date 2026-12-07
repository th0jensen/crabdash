//! Installs crabdash-tui as a Rex plugin: a Lua file beside Rex's config and a
//! marked block in init.lua that loads it. Rex then offers its actions in the
//! command palette of every app connected to this machine.
use anyhow::{Context, Result, anyhow, bail};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const BEGIN: &str = "-- >>> crabdash >>>";
const END: &str = "-- <<< crabdash <<<";
const PLUGIN: &str = "-- plugin: ";
const AMBER_SPEC: &str = "th0jensen/crabdash";
const SOURCE: &str = include_str!("../lua/crabdash/init.lua");

pub fn install() -> Result<String> {
    let bin = this_binary()?;
    let config = config_path()?;
    let plugin = plugin_path(&config);
    let previous = read_config(&config)?;
    if managed_by_amber(&previous) {
        bail!(
            "Amber already loads Crabdash from {} (\"{AMBER_SPEC}\"). \
             Update it with Amber instead, or remove that spec first.",
            config.display()
        );
    }
    write_if_changed(&plugin, SOURCE)?;
    write_if_changed(
        &config,
        &with_block(&previous, Some(&loader(&plugin, &bin))),
    )?;
    if let Err(error) = rex(&["config", "check", &config.display().to_string()]) {
        fs::write(&config, previous).context("Could not restore Rex's config")?;
        return Err(error);
    }
    let reloaded = rex(&["config", "reload"]).is_ok();
    Ok(format!(
        "Crabdash is in Rex's command palette{}. Open it and type Crabdash:\n  \
         Crabdash: Open Dashboard opens a tab with a pane for each section.\n  \
         Crabdash: Docker, Disks, Services and System open one beside the current pane.\n\
         Every Rex app connected to this machine offers them, including Rex for iOS.",
        if reloaded {
            ""
        } else if cfg!(windows) {
            " after Rex reloads its config (run rex.com config reload)"
        } else {
            " after Rex reloads its config (run rex config reload)"
        }
    ))
}

pub fn uninstall() -> Result<String> {
    let config = config_path()?;
    let previous = read_config(&config)?;
    let next = with_block(&previous, None);
    if next != previous {
        fs::write(&config, next)
            .with_context(|| format!("Could not write {}", config.display()))?;
        let _ = rex(&["config", "reload"]);
    }
    let plugin = plugin_path(&config);
    if plugin.is_file() {
        fs::remove_file(&plugin)?;
    }
    if let Some(folder) = plugin.parent() {
        // Only when empty: something else may have been put there.
        let _ = fs::remove_dir(folder);
    }
    Ok("Removed Crabdash from Rex's command palette.".into())
}

/// Brings an installed plugin up to this binary's, so `cargo install` updates
/// the palette without `rex install`. Only the binary the block names does
/// this; a development build run by hand leaves the installed plugin alone.
pub fn refresh() -> Result<()> {
    let config = config_path()?;
    let Ok(content) = fs::read_to_string(&config) else {
        return Ok(());
    };
    let Some((plugin, bin)) = installed(&content) else {
        return Ok(());
    };
    let current = this_binary()?;
    if fs::canonicalize(&bin).ok().as_ref() != Some(&fs::canonicalize(&current)?) {
        return Ok(());
    }
    let next = with_block(&content, Some(&loader(&plugin, &current)));
    if next == content && fs::read_to_string(&plugin).ok().as_deref() == Some(SOURCE) {
        return Ok(());
    }
    write_if_changed(&plugin, SOURCE)?;
    write_if_changed(&config, &next)?;
    // Refresh runs off the UI thread; the bounded reload cannot stall startup.
    let _ = rex(&["config", "reload"]);
    Ok(())
}

/// An Amber spec for this repository: installing the block too would
/// register every action twice.
fn managed_by_amber(config: &str) -> bool {
    config.lines().any(|line| {
        let code = line.split("--").next().unwrap_or_default();
        code.contains(&format!("\"{AMBER_SPEC}\"")) || code.contains(&format!("'{AMBER_SPEC}'"))
    })
}

pub(crate) fn this_binary() -> Result<PathBuf> {
    // current_exe is already absolute. On Windows canonicalize introduces
    // the Win32 verbatim prefix, which isn't suitable for Rex's argv or Lua.
    let path = std::env::current_exe().context("Could not find this crabdash-tui binary")?;
    #[cfg(windows)]
    return Ok(windows_command_path(path));
    #[cfg(not(windows))]
    fs::canonicalize(path).context("Could not resolve this crabdash-tui binary")
}

#[cfg(windows)]
fn windows_command_path(path: PathBuf) -> PathBuf {
    use std::path::{Component, Prefix};
    match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::VerbatimDisk(_) => PathBuf::from(
                path.as_os_str()
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\"),
            ),
            Prefix::VerbatimUNC(_, _) => PathBuf::from(format!(
                r"\\{}",
                path.as_os_str()
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\UNC\")
            )),
            _ => path,
        },
        _ => path,
    }
}

/// Rex's own lookup: REX_CONFIG, then the platform configuration directory.
fn config_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("REX_CONFIG").filter(|path| !path.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::config_dir)
        .context("Could not find the AppData directory")?;
    #[cfg(not(windows))]
    let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|path| !path.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => dirs::home_dir()
            .context("Could not find the home directory")?
            .join(".config"),
    };
    Ok(base.join("rex").join("init.lua"))
}

fn plugin_path(config: &Path) -> PathBuf {
    config
        .parent()
        .unwrap_or(Path::new("."))
        .join("plugins")
        .join("crabdash")
        .join("init.lua")
}

/// The managed block. It names the plugin's version: Rex apps fetch actions
/// again only when init.lua changes, so a new plugin must change the block.
fn loader(plugin: &Path, bin: &Path) -> String {
    format!(
        "{BEGIN}\n-- Managed by `crabdash-tui rex install`; `crabdash-tui rex uninstall` removes it.\n\
         {PLUGIN}{:016x}\ndofile({}).setup({{ bin = {{ {} }} }})\n{END}\n",
        fnv1a(SOURCE),
        lua_string(&plugin.display().to_string()),
        lua_string(&bin.display().to_string()),
    )
}

/// The plugin file and binary an installed block names.
fn installed(content: &str) -> Option<(PathBuf, PathBuf)> {
    let start = content.find(BEGIN)?;
    let block = &content[start..start + content[start..].find(END)?];
    let after = |marker: &str| lua_unquote(&block[block.find(marker)? + marker.len()..]);
    Some((after("dofile(")?, after("bin = { ")?))
}

/// FNV-1a, 64 bits: stable across builds, unlike std's hasher.
fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn lua_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn lua_unquote(text: &str) -> Option<PathBuf> {
    let mut chars = text.strip_prefix('"')?.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(PathBuf::from(out)),
            '\\' => out.push(chars.next()?),
            c => out.push(c),
        }
    }
    None
}

/// `content` with `block` where the managed block was, or appended. `None` removes it.
fn with_block(content: &str, block: Option<&str>) -> String {
    let replacement = block.unwrap_or_default();
    if let Some(start) = content.find(BEGIN)
        && let Some(length) = content[start..].find(END)
    {
        let after = &content[start + length + END.len()..];
        let after = after.strip_prefix('\n').unwrap_or(after);
        let mut before = &content[..start];
        if replacement.is_empty() {
            // Also drop the blank line that separated an appended block.
            before = before
                .strip_suffix("\n\n")
                .map_or(before, |b| &content[..b.len() + 1]);
        }
        return format!("{before}{replacement}{after}");
    }
    match (replacement.is_empty(), content.trim().is_empty()) {
        (true, _) => content.to_owned(),
        (false, true) => replacement.to_owned(),
        (false, false) => format!("{}\n\n{replacement}", content.trim_end_matches('\n')),
    }
}

fn read_config(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error).with_context(|| format!("Could not read {}", path.display())),
    }
}

fn write_if_changed(path: &Path, contents: &str) -> Result<()> {
    if fs::read_to_string(path).ok().as_deref() == Some(contents) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Could not create {}", parent.display()))?;
    }
    fs::write(path, contents).with_context(|| format!("Could not write {}", path.display()))
}

/// Rex.exe is the Windows desktop launcher, not the console CLI. Discover
/// rex.com even when the per-user installation is not on PATH.
#[cfg(windows)]
fn rex_program() -> Result<PathBuf> {
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join("rex.com"))
        .find(|path| path.is_file());
    let installed = || {
        std::env::var_os("LOCALAPPDATA")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .or_else(dirs::data_local_dir)
            .map(|dir| dir.join("Superlogical").join("Rex").join("rex.com"))
            .filter(|path| path.is_file())
    };
    on_path
        .or_else(installed)
        .context("Rex's console CLI (rex.com) was not found. Install or update Rex and try again.")
}

#[cfg(unix)]
fn rex_program() -> Result<PathBuf> {
    let on_path = std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join("rex"))
        .find(|path| path.is_file());
    Ok(on_path
        .or_else(|| dirs::home_dir().map(|home| home.join(".local/bin/rex")))
        .unwrap_or_else(|| "rex".into()))
}

/// Run Rex locally without launching a missing server or waiting indefinitely.
fn rex(args: &[&str]) -> Result<()> {
    let mut command = Command::new(rex_program()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    command
        .args(["--autostart=false", "--timeout", "5s"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut command = smol::process::Command::from(command);
    command.kill_on_drop(true);
    let output = smol::block_on(smol::future::race(
        async {
            command
                .output()
                .await
                .map_err(|error| anyhow!("Could not run rex: {error}"))
        },
        async {
            smol::Timer::after(std::time::Duration::from_secs(10)).await;
            Err(anyhow!("rex {} timed out", args.join(" ")))
        },
    ))?;
    if output.status.success() {
        return Ok(());
    }
    let mut text = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if text.is_empty() {
        text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    }
    bail!("rex {} failed: {text}", args.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_is_appended_replaced_and_removed_around_user_config() {
        let user = "rex.bind(\"cmd+b\", \"client.sidebar.toggle\")\n";
        let first = with_block(
            user,
            Some(&loader(Path::new("/p/a.lua"), Path::new("/b/x"))),
        );
        assert!(first.starts_with(user));
        let second = with_block(
            &format!("{first}-- after\n"),
            Some(&loader(Path::new("/p/b.lua"), Path::new("/b/x"))),
        );
        assert!(second.contains("/p/b.lua") && !second.contains("/p/a.lua"));
        assert!(second.ends_with("-- after\n"));
        assert_eq!(with_block(&first, None), user);
        assert_eq!(with_block(&second, None), format!("{user}-- after\n"));
        assert_eq!(with_block("", None), "");
    }

    #[test]
    fn loader_round_trips_windows_paths_with_spaces() {
        let plugin = Path::new(r"C:\Users\Jane Doe\AppData\Roaming\rex\plugins\crabdash\init.lua");
        let binary = Path::new(r"C:\Users\Jane Doe\.local\bin\crabdash-tui.exe");
        let block = loader(plugin, binary);
        assert_eq!(installed(&block), Some((plugin.into(), binary.into())));
    }

    #[cfg(windows)]
    #[test]
    fn windows_command_paths_strip_only_verbatim_filesystem_prefixes() {
        for (input, expected) in [
            (
                r"\\?\C:\Program Files\crabdash-tui.exe",
                r"C:\Program Files\crabdash-tui.exe",
            ),
            (
                r"\\?\UNC\server\share\crabdash-tui.exe",
                r"\\server\share\crabdash-tui.exe",
            ),
            (r"C:\crabdash-tui.exe", r"C:\crabdash-tui.exe"),
        ] {
            assert_eq!(windows_command_path(input.into()), PathBuf::from(expected));
        }
    }

    #[test]
    fn an_amber_spec_is_recognised_outside_comments() {
        assert!(managed_by_amber("plugins = { { \"th0jensen/crabdash\" } }"));
        assert!(managed_by_amber("{ 'th0jensen/crabdash', opts = {} },"));
        assert!(!managed_by_amber("-- { \"th0jensen/crabdash\" }"));
        assert!(!managed_by_amber("{ \"th0jensen/crabdash-extra\" }"));
    }

    #[test]
    fn the_installed_block_names_its_plugin_and_quoted_binary() {
        let block = loader(
            Path::new("/p/crab dash/init.lua"),
            Path::new("/bin/cra\"b\\tui"),
        );
        assert!(block.contains(&format!("{PLUGIN}{:016x}\n", fnv1a(SOURCE))));
        assert_eq!(
            installed(&format!("x = 1\n{block}")),
            Some((
                PathBuf::from("/p/crab dash/init.lua"),
                PathBuf::from("/bin/cra\"b\\tui")
            ))
        );
        assert_eq!(installed("no block"), None);
    }
}
