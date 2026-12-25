//! Branches and tags: what there is, and which one is checked out.
//!
//! Switching never throws anything away. When uncommitted changes are in the
//! way it says so, and only [`Carry`], which the user picks, moves them.

use serde::{Deserialize, Serialize};

use super::diff::is_commit_id;
use super::remotes::Remote;
use super::run::{Git, GitError, Result, refuse};
use super::stash::StashWhat;
use super::worktree::native;
use crate::paths::comparable;

/// Commits made on no branch are counted up to here.
const MAX_LOOSE: &str = "--max-count=1000";

/// Something that can be checked out, merged, or be the start of a branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "name", rename_all = "camelCase")]
pub enum Target {
    /// What is checked out now.
    Head,
    Branch(String),
    /// With its remote: `origin/main`.
    Remote(String),
    Tag(String),
    Commit(String),
}

impl Target {
    /// Its full name, so that a branch and a tag with the same name aren't mixed up.
    pub(super) fn full(&self) -> String {
        match self {
            Self::Head => "HEAD".to_owned(),
            Self::Branch(name) => format!("refs/heads/{name}"),
            Self::Remote(name) => format!("refs/remotes/{name}"),
            Self::Tag(name) => format!("refs/tags/{name}"),
            Self::Commit(id) => id.clone(),
        }
    }

    pub(super) fn short(&self) -> &str {
        match self {
            Self::Head => "what is checked out",
            Self::Branch(name) | Self::Remote(name) | Self::Tag(name) | Self::Commit(name) => name,
        }
    }
}

/// A branch, remote branch or tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Branch {
    pub name: String,
    /// Short id of its commit.
    pub id: String,
    /// When its last commit was made, in seconds since 1970.
    pub time: i64,
    pub subject: String,
    /// The remote branch it follows: `origin/main`.
    pub upstream: Option<String>,
    /// The other worktree it is checked out in.
    pub worktree: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Branches {
    /// `None` when no branch is checked out.
    pub current: Option<String>,
    /// Commits that only what is checked out points at: leaving loses them.
    pub loose: u32,
    /// Newest first, like the others.
    pub local: Vec<Branch>,
    pub remote: Vec<Branch>,
    pub tags: Vec<Branch>,
    pub remotes: Vec<Remote>,
}

/// What to do with uncommitted changes that are in the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Carry {
    /// Leave everything as it is, and say what's in the way.
    Ask,
    /// Put them in the stash.
    Stash,
    /// Put them back on the other side.
    Along,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Switched {
    /// `branch` is `None` for a tag or a commit. `conflicts`: the changes that
    /// came along don't fit; they are marked in the files, and still in the stash.
    Done {
        branch: Option<String>,
        conflicts: bool,
    },
    /// Nothing happened: these files have changes that would be lost.
    Blocked { files: Vec<String> },
    /// Nothing happened: the branch is checked out in the worktree at `path`.
    Elsewhere { branch: String, path: String },
}

/// Files that stop git from switching or merging.
#[derive(Debug, PartialEq, Eq)]
struct InTheWay {
    files: Vec<String>,
    /// At least one of them isn't tracked.
    untracked: bool,
}

