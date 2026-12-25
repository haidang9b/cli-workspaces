//! Every filesystem root CLI Workspaces uses.
//!
//! Nothing else in the crate reads `HOME`, `PATH` or the platform dirs directly.
//! That way tests can point everything at a temp dir with [`Paths::under`] and
//! never touch the real `~/.claude`, `~/.gemini` and so on.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::adapters::{self, Adapter, ToolId};
use crate::config::Profile;

const APP: &str = "cli-workspaces";

#[derive(Debug, Clone)]
pub struct Paths {
    /// The user's home dir. Tool dirs such as `~/.claude` hang off it.
    pub home: PathBuf,
    /// Our own config dir: `%APPDATA%\cli-workspaces` on Windows.
    pub config_dir: PathBuf,
    /// Our data dir (logs, backups, indexes): `%LOCALAPPDATA%\cli-workspaces` on Windows.
    pub data_dir: PathBuf,
    /// The PATH used to find tool binaries.
    pub search_path: Option<OsString>,
    /// Working directory for relative lookups.
    pub cwd: PathBuf,
    /// Config dirs the user gave the tools through their own env vars, such as
    /// `CODEX_HOME`.
    pub tool_dirs: Vec<(ToolId, PathBuf)>,
}

impl Paths {
    /// The real paths for the current user. If `CLIWS_HOME` is set,
    /// CLI Workspaces keeps its own config and data under it instead (portable
    /// installs, trying things out). The CLIs' own folders are never moved.
    pub fn from_env() -> Result<Self> {
        let base = directories::BaseDirs::new().context("could not find the home directory")?;
        let (config_dir, data_dir) = match std::env::var_os("CLIWS_HOME") {
            Some(root) if !root.is_empty() => {
                let root = PathBuf::from(root);
                (root.join("config"), root.join("data"))
            }
            _ => (base.config_dir().join(APP), base.data_local_dir().join(APP)),
        };
        let cwd = std::env::current_dir().context("could not read the current directory")?;
        Ok(Self {
            home: base.home_dir().to_path_buf(),
            config_dir,
            data_dir,
            search_path: std::env::var_os("PATH"),
            tool_dirs: tool_dirs(&cwd, |var| std::env::var_os(var)),
            cwd,
        })
    }

    /// Paths rooted entirely inside `root`, for tests. Binaries are searched
    /// only in `root/bin`.
    pub fn under(root: &Path) -> Self {
        Self {
            home: root.join("home"),
            config_dir: root.join("config"),
            data_dir: root.join("data"),
            search_path: Some(root.join("bin").into_os_string()),
            cwd: root.to_path_buf(),
            tool_dirs: Vec::new(),
        }
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    /// Our own config file (profiles, workspaces, settings).
    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    /// Machine-written state, such as when each workspace was last used.
    pub fn state_file(&self) -> PathBuf {
        self.data_dir.join("state.json")
    }

    /// The shared files: what config sync writes into every CLI's own.
    pub fn shared_dir(&self) -> PathBuf {
        self.config_dir.join("shared")
    }

    /// Which MCP servers config sync wrote.
    pub fn sync_file(&self) -> PathBuf {
        self.data_dir.join("sync.json")
    }

    /// Copies of the files config sync changed, as they were before.
    pub fn backups_dir(&self) -> PathBuf {
        self.data_dir.join("backups")
    }

    /// The config dir that the user's own env var gives a tool, if it's set.
    pub fn tool_dir_from_env(&self, tool: ToolId) -> Option<&Path> {
        let mut dirs = self.tool_dirs.iter();
        dirs.find(|(of, _)| *of == tool).map(|(_, dir)| &**dir)
    }

    /// The config dir a tool uses when no profile says otherwise: the one its
    /// own env var names, or the one in the home dir.
    pub fn tool_config_dir(&self, adapter: &dyn Adapter) -> PathBuf {
        self.tool_dir_from_env(adapter.id())
            .map_or_else(|| self.in_home(adapter.config_dir_name()), Path::to_owned)
    }

    /// The config dir that a profile gives its tool, or `None` when it's the
    /// usual one. A relative one is another directory each time: this is the
    /// one that `cliws run` would give it from here.
    pub fn profile_config_dir(&self, profile: &Profile) -> Option<PathBuf> {
        let started_in = profile.cwd.as_deref().unwrap_or(Path::new(""));
        Some(self.cwd.join(started_in).join(profile.own_tool_dir()?))
    }

    /// A path under the home dir, written with `/` separators: `in_home(".claude/settings.json")`.
    pub fn in_home(&self, relative: &str) -> PathBuf {
        relative
            .split('/')
            .filter(|part| !part.is_empty())
            .fold(self.home.clone(), |path, part| path.join(part))
    }
}

/// The config dirs named by the tools' own env vars. They hold a path, never a secret.
fn tool_dirs(cwd: &Path, env: impl Fn(&str) -> Option<OsString>) -> Vec<(ToolId, PathBuf)> {
    adapters::all()
        .iter()
        .filter_map(|adapter| {
            let set = |var| env(var).filter(|dir| !dir.is_empty());
            let dir = adapter.config_dir_var().and_then(set).or_else(|| {
                let home = adapter.home_dir_var().and_then(set)?;
                Some(Path::new(&home).join(adapter.config_dir_name()).into())
            })?;
            Some((adapter.id(), cwd.join(dir)))
        })
        .collect()
}

/// `canonicalize` on Windows returns `\\?\D:\...`; people and tools expect `D:\...`.
pub fn strip_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path,
    }
}

/// A path to compare: resolved when it exists, and without regard to case on Windows.
pub fn comparable(path: &Path) -> PathBuf {
    let path = path
        .canonicalize()
        .map(strip_verbatim)
        .unwrap_or_else(|_| path.to_owned());
    comparable_as_is(&path)
}

/// The same without looking at the disk: for a path that may be on a drive or
/// a server that isn't there, which can take long to answer.
pub fn comparable_as_is(path: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().replace('/', "\\").to_lowercase())
    } else {
        path.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_home_joins_each_segment() {
        let paths = Paths::under(Path::new("root"));
        assert_eq!(
            paths.in_home(".claude/settings.json"),
            Path::new("root")
                .join("home")
                .join(".claude")
                .join("settings.json")
        );
    }

    #[test]
    fn under_keeps_everything_inside_root() {
        let root = Path::new("root");
        let paths = Paths::under(root);
        for dir in [&paths.home, &paths.config_dir, &paths.data_dir, &paths.cwd] {
            assert!(
                dir.starts_with(root),
                "{} escaped the test root",
                dir.display()
            );
        }
    }

    #[test]
    fn a_tools_own_variable_says_where_its_config_dir_is() {
        let cwd = Path::new("cwd");
        let set = |name: &str, dir: &str| {
            tool_dirs(cwd, |var| (var == name).then(|| OsString::from(dir)))
        };
        let work = cwd.join("work");
        assert_eq!(
            set("CLAUDE_CONFIG_DIR", "work"),
            [(ToolId::Claude, work.clone())]
        );
        assert_eq!(
            set("COPILOT_HOME", "work"),
            [(ToolId::Copilot, work.clone())]
        );
        // Gemini CLI's names a home dir, and it makes its own in there.
        assert_eq!(
            set("GEMINI_CLI_HOME", "work"),
            [(ToolId::Gemini, work.join(".gemini"))]
        );
        assert_eq!(set("GEMINI_CLI_HOME", ""), []);
    }
}
