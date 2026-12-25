//! A throwaway repository for tests.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::Git;
use crate::detect;
use crate::paths::{self, Paths};

pub struct Repo {
    /// Holds the repository and what tests put next to it.
    dir: tempfile::TempDir,
    pub bin: PathBuf,
}

impl Repo {
    /// An empty repository on branch `main`, or `None` (test skipped) without git.
    pub fn new() -> Option<Self> {
        let bin = detect::find_binary("git", &Paths::from_env().unwrap());
        let Some(bin) = bin else {
            eprintln!("git not installed; skipping");
            return None;
        };
        let repo = Self {
            dir: tempfile::tempdir().unwrap(),
            bin,
        };
        std::fs::create_dir(repo.path()).unwrap();
        repo.git(&["init", "-q", "-b", "main"]);
        // Whatever the developer's own settings are, these win.
        for (key, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.com"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
            ("core.hooksPath", ".git/hooks"),
        ] {
            repo.git(&["config", key, value]);
        }
        Some(repo)
    }

    pub fn path(&self) -> PathBuf {
        self.outside().join("repo")
    }

    /// The folder the repository is in.
    pub fn outside(&self) -> PathBuf {
        paths::strip_verbatim(self.dir.path().canonicalize().unwrap())
    }

    pub fn open(&self) -> Git {
        Git::open(&self.bin, &self.path()).unwrap()
    }

    pub fn file(&self, path: &str, text: &str) {
        let path = self.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.path().join(path)).ok()
    }

    /// Commit everything there is.
    pub fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
    }

    /// The same, made at `when` (`2090-01-01T00:00:00Z`).
    pub fn commit_at(&self, message: &str, when: &str) {
        let mut command = Command::new(&self.bin);
        command
            .arg("-C")
            .arg(self.path())
            .args(["commit", "-q", "--allow-empty", "-m", message])
            .env("GIT_COMMITTER_DATE", when)
            .env("GIT_AUTHOR_DATE", when);
        assert!(command.status().unwrap().success());
    }

    /// An empty repository next to this one, as its remote `name`.
    pub fn add_remote(&self, name: &str) {
        let dir = format!("{name}.git");
        let init = ["init", "-q", "--bare", "-b", "main", &dir];
        self.git_in(&self.outside(), &init);
        self.git(&["remote", "add", name, &format!("../{dir}")]);
    }

    /// Run git in the repository and return what it printed.
    pub fn git(&self, args: &[&str]) -> String {
        self.git_in(&self.path(), args)
    }

    pub fn git_in(&self, dir: &Path, args: &[&str]) -> String {
        let output = Command::new(&self.bin)
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }
}
