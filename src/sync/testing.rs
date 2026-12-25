//! A home directory for tests, with stand-ins for the CLIs.

use std::fs;
use std::path::{Path, PathBuf};

use super::{Applied, Change, Line, Options, Plan, apply, plan};
use crate::paths::Paths;

pub struct Home {
    _tmp: tempfile::TempDir,
    pub paths: Paths,
}

impl Home {
    /// With only Claude Code installed.
    pub fn new() -> Self {
        Self::with(&["claude"])
    }

    pub fn with(clis: &[&str]) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        let home = Self { _tmp: tmp, paths };
        clis.iter().for_each(|name| home.install(name));
        home
    }

    /// Put a program called `name` on the search path. Nothing starts it.
    pub fn install(&self, name: &str) {
        let file = if cfg!(windows) {
            format!("{name}.cmd")
        } else {
            name.to_owned()
        };
        let file = self.paths.cwd.join("bin").join(file);
        put(&file, "");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    /// Make a symlink, if that's possible here: on Windows it takes a right
    /// that not everyone has.
    pub fn link(&self, to: &Path, link: &Path) -> bool {
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(to, link);
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(to, link);
        if let Err(err) = &made {
            eprintln!("not tested with a symlink, none can be made here: {err}");
        }
        made.is_ok()
    }

    pub fn share(&self, instructions: &str) {
        let file = self.paths.shared_dir().join("instructions.md");
        put(&file, instructions);
    }

    pub fn share_servers(&self, servers: &str) {
        put(&self.paths.shared_dir().join("mcp.toml"), servers);
    }

    pub fn claude_md(&self) -> PathBuf {
        self.paths.in_home(".claude/CLAUDE.md")
    }

    pub fn plan(&self) -> Plan {
        plan(&self.paths, &Options::default()).unwrap().unwrap()
    }

    /// The changes of a new plan.
    pub fn changes(&self) -> Vec<Change> {
        let tools = self.plan().tools.into_iter();
        tools.flat_map(|tool| tool.changes).collect()
    }

    pub fn apply(&self) -> Applied {
        apply(&self.paths, &self.plan())
    }

    /// The names in the backups directory, in order.
    pub fn backups(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.paths.backups_dir())
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

pub fn put(file: &Path, text: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

pub fn text_of(file: &Path) -> String {
    fs::read_to_string(file).unwrap()
}

pub fn added(text: &str) -> Line {
    Line::Added(text.to_owned())
}

pub fn removed(text: &str) -> Line {
    Line::Removed(text.to_owned())
}
