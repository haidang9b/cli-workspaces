use super::{Adapter, KnownPath, ToolId};
use crate::paths::Paths;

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

    fn login_files(&self) -> &'static [&'static str] {
        &["auth.json"]
    }
}
