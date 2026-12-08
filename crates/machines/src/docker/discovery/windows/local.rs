//! Resolve Docker on native Windows without starting PowerShell. The registry
//! fallback sees PATH changes made since the dashboard's parent process began.
use std::{env, path::PathBuf};
use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

const MACHINE_ENV: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

pub(super) fn find(cached: Option<&str>) -> Option<String> {
    let resolved = cached
        .and_then(executable)
        .or_else(|| env::var("PATH").ok().as_deref().and_then(search_path))
        .or_else(|| {
            CURRENT_USER
                .open("Environment")
                .and_then(|key| key.get_string("Path"))
                .ok()
                .as_deref()
                .and_then(search_path)
        })
        .or_else(|| {
            LOCAL_MACHINE
                .open(MACHINE_ENV)
                .and_then(|key| key.get_string("Path"))
                .ok()
                .as_deref()
                .and_then(search_path)
        })
        .or_else(|| {
            [
                r"%ProgramW6432%\Docker\Docker\resources\bin\docker.exe",
                r"%ProgramFiles%\Docker\Docker\resources\bin\docker.exe",
                r"%LOCALAPPDATA%\Programs\DockerDesktop\resources\bin\docker.exe",
            ]
            .into_iter()
            .find_map(executable)
        });
    resolved.map(|path| path.to_string_lossy().into_owned())
}

fn search_path(value: &str) -> Option<PathBuf> {
    env::split_paths(value)
        .map(|directory| directory.to_string_lossy().trim().to_owned())
        .filter(|directory| !directory.is_empty())
        .find_map(|directory| {
            let candidate = PathBuf::from(directory).join("docker.exe");
            executable(&candidate.to_string_lossy())
        })
}

fn executable(value: &str) -> Option<PathBuf> {
    let path = PathBuf::from(expand(value.trim().trim_matches('"'), |name| {
        env::var(name).ok()
    }));
    (path.is_absolute()
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        && path.is_file())
    .then_some(path)
}

/// Expand Windows environment references without interpreting input as shell
/// syntax. Unknown variables remain literal, so invalid entries are skipped.
fn expand(mut input: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
    let mut result = String::new();
    while let Some((prefix, tail)) = input.split_once('%') {
        result.push_str(prefix);
        let Some((name, rest)) = tail.split_once('%') else {
            result.push('%');
            result.push_str(tail);
            return result;
        };
        if let Some(value) = lookup(name) {
            result.push_str(&value);
        } else {
            result.push('%');
            result.push_str(name);
            result.push('%');
        }
        input = rest;
    }
    result.push_str(input);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use std::fs;

    #[test]
    fn expands_variables_without_shell_evaluation() {
        let expanded = expand(r"%ProgramFiles%\Docker\%UNKNOWN%\a%b", |name| {
            (name == "ProgramFiles").then(|| r"C:\Program Files".to_owned())
        });
        assert_eq!(expanded, r"C:\Program Files\Docker\%UNKNOWN%\a%b");
    }

    #[test]
    fn finds_only_existing_absolute_executables_in_literal_path_entries() -> Result<()> {
        let root = env::temp_dir().join(format!("crabdash docker {}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root)?;
        let result = (|| -> Result<()> {
            let exe = root.join("docker.exe");
            fs::write(&exe, b"fixture")?;
            let path = format!("relative;C:\\missing;\"{}\"", root.display());
            assert_eq!(search_path(&path), Some(exe.clone()));
            assert_eq!(executable(&exe.to_string_lossy()), Some(exe.clone()));
            assert_eq!(executable("docker.exe"), None);
            assert_eq!(executable(&root.to_string_lossy()), None);
            fs::remove_file(exe)?;
            assert_eq!(search_path(&path), None);
            Ok(())
        })();
        let _ = fs::remove_dir_all(root);
        result
    }
}
