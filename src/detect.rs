//! Find a tool's binary on PATH and ask it for its version.
//!
//! This only runs `<tool> --version`, the same as a user would by hand.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::paths::Paths;

/// How long `<tool> --version` may take. Node-based CLIs (Gemini, Copilot)
/// can need 15+ seconds on a cold start.
pub const VERSION_TIMEOUT: Duration = Duration::from_secs(30);

/// Find `name` on the search path in `paths`.
///
/// On Windows this honors PATHEXT, so it finds npm shims like `gemini.cmd`. It
/// skips extensionless files, because npm also drops a `gemini` shell script
/// next to `gemini.cmd` that Windows can't run.
pub fn find_binary(name: &str, paths: &Paths) -> Option<PathBuf> {
    let candidates = which::which_in_all(name, paths.search_path.as_ref(), &paths.cwd).ok()?;
    candidates
        .into_iter()
        .find(|candidate| !cfg!(windows) || candidate.extension().is_some())
}

/// Run `<binary> --version` and return the first non-empty line of its output.
/// Returns `None` if it fails, prints nothing, or takes longer than `timeout`.
pub fn read_version(binary: &Path, timeout: Duration) -> Option<String> {
    let mut command = Command::new(binary);
    command.arg("--version");
    let output = capture(command, timeout)?;
    output
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

/// From the desktop app (which has no console) every git call would otherwise
/// flash a console window. Output still comes through the pipes.
pub(crate) fn no_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Run `command` and return its stdout if it exits successfully within `timeout`.
///
/// stdout is read on its own thread while we wait, so a chatty command can't
/// fill the pipe and hang. On timeout the process is killed.
pub fn capture(mut command: Command, timeout: Duration) -> Option<String> {
    let program = command.get_program().to_string_lossy().into_owned();
    no_window(&mut command);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| tracing::debug!(%program, %err, "failed to start"))
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut text = String::new();
        stdout.read_to_string(&mut text).map(|_| text)
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            Ok(None) | Err(_) => {
                tracing::warn!(%program, "timed out");
                // Best effort: the process may already be gone.
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let text = reader.join().ok()?.ok()?;
    status.success().then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a fake tool into `bin` that prints `version` for `--version`.
    fn fake_tool(bin: &Path, name: &str, version: &str) {
        std::fs::create_dir_all(bin).unwrap();
        if cfg!(windows) {
            std::fs::write(
                bin.join(format!("{name}.cmd")),
                format!("@echo {version}\r\n"),
            )
            .unwrap();
            // The extensionless shell script npm also creates; it must be skipped.
            std::fs::write(bin.join(name), "#!/bin/sh\necho wrong\n").unwrap();
        } else {
            let script = bin.join(name);
            std::fs::write(&script, format!("#!/bin/sh\necho '{version}'\n")).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
    }

    #[test]
    fn finds_a_tool_and_reads_its_version() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        fake_tool(&tmp.path().join("bin"), "faketool", "9.9.9 (Fake Tool)");

        let binary = find_binary("faketool", &paths).expect("fake tool should be found");
        if cfg!(windows) {
            assert_eq!(binary.extension().unwrap(), "cmd");
        }
        assert_eq!(
            read_version(&binary, VERSION_TIMEOUT).as_deref(),
            Some("9.9.9 (Fake Tool)")
        );
    }

    #[test]
    fn missing_tool_is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        assert_eq!(find_binary("definitely-not-installed", &paths), None);
    }
}
