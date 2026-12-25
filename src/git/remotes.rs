//! Tags, and the remotes that branches and tags are sent to.

use std::path::Path;

use serde::Serialize;

use super::branches::Target;
use super::clean_remote;
use super::run::{Git, GitError, Result, refuse};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Remote {
    pub name: String,
    /// For display: never contains a user name, password or token.
    pub url: String,
}

/// Which remote a first push goes to is up to the user when there are several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Pushed {
    Done,
    /// Nothing was sent: none of these is called `origin`.
    WhichRemote {
        remotes: Vec<String>,
    },
}

impl Git {
    pub fn remotes(&self) -> Result<Vec<Remote>> {
        let output = self.read(&["remote", "--verbose"])?;
        Ok(output
            .text()
            .lines()
            .filter_map(|line| {
                let (name, rest) = line.split_once('\t')?;
                let (url, _) = rest.split_once(" (fetch)")?;
                Some(Remote {
                    name: name.to_owned(),
                    url: clean_remote(url),
                })
            })
            .collect())
    }

    /// `origin/feat/x` -> (`origin`, `feat/x`). A remote's name may have a `/` too.
    pub(super) fn split_remote(&self, name: &str) -> Result<(String, String)> {
        let mut remotes = self.remotes()?;
        remotes.sort_by_key(|remote| std::cmp::Reverse(remote.name.len()));
        for remote in remotes {
            if let Some(branch) = name
                .strip_prefix(&remote.name)
                .and_then(|rest| rest.strip_prefix('/'))
            {
                return Ok((remote.name, branch.to_owned()));
            }
        }
        refuse(format!("{name} isn't a branch of a remote"))
    }

    fn check_remote(&self, name: &str) -> Result<()> {
        if self.remotes()?.iter().any(|remote| remote.name == name) {
            return Ok(());
        }
        refuse(format!("there's no remote named {name:?}"))
    }

    /// Delete the branch `name` (`origin/feat`) on its remote.
    pub fn delete_remote_branch(&self, name: &str) -> Result<()> {
        let (remote, branch) = self.split_remote(name)?;
        self.target_commit(&Target::Remote(name.to_owned()))?;
        let full = format!("refs/heads/{branch}");
        self.write(&["push", "--quiet", "--delete", "--", &remote, &full], None)
            .map(drop)
    }

    /// Make a tag at the commit `at`, or at what is checked out.
    pub fn add_tag(&self, name: &str, message: &str, at: Option<&str>) -> Result<()> {
        if !self.is_ref_name("refs/tags", name)? {
            return refuse(format!("{name:?} can't be a tag name; try v1.2.0"));
        }
        let at = at.map_or(Target::Head, |id| Target::Commit(id.to_owned()));
        let id = self.target_commit(&at)?;
        let message = format!("--message={}", message.trim());
        let mut args = vec!["tag"];
        if message != "--message=" {
            args.extend(["--annotate", "--cleanup=whitespace", &message]);
        }
        args.extend(["--", name, &id]);
        self.write(&args, None).map(drop)
    }

    pub fn delete_tag(&self, name: &str) -> Result<()> {
        self.target_commit(&Target::Tag(name.to_owned()))?;
        self.write(&["tag", "--delete", "--", name], None).map(drop)
    }

    pub fn push_tag(&self, remote: &str, name: &str) -> Result<()> {
        self.check_remote(remote)?;
        self.target_commit(&Target::Tag(name.to_owned()))?;
        let refspec = format!("refs/tags/{name}:refs/tags/{name}");
        self.write(&["push", "--quiet", "--", remote, &refspec], None)
            .map(drop)
    }

    pub fn delete_remote_tag(&self, remote: &str, name: &str) -> Result<()> {
        self.check_remote(remote)?;
        if !self.is_ref_name("refs/tags", name)? {
            return refuse(format!("{name:?} isn't a tag"));
        }
        let full = format!("refs/tags/{name}");
        self.write(&["push", "--quiet", "--delete", "--", remote, &full], None)
            .map(drop)
    }

    /// Add a remote and fetch from it.
    pub fn add_remote(&self, name: &str, url: &str) -> Result<()> {
        let url = url.trim();
        if !self.is_ref_name("refs/remotes", name)? {
            return refuse(format!(
                "{name:?} can't be the name of a remote; try origin"
            ));
        }
        if url.is_empty() || url.starts_with('-') || url.contains(char::is_control) {
            return refuse("that isn't the address of a repository");
        }
        if has_login(url) {
            return refuse(
                "leave the user name and password out of the address: git would save them as \
                 plain text. It asks for them when it needs them",
            );
        }
        self.write(&["remote", "add", "--", name, url], None)?;
        match self.write(&["fetch", "--quiet", "--", name], None) {
            Err(GitError::Failed(why)) => Err(GitError::Failed(format!(
                "{name} was added, but fetching from it failed:\n{why}"
            ))),
            other => other.map(drop),
        }
    }

    pub fn remove_remote(&self, name: &str) -> Result<()> {
        self.check_remote(name)?;
        self.write(&["remote", "remove", "--", name], None)
            .map(drop)
    }

    /// Make `dir` a repository.
    pub fn init(bin: &Path, dir: &Path) -> Result<()> {
        match Self::open(bin, dir) {
            Err(GitError::NotARepo(_)) if dir.is_dir() => {}
            Err(GitError::NotARepo(_)) => {
                return refuse(format!("{} isn't there", dir.display()));
            }
            Err(err) => return Err(err),
            Ok(git) => {
                return refuse(format!(
                    "{} is in a repository already: {}",
                    dir.display(),
                    git.root().display()
                ));
            }
        }
        Self::at(bin, dir)
            .write(&["init", "--quiet"], None)
            .map(drop)
    }
}

