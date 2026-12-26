//! The user's own git, run for them.
//!
//! This file: the status of a folder (branch, ahead/behind, change counts),
//! shown by `ws list` and in the bottom-right corner of the TUI and the window.
//! Read-only: it runs `git --no-optional-locks status`, which never takes the
//! index lock, so it can't get in the way of the user's own git commands.
//!
//! The submodules are the window's review panel, all through [`Git`]:
//! `changes` (what changed, uncommitted or since a base branch), `diff` (one
//! file's lines), `history` (commits and their graph) and `worktree`; `file`
//! (a file as committed, blame, what's ignored) is for its Files view. These
//! change something, and only when the user clicks: `actions` (stage, discard,
//! commit, push, pull, undo), `partial` (the same for some lines), `branches`,
//! `stash`, `operation` (merge, rebase, cherry-pick, revert), `conflicts` and
//! `remotes` (and tags).

mod actions;
mod branches;
mod changes;
mod conflicts;
mod diff;
mod file;
mod history;
mod operation;
mod partial;
mod remotes;
mod run;
mod stash;
#[cfg(test)]
pub(crate) mod testing;
mod worktree;

pub use actions::{CommitOptions, Committed, Pulled};
pub use branches::{Branch, Branches, Carry, Switched, Target};
pub use changes::{Bases, ChangeKind, Changes, FileChange};
pub use conflicts::Keep;
pub use diff::{FileDiff, Hunk, Line, LineKind, Source};
pub use file::Blame;
pub use history::{CommitDetail, CommitRow, Edge, GraphRow, History, Ref, RefKind};
pub use operation::{Operation, OperationKind, Outcome, Step};
pub use partial::{Part, PartAction};
pub use remotes::{Pushed, Remote};
pub use run::{Git, GitError, scrub};
pub use stash::{Stash, StashFiles, StashWhat};
pub use worktree::{NewWorktree, Worktree, Worktrees};

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Serialize;

use crate::detect;
use crate::paths;

pub const STATUS_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct GitStatus {
    /// Branch name, or `None` when HEAD is detached.
    pub branch: Option<String>,
    /// Short commit id, `None` before the first commit.
    pub commit: Option<String>,
    pub has_upstream: bool,
    pub ahead: u32,
    pub behind: u32,
    pub staged: u32,
    pub modified: u32,
    pub untracked: u32,
    pub conflicted: u32,
}

impl GitStatus {
    /// Files with changes of any kind. One changed both in the index and on disk counts twice.
    pub fn changed(&self) -> u32 {
        self.staged + self.modified + self.untracked + self.conflicted
    }

