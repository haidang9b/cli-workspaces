//! Merge, rebase, cherry-pick and revert: starting one, and what to do with
//! one that stopped halfway. Each only because the user picked it.

use std::fs;

use serde::{Deserialize, Serialize};

use super::branches::Target;
use super::run::{Git, Result, refuse};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OperationKind {
    Merge,
    Rebase,
    CherryPick,
    Revert,
    /// `git am`, which only a terminal starts and ends.
    ApplyMail,
}

/// One that isn't finished, no matter who started it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Operation {
    pub kind: OperationKind,
    /// git's words for it: `Merge branch 'feat'`. May be empty.
    pub what: String,
    /// The branch being rebased: meanwhile, none is checked out.
    pub branch: Option<String>,
    /// How far a rebase is: commit `step` of `total`. Otherwise 0.
    pub step: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Continue,
    /// Leave out the commit it stopped at.
    Skip,
    /// Back to how it was before.
    Abort,
}

/// How something ended that may stop at conflicts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Outcome {
    /// It stopped: there are conflicts to settle.
    pub conflicts: bool,
    /// There's another commit now. Without conflicts, `false` means there was
    /// nothing to do.
    pub moved: bool,
}

impl Git {
    pub(super) fn has_conflicts(&self) -> Result<bool> {
        let unmerged = self.read(&["ls-files", "--unmerged", "-z"])?;
        Ok(!unmerged.stdout.is_empty())
    }

    /// Run something that may stop at conflicts, which isn't a failure.
    pub(super) fn merging(&self, args: &[&str]) -> Result<Outcome> {
        if self.has_conflicts()? {
            return refuse("there are files with conflicts; settle and stage them first");
        }
        self.until_conflicts(args)
    }

    fn until_conflicts(&self, args: &[&str]) -> Result<Outcome> {
        let before = self.commit_id("HEAD")?;
        let result = self.write(args, None);
        let conflicts = result.is_err() && self.has_conflicts()?;
        if !conflicts {
            result?;
        }
        Ok(Outcome {
            conflicts,
            moved: self.commit_id("HEAD")? != before,
        })
    }
}

impl Git {
    /// What git is in the middle of here, if anything.
    pub fn operation(&self) -> Option<Operation> {
        let dir = self.git_dir()?;
        let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap_or_default();
        let first_line = |name: &str| read(name).lines().next().unwrap_or_default().to_owned();
        let number = |name: &str| read(name).trim().parse().unwrap_or(0);
        let simple = |kind| Operation {
            kind,
            what: first_line("MERGE_MSG"),
            branch: None,
            step: 0,
            total: 0,
        };
        // A rebase first: while it is stopped, a commit is being picked too.
        for (at, step, total) in [
            ("rebase-merge", "msgnum", "end"),
            ("rebase-apply", "next", "last"),
        ] {
            if !dir.join(at).is_dir() {
                continue;
            }
            let mail = dir.join(at).join("applying").exists();
            return Some(Operation {
                kind: if mail {
                    OperationKind::ApplyMail
                } else {
                    OperationKind::Rebase
                },
                what: first_line(&format!("{at}/message")),
                branch: read(&format!("{at}/head-name"))
                    .trim()
                    .strip_prefix("refs/heads/")
                    .map(str::to_owned),
                step: number(&format!("{at}/{step}")),
                total: number(&format!("{at}/{total}")),
            });
        }
        [
            ("MERGE_HEAD", OperationKind::Merge),
            ("CHERRY_PICK_HEAD", OperationKind::CherryPick),
            ("REVERT_HEAD", OperationKind::Revert),
        ]
        .into_iter()
        .find(|(file, _)| dir.join(file).exists())
        .map(|(_, kind)| simple(kind))
    }

