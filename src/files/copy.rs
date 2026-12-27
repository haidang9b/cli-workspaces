//! Copy and Paste in the tree. Paste makes copies of the files on the
//! clipboard, which may come from the tree or from File Explorer. It never
//! replaces a file, and never copies a CLI's login.

use std::ffi::OsStr;
use std::fs::{self, FileType};
use std::io::ErrorKind;
use std::path::Path;

use serde::Serialize;

use super::guard::Root;
use super::{Result, io, refuse};
use crate::clipboard::Clipboard;
use crate::paths::{comparable, strip_verbatim};

/// Most copies of one name in a directory.
const MAX_COPIES: usize = 1000;
/// Most files named in a message.
const MAX_PROBLEMS: usize = 8;

/// What became of a paste.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Pasted {
    /// The copies, from the root: one for each file or directory on the clipboard.
    pub made: Vec<String>,
    /// What wasn't copied and why, to show to the user.
    pub problem: Option<String>,
}

/// Put a file or directory on the clipboard.
pub fn copy(root: &Root, path: &str, clipboard: &Clipboard) -> Result<()> {
    let full = root.readable(path)?;
    full.symlink_metadata().map_err(io(path))?;
    clipboard.put(&[full]).map_err(io("the clipboard"))
}

/// Copy what's on the clipboard into the directory `into`.
pub fn paste(root: &Root, into: &str, clipboard: &Clipboard) -> Result<Pasted> {
    let sources = clipboard.files().map_err(io("the clipboard"))?;
    let at = comparable(&root.writable(into)?);
    if sources.is_empty() {
        return refuse("Copy a file or a folder first, here or in File Explorer.");
    }
    // Copied and pasted with nothing else chosen in between: next to it.
    let onto_itself = !into.is_empty() && sources.iter().any(|one| comparable(one) == at);
    let into = match into.rsplit_once('/') {
        Some((parent, _)) if onto_itself => parent,
        None if onto_itself => "",
        _ => into,
    };
    let mut done = Pasted::default();
    let mut problems = Vec::new();
    for source in &sources {
        match paste_one(root, into, source, &mut problems) {
            Ok(path) => done.made.push(path),
            Err(err) => problems.push(err.to_string()),
        }
    }
    done.problem = not_copied(problems);
    Ok(done)
}

/// Say which files weren't copied and why, or `None` when all were.
pub(super) fn not_copied(mut problems: Vec<String>) -> Option<String> {
    if problems.is_empty() {
        return None;
    }
    let more = problems.len().saturating_sub(MAX_PROBLEMS);
    problems.truncate(MAX_PROBLEMS);
    if more > 0 {
        problems.push(format!("and {more} more"));
    }
    Some(format!("Not copied:\n{}", problems.join("\n")))
}

/// Copy `source` into `into`. Returns what the copy is called, from the root.
/// What is left out of a directory is added to `problems`.
fn paste_one(root: &Root, into: &str, source: &Path, problems: &mut Vec<String>) -> Result<String> {
    let (Some(name), Some(parent)) = (source.file_name(), source.parent()) else {
        return refuse(format!("{} can't be copied here", source.display()));
    };
    let Some(name) = name.to_str() else {
        return refuse(format!("{} has a name we can't use", source.display()));
    };
    let real = strip_verbatim(parent.canonicalize().map_err(io(name))?).join(name);
    let kind = real.symlink_metadata().map_err(io(name))?.file_type();
    // It can come from anywhere, so the rules are those for the whole drive.
    let drive = root.moved_to(real.ancestors().last().unwrap_or(&real));
    if let Some(why) = left_out(&drive, source, &real, kind) {
        return refuse(format!("{name} {why}"));
    }
    // It would find its own copy in there, and copy that too, without end.
    if kind.is_dir() && comparable(&root.writable(into)?).starts_with(comparable(&real)) {
        return refuse(format!("{name} can't be copied into itself"));
    }
    for nth in 0..MAX_COPIES {
        let path = join(into, &nth_name(name, nth, kind.is_dir()));
        let full = root.writable(&path)?;
        let made = if kind.is_dir() {
            create_new_dir(&full)
        } else {
            copy_new(&real, &full).map(|bytes| bytes.is_some())
        };
        if made.map_err(io(&path))? {
            if kind.is_dir() {
                fill(&drive, name, (source, &real), &full, problems);
            }
            return Ok(path);
        }
    }
    refuse(format!("there are too many copies of {name} already"))
}

