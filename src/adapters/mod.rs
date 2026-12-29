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
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::history::SavedSession;
use crate::paths::Paths;
use crate::sync::Server;

/// `entry` with those of `more` that have something in them.
fn with_filled<const N: usize>(mut entry: Value, more: [(&str, Value); N]) -> Value {
    for (key, value) in more {
        let empty = match &value {
            Value::Array(all) => all.is_empty(),
            Value::Object(all) => all.is_empty(),
            Value::Null => true,
            _ => false,
        };
        if !empty {
            entry[key] = value;
        }
    }
    entry
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    Json,
    Toml,
}

/// A settings file of a tool with the user's MCP servers.
pub struct ServersFile {
    /// In its config dir.
    pub name: &'static str,
    pub syntax: Syntax,
    /// What they are under.
    pub key: &'static str,
    /// How the tool wants one written.
    pub entry: fn(&Server) -> Value,
}

/// A tool's own commands for its MCP servers, without its name.
pub struct ServerCommands {
    pub add: fn(&Server) -> Vec<String>,
    /// By the server's name.
    pub remove: fn(&str) -> Vec<String>,
    /// Taking out a server at an address also forgets the sign-in there.
    pub remove_forgets_sign_in: bool,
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

    /// Where it keeps the user's MCP servers. Config sync writes the shared
    /// ones there.
    fn servers_file(&self) -> Option<ServersFile> {
        None
    }

    /// For a tool that keeps them next to the state of the user's account, in a
    /// file we never open. Only shown: the user runs them.
    fn server_commands(&self) -> Option<ServerCommands> {
        None
    }

    /// Names of MCP servers that this tool keeps for itself.
    fn reserved_server_names(&self) -> &'static [&'static str] {
        &[]
    }

    /// How a note starts that this tool writes on the screen by itself while
    /// the user is away. It's no reason to come back, so a session with only
    /// that on its screen isn't waiting.
    fn asides(&self) -> &'static [&'static str] {
        &[]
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
    fn claude_codes_recap_is_an_aside_and_no_aside_is_so_short_that_it_hides_news() {
        assert_eq!(get(ToolId::Claude).asides(), ["※ recap:"]);
        for adapter in all() {
            for aside in adapter.asides() {
                assert_eq!(*aside, aside.trim());
                assert!(aside.chars().count() > 3, "{aside}");
            }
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
                let settings = adapter.servers_file().map(|file| file.name);
                let files: Vec<_> = adapter
                    .instructions_file()
                    .into_iter()
                    .chain(settings)
                    .collect();
                for file in &files {
                    let is_login = |login: &&str| file.to_lowercase().starts_with(*login);
                    assert!(!adapter.login_files().iter().any(is_login), "{file}");
                }
                (!files.is_empty()).then_some((adapter.id(), files))
            })
            .collect();
        assert_eq!(
            written,
            [
                (ToolId::Claude, vec!["CLAUDE.md"]),
                (
                    ToolId::Copilot,
                    vec!["copilot-instructions.md", "mcp-config.json"]
                ),
                (ToolId::Gemini, vec!["GEMINI.md", "settings.json"]),
                (ToolId::Codex, vec!["AGENTS.md", "config.toml"]),
            ]
        );
    }

    /// How `id` wants the servers in `text` written, by name.
    fn entries_for(id: ToolId, text: &str) -> Vec<String> {
        let kind = get(id).servers_file().unwrap();
        crate::sync::servers_in(text)
            .iter()
            .map(|server| (kind.entry)(server).to_string())
            .collect()
    }

    const TWO_SERVERS: &str = r#"
        [mcp_servers.docs]
        url = "https://x.example/mcp"
        bearer_token_env_var = "DOCS_TOKEN"
        env_http_headers = { X-Team = "TEAM" }
        [mcp_servers.issues]
        command = "npx"
        args = ["-y", "issues"]
        env = { LEVEL = "info" }
        env_vars = ["ISSUES_TOKEN"]
    "#;

    #[test]
    fn gemini_gets_a_server_with_its_variables_as_references() {
        assert_eq!(
            entries_for(ToolId::Gemini, TWO_SERVERS),
            [
                r#"{"httpUrl":"https://x.example/mcp","headers":{"Authorization":"Bearer $DOCS_TOKEN","X-Team":"$TEAM"}}"#,
                r#"{"command":"npx","args":["-y","issues"],"env":{"LEVEL":"info","ISSUES_TOKEN":"$ISSUES_TOKEN"}}"#,
            ]
        );
        assert_eq!(
            entries_for(ToolId::Gemini, "[mcp_servers.a]\ncommand = 'a'"),
            [r#"{"command":"a"}"#]
        );
    }

    #[test]
    fn copilot_gets_a_server_with_its_kind_and_all_of_its_tools() {
        assert_eq!(
            entries_for(ToolId::Copilot, TWO_SERVERS),
            [
                r#"{"type":"http","url":"https://x.example/mcp","headers":{"Authorization":"Bearer ${DOCS_TOKEN}","X-Team":"${TEAM}"},"tools":["*"]}"#,
                r#"{"type":"local","command":"npx","args":["-y","issues"],"env":{"LEVEL":"info","ISSUES_TOKEN":"${ISSUES_TOKEN}"},"tools":["*"]}"#,
            ]
        );
        assert_eq!(
            entries_for(ToolId::Copilot, "[mcp_servers.a]\ncommand = 'a'"),
            [r#"{"type":"local","command":"a","args":[],"tools":["*"]}"#]
        );
    }

    #[test]
    fn codex_gets_a_server_as_it_is_shared() {
        assert_eq!(
            entries_for(ToolId::Codex, TWO_SERVERS),
            [
                r#"{"url":"https://x.example/mcp","bearer_token_env_var":"DOCS_TOKEN","env_http_headers":{"X-Team":"TEAM"}}"#,
                r#"{"command":"npx","args":["-y","issues"],"env":{"LEVEL":"info"},"env_vars":["ISSUES_TOKEN"]}"#,
            ]
        );
        assert_eq!(
            entries_for(ToolId::Codex, "[mcp_servers.a]\nurl = 'http://a'"),
            [r#"{"url":"http://a"}"#]
        );
    }

    #[test]
    fn claude_gets_a_command_with_its_variables_as_references() {
        let kind = get(ToolId::Claude).server_commands().unwrap();
        let add: Vec<String> = crate::sync::servers_in(TWO_SERVERS)
            .iter()
            .map(|server| (kind.add)(server).join("|"))
            .collect();
        assert_eq!(
            add,
            [
                "mcp|add|--scope|user|--header|Authorization: Bearer ${DOCS_TOKEN}|--header|\
                 X-Team: ${TEAM}|--transport|http|docs|https://x.example/mcp",
                "mcp|add|--scope|user|--env|LEVEL=info|--env|ISSUES_TOKEN=${ISSUES_TOKEN}|\
                 --transport|stdio|issues|--|npx|-y|issues",
            ]
        );
        let remove = (kind.remove)("docs").join("|");
        assert_eq!(remove, "mcp|remove|--scope|user|docs");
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