    /// Merge `target` into what is checked out.
    pub fn merge(&self, target: &Target) -> Result<Outcome> {
        self.target_commit(target)?;
        // git writes the name into the message as it's given here, so the short one,
        // unless that is something else too.
        let (full, short) = (target.full(), target.short());
        let known = self.read(&["rev-parse", "--symbolic-full-name", short])?;
        let name = if known.text().trim() == full {
            short
        } else {
            full.strip_prefix("refs/").unwrap_or(&full)
        };
        self.merging(&["merge", "--no-edit", name])
    }

    /// How many commits a rebase onto `target` would make anew that are on a
    /// remote already. Sending those again would take a force push.
    pub fn rebase_rewrites(&self, target: &Target) -> Result<u32> {
        let onto = self.target_commit(target)?;
        let count = |args: &[&str]| -> Result<u32> {
            let output = self.read(&[&["rev-list", "--count"], args].concat())?;
            Ok(output.text().trim().parse().unwrap_or(0))
        };
        let (own, not_onto) = ("HEAD", format!("^{onto}"));
        // It is on top of it already, in a straight line: git leaves it as it is.
        if count(&[&onto, "^HEAD"])? == 0 && count(&["--merges", own, &not_onto])? == 0 {
            return Ok(0);
        }
        let all = count(&[own, &not_onto])?;
        let unpushed = count(&[own, &not_onto, "--not", "--remotes"])?;
        Ok(all.saturating_sub(unpushed))
    }

    /// Make the commits of this branch anew on top of `target`.
    pub fn rebase(&self, target: &Target) -> Result<Outcome> {
        self.target_commit(target)?;
        self.merging(&["rebase", &target.full()])
    }

    pub fn cherry_pick(&self, id: &str) -> Result<Outcome> {
        self.pick(&["cherry-pick"], id)
    }

    pub fn revert(&self, id: &str) -> Result<Outcome> {
        self.pick(&["revert", "--no-edit"], id)
    }

    fn pick(&self, command: &[&str], id: &str) -> Result<Outcome> {
        let id = self.target_commit(&Target::Commit(id.to_owned()))?;
        let mut args = command.to_vec();
        // Of a merge, what it brought into its first parent, as History shows it.
        if self.commit_id(&format!("{id}^2"))?.is_some() {
            args.extend(["--mainline", "1"]);
        }
        args.push(&id);
        self.merging(&args)
    }