/// Why a file or directory isn't copied, or `None`. `real` is `full` with every
/// link on the way to it resolved.
fn left_out(drive: &Root, full: &Path, real: &Path, kind: FileType) -> Option<String> {
    // Windows drops these from a name: it would open another file.
    let odd = |name: &OsStr| cfg!(windows) && name.to_string_lossy().ends_with(['.', ' ']);
    if let Some(tool) = drive.login_to_copy(full, real) {
        Some(format!(
            "can hold {tool}'s login, and CLI Workspaces never copies those"
        ))
    } else if kind.is_symlink() {
        Some("is a link".to_owned())
    } else if !(kind.is_file() || kind.is_dir()) || full.file_name().is_some_and(odd) {
        Some("isn't a plain file".to_owned())
    } else {
        None
    }
}

/// Copy everything in a directory to the new directory `to`. One file that
/// can't be copied doesn't stop the others. `name`: what the directory is
/// called in a message; `from`: as in [`left_out`].
fn fill(drive: &Root, name: &str, from: (&Path, &Path), to: &Path, problems: &mut Vec<String>) {
    let from = (from.0.to_owned(), from.1.to_owned());
    let mut open = vec![(name.to_owned(), from, to.to_owned())];
    while let Some((name, (full, real), to)) = open.pop() {
        let items = match fs::read_dir(&real) {
            Ok(items) => items,
            Err(err) => {
                problems.push(format!("{name}: {err}"));
                continue;
            }
        };
        for item in items {
            let item = match item {
                Ok(item) => item,
                Err(err) => {
                    problems.push(format!("something in {name}: {err}"));
                    continue;
                }
            };
            let part = item.file_name();
            let name = format!("{name}/{}", part.to_string_lossy());
            let from = (full.join(&part), real.join(&part));
            let to = to.join(&part);
            let copied = item.file_type().and_then(|kind| {
                if let Some(why) = left_out(drive, &from.0, &from.1, kind) {
                    problems.push(format!("{name} {why}"));
                } else if kind.is_dir() {
                    fs::create_dir(&to)?;
                    open.push((name.clone(), from, to));
                } else {
                    copy_new(&from.1, &to)?;
                }
                Ok(())
            });
            if let Err(err) = copied {
                problems.push(format!("{name}: {err}"));
            }
        }
    }
}

/// Make the directory `full`. False: there is something already.
fn create_new_dir(full: &Path) -> std::io::Result<bool> {
    match fs::create_dir(full) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(err) => Err(err),
    }
}

