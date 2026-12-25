//! What the review panel can change, each only when the user clicks it: stage,
//! unstage, discard, commit, undo, push, pull, sync, fetch.
//!
//! These run the same commands the user would type, with their hooks and
//! settings. Nothing here forces: no force push, no amend, and a pull only
//! moves the branch forward (it never merges or rebases).

use serde::{Deserialize, Serialize};

use super::branches::Target;
use super::changes::{ChangeKind, FileChange};
use super::diff::{is_commit_id, is_inside};
use super::remotes::Pushed;
use super::run::{Git, GitError, Result, refuse};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Committed {
    /// The new commit's short id.
    pub id: String,
    pub subject: String,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct CommitOptions {
    /// Stage every change first, new files too.
    pub all: bool,
    /// Add a `Signed-off-by` line.
    pub signoff: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Pulled {
    Done,
    /// Nothing happened: both sides have new commits. `upstream` is the branch
    /// to merge or rebase onto, which is up to the user.
    Diverged {
        upstream: Target,
        ahead: u32,
        behind: u32,
    },
}

impl Git {
    /// Stage the files at `paths` as they are on disk, deleted ones too. For a
    /// conflicted file this marks it as resolved.
    pub fn stage(&self, paths: &[String]) -> Result<()> {
        check(paths)?;
        if let Some(repository) = paths.iter().find(|path| path.ends_with('/')) {
            return refuse(format!(
                "{repository} has a git repository of its own, so its files can't be staged here"
            ));
        }
        self.write_paths(&["add", "--all"], paths).map(drop)
    }

    /// Take the files at `paths` out of the index; the files on disk stay as they are.
    pub fn unstage(&self, paths: &[String]) -> Result<()> {
        check(paths)?;
        self.write_paths(&["reset", "--quiet"], paths).map(drop)
    }

    /// Throw away changes that aren't staged: changed and deleted files go back
    /// to what's staged (or committed), untracked files are deleted.
    ///
    /// Only does it when git still lists every one of them, so a list that's
    /// out of date can't take anything else with it.
    pub fn discard(&self, paths: &[String]) -> Result<()> {
        check(paths)?;
        let now = self.changes()?;
        let mut restore = Vec::new();
        let mut delete = Vec::new();
        for path in paths {
            let find = |files: &[FileChange]| files.iter().find(|file| file.path == *path).cloned();
            if find(&now.conflicted).is_some() {
                return refuse(format!("{path} has conflicts; resolve them in a terminal"));
            }
            let Some(file) = find(&now.unstaged) else {
                return refuse(format!("{path} has no changes to discard anymore"));
            };
            match file.kind {
                ChangeKind::Repository => {
                    return refuse(format!(
                        "{path} has a git repository of its own; delete it by hand if you mean to"
                    ));
                }
                ChangeKind::Untracked => delete.push(file.path),
                // Marked as new (`git add -N`) but never staged: there's nothing to go back to.
                ChangeKind::Added | ChangeKind::Renamed | ChangeKind::Copied => {
                    return refuse(format!("{path} was never staged; delete it by hand"));
                }
                _ => restore.push(file.path),
            }
        }
        if !restore.is_empty() {
            self.write_paths(&["restore", "--worktree"], &restore)?;
        }
        for path in delete {
            std::fs::remove_file(self.root().join(&path))
                .map_err(|err| GitError::File(format!("couldn't delete {path}"), err))?;
        }
        Ok(())
    }

    /// Commit what's staged.
    pub fn commit(&self, message: &str, options: CommitOptions) -> Result<Committed> {
        if message.trim().is_empty() {
            return refuse("write a commit message first");
        }
        if options.all {
            let now = self.changed()?;
            if !now.conflicted.is_empty() {
                return refuse("there are files with conflicts; settle and stage them first");
            }
            let paths: Vec<String> = now
                .unstaged
                .into_iter()
                .filter(|file| file.kind != ChangeKind::Repository)
                .map(|file| file.path)
                .collect();
            if now.truncated {
                return refuse("there are too many changed files to stage them all from here");
            }
            if !paths.is_empty() {
                self.stage(&paths)?;
            }
        }
        let mut args = vec!["commit", "--quiet", "--file=-"];
        if options.signoff {
            args.push("--signoff");
        }
        // From stdin: any length, and nothing in it is taken for an option.
        self.write(&args, Some(message.trim().as_bytes().to_vec()))?;
        let text = self
            .read(&["log", "-1", "--no-show-signature", "--format=%h %s"])?
            .text();
        let (id, subject) = text.trim().split_once(' ').unwrap_or((text.trim(), ""));
        Ok(Committed {
            id: id.to_owned(),
            subject: subject.to_owned(),
        })
    }

    /// Push this branch. The first time, it goes to a branch of the same name
    /// on the remote `to`, else on `origin` or the only one, which it then follows.
    pub fn push(&self, to: Option<&str>) -> Result<Pushed> {
        let now = self.changes()?;
        let Some(branch) = now.branch else {
            return refuse("no branch is checked out, so there's nothing to push");
        };
        if now.has_upstream {
            return self.write(&["push"], None).map(|_| Pushed::Done);
        }
        let remotes = self.read(&["remote"])?.text();
        let remotes: Vec<&str> = remotes.lines().collect();
        let remote = match (to, &remotes[..]) {
            (Some(to), all) if all.contains(&to) => to,
            (Some(to), _) => return refuse(format!("there's no remote named {to}")),
            (None, []) => {
                return refuse(
                    "this repository has no remote to push to; add one with `git remote add`",
                );
            }
            (None, [only]) => only,
            (None, all) if all.contains(&"origin") => "origin",
            (None, all) => {
                return Ok(Pushed::WhichRemote {
                    remotes: all.iter().map(|name| (*name).to_owned()).collect(),
                });
            }
        };
        let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
        self.write(&["push", "--set-upstream", "--", remote, &refspec], None)
            .map(|_| Pushed::Done)
    }

    /// Pull, then push.
    pub fn sync(&self) -> Result<Pulled> {
        let pulled = self.pull()?;
        if pulled == Pulled::Done && self.changed()?.ahead > 0 {
            self.push(None)?;
        }
        Ok(pulled)
    }

    /// Take back the last commit, `id`: its changes are staged again. Returns
    /// its message.
    pub fn undo_commit(&self, id: &str) -> Result<String> {
        let Some(head) = self.commit_id("HEAD")? else {
            return refuse("there's no commit to undo");
        };
        if !is_commit_id(id) || !head.starts_with(id) {
            return refuse("there's another commit on top by now; look at it first");
        }
        if self.operation().is_some() {
            return refuse("finish or abort what git is in the middle of first");
        }
        let known = self.read(&[
            "for-each-ref",
            "--count=1",
            "--contains",
            &head,
            "refs/remotes",
        ])?;
        if !known.stdout.is_empty() {
            return refuse(
                "this commit is on a remote already, where others may have it; \
                 revert it in History instead",
            );
        }
        let message = self
            .read(&["log", "-1", "--no-show-signature", "--format=%B", &head])?
            .text();
        let parents = self.read(&["rev-list", "--parents", "--max-count=1", &head])?;
        let parents = parents.text();
        match parents.split_whitespace().skip(1).collect::<Vec<_>>()[..] {
            [] => self.write(&["update-ref", "-d", "HEAD", &head], None)?,
            [parent] => self.write(&["reset", "--soft", "--quiet", parent], None)?,
            _ => return refuse("the last commit is a merge; revert it in History instead"),
        };
        Ok(message.trim().to_owned())
    }

    /// Fetch, and move this branch forward to its upstream. When both have new
    /// commits it says so and changes nothing: merging or rebasing is a click of
    /// its own.
    pub fn pull(&self) -> Result<Pulled> {
        self.fetch(false, false)?;
        let now = self.changes()?;
        if !now.has_upstream {
            return refuse(
                "this branch doesn't follow a remote branch yet, so there's nothing to pull",
            );
        }
        if now.behind == 0 {
            return Ok(Pulled::Done);
        }
        if now.ahead > 0 {
            let full = self.read(&["rev-parse", "--symbolic-full-name", "@{upstream}"])?;
            let full = full.text();
            let full = full.trim();
            return Ok(Pulled::Diverged {
                upstream: match full.strip_prefix("refs/remotes/") {
                    Some(name) => Target::Remote(name.to_owned()),
                    // A branch can follow another one here.
                    None => {
                        Target::Branch(full.strip_prefix("refs/heads/").unwrap_or(full).to_owned())
                    }
                },
                ahead: now.ahead,
                behind: now.behind,
            });
        }
        self.write(&["merge", "--ff-only", "--quiet", "@{upstream}"], None)
            .map(|_| Pulled::Done)
    }

    /// Ask the remote what's new, without changing any branch of yours. `all`:
    /// every remote. `prune`: forget remote branches that were deleted there.
    pub fn fetch(&self, all: bool, prune: bool) -> Result<()> {
        let mut args = vec!["fetch", "--quiet"];
        if all {
            args.push("--all");
        }
        if prune {
            args.push("--prune");
        }
        self.write(&args, None).map(drop)
    }
}

fn check(paths: &[String]) -> Result<()> {
    if paths.is_empty() {
        return refuse("no files were chosen");
    }
    match paths.iter().find(|path| !is_inside(path)) {
        Some(path) => refuse(format!("{path:?} isn't a file of this repository")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::Repo;
    use super::*;

    const PLAIN: CommitOptions = CommitOptions {
        all: false,
        signoff: false,
    };

    fn list(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|path| (*path).to_owned()).collect()
    }

    fn names(files: &[FileChange]) -> Vec<&str> {
        files.iter().map(|file| file.path.as_str()).collect()
    }

    #[test]
    fn stage_unstage_commit() {
        let Some(repo) = Repo::new() else { return };
        let git = repo.open();
        repo.file("[a].txt", "a\n");
        repo.file("a.txt", "a\n");
        repo.file("gone.txt", "x\n");
        // Before the first commit too, and `[a]` is a name, not a pattern.
        git.stage(&list(&["[a].txt"])).unwrap();
        assert_eq!(names(&git.changes().unwrap().staged), ["[a].txt"]);
        git.unstage(&list(&["[a].txt"])).unwrap();
        assert!(git.changes().unwrap().staged.is_empty());
        repo.commit("first");

        std::fs::remove_file(repo.path().join("gone.txt")).unwrap();
        repo.file("a.txt", "b\n");
        repo.file("-new file.txt", "n\n");
        git.stage(&list(&["gone.txt", "-new file.txt"])).unwrap();
        let now = git.changes().unwrap();
        assert_eq!(names(&now.staged), ["-new file.txt", "gone.txt"]);
        assert_eq!(names(&now.unstaged), ["a.txt"]);

        assert!(git.commit("  \n", PLAIN).is_err());
        let done = git
            .commit("--amend is just text\n\n#12 stays", PLAIN)
            .unwrap();
        assert_eq!(done.subject, "--amend is just text");
        assert_eq!(repo.git(&["log", "-1", "--format=%b"]), "#12 stays");
        assert_eq!(names(&git.changes().unwrap().unstaged), ["a.txt"]);
        let nothing = git.commit("nothing staged", PLAIN).unwrap_err().to_string();
        assert!(nothing.contains("no changes added"), "{nothing}");
    }

    #[test]
    fn a_failing_hook_stops_the_commit_and_says_why() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "a\n");
        repo.git(&["add", "a.txt"]);
        let hook = repo.path().join(".git/hooks/pre-commit");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, "#!/bin/sh\necho 'lint failed: a.txt'\nexit 1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let err = repo.open().commit("x", PLAIN).unwrap_err().to_string();
        assert!(err.contains("lint failed: a.txt"), "{err}");
    }

    #[test]
    fn discard_only_touches_what_was_asked() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "committed\n");
        repo.file("b.txt", "committed\n");
        repo.commit("first");
        repo.file("a.txt", "staged\n");
        repo.git(&["add", "a.txt"]);
        repo.file("a.txt", "disk\n");
        std::fs::remove_file(repo.path().join("b.txt")).unwrap();
        repo.file("new/x.txt", "x\n");
        repo.file("new/y.txt", "y\n");
        let git = repo.open();

        git.discard(&list(&["a.txt", "b.txt", "new/x.txt"]))
            .unwrap();
        assert_eq!(repo.read("a.txt").as_deref(), Some("staged\n"));
        assert_eq!(repo.read("b.txt").as_deref(), Some("committed\n"));
        assert_eq!(repo.read("new/x.txt"), None);
        assert_eq!(repo.read("new/y.txt").as_deref(), Some("y\n"));

        // One bad path and nothing happens at all.
        for bad in ["b.txt", "../outside.txt", "nope.txt"] {
            assert!(git.discard(&list(&["new/y.txt", bad])).is_err(), "{bad}");
        }
        assert_eq!(repo.read("new/y.txt").as_deref(), Some("y\n"));
        assert!(git.discard(&[]).is_err());
    }

    #[test]
    fn a_repository_inside_is_left_alone() {
        let Some(repo) = Repo::new() else { return };
        repo.file("inner/a.txt", "a\n");
        repo.git_in(&repo.path().join("inner"), &["init", "-q"]);
        let git = repo.open();
        assert_eq!(
            git.changes().unwrap().unstaged[0].kind,
            ChangeKind::Repository
        );
        assert!(git.stage(&list(&["inner/"])).is_err());
        assert!(git.discard(&list(&["inner/"])).is_err());
        assert!(repo.read("inner/a.txt").is_some());
    }

    #[test]
    fn push_and_pull_with_a_remote_on_disk() {
        let Some(repo) = Repo::new() else { return };
        let git = repo.open();
        repo.file("a.txt", "1\n");
        repo.commit("first");
        assert!(
            git.push(None)
                .unwrap_err()
                .to_string()
                .contains("no remote")
        );

        repo.git_in(
            &repo.outside(),
            &["init", "-q", "--bare", "-b", "main", "remote.git"],
        );
        repo.git(&["remote", "add", "origin", "../remote.git"]);
        assert!(
            git.pull()
                .unwrap_err()
                .to_string()
                .contains("doesn't follow")
        );
        git.push(None).unwrap();
        let now = git.changes().unwrap();
        assert!(now.has_upstream && now.ahead == 0);

        // Someone else pushes.
        repo.git_in(&repo.outside(), &["clone", "-q", "remote.git", "other"]);
        let other = repo.outside().join("other");
        let commit_there = |text: &str| {
            std::fs::write(other.join("a.txt"), text).unwrap();
            let who = ["-c", "user.name=O", "-c", "user.email=o@example.com"];
            let commit = ["-c", "commit.gpgsign=false", "commit", "-q", "-am", text];
            repo.git_in(&other, &[who.as_slice(), &commit].concat());
            repo.git_in(&other, &["push", "-q"]);
        };
        commit_there("2");
        git.pull().unwrap();
        assert_eq!(repo.read("a.txt").as_deref(), Some("2"));
        git.pull().unwrap();

        // Both sides moved: refused, and nothing is forced or merged.
        commit_there("3");
        repo.file("b.txt", "b\n");
        repo.commit("mine");
        let before = repo.git(&["rev-parse", "HEAD"]);
        assert!(git.push(None).is_err());
        let diverged = Pulled::Diverged {
            upstream: Target::Remote("origin/main".to_owned()),
            ahead: 1,
            behind: 1,
        };
        assert_eq!(git.pull().unwrap(), diverged);
        assert_eq!(git.sync().unwrap(), diverged);
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    }

    #[test]
    fn commit_all_takes_new_files_and_signs_off() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "1\n");
        repo.commit("first");
        repo.file("a.txt", "2\n");
        repo.file("new.txt", "new\n");
        repo.file("inner/x.txt", "x\n");
        repo.git_in(&repo.path().join("inner"), &["init", "-q"]);
        let git = repo.open();
        let all = CommitOptions {
            all: true,
            signoff: true,
        };
        assert!(git.commit("", all).is_err());
        assert!(git.changes().unwrap().staged.is_empty(), "nothing yet");
        git.commit("everything", all).unwrap();
        let left = git.changes().unwrap();
        assert_eq!(names(&left.unstaged), ["inner/"], "a repository of its own");
        let body = repo.git(&["log", "-1", "--format=%b"]);
        assert_eq!(body, "Signed-off-by: Test <test@example.com>");
    }

    #[test]
    fn undo_puts_the_last_commit_back_to_staged() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "1\n");
        repo.commit("first");
        repo.file("a.txt", "2\n");
        repo.commit("second\n\nwhy");
        repo.file("b.txt", "not committed\n");
        let git = repo.open();
        let head = || repo.git(&["rev-parse", "HEAD"]);
        let (first, second) = (repo.git(&["rev-parse", "HEAD~1"]), head());
        assert!(git.undo_commit(&first).is_err(), "not the last one");
        // The short id the window has is enough.
        assert_eq!(git.undo_commit(&second[..7]).unwrap(), "second\n\nwhy");
        assert_eq!(head(), first);
        let now = git.changes().unwrap();
        assert_eq!(names(&now.staged), ["a.txt"]);
        assert_eq!(names(&now.unstaged), ["b.txt"]);

        // The very first one too.
        assert_eq!(git.undo_commit(&first).unwrap(), "first");
        let now = git.changes().unwrap();
        assert_eq!(now.commit, None);
        assert_eq!(names(&now.staged), ["a.txt"]);
        assert!(git.undo_commit(&first).is_err());
    }

    #[test]
    fn undo_refuses_what_others_may_have() {
        let Some(repo) = Repo::new() else { return };
        repo.commit("first");
        repo.git(&["switch", "-q", "-c", "feat"]);
        repo.commit("on feat");
        repo.git(&["switch", "-q", "main"]);
        repo.commit("on main");
        repo.git(&["merge", "-q", "feat"]);
        let git = repo.open();
        let head = || repo.git(&["rev-parse", "HEAD"]);
        let merge = head();
        let err = git.undo_commit(&merge).unwrap_err().to_string();
        assert!(err.contains("merge"), "{err}");
        repo.commit("after it");
        repo.add_remote("origin");
        git.push(None).unwrap();
        let pushed = head();
        let err = git.undo_commit(&pushed).unwrap_err().to_string();
        assert!(err.contains("remote"), "{err}");
        assert_eq!(head(), pushed);
    }

    #[test]
    fn a_first_push_asks_where_to_and_sync_does_both() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "1\n");
        repo.commit("first");
        repo.add_remote("one");
        repo.add_remote("two");
        let git = repo.open();
        let ask = Pushed::WhichRemote {
            remotes: list(&["one", "two"]),
        };
        assert_eq!(git.push(None).unwrap(), ask);
        assert!(git.push(Some("--all")).is_err());
        assert!(git.push(Some("three")).is_err());
        assert_eq!(git.push(Some("two")).unwrap(), Pushed::Done);
        let upstream = repo.git(&["rev-parse", "--abbrev-ref", "@{upstream}"]);
        assert_eq!(upstream, "two/main");

        // Somebody else pushes, and there's something to push here.
        repo.git_in(&repo.outside(), &["clone", "-q", "two.git", "other"]);
        let other = repo.outside().join("other");
        std::fs::write(other.join("b.txt"), "b\n").unwrap();
        repo.git_in(&other, &["add", "-A"]);
        let who = ["-c", "user.name=O", "-c", "user.email=o@example.com"];
        let commit = ["-c", "commit.gpgsign=false", "commit", "-q", "-m", "theirs"];
        repo.git_in(&other, &[who.as_slice(), &commit].concat());
        repo.git_in(&other, &["push", "-q"]);
        assert_eq!(git.sync().unwrap(), Pulled::Done);
        assert!(repo.read("b.txt").is_some());
        repo.commit("mine");
        assert_eq!(git.sync().unwrap(), Pulled::Done);
        assert_eq!(git.changes().unwrap().ahead, 0);
        let theirs = repo.git_in(
            &repo.outside().join("two.git"),
            &["log", "-1", "--format=%s"],
        );
        assert_eq!(theirs, "mine");
    }
}
