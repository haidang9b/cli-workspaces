//! What's in the directories: listing, git's marks, and making, renaming and
//! importing files. Nothing here ever replaces a file.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::guard::Root;
use super::{Result, io, refuse};
use crate::git::{ChangeKind, Git};
use crate::paths::comparable;

/// Most entries listed of one directory.
const MAX_ENTRIES: usize = 2000;
/// Longest chain of directories shown as one row.
const MAX_CHAIN: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    /// `file.rs`, or `src/main/java` for a chain.
    pub name: String,
    /// From the root, with `/`.
    pub path: String,
    pub dir: bool,
    /// git ignores it.
    pub ignored: bool,
}

/// What's in one directory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Listing {
    pub path: String,
    pub entries: Vec<Entry>,
    /// There are more than listed.
    pub more: bool,
    /// Why it couldn't be read.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    New,
    Modified,
    Staged,
    Conflicted,
}

/// A changed file, from the root of the Files view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Marked {
    pub path: String,
    pub mark: Mark,
    pub kind: ChangeKind,
    pub staged: bool,
    pub unstaged: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Marks {
    /// Where the root is in its repository: `` or `sub/dir/`.
    pub prefix: String,
    pub files: Vec<Marked>,
}

/// What's in each of `paths`. `compact`: a directory with only a directory in
/// it shares its row.
pub fn list(root: &Root, paths: &[String], compact: bool, git: Option<&Git>) -> Vec<Listing> {
    let mut listings: Vec<Listing> = paths
        .iter()
        .map(|path| match entries(root, path, compact) {
            Ok((entries, more)) => Listing {
                path: path.clone(),
                entries,
                more,
                error: None,
            },
            Err(err) => Listing {
                path: path.clone(),
                error: Some(err.to_string()),
                ..Listing::default()
            },
        })
        .collect();
    if let Some(git) = git
        && let Ok(prefix) = prefix(root, git)
        && mark_ignored(git, &prefix, &mut listings).is_err()
    {
        // One path git won't answer for (in a submodule, say) spoils the
        // whole question: ask again directory by directory.
        for listing in &mut listings {
            let _ = mark_ignored(git, &prefix, std::slice::from_mut(listing));
        }
    }
    listings
}

fn mark_ignored(git: &Git, prefix: &str, listings: &mut [Listing]) -> Result<()> {
    let all = || listings.iter().flat_map(|listing| &listing.entries);
    let paths: Vec<String> = all().map(|e| format!("{prefix}{}", e.path)).collect();
    if paths.is_empty() {
        return Ok(());
    }
    let ignored = git.ignored(&paths)?;
    let entries = listings.iter_mut().flat_map(|l| &mut l.entries);
    for (entry, path) in entries.zip(&paths) {
        entry.ignored = ignored.contains(path);
    }
    Ok(())
}

fn entries(root: &Root, path: &str, compact: bool) -> Result<(Vec<Entry>, bool)> {
    let full = root.resolve(path)?;
    let mut entries = Vec::new();
    for item in fs::read_dir(&full).map_err(io(path))? {
        let item = item.map_err(io(path))?;
        // Not Unicode: there's no name to ask for it by.
        let Ok(name) = item.file_name().into_string() else {
            continue;
        };
        if name == ".git" {
            continue;
        }
        let kind = item.file_type().map_err(io(&name))?;
        let dir = if kind.is_symlink() {
            item.path().is_dir()
        } else {
            kind.is_dir()
        };
        entries.push(Entry {
            path: if path.is_empty() {
                name.clone()
            } else {
                format!("{path}/{name}")
            },
            name,
            dir,
            ignored: false,
        });
    }
    entries.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| natural(&a.name, &b.name)));
    let more = entries.len() > MAX_ENTRIES;
    entries.truncate(MAX_ENTRIES);
    if compact {
        for entry in entries.iter_mut().filter(|entry| entry.dir) {
            let mut at = full.join(&entry.name);
            for _ in 0..MAX_CHAIN {
                let Some(only) = only_directory(&at) else {
                    break;
                };
                at.push(&only);
                for text in [&mut entry.name, &mut entry.path] {
                    text.push('/');
                    text.push_str(&only);
                }
            }
        }
    }
    Ok((entries, more))
}

