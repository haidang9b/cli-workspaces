//! Runs the user's own git and hands back what it printed, or why it failed.
//!
//! Every git call of the review panel goes through [`Git`]. It never opens a
//! prompt, an editor or a console window, never passes `--force`, and cleans
//! credentials out of git's messages before anyone sees them.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::detect;
use crate::paths;

/// Reading: status, diffs, history.
const READ_TIMEOUT: Duration = Duration::from_secs(20);
/// Staging, committing (hooks can be slow), checking out a worktree, and the network.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Most output kept from one call. A longer one is cut there.
const OUTPUT_LIMIT: usize = 8 * 1024 * 1024;
/// Most characters of git's own message to show.
const MESSAGE_LIMIT: usize = 2000;
/// How long to wait for the last output after git has ended (something it
/// started in the background can keep the pipe open).
const DRAIN: Duration = Duration::from_secs(2);

/// Set by git for its hooks. Inherited, they'd point our calls at another repository.
const REPO_VARS: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_PREFIX",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_NAMESPACE",
];

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("git isn't installed, or isn't on your PATH")]
    NotInstalled,
    #[error("{} isn't in a git repository", .0.display())]
    NotARepo(PathBuf),
    #[error("couldn't start git: {0}")]
    Start(std::io::Error),
    #[error("git took longer than {} seconds and was stopped", .0.as_secs())]
    TimedOut(Duration),
    /// git's own message, without credentials.
    #[error("{0}")]
    Failed(String),
    /// Something we won't do.
    #[error("{0}")]
    Refused(String),
    #[error("{0}: {1}")]
    File(String, std::io::Error),
}

pub type Result<T> = std::result::Result<T, GitError>;

pub(super) fn refuse<T>(why: impl Into<String>) -> Result<T> {
    Err(GitError::Refused(why.into()))
}

/// git, working in one repository.
#[derive(Debug, Clone)]
pub struct Git {
    bin: PathBuf,
    root: PathBuf,
    /// Where git keeps this worktree's own state. `None` for [`Git::new`].
    git_dir: Option<PathBuf>,
}

/// What one call printed.
#[derive(Debug, Default)]
pub(super) struct Output {
    pub stdout: Vec<u8>,
    /// There was more than [`OUTPUT_LIMIT`]; the rest was dropped.
    pub truncated: bool,
}

impl Output {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// The parts of `-z` output, without the empty one after the last NUL.
    pub fn fields(&self) -> Vec<String> {
        let mut fields: Vec<String> = self
            .stdout
            .split(|byte| *byte == 0)
            .map(|field| String::from_utf8_lossy(field).into_owned())
            .collect();
        if fields.last().is_some_and(String::is_empty) {
            fields.pop();
        }
        fields
    }
}

impl Git {
    pub(super) fn new(bin: PathBuf, root: PathBuf) -> Self {
        Self {
            bin,
            root,
            git_dir: None,
        }
    }

    /// The repository containing `dir`.
    pub fn open(bin: &Path, dir: &Path) -> Result<Self> {
        let here = Self {
            bin: bin.to_owned(),
            root: dir.to_owned(),
            git_dir: None,
        };
        let answer = here
            .read(&["rev-parse", "--show-toplevel", "--absolute-git-dir"])
            .map_err(|err| match err {
                GitError::Failed(_) => GitError::NotARepo(dir.to_owned()),
                other => other,
            })?;
        let answer = answer.text();
        let mut lines = answer.lines();
        let root = PathBuf::from(lines.next().unwrap_or_default());
        let git_dir = lines.next().map(PathBuf::from);
        let root = root
            .canonicalize()
            .map(paths::strip_verbatim)
            .unwrap_or(root);
        Ok(Self {
            root,
            git_dir,
            ..here
        })
    }

    /// The repository's top folder. Paths from git are relative to it.
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(super) fn bin(&self) -> &Path {
        &self.bin
    }

