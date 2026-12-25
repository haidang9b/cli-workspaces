//! One adapter per CLI. Every tool-specific fact (binary name, where it keeps
//! config and sessions, how to resume) lives in its adapter and nowhere else.
//!
//! Adapters describe the tools. They never read or touch a tool's login
//! credentials, and `known_paths` must never list a credential file.

mod claude;
mod codex;
mod copilot;
mod gemini;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::history::SavedSession;
use crate::paths::Paths;

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum ToolId {
    Claude,
    Copilot,
    Gemini,
    Codex,
}

impl ToolId {
    pub fn as_str(self) -> &'static str {
        match self {
            ToolId::Claude => "claude",
            ToolId::Copilot => "copilot",
            ToolId::Gemini => "gemini",
            ToolId::Codex => "codex",
        }
    }
}

impl fmt::Display for ToolId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PathKind {
    File,
    Dir,
}

/// A config or session location a tool uses, shown by `doctor`.
#[derive(Debug, Clone, Serialize)]
pub struct KnownPath {
    pub label: &'static str,
    pub path: PathBuf,
    pub kind: PathKind,
}

impl KnownPath {
    pub fn file(label: &'static str, path: PathBuf) -> Self {
        Self {
            label,
            path,
            kind: PathKind::File,
        }
    }

    pub fn dir(label: &'static str, path: PathBuf) -> Self {
        Self {
            label,
            path,
            kind: PathKind::Dir,
        }
    }
}

pub trait Adapter: Send + Sync {
    fn id(&self) -> ToolId;

    /// Human-readable name, e.g. "Claude Code".
    fn display_name(&self) -> &'static str;

    /// The command name looked up on PATH, e.g. "claude".
    fn binary_name(&self) -> &'static str {
        self.id().as_str()
    }

    /// Config and session locations. Never credential files.
    fn known_paths(&self, paths: &Paths) -> Vec<KnownPath>;

    /// The tool's official env vars for an API key or token. CLI Workspaces never
    /// stores these; it uses the list only to refuse them in profiles.
    fn api_key_vars(&self) -> &'static [&'static str];

    /// The tool's official env var for using a different config dir, if it has
    /// one. Profiles use it to keep separate accounts apart; each one logs in
    /// through the tool's own login flow.
    fn config_dir_var(&self) -> Option<&'static str>;

    /// Whether that dir is known to hold its login too. Only then can a profile
    /// have a `config_dir`: else two of them would look like two accounts and
    /// be one.
    fn config_dir_has_login(&self) -> bool {
        self.config_dir_var().is_some()
    }

    /// The tool's official env var for using another home dir, if it has one:
    /// its config dir is then in there, under its usual name.
    fn home_dir_var(&self) -> Option<&'static str> {
        None
    }

    /// The config dir it uses when the env var `var` says `value`, or `None` if
    /// that variable has nothing to do with it.
    fn config_dir_from(&self, var: &str, value: &Path) -> Option<PathBuf> {
        // Windows doesn't care about the case of a variable's name.
        let is = |own: Option<&str>| own.is_some_and(|own| own.eq_ignore_ascii_case(var));
        if is(self.config_dir_var()) {
            Some(value.to_owned())
        } else {
            is(self.home_dir_var()).then(|| value.join(self.config_dir_name()))
        }
    }

    /// The other way around: the env var that makes it use `config_dir`, and
    /// its value.
    fn env_for_config_dir(&self, config_dir: &Path) -> Option<(&'static str, PathBuf)> {
        if let Some(var) = self.config_dir_var() {
            return Some((var, config_dir.to_owned()));
        }
        Some((self.home_dir_var()?, config_dir.parent()?.to_owned()))
    }

    /// The name of its config dir in the home dir, e.g. `.claude`.
    fn config_dir_name(&self) -> &'static str;

    /// The file in its config dir with the user's instructions for all projects.
    /// Config sync writes its shared part there.
    fn instructions_file(&self) -> Option<&'static str> {
        None
    }

    /// The file next to it that this tool reads instead, when it isn't empty.
    fn instructions_override(&self) -> Option<&'static str> {
        None
    }

    /// Files that hold, or may hold, its login: how their names start, in
    /// lower case. Known only to be refused: nothing here ever reads one.
    fn login_files(&self) -> &'static [&'static str];

    /// The saved sessions in one of its config dirs, in no particular order.
    /// Read-only. What can't be read or isn't understood is left out.
    fn saved_sessions(&self, _config_dir: &Path) -> Vec<SavedSession> {
        Vec::new()
    }

    /// Whether `saved_sessions` knows how this tool saves them.
    fn lists_saved_sessions(&self) -> bool {
        false
    }

    /// Whether `resume_spec` knows how this tool goes on with one.
    fn resumes_saved_sessions(&self) -> bool {
        false
    }

    /// The arguments that make this tool go on with `session`, started in its
    /// directory. `None` when it can't, or we don't know how.
    fn resume_spec(&self, _session: &SavedSession) -> Option<Vec<OsString>> {
        None
    }
}