/// The name of the directory in `dir`, when that's all there is in it.
fn only_directory(dir: &Path) -> Option<String> {
    let mut items = fs::read_dir(dir).ok()?;
    let only = items.next()?.ok()?;
    if items.next().is_some() || !only.file_type().ok()?.is_dir() {
        return None;
    }
    only.file_name()
        .into_string()
        .ok()
        .filter(|name| name != ".git")
}

/// The order people expect: without regard to case, and `file2` before `file10`.
fn natural(a: &str, b: &str) -> Ordering {
    let (low_a, low_b) = (a.to_lowercase(), b.to_lowercase());
    let (mut left, mut right) = (low_a.as_str(), low_b.as_str());
    while let (Some(x), Some(y)) = (left.chars().next(), right.chars().next()) {
        let order = if x.is_ascii_digit() && y.is_ascii_digit() {
            let (n, m) = (take_number(&mut left), take_number(&mut right));
            n.len().cmp(&m.len()).then_with(|| n.cmp(m))
        } else {
            (left, right) = (&left[x.len_utf8()..], &right[y.len_utf8()..]);
            x.cmp(&y)
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    left.len()
        .cmp(&right.len())
        .then_with(|| low_a.cmp(&low_b))
        .then_with(|| a.cmp(b))
}

/// Takes the digits at the start off `text`, and returns them without leading zeros.
fn take_number<'a>(text: &mut &'a str) -> &'a str {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (digits, rest) = text.split_at(end);
    *text = rest;
    digits.trim_start_matches('0')
}

/// What git knows about the files in the root.
pub fn marks(root: &Root, git: &Git) -> Result<Marks> {
    let prefix = prefix(root, git)?;
    let changes = git.changed()?;
    let mut files: HashMap<String, Marked> = HashMap::new();
    for (list, mark) in [
        (&changes.staged, Mark::Staged),
        (&changes.unstaged, Mark::Modified),
        (&changes.conflicted, Mark::Conflicted),
    ] {
        for change in list {
            let Some(path) = change.path.strip_prefix(&prefix) else {
                continue;
            };
            let path = path.trim_end_matches('/');
            let file = files.entry(path.to_owned()).or_insert_with(|| Marked {
                path: path.to_owned(),
                mark,
                kind: change.kind,
                staged: false,
                unstaged: false,
            });
            // Later lists win: what's on disk matters more than what's staged.
            file.mark = match change.kind {
                ChangeKind::Untracked | ChangeKind::Repository => Mark::New,
                _ => mark,
            };
            file.kind = change.kind;
            file.staged |= mark == Mark::Staged;
            file.unstaged |= mark != Mark::Staged;
        }
    }
    let mut files: Vec<Marked> = files.into_values().collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Marks { prefix, files })
}

/// Where the root is in the repository, with a `/` at the end if it isn't the top.
pub(super) fn prefix(root: &Root, git: &Git) -> Result<String> {
    let (top, here) = (comparable(git.root()), comparable(root.dir()));
    if !here.starts_with(&top) {
        return refuse("this folder isn't in the repository git found");
    }
    // The names as they are on disk, not lowercased for comparing.
    let real = root.dir().components().skip(top.components().count());
    Ok(real
        .map(|part| format!("{}/", part.as_os_str().to_string_lossy()))
        .collect())
}

/// Make an empty file, or a directory. Directories on the way are made too.
pub fn create(root: &Root, path: &str, dir: bool) -> Result<()> {
    let full = new_place(root, path)?;
    if dir {
        fs::create_dir(&full).map_err(io(path))
    } else {
        fs::File::create_new(&full).map(drop).map_err(io(path))
    }
}

/// Biggest file that can be dropped into the tree.
pub const MAX_IMPORT: usize = 25 * 1024 * 1024;

/// Save bytes the user dropped as a new file.
pub fn import(root: &Root, path: &str, bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_IMPORT {
        return refuse(format!("{path} is over 25 MB: copy it in the file manager"));
    }
    let full = new_place(root, path)?;
    fs::File::create_new(&full)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(io(path))
}