    pub(super) fn git_dir(&self) -> Option<&Path> {
        self.git_dir.as_deref()
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.bin);
        for name in REPO_VARS {
            command.env_remove(name);
        }
        command.arg("-C").arg(&self.root);
        command
    }

    /// A command that only reads. It takes no locks, so it can't get in the way
    /// of git commands the user or a CLI is running.
    pub(super) fn read(&self, args: &[&str]) -> Result<Output> {
        let mut command = self.command();
        command
            .args(["--no-optional-locks", "--literal-pathspecs"])
            .args(["-c", "core.quotePath=false", "-c", "color.ui=false"])
            .args(args);
        run(command, None, READ_TIMEOUT)
    }

    /// Like [`read`](Self::read), for commands that end with 1 to say "none"
    /// (`grep`, `check-ignore`), and with pathspecs that may use magic.
    pub(super) fn ask(&self, args: &[&str], stdin: Option<Vec<u8>>) -> Result<Output> {
        let mut command = self.command();
        command
            .args(["--no-optional-locks"])
            .args(["-c", "core.quotePath=false", "-c", "color.ui=false"])
            .args(args);
        let ended = finish(command, stdin, READ_TIMEOUT)?;
        if ended.code == Some(1) && ended.output.stdout.is_empty() && ended.errors.is_empty() {
            return Ok(ended.output);
        }
        ended.into_result()
    }

    /// A command that changes something, exactly as if typed in a terminal:
    /// the user's hooks and settings apply. `stdin` is what it reads.
    pub(super) fn write(&self, args: &[&str], stdin: Option<Vec<u8>>) -> Result<Output> {
        self.attempt(args, stdin)?.into_result()
    }

    /// Like [`write`](Self::write), for when it matters why git refused.
    pub(super) fn attempt(&self, args: &[&str], stdin: Option<Vec<u8>>) -> Result<Ended> {
        let mut command = self.command();
        command
            // Fail instead of waiting for an answer nobody can give: there's no terminal here.
            // Credential managers with their own window still work.
            .env("GIT_TERMINAL_PROMPT", "0")
            // Nor for an editor: `:` is git's name for "keep the message as it is".
            .env("GIT_EDITOR", ":")
            .env("GIT_SEQUENCE_EDITOR", ":")
            // Some answers can only be told apart by their text.
            .env("LANGUAGE", "en")
            .args(args);
        finish(command, stdin, WRITE_TIMEOUT)
    }

    /// A command that changes the index or files for exactly `paths`. They go
    /// through stdin, so any number fits, and `*` or `[` in a name means itself.
    pub(super) fn write_paths(&self, args: &[&str], paths: &[String]) -> Result<Output> {
        let mut all = vec!["--literal-pathspecs"];
        all.extend_from_slice(args);
        all.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        let mut stdin = Vec::new();
        for path in paths {
            stdin.extend_from_slice(path.as_bytes());
            stdin.push(0);
        }
        self.write(&all, Some(stdin))
    }

    /// The full id of the commit `name` stands for, or `None` if there's no such commit.
    pub(super) fn commit_id(&self, name: &str) -> Result<Option<String>> {
        if name.is_empty() || name.starts_with('-') || name.contains(char::is_control) {
            return refuse(format!("{name:?} isn't a branch or commit"));
        }
        let spec = format!("{name}^{{commit}}");
        match self.read(&["rev-parse", "--verify", "--quiet", &spec]) {
            Ok(output) => Ok(Some(output.text().trim().to_owned()).filter(|id| !id.is_empty())),
            Err(GitError::Failed(_)) => Ok(None),
            Err(err) => Err(err),
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A poisoned buffer still holds the bytes read so far.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Copies a pipe into a buffer on its own thread, up to `limit` bytes.
struct Collector {
    bytes: Arc<Mutex<Vec<u8>>>,
    full: Arc<AtomicBool>,
    thread: thread::JoinHandle<()>,
}

impl Collector {
    fn start(mut pipe: impl Read + Send + 'static, limit: usize) -> Self {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let full = Arc::new(AtomicBool::new(false));
        let (to, is_full) = (Arc::clone(&bytes), Arc::clone(&full));
        let thread = thread::spawn(move || {
            let mut chunk = [0_u8; 16 * 1024];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                let mut bytes = lock(&to);
                let room = limit - bytes.len();
                bytes.extend_from_slice(&chunk[..n.min(room)]);
                if n > room {
                    is_full.store(true, Ordering::SeqCst);
                    break;
                }
            }
        });
        Self {
            bytes,
            full,
            thread,
        }
    }

    fn is_full(&self) -> bool {
        self.full.load(Ordering::SeqCst)
    }

    /// Everything read, waiting at most until `deadline` for the end.
    fn finish(self, deadline: Instant) -> Vec<u8> {
        while !self.thread.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        std::mem::take(&mut *lock(&self.bytes))
    }
}

/// End a git we don't want to wait for. Best effort: it may already be gone.
fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// How a call ended.
pub(super) struct Ended {
    output: Output,
    /// `None` when we stopped it, because it printed more than we keep.
    code: Option<i32>,
    /// What it printed on stderr.
    pub errors: String,
}

impl Ended {
    pub fn into_result(self) -> Result<Output> {
        if self.output.truncated || self.code == Some(0) {
            return Ok(self.output);
        }
        // Some failures ("nothing to commit", many hooks) are printed on stdout.
        let message = if self.errors.trim().is_empty() {
            self.output.text()
        } else {
            self.errors
        };
        Err(GitError::Failed(tidy_message(&message)))
    }
}

fn run(command: Command, stdin: Option<Vec<u8>>, timeout: Duration) -> Result<Output> {
    finish(command, stdin, timeout)?.into_result()
}

fn finish(mut command: Command, stdin: Option<Vec<u8>>, timeout: Duration) -> Result<Ended> {
    detect::no_window(&mut command);
    let mut child = command
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(GitError::Start)?;
    if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
        // On its own thread: git may print before it has read everything. If it
        // ends early the write fails, and its exit code says why.
        thread::spawn(move || {
            let _ = pipe.write_all(&bytes);
        });
    }
    let collect = |pipe: Option<Box<dyn Read + Send>>, limit| {
        Collector::start(pipe.unwrap_or_else(|| Box::new(std::io::empty())), limit)
    };
    let stdout = collect(child.stdout.take().map(|p| Box::new(p) as _), OUTPUT_LIMIT);
    let stderr = collect(child.stderr.take().map(|p| Box::new(p) as _), OUTPUT_LIMIT);

    let deadline = Instant::now() + timeout;
    let code = loop {
        if stdout.is_full() {
            stop(&mut child);
            break None;
        }
        if Instant::now() >= deadline {
            stop(&mut child);
            return Err(GitError::TimedOut(timeout));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) => thread::sleep(Duration::from_millis(5)),
            Err(err) => return Err(GitError::Start(err)),
        }
    };
    let drained = Instant::now() + DRAIN;
    let truncated = stdout.is_full();
    Ok(Ended {
        output: Output {
            stdout: stdout.finish(drained),
            truncated,
        },
        code,
        errors: String::from_utf8_lossy(&stderr.finish(drained)).into_owned(),
    })
}