impl Git {
    /// Everything that can be checked out, and the remotes.
    pub fn branches(&self) -> Result<Branches> {
        let output = self.read(&[
            "for-each-ref",
            "--sort=-creatordate",
            "--format=%(HEAD)%00%(refname)%00%(objectname:short)%00%(*objectname:short)%00\
             %(creatordate:unix)%00%(upstream)%00%(worktreepath)%00%(symref)%00%(contents:subject)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ])?;
        let here = comparable(self.root());
        let mut all = Branches::default();
        for line in output.text().lines() {
            let fields: Vec<&str> = line.splitn(9, '\0').collect();
            let [
                head,
                full,
                id,
                peeled,
                time,
                upstream,
                worktree,
                symref,
                subject,
            ] = fields[..]
            else {
                continue; // the last one, when there were too many
            };
            // origin/HEAD only repeats another name.
            if !symref.is_empty() {
                continue;
            }
            let (list, name) = if let Some(name) = full.strip_prefix("refs/heads/") {
                (&mut all.local, name)
            } else if let Some(name) = full.strip_prefix("refs/remotes/") {
                (&mut all.remote, name)
            } else if let Some(name) = full.strip_prefix("refs/tags/") {
                (&mut all.tags, name)
            } else {
                continue;
            };
            if head == "*" {
                all.current = Some(name.to_owned());
            }
            list.push(Branch {
                name: name.to_owned(),
                id: if peeled.is_empty() { id } else { peeled }.to_owned(),
                time: time.parse().unwrap_or(0),
                subject: subject.to_owned(),
                upstream: upstream.strip_prefix("refs/remotes/").map(str::to_owned),
                worktree: Some(native(worktree))
                    .filter(|path| !path.is_empty() && comparable(path.as_ref()) != here),
            });
        }
        if all.current.is_none() {
            all.loose = self.loose_commits()?;
        }
        all.remotes = self.remotes()?;
        Ok(all)
    }

    /// Commits that only HEAD points at, when it's on no branch.
    fn loose_commits(&self) -> Result<u32> {
        if self.commit_id("HEAD")?.is_none() || self.head_branch()?.is_some() {
            return Ok(0);
        }
        let count = self.read(&[
            "rev-list",
            "--count",
            MAX_LOOSE,
            "HEAD",
            "--not",
            "--branches",
            "--remotes",
            "--tags",
        ])?;
        Ok(count.text().trim().parse().unwrap_or(0))
    }

    /// The branch that is checked out, even one without commits yet.
    pub(super) fn head_branch(&self) -> Result<Option<String>> {
        match self.read(&["symbolic-ref", "--quiet", "HEAD"]) {
            Ok(output) => Ok(output
                .text()
                .trim()
                .strip_prefix("refs/heads/")
                .map(str::to_owned)),
            Err(GitError::Failed(_)) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// The commit `target` stands for.
    pub(super) fn target_commit(&self, target: &Target) -> Result<String> {
        if let Target::Commit(id) = target
            && !is_commit_id(id)
        {
            return refuse(format!("{id:?} isn't a commit id"));
        }
        // Where only a short name will do, it would be taken for an option.
        if target.short().starts_with('-') {
            return refuse(format!("{:?} isn't a branch or tag", target.short()));
        }
        match self.commit_id(&target.full())? {
            Some(id) => Ok(id),
            None => refuse(format!("{} isn't there anymore", target.short())),
        }
    }

    /// Check out `target`, or a new branch `create` that starts there.
    pub fn switch(&self, target: &Target, create: Option<&str>, carry: Carry) -> Result<Switched> {
        if let Some(name) = create {
            self.check_new_branch(name)?;
            let mut args = vec!["switch", "--quiet", "--no-track", "--create", name];
            let start;
            // Without a start it also works before the first commit.
            if *target != Target::Head {
                start = self.target_commit(target)?;
                args.push(&start);
            }
            return self.switch_to(&args, Some(name), carry);
        }
        match target {
            Target::Head => refuse("that is what's checked out already"),
            Target::Branch(name) => self.switch_branch(name, carry),
            Target::Remote(name) => {
                self.target_commit(target)?;
                let locals = self.branches()?.local;
                let (_, short) = self.split_remote(name)?;
                let follows = |one: &&Branch| one.upstream.as_deref() == Some(name);
                let same_name = locals.iter().find(|one| one.name == short);
                if let Some(local) = same_name
                    .filter(follows)
                    .or_else(|| locals.iter().find(follows))
                {
                    return self.switch_branch(&local.name, carry);
                }
                if same_name.is_some() {
                    return refuse(format!(
                        "there's already a branch named {short} that doesn't follow {name}; \
                         switch to that one, or make a new branch from {name}"
                    ));
                }
                let full = target.full();
                let args = ["switch", "--quiet", "--track", "--create", &short, &full];
                self.switch_to(&args, Some(&short), carry)
            }
            Target::Tag(_) | Target::Commit(_) => {
                let id = self.target_commit(target)?;
                self.switch_to(&["switch", "--quiet", "--detach", &id], None, carry)
            }
        }
    }

    fn switch_branch(&self, name: &str, carry: Carry) -> Result<Switched> {
        self.target_commit(&Target::Branch(name.to_owned()))?;
        let format = "--format=%(HEAD)%(worktreepath)";
        let place = self.read(&["for-each-ref", format, &format!("refs/heads/{name}")])?;
        let place = place.text();
        // A space instead of the `*` of the branch that is checked out here.
        if let Some(path) = place.trim_end().strip_prefix(' ')
            && comparable(path.as_ref()) != comparable(self.root())
        {
            return Ok(Switched::Elsewhere {
                branch: name.to_owned(),
                path: native(path),
            });
        }
        let args = ["switch", "--quiet", "--no-guess", name];
        self.switch_to(&args, Some(name), carry)
    }

    /// Run the `switch` command `args`, which ends up on `branch`.
    fn switch_to(&self, args: &[&str], branch: Option<&str>, carry: Carry) -> Result<Switched> {
        let done = |conflicts| Switched::Done {
            branch: branch.map(str::to_owned),
            conflicts,
        };
        let ended = self.attempt(args, None)?;
        let blocked = in_the_way(&ended.errors);
        let result = ended.into_result();
        let (Err(_), Some(blocked)) = (&result, blocked) else {
            return result.map(|_| done(false));
        };
        if carry == Carry::Ask {
            return Ok(Switched::Blocked {
                files: blocked.files,
            });
        }
        let what = if blocked.untracked {
            StashWhat::All
        } else {
            StashWhat::Tracked
        };
        let to = branch.unwrap_or("another commit");
        let stash = self.stash(&format!("Before switching to {to}"), what)?;
        if let Err(err) = self.write(args, None) {
            self.unstash(&stash, true)?;
            return Err(err);
        }
        if carry == Carry::Along {
            return Ok(done(self.unstash(&stash, true)?.conflicts));
        }
        Ok(done(false))
    }

    /// Whether `name` can be the name of a new branch.
    fn check_new_branch(&self, name: &str) -> Result<()> {
        self.check_branch_name(name)?;
        if self.commit_id(&format!("refs/heads/{name}"))?.is_some() {
            return refuse(format!("there's already a branch named {name}"));
        }
        Ok(())
    }

    pub fn rename_branch(&self, from: &str, to: &str) -> Result<()> {
        self.target_commit(&Target::Branch(from.to_owned()))?;
        self.check_new_branch(to)?;
        self.write(&["branch", "--move", "--", from, to], None)
            .map(drop)
    }

    /// Delete a branch that is merged. One that isn't stays: that takes a `--force`.
    pub fn delete_branch(&self, name: &str) -> Result<()> {
        self.target_commit(&Target::Branch(name.to_owned()))?;
        match self.write(&["branch", "--delete", "--quiet", "--", name], None) {
            Err(GitError::Failed(why)) if why.contains("not fully merged") => refuse(format!(
                "{name} has commits that aren't merged yet, so it isn't deleted. \
                 If you don't need them, run in a terminal: git branch -D {name}"
            )),
            other => other.map(drop),
        }
    }
}

/// The files git names when it refuses because it would overwrite them.
fn in_the_way(errors: &str) -> Option<InTheWay> {
    let mut found = InTheWay {
        files: Vec::new(),
        untracked: false,
    };
    let mut listing = false;
    for line in errors.lines() {
        if let Some(file) = line.strip_prefix('\t') {
            if listing {
                found.files.push(file.trim_end().to_owned());
            }
            continue;
        }
        listing = line.contains("would be overwritten by")
            || line.contains("would be removed by")
            || line.contains("would lose untracked files");
        found.untracked |= listing && line.contains("untracked");
    }
    (!found.files.is_empty()).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::super::testing::Repo;
    use super::*;

    fn branch(name: &str) -> Target {
        Target::Branch(name.to_owned())
    }

    fn done(branch: &str) -> Switched {
        Switched::Done {
            branch: Some(branch.to_owned()),
            conflicts: false,
        }
    }

    fn names(branches: &[Branch]) -> Vec<&str> {
        branches.iter().map(|branch| branch.name.as_str()).collect()
    }

    /// `main` and `feat`, which disagree about a.txt; `feat` also has new.txt.
    fn two_branches() -> Option<Repo> {
        let repo = Repo::new()?;
        repo.file("a.txt", "1\n2\n3\n4\n5\n6\n7\n8\n");
        repo.file("b.txt", "b\n");
        repo.commit("first");
        repo.git(&["switch", "-q", "-c", "feat"]);
        repo.file("a.txt", "feat\n2\n3\n4\n5\n6\n7\n8\n");
        repo.file("new.txt", "from feat\n");
        repo.commit("on feat");
        repo.git(&["switch", "-q", "main"]);
        Some(repo)
    }

    #[test]
    fn lists_branches_remote_branches_and_tags_newest_first() {
        let Some(repo) = Repo::new() else { return };
        repo.commit("first");
        repo.add_remote("origin");
        repo.git(&["push", "-q", "-u", "origin", "main"]);
        repo.git(&["remote", "set-head", "origin", "main"]);
        repo.git(&["tag", "-a", "v1", "-m", "Version one"]);
        repo.git(&["switch", "-q", "-c", "feat/new"]);
        repo.commit_at("later", "2090-01-01T00:00:00Z");
        repo.git(&["switch", "-q", "main"]);
        repo.git(&["worktree", "add", "-q", "../other", "-b", "over-there"]);

        let all = repo.open().branches().unwrap();
        assert_eq!(all.current.as_deref(), Some("main"));
        assert_eq!(names(&all.local)[0], "feat/new");
        assert_eq!(all.local.len(), 3);
        assert_eq!(all.local[0].subject, "later");
        let main = all.local.iter().find(|one| one.name == "main").unwrap();
        assert_eq!(main.upstream.as_deref(), Some("origin/main"));
        assert_eq!(main.worktree, None, "that's this one");
        let away = all
            .local
            .iter()
            .find(|one| one.name == "over-there")
            .unwrap();
        assert!(away.worktree.as_deref().unwrap().ends_with("other"));
        assert_eq!(names(&all.remote), ["origin/main"], "without origin/HEAD");
        assert_eq!(names(&all.tags), ["v1"]);
        assert_eq!(all.tags[0].id, main.id, "the commit, not the tag's own id");
        assert_eq!(all.remotes[0].name, "origin");
        assert_eq!(all.loose, 0);
    }

    #[test]
    fn a_repository_without_commits_has_no_branches_yet() {
        let Some(repo) = Repo::new() else { return };
        let git = repo.open();
        assert_eq!(git.branches().unwrap().local, []);
        // But another one can be started.
        let new = git.switch(&Target::Head, Some("trunk"), Carry::Ask);
        assert_eq!(new.unwrap(), done("trunk"));
        assert_eq!(repo.git(&["symbolic-ref", "--short", "HEAD"]), "trunk");
    }

    #[test]
    fn switching_keeps_changes_that_arent_in_the_way() {
        let Some(repo) = two_branches() else { return };
        repo.file("b.txt", "mine\n");
        let git = repo.open();
        let now = git.switch(&branch("feat"), None, Carry::Ask).unwrap();
        assert_eq!(now, done("feat"));
        assert_eq!(repo.read("new.txt").as_deref(), Some("from feat\n"));
        assert_eq!(repo.read("b.txt").as_deref(), Some("mine\n"));
        assert!(git.switch(&branch("nope"), None, Carry::Ask).is_err());
        assert!(git.switch(&branch("--force"), None, Carry::Ask).is_err());
    }

    #[test]
    fn changes_in_the_way_are_named_and_nothing_happens() {
        let Some(repo) = two_branches() else { return };
        repo.file("a.txt", "mine\n");
        repo.file("new.txt", "mine too\n");
        let now = repo
            .open()
            .switch(&branch("feat"), None, Carry::Ask)
            .unwrap();
        let Switched::Blocked { files } = now else {
            panic!("{now:?}")
        };
        assert_eq!(files, ["a.txt", "new.txt"]);
        assert_eq!(repo.git(&["branch", "--show-current"]), "main");
        assert_eq!(repo.read("a.txt").as_deref(), Some("mine\n"));
    }

    #[test]
    fn stash_and_switch_leaves_the_changes_in_the_stash() {
        let Some(repo) = two_branches() else { return };
        repo.file("a.txt", "mine\n");
        repo.file("notes.txt", "not tracked, not in the way\n");
        let git = repo.open();
        let now = git.switch(&branch("feat"), None, Carry::Stash).unwrap();
        assert_eq!(now, done("feat"));
        assert!(repo.read("a.txt").unwrap().starts_with("feat\n"));
        assert!(repo.read("notes.txt").is_some());
        assert_eq!(git.stashes().unwrap().len(), 1);
    }

    #[test]
    fn taking_changes_along_puts_them_on_the_other_branch() {
        let Some(repo) = two_branches() else { return };
        // The other end of the file: it fits on both.
        repo.file("a.txt", "1\n2\n3\n4\n5\n6\n7\nmine\n");
        repo.file("staged.txt", "staged\n");
        repo.git(&["add", "staged.txt"]);
        let git = repo.open();
        let now = git.switch(&branch("feat"), None, Carry::Along).unwrap();
        assert_eq!(now, done("feat"));
        assert_eq!(
            repo.read("a.txt").as_deref(),
            Some("feat\n2\n3\n4\n5\n6\n7\nmine\n")
        );
        assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "staged.txt");
        assert_eq!(git.stashes().unwrap(), []);
    }

    #[test]
    fn changes_that_dont_fit_are_marked_and_stay_in_the_stash() {
        let Some(repo) = two_branches() else { return };
        repo.file("a.txt", "mine\n2\n3\n4\n5\n6\n7\n8\n");
        let git = repo.open();
        let now = git.switch(&branch("feat"), None, Carry::Along).unwrap();
        let conflicts = Switched::Done {
            branch: Some("feat".to_owned()),
            conflicts: true,
        };
        assert_eq!(now, conflicts);
        assert_eq!(git.changes().unwrap().conflicted[0].path, "a.txt");
        assert_eq!(git.stashes().unwrap().len(), 1);
    }

    #[test]
    fn when_the_switch_fails_after_all_the_changes_come_back() {
        let Some(repo) = two_branches() else { return };
        repo.git(&["switch", "-q", "feat"]);
        repo.file("inner", "a file on feat\n");
        repo.commit("inner");
        repo.git(&["switch", "-q", "main"]);
        repo.file("a.txt", "mine\n");
        repo.git(&["add", "a.txt"]);
        // A stash never takes a repository of its own along, so this stays in the way.
        repo.file("inner/x.txt", "x\n");
        repo.git_in(&repo.path().join("inner"), &["init", "-q"]);
        let git = repo.open();
        let asked = git.switch(&branch("feat"), None, Carry::Ask).unwrap();
        assert!(matches!(asked, Switched::Blocked { .. }), "{asked:?}");

        let now = git.switch(&branch("feat"), None, Carry::Along);
        assert!(now.is_err(), "{now:?}");
        assert_eq!(repo.git(&["branch", "--show-current"]), "main");
        assert_eq!(repo.read("a.txt").as_deref(), Some("mine\n"));
        assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "a.txt");
        assert_eq!(repo.read("inner/x.txt").as_deref(), Some("x\n"));
        assert_eq!(git.stashes().unwrap(), []);
        assert!(
            repo.git(&["reflog"]).contains("commit"),
            "still a repository"
        );
    }

    #[test]
    fn a_remote_branch_opens_the_local_one_that_follows_it() {
        let Some(repo) = two_branches() else { return };
        repo.add_remote("origin");
        repo.git(&["push", "-q", "origin", "main", "feat:topic/deep"]);
        let git = repo.open();
        let remote = Target::Remote("origin/topic/deep".to_owned());
        // There is none yet: it's made.
        let now = git.switch(&remote, None, Carry::Ask).unwrap();
        assert_eq!(now, done("topic/deep"));
        let upstream = repo.git(&["rev-parse", "--abbrev-ref", "@{upstream}"]);
        assert_eq!(upstream, "origin/topic/deep");

        // Under another name, it's still that one.
        repo.git(&["branch", "-m", "topic/deep", "mine"]);
        git.switch(&branch("main"), None, Carry::Ask).unwrap();
        let now = git.switch(&remote, None, Carry::Ask).unwrap();
        assert_eq!(now, done("mine"));

        // One with the same name that has nothing to do with it isn't taken for it.
        let main = Target::Remote("origin/main".to_owned());
        let err = git.switch(&main, None, Carry::Ask).unwrap_err().to_string();
        assert!(err.contains("already a branch named main"), "{err}");
    }

    #[test]
    fn tags_and_commits_are_checked_out_on_no_branch() {
        let Some(repo) = two_branches() else { return };
        repo.git(&["tag", "feat", "main"]); // named like the branch
        let git = repo.open();
        let detached = Switched::Done {
            branch: None,
            conflicts: false,
        };
        let tag = Target::Tag("feat".to_owned());
        assert_eq!(git.switch(&tag, None, Carry::Ask).unwrap(), detached);
        assert_eq!(repo.read("new.txt"), None, "the tag, not the branch");
        let all = git.branches().unwrap();
        assert_eq!((all.current, all.loose), (None, 0));

        repo.commit("on no branch");
        assert_eq!(git.branches().unwrap().loose, 1);
        let id = repo.git(&["rev-parse", "feat~0"]);
        let commit = Target::Commit(id);
        assert_eq!(git.switch(&commit, None, Carry::Ask).unwrap(), detached);
        let bad = Target::Commit("--orphan".to_owned());
        assert!(git.switch(&bad, None, Carry::Ask).is_err());
    }

    #[test]
    fn a_new_branch_starts_where_asked_and_follows_nothing() {
        let Some(repo) = two_branches() else { return };
        repo.add_remote("origin");
        repo.git(&["push", "-q", "origin", "feat"]);
        let git = repo.open();
        let start = Target::Remote("origin/feat".to_owned());
        let now = git.switch(&start, Some("topic/x"), Carry::Ask).unwrap();
        assert_eq!(now, done("topic/x"));
        assert!(repo.read("new.txt").is_some());
        assert!(!git.changes().unwrap().has_upstream);
        for bad in ["main", "a b", "", "-f", "x.lock", "HEAD"] {
            let new = git.switch(&Target::Head, Some(bad), Carry::Ask);
            assert!(new.is_err(), "{bad:?}: {new:?}");
        }
        assert_eq!(repo.git(&["branch", "--show-current"]), "topic/x");
    }

    #[test]
    fn a_branch_open_in_another_worktree_says_where() {
        let Some(repo) = two_branches() else { return };
        repo.git(&["worktree", "add", "-q", "../other", "feat"]);
        let now = repo
            .open()
            .switch(&branch("feat"), None, Carry::Ask)
            .unwrap();
        let Switched::Elsewhere { branch, path } = now else {
            panic!("{now:?}")
        };
        assert_eq!(branch, "feat");
        assert!(std::path::Path::new(&path).join("new.txt").exists());
    }

    #[test]
    fn rename_and_delete_never_lose_commits() {
        let Some(repo) = two_branches() else { return };
        let git = repo.open();
        git.rename_branch("feat", "feature/a").unwrap();
        for (from, to) in [("feature/a", "main"), ("feature/a", "a b"), ("gone", "x")] {
            assert!(git.rename_branch(from, to).is_err(), "{from} -> {to}");
        }

        let err = git.delete_branch("feature/a").unwrap_err().to_string();
        assert!(err.contains("git branch -D feature/a"), "{err}");
        assert!(repo.git(&["branch"]).contains("feature/a"));
        assert!(git.delete_branch("main").is_err(), "it's checked out");

        repo.git(&["merge", "-q", "feature/a"]);
        git.delete_branch("feature/a").unwrap();
        assert!(!repo.git(&["branch"]).contains("feature/a"));
    }

    #[test]
    fn what_git_says_is_in_the_way() {
        let text = "error: Your local changes to the following files would be overwritten by checkout:\n\
                    \tsrc/a b.rs\n\tc.rs\nPlease commit your changes or stash them before you switch branches.\n\
                    Aborting\n";
        let found = in_the_way(text).unwrap();
        assert_eq!(found.files, ["src/a b.rs", "c.rs"]);
        assert!(!found.untracked);
        let text = "error: The following untracked working tree files would be overwritten by checkout:\n\tn.txt\n";
        assert!(in_the_way(text).unwrap().untracked);
        assert_eq!(in_the_way("fatal: invalid reference: x"), None);
    }
}