/// Rename or move a file or directory.
pub fn rename(root: &Root, from: &str, to: &str) -> Result<()> {
    if from.is_empty() {
        return refuse("the folder itself can't be renamed here");
    }
    let source = root.movable(from)?;
    source.symlink_metadata().map_err(io(from))?;
    if to.starts_with(&format!("{from}/")) {
        return refuse(format!("{from} can't be moved into itself"));
    }
    let target = if is_same_name(&source, &root.writable(to)?) {
        // Only the case changes: what's there already is the thing itself.
        check_names(to)?;
        root.writable(to)?
    } else {
        root.keeps_logins_known(&source, &root.writable(to)?)?;
        new_place(root, to)?
    };
    fs::rename(&source, &target).map_err(io(from))
}

fn is_same_name(a: &Path, b: &Path) -> bool {
    cfg!(windows) && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Where something new called `path` goes. The directory for it is made.
fn new_place(root: &Root, path: &str) -> Result<PathBuf> {
    check_names(path)?;
    let full = root.writable(path)?;
    if full.symlink_metadata().is_ok() {
        return refuse(format!("there's already something named {path}"));
    }
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(io(path))?;
    }
    Ok(full)
}

/// Refuse names this system can't have, or would quietly change.
fn check_names(path: &str) -> Result<()> {
    for name in path.split('/') {
        if name.trim().is_empty() {
            return refuse("a name is needed");
        }
        if !cfg!(windows) {
            continue;
        }
        if let Some(bad) = name
            .chars()
            .find(|c| c.is_control() || r#"<>:"\|?*"#.contains(*c))
        {
            return refuse(format!("a name can't contain {bad:?}"));
        }
        if name.ends_with(['.', ' ']) {
            return refuse("a name can't end with a dot or a space");
        }
        let stem = name.split('.').next().unwrap_or(name).trim_end();
        let device = |start: &str| {
            stem.len() == 4
                && stem.get(..3).is_some_and(|s| s.eq_ignore_ascii_case(start))
                && stem.ends_with(|c: char| c.is_ascii_digit() && c != '0')
        };
        if ["con", "prn", "aux", "nul"]
            .iter()
            .any(|name| stem.eq_ignore_ascii_case(name))
            || device("com")
            || device("lpt")
        {
            return refuse(format!("Windows keeps the name {stem} for itself"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::testing::Dir;
    use super::*;
    use crate::adapters::ToolId;
    use crate::detect;
    use crate::git::testing::Repo;
    use crate::paths::Paths;

    fn names(listing: &Listing) -> Vec<&str> {
        listing.entries.iter().map(|e| e.name.as_str()).collect()
    }

    fn one(root: &Root, path: &str, compact: bool) -> Listing {
        list(root, &[path.to_owned()], compact, None).remove(0)
    }

    #[test]
    fn directories_come_first_and_numbers_count_as_numbers() {
        let dir = Dir::new();
        for file in [
            "file10.txt",
            "File2.txt",
            "file1.txt",
            "b/x",
            "A/x",
            "a.txt",
            "file02.txt",
            ".env",
            ".git/config",
        ] {
            dir.write(file, "");
        }
        let listing = one(&dir.root(), "", true);
        assert_eq!(
            names(&listing),
            [
                "A",
                "b",
                ".env",
                "a.txt",
                "file1.txt",
                "file02.txt",
                "File2.txt",
                "file10.txt"
            ]
        );
        assert!(listing.entries[0].dir && !listing.entries[2].dir);
        assert_eq!((listing.more, listing.error), (false, None));
    }

    #[test]
    fn a_chain_of_directories_is_one_entry() {
        let dir = Dir::new();
        dir.write("src/main/java/App.java", "");
        dir.write("docs/a.md", "");
        fs::create_dir(dir.path("empty")).unwrap();
        let root = dir.root();
        let listing = one(&root, "", true);
        assert_eq!(names(&listing), ["docs", "empty", "src/main/java"]);
        assert_eq!(listing.entries[2].path, "src/main/java");
        assert_eq!(names(&one(&root, "src/main/java", true)), ["App.java"]);
        assert_eq!(names(&one(&root, "", false)), ["docs", "empty", "src"]);
    }

    #[test]
    fn a_directory_that_cant_be_read_says_why_and_the_others_are_listed() {
        let dir = Dir::new();
        dir.write("a/x.txt", "");
        let asked = ["gone".to_owned(), "../..".to_owned(), "a".to_owned()];
        let listings = list(&dir.root(), &asked, true, None);
        assert_eq!(listings.len(), 3);
        assert!(listings[0].error.is_some() && listings[1].error.is_some());
        assert_eq!(names(&listings[2]), ["x.txt"]);
        assert_eq!(listings[2].path, "a");
    }

    #[test]
    fn a_very_big_directory_is_cut() {
        let dir = Dir::new();
        for n in 0..=MAX_ENTRIES {
            dir.write(&format!("f{n}"), "");
        }
        let listing = one(&dir.root(), "", true);
        assert_eq!((listing.entries.len(), listing.more), (MAX_ENTRIES, true));
        assert_eq!(listing.entries[MAX_ENTRIES - 1].name, "f1999");
    }

    #[test]
    fn nothing_is_ever_overwritten() {
        let dir = Dir::new();
        dir.write("a.txt", "a");
        dir.write("b.txt", "b");
        dir.write("sub/c.txt", "c");
        let root = dir.root();
        for result in [
            create(&root, "a.txt", false),
            create(&root, "a.txt", true),
            create(&root, "sub", true),
            rename(&root, "a.txt", "b.txt"),
            rename(&root, "a.txt", "sub"),
            import(&root, "b.txt", b"new"),
        ] {
            let message = result.unwrap_err().to_string();
            assert!(message.contains("already"), "{message}");
        }
        assert_eq!(dir.bytes("a.txt"), b"a");
        assert_eq!(dir.bytes("b.txt"), b"b");
        assert_eq!(dir.bytes("sub/c.txt"), b"c");
    }

    #[test]
    fn files_and_directories_are_made_moved_and_imported() {
        let dir = Dir::new();
        let root = dir.root();
        create(&root, "new/deep/file.txt", false).unwrap();
        assert_eq!(dir.bytes("new/deep/file.txt"), b"");
        create(&root, "other", true).unwrap();
        rename(&root, "new/deep", "other/moved").unwrap();
        assert!(dir.path("other/moved/file.txt").exists());
        assert!(!dir.path("new/deep").exists());
        import(&root, "other/pic.png", b"\x89PNG").unwrap();
        assert_eq!(dir.bytes("other/pic.png"), b"\x89PNG");
        // Only the case: on Windows that's the same file, and still a rename.
        rename(&root, "other", "Other").unwrap();
        assert_eq!(names(&one(&root, "", false)), ["new", "Other"]);
    }

    #[test]
    fn impossible_renames_and_names_are_refused() {
        let dir = Dir::new();
        dir.write("a/b.txt", "");
        let root = dir.root();
        assert!(rename(&root, "a", "a/inside").is_err(), "into itself");
        assert!(rename(&root, "", "x").is_err(), "the root itself");
        assert!(rename(&root, "gone", "x").is_err());
        assert!(rename(&root, "a/b.txt", "../b.txt").is_err());
        assert!(create(&root, "", true).is_err());
        assert!(dir.path("a/b.txt").exists());
        let mut bad = vec![" ", "a/ "];
        if cfg!(windows) {
            bad.extend([
                "what?.txt",
                "a*b",
                "nul",
                "Con.txt",
                "end.",
                "end ",
                "a|b",
                "q\"q",
            ]);
        }
        for name in bad {
            assert!(create(&root, name, false).is_err(), "{name:?} was made");
            assert!(rename(&root, "a/b.txt", name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn a_directory_that_holds_a_clis_own_stays_where_it_is() {
        let mut dir = Dir::new();
        dir.write("accounts/codex-work/auth.json", "x");
        dir.write("backup/.codex/auth.json", "x");
        dir.write("backup/.codex/sub/auth.json", "x");
        dir.write("project/.claude/commands/go.md", "x");
        dir.paths
            .tool_dirs
            .push((ToolId::Codex, dir.path("accounts/codex-work")));
        let root = dir.root();
        // Under another name its login wouldn't be recognized anymore.
        for (from, to) in [
            ("accounts", "accounts2"),
            ("backup/.codex", "backup/codex"),
            ("backup/.codex/sub", "sub"),
        ] {
            assert!(rename(&root, from, to).is_err(), "{from} -> {to}");
            assert!(dir.path(from).exists());
        }
        rename(&root, "backup", "old").unwrap();
        assert!(root.readable("old/.codex/auth.json").is_err());
        rename(&root, "project/.claude", "project/claude").unwrap();
        rename(&root, "project", "app").unwrap();
    }

    #[test]
    fn a_dropped_file_has_a_limit() {
        let dir = Dir::new();
        let root = dir.root();
        assert!(import(&root, "big.bin", &vec![0; MAX_IMPORT + 1]).is_err());
        assert!(!dir.path("big.bin").exists());
        import(&root, "fits.bin", &vec![0; MAX_IMPORT]).unwrap();
    }

    #[test]
    fn files_with_conflicts_are_marked() {
        let Some(repo) = Repo::new() else { return };
        repo.file("a.txt", "start\n");
        repo.commit("start");
        repo.git(&["switch", "-q", "-c", "other"]);
        repo.file("a.txt", "theirs\n");
        repo.commit("theirs");
        repo.git(&["switch", "-q", "main"]);
        repo.file("a.txt", "ours\n");
        repo.commit("ours");
        // It ends with an error: that's the conflict.
        let bin = detect::find_binary("git", &Paths::from_env().unwrap()).unwrap();
        let merge = std::process::Command::new(bin)
            .arg("-C")
            .arg(repo.path())
            .args(["merge", "-q", "other"])
            .output()
            .unwrap();
        assert!(!merge.status.success());
        let dir = Dir::new();
        let root = Root::open(&repo.path(), &dir.paths, &dir.config).unwrap();
        let marks = marks(&root, &repo.open()).unwrap();
        assert_eq!(marks.files.len(), 1);
        assert_eq!(marks.files[0].mark, Mark::Conflicted);
    }

    #[test]
    fn marks_say_what_git_knows_also_from_a_directory_inside_the_repository() {
        let Some(repo) = Repo::new() else { return };
        repo.file(".gitignore", "*.log\nbuild/\n");
        for file in ["app/edited.txt", "app/both.txt", "app/same.txt", "top.txt"] {
            repo.file(file, "one\n");
        }
        repo.commit("start");
        repo.file("app/edited.txt", "two\n");
        repo.file("app/both.txt", "two\n");
        repo.file("app/added.txt", "new\n");
        repo.git(&["add", "app/both.txt", "app/added.txt"]);
        repo.file("app/both.txt", "three\n");
        repo.file("app/new.txt", "new\n");
        repo.file("app/debug.log", "");
        repo.file("app/build/out.bin", "");
        repo.file("top.txt", "two\n");

        let home = Dir::new();
        let git = repo.open();
        let root = Root::open(&repo.path().join("app"), &home.paths, &home.config).unwrap();
        let marks = marks(&root, &git).unwrap();
        assert_eq!(marks.prefix, "app/");
        let mut found: Vec<_> = marks
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.mark, f.staged, f.unstaged))
            .collect();
        found.sort_by_key(|f| f.0);
        assert_eq!(
            found,
            [
                ("added.txt", Mark::Staged, true, false),
                ("both.txt", Mark::Modified, true, true),
                ("edited.txt", Mark::Modified, false, true),
                ("new.txt", Mark::New, false, true),
            ]
        );
        let listing = list(&root, &[String::new()], true, Some(&git)).remove(0);
        let ignored: Vec<_> = listing
            .entries
            .iter()
            .filter(|entry| entry.ignored)
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(ignored, ["build", "debug.log"]);
        // Inside an ignored directory everything is.
        let inside = list(&root, &["build".to_owned()], true, Some(&git)).remove(0);
        assert!(inside.entries[0].ignored);
    }
}
