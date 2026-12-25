//! Which files changed: not committed yet (staged, not staged, conflicted), or
//! on this branch since it left another one.

use std::collections::HashMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::Serialize;

use super::GitStatus;
use super::conflicts::has_markers;
use super::operation::Operation;
use super::run::{Git, GitError, Result};

/// Most files listed. Past that (say `node_modules` without a `.gitignore`)
/// nobody reviews them one by one.
const MAX_FILES: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    /// A file became a symlink, or the other way around.
    TypeChanged,
    Untracked,
    /// An untracked folder with a git repository of its own.
    Repository,
    Conflicted,
}

impl ChangeKind {
    /// From git's letter: `M`, `R100`, ...
    pub(super) fn from_letter(letters: &str) -> Self {
        match letters.as_bytes().first() {
            Some(b'A') => Self::Added,
            Some(b'D') => Self::Deleted,
            Some(b'R') => Self::Renamed,
            Some(b'C') => Self::Copied,
            Some(b'T') => Self::TypeChanged,
            Some(b'U') => Self::Conflicted,
            _ => Self::Modified,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    /// From the repository's top folder, with `/`.
    pub path: String,
    /// Where a renamed or copied file came from.
    pub old_path: Option<String>,
    pub kind: ChangeKind,
    /// Lines added and removed. `None` when git doesn't count them (binary, untracked).
    pub added: Option<u32>,
    pub removed: Option<u32>,
    /// Different whenever the file's content may be: what "changed since you
    /// looked at it" compares.
    pub stamp: String,
}

/// What isn't committed yet.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    /// The repository's top folder.
    pub root: String,
    pub branch: Option<String>,
    pub commit: Option<String>,
    pub has_upstream: bool,
    pub ahead: u32,
    pub behind: u32,
    pub conflicted: Vec<FileChange>,
    pub staged: Vec<FileChange>,
    /// Changed on disk, untracked files included.
    pub unstaged: Vec<FileChange>,
    /// There are more than listed here.
    pub truncated: bool,
    /// Those of the conflicted files that still have conflict markers.
    pub unsettled: Vec<String>,
    /// A merge, rebase or the like that isn't finished.
    pub operation: Option<Operation>,
}

/// Branches to compare with.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Bases {
    /// The one to start with: the remote's default branch, else `main` or `master`.
    pub default: Option<String>,
    /// Local branches, then remote ones. The current branch isn't in it.
    pub all: Vec<String>,
}

/// Lines added and removed per path, from `--numstat -z`.
type Counts = HashMap<String, (Option<u32>, Option<u32>)>;

impl Git {
    /// Everything not committed yet.
    pub fn changes(&self) -> Result<Changes> {
        let mut changes = self.changed()?;
        for (args, files) in [
            (["diff", "--cached"].as_slice(), &mut changes.staged),
            (["diff"].as_slice(), &mut changes.unstaged),
        ] {
            if files.iter().any(|file| file.kind != ChangeKind::Untracked) {
                add_counts(files, &self.counts(args)?);
            }
        }
        for file in changes.unstaged.iter_mut().chain(&mut changes.conflicted) {
            file.stamp = disk_stamp(&self.root().join(&file.path));
        }
        changes.unsettled = changes
            .conflicted
            .iter()
            .filter(|file| has_markers(&self.root().join(&file.path)))
            .map(|file| file.path.clone())
            .collect();
        changes.operation = self.operation();
        Ok(changes)
    }

    /// The same without line counts and stamps, which take longer.
    pub(crate) fn changed(&self) -> Result<Changes> {
        let output = self.read(&[
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=all",
            "-z",
        ])?;
        let mut changes = parse_status(&output.fields());
        changes.root = self.root().display().to_string();
        changes.truncated |= output.truncated;
        Ok(changes)
    }

    /// Everything on this branch since it left `base`: its commits, and what
    /// isn't committed yet.
    pub fn changes_since(&self, base: &str) -> Result<Vec<FileChange>> {
        let from = self.merge_base(base)?;
        let mut files = self.files_between(&["diff", &from])?;
        let current = self.changes()?;
        // Untracked files are part of the work too, but not of `git diff`.
        files.extend(
            current
                .unstaged
                .into_iter()
                .filter(|file| matches!(file.kind, ChangeKind::Untracked | ChangeKind::Repository)),
        );
        files.sort_by(|a, b| a.path.cmp(&b.path));
        files.truncate(MAX_FILES);
        for file in &mut files {
            file.stamp = disk_stamp(&self.root().join(&file.path));
        }
        Ok(files)
    }

