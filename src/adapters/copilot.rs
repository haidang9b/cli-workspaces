use super::{Adapter, KnownPath, ToolId};
use crate::paths::Paths;

/// GitHub Copilot CLI (`copilot`). Data dir `~/.copilot` verified on this machine;
/// sessions are `session-state/<uuid>/events.jsonl` + `workspace.yaml`.
pub struct Copilot;

impl Adapter for Copilot {
    fn id(&self) -> ToolId {
        ToolId::Copilot
    }

    fn display_name(&self) -> &'static str {
        "GitHub Copilot CLI"
    }

    fn known_paths(&self, paths: &Paths) -> Vec<KnownPath> {
        vec![
            KnownPath::file("settings", paths.in_home(".copilot/settings.json")),
            KnownPath::file("config", paths.in_home(".copilot/config.json")),
            KnownPath::file("MCP servers", paths.in_home(".copilot/mcp-config.json")),
            KnownPath::dir("sessions", paths.in_home(".copilot/session-state")),
        ]
    }

    fn api_key_vars(&self) -> &'static [&'static str] {
        &["GH_TOKEN", "GITHUB_TOKEN"]
    }

    fn config_dir_var(&self) -> Option<&'static str> {
        None
    }

    fn config_dir_name(&self) -> &'static str {
        ".copilot"
    }

    /// Without a keychain, Copilot CLI keeps its token in `config.json`.
    fn login_files(&self) -> &'static [&'static str] {
        &["config.json", "session-store.db"]
    }
}
