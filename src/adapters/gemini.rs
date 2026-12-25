use super::{Adapter, KnownPath, ToolId};
use crate::paths::Paths;

/// Gemini CLI (`gemini`). Verified on 0.32.1: npm shim `gemini.cmd` on Windows,
/// `projects.json` maps a project dir to a slug under `tmp/`.
pub struct Gemini;

impl Adapter for Gemini {
    fn id(&self) -> ToolId {
        ToolId::Gemini
    }

    fn display_name(&self) -> &'static str {
        "Gemini CLI"
    }

    fn known_paths(&self, paths: &Paths) -> Vec<KnownPath> {
        vec![
            KnownPath::file("settings + MCP", paths.in_home(".gemini/settings.json")),
            KnownPath::file("project map", paths.in_home(".gemini/projects.json")),
            KnownPath::dir("sessions", paths.in_home(".gemini/tmp")),
        ]
    }

    fn api_key_vars(&self) -> &'static [&'static str] {
        &["GEMINI_API_KEY"]
    }

    fn config_dir_var(&self) -> Option<&'static str> {
        None
    }

    fn config_dir_name(&self) -> &'static str {
        ".gemini"
    }

    fn login_files(&self) -> &'static [&'static str] {
        &[
            "oauth_creds.json",
            "google_accounts.json",
            "gemini-credentials.json",
            "mcp-oauth-tokens",
        ]
    }
}
