//! Worktrees: more folders of the same repository, each on its own branch, so
//! several CLIs can work on it without touching each other's files.

use std::path::{Path, PathBuf};
use std::thread;

use serde::Serialize;

use super::run::{Git, GitError, Result, refuse};
use crate::paths::{self, comparable};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Worktree {
    pub path: String,
    /// `None` when no branch is checked out in it.
    pub branch: Option<String>,
    /// Short id of the commit it's at.
    pub commit: String,
    /// The repository's first folder, which can't be removed.
    pub main: bool,
    /// The one that was asked about.
    pub current: bool,
    /// Its folder is gone.
    pub missing: bool,
    pub changed: u32,
    pub ahead: u32,
    pub behind: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Worktrees {
    pub all: Vec<Worktree>,
    /// Where new ones go: `<repository>-worktrees`, next to the repository.
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWorktree {
    pub dir: PathBuf,
    /// Made if there's no such branch yet, else checked out as it is.
    pub branch: String,
    /// The branch or commit a new branch starts at. `None`: what's checked out now.
    pub base: Option<String>,
}

/// Names files for new worktrees, as patterns like in `.gitignore`.
const INCLUDE_FILE: &str = ".worktreeinclude";

impl Git {
    /// git in the repository's main worktree. `None` when it has none (a bare
    /// repository), or when its directory is gone.
    pub(crate) fn main_worktree(&self) -> Result<Option<Self>> {
        let output = self.read(&["worktree", "list", "--porcelain"])?;
        let all = parse_list(&output.text());
        let Some(main) = all.first() else {
            return Ok(None);
        };
        match Self::open(self.bin(), Path::new(&main.path)) {
            Ok(main) => Ok(Some(main)),
            Err(GitError::NotARepo(_)) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// The files here that a new worktree gets a copy of: those that a line in
    /// `.worktreeinclude` matches and that git ignores. A directory with a
    /// repository of its own is one entry, with a `/` at the end. `None`:
    /// there's no such list.
    pub(crate) fn listed_for_worktrees(&self) -> Result<Option<Vec<String>>> {
        if !self.root().join(INCLUDE_FILE).is_file() {
            return Ok(None);
        }
        let output = self.read(&[
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            &format!("--exclude-from={INCLUDE_FILE}"),
        ])?;
        if output.truncated {
            return refuse(format!(
                "{INCLUDE_FILE} matches too many files; name fewer in it"
            ));
        }
        let mut files = output.fields();
        // Matched by the list isn't ignored: git would show the copy as a new file.
        let ignored = self.ignored(&files)?;
        files.retain(|file| ignored.contains(file));
        Ok(Some(files))
    }

    pub fn worktrees(&self) -> Result<Worktrees> {
        let output = self.read(&["worktree", "list", "--porcelain"])?;
        let mut all = parse_list(&output.text());
        let here = comparable(self.root());
        // Each one's status is its own git call: ask for them side by side.
        thread::scope(|scope| {
            for worktree in &mut all {
                let here = &here;
                scope.spawn(move || {
                    let dir = PathBuf::from(&worktree.path);
                    worktree.current = comparable(&dir) == *here;
                    worktree.missing = !dir.is_dir();
                    if let Some(status) = super::status(self.bin(), &dir) {
                        worktree.changed = status.changed();
                        worktree.ahead = status.ahead;
                        worktree.behind = status.behind;
                    }
                });
            }
        });
        let main = all
            .first()
            .map_or_else(|| self.root().to_owned(), |main| PathBuf::from(&main.path));
        let name = main
            .file_name()
            .map_or_else(|| "repository".into(), |name| name.to_string_lossy());
        let folder = main
            .with_file_name(format!("{name}-worktrees"))
            .display()
            .to_string();
        Ok(Worktrees { all, folder })
    }

    /// Whether git takes `name` for a branch.
    pub(super) fn check_branch_name(&self, name: &str) -> Result<()> {
        if self.is_ref_name("refs/heads", name)? {
            return Ok(());
        }
        refuse(format!(
            "{name:?} can't be a branch name; use letters, digits, - and /, such as feature/login"
        ))
    }

    pub(super) fn is_ref_name(&self, prefix: &str, name: &str) -> Result<bool> {
        if name.is_empty() || name.starts_with('-') || name.contains("@{") {
            return Ok(false);
        }
        match self.read(&["check-ref-format", &format!("{prefix}/{name}")]) {
            Ok(_) => Ok(true),
            Err(GitError::Failed(_)) => Ok(false),
            Err(err) => Err(err),
        }
    }

    /// Make a worktree. Returns its folder.
    pub fn add_worktree(&self, new: &NewWorktree) -> Result<PathBuf> {
        let branch = new.branch.trim();
        self.check_branch_name(branch)?;
        if !new.dir.is_absolute() {
            return refuse("give the worktree's folder with its full path");
        }
        // It would show up as an untracked folder of the repository it belongs to.
        for worktree in self.worktrees()?.all {
            if comparable(&new.dir).starts_with(comparable(Path::new(&worktree.path))) {
                return refuse(format!(
                    "pick a folder outside {}: a worktree inside it would mix with its files",
                    worktree.path
                ));
            }
        }
        let dir = new.dir.to_string_lossy();
        let exists = self.commit_id(&format!("refs/heads/{branch}"))?.is_some();
        if exists {
            self.write(&["worktree", "add", "--quiet", "--", &dir, branch], None)?;
        } else {
            let base = self.known_commit(new.base.as_deref().unwrap_or("HEAD"))?;
            // No upstream yet: the first push gives it one of its own name,
            // instead of the branch it started from.
            self.write(
                &[
                    "worktree",
                    "add",
                    "--quiet",
                    "--no-track",
                    "-b",
                    branch,
                    "--",
                    &dir,
                    &base,
                ],
                None,
            )?;
        }
        Ok(new
            .dir
            .canonicalize()
            .map(paths::strip_verbatim)
            .unwrap_or_else(|_| new.dir.clone()))
    }

    /// Remove a worktree's folder. Its branch and commits stay. git refuses
    /// when it has changes that aren't committed, and we never force it.
    pub fn remove_worktree(&self, dir: &str) -> Result<()> {
        let all = self.worktrees()?.all;
        let Some(worktree) = all
            .iter()
            .find(|w| comparable(Path::new(&w.path)) == comparable(Path::new(dir)))
        else {
            return refuse(format!("{dir} isn't a worktree of this repository"));
        };
        if worktree.main {
            return refuse("this is the repository itself, not an extra worktree");
        }
        if worktree.changed > 0 {
            return refuse(format!(
                "{} has changes that aren't committed; commit or discard them first",
                worktree.path
            ));
        }
        // From the main folder: git can't remove the one it runs in on Windows.
        let main = Self::open(self.bin(), Path::new(&all[0].path))?;
        main.write(&["worktree", "remove", "--", &worktree.path], None)
            .map(drop)
    }
}

/// A path the way this system writes it: git says D:/code/x on Windows.
pub(super) fn native(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_owned()
    }
}

/// Parse `git worktree list --porcelain`: blocks of `key value` lines. The first is the main one.
fn parse_list(text: &str) -> Vec<Worktree> {
    let mut all: Vec<Worktree> = Vec::new();
    for line in text.lines() {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if key == "worktree" {
            all.push(Worktree {
                path: native(value),
                branch: None,
                commit: String::new(),
                main: all.is_empty(),
                current: false,
                missing: false,
                changed: 0,
                ahead: 0,
                behind: 0,
            });
        } else if let Some(worktree) = all.last_mut() {
            match key {
                "HEAD" => worktree.commit = value.chars().take(7).collect(),
                "branch" => {
                    let name = value.strip_prefix("refs/heads/").unwrap_or(value);
                    worktree.branch = Some(name.to_owned());
                }
                _ => {}
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::super::testing::Repo;
    use super::*;

    #[test]
    fn parses_the_list() {
        let all = parse_list(
            "worktree /code/shop\nHEAD 4f2a9c81d0e6\nbranch refs/heads/main\n\n\
             worktree /code/shop-worktrees/fix a\nHEAD aaaaaaaaaaaa\ndetached\nlocked\n",
        );
        assert_eq!(all.len(), 2);
        assert!(all[0].main && !all[1].main);
        assert_eq!(all[0].branch.as_deref(), Some("main"));
        assert_eq!(
            (all[1].branch.as_deref(), all[1].commit.as_str()),
            (None, "aaaaaaa")
        );
        assert!(all[1].path.ends_with("fix a"));
    }

    #[test]
    fn add_list_and_remove() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "1\n");
        repo.commit("first");
        let first = repo.git(&["rev-parse", "HEAD"]);
        repo.file("a.txt", "2\n");
        repo.commit("second");
        let git = repo.open();
        let folder = PathBuf::from(git.worktrees().unwrap().folder);
        assert_eq!(folder, repo.outside().join("repo-worktrees"));

        let new = |name: &str, branch: &str, base: Option<&str>| NewWorktree {
            dir: folder.join(name),
            branch: branch.to_owned(),
            base: base.map(str::to_owned),
        };
        let dir = git
            .add_worktree(&new("login", "feat/login", Some(&first)))
            .unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "1\n");
        // A branch that exists is checked out as it is.
        repo.git(&["branch", "old"]);
        git.add_worktree(&new("old", "old", None)).unwrap();

        std::fs::write(dir.join("b.txt"), "b\n").unwrap();
        let all = Git::open(git.bin(), &dir).unwrap().worktrees().unwrap().all;
        assert_eq!(all.len(), 3);
        assert!(all[0].main && !all[0].current);
        let login = all.iter().find(|w| w.current).unwrap();
        assert_eq!(login.branch.as_deref(), Some("feat/login"));
        assert_eq!(login.changed, 1);

        // Uncommitted work, the main folder, and strangers are never removed.
        let path = |dir: &Path| dir.display().to_string();
        assert!(git.remove_worktree(&path(&dir)).is_err());
        assert!(dir.join("b.txt").exists());
        assert!(git.remove_worktree(&path(&repo.path())).is_err());
        assert!(git.remove_worktree(&path(&repo.outside())).is_err());

        std::fs::remove_file(dir.join("b.txt")).unwrap();
        git.remove_worktree(&path(&dir)).unwrap();
        assert!(!dir.exists());
        assert!(
            repo.git(&["branch"]).contains("feat/login"),
            "the branch stays"
        );
    }

    #[test]
    fn the_main_worktree_is_found_from_every_other_one() {
        let Some(repo) = Repo::new() else { return };
        repo.commit("start");
        let main = |dir: PathBuf| {
            let git = Git::open(repo.open().bin(), &dir).unwrap();
            let main = git.main_worktree().unwrap();
            main.map(|main| main.root().to_owned())
        };
        repo.git(&["worktree", "add", "-q", "../other"]);
        assert_eq!(main(repo.path()), Some(repo.path()));
        assert_eq!(main(repo.outside().join("other")), Some(repo.path()));

        repo.git(&["clone", "-q", "--bare", ".", "../bare.git"]);
        let bare = repo.outside().join("bare.git");
        repo.git_in(&bare, &["worktree", "add", "-q", "../of-bare"]);
        assert_eq!(main(repo.outside().join("of-bare")), None);
    }

    #[test]
    fn the_list_for_new_worktrees_reads_like_a_gitignore() {
        let Some(repo) = Repo::new() else { return };
        repo.file("start.txt", "");
        repo.commit("start");
        assert_eq!(repo.open().listed_for_worktrees().unwrap(), None);
        for ignored in [
            ".env",
            ".env.example",
            "sub dir/.env",
            "certs/deep/local ch\u{e0}o.pem",
            "a[1].local",
            "b1.local",
            "build/out.bin",
        ] {
            repo.file(ignored, "x\n");
        }
        repo.file("kept.local", "x\n");
        repo.file("new.txt", "x\n");
        repo.file(
            ".gitignore",
            ".env*\ncerts/\n*.local\n!kept.local\nbuild/\n",
        );
        repo.file(
            ".worktreeinclude",
            "# for a new worktree\r\n\r\n.env*\r\n!.env.example\r\n/certs/\r\na\\[1].local\r\n\
             kept.local\r\nnew.txt\r\nstart.txt\r\n",
        );
        repo.git(&["add", "-f", "sub dir/.env"]);
        let listed = repo.open().listed_for_worktrees().unwrap().unwrap();
        // Not: matched by `!`, tracked (start.txt, sub dir/.env), or not ignored (kept.local, new.txt).
        assert_eq!(
            listed,
            [".env", "a[1].local", "certs/deep/local ch\u{e0}o.pem"]
        );
    }

    #[test]
    fn bad_names_and_places_are_refused() {
        let Some(repo) = Repo::new() else { return };
        repo.commit("first");
        let git = repo.open();
        let add = |dir: PathBuf, branch: &str, base: Option<&str>| {
            git.add_worktree(&NewWorktree {
                dir,
                branch: branch.to_owned(),
                base: base.map(str::to_owned),
            })
        };
        let fine = repo.outside().join("wt");
        for branch in ["", "-b", "a b", "a..b", "x.lock", "@{-1}"] {
            assert!(add(fine.clone(), branch, None).is_err(), "{branch:?}");
        }
        assert!(add(repo.path().join("inside"), "ok", None).is_err());
        assert!(add(PathBuf::from("relative"), "ok", None).is_err());
        assert!(add(fine.clone(), "ok", Some("nope")).is_err());
        assert!(add(fine.clone(), "ok", Some("--force")).is_err());
        assert!(!fine.exists());
        assert!(!repo.git(&["branch"]).contains("ok"));
    }
}
