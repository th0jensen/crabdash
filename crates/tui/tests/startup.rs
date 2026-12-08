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
fn docker_draws_and_quits_without_waiting_for_machine_data() -> Result<()> {
    check_terminal("docker")
}

#[test]
fn system_draws_and_quits_without_waiting_for_machine_data() -> Result<()> {
    check_terminal("system")
}

fn check_terminal(section: &'static str) -> Result<()> {
    let (done, result) = mpsc::channel();
    thread::spawn(move || {
        let _ = done.send(check_dashboard(section));
    });
    result
        .recv_timeout(Duration::from_secs(25))
        .context("Dashboard terminal smoke test timed out")?
}

fn check_dashboard(section: &str) -> Result<()> {
    let pair = native_pty_system().openpty(PtySize {
        rows: 24,
        cols: 100,
        pixel_width: 0,
        pixel_height: 0,
    })?;
    let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_crabdash-tui"));
    command.arg(section);
    command.env("TERM", "xterm-256color");
    command.env("OSC7577_TOKEN", "startup-test");
    let trace = std::env::temp_dir().join(format!(
        "crabdash-startup-trace-{section}-{}.log",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&trace);
    command.env("CRABDASH_STARTUP_TRACE", &trace);
    // Never refresh the developer's installed Rex config during a smoke test.
    command.env(
        "REX_CONFIG",
        std::env::temp_dir().join(format!("crabdash-startup-{section}-{}", std::process::id())),
    );
    let mut reader = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    let (frame, visible) = mpsc::channel();
    let placeholder = match section {
        "docker" => "search containers",
        "system" => "search processes",
        _ => unreachable!(),
    };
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
                if output.contains(placeholder) && output.contains("Loading") {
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
            .context("Dashboard did not draw its fixed panel")?;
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
    let trace_text = std::fs::read_to_string(&trace);
    let _ = std::fs::remove_file(&trace);
    result?;
    let trace_text = trace_text.context("Missing startup trace")?;
    let phases: Vec<_> = trace_text
        .lines()
        .filter_map(|line| line.rsplit_once(' ').map(|(_, phase)| phase))
        .filter(|phase| *phase != "first-data")
        .collect();
    assert_eq!(
        phases,
        [
            "main",
            "terminal-initialized",
            "first-frame",
            "mouse-enabled",
            "status-reported",
            "resume-reported",
            "workers-started",
            "terminal-restored"
        ]
    );
    Ok(())
}
