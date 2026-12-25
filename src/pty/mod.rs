//! One terminal session: a real program running in a pseudo-terminal.
//!
//! CLI Workspaces is the terminal here, nothing more. Keys the user presses are
//! written to the program unchanged, and everything the program prints goes
//! into a `vt100` screen that the TUI draws. The only bytes CLI Workspaces writes on
//! its own are the standard answers every terminal gives to a program's
//! queries (cursor position, device attributes); Windows' pseudo-console
//! waits for the cursor-position answer before it starts.
//!
//! Threads: a reader thread per session hands output to `on_event`, and a
//! writer thread writes input, so a busy program can never block the UI.

pub mod shell;
pub mod shim;
mod starting;

use std::ffi::OsString;
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// Lines of history kept per session for scrolling back.
pub const SCROLLBACK_LINES: usize = 2_000;

/// What to start, already resolved: `program` is a full path.
#[derive(Debug, Clone)]
pub struct SpawnSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: Vec<(String, OsString)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub rows: u16,
    pub cols: u16,
}

impl Size {
    pub fn new(rows: u16, cols: u16) -> Self {
        Self {
            rows: rows.max(1),
            cols: cols.max(1),
        }
    }

    fn nonzero(self) -> (NonZeroU16, NonZeroU16) {
        (
            NonZeroU16::new(self.rows).unwrap_or(NonZeroU16::MIN),
            NonZeroU16::new(self.cols).unwrap_or(NonZeroU16::MIN),
        )
    }

    fn pty(self) -> PtySize {
        PtySize {
            rows: self.rows,
            cols: self.cols,
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}

/// Sent from a session's reader thread.
#[derive(Debug)]
pub enum Event {
    Output(Vec<u8>),
    /// The output pipe closed: the program is gone (or about to be).
    Closed,
}

#[derive(Debug, thiserror::Error)]
pub enum PtyError {
    #[error("couldn't open a pseudo-terminal: {0}")]
    Open(String),
    #[error("couldn't start {program}: {reason}")]
    Spawn { program: String, reason: String },
    #[error("start folder {0} doesn't exist")]
    NoFolder(PathBuf),
    #[error(
        "argument {arg:?} can't be passed safely to {program} (a .cmd script); \
         use only letters, digits and - _ . / : = @ , + \\ in its arguments"
    )]
    UnsafeArgument { program: String, arg: String },
}

/// Why a program didn't start. On Windows portable-pty quotes the whole command
/// line first, ``CreateProcessW `...` in cwd `...` failed: why``, and errors get
/// logged: what a saved command runs isn't for the log.
fn without_command_line(reason: &str) -> String {
    let why = reason.rsplit_once("` failed: ").map(|(_, why)| why);
    why.unwrap_or(reason).to_owned()
}

/// A program running in a pseudo-terminal: raw bytes in and out. The desktop
/// app uses this directly (xterm.js does the terminal emulation there); the
/// TUI wraps it in a [`Session`] that keeps a screen.
pub struct Pty {
    io: Option<Io>,
    exit_code: Option<u32>,
}

struct Io {
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    input: mpsc::Sender<Vec<u8>>,
}

impl Pty {
    /// Start `spec` in a new pseudo-terminal. `on_event` runs on the reader
    /// thread. `node` is used to run npm `.cmd` shims directly on Windows.
    pub fn spawn(
        spec: &SpawnSpec,
        size: Size,
        node: Option<&Path>,
        on_event: impl Fn(Event) + Send + 'static,
    ) -> Result<Self, PtyError> {
        if !spec.cwd.is_dir() {
            return Err(PtyError::NoFolder(spec.cwd.clone()));
        }
        let (program, args) = shim::resolve(&spec.program, &spec.args, node)?;
        let pair = native_pty_system()
            .openpty(size.pty())
            .map_err(|err| PtyError::Open(err.to_string()))?;

        let mut command = CommandBuilder::new(&program);
        command.args(&args);
        command.cwd(&spec.cwd);
        if cfg!(unix) {
            command.env("TERM", "xterm-256color");
        }
        for (key, value) in &spec.env {
            command.env(key, value);
        }
        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|err| PtyError::Spawn {
                program: program.display().to_string(),
                reason: without_command_line(&err.to_string()),
            })?;
        starting::guard(child.as_ref());
        // The child holds its own copy of the slave side. Dropping ours lets
        // the reader see end-of-file once the child exits.
        drop(pair.slave);

