//! The terminal sessions of the desktop window.
//!
//! Each session is a real program in a pseudo-terminal (`cli_workspaces::pty::Pty`).
//! Output goes to the window as raw bytes through a Tauri channel, where
//! xterm.js draws it. Input comes back only from what the user types (or
//! xterm.js's standard answers to terminal queries). CLI Workspaces never writes
//! to a session on its own.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use cli_workspaces::pty::{self, Pty, PtyError, Size, SpawnSpec};
use tauri::ipc::{Channel, InvokeResponseBody};

/// Output is gathered for at most this long before it's sent, so a flood of
/// small writes becomes a few large messages.
const BATCH_WINDOW: Duration = Duration::from_millis(4);
const BATCH_MAX: usize = 256 * 1024;

#[derive(Default)]
pub struct Sessions {
    entries: Mutex<HashMap<u64, Entry>>,
    next_id: AtomicU64,
}

struct Entry {
    pty: Pty,
    exit_code: Option<u32>,
}

impl Sessions {
    fn lock(&self) -> MutexGuard<'_, HashMap<u64, Entry>> {
        // A panic while holding the lock leaves the map itself intact.
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Start a session; its output is sent to `output`. Returns its id.
    pub fn open(
        &self,
        spec: &SpawnSpec,
        size: Size,
        node: Option<&Path>,
        output: Channel<InvokeResponseBody>,
    ) -> Result<u64, PtyError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let pty = Pty::spawn(spec, size, node, move |event| {
            if let pty::Event::Output(bytes) = event {
                let _ = tx.send(bytes);
            }
        })?;
        thread::Builder::new()
            .name(format!("session-{id}-output"))
            .spawn(move || forward_output(&rx, &output))
            .map_err(|err| PtyError::Open(err.to_string()))?;
        self.lock().insert(
            id,
            Entry {
                pty,
                exit_code: None,
            },
        );
        Ok(id)
    }

    pub fn write(&self, id: u64, bytes: Vec<u8>) {
        if let Some(entry) = self.lock().get(&id) {
            entry.pty.send(bytes);
        }
    }

    pub fn resize(&self, id: u64, size: Size) {
        if let Some(entry) = self.lock().get(&id) {
            entry.pty.resize(size);
        }
    }

    /// End a session (if it's still running) and forget it.
    pub fn close(&self, id: u64) {
        let entry = self.lock().remove(&id);
        if let Some(mut entry) = entry {
            entry.pty.close();
        }
    }

    pub fn close_all(&self) {
        let entries: Vec<Entry> = self.lock().drain().map(|(_, entry)| entry).collect();
        for mut entry in entries {
            entry.pty.close();
        }
    }

    pub fn running(&self) -> usize {
        self.lock()
            .values()
            .filter(|entry| entry.exit_code.is_none())
            .count()
    }

    /// Sessions whose program ended since the last call, with exit codes.
    /// Their pseudo-terminals are released; the window keeps showing the output.
    pub fn take_exits(&self) -> Vec<(u64, u32)> {
        let mut exits = Vec::new();
        for (id, entry) in self.lock().iter_mut() {
            if entry.exit_code.is_none()
                && let Some(code) = entry.pty.try_wait()
            {
                entry.exit_code = Some(code);
                entry.pty.close();
                exits.push((*id, code));
            }
        }
        exits
    }
}

/// Send output to the window in batches, until the session's output ends
/// or the window stops listening.
fn forward_output(rx: &mpsc::Receiver<Vec<u8>>, output: &Channel<InvokeResponseBody>) {
    while let Ok(mut batch) = rx.recv() {
        let deadline = Instant::now() + BATCH_WINDOW;
        while batch.len() < BATCH_MAX {
            let left = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left) {
                Ok(more) => batch.extend_from_slice(&more),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
            }
        }
        if output.send(InvokeResponseBody::Raw(batch)).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::sync::Arc;

    fn echo_spec(text: &str) -> SpawnSpec {
        let (program, args): (PathBuf, Vec<OsString>) = if cfg!(windows) {
            (
                std::env::var_os("COMSPEC")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe")),
                vec!["/d".into(), "/c".into(), format!("echo {text}").into()],
            )
        } else {
            (
                PathBuf::from("/bin/sh"),
                vec!["-c".into(), format!("echo {text}").into()],
            )
        };
        SpawnSpec {
            program,
            args,
            cwd: std::env::temp_dir(),
            env: vec![],
        }
    }

    #[test]
    fn output_reaches_the_channel_and_exits_are_reported() {
        let received = Arc::new(Mutex::new(Vec::<u8>::new()));
        let sink = received.clone();
        let sessions = Arc::new(Sessions::default());
        let terminal = sessions.clone();
        let channel = Channel::new(move |body| {
            if let InvokeResponseBody::Raw(bytes) = body {
                // Play xterm.js's part: Windows' console asks where the cursor is
                // before it starts, and waits for the answer.
                if bytes.windows(4).any(|w| w == b"\x1b[6n") {
                    terminal.write(1, b"\x1b[1;1R".to_vec());
                }
                sink.lock().unwrap().extend(bytes);
            }
            Ok(())
        });
        let id = sessions
            .open(
                &echo_spec("desktop-pty-ok"),
                Size::new(10, 60),
                None,
                channel,
            )
            .unwrap();

        let deadline = Instant::now() + Duration::from_secs(20);
        let mut exited = None;
        while Instant::now() < deadline && exited.is_none() {
            thread::sleep(Duration::from_millis(100));
            exited = sessions.take_exits().into_iter().find(|(i, _)| *i == id);
        }
        assert_eq!(exited.map(|(_, code)| code), Some(0));
        assert_eq!(sessions.running(), 0);

        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            let text = String::from_utf8_lossy(&received.lock().unwrap()).into_owned();
            if text.contains("desktop-pty-ok") {
                sessions.close(id);
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!(
            "output never arrived: {:?}",
            String::from_utf8_lossy(&received.lock().unwrap())
        );
    }
}
