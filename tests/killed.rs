//! What is left of the programs in the tabs when CLI Workspaces is killed, or
//! crashes. Windows only: elsewhere the system hangs up on them by itself.
#![cfg(windows)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};
use std::{env, fs};

use cli_workspaces::pty::{Pty, Size, SpawnSpec};

/// The directory in which `stand_in` starts its shell.
const SHELL_DIR: &str = "CLIWS_TEST_SHELL_DIR";

/// No test: `a_shell_that_is_still_starting_ends_too` runs this one in a
/// process of its own, in place of cliws-app or `cliws tui`, and kills it.
#[test]
fn stand_in() {
    let Some(cwd) = env::var_os(SHELL_DIR).map(PathBuf::from) else {
        return;
    };
    let shell = SpawnSpec {
        program: env::var_os("COMSPEC").unwrap().into(),
        args: vec![],
        cwd,
        env: vec![],
    };
    let _pty = Pty::spawn(&shell, Size::new(24, 80), None, |_| {}).unwrap();
    println!("[shell started]");
    sleep(Duration::from_secs(60));
}

/// A program keeps the directory it runs in from being deleted.
fn in_use(dir: &Path) -> bool {
    dir.exists() && fs::remove_dir(dir).is_err()
}

#[test]
fn a_shell_that_is_still_starting_ends_too() {
    let temp = tempfile::tempdir().unwrap();
    // A shell needs a few milliseconds to come up, on a busy computer seconds.
    let killed: Vec<(PathBuf, u32)> = (1..=8)
        .map(|ms| {
            let dir = temp.path().join(format!("killed after {ms} ms"));
            fs::create_dir(&dir).unwrap();
            let mut app = Command::new(env::current_exe().unwrap())
                .args(["--exact", "stand_in", "--nocapture"])
                .env(SHELL_DIR, &dir)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let said = BufReader::new(app.stdout.take().unwrap()).lines();
            let started = said
                .map_while(Result::ok)
                .any(|line| line.contains("[shell started]"));
            assert!(started);
            sleep(Duration::from_millis(ms));
            app.kill().unwrap();
            app.wait().unwrap();
            (dir, app.id())
        })
        .collect();

    // Windows gives a program 5 seconds to end by itself.
    let deadline = Instant::now() + Duration::from_secs(10);
    while killed.iter().any(|(dir, _)| in_use(dir)) && Instant::now() < deadline {
        sleep(Duration::from_millis(100));
    }
    let left: Vec<_> = killed.iter().filter(|(dir, _)| in_use(dir)).collect();
    for (_, app) in &left {
        // Don't leave them on the computer of whoever runs the tests.
        let end = format!(
            "Get-CimInstance Win32_Process -Filter \"Name='cmd.exe' AND ParentProcessId={app}\" \
             | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force }}"
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-Command", &end])
            .status();
    }
    let left: Vec<_> = left.iter().map(|(dir, _)| dir.file_name()).collect();
    assert!(left.is_empty(), "still running: {left:?}");
}