        let open_err = |err: anyhow::Error| PtyError::Open(err.to_string());
        let mut reader = pair.master.try_clone_reader().map_err(open_err)?;
        let mut writer = pair.master.take_writer().map_err(open_err)?;

        thread::Builder::new()
            .name("pty-reader".into())
            .spawn(move || {
                let mut buf = vec![0u8; 16 * 1024];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => on_event(Event::Output(buf[..n].to_vec())),
                    }
                }
                on_event(Event::Closed);
            })
            .map_err(|err| PtyError::Open(err.to_string()))?;

        let (input, inbox) = mpsc::channel::<Vec<u8>>();
        thread::Builder::new()
            .name("pty-writer".into())
            .spawn(move || {
                for bytes in inbox {
                    if writer
                        .write_all(&bytes)
                        .and_then(|()| writer.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .map_err(|err| PtyError::Open(err.to_string()))?;

        tracing::info!(program = %program.display(), cwd = %spec.cwd.display(), "session started");
        Ok(Self {
            io: Some(Io {
                master: pair.master,
                child,
                input,
            }),
            exit_code: None,
        })
    }

    /// Write input to the program.
    pub fn send(&self, bytes: Vec<u8>) {
        if let Some(io) = &self.io {
            // A closed writer means the program is gone; the exit shows up in `try_wait`.
            let _ = io.input.send(bytes);
        }
    }

    pub fn resize(&self, size: Size) {
        if let Some(io) = &self.io
            && let Err(err) = io.master.resize(size.pty())
        {
            tracing::debug!(%err, "pty resize failed");
        }
    }

    /// The exit code once the program has ended.
    pub fn try_wait(&mut self) -> Option<u32> {
        if self.exit_code.is_none()
            && let Some(io) = &mut self.io
            && let Ok(Some(status)) = io.child.try_wait()
        {
            self.exit_code = Some(status.exit_code());
        }
        self.exit_code
    }

    pub fn is_running(&mut self) -> bool {
        self.io.is_some() && self.try_wait().is_none()
    }

    /// End the program and release the pseudo-terminal. Closing a Windows
    /// pseudo-console can wait for its output to drain, so the release
    /// happens on a background thread.
    pub fn close(&mut self) {
        if let Some(mut io) = self.io.take() {
            if self.exit_code.is_none() {
                let _ = io.child.kill();
            }
            let _ = thread::Builder::new()
                .name("pty-close".into())
                .spawn(move || drop(io));
        }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        self.close();
    }
}

/// A program in a pseudo-terminal plus the screen it has drawn (for the TUI).
pub struct Session {
    parser: vt100::Parser<Responder>,
    pty: Option<Pty>,
}

impl Session {
    /// Start `spec`; see [`Pty::spawn`].
    pub fn spawn(
        spec: &SpawnSpec,
        size: Size,
        node: Option<&Path>,
        on_event: impl Fn(Event) + Send + 'static,
    ) -> Result<Self, PtyError> {
        let pty = Pty::spawn(spec, size, node, on_event)?;
        let mut session = Self::detached(size);
        session.pty = Some(pty);
        Ok(session)
    }

    /// A screen with no program behind it. Used by tests.
    pub fn detached(size: Size) -> Self {
        let (rows, cols) = size.nonzero();
        Self {
            parser: vt100::Parser::new_with_callbacks(
                rows,
                cols,
                SCROLLBACK_LINES,
                Responder::default(),
            ),
            pty: None,
        }
    }

    /// Feed program output into the screen, and answer any terminal queries in it.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.process(bytes);
        let replies = std::mem::take(&mut self.parser.callbacks_mut().replies);
        if !replies.is_empty() {
            self.send(replies);
        }
    }

    /// Write input to the program.
    pub fn send(&mut self, bytes: Vec<u8>) {
        if let Some(pty) = &self.pty {
            pty.send(bytes);
        }
    }

    pub fn resize(&mut self, size: Size) {
        let (rows, cols) = size.nonzero();
        if self.parser.screen().size() == (rows, cols) {
            return;
        }
        self.parser.set_size(rows, cols);
        if let Some(pty) = &self.pty {
            pty.resize(size);
        }
    }

    /// The exit code once the program has ended.
    pub fn try_wait(&mut self) -> Option<u32> {
        self.pty.as_mut().and_then(Pty::try_wait)
    }

    pub fn is_running(&mut self) -> bool {
        self.pty.as_mut().is_some_and(Pty::is_running)
    }

    /// End the program; the screen stays.
    pub fn close(&mut self) {
        if let Some(pty) = &mut self.pty {
            pty.close();
        }
    }

    pub fn screen(&self) -> &vt100::Screen {
        self.parser.screen()
    }

    /// Scroll the view `lines` back into history (0 = live). Returns the
    /// offset actually used, which is capped by the history there is.
    pub fn set_scrollback(&mut self, lines: usize) -> usize {
        let screen = self.parser.screen_mut();
        screen.set_scrollback(lines);
        screen.scrollback()
    }

    /// How many times the program rang the bell.
    pub fn bells(&self) -> u64 {
        self.parser.callbacks().bells
    }

    /// The folder the program last reported as current (OSC 7 or OSC 9;9).
    pub fn reported_cwd(&self) -> Option<&Path> {
        self.parser.callbacks().cwd.as_deref()
    }

    /// The title the program last set (OSC 0 or 2), or "". Untrusted text, but
    /// with control characters removed and at most [`TITLE_MAX`] characters.
    pub fn title(&self) -> &str {
        &self.parser.callbacks().title
    }

    /// How many times the program set its title: tells a redraw when it changed.
    pub fn title_changes(&self) -> u64 {
        self.parser.callbacks().title_changes
    }
}

/// The longest program title kept, in characters.
pub const TITLE_MAX: usize = 256;

/// vt100 callbacks: answers to terminal queries, the bell, the current folder and the title.
#[derive(Debug, Default)]
pub struct Responder {
    replies: Vec<u8>,
    bells: u64,
    cwd: Option<PathBuf>,
    title: String,
    title_changes: u64,
}

impl vt100::Callbacks for Responder {
    fn audible_bell(&mut self, _: &mut vt100::Screen) {
        self.bells += 1;
    }

    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        let clean: String = String::from_utf8_lossy(title)
            .chars()
            .filter(|c| !c.is_control())
            .take(TITLE_MAX)
            .collect();
        if clean != self.title {
            self.title = clean;
            self.title_changes += 1;
        }
    }

    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        _i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let first = params.first().and_then(|p| p.first()).copied();
        match (i1, c, first) {
            // Device status report: "are you OK?"
            (None, 'n', Some(5)) => self.replies.extend_from_slice(b"\x1b[0n"),
            // Cursor position report, 1-based.
            (None, 'n', Some(6)) => {
                let (row, col) = screen.cursor_position();
                self.replies
                    .extend_from_slice(format!("\x1b[{};{}R", row + 1, col + 1).as_bytes());
            }
            // Primary device attributes: a VT100 with advanced video.
            (None, 'c', None | Some(0)) => self.replies.extend_from_slice(b"\x1b[?1;2c"),
            // Secondary device attributes.
            (Some(b'>'), 'c', None | Some(0)) => self.replies.extend_from_slice(b"\x1b[>0;0;0c"),
            _ => {}
        }
    }

    fn unhandled_osc(&mut self, _: &mut vt100::Screen, params: &[&[u8]]) {
        if let Some(dir) = osc_cwd(params) {
            self.cwd = Some(dir);
        }
    }
}