    /// Go on with the unfinished `kind`, or end it.
    pub fn step(&self, kind: OperationKind, step: Step) -> Result<Outcome> {
        // What the user saw may be over, or be another one by now.
        if self.operation().map(|now| now.kind) != Some(kind) {
            return refuse("that isn't going on anymore");
        }
        let command = match kind {
            OperationKind::Merge => "merge",
            OperationKind::Rebase => "rebase",
            OperationKind::CherryPick => "cherry-pick",
            OperationKind::Revert => "revert",
            OperationKind::ApplyMail => {
                return refuse("this was started with `git am`; finish it in a terminal");
            }
        };
        match step {
            Step::Continue => self.merging(&[command, "--continue"]),
            Step::Skip if kind == OperationKind::Merge => {
                refuse("a merge has nothing to skip; continue or abort it")
            }
            Step::Skip => self.until_conflicts(&[command, "--skip"]),
            Step::Abort => self.until_conflicts(&[command, "--abort"]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::Repo;
    use super::*;

    const MOVED: Outcome = Outcome {
        conflicts: false,
        moved: true,
    };

    fn branch(name: &str) -> Target {
        Target::Branch(name.to_owned())
    }

    /// `main` (checked out) and `feat` have a commit each since they split.
    fn split(main: &str, feat: &str) -> Option<Repo> {
        let repo = Repo::new()?;
        repo.file("a.txt", "1\n");
        repo.file("b.txt", "1\n");
        repo.commit("first");
        repo.git(&["switch", "-q", "-c", "feat"]);
        repo.file(feat, "feat\n");
        repo.commit("on feat");
        repo.git(&["switch", "-q", "main"]);
        repo.file(main, "main\n");
        repo.commit("on main");
        Some(repo)
    }

    fn subjects(repo: &Repo) -> String {
        repo.git(&["log", "--format=%s", "--topo-order"])
            .replace('\n', ", ")
    }

    #[test]
    fn a_merge_without_conflicts() {
        let Some(repo) = split("a.txt", "b.txt") else {
            return;
        };
        let git = repo.open();
        assert_eq!(git.merge(&branch("feat")).unwrap(), MOVED);
        assert_eq!(repo.read("b.txt").as_deref(), Some("feat\n"));
        let subject = repo.git(&["log", "-1", "--format=%s"]);
        assert_eq!(subject, "Merge branch 'feat'");
        assert_eq!(git.merge(&branch("feat")).unwrap(), Outcome::default());
        assert!(git.merge(&branch("--abort")).is_err());
        assert_eq!(git.operation(), None);

        // With a tag of the same name, it's still the branch.
        repo.git(&["tag", "feat", "HEAD~1"]);
        repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
        assert_eq!(git.merge(&branch("feat")).unwrap(), MOVED);
        assert_eq!(repo.read("b.txt").as_deref(), Some("feat\n"));
    }

    #[test]
    fn a_merge_with_conflicts_can_be_finished() {
        let Some(repo) = split("a.txt", "a.txt") else {
            return;
        };
        let git = repo.open();
        let outcome = git.merge(&branch("feat")).unwrap();
        assert!(outcome.conflicts && !outcome.moved);
        let now = git.operation().unwrap();
        assert_eq!(now.kind, OperationKind::Merge);
        assert_eq!(now.what, "Merge branch 'feat'");

        // Not before the conflicts are settled, and not as something else.
        assert!(git.step(OperationKind::Merge, Step::Continue).is_err());
        assert!(git.step(OperationKind::Rebase, Step::Abort).is_err());
        assert!(git.merge(&branch("feat")).is_err());

        repo.file("a.txt", "both\n");
        git.stage(&["a.txt".to_owned()]).unwrap();
        let outcome = git.step(OperationKind::Merge, Step::Continue).unwrap();
        assert_eq!(outcome, MOVED);
        assert_eq!(git.operation(), None);
        let message = repo.git(&["log", "-1", "--format=%B"]);
        assert_eq!(message, "Merge branch 'feat'", "without git's comments");
        assert!(git.step(OperationKind::Merge, Step::Abort).is_err());
    }

    #[test]
    fn aborting_goes_back_to_before() {
        let Some(repo) = split("a.txt", "a.txt") else {
            return;
        };
        let git = repo.open();
        let before = repo.git(&["rev-parse", "HEAD"]);
        for (kind, start) in [
            (OperationKind::Merge, Git::merge as fn(&Git, &Target) -> _),
            (OperationKind::Rebase, Git::rebase),
        ] {
            assert!(start(&git, &branch("feat")).unwrap().conflicts, "{kind:?}");
            git.step(kind, Step::Abort).unwrap();
            assert_eq!(git.operation(), None, "{kind:?}");
            assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
            assert_eq!(repo.read("a.txt").as_deref(), Some("main\n"));
            assert_eq!(repo.git(&["branch", "--show-current"]), "main");
        }
    }

    #[test]
    fn a_rebase_says_how_far_it_is_and_can_skip() {
        let Some(repo) = split("a.txt", "a.txt") else {
            return;
        };
        repo.file("c.txt", "c\n");
        repo.commit("second on main");
        let git = repo.open();
        assert!(git.rebase(&branch("feat")).unwrap().conflicts);
        let now = git.operation().unwrap();
        assert_eq!(now.kind, OperationKind::Rebase);
        assert_eq!(now.branch.as_deref(), Some("main"));
        assert_eq!((now.step, now.total), (1, 2));
        git.step(OperationKind::Rebase, Step::Skip).unwrap();
        assert_eq!(git.operation(), None);
        assert_eq!(subjects(&repo), "second on main, on feat, first");
        assert_eq!(repo.git(&["branch", "--show-current"]), "main");
    }

    #[test]
    fn a_rebase_that_continues_keeps_the_messages() {
        let Some(repo) = split("a.txt", "a.txt") else {
            return;
        };
        let git = repo.open();
        assert!(git.rebase(&branch("feat")).unwrap().conflicts);
        repo.file("a.txt", "both\n");
        git.stage(&["a.txt".to_owned()]).unwrap();
        let outcome = git.step(OperationKind::Rebase, Step::Continue).unwrap();
        assert!(!outcome.conflicts);
        assert_eq!(subjects(&repo), "on main, on feat, first");
    }

    #[test]
    fn rebasing_counts_the_commits_that_were_pushed() {
        let Some(repo) = split("a.txt", "b.txt") else {
            return;
        };
        let git = repo.open();
        assert_eq!(git.rebase_rewrites(&branch("feat")).unwrap(), 0);
        repo.add_remote("origin");
        repo.git(&["push", "-q", "origin", "main"]);
        repo.commit("not pushed");
        assert_eq!(git.rebase_rewrites(&branch("feat")).unwrap(), 1);
        // Onto something it has already, nothing is made anew.
        let first = Target::Commit(repo.git(&["rev-parse", "main~2"]));
        assert_eq!(git.rebase_rewrites(&first).unwrap(), 0);
    }

    #[test]
    fn cherry_pick_and_revert() {
        let Some(repo) = split("a.txt", "b.txt") else {
            return;
        };
        let git = repo.open();
        let feat = repo.git(&["rev-parse", "feat"]);
        assert_eq!(git.cherry_pick(&feat).unwrap(), MOVED);
        assert_eq!(repo.read("b.txt").as_deref(), Some("feat\n"));
        let head = repo.git(&["rev-parse", "HEAD"]);
        assert_eq!(git.revert(&head).unwrap(), MOVED);
        assert_eq!(repo.read("b.txt").as_deref(), Some("1\n"));
        assert_eq!(
            repo.git(&["log", "-1", "--format=%s"]),
            "Revert \"on feat\""
        );
        for bad in ["--abort", "", "main..feat", "0000000000"] {
            assert!(git.cherry_pick(bad).is_err(), "{bad}");
            assert!(git.revert(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_merge_commit_is_reverted_as_what_it_brought_in() {
        let Some(repo) = split("a.txt", "b.txt") else {
            return;
        };
        let git = repo.open();
        git.merge(&branch("feat")).unwrap();
        let merge = repo.git(&["rev-parse", "HEAD"]);
        git.revert(&merge).unwrap();
        assert_eq!(repo.read("b.txt").as_deref(), Some("1\n"));
        assert_eq!(repo.read("a.txt").as_deref(), Some("main\n"));
    }

    #[test]
    fn a_cherry_pick_with_nothing_left_to_do_can_be_skipped() {
        let Some(repo) = split("a.txt", "b.txt") else {
            return;
        };
        let git = repo.open();
        repo.file("b.txt", "feat\n");
        repo.commit("the same by hand");
        let feat = repo.git(&["rev-parse", "feat"]);
        assert!(git.cherry_pick(&feat).is_err());
        let now = git.operation().unwrap();
        assert_eq!(now.kind, OperationKind::CherryPick);
        assert_eq!(now.what, "on feat");
        git.step(OperationKind::CherryPick, Step::Skip).unwrap();
        assert_eq!(git.operation(), None);
        assert_eq!(subjects(&repo), "the same by hand, on main, first");
    }

    #[test]
    fn each_worktree_has_its_own() {
        let Some(repo) = split("a.txt", "a.txt") else {
            return;
        };
        repo.git(&["worktree", "add", "-q", "../other", "feat"]);
        let git = repo.open();
        let other = Git::open(git.bin(), &repo.outside().join("other")).unwrap();
        assert!(other.merge(&branch("main")).unwrap().conflicts);
        assert_eq!(other.operation().unwrap().kind, OperationKind::Merge);
        assert_eq!(git.operation(), None);
    }
}
