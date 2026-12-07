//! Exercise the real dashboard in a terminal (ConPTY on Windows), not just
//! --version, and bound the test even if terminal initialization stalls.
use anyhow::{Context, Result, ensure};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::{
    io::{Read, Write},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[test]
fn dashboard_draws_and_quits_without_waiting_for_machine_data() -> Result<()> {
    let (done, result) = mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(check_dashboard());
    });
    result
        .recv_timeout(Duration::from_secs(25))
        .context("Dashboard terminal smoke test timed out")?
}

fn check_dashboard() -> Result<()> {
    let pair = native_pty_system().openpty(PtySize {
        rows: 24,
        cols: 100,
        pixel_width: 0,
        pixel_height: 0,
    })?;
    let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_crabdash-tui"));
    command.arg("system");
    command.env("TERM", "xterm-256color");
    command.env("OSC7577_TOKEN", "startup-test");
    // Never refresh the developer's installed Rex config during a smoke test.
    command.env(
        "REX_CONFIG",
        std::env::temp_dir().join(format!("crabdash-startup-{}", std::process::id())),
    );
    let mut reader = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    let (frame, visible) = mpsc::channel();
    let drain = thread::spawn(move || {
        let mut buffer = [0; 4096];
        let mut text = Vec::new();
        let mut shown = false;
        while let Ok(count) = reader.read(&mut buffer) {
            if count == 0 {
                break;
            }
            if !shown {
                text.extend_from_slice(&buffer[..count]);
                let output = String::from_utf8_lossy(&text);
                if output.contains("Docker") && output.contains("Services") {
                    shown = true;
                    let _ = frame.send(());
                } else if text.len() > 64 * 1024 {
                    // Keep enough for a header split across reads.
                    text.drain(..text.len() - 4096);
                }
            }
        }
    });
    let mut child = pair.slave.spawn_command(command)?;
    drop(pair.slave);
    let result = (|| -> Result<()> {
        visible
            .recv_timeout(Duration::from_secs(10))
            .context("Dashboard did not draw its section tabs")?;
        writer.write_all(b"q")?;
        writer.flush()?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = child.try_wait()? {
                ensure!(status.success(), "Dashboard failed: {status:?}");
                return Ok(());
            }
            ensure!(Instant::now() < deadline, "Dashboard did not quit");
            thread::sleep(Duration::from_millis(50));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    drop(writer);
    drop(pair.master);
    let _ = drain.join();
    result
}
