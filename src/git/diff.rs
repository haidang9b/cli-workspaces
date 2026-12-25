//! One file's changes, line by line.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::run::{Git, GitError, Output, Result, refuse};

/// Most lines shown of one file. Longer diffs are cut, and say so.
const MAX_LINES: usize = 5000;
/// Most characters shown of one line (minified files).
const MAX_LINE_CHARS: usize = 2000;
/// Most bytes read of an untracked file.
const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// How far to look for a NUL byte, which means "not text". Same as git.
const BINARY_CHECK: usize = 8000;

/// Which two versions of a file to compare.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Source {
    /// The index and the file on disk.
    Unstaged,
    /// The last commit and the index.
    Staged,
    /// Nothing and the file on disk.
    Untracked,
    /// Our side of a merge and the file on disk, conflict markers included.
    Conflicted,
    /// Where this branch left `base`, and the file on disk.
    Branch { base: String },
    /// A commit's first parent and the commit.
    Commit { id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineKind {
    Same,
    Added,
    Removed,
    /// git's own remark: no newline at the end of the file.
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub kind: LineKind,
    /// Line number in the old version, if it's in it.
    pub old: Option<u32>,
    /// Line number in the new version, if it's in it.
    pub new: Option<u32>,
    pub text: String,
    /// It ends in CR LF.
    pub cr: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hunk {
    /// What git found around it: usually the function it's in. May be empty.
    pub heading: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct FileDiff {
    pub hunks: Vec<Hunk>,
    pub binary: bool,
    /// Only the first part is here.
    pub truncated: bool,
    /// What changed besides the lines: `File mode 100644 → 100755`.
    pub notes: Vec<String>,
    /// Stands for exactly these changes. Empty for a file that isn't tracked.
    pub key: String,
}

impl Git {
    /// The changes of the file at `path` (`old_path` too, if it was renamed).
    pub fn file_diff(
        &self,
        source: &Source,
        path: &str,
        old_path: Option<&str>,
    ) -> Result<FileDiff> {
        if *source == Source::Untracked {
            return self.whole_file(path);
        }
        let output = self.raw_diff(source, path, old_path)?;
        let mut diff = parse_diff(&output.text());
        diff.truncated |= output.truncated;
        diff.key = diff_key(&output);
        Ok(diff)
    }

    /// The same as git prints it.
    pub(super) fn raw_diff(
        &self,
        source: &Source,
        path: &str,
        old_path: Option<&str>,
    ) -> Result<Output> {
        let from;
        let id;
        let mut args = match source {
            Source::Untracked => return refuse(format!("{path} isn't tracked by git yet")),
            Source::Unstaged => vec!["diff"],
            Source::Staged => vec!["diff", "--cached"],
            Source::Conflicted => vec!["diff", "--ours"],
            Source::Branch { base } => {
                from = self.merge_base(base)?;
                vec!["diff", &from]
            }
            Source::Commit { id: commit } => {
                id = self.shown_commit(commit)?;
                id.iter().map(String::as_str).collect()
            }
        };
        args.extend([
            "--patch",
            "--unified=3",
            "-M",
            "--no-ext-diff",
            "--no-textconv",
            "--no-relative",
            "--submodule=short",
            // Whatever the settings say: `git apply` wants these.
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--",
        ]);
        args.push(path);
        args.extend(old_path);
        self.read(&args)
    }

    /// The `diff-tree` command for what a commit changed, against its first
    /// parent, so a merge shows what it brought in.
    pub(super) fn shown_commit(&self, id: &str) -> Result<Vec<String>> {
        if !is_commit_id(id) {
            return refuse(format!("{id:?} isn't a commit id"));
        }
        let mut args = ["diff-tree", "-r", "--no-commit-id"]
            .map(str::to_owned)
            .to_vec();
        match self.commit_id(&format!("{id}^1"))? {
            Some(parent) => args.extend([parent, id.to_owned()]),
            None => args.extend(["--root".to_owned(), id.to_owned()]),
        }
        Ok(args)
    }

    /// An untracked file, every line added.
    fn whole_file(&self, path: &str) -> Result<FileDiff> {
        if !is_inside(path) {
            return refuse(format!("{path:?} isn't a file of this repository"));
        }
        let full = self.root().join(path);
        let failed = |err| GitError::File(path.to_owned(), err);
        let meta = full.symlink_metadata().map_err(failed)?;
        if meta.is_symlink() {
            let target = std::fs::read_link(&full).map_err(failed)?;
            return Ok(FileDiff {
                notes: vec![format!("Symbolic link to {}", target.display())],
                ..FileDiff::default()
            });
        }
        if !meta.is_file() {
            return Ok(FileDiff {
                notes: vec!["Not a regular file".to_owned()],
                ..FileDiff::default()
            });
        }
        let mut bytes = Vec::new();
        std::fs::File::open(&full)
            .and_then(|file| file.take(MAX_BYTES).read_to_end(&mut bytes))
            .map_err(failed)?;
        let mut diff = added_file(&bytes);
        diff.truncated |= meta.len() > MAX_BYTES;
        Ok(diff)
    }
}

pub(super) fn diff_key(output: &Output) -> String {
    let mut hasher = DefaultHasher::new();
    (&output.stdout, output.truncated).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

pub(super) fn is_commit_id(id: &str) -> bool {
    (4..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether `path` stays inside the folder it's joined to.
pub(super) fn is_inside(path: &str) -> bool {
    use std::path::Component;
    !path.is_empty()
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn line(kind: LineKind, old: Option<u32>, new: Option<u32>, text: &str) -> Line {
    let (text, cr) = match text.strip_suffix('\r') {
        Some(text) => (text, true),
        None => (text, false),
    };
    let text = match text.char_indices().nth(MAX_LINE_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    };
    Line {
        kind,
        old,
        new,
        text,
        cr,
    }
}

fn added_file(bytes: &[u8]) -> FileDiff {
    if bytes[..bytes.len().min(BINARY_CHECK)].contains(&0) {
        return FileDiff {
            binary: true,
            ..FileDiff::default()
        };
    }
    let text = String::from_utf8_lossy(bytes);
    if text.is_empty() {
        return FileDiff {
            notes: vec!["Empty file".to_owned()],
            ..FileDiff::default()
        };
    }
    let mut all = text.split_terminator('\n');
    let lines = (1..)
        .zip(all.by_ref().take(MAX_LINES))
        .map(|(n, text)| line(LineKind::Added, None, Some(n), text))
        .collect();
    FileDiff {
        hunks: vec![Hunk {
            heading: String::new(),
            lines,
        }],
        truncated: all.next().is_some(),
        ..FileDiff::default()
    }
}

/// `@@ -12,7 +12,9 @@ fn main() {` -> (12, 7, 12, 9, "fn main() {")
pub(super) fn parse_hunk_header(text: &str) -> Option<(u32, u32, u32, u32, &str)> {
    let (ranges, heading) = text.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let range = |text: &str| -> Option<(u32, u32)> {
        match text.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((text.parse().ok()?, 1)),
        }
    };
    let ((old_start, old_count), (new_start, new_count)) = (range(old)?, range(new)?);
    Some((old_start, old_count, new_start, new_count, heading.trim()))
}

/// Parse the patch of one file.
fn parse_diff(text: &str) -> FileDiff {
    let mut diff = FileDiff::default();
    let mut total = 0;
    // The next line's numbers, and how many lines the hunk still has on each side.
    let (mut old, mut new) = (0, 0);
    let (mut old_left, mut new_left) = (0, 0);
    let mut files = 0;
    let mut old_mode = None;
    // Not `lines()`: that would eat the CR of CR LF files.
    for text in text.split_terminator('\n') {
        if old_left == 0 && new_left == 0 {
            if let Some((old_start, old_count, new_start, new_count, heading)) =
                parse_hunk_header(text)
            {
                (old, old_left, new, new_left) = (old_start, old_count, new_start, new_count);
                diff.hunks.push(Hunk {
                    heading: heading.to_owned(),
                    lines: Vec::new(),
                });
            } else if text.starts_with('\\') {
                if let Some(hunk) = diff.hunks.last_mut() {
                    hunk.lines.push(no_newline());
                }
            } else if text.starts_with("diff --git ") {
                files += 1;
                if files > 1 {
                    break;
                }
            } else if text.starts_with("Binary files ") {
                diff.binary = true;
            } else if let Some(mode) = text.strip_prefix("old mode ") {
                old_mode = Some(mode.trim());
            } else if let (Some(mode), Some(old)) = (text.strip_prefix("new mode "), old_mode) {
                diff.notes
                    .push(format!("File mode {old} → {}", mode.trim()));
            } else if text.trim_end() == "similarity index 100%" {
                diff.notes.push("Renamed, nothing else changed".to_owned());
            }
            continue;
        }
        let Some(hunk) = diff.hunks.last_mut() else {
            break;
        };
        if total == MAX_LINES {
            diff.truncated = true;
            break;
        }
        total += 1;
        let (mark, body) = match text.chars().next() {
            Some(mark @ (' ' | '+' | '-' | '\\')) => (mark, &text[1..]),
            // `diff.suppressBlankEmpty` leaves the space off empty lines.
            _ => (' ', text),
        };
        hunk.lines.push(match mark {
            '+' => line(LineKind::Added, None, Some(new), body),
            '-' => line(LineKind::Removed, Some(old), None, body),
            '\\' => no_newline(),
            _ => line(LineKind::Same, Some(old), Some(new), body),
        });
        if matches!(mark, ' ' | '-') {
            old += 1;
            old_left = old_left.saturating_sub(1);
        }
        if matches!(mark, ' ' | '+') {
            new += 1;
            new_left = new_left.saturating_sub(1);
        }
    }
    diff
}

fn no_newline() -> Line {
    line(
        LineKind::Note,
        None,
        None,
        "No newline at the end of the file",
    )
}

#[cfg(test)]
mod tests {
    use super::super::testing::Repo;
    use super::*;

    /// `-3 old text`, `+3 new text`, ` 4/4 same`: easy to compare.
    fn show(diff: &FileDiff) -> Vec<String> {
        let n = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
        diff.hunks
            .iter()
            .flat_map(|hunk| &hunk.lines)
            .map(|line| match line.kind {
                LineKind::Same => format!(" {}/{} {}", n(line.old), n(line.new), line.text),
                LineKind::Added => format!("+{} {}", n(line.new), line.text),
                LineKind::Removed => format!("-{} {}", n(line.old), line.text),
                LineKind::Note => format!("\\{}", line.text),
            })
            .collect()
    }

    #[test]
    fn numbers_lines_on_both_sides() {
        let diff = parse_diff(
            "diff --git a/x b/x\nindex 1..2 100644\n--- a/x\n+++ b/x\n\
             @@ -10,3 +10,4 @@ fn main() {\n one\n-two\n+2\n+2.5\n three\n\
             @@ -40 +41 @@\n--- not a header\n+++ me neither\n\\ No newline at end of file\n",
        );
        assert_eq!(diff.hunks[0].heading, "fn main() {");
        assert_eq!(
            show(&diff),
            [
                " 10/10 one",
                "-11 two",
                "+11 2",
                "+12 2.5",
                " 12/13 three",
                "-40 -- not a header",
                "+41 ++ me neither",
                "\\No newline at the end of the file",
            ]
        );
        assert!(!diff.truncated && !diff.binary);
    }

    #[test]
    fn blank_context_cr_and_long_lines() {
        let long = "x".repeat(MAX_LINE_CHARS + 10);
        let diff = parse_diff(&format!("@@ -1,3 +1,3 @@\n\n-a\r\n+{long}\n end\n"));
        let lines = &diff.hunks[0].lines;
        assert_eq!((lines[0].kind, lines[0].old), (LineKind::Same, Some(1)));
        assert!(lines[1].cr && lines[1].text == "a");
        assert_eq!(lines[2].text.chars().count(), MAX_LINE_CHARS + 1);
        assert_eq!(lines[3].old, Some(3));
    }

    #[test]
    fn long_diffs_are_cut() {
        let count = MAX_LINES + 1;
        let body = "+x\n".repeat(count);
        let diff = parse_diff(&format!("@@ -0,0 +1,{count} @@\n{body}"));
        assert!(diff.truncated);
        assert_eq!(diff.hunks[0].lines.len(), MAX_LINES);
        let file = added_file("x\n".repeat(count).as_bytes());
        assert!(file.truncated);
        assert_eq!(file.hunks[0].lines.len(), MAX_LINES);
    }

    #[test]
    fn paths_stay_inside() {
        assert!(is_inside("src/a b.rs"));
        for path in ["", "../x", "a/../../x", "/etc/passwd"] {
            assert!(!is_inside(path), "{path}");
        }
        #[cfg(windows)]
        assert!(!is_inside(r"C:\x") && !is_inside("C:x"));
    }

    #[test]
    fn every_source_of_a_real_repository() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "one\ntwo\n");
        repo.commit("first");
        let first = repo.git(&["rev-parse", "HEAD"]);
        repo.git(&["checkout", "-q", "-b", "feat"]);
        repo.file("a.txt", "one\n2\n");
        repo.commit("second");
        let second = repo.git(&["rev-parse", "HEAD"]);
        repo.file("a.txt", "one\nstaged\n");
        repo.git(&["add", "a.txt"]);
        repo.file("a.txt", "one\ndisk\n");
        repo.file("new.txt", "hi\n");
        std::fs::write(repo.path().join("bin.dat"), b"a\0b").unwrap();

        let git = repo.open();
        let diff = |source: Source, path: &str| git.file_diff(&source, path, None).unwrap();
        let since = |id: &str| Source::Commit { id: id.to_owned() };
        assert_eq!(
            show(&diff(Source::Unstaged, "a.txt")),
            [" 1/1 one", "-2 staged", "+2 disk"]
        );
        assert_eq!(
            show(&diff(Source::Staged, "a.txt")),
            [" 1/1 one", "-2 2", "+2 staged"]
        );
        let base = "main".to_owned();
        assert_eq!(
            show(&diff(Source::Branch { base }, "a.txt")),
            [" 1/1 one", "-2 two", "+2 disk"]
        );
        assert_eq!(
            show(&diff(since(&second), "a.txt")),
            [" 1/1 one", "-2 two", "+2 2"]
        );
        assert_eq!(show(&diff(since(&first), "a.txt")), ["+1 one", "+2 two"]);
        assert_eq!(show(&diff(Source::Untracked, "new.txt")), ["+1 hi"]);
        assert!(diff(Source::Untracked, "bin.dat").binary);

        let refused = |source: Source, path: &str| git.file_diff(&source, path, None).is_err();
        assert!(refused(Source::Untracked, "../secret.txt"));
        assert!(refused(since("--output=x"), "a.txt"));
    }

    #[test]
    fn conflicts_and_renames() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "base\n");
        repo.file("long.txt", "1\n2\n3\n4\n5\n6\n7\n8\n9\n");
        repo.commit("base");
        repo.git(&["checkout", "-q", "-b", "theirs"]);
        repo.file("a.txt", "theirs\n");
        repo.commit("theirs");
        repo.git(&["checkout", "-q", "main"]);
        repo.file("a.txt", "ours\n");
        repo.commit("ours");

        repo.git(&["mv", "long.txt", "moved.txt"]);
        let git = repo.open();
        let moved = git
            .file_diff(&Source::Staged, "moved.txt", Some("long.txt"))
            .unwrap();
        assert!(moved.hunks.is_empty());
        assert_eq!(moved.notes, ["Renamed, nothing else changed"]);
        repo.commit("move");

        let merge = git.write(&["merge", "theirs"], None);
        assert!(merge.is_err(), "it conflicts");
        assert_eq!(git.changes().unwrap().conflicted.len(), 1);
        let conflict = git.file_diff(&Source::Conflicted, "a.txt", None).unwrap();
        assert!(show(&conflict).iter().any(|line| line.contains("<<<<<<<")));
    }
}
