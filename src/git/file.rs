//! One file as git knows it (what was committed, who changed a line), and
//! what the Files view asks git about many: which are ignored, which exist,
//! what's in them. All of it only reads.

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;

use super::run::{Git, GitError, Result, refuse};

/// The commit that last changed a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Blame {
    /// The full id.
    pub id: String,
    pub author: String,
    /// When it was written, in seconds since 1970.
    pub time: i64,
    pub subject: String,
}

impl Git {
    /// git, working in `dir`, whether that's in a repository or not.
    pub(crate) fn at(bin: &Path, dir: &Path) -> Self {
        Self::new(bin.to_owned(), dir.to_owned())
    }

    /// The file `path` (from the top of the repository) in the last commit, or `None` if
    /// it isn't in there.
    pub fn committed(&self, path: &str) -> Result<Option<Vec<u8>>> {
        let name = format!("HEAD:{path}");
        let known = match self.read(&["rev-parse", "--verify", "--quiet", &name]) {
            Ok(output) => output.text().trim().to_owned(),
            Err(GitError::Failed(_)) => return Ok(None),
            Err(err) => return Err(err),
        };
        let output = self.read(&["cat-file", "blob", &known])?;
        if output.truncated {
            return refuse(format!("{path} is too big to compare"));
        }
        Ok(Some(output.stdout))
    }

    /// Who last changed line `line` (from 1) of `path`, or `None` when it
    /// isn't committed yet.
    pub fn blame(&self, path: &str, line: u32) -> Result<Option<Blame>> {
        let range = format!("{line},{line}");
        // Without `--no-textconv` it would run programs from the settings.
        match self.read(&[
            "blame",
            "--no-textconv",
            "--porcelain",
            "-L",
            &range,
            "--",
            path,
        ]) {
            Ok(output) => Ok(parse_blame(&output.text())),
            // Not tracked, or the file on disk is shorter than what's on screen.
            Err(GitError::Failed(_)) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Those of `paths` (from the top of the repository) that git ignores.
    pub(crate) fn ignored(&self, paths: &[String]) -> Result<HashSet<String>> {
        // With `./` in front, a name that starts with `:` isn't pathspec magic.
        // This command knows no `--literal-pathspecs`.
        let mut stdin = Vec::new();
        for path in paths {
            stdin.extend_from_slice(b"./");
            stdin.extend_from_slice(path.as_bytes());
            stdin.push(0);
        }
        let output = self.ask(&["check-ignore", "-z", "--stdin"], Some(stdin))?;
        let named = output.fields().into_iter();
        Ok(named
            .map(|path| path.strip_prefix("./").map(str::to_owned).unwrap_or(path))
            .collect())
    }

    /// Every file here that git doesn't ignore, and whether there are more.
    pub(crate) fn files(&self) -> Result<(Vec<String>, bool)> {
        let output = self.read(&[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])?;
        let mut files = output.fields();
        if output.truncated {
            files.pop(); // cut in the middle
        }
        Ok((files, output.truncated))
    }

    /// `git grep` with `args`: `<path>\0<line>\0<column>\0<text>` per line, and
    /// whether there's more.
    pub(crate) fn grep(&self, args: &[&str]) -> Result<(Vec<u8>, bool)> {
        // Settings that would refuse `--untracked`, or change what's printed.
        let mut all = vec!["-c", "submodule.recurse=false", "-c", "grep.fullName=false"];
        all.extend(["grep", "-n", "--column", "--no-color", "-z", "-I"]);
        all.extend_from_slice(args);
        let output = self.ask(&all, None)?;
        Ok((output.stdout, output.truncated))
    }
}

/// From `git blame --porcelain` of one line.
fn parse_blame(text: &str) -> Option<Blame> {
    let mut lines = text.lines();
    let id = lines.next()?.split(' ').next()?.to_owned();
    // All zeros: changed on disk, not committed.
    if id.len() < 40 || id.bytes().all(|byte| byte == b'0') {
        return None;
    }
    let mut blame = Blame {
        id,
        author: String::new(),
        time: 0,
        subject: String::new(),
    };
    for line in lines {
        match line.split_once(' ') {
            Some(("author", name)) => blame.author = name.to_owned(),
            Some(("author-time", time)) => blame.time = time.parse().unwrap_or(0),
            Some(("summary", subject)) => blame.subject = subject.to_owned(),
            _ => {}
        }
    }
    Some(blame)
}

#[cfg(test)]
mod tests {
    use super::super::testing::Repo;

    #[test]
    fn a_file_is_read_as_it_was_committed() {
        let Some(repo) = Repo::new() else { return };
        assert_eq!(repo.open().committed("a.txt").unwrap(), None, "no commits");
        repo.file("a b/ch\u{e0}o.txt", "one\r\n");
        repo.commit("start");
        repo.file("a b/ch\u{e0}o.txt", "two\r\n");
        repo.file("new.txt", "new\n");
        let git = repo.open();
        assert_eq!(
            git.committed("a b/ch\u{e0}o.txt").unwrap().unwrap(),
            b"one\r\n"
        );
        assert_eq!(git.committed("new.txt").unwrap(), None);
    }

    #[test]
    fn a_name_that_starts_with_a_colon_is_only_a_name() {
        let Some(repo) = Repo::new() else { return };
        repo.file(".gitignore", "*.log\n");
        let paths = [":(top)a.log", ":!b.log", "c d.log", "notes.txt"].map(str::to_owned);
        let ignored = repo.open().ignored(&paths).unwrap();
        let mut ignored: Vec<&str> = ignored.iter().map(String::as_str).collect();
        ignored.sort_unstable();
        assert_eq!(ignored, [":!b.log", ":(top)a.log", "c d.log"]);
    }

    #[test]
    fn blame_runs_no_programs_from_the_settings() {
        let Some(repo) = Repo::new() else { return };
        repo.file(".gitattributes", "*.txt diff=shown\n");
        repo.file("a.txt", "one\n");
        repo.commit("start");
        repo.git(&["config", "diff.shown.textconv", "touch ran; cat"]);
        let blame = repo.open().blame("a.txt", 1).unwrap().unwrap();
        assert_eq!(blame.subject, "start");
        assert!(repo.read("ran").is_none(), "the textconv program ran");
    }

    #[test]
    fn blame_names_the_commit_of_a_line_unless_it_isnt_committed() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "one\ntwo\n");
        repo.commit("Add the numbers");
        repo.file("a.txt", "one\n2\n");
        repo.commit("Write 2 as a digit");
        repo.file("a.txt", "one\n2\nthree\n");
        repo.file("new.txt", "x\n");
        let git = repo.open();
        let first = git.blame("a.txt", 1).unwrap().unwrap();
        assert_eq!(
            (first.author.as_str(), first.subject.as_str()),
            ("Test", "Add the numbers")
        );
        assert_eq!(first.id, repo.git(&["rev-parse", "HEAD~1"]));
        assert!(first.time > 1_600_000_000);
        let second = git.blame("a.txt", 2).unwrap().unwrap();
        assert_eq!(second.subject, "Write 2 as a digit");
        assert_eq!(git.blame("a.txt", 3).unwrap(), None);
        assert_eq!(git.blame("a.txt", 99).unwrap(), None);
        assert_eq!(git.blame("new.txt", 1).unwrap(), None);
    }
}