    /// The commit where this branch left `base`.
    pub(super) fn merge_base(&self, base: &str) -> Result<String> {
        let Some(base_id) = self.commit_id(base)? else {
            return Err(GitError::Refused(format!("there's no branch named {base}")));
        };
        match self.read(&["merge-base", &base_id, "HEAD"]) {
            Ok(output) => Ok(output.text().trim().to_owned()),
            Err(GitError::Failed(_)) => Err(GitError::Refused(format!(
                "this branch and {base} have no commit in common"
            ))),
            Err(err) => Err(err),
        }
    }

    /// The files a diff command lists, with their line counts. `args` is the
    /// command and what it compares.
    pub(super) fn files_between(&self, args: &[&str]) -> Result<Vec<FileChange>> {
        let mut names = args.to_vec();
        names.extend([
            "--name-status",
            "-z",
            "-M",
            "--no-ext-diff",
            "--no-relative",
        ]);
        let mut files = parse_name_status(&self.read(&names)?.fields());
        files.truncate(MAX_FILES);
        add_counts(&mut files, &self.counts(args)?);
        Ok(files)
    }

    fn counts(&self, args: &[&str]) -> Result<Counts> {
        let mut args = args.to_vec();
        args.extend([
            "--numstat",
            "-z",
            "-M",
            "--no-ext-diff",
            "--no-textconv",
            "--no-relative",
        ]);
        Ok(parse_numstat(&self.read(&args)?.fields()))
    }

    /// Branches this one can be compared with.
    pub fn bases(&self) -> Result<Bases> {
        let output = self.read(&[
            "for-each-ref",
            "--format=%(HEAD)%(refname)%00%(symref)",
            "refs/heads",
            "refs/remotes",
        ])?;
        Ok(pick_bases(&output.text()))
    }
}

/// `text`: `<* if current><full name>\0<what it points to, for origin/HEAD>` per line.
fn pick_bases(text: &str) -> Bases {
    let mut all = Vec::new();
    let mut default = None;
    let mut current = None;
    for line in text.lines() {
        let (name, target) = line.split_once('\0').unwrap_or((line, ""));
        let (is_current, name) = match name.strip_prefix('*') {
            Some(name) => (true, name),
            None => (false, name.trim_start()),
        };
        if let Some(target) = target.strip_prefix("refs/remotes/") {
            // origin/HEAD -> origin/main; origin's wins over other remotes'.
            if default.is_none() || name == "refs/remotes/origin/HEAD" {
                default = Some(target.to_owned());
            }
            continue;
        }
        let short = name
            .strip_prefix("refs/heads/")
            .or_else(|| name.strip_prefix("refs/remotes/"))
            .unwrap_or(name);
        if is_current {
            current = Some(short.to_owned());
        } else {
            all.push(short.to_owned());
        }
    }
    let known = |name: &str| all.iter().any(|other| other == name);
    let default = default.filter(|name| known(name)).or_else(|| {
        ["origin/main", "origin/master", "main", "master"]
            .into_iter()
            .find(|name| known(name))
            .map(str::to_owned)
    });
    // On a branch with an upstream of the same name, that's the next best guess.
    let default = default.or_else(|| {
        let upstream = format!("origin/{}", current.as_deref()?);
        known(&upstream).then_some(upstream)
    });
    Bases { default, all }
}

/// The size and time of a file, as a string to compare. Empty if it's gone.
pub(super) fn disk_stamp(path: &Path) -> String {
    let Ok(meta) = path.symlink_metadata() else {
        return String::new();
    };
    let time = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    format!("{:x}-{time:x}", meta.len())
}

fn add_counts(files: &mut [FileChange], counts: &Counts) {
    for file in files {
        if let Some((added, removed)) = counts.get(&file.path) {
            (file.added, file.removed) = (*added, *removed);
        }
    }
}

fn change(path: &str, kind: ChangeKind) -> FileChange {
    FileChange {
        path: path.to_owned(),
        old_path: None,
        kind,
        added: None,
        removed: None,
        stamp: String::new(),
    }
}

