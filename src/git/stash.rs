//! The stash: uncommitted changes put aside, and taken back.
//!
//! All worktrees of a repository, and every terminal, share one list. So a
//! stash is known here by its commit id: `stash@{0}` is another one as soon as
//! somebody else stashes.

use serde::{Deserialize, Serialize};

use super::changes::FileChange;
use super::diff::is_commit_id;
use super::operation::Outcome;
use super::run::{Git, GitError, Result, refuse};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stash {
    /// The full id of its commit.
    pub id: String,
    /// What the user wrote. `None` when they wrote nothing.
    pub message: Option<String>,
    /// Without a message, the commit it was made on: `4f2a9c8 Fix the cart`. Else empty.
    pub on: String,
    /// `None` when no branch was checked out.
    pub branch: Option<String>,
    /// When it was made, in seconds since 1970.
    pub time: i64,
}

/// What a stash holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StashFiles {
    pub files: Vec<FileChange>,
    /// Files that weren't tracked, and the commit they are in.
    pub untracked: Vec<FileChange>,
    pub untracked_id: Option<String>,
}

/// What to put in the stash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StashWhat {
    /// Changes to files git knows.
    Tracked,
    /// Those, and new files (not ignored ones).
    All,
    /// Only what's staged.
    Staged,
}

impl Git {
    /// Newest first.
    pub fn stashes(&self) -> Result<Vec<Stash>> {
        let output = self.read(&[
            "stash",
            "list",
            "-z",
            "--no-show-signature",
            "--format=%H%x1f%ct%x1f%gs",
        ])?;
        Ok(output
            .fields()
            .iter()
            .filter_map(|one| parse(one))
            .collect())
    }

    /// Put changes aside. Returns the new stash's id.
    pub fn stash(&self, message: &str, what: StashWhat) -> Result<String> {
        let before = self.stashes()?;
        let message = format!("--message={}", message.trim());
        let mut args = vec!["stash", "push", "--quiet"];
        match what {
            StashWhat::Tracked => {}
            StashWhat::All => args.push("--include-untracked"),
            StashWhat::Staged => args.push("--staged"),
        }
        if message != "--message=" {
            args.push(&message);
        }
        const NOTHING: &str = "there's nothing to stash";
        match self.write(&args, None) {
            Err(GitError::Failed(why)) if why.contains("No staged changes") => {
                return refuse(NOTHING);
            }
            other => other?,
        };
        // Another worktree may have stashed at the same moment: ours is on our branch.
        let branch = self.head_branch()?;
        let new = self
            .stashes()?
            .into_iter()
            .find(|one| one.branch == branch && before.iter().all(|old| old.id != one.id));
        match new {
            Some(stash) => Ok(stash.id),
            None => refuse(NOTHING),
        }
    }

    /// Where `id` is in the list now.
    fn stash_position(&self, id: &str) -> Result<usize> {
        match self.stashes()?.iter().position(|one| one.id == id) {
            Some(at) => Ok(at),
            None => refuse("this stash isn't there anymore"),
        }
    }

    /// Bring the changes of a stash back. With `drop` it leaves the list, unless
    /// there were conflicts.
    pub fn unstash(&self, id: &str, drop: bool) -> Result<Outcome> {
        self.stash_position(id)?;
        let outcome = match self.merging(&["stash", "apply", "--quiet", "--index", id]) {
            // What was staged doesn't fit anymore: then it comes back as not staged.
            Err(GitError::Failed(why)) if why.contains("without --index") => {
                self.merging(&["stash", "apply", "--quiet", id])?
            }
            other => other?,
        };
        if drop && !outcome.conflicts {
            self.drop_stashes(&[id.to_owned()])?;
        }
        Ok(outcome)
    }

    /// Take stashes off the list.
    pub fn drop_stashes(&self, ids: &[String]) -> Result<()> {
        for id in ids {
            let entry = format!("stash@{{{}}}", self.stash_position(id)?);
            self.write(&["stash", "drop", "--quiet", &entry], None)?;
        }
        Ok(())
    }