/// A name or password in a web address (a token is often given as the name), or a
/// password in any other. `git@host` for SSH is neither.
fn has_login(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let Some((user, _)) = authority.rsplit_once('@') else {
        return false;
    };
    scheme.to_ascii_lowercase().starts_with("http") || user.contains(':')
}

#[cfg(test)]
mod tests {
    use super::super::testing::Repo;
    use super::*;

    #[test]
    fn tags_are_made_sent_and_deleted() {
        let Some(repo) = Repo::new() else { return };
        repo.commit("first");
        repo.commit("second");
        repo.add_remote("origin");
        let git = repo.open();
        let first = repo.git(&["rev-parse", "HEAD~1"]);
        git.add_tag("v1", "", Some(&first)).unwrap();
        git.add_tag("v2", "Version two: --force", None).unwrap();
        assert_eq!(repo.git(&["rev-parse", "v1"]), first);
        assert_eq!(repo.git(&["cat-file", "-t", "v2"]), "tag", "with a message");
        let message = repo.git(&["tag", "-l", "--format=%(contents:subject)", "v2"]);
        assert_eq!(message, "Version two: --force");
        for bad in ["v1", "", "-d", "a b"] {
            assert!(git.add_tag(bad, "", None).is_err(), "{bad:?}");
        }
        assert!(git.add_tag("v3", "", Some("--all")).is_err());

        let there = || repo.git_in(&repo.outside().join("origin.git"), &["tag"]);
        git.push_tag("origin", "v1").unwrap();
        assert_eq!(there(), "v1", "only that one");
        assert!(git.push_tag("nope", "v2").is_err());
        assert!(git.push_tag("origin", "nope").is_err());
        git.delete_tag("v1").unwrap();
        assert_eq!(repo.git(&["tag"]), "v2");
        assert_eq!(there(), "v1", "deleting it here leaves it there");
        git.delete_remote_tag("origin", "v1").unwrap();
        assert_eq!(there(), "");
        assert!(git.delete_tag("v1").is_err());
    }

    #[test]
    fn a_branch_is_deleted_on_its_remote() {
        let Some(repo) = Repo::new() else { return };
        repo.commit("first");
        repo.git(&["branch", "feat/x"]);
        repo.add_remote("origin");
        repo.git(&["push", "-q", "origin", "main", "feat/x"]);
        let git = repo.open();
        git.delete_remote_branch("origin/feat/x").unwrap();
        let there = repo.git_in(&repo.outside().join("origin.git"), &["branch"]);
        assert_eq!(there, "* main");
        assert!(repo.git(&["branch"]).contains("feat/x"), "this one stays");
        for bad in ["origin/nope", "main", "", "--all"] {
            assert!(git.delete_remote_branch(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn remotes_are_added_fetched_and_removed() {
        let Some(repo) = Repo::new() else { return };
        repo.commit("first");
        repo.add_remote("up/stream");
        repo.git(&["push", "-q", "up/stream", "main"]);
        repo.git(&["remote", "remove", "up/stream"]);
        let git = repo.open();
        git.add_remote("again", "../up/stream.git").unwrap();
        assert_eq!(git.remotes().unwrap()[0].name, "again");
        assert_eq!(git.branches().unwrap().remote[0].name, "again/main");
        for (name, url) in [
            ("again", "../up/stream.git"),
            ("a b", "../up/stream.git"),
            ("-f", "../up/stream.git"),
            ("x", ""),
            ("x", "--upload-pack=calc"),
            ("x", "https://me:ghp_secret@example.com/r.git"),
            ("x", "https://ghp_secret@example.com/r.git"),
        ] {
            let err = git.add_remote(name, url).unwrap_err().to_string();
            assert!(!err.contains("ghp_secret"), "{err}");
        }
        assert_eq!(repo.git(&["remote"]), "again");
        git.remove_remote("again").unwrap();
        assert_eq!(git.remotes().unwrap(), []);
        assert!(git.remove_remote("again").is_err());
    }

    #[test]
    fn fetching_every_remote_forgets_what_was_deleted_there() {
        let Some(repo) = Repo::new() else { return };
        repo.commit("first");
        for name in ["one", "two"] {
            repo.add_remote(name);
            repo.git(&["push", "-q", name, "main", "main:old"]);
            let dir = repo.outside().join(format!("{name}.git"));
            repo.git_in(&dir, &["branch", "-D", "old"]);
        }
        let git = repo.open();
        let remote = || git.branches().unwrap().remote.len();
        git.fetch(true, false).unwrap();
        assert_eq!(remote(), 4);
        git.fetch(true, true).unwrap();
        assert_eq!(remote(), 2);
    }

    #[test]
    fn a_directory_becomes_a_repository_once() {
        let Some(repo) = Repo::new() else { return };
        let dir = repo.outside().join("plain");
        std::fs::create_dir(&dir).unwrap();
        let git = repo.open();
        Git::init(git.bin(), &dir).unwrap();
        assert_eq!(Git::open(git.bin(), &dir).unwrap().root(), dir);
        let inside = repo.path().join("sub");
        std::fs::create_dir(&inside).unwrap();
        for taken in [&dir, &inside] {
            assert!(Git::init(git.bin(), taken).is_err());
        }
        assert!(Git::init(git.bin(), &repo.outside().join("nope")).is_err());
    }
}
