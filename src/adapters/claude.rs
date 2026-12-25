use super::{Adapter, KnownPath, ToolId};
use crate::paths::Paths;

/// Claude Code (`claude`). Verified on 2.1.345: native `claude.exe` in `~\.local\bin`.
pub struct Claude;

impl Adapter for Claude {
    fn id(&self) -> ToolId {
        ToolId::Claude
    }

    fn display_name(&self) -> &'static str {
        "Claude Code"
    }

    fn known_paths(&self, paths: &Paths) -> Vec<KnownPath> {
        vec![
            KnownPath::file("settings", paths.in_home(".claude/settings.json")),
            KnownPath::file("user state + MCP", paths.in_home(".claude.json")),
            KnownPath::dir("sessions", paths.in_home(".claude/projects")),
        ]
    }

    fn api_key_vars(&self) -> &'static [&'static str] {
        &["ANTHROPIC_API_KEY"]
    }

    fn config_dir_var(&self) -> Option<&'static str> {
        Some("CLAUDE_CONFIG_DIR")
    }

    fn config_dir_name(&self) -> &'static str {
        ".claude"
    }

    /// `.claude.json` can hold an API key, and so can its backups.
    fn login_files(&self) -> &'static [&'static str] {
        &[".credentials.json", ".claude.json"]
    }
}