/// Parse `git status --porcelain=v2 --branch -z`, split at the NULs.
fn parse_status(fields: &[String]) -> Changes {
    let mut changes = Changes::default();
    let mut head = GitStatus::default();
    let mut fields = fields.iter();
    let mut count = 0;
    while let Some(line) = fields.next() {
        if let Some(header) = line.strip_prefix("# ") {
            head.read_header(header);
            continue;
        }
        // The path is everything after a fixed number of fields; it may contain spaces.
        let parts = |n: usize| -> Vec<&str> { line.splitn(n, ' ').collect() };
        // A rename's old path is the next field. Take it even when the file isn't listed.
        let old_path = line.starts_with("2 ").then(|| fields.next()).flatten();
        count += 1;
        if count > MAX_FILES {
            changes.truncated = true;
            continue;
        }
        match line.as_bytes().first() {
            Some(b'1' | b'2') => {
                let parts = parts(if old_path.is_some() { 10 } else { 9 });
                let (Some(xy), Some(index_id), Some(path)) = (
                    parts.get(1).filter(|xy| xy.len() == 2 && xy.is_ascii()),
                    parts.get(7),
                    parts.get(if old_path.is_some() { 9 } else { 8 }),
                ) else {
                    continue;
                };
                let (staged, unstaged) = xy.split_at(1);
                let file = |letter: &str| FileChange {
                    // Only the side that says R or C moved.
                    old_path: old_path.filter(|_| matches!(letter, "R" | "C")).cloned(),
                    ..change(path, ChangeKind::from_letter(letter))
                };
                if staged != "." {
                    changes.staged.push(FileChange {
                        stamp: (*index_id).to_owned(),
                        ..file(staged)
                    });
                }
                if unstaged != "." {
                    changes.unstaged.push(file(unstaged));
                }
            }
            Some(b'u') => {
                if let Some(path) = parts(11).get(10) {
                    changes
                        .conflicted
                        .push(change(path, ChangeKind::Conflicted));
                }
            }
            Some(b'?') => {
                if let Some(path) = line.strip_prefix("? ") {
                    let kind = if path.ends_with('/') {
                        ChangeKind::Repository
                    } else {
                        ChangeKind::Untracked
                    };
                    changes.unstaged.push(change(path, kind));
                }
            }
            _ => {}
        }
    }
    changes.unstaged.sort_by(|a, b| a.path.cmp(&b.path));
    Changes {
        branch: head.branch,
        commit: head.commit,
        has_upstream: head.has_upstream,
        ahead: head.ahead,
        behind: head.behind,
        ..changes
    }
}

/// Parse `--name-status -z`: a letter, then one path, or two for a rename.
fn parse_name_status(fields: &[String]) -> Vec<FileChange> {
    let mut files = Vec::new();
    let mut fields = fields.iter();
    while let (Some(letters), Some(first)) = (fields.next(), fields.next()) {
        let kind = ChangeKind::from_letter(letters);
        if matches!(kind, ChangeKind::Renamed | ChangeKind::Copied) {
            let Some(path) = fields.next() else { break };
            files.push(FileChange {
                old_path: Some(first.clone()),
                ..change(path, kind)
            });
        } else {
            files.push(change(first, kind));
        }
    }
    files
}