    /// Take in a `# branch.*` line of `status --porcelain=v2 --branch`, without the `# `.
    fn read_header(&mut self, header: &str) {
        let (key, value) = header.split_once(' ').unwrap_or((header, ""));
        match key {
            "branch.oid" if value != "(initial)" => {
                self.commit = Some(value.chars().take(7).collect());
            }
            "branch.head" if value != "(detached)" => self.branch = Some(value.to_owned()),
            "branch.upstream" => self.has_upstream = true,
            "branch.ab" => {
                for part in value.split_whitespace() {
                    if let Some(n) = part.strip_prefix('+') {
                        self.ahead = n.parse().unwrap_or(0);
                    } else if let Some(n) = part.strip_prefix('-') {
                        self.behind = n.parse().unwrap_or(0);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn is_clean(&self) -> bool {
        self.staged == 0 && self.modified == 0 && self.untracked == 0 && self.conflicted == 0
    }

    /// What color the status has, in the TUI and in the window.
    pub fn tone(&self) -> Tone {
        if self.conflicted > 0 {
            Tone::Bad
        } else if self.is_clean() && self.ahead == 0 && self.behind == 0 {
            Tone::Good
        } else {
            Tone::Warn
        }
    }
}

/// How a repository stands, at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    /// Clean, and in sync with its remote.
    Good,
    /// Changes, or commits to push or pull.
    Warn,
    /// Conflicts.
    Bad,
}

/// Status of the repo containing `dir`, or `None` if it isn't in a repo, git
/// isn't installed, or git takes too long.
pub fn status(git: &Path, dir: &Path) -> Option<GitStatus> {
    let mut command = Command::new(git);
    command
        .arg("-C")
        .arg(dir)
        .args([
            "--no-optional-locks",
            "status",
            "--porcelain=v2",
            "--branch",
        ])
        .env("GIT_OPTIONAL_LOCKS", "0");
    detect::capture(command, STATUS_TIMEOUT).map(|text| parse_porcelain_v2(&text))
}

/// Which repository a folder belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoInfo {
    /// The repository's top folder.
    pub root: PathBuf,
    /// `host/owner/repo` from the remote, or the top folder's name if there's no remote.
    pub name: String,
    /// The remote, cleaned for display: never contains a user name, password or token.
    pub remote: Option<String>,
    /// Where the folder sits inside the repo (`src/api`), if it isn't the top folder.
    pub subdir: Option<String>,
}

impl RepoInfo {
    /// The name, and where the folder sits in it: `github.com/me/shop (src/api)`.
    pub fn label(&self) -> String {
        match &self.subdir {
            Some(subdir) => format!("{} ({subdir})", self.name),
            None => self.name.clone(),
        }
    }
}

/// The repository containing `dir`, or `None` if it isn't in one.
pub fn repo_info(git: &Path, dir: &Path) -> Option<RepoInfo> {
    let git_in = |args: &[&str]| {
        let mut command = Command::new(git);
        command
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_OPTIONAL_LOCKS", "0");
        detect::capture(command, STATUS_TIMEOUT)
    };
    let top = git_in(&["rev-parse", "--show-toplevel"])?;
    let root = PathBuf::from(top.trim());
    let root = root
        .canonicalize()
        .map(paths::strip_verbatim)
        .unwrap_or(root);
    // No remotes makes git exit 1, which is fine: the repo is just local.
    let remotes = git_in(&["config", "--get-regexp", r"^remote\..*\.url$"]).unwrap_or_default();
    let remote = pick_remote(&remotes).map(clean_remote);
    let name = remote.clone().unwrap_or_else(|| {
        root.file_name().map_or_else(
            || root.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    });
    let subdir = dir
        .canonicalize()
        .ok()
        .map(paths::strip_verbatim)
        .and_then(|dir| {
            dir.strip_prefix(&root)
                .ok()
                .map(|rel| rel.to_string_lossy().replace('\\', "/"))
        })
        .filter(|rel| !rel.is_empty());
    Some(RepoInfo {
        root,
        name,
        remote,
        subdir,
    })
}

/// From `git config --get-regexp` output, `origin`'s URL, else the first remote's.
fn pick_remote(lines: &str) -> Option<&str> {
    let remotes: Vec<(&str, &str)> = lines
        .lines()
        .filter_map(|line| {
            let (key, url) = line.split_once(' ')?;
            let name = key.strip_prefix("remote.")?.strip_suffix(".url")?;
            Some((name, url.trim()))
        })
        .collect();
    remotes
        .iter()
        .find(|(name, _)| *name == "origin")
        .or_else(|| remotes.first())
        .map(|(_, url)| *url)
}

/// A remote URL for display: `host/owner/repo`, without scheme, port, `.git`,
/// or any user name, password or token.
pub fn clean_remote(url: &str) -> String {
    let url = url.trim();
    let is_drive_path = url.len() >= 2
        && url.as_bytes()[0].is_ascii_alphabetic()
        && url.as_bytes()[1] == b':'
        && url[2..]
            .chars()
            .next()
            .is_none_or(|c| c == '/' || c == '\\');
    let (host, path) = if let Some((_, rest)) = url.split_once("://") {
        // scheme://[user[:password]@]host[:port]/path
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        let host = host.split(':').next().unwrap_or(host);
        (host.to_owned(), path.to_owned())
    } else if !is_drive_path
        && let Some((authority, path)) = url.split_once(':')
        && !authority.contains('/')
    {
        // scp-like: [user@]host:owner/repo
        let host = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        (host.to_owned(), path.to_owned())
    } else {
        // A local path; it has no credentials to strip.
        return url.trim_end_matches('/').to_owned();
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    if host.is_empty() {
        path.to_owned()
    } else if path.is_empty() {
        host
    } else {
        format!("{host}/{path}")
    }
}

/// Parse `git status --porcelain=v2 --branch`.
pub fn parse_porcelain_v2(text: &str) -> GitStatus {
    let mut status = GitStatus::default();
    for line in text.lines() {
        if let Some(header) = line.strip_prefix("# ") {
            status.read_header(header);
            continue;
        }
        let mut fields = line.splitn(3, ' ');
        match (fields.next(), fields.next()) {
            (Some("1" | "2"), Some(xy)) => {
                let mut chars = xy.chars();
                if chars.next().is_some_and(|x| x != '.') {
                    status.staged += 1;
                }
                if chars.next().is_some_and(|y| y != '.') {
                    status.modified += 1;
                }
            }
            (Some("u"), _) => status.conflicted += 1,
            (Some("?"), _) => status.untracked += 1,
            _ => {}
        }
    }
    status
}

/// Compact, ASCII-only summary, e.g. `main ^1 v2 +3 ~4 ?5 !1` or `main clean`.
/// `^`/`v` are commits ahead/behind, `+` staged, `~` modified, `?` untracked, `!` conflicts.
impl fmt::Display for GitStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.branch, &self.commit) {
            (Some(branch), _) => f.write_str(branch)?,
            (None, Some(commit)) => write!(f, "({commit})")?,
            (None, None) => f.write_str("(no commits)")?,
        }
        let counts = [
            ('^', self.ahead),
            ('v', self.behind),
            ('+', self.staged),
            ('~', self.modified),
            ('?', self.untracked),
            ('!', self.conflicted),
        ];
        for (mark, count) in counts {
            if count > 0 {
                write!(f, " {mark}{count}")?;
            }
        }
        if self.is_clean() {
            f.write_str(" clean")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# branch.oid 4f2a9c81d0e6b7a1c2d3e4f5a6b7c8d9e0f1a2b3
# branch.head main
# branch.upstream origin/main
# branch.ab +2 -1
1 M. N... 100644 100644 100644 aaa bbb src/staged.rs
1 .M N... 100644 100644 100644 aaa bbb src/modified.rs
1 MM N... 100644 100644 100644 aaa bbb src/both.rs
2 R. N... 100644 100644 100644 aaa bbb R100 new.rs\told.rs
u UU N... 100644 100644 100644 100644 aaa bbb ccc conflict.rs
? notes.txt
? scratch/
! target/
";

    #[test]
    fn parses_branch_counts_and_ahead_behind() {
        let status = parse_porcelain_v2(SAMPLE);
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert_eq!(status.commit.as_deref(), Some("4f2a9c8"));
        assert!(status.has_upstream);
        assert_eq!((status.ahead, status.behind), (2, 1));
        assert_eq!(status.staged, 3, "M., MM and R.");
        assert_eq!(status.modified, 2, ".M and MM");
        assert_eq!(status.conflicted, 1);
        assert_eq!(status.untracked, 2, "ignored files don't count");
        assert_eq!(status.to_string(), "main ^2 v1 +3 ~2 ?2 !1");
    }

    #[test]
    fn clean_repo_and_special_heads() {
        let clean = parse_porcelain_v2("# branch.oid abcdef1234\n# branch.head dev\n");
        assert_eq!(clean.to_string(), "dev clean");

        let detached = parse_porcelain_v2("# branch.oid abcdef1234\n# branch.head (detached)\n");
        assert_eq!(detached.to_string(), "(abcdef1) clean");

        let fresh = parse_porcelain_v2("# branch.oid (initial)\n# branch.head main\n? a\n");
        assert_eq!(fresh.commit, None);
        assert_eq!(fresh.to_string(), "main ?1");
    }

    #[test]
    fn the_tone_is_good_only_when_there_is_nothing_to_do() {
        let tone = |lines: &str| parse_porcelain_v2(&format!("# branch.head main\n{lines}")).tone();
        assert_eq!(tone(""), Tone::Good);
        assert_eq!(tone("# branch.ab +0 -0\n"), Tone::Good);
        assert_eq!(tone("# branch.ab +1 -0\n"), Tone::Warn, "to push");
        assert_eq!(tone("# branch.ab +0 -1\n"), Tone::Warn, "to pull");
        assert_eq!(tone("? new.txt\n"), Tone::Warn);
        assert_eq!(
            tone("? new.txt\nu UU N... a.txt\n"),
            Tone::Bad,
            "a conflict comes first"
        );
        // The window's page goes by this word.
        assert_eq!(serde_json::to_string(&Tone::Good).unwrap(), "\"good\"");
    }

    #[test]
    fn clean_remote_strips_credentials_and_noise() {
        let cases = [
            ("https://github.com/owner/repo.git", "github.com/owner/repo"),
            (
                "https://x-access-token:ghp_SECRET123456@github.com/owner/repo.git",
                "github.com/owner/repo",
            ),
            (
                "https://user@dev.azure.com/org/proj/_git/repo",
                "dev.azure.com/org/proj/_git/repo",
            ),
            ("git@github.com:owner/repo.git", "github.com/owner/repo"),
            (
                "ssh://git@gitlab.com:2222/group/sub/repo.git",
                "gitlab.com/group/sub/repo",
            ),
            ("github.com:owner/repo", "github.com/owner/repo"),
            ("D:/repos/local.git", "D:/repos/local.git"),
            (r"C:\repos\local", r"C:\repos\local"),
            ("/srv/git/repo.git/", "/srv/git/repo.git"),
        ];
        for (url, want) in cases {
            let got = clean_remote(url);
            assert_eq!(got, want, "for {url}");
            assert!(
                !got.contains("SECRET") && !got.contains('@'),
                "leaked: {got}"
            );
        }
    }

    #[test]
    fn pick_remote_prefers_origin() {
        let lines = "remote.upstream.url https://a/x\nremote.origin.url https://b/y\n";
        assert_eq!(pick_remote(lines), Some("https://b/y"));
        assert_eq!(
            pick_remote("remote.fork.url https://c/z\n"),
            Some("https://c/z")
        );
        assert_eq!(pick_remote(""), None);
    }

    #[test]
    fn real_git_on_a_temp_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = crate::paths::Paths::from_env().unwrap();
        let Some(git) = detect::find_binary("git", &paths) else {
            eprintln!("git not installed; skipping");
            return;
        };
        assert_eq!(status(&git, tmp.path()), None, "not a repo yet");

        let ok = Command::new(&git)
            .arg("-C")
            .arg(tmp.path())
            .args(["init", "-q", "-b", "main"])
            .status()
            .unwrap()
            .success();
        assert!(ok);
        std::fs::write(tmp.path().join("a.txt"), "hi").unwrap();
        let status = status(&git, tmp.path()).expect("a repo now");
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert_eq!(status.untracked, 1);

        // Local repo: named after its folder.
        let info = repo_info(&git, tmp.path()).expect("repo info");
        let folder = tmp.path().file_name().unwrap().to_string_lossy();
        assert_eq!(info.name, folder);
        assert_eq!(info.remote, None);
        assert_eq!(info.subdir, None);
        assert_eq!(info.label(), folder);

        // A subfolder knows where it sits; a token in the remote never shows.
        std::fs::create_dir_all(tmp.path().join("src/api")).unwrap();
        let ok = Command::new(&git)
            .arg("-C")
            .arg(tmp.path())
            .args([
                "remote",
                "add",
                "origin",
                "https://me:ghp_TOPSECRET999@github.com/owner/repo.git",
            ])
            .status()
            .unwrap()
            .success();
        assert!(ok);
        let info = repo_info(&git, &tmp.path().join("src/api")).expect("repo info");
        assert_eq!(info.name, "github.com/owner/repo");
        assert_eq!(info.subdir.as_deref(), Some("src/api"));
        assert_eq!(info.label(), "github.com/owner/repo (src/api)");
        assert!(!format!("{info:?}").contains("TOPSECRET"));
    }
}