/// What to call a copy of `name` when `nth` names are taken: `a.txt`,
/// `a copy.txt`, `a copy 2.txt`.
fn nth_name(name: &str, nth: usize, dir: bool) -> String {
    let (stem, extension) = match name.rfind('.') {
        // A dot in front isn't the start of an extension.
        Some(dot) if dot > 0 && !dir => name.split_at(dot),
        _ => (name, ""),
    };
    match nth {
        0 => name.to_owned(),
        1 => format!("{stem} copy{extension}"),
        _ => format!("{stem} copy {nth}{extension}"),
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// Copy the file `real` to `full`. `None`: there is something already, and it stays.
pub(super) fn copy_new(real: &Path, full: &Path) -> std::io::Result<Option<u64>> {
    // Made only if nothing is there, also when it came just now. After this
    // the file is ours to fill.
    match fs::File::create_new(full) {
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::AlreadyExists => return Ok(None),
        Err(err) => return Err(err),
    }
    fs::copy(real, full).map(Some).inspect_err(|_| {
        // Half a file looks like the real one. If it can't be removed, the
        // message still names it.
        let _ = fs::remove_file(full);
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::testing::{Dir, link_dir};
    use super::*;
    use crate::adapters::ToolId;
    use crate::config::Profile;

    fn clipboard(dir: &Dir) -> Clipboard {
        Clipboard::StandIn(dir.temp.path().join("clipboard.txt"))
    }

    #[test]
    fn a_copied_file_is_pasted_into_a_directory_and_stays_where_it_was() {
        let dir = Dir::new();
        dir.write("notes.txt", "one\r\ntwo");
        dir.write("docs/a.md", "");
        let (root, clipboard) = (dir.root(), clipboard(&dir));
        copy(&root, "notes.txt", &clipboard).unwrap();
        let pasted = paste(&root, "docs", &clipboard).unwrap();
        assert_eq!(pasted.made, ["docs/notes.txt"]);
        assert_eq!(pasted.problem, None);
        assert_eq!(dir.bytes("docs/notes.txt"), b"one\r\ntwo");
        assert_eq!(dir.bytes("notes.txt"), b"one\r\ntwo");
        // It's still on the clipboard: once more, into the root itself.
        fs::remove_file(dir.path("notes.txt")).unwrap();
        copy(&root, "docs/notes.txt", &clipboard).unwrap();
        assert_eq!(paste(&root, "", &clipboard).unwrap().made, ["notes.txt"]);
    }

    #[test]
    fn a_taken_name_gets_a_number_and_nothing_is_replaced() {
        let dir = Dir::new();
        for file in ["notes.txt", ".env", "a.tar.gz", "docs/notes.txt"] {
            dir.write(file, file);
        }
        let (root, clipboard) = (dir.root(), clipboard(&dir));
        let again = |path: &str| {
            copy(&root, path, &clipboard).unwrap();
            paste(&root, "", &clipboard).unwrap().made.remove(0)
        };
        assert_eq!(again("notes.txt"), "notes copy.txt");
        assert_eq!(again("notes.txt"), "notes copy 2.txt");
        assert_eq!(again("docs/notes.txt"), "notes copy 3.txt");
        assert_eq!(again(".env"), ".env copy");
        assert_eq!(again("a.tar.gz"), "a.tar copy.gz");
        assert_eq!(dir.bytes("notes.txt"), b"notes.txt");
        assert_eq!(dir.bytes("notes copy.txt"), b"notes.txt");
        assert_eq!(dir.bytes("notes copy 3.txt"), b"docs/notes.txt");
    }

    #[test]
    fn a_directory_comes_with_everything_in_it() {
        let dir = Dir::new();
        dir.write("api/v1.2/routes.rs", "routes");
        dir.write("api/.git/HEAD", "ref");
        dir.write("api/main.rs", "main");
        fs::create_dir(dir.path("api/empty")).unwrap();
        fs::create_dir(dir.path("old")).unwrap();
        let (root, clipboard) = (dir.root(), clipboard(&dir));
        copy(&root, "api", &clipboard).unwrap();
        assert_eq!(paste(&root, "old", &clipboard).unwrap().made, ["old/api"]);
        assert_eq!(dir.bytes("old/api/v1.2/routes.rs"), b"routes");
        assert_eq!(dir.bytes("old/api/.git/HEAD"), b"ref");
        assert_eq!(dir.bytes("old/api/main.rs"), b"main");
        assert!(dir.path("old/api/empty").is_dir());

        // A dot in a directory's name doesn't start an extension.
        copy(&root, "api/v1.2", &clipboard).unwrap();
        let again = paste(&root, "api", &clipboard).unwrap();
        assert_eq!(again.made, ["api/v1.2 copy"]);
        assert_eq!(dir.bytes("api/v1.2 copy/routes.rs"), b"routes");
    }

    #[test]
    fn a_directory_pasted_onto_itself_goes_next_to_it_and_never_into_itself() {
        let dir = Dir::new();
        dir.write("docs/api/a.md", "a");
        let (root, clipboard) = (dir.root(), clipboard(&dir));
        // Ctrl+C and Ctrl+V with nothing else chosen in between.
        copy(&root, "docs/api", &clipboard).unwrap();
        let pasted = paste(&root, "docs/api", &clipboard).unwrap();
        assert_eq!(pasted.made, ["docs/api copy"]);
        assert_eq!(dir.bytes("docs/api copy/a.md"), b"a");

        copy(&root, "docs", &clipboard).unwrap();
        let pasted = paste(&root, "docs/api", &clipboard).unwrap();
        assert_eq!(pasted.made, [""; 0]);
        let problem = pasted.problem.unwrap();
        assert!(problem.contains("docs can't be copied into itself"));
        assert_eq!(fs::read_dir(dir.path("docs/api")).unwrap().count(), 1);
    }

    /// Paste what someone copied in File Explorer.
    fn paste_from_explorer(dir: &Dir, into: &str, sources: &[PathBuf]) -> Pasted {
        let clipboard = clipboard(dir);
        clipboard.put(sources).unwrap();
        paste(&dir.root(), into, &clipboard).unwrap()
    }

    #[test]
    fn a_login_is_never_copied() {
        let mut dir = Dir::new();
        dir.in_home(&[
            ".codex/auth.json",
            ".codex/config.toml",
            ".claude/.credentials.json",
            ".claude.json",
            ".gemini/mcp-oauth-tokens/server.json",
            "elsewhere/codex-work/auth.json",
        ]);
        // A profile's directory, as seen from wherever its CLI starts.
        let mut profile = Profile::new(ToolId::Codex);
        let var = ("CODEX_HOME".to_owned(), "codex-work".to_owned());
        profile.env.extend([var]);
        dir.config.profiles.insert("work".to_owned(), profile);

        let home = dir.paths.home.clone();
        for login in [
            ".codex/auth.json",
            ".claude/.credentials.json",
            ".claude.json",
            ".gemini/mcp-oauth-tokens",
            ".gemini/mcp-oauth-tokens/server.json",
            "elsewhere/codex-work/auth.json",
        ] {
            let pasted = paste_from_explorer(&dir, "", &[home.join(login)]);
            assert_eq!(pasted.made, [""; 0], "{login}");
            let problem = pasted.problem.unwrap();
            assert!(problem.contains("login"), "{login}: {problem}");
        }
        assert_eq!(fs::read_dir(dir.path("")).unwrap().count(), 0);
        // Nor does one get on the clipboard.
        assert!(copy(&dir.home(), ".codex/auth.json", &clipboard(&dir)).is_err());

        // With a directory it's in, everything else comes along.
        let all = [".codex", ".gemini", "elsewhere"].map(|name| home.join(name));
        let pasted = paste_from_explorer(&dir, "", &all);
        assert_eq!(pasted.made, [".codex", ".gemini", "elsewhere"]);
        assert_eq!(dir.bytes(".codex/config.toml"), b"sesame\n");
        assert!(!dir.path(".codex/auth.json").exists());
        assert!(!dir.path(".gemini/mcp-oauth-tokens").exists());
        assert!(!dir.path("elsewhere/codex-work/auth.json").exists());
        let problem = pasted.problem.unwrap();
        assert!(problem.contains(".codex/auth.json can hold Codex CLI's login"));
        assert_eq!(problem.lines().count(), 4, "{problem}");
    }

    #[test]
    fn a_link_is_left_out_not_followed() {
        let dir = Dir::new();
        dir.write("api/main.rs", "main");
        let outside = dir.temp.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("private.txt"), "no").unwrap();
        // One that leads out, and one that would go round and round.
        let api = dir.path("api");
        if !link_dir(&outside, &api.join("out")) || !link_dir(&api, &api.join("round")) {
            eprintln!("can't make links here; skipping");
            return;
        }
        fs::create_dir(dir.path("old")).unwrap();
        let sources = [api.clone(), api.join("out")];
        let pasted = paste_from_explorer(&dir, "old", &sources);
        assert_eq!(pasted.made, ["old/api"]);
        let mut there: Vec<_> = fs::read_dir(dir.path("old/api"))
            .unwrap()
            .map(|item| item.unwrap().file_name())
            .collect();
        there.sort();
        assert_eq!(there, ["main.rs"]);
        let problem = pasted.problem.unwrap();
        for link in [
            "api/out is a link",
            "api/round is a link",
            "\nout is a link",
        ] {
            assert!(problem.contains(link), "{problem}");
        }
    }

    #[test]
    fn an_empty_clipboard_says_what_to_do() {
        let dir = Dir::new();
        let refused = paste(&dir.root(), "", &clipboard(&dir)).unwrap_err();
        assert!(
            refused
                .to_string()
                .contains("Copy a file or a folder first")
        );
    }

    #[test]
    fn several_files_from_elsewhere_are_pasted_and_a_missing_one_is_named() {
        let dir = Dir::new();
        let desktop = dir.temp.path().join("desktop");
        fs::create_dir_all(desktop.join("photos")).unwrap();
        fs::write(desktop.join("photos/a.png"), "png").unwrap();
        fs::write(desktop.join("todo.txt"), "todo").unwrap();
        let sources = ["photos", "gone.txt", "todo.txt"].map(|name| desktop.join(name));
        let pasted = paste_from_explorer(&dir, "", &sources);
        assert_eq!(pasted.made, ["photos", "todo.txt"]);
        assert_eq!(dir.bytes("photos/a.png"), b"png");
        assert_eq!(dir.bytes("todo.txt"), b"todo");
        let problem = pasted.problem.unwrap();
        assert!(problem.starts_with("Not copied:\ngone.txt: "), "{problem}");
    }

    #[test]
    fn nothing_is_pasted_where_nothing_may_be_changed() {
        let dir = Dir::new();
        dir.in_home(&[".codex/config.toml", "code/a.txt", "code/.git/HEAD"]);
        let home = dir.paths.home.clone();
        let clipboard = clipboard(&dir);
        clipboard.put(&[home.join("code/a.txt")]).unwrap();
        for into in [".codex", "code/.git", "..", "code/../.."] {
            assert!(paste(&dir.home(), into, &clipboard).is_err(), "{into}");
        }
        // Nor a directory that would become a CLI's own, or git's.
        clipboard.put(&[home.join("code/.git")]).unwrap();
        let pasted = paste(&dir.home(), "", &clipboard).unwrap();
        assert_eq!(pasted.made, [""; 0]);
        assert!(!home.join(".git").exists() && !home.join(".codex/a.txt").exists());
    }
}