/// The folder in an OSC 7 (`file://host/path`) or OSC 9;9 (`"C:\path"`) report.
fn osc_cwd(params: &[&[u8]]) -> Option<PathBuf> {
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).ok();
    let raw = match params {
        [b"7", rest @ ..] => {
            let url = text(&rest.join(&b';'))?;
            let after_scheme = url.strip_prefix("file://")?;
            let path = &after_scheme[after_scheme.find('/')?..];
            let decoded = percent_decode(path)?;
            // file:///C:/Users -> /C:/Users -> C:/Users
            match decoded.as_bytes() {
                [b'/', drive, b':', ..] if drive.is_ascii_alphabetic() => decoded[1..].to_owned(),
                _ => decoded,
            }
        }
        [b"9", b"9", rest @ ..] => {
            let path = text(&rest.join(&b';'))?;
            path.trim_matches('"').to_owned()
        }
        _ => return None,
    };
    let path = PathBuf::from(raw);
    path.is_absolute().then_some(path)
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn answers_cursor_position_and_device_attribute_queries() {
        let mut session = Session::detached(Size::new(10, 40));
        session.feed(b"ab\r\ncd");
        // No program is attached, so read the replies straight from the responder.
        session.parser.process(b"\x1b[6n\x1b[c\x1b[>c\x1b[5n");
        let replies = String::from_utf8(session.parser.callbacks().replies.clone()).unwrap();
        assert_eq!(replies, "\x1b[2;3R\x1b[?1;2c\x1b[>0;0;0c\x1b[0n");
    }

    #[test]
    fn counts_bells_and_reads_reported_folders() {
        let mut session = Session::detached(Size::new(5, 20));
        session.feed(b"\x07hi\x07");
        assert_eq!(session.bells(), 2);

        let dir = std::env::temp_dir();
        let osc = format!("\x1b]9;9;\"{}\"\x1b\\", dir.display());
        session.feed(osc.as_bytes());
        assert_eq!(session.reported_cwd(), Some(dir.as_path()));
    }

    #[test]
    fn keeps_the_title_the_program_set() {
        let mut session = Session::detached(Size::new(10, 40));
        assert_eq!((session.title(), session.title_changes()), ("", 0));
        session.feed(b"\x1b]0;C:\\WINDOWS\\system32\\cmd.exe\x07");
        assert_eq!(session.title(), "C:\\WINDOWS\\system32\\cmd.exe");
        session.feed(b"\x1b]2;\xe2\x9c\xb3 Fix\x08 the tests\x1b\\");
        assert_eq!(session.title(), "\u{2733} Fix the tests");
        assert_eq!(session.title_changes(), 2);
        // The same title again isn't a change; an icon name alone (OSC 1) isn't a title.
        session.feed("\x1b]2;\u{2733} Fix the tests\x07\x1b]1;icon\x07".as_bytes());
        assert_eq!(session.title_changes(), 2);
        let long = format!("\x1b]2;{}\x07", "x".repeat(TITLE_MAX + 10));
        session.feed(long.as_bytes());
        assert_eq!(session.title().chars().count(), TITLE_MAX);
    }

    #[test]
    fn decodes_osc7_urls() {
        let cwd = |s: &str| osc_cwd(&s.as_bytes().split(|b| *b == b';').collect::<Vec<_>>());
        if cfg!(windows) {
            assert_eq!(
                cwd("7;file://pc/C:/Users/me/my%20app"),
                Some(PathBuf::from("C:/Users/me/my app"))
            );
        } else {
            assert_eq!(
                cwd("7;file://host/home/me/my%20app"),
                Some(PathBuf::from("/home/me/my app"))
            );
        }
        assert_eq!(cwd("7;http://x/y"), None);
        assert_eq!(cwd("2;title"), None);
    }

    #[test]
    fn scrollback_is_capped_by_history() {
        let mut session = Session::detached(Size::new(3, 10));
        for i in 0..10 {
            session.feed(format!("line{i}\r\n").as_bytes());
        }
        assert_eq!(session.set_scrollback(1_000), 8);
        assert_eq!(session.set_scrollback(0), 0);
    }

    /// Start a real program in a real pseudo-terminal and read what it printed.
    #[test]
    fn runs_a_real_program() {
        let (program, args): (PathBuf, Vec<OsString>) = if cfg!(windows) {
            (
                std::env::var_os("COMSPEC")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe")),
                vec!["/d".into(), "/c".into(), "echo cliws-pty-ok".into()],
            )
        } else {
            (
                PathBuf::from("/bin/sh"),
                vec!["-c".into(), "echo cliws-pty-ok".into()],
            )
        };
        let spec = SpawnSpec {
            program,
            args,
            cwd: std::env::temp_dir(),
            env: vec![],
        };
        let (tx, rx) = mpsc::channel();
        let mut session = Session::spawn(&spec, Size::new(10, 60), None, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();

        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(Event::Output(bytes)) => session.feed(&bytes),
                Ok(Event::Closed) => break,
                Err(_) => {}
            }
            if session.screen().contents().contains("cliws-pty-ok") {
                break;
            }
        }
        assert!(
            session.screen().contents().contains("cliws-pty-ok"),
            "screen was: {:?}",
            session.screen().contents()
        );
        session.close();
    }
}
