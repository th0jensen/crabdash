//! Optional startup timings, written independently of terminal output.
use std::{
    fs::{File, OpenOptions},
    io::Write,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

pub struct Trace {
    started: Instant,
    file: Option<File>,
}

impl Trace {
    pub fn new() -> Self {
        let started = Instant::now();
        let file = std::env::var_os("CRABDASH_STARTUP_TRACE")
            .filter(|path| !path.is_empty())
            .and_then(|path| OpenOptions::new().create(true).append(true).open(path).ok());
        let mut trace = Self { started, file };
        trace.mark("main");
        trace
    }

    /// Best-effort markers, without arguments, environment values or terminal contents.
    pub fn mark(&mut self, phase: &str) {
        if let Some(file) = &mut self.file {
            let unix_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_millis());
            let _ = writeln!(
                file,
                "pid={} unix_ms={unix_ms} elapsed_ms={} {phase}",
                std::process::id(),
                self.started.elapsed().as_millis(),
            );
        }
    }
}