    pub fn stash_files(&self, id: &str) -> Result<StashFiles> {
        // A stash is a commit; new files are in a third parent without a parent of its own.
        let files = |id: &str| -> Result<Vec<FileChange>> {
            let shown = self.shown_commit(id)?;
            let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
            let mut files = self.files_between(&shown)?;
            for file in &mut files {
                id.clone_into(&mut file.stamp);
            }
            Ok(files)
        };
        if !is_commit_id(id) {
            return refuse(format!("{id:?} isn't a stash"));
        }
        let untracked_id = self.commit_id(&format!("{id}^3"))?;
        Ok(StashFiles {
            files: files(id)?,
            untracked: untracked_id.as_deref().map_or(Ok(Vec::new()), files)?,
            untracked_id,
        })
    }
}

/// `<id> <time> WIP on main: 4f2a9c8 Subject`, or `On main: message`, or whatever
/// `git stash store` was given.
fn parse(record: &str) -> Option<Stash> {
    let mut parts = record.splitn(3, '\x1f');
    let (id, time, text) = (parts.next()?, parts.next()?, parts.next()?);
    let (unnamed, rest) = match text.strip_prefix("WIP on ") {
        Some(rest) => (true, Some(rest)),
        None => (false, text.strip_prefix("On ")),
    };
    let (branch, text) = rest
        .and_then(|rest| rest.split_once(": "))
        .map_or((None, text), |(branch, text)| (Some(branch), text));
    Some(Stash {
        id: id.to_owned(),
        message: (!unnamed).then(|| text.to_owned()),
        on: if unnamed { text } else { "" }.to_owned(),
        branch: branch
            .filter(|name| *name != "(no branch)")
            .map(str::to_owned),
        time: time.parse().unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::super::testing::Repo;
    use super::*;

    fn changed_repo() -> Option<Repo> {
        let repo = Repo::new()?;
        repo.file("a.txt", "1\n");
        repo.file("b.txt", "1\n");
        repo.commit("The first one: with a colon");
        repo.file("a.txt", "2\n");
        repo.file("b.txt", "2\n");
        repo.git(&["add", "b.txt"]);
        repo.file("new.txt", "new\n");
        Some(repo)
    }

    fn paths(files: &[FileChange]) -> Vec<&str> {
        files.iter().map(|file| file.path.as_str()).collect()
    }

    #[test]
    fn each_kind_takes_what_it_says() {
        for (what, left) in [
            (StashWhat::Tracked, "?? new.txt"),
            (StashWhat::All, ""),
            (StashWhat::Staged, "M a.txt\n?? new.txt"),
        ] {
            let Some(repo) = changed_repo() else { return };
            let git = repo.open();
            let id = git.stash("", what).unwrap();
            assert_eq!(repo.git(&["status", "--short"]), left, "{what:?}");
            // And back, with what was staged staged again.
            assert_eq!(git.unstash(&id, true).unwrap(), Outcome::default());
            let now = repo.git(&["status", "--short"]);
            assert_eq!(now, "M a.txt\nM  b.txt\n?? new.txt", "{what:?}");
            assert_eq!(git.stashes().unwrap(), []);
        }
    }

    #[test]
    fn the_list_has_messages_branches_and_what_they_were_made_on() {
        let Some(repo) = changed_repo() else { return };
        let git = repo.open();
        git.stash(" --staged: is just text ", StashWhat::Staged)
            .unwrap();
        git.stash("", StashWhat::All).unwrap();
        let all = git.stashes().unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].message, None);
        assert_eq!(all[0].branch.as_deref(), Some("main"));
        assert!(all[0].on.ends_with("The first one: with a colon"));
        assert_eq!(all[1].message.as_deref(), Some("--staged: is just text"));
        assert!(all[1].time > 0);

        repo.git(&["switch", "-q", "--detach"]);
        repo.file("a.txt", "3\n");
        git.stash("on nothing", StashWhat::Tracked).unwrap();
        assert_eq!(git.stashes().unwrap()[0].branch, None);
    }

    #[test]
    fn nothing_to_stash_is_said_and_makes_no_entry() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "1\n");
        repo.commit("first");
        repo.file("new.txt", "new\n");
        let git = repo.open();
        for what in [StashWhat::Tracked, StashWhat::Staged] {
            let err = git.stash("x", what).unwrap_err().to_string();
            assert!(err.contains("nothing to stash"), "{err}");
        }
        assert_eq!(git.stashes().unwrap(), []);
    }

    #[test]
    fn its_files_include_new_ones() {
        let Some(repo) = changed_repo() else { return };
        let git = repo.open();
        let id = git.stash("", StashWhat::All).unwrap();
        let held = git.stash_files(&id).unwrap();
        assert_eq!(paths(&held.files), ["a.txt", "b.txt"]);
        assert_eq!(paths(&held.untracked), ["new.txt"]);
        // Shown like the files of a commit.
        let source = super::super::Source::Commit {
            id: held.untracked_id.unwrap(),
        };
        let diff = git.file_diff(&source, "new.txt", None).unwrap();
        assert_eq!(diff.hunks[0].lines[0].text, "new");

        repo.file("a.txt", "3\n");
        let id = git.stash("", StashWhat::Tracked).unwrap();
        assert_eq!(git.stash_files(&id).unwrap().untracked_id, None);
        assert!(git.stash_files("--all").is_err());
    }

    #[test]
    fn the_one_that_was_clicked_is_used_even_when_the_list_moved() {
        let Some(repo) = changed_repo() else { return };
        let git = repo.open();
        let first = git.stash("first", StashWhat::Tracked).unwrap();
        // A terminal stashes something else: `stash@{0}` isn't the first anymore.
        repo.file("a.txt", "9\n");
        repo.git(&["stash", "push", "-q", "-m", "somebody else's"]);
        assert_eq!(git.unstash(&first, false).unwrap(), Outcome::default());
        assert_eq!(repo.read("a.txt").as_deref(), Some("2\n"));
        assert_eq!(git.stashes().unwrap().len(), 2, "applying keeps it");

        git.drop_stashes(std::slice::from_ref(&first)).unwrap();
        let left = git.stashes().unwrap();
        assert_eq!(left[0].message.as_deref(), Some("somebody else's"));
        assert_eq!(left.len(), 1);
        for gone in [first.as_str(), "stash@{0}", ""] {
            assert!(git.unstash(gone, true).is_err(), "{gone:?}");
            assert!(git.drop_stashes(&[gone.to_owned()]).is_err(), "{gone:?}");
        }
        assert_eq!(git.stashes().unwrap().len(), 1);
    }

    #[test]
    fn a_pop_that_conflicts_keeps_the_stash() {
        let Some(repo) = changed_repo() else { return };
        let git = repo.open();
        let id = git.stash("", StashWhat::Tracked).unwrap();
        repo.file("a.txt", "another 2\n");
        repo.commit("second");
        let outcome = git.unstash(&id, true).unwrap();
        assert!(outcome.conflicts);
        assert_eq!(paths(&git.changes().unwrap().conflicted), ["a.txt"]);
        assert_eq!(git.stashes().unwrap().len(), 1);
    }

    #[test]
    fn a_stash_never_overwrites_newer_changes() {
        let Some(repo) = changed_repo() else { return };
        let git = repo.open();
        let id = git.stash("", StashWhat::Tracked).unwrap();
        repo.file("a.txt", "newer\n");
        assert!(git.unstash(&id, true).is_err());
        assert_eq!(repo.read("a.txt").as_deref(), Some("newer\n"));
        assert_eq!(git.stashes().unwrap().len(), 1);
    }
}
