//! Finding files by name, and by what's in them (with the user's `git grep`).

use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::guard::Root;
use super::{FilesError, Result, refuse};
use crate::git::{Git, GitError};

/// Most files listed by name.
const MAX_NAMES: usize = 200;
/// Most lines found in files.
const MAX_LINES: usize = 1000;
/// Most files looked at outside a repository.
const MAX_WALK: usize = 100_000;
/// Longest time spent looking there.
const WALK_TIME: Duration = Duration::from_secs(5);
/// Most characters shown of a line.
const LINE_WIDTH: usize = 240;
/// Characters kept before the match in a long line.
const BEFORE: usize = 40;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Found {
    /// The best match first.
    pub files: Vec<String>,
    /// There are more.
    pub more: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Query {
    pub text: String,
    pub regex: bool,
    pub match_case: bool,
    /// Only in this directory; empty: everywhere.
    pub dir: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FoundText {
    pub files: Vec<TextFile>,
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextFile {
    pub path: String,
    pub lines: Vec<TextLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextLine {
    pub line: u32,
    /// The first match in `text`, in UTF-16 units as JavaScript counts. For a
    /// regular expression only its start is known: `end` is `None`.
    pub start: usize,
    pub end: Option<usize>,
    /// The line, or the part of a long one around the match.
    pub text: String,
}

/// Files whose path contains every word of `query`, without what git ignores.
/// `bin` is git; `repo`, whether the root is in a repository.
pub fn find(root: &Root, query: &str, bin: Option<&Path>, repo: bool) -> Result<Found> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Ok(Found::default());
    }
    let (files, cut) = match bin {
        Some(bin) if repo => Git::at(bin, root.dir()).files()?,
        _ => walk(root.dir()),
    };
    let mut matches: Vec<(usize, usize, String)> = files
        .into_iter()
        .filter_map(|path| Some((rank(&path, &words)?, path.len(), path)))
        .collect();
    matches.sort();
    // A file with conflicts is in git's index up to three times.
    matches.dedup();
    let mut found = Found {
        files: Vec::new(),
        more: cut,
    };
    for (.., path) in matches {
        if found.files.len() == MAX_NAMES {
            found.more = true;
            break;
        }
        // git still lists files that were deleted, and looks behind links.
        if root.readable(&path).is_ok_and(|full| full.is_file()) {
            found.files.push(path);
        }
    }
    Ok(found)
}

/// How well `path` matches (0 is best), or `None` when a word isn't in it.
fn rank(path: &str, words: &[String]) -> Option<usize> {
    let path = path.to_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    words
        .iter()
        .map(|word| match name.find(word.as_str()) {
            Some(0) => Some(0),
            Some(at) if !name[..at].ends_with(char::is_alphanumeric) => Some(1),
            Some(_) => Some(2),
            None => path.contains(word.as_str()).then_some(3),
        })
        .sum()
}

/// The files under `dir`, for a directory git doesn't know, and whether there
/// are more. Links aren't followed.
fn walk(dir: &Path) -> (Vec<String>, bool) {
    let mut files = Vec::new();
    let mut open = VecDeque::from([(dir.to_owned(), String::new())]);
    let deadline = Instant::now() + WALK_TIME;
    while let Some((at, prefix)) = open.pop_front() {
        // One that can't be read has nothing to offer.
        for item in fs::read_dir(&at).into_iter().flatten().flatten() {
            let (Ok(name), Ok(kind)) = (item.file_name().into_string(), item.file_type()) else {
                continue;
            };
            if kind.is_dir() && name != ".git" {
                open.push_back((item.path(), format!("{prefix}{name}/")));
            } else if kind.is_file() {
                files.push(format!("{prefix}{name}"));
            }
        }
        if files.len() >= MAX_WALK || Instant::now() >= deadline {
            return (files, true);
        }
    }
    (files, false)
}

/// Search in the files.
pub fn search(root: &Root, query: &Query, bin: &Path, repo: bool) -> Result<FoundText> {
    if query.text.is_empty() {
        return refuse("there's nothing to search for");
    }
    if query.text.contains(char::is_control) {
        return refuse("only text on one line can be searched for");
    }
    root.readable(&query.dir)?;
    let mut args = vec![if query.regex { "-P" } else { "-F" }];
    if !query.match_case {
        args.push("-i");
    }
    if repo {
        args.push("--untracked");
    } else {
        args.extend(["--no-index", "--exclude-standard"]);
    }
    args.extend(["-e", &query.text, "--"]);
    let inside = if query.dir.is_empty() {
        ".".to_owned()
    } else {
        format!(":(literal){}", query.dir)
    };
    let unsearched = root.unsearched();
    args.push(&inside);
    args.extend(unsearched.iter().map(String::as_str));
    let (output, cut) = Git::at(bin, root.dir())
        .grep(&args)
        .map_err(|err| match err {
            // `fatal: -e option, '(': missing closing parenthesis`
            GitError::Failed(why) if query.regex && why.contains("-e option,") => {
                let why = why.rsplit("': ").next().unwrap_or(&why);
                FilesError::Refused(format!("this expression doesn't work: {why}"))
            }
            other => other.into(),
        })?;
    let length = (!query.regex).then(|| query.text.encode_utf16().count());
    let mut found = FoundText {
        files: Vec::new(),
        more: cut,
    };
    let mut lines = output.split(|byte| *byte == b'\n').peekable();
    let mut count = 0;
    // The last path, and whether it may be read: lines come file by file.
    let mut checked: Option<(String, bool)> = None;
    while let Some(line) = lines.next() {
        // The last one of a cut output may be half a line.
        if cut && lines.peek().is_none() {
            break;
        }
        let Some((path, line)) = parse_line(line, length) else {
            continue;
        };
        // Logins are left out already, but git also looks behind links that
        // lead out, and may read a name differently than we do.
        if checked.as_ref().is_none_or(|(known, _)| *known != path) {
            checked = Some((path.clone(), root.readable(&path).is_ok()));
        }
        if checked.as_ref().is_some_and(|(_, ok)| !ok) {
            continue;
        }
        if count == MAX_LINES {
            found.more = true;
            break;
        }
        count += 1;
        match found.files.last_mut() {
            Some(file) if file.path == path => file.lines.push(line),
            _ => found.files.push(TextFile {
                path,
                lines: vec![line],
            }),
        }
    }
    Ok(found)
}

/// `<path>\0<line>\0<column>\0<text>`, the column in bytes from 1.
fn parse_line(record: &[u8], length: Option<usize>) -> Option<(String, TextLine)> {
    let mut parts = record.splitn(4, |byte| *byte == 0);
    let mut next = || parts.next().map(String::from_utf8_lossy);
    let path = next()?.into_owned();
    let line = next()?.parse().ok()?;
    let column: usize = next()?.parse().ok()?;
    let text = parts.next()?;
    let text = text.strip_suffix(b"\r").unwrap_or(text);
    let (before, rest) = text.split_at(column.checked_sub(1)?.min(text.len()));
    let mut before = String::from_utf8_lossy(before).into_owned();
    let mut rest = String::from_utf8_lossy(rest).into_owned();
    if before.chars().count() + rest.chars().count() > LINE_WIDTH {
        let skip = before.chars().count().saturating_sub(BEFORE);
        if skip > 0 {
            before = format!("…{}", before.chars().skip(skip).collect::<String>());
        }
        if let Some((at, _)) = rest.char_indices().nth(LINE_WIDTH - BEFORE) {
            rest.truncate(at);
            rest.push('…');
        }
    }
    let start = before.encode_utf16().count();
    let line = TextLine {
        line,
        start,
        end: length.map(|length| start + length.min(rest.encode_utf16().count())),
        text: before + &rest,
    };
    Some((path, line))
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Dir, link_dir};
    use super::*;
    use crate::detect;
    use crate::git::testing::Repo;
    use crate::paths::Paths;
    use std::path::PathBuf;

    fn git() -> Option<PathBuf> {
        detect::find_binary("git", &Paths::from_env().unwrap())
    }

    fn query(text: &str) -> Query {
        Query {
            text: text.to_owned(),
            ..Query::default()
        }
    }

    fn hits(found: &FoundText) -> Vec<(&str, u32)> {
        found
            .files
            .iter()
            .flat_map(|file| {
                file.lines
                    .iter()
                    .map(|line| (file.path.as_str(), line.line))
            })
            .collect()
    }

    #[test]
    fn names_match_every_word_with_the_best_first() {
        let dir = Dir::new();
        for file in [
            "src/login/form.js",
            "src/form.js",
            "docs/Login Form.md",
            "deep/er/platform.txt",
            ".git/form",
        ] {
            dir.write(file, "");
        }
        let root = dir.root();
        let found = find(&root, "form", None, false).unwrap();
        assert_eq!(
            found.files,
            [
                "src/form.js",
                "src/login/form.js",
                "docs/Login Form.md",
                "deep/er/platform.txt"
            ]
        );
        assert!(!found.more);
        let both = find(&root, "LOGIN form", None, false).unwrap();
        assert_eq!(both.files, ["docs/Login Form.md", "src/login/form.js"]);
        assert!(find(&root, "  ", None, false).unwrap().files.is_empty());
    }

    #[test]
    fn in_a_repository_ignored_files_arent_found() {
        let Some(repo) = Repo::new() else { return };
        repo.file(".gitignore", "out/\n");
        repo.file("app/one.txt", "needle\n");
        repo.file("gone.txt", "needle\n");
        repo.commit("start");
        repo.file("app/two.txt", "a needle, new\n");
        repo.file("out/three.txt", "needle\n");
        std::fs::remove_file(repo.path().join("gone.txt")).unwrap();
        let home = Dir::new();
        let bin = git().unwrap();
        let root = Root::open(&repo.path(), &home.paths, &home.config).unwrap();
        let names = find(&root, "txt", Some(&bin), true).unwrap();
        assert_eq!(names.files, ["app/one.txt", "app/two.txt"]);
        let found = search(&root, &query("needle"), &bin, true).unwrap();
        assert_eq!(hits(&found), [("app/one.txt", 1), ("app/two.txt", 1)]);

        // From a directory in it, paths start there.
        let root = Root::open(&repo.path().join("app"), &home.paths, &home.config).unwrap();
        assert_eq!(
            find(&root, "txt", Some(&bin), true).unwrap().files,
            ["one.txt", "two.txt"]
        );
        let found = search(&root, &query("needle"), &bin, true).unwrap();
        assert_eq!(hits(&found), [("one.txt", 1), ("two.txt", 1)]);
    }

    #[test]
    fn text_is_found_plain_or_as_an_expression_with_or_without_case() {
        let Some(bin) = git() else { return };
        let dir = Dir::new();
        dir.write("a.txt", "x\nđi Total (1+1)\nTOTAL\n");
        dir.write("sub [1]/b.txt", "total 42\n");
        dir.write("sub/c.txt", "total 43\n");
        dir.write("pic.bin", b"total\0");
        let root = dir.root();
        let search = |query: &Query| search(&root, query, &bin, false).unwrap();

        let all = search(&query("total"));
        assert_eq!(
            hits(&all),
            [
                ("a.txt", 2),
                ("a.txt", 3),
                ("sub [1]/b.txt", 1),
                ("sub/c.txt", 1)
            ]
        );
        let line = &all.files[0].lines[0];
        assert_eq!(
            (line.start, line.end),
            (3, Some(8)),
            "đ is one unit, two bytes"
        );
        assert_eq!(line.text, "đi Total (1+1)");

        assert_eq!(hits(&search(&query("(1+1)"))), [("a.txt", 2)]);
        assert_eq!(
            hits(&search(&Query {
                match_case: true,
                ..query("TOTAL")
            })),
            [("a.txt", 3)]
        );
        assert_eq!(
            hits(&search(&Query {
                regex: true,
                ..query(r"total (?=\d3)")
            })),
            [("sub/c.txt", 1)]
        );
        assert_eq!(
            hits(&search(&Query {
                dir: "sub [1]".to_owned(),
                ..query("total")
            })),
            [("sub [1]/b.txt", 1)]
        );
        assert!(search(&query("-nothing")).files.is_empty(), "not an option");
    }

    #[test]
    fn a_wrong_expression_or_directory_says_why() {
        let Some(bin) = git() else { return };
        let dir = Dir::new();
        dir.write("a.txt", "x");
        let root = dir.root();
        let wrong = Query {
            regex: true,
            ..query("(")
        };
        let message = search(&root, &wrong, &bin, false).unwrap_err().to_string();
        assert!(message.contains("expression"), "{message}");
        assert!(search(&root, &query(""), &bin, false).is_err());
        assert!(search(&root, &query("a\nb"), &bin, false).is_err());
        let outside = Query {
            dir: "../x".to_owned(),
            ..query("x")
        };
        assert!(search(&root, &outside, &bin, false).is_err());
    }

    #[test]
    fn long_lines_and_long_lists_are_cut() {
        let Some(bin) = git() else { return };
        let dir = Dir::new();
        dir.write(
            "min.js",
            format!("{}needle{}", "é".repeat(5000), "y".repeat(5000)),
        );
        dir.write("many.txt", "pin\n".repeat(MAX_LINES + 5));
        let root = dir.root();
        let found = search(&root, &query("needle"), &bin, false).unwrap();
        let line = &found.files[0].lines[0];
        assert!(line.text.chars().count() <= LINE_WIDTH + 2);
        let shown: String = line.text.chars().skip(line.start).take(6).collect();
        assert_eq!(shown, "needle");
        let found = search(&root, &query("pin"), &bin, false).unwrap();
        assert_eq!((hits(&found).len(), found.more), (MAX_LINES, true));
    }

    #[test]
    fn logins_and_the_clis_own_directories_are_never_searched() {
        let Some(bin) = git() else { return };
        let dir = Dir::new();
        let home = &dir.paths.home;
        for file in [
            ".claude/.credentials.json",
            ".claude/projects/x/chat.jsonl",
            ".claude.json",
            ".codex/auth.json",
            "backup/.codex/auth.json",
            "backup/.credentials.json",
            "notes.txt",
        ] {
            let path = home.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "sesame\n").unwrap();
        }
        let root = Root::open(home, &dir.paths, &dir.config).unwrap();
        let found = search(&root, &query("sesame"), &bin, false).unwrap();
        assert_eq!(hits(&found), [("notes.txt", 1)]);

        let root = Root::open(&home.join(".codex"), &dir.paths, &dir.config).unwrap();
        let found = search(&root, &query("sesame"), &bin, false).unwrap();
        assert_eq!(hits(&found), []);
    }

    #[test]
    fn nothing_is_found_behind_a_link_that_leads_out() {
        let Some(bin) = git() else { return };
        let dir = Dir::new();
        let outside = dir.temp.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("chat.txt"), "sesame\n").unwrap();
        dir.write("mine.txt", "sesame\n");
        if !link_dir(&outside, &dir.path("link")) {
            eprintln!("can't make links here; skipping");
            return;
        }
        let root = dir.root();
        for repo in [false, true] {
            if repo {
                let init = std::process::Command::new(&bin)
                    .args(["init", "-q"])
                    .current_dir(dir.path(""))
                    .status();
                assert!(init.unwrap().success());
            }
            let found = search(&root, &query("sesame"), &bin, repo).unwrap();
            assert_eq!(hits(&found), [("mine.txt", 1)], "repository: {repo}");
            let found = find(&root, "txt", Some(&bin), repo).unwrap();
            assert_eq!(found.files, ["mine.txt"], "repository: {repo}");
        }
    }

    #[test]
    fn logins_arent_listed_by_name_either() {
        let dir = Dir::new();
        dir.in_home(&[".codex/auth.json", ".codex/config.toml", "auth.json"]);
        let found = find(&dir.home(), "config", None, false).unwrap();
        assert_eq!(found.files, [".codex/config.toml"]);
        let found = find(&dir.home(), "auth", None, false).unwrap();
        assert_eq!(found.files, ["auth.json"]);
    }

    #[test]
    fn the_users_git_settings_dont_change_a_search() {
        let Some(repo) = Repo::new() else { return };
        for (key, value) in [
            ("submodule.recurse", "true"),
            ("grep.fullName", "true"),
            ("color.ui", "always"),
            ("color.grep", "always"),
            ("grep.column", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo.file("sub/a.txt", "sesame\n");
        let dir = Dir::new();
        let root = Root::open(&repo.path().join("sub"), &dir.paths, &dir.config).unwrap();
        let found = search(&root, &query("sesame"), &git().unwrap(), true).unwrap();
        assert_eq!(hits(&found), [("a.txt", 1)]);
    }
}
