use serde_json::{Value, json};

use super::{Adapter, KnownPath, ServersFile, Syntax, ToolId, with_filled};
use crate::paths::Paths;
use crate::sync::{Server, ServerKind};

/// Codex CLI (`codex`). Not installed on the dev machine yet, so these paths are unverified.
pub struct Codex;

impl Adapter for Codex {
    fn id(&self) -> ToolId {
        ToolId::Codex
    }

    fn display_name(&self) -> &'static str {
        "Codex CLI"
    }

    fn known_paths(&self, paths: &Paths) -> Vec<KnownPath> {
        vec![
            KnownPath::file("config + MCP", paths.in_home(".codex/config.toml")),
            KnownPath::dir("sessions", paths.in_home(".codex/sessions")),
        ]
    }

    fn api_key_vars(&self) -> &'static [&'static str] {
        &["OPENAI_API_KEY"]
    }

    fn config_dir_var(&self) -> Option<&'static str> {
        Some("CODEX_HOME")
    }

    fn config_dir_name(&self) -> &'static str {
        ".codex"
    }

    /// By its docs; not tried.
    fn instructions_file(&self) -> Option<&'static str> {
        Some("AGENTS.md")
    }

    /// In its docs: "Codex uses only the first non-empty file at this level."
    fn instructions_override(&self) -> Option<&'static str> {
        Some("AGENTS.override.md")
    }

    /// By its docs; not tried.
    fn servers_file(&self) -> Option<ServersFile> {
        Some(ServersFile {
            name: "config.toml",
            syntax: Syntax::Toml,
            key: "mcp_servers",
            entry: server_entry,
        })
    }

    fn login_files(&self) -> &'static [&'static str] {
        &["auth.json"]
    }
}

/// The shared file has Codex CLI's own names.
fn server_entry(server: &Server) -> Value {
    match &server.kind {
        ServerKind::Program {
            command,
            args,
            env,
            env_vars,
        } => with_filled(
            json!({"command": command}),
            [
                ("args", json!(args)),
                ("env", json!(env)),
                ("env_vars", json!(env_vars)),
            ],
        ),
        ServerKind::Address {
            url,
            bearer_token_env_var,
            env_http_headers,
        } => with_filled(
            json!({"url": url}),
            [
                ("bearer_token_env_var", json!(bearer_token_env_var)),
                ("env_http_headers", json!(env_http_headers)),
            ],
        ),
    }
}