/// Every supported tool, in display order.
pub fn all() -> Vec<Box<dyn Adapter>> {
    vec![
        Box::new(claude::Claude),
        Box::new(copilot::Copilot),
        Box::new(gemini::Gemini),
        Box::new(codex::Codex),
    ]
}

pub fn get(id: ToolId) -> Box<dyn Adapter> {
    match id {
        ToolId::Claude => Box::new(claude::Claude),
        ToolId::Copilot => Box::new(copilot::Copilot),
        ToolId::Gemini => Box::new(gemini::Gemini),
        ToolId::Codex => Box::new(codex::Codex),
    }
}

/// What's in a directory; nothing if it isn't there or can't be read.
fn entries(dir: &Path) -> Vec<PathBuf> {
    match fs::read_dir(dir) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
        Err(err) => {
            if err.kind() != io::ErrorKind::NotFound {
                tracing::debug!(dir = %dir.display(), %err, "skipping saved sessions");
            }
            Vec::new()
        }
    }
}

/// Seconds since the Unix epoch.
fn seconds(timestamp: &str) -> Option<u64> {
    let time = OffsetDateTime::parse(timestamp, &Rfc3339).ok()?;
    time.unix_timestamp().try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_returns_the_matching_adapter() {
        for adapter in all() {
            assert_eq!(get(adapter.id()).id(), adapter.id());
        }
    }

    #[test]
    fn every_adapter_names_its_login_files_in_lower_case() {
        for adapter in all() {
            assert!(!adapter.login_files().is_empty(), "{}", adapter.id());
            assert!(adapter.config_dir_name().starts_with('.'));
            for name in adapter.login_files() {
                assert_eq!(*name, name.to_lowercase(), "names are compared that way");
            }
        }
    }

    #[test]
    fn config_sync_never_writes_a_file_that_may_hold_a_login() {
        let written: Vec<_> = all()
            .iter()
            .filter_map(|adapter| {
                let file = adapter.instructions_file()?;
                let is_login = |login: &&str| file.to_lowercase().starts_with(*login);
                assert!(!adapter.login_files().iter().any(is_login), "{file}");
                assert!(file.ends_with(".md"), "{file}");
                Some((adapter.id(), file))
            })
            .collect();
        assert_eq!(
            written,
            [
                (ToolId::Claude, "CLAUDE.md"),
                (ToolId::Copilot, "copilot-instructions.md"),
                (ToolId::Gemini, "GEMINI.md"),
                (ToolId::Codex, "AGENTS.md"),
            ]
        );
    }

    #[test]
    fn no_adapter_lists_a_credential_file() {
        let paths = Paths::under(std::path::Path::new("root"));
        for adapter in all() {
            for known in adapter.known_paths(&paths) {
                let text = known.path.to_string_lossy().to_lowercase();
                assert!(
                    !text.contains("credential")
                        && !text.contains("token")
                        && !text.contains("auth"),
                    "{} lists a credential-like path: {}",
                    adapter.id(),
                    known.path.display()
                );
            }
        }
    }
}
