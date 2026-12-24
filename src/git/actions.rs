//! What the review panel can change, each only when the user clicks it: stage,
//! unstage, discard, commit, push, pull, fetch.
//!
//! These run the same commands the user would type, with their hooks and
//! settings. Nothing here forces: no force push, no amend, and a pull only
//! moves the branch forward (it never merges or rebases).

use serde::Serialize;

use super::changes::{ChangeKind, FileChange};
use super::diff::is_inside;
use super::run::{Git, GitError, Result, refuse};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Committed {
    /// The new commit's short id.
    pub id: String,
    pub subject: String,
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
    pub fn commit(&self, message: &str) -> Result<Committed> {
        if message.trim().is_empty() {
            return refuse("write a commit message first");
        }
        // From stdin: any length, and nothing in it is taken for an option.
        self.write(
            &["commit", "--quiet", "--file=-"],
            Some(message.trim().as_bytes().to_vec()),
        )?;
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
    /// on `origin` (or the only other remote), which it then follows.
    pub fn push(&self) -> Result<()> {
        let now = self.changes()?;
        let Some(branch) = now.branch else {
            return refuse("no branch is checked out, so there's nothing to push");
        };
        if now.has_upstream {
            return self.write(&["push"], None).map(drop);
        }
        let remotes = self.read(&["remote"])?.text();
        let remotes: Vec<&str> = remotes.lines().collect();
        let remote = match remotes[..] {
            [] => {
                return refuse(
                    "this repository has no remote to push to; add one with `git remote add`",
                );
            }
            [only] => only,
            _ if remotes.contains(&"origin") => "origin",
            _ => {
                return refuse(format!(
                    "there are several remotes; choose one the first time: git push -u <remote> {branch}"
                ));
            }
        };
        let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
        self.write(&["push", "--set-upstream", "--", remote, &refspec], None)
            .map(drop)
    }

    /// Fetch, and move this branch forward to its upstream. When both have new
    /// commits it says so and changes nothing.
    pub fn pull(&self) -> Result<()> {
        self.fetch()?;
        let now = self.changes()?;
        if !now.has_upstream {
            return refuse(
                "this branch doesn't follow a remote branch yet, so there's nothing to pull",
            );
        }
        if now.behind == 0 {
            return Ok(());
        }
        if now.ahead > 0 {
            return refuse(format!(
                "this branch and its remote both have new commits ({} here, {} there); \
                 merge or rebase in a terminal",
                now.ahead, now.behind
            ));
        }
        self.write(&["merge", "--ff-only", "--quiet", "@{upstream}"], None)
            .map(drop)
    }

    /// Ask the remote what's new, without changing any branch of yours.
    pub fn fetch(&self) -> Result<()> {
        self.write(&["fetch", "--quiet"], None).map(drop)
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

        assert!(git.commit("  \n").is_err());
        let done = git.commit("--amend is just text\n\n#12 stays").unwrap();
        assert_eq!(done.subject, "--amend is just text");
        assert_eq!(repo.git(&["log", "-1", "--format=%b"]), "#12 stays");
        assert_eq!(names(&git.changes().unwrap().unstaged), ["a.txt"]);
        let nothing = git.commit("nothing staged").unwrap_err().to_string();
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
        let err = repo.open().commit("x").unwrap_err().to_string();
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
        assert!(git.push().unwrap_err().to_string().contains("no remote"));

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
        git.push().unwrap();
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
        assert!(git.push().is_err());
        assert!(
            git.pull()
                .unwrap_err()
                .to_string()
                .contains("both have new commits")
        );
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    }
}
