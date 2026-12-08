//! Tells Rex how to start this pane again after a restart (OSC 7577): the
//! section it shows. The Rex plugin trusts that command, so a restarted
//! server or machine reopens the dashboard where it was. Quitting clears it.
use crate::section::Section;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Write},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
pub struct Resume {
    /// Rex's token, present only when the terminal supports OSC 7577.
    token: Option<String>,
    shown: Option<Section>,
    program: Option<String>,
}

impl Resume {
    pub fn new() -> Self {
        Self {
            token: std::env::var("OSC7577_TOKEN")
                .ok()
                .filter(|t| !t.is_empty()),
            shown: None,
            program: None,
        }
    }

    /// Reports `crabdash-tui SECTION` for the pane’s fixed section.
    pub fn send(&mut self, out: &mut impl Write, section: Section) -> io::Result<()> {
        if self.shown == Some(section) {
            return Ok(());
        }
        let Some(token) = &self.token else {
            return Ok(());
        };
        let argv = [
            self.program.get_or_insert_with(program).clone(),
            section.name().to_owned(),
        ]
        .iter()
        .map(|arg| STANDARD.encode(arg))
        .collect::<Vec<_>>()
        .join(",");
        out.write_all(sequence(&format!("argv={argv}"), token).as_bytes())?;
        self.shown = Some(section);
        out.flush()
    }

    /// Forgets the command, so a pane the user closed isn't reopened.
    pub fn clear(&self, out: &mut impl Write) -> io::Result<()> {
        let Some(token) = &self.token else {
            return Ok(());
        };
        out.write_all(sequence("clear=1", token).as_bytes())?;
        out.flush()
    }
}

/// `crabdash-tui` when PATH finds this binary, else its absolute path.
fn program() -> String {
    // Match the exact absolute command written by rex install on Windows.
    // No PATH traversal (network drives can be slow) or verbatim prefix.
    #[cfg(windows)]
    return crate::rex::this_binary().map_or_else(
        |_| "crabdash-tui.exe".into(),
        |path| path.display().to_string(),
    );
    #[cfg(not(windows))]
    unix_program()
}

#[cfg(not(windows))]
fn unix_program() -> String {
    let exe = crate::rex::this_binary().ok();
    let on_path = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|dir| dir.join("crabdash-tui"))
            .find(|candidate| candidate.is_file())
            .and_then(|found| std::fs::canonicalize(found).ok())
    });
    match exe {
        Some(exe) if on_path.as_ref() == Some(&exe) => "crabdash-tui".into(),
        Some(exe) => exe.display().to_string(),
        None => "crabdash-tui".into(),
    }
}

fn sequence(fields: &str, token: &str) -> String {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let body = format!("pid={}:time={time}:{fields}", std::process::id());
    let mac = Sha256::digest(format!("{body}:{token}"));
    let hex: String = mac.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("\x1b]7577;{body}:mac={hex}\x1b\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mac_is_sha256_of_the_body_and_token() {
        let sequence = sequence("clear=1", "secret");
        let body = sequence
            .strip_prefix("\x1b]7577;")
            .and_then(|rest| rest.strip_suffix("\x1b\\"))
            .unwrap_or_default();
        let (fields, mac) = body.rsplit_once(":mac=").unwrap_or_default();
        let expected: String = Sha256::digest(format!("{fields}:secret"))
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(mac, expected);
        assert!(fields.ends_with(":clear=1"));
    }
}