/// Parse `--numstat -z`: `3\t1\tpath`, or `3\t1\t` then the old and new path for a rename.
fn parse_numstat(fields: &[String]) -> Counts {
    let mut counts = Counts::new();
    let mut fields = fields.iter();
    while let Some(line) = fields.next() {
        let mut parts = line.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let path = if path.is_empty() {
            let _old = fields.next();
            match fields.next() {
                Some(path) => path.clone(),
                None => break,
            }
        } else {
            path.to_owned()
        };
        // Binary files say `-`.
        counts.insert(path, (added.parse().ok(), removed.parse().ok()));
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::super::testing::Repo;
    use super::*;

    fn fields(text: &str) -> Vec<String> {
        text.split_terminator('\0').map(str::to_owned).collect()
    }

    fn paths(files: &[FileChange]) -> Vec<&str> {
        files.iter().map(|file| file.path.as_str()).collect()
    }

    #[test]
    fn status_splits_staged_and_unstaged_and_keeps_odd_names() {
        let text = "# branch.oid 4f2a9c81d0e6\0# branch.head main\0# branch.ab +2 -1\0\
            1 MM N... 100644 100644 100644 aaa bbb src/with space.rs\0\
            2 R. N... 100644 100644 100644 aaa ccc R100 new name.rs\0old name.rs\0\
            u UU N... 100644 100644 100644 100644 aaa bbb ccc both sides.rs\0\
            ? notes [1].txt\0? vendored/\0";
        let changes = parse_status(&fields(text));
        assert_eq!(changes.branch.as_deref(), Some("main"));
        assert_eq!((changes.ahead, changes.behind), (2, 1));
        assert_eq!(paths(&changes.staged), ["src/with space.rs", "new name.rs"]);
        assert_eq!(changes.staged[1].old_path.as_deref(), Some("old name.rs"));
        assert_eq!(changes.staged[1].kind, ChangeKind::Renamed);
        assert_eq!(changes.staged[0].stamp, "bbb", "the staged content's id");
        assert_eq!(
            paths(&changes.unstaged),
            ["notes [1].txt", "src/with space.rs", "vendored/"]
        );
        assert_eq!(changes.unstaged[2].kind, ChangeKind::Repository);
        assert_eq!(paths(&changes.conflicted), ["both sides.rs"]);
    }

    #[test]
    fn long_lists_are_cut() {
        let text: String = (0..MAX_FILES + 5).map(|i| format!("? f{i}\0")).collect();
        let changes = parse_status(&fields(&text));
        assert_eq!(changes.unstaged.len(), MAX_FILES);
        assert!(changes.truncated);
    }

    #[test]
    fn numstat_and_name_status_handle_renames_and_binaries() {
        let counts = parse_numstat(&fields(
            "3\t1\ta b.rs\x000\t0\t\0old.rs\0new.rs\0-\t-\tx.png\0",
        ));
        assert_eq!(counts["a b.rs"], (Some(3), Some(1)));
        assert_eq!(counts["new.rs"], (Some(0), Some(0)));
        assert_eq!(counts["x.png"], (None, None));

        let files = parse_name_status(&fields("M\0a.rs\0R090\0old.rs\0new.rs\0D\0gone.rs\0"));
        assert_eq!(paths(&files), ["a.rs", "new.rs", "gone.rs"]);
        assert_eq!(files[1].old_path.as_deref(), Some("old.rs"));
        assert_eq!(files[2].kind, ChangeKind::Deleted);
    }

    #[test]
    fn bases_prefer_the_remote_default_and_leave_out_the_current_branch() {
        let text = " refs/heads/main\0\n*refs/heads/feat/x\0\n \
            refs/remotes/origin/HEAD\0refs/remotes/origin/dev\n \
            refs/remotes/origin/dev\0\n refs/remotes/origin/main\0\n";
        let bases = pick_bases(text);
        assert_eq!(bases.default.as_deref(), Some("origin/dev"));
        assert_eq!(bases.all, ["main", "origin/dev", "origin/main"]);

        let local = pick_bases(" refs/heads/master\0\n*refs/heads/x\0\n");
        assert_eq!(local.default.as_deref(), Some("master"));
        assert_eq!(pick_bases("*refs/heads/main\0\n"), Bases::default());
    }

    #[test]
    fn a_real_repository() {
        let Some(repo) = Repo::new() else { return };
        repo.file("kept.txt", "one\ntwo\nthree\nfour\nfive\nsix\n");
        repo.file("sub/moved.txt", "a\nb\nc\nd\ne\nf\ng\n");
        repo.commit("first");
        repo.git(&["checkout", "-q", "-b", "feat"]);
        repo.file("committed.txt", "x\n");
        repo.commit("second");

        repo.file("kept.txt", "one\n2\nthree\nfour\nfive\nsix\n");
        repo.git(&["mv", "sub/moved.txt", "sub/đã đổi [1].txt"]);
        repo.file("sub/new file.txt", "new\n");
        // Asked from a subfolder, paths still start at the top.
        let git = Git::open(repo.open().bin(), &repo.path().join("sub")).unwrap();
        let changes = git.changes().unwrap();
        assert_eq!(changes.branch.as_deref(), Some("feat"));
        assert_eq!(paths(&changes.staged), ["sub/đã đổi [1].txt"]);
        assert_eq!(changes.staged[0].kind, ChangeKind::Renamed);
        assert_eq!(paths(&changes.unstaged), ["kept.txt", "sub/new file.txt"]);
        let kept = &changes.unstaged[0];
        assert_eq!((kept.added, kept.removed), (Some(1), Some(1)));
        assert!(!kept.stamp.is_empty());

        assert_eq!(git.bases().unwrap().default.as_deref(), Some("main"));
        assert_eq!(
            paths(&git.changes_since("main").unwrap()),
            [
                "committed.txt",
                "kept.txt",
                "sub/new file.txt",
                "sub/đã đổi [1].txt"
            ]
        );
        assert!(git.changes_since("nope").is_err());
        assert!(git.changes_since("--output=x").is_err(), "never an option");
    }

    #[test]
    fn a_new_repository_without_commits() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "a\n");
        repo.git(&["add", "a.txt"]);
        let changes = repo.open().changes().unwrap();
        assert_eq!(changes.commit, None);
        assert_eq!(paths(&changes.staged), ["a.txt"]);
        assert_eq!(changes.staged[0].added, Some(1));
    }
}