/// git's message for people: no credentials, no color codes, not endless.
fn tidy_message(message: &str) -> String {
    let message = scrub(message.trim());
    // Progress ("Writing objects: 10%\r...") rewrites its line: keep the last state.
    let lines: Vec<&str> = message
        .lines()
        .map(|line| line.trim_end().rsplit('\r').next().unwrap_or(""))
        .collect();
    let text = lines.join("\n");
    if text.is_empty() {
        return "git failed without saying why".to_owned();
    }
    let count = text.chars().count();
    if count <= MESSAGE_LIMIT {
        return text;
    }
    // The reason is usually at the end.
    let tail: String = text.chars().skip(count - MESSAGE_LIMIT).collect();
    format!("…{tail}")
}

/// `text` with the user name, password or token taken out of every URL in it
/// (`https://me:token@host/x` -> `https://host/x`).
pub fn scrub(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (before, after) = rest.split_at(at + 3);
        clean.push_str(before);
        let end = after
            .find(|c: char| c == '/' || c.is_whitespace() || matches!(c, '\'' | '"' | '<' | '>'))
            .unwrap_or(after.len());
        let authority = &after[..end];
        clean.push_str(
            authority
                .rsplit_once('@')
                .map_or(authority, |(_, host)| host),
        );
        rest = &after[end..];
    }
    clean.push_str(rest);
    clean
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_removes_credentials_from_urls() {
        let text = "fatal: unable to access 'https://me:ghp_SECRET@github.com/o/r.git/': 403\n\
                    see https://token@host/x and ssh://git@h/y, mail a@b.c";
        let clean = scrub(text);
        assert!(
            !clean.contains("SECRET") && !clean.contains("token@"),
            "{clean}"
        );
        assert!(clean.contains("'https://github.com/o/r.git/'"));
        assert!(clean.contains("https://host/x"));
        assert!(clean.contains("a@b.c"), "only URLs are touched");
        assert_eq!(scrub("no urls"), "no urls");
        assert_eq!(scrub("ends://"), "ends://");
    }

    #[test]
    fn messages_keep_the_last_progress_state_and_the_end() {
        assert_eq!(
            tidy_message("Writing: 10%\rWriting: 100%\nerror: no\n"),
            "Writing: 100%\nerror: no"
        );
        assert_eq!(tidy_message("  \n"), "git failed without saying why");
        let long = format!("{}the reason", "x".repeat(5000));
        let short = tidy_message(&long);
        assert!(short.starts_with('…') && short.ends_with("the reason"));
        assert_eq!(short.chars().count(), MESSAGE_LIMIT + 1);
    }
}
