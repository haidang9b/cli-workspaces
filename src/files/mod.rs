//! The files of one directory, for the window's Files view: list them, read
//! and save text, find things, edit CSV tables.
//!
//! Everything goes through a [`Root`], which decides what may be touched.
//! Nothing outside its directory can be reached, the CLIs' login files are
//! never read, and a CLI's own config directory is read-only. File contents
//! and paths are never logged.
//!
//! `worktree` is for the review panel: the files git ignores that a new
//! worktree gets a copy of.

mod copy;
mod guard;
mod output;
mod remove;
mod search;
mod table;
mod text;
mod tree;
mod worktree;

pub use copy::{Pasted, copy, paste};
pub use guard::Root;
pub use output::{OutputLink, output_links};
pub use remove::{remove, reveal};
pub use search::{Found, FoundText, Query, TextFile, TextLine, find, search};
pub use table::{Edit, TablePage, edit_table, read_table};
pub use text::{Content, Document, Eol, Saved, read, save, stamp};
pub use tree::{
    Entry, Listing, MAX_IMPORT, Mark, Marked, Marks, create, import, list, marks, rename,
};
pub use worktree::{Copied, Names, ToCopy, copy_to_worktree, to_copy};

use std::io::Read;

use crate::git::{FileDiff, Git, GitError, Keep, Part, PartAction, Source};

#[derive(Debug, thiserror::Error)]
pub enum FilesError {
    /// Something we won't do.
    #[error("{0}")]
    Refused(String),
    #[error("{0}: {1}")]
    Io(String, std::io::Error),
    #[error(transparent)]
    Git(#[from] GitError),
}

pub type Result<T> = std::result::Result<T, FilesError>;

/// Where to read `path` from, for something that reads it itself (the web
/// view, for pictures and sound).
pub fn readable_file(root: &Root, path: &str) -> Result<std::path::PathBuf> {
    let full = root.readable(path)?;
    if !full.is_file() {
        return refuse(format!("{path} isn't a file"));
    }
    Ok(full)
}

/// The same for a PDF, which the web view shows in a frame of its own.
/// The view goes by the content, and takes what it doesn't know for a web page,
/// scripts and all. So it has to be one.
pub fn readable_pdf(root: &Root, path: &str) -> Result<std::path::PathBuf> {
    let full = readable_file(root, path)?;
    let mut start = Vec::new();
    std::fs::File::open(&full)
        .and_then(|file| file.take(5).read_to_end(&mut start))
        .map_err(io(path))?;
    if start != b"%PDF-" {
        return refuse(format!("{path} isn't a PDF, whatever its name says"));
    }
    Ok(full)
}

/// Throw away what changed in `path` since it was staged or committed.
pub fn discard(root: &Root, git: &Git, path: &str) -> Result<()> {
    root.writable(path)?;
    let path = prefix(root, git)? + path;
    Ok(git.discard(&[path])?)
}

/// One file's changes, for the review panel. Its paths start at the top of the
/// repository `root` is in. Of a CLI's login it says only why there's nothing
/// to see, also when someone committed it by mistake.
pub fn diff(
    root: &Root,
    git: &Git,
    source: &Source,
    path: &str,
    old_path: Option<&str>,
) -> Result<FileDiff> {
    let repository = root.repository(git);
    let mut paths = std::iter::once(path).chain(old_path);
    if let Some(why) = paths.find_map(|path| repository.closed(path)) {
        return Ok(FileDiff {
            notes: vec![why],
            ..FileDiff::default()
        });
    }
    Ok(git.file_diff(source, path, old_path)?)
}

/// Throw away unstaged changes, for the review panel. `paths` are like in
/// [`diff`]. Nothing happens if one of them is a CLI's own.
pub fn discard_all(root: &Root, git: &Git, paths: &[String]) -> Result<()> {
    changeable(root, git, paths)?;
    Ok(git.discard(paths)?)
}

/// Refuse when one of `paths`, which start at the top of the repository, is a
/// CLI's own.
fn changeable(root: &Root, git: &Git, paths: &[String]) -> Result<()> {
    let repository = root.repository(git);
    for path in paths {
        let own = repository.read_only(&repository.dir().join(path));
        let why = own.map(|why| format!("{path}: {why}"));
        if let Some(why) = why.or_else(|| repository.closed(path)) {
            return refuse(why);
        }
    }
    Ok(())
}

/// Stage, unstage or throw away some lines of a file. `path` is like in [`diff`].
pub fn apply_part(
    root: &Root,
    git: &Git,
    path: &str,
    part: &Part,
    action: PartAction,
) -> Result<()> {
    if action == PartAction::Discard {
        changeable(root, git, &[path.to_owned()])?;
    }
    Ok(git.apply_part(path, part, action)?)
}

/// Settle the conflict that starts on `line`. `path` is like in [`diff`].
pub fn settle_conflict(
    root: &Root,
    git: &Git,
    path: &str,
    line: u32,
    keep: Keep,
    stamp: &str,
) -> Result<()> {
    changeable(root, git, &[path.to_owned()])?;
    Ok(git.settle_conflict(path, line, keep, stamp)?)
}

/// Take one side for a whole file. `path` is like in [`diff`].
pub fn settle_file(root: &Root, git: &Git, path: &str, keep: Keep) -> Result<()> {
    changeable(root, git, &[path.to_owned()])?;
    Ok(git.settle_file(path, keep)?)
}

/// `bytes` as text without the byte order mark, or `None` when they aren't text.
pub fn as_text(bytes: &[u8]) -> Option<String> {
    text::decode(bytes).map(|decoded| decoded.text)
}

/// Where the root is in git's repository: `` or `sub/dir/`.
pub fn prefix(root: &Root, git: &Git) -> Result<String> {
    tree::prefix(root, git)
}

fn refuse<T>(why: impl Into<String>) -> Result<T> {
    Err(FilesError::Refused(why.into()))
}

fn io(path: &str) -> impl FnOnce(std::io::Error) -> FilesError {
    let path = path.to_owned();
    move |err| FilesError::Io(path, err)
}

#[cfg(test)]
pub(crate) mod testing {
    use std::path::{Path, PathBuf};

    use super::Root;
    use crate::config::Config;
    use crate::paths::Paths;

    /// A directory to work in, inside a temp dir that also has a home.
    pub struct Dir {
        pub temp: tempfile::TempDir,
        pub paths: Paths,
        pub config: Config,
    }

    impl Dir {
        pub fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let paths = Paths::under(temp.path());
            std::fs::create_dir_all(temp.path().join("work")).unwrap();
            std::fs::create_dir_all(&paths.home).unwrap();
            Self {
                temp,
                paths,
                config: Config::default(),
            }
        }

        /// Make files in the home directory.
        pub fn in_home(&self, files: &[&str]) {
            for file in files {
                let path = self.paths.home.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, "sesame\n").unwrap();
            }
        }

        /// The home directory, as the one on show.
        pub fn home(&self) -> Root {
            Root::open(&self.paths.home, &self.paths, &self.config).unwrap()
        }

        pub fn path(&self, path: &str) -> PathBuf {
            self.temp.path().join("work").join(path)
        }

        pub fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
            let path = self.path(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }

        pub fn bytes(&self, path: &str) -> Vec<u8> {
            std::fs::read(self.path(path)).unwrap()
        }

        pub fn root(&self) -> Root {
            Root::open(&self.path(""), &self.paths, &self.config).unwrap()
        }
    }

    /// A junction on Windows (no admin rights needed), a symlink elsewhere.
    pub fn link_dir(to: &Path, at: &Path) -> bool {
        #[cfg(windows)]
        {
            std::process::Command::new("cmd")
                .args(["/d", "/c", "mklink", "/J"])
                .arg(at)
                .arg(to)
                .output()
                .is_ok_and(|output| output.status.success())
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(to, at).is_ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{Dir, link_dir};
    use super::*;
    use crate::adapters::ToolId;
    use crate::config::Profile;
    use crate::git::Target;
    use crate::git::testing::Repo;

    /// The web view decides by the content what it shows, and falls back to a web page.
    #[test]
    fn only_a_real_pdf_gets_a_frame() {
        let dir = Dir::new();
        dir.write("real.pdf", "%PDF-1.7\n...");
        dir.write("page.pdf", "<!DOCTYPE html><script>fetch('//x')</script>");
        dir.write("text.pdf", "Not a PDF");
        dir.write("empty.pdf", "");
        let root = dir.root();
        assert!(readable_pdf(&root, "real.pdf").is_ok());
        for fake in ["page.pdf", "text.pdf", "empty.pdf"] {
            assert!(readable_pdf(&root, fake).is_err(), "{fake}");
        }
    }

    #[test]
    fn discarding_never_changes_a_clis_own_directory() {
        let Some(repo) = Repo::new() else { return };
        // The home directory as a repository, as people do for their settings.
        let mut dir = Dir::new();
        dir.paths.home = repo.path();
        repo.file(".claude/settings.json", "old\n");
        repo.file("notes.txt", "old\n");
        repo.commit("start");
        repo.file(".claude/settings.json", "new\n");
        repo.file("notes.txt", "new\n");
        let git = repo.open();
        let root = dir.home();
        discard(&root, &git, "notes.txt").unwrap();
        assert_eq!(repo.read("notes.txt").unwrap(), "old\n");
        assert!(discard(&root, &git, ".claude/settings.json").is_err());
        assert_eq!(repo.read(".claude/settings.json").unwrap(), "new\n");
    }

    #[test]
    fn a_diff_never_shows_a_login() {
        let Some(repo) = Repo::new() else { return };
        let mut dir = Dir::new();
        dir.paths.home = repo.path();
        repo.file("code/main.rs", "old\n");
        repo.file(".codex/config.toml", "old\n");
        repo.file(".codex/auth.json", "sesame\n");
        repo.commit("with a login, by mistake");
        let first = repo.git(&["rev-parse", "HEAD"]);
        repo.git(&["checkout", "-q", "-b", "topic"]);
        repo.git(&["mv", ".codex/auth.json", "moved.json"]);
        repo.commit("the login under another name");
        let second = repo.git(&["rev-parse", "HEAD"]);
        repo.file(".codex/auth.json", "sesame\n");
        repo.file(".codex/config.toml", "new\n");
        repo.file("code/main.rs", "new\n");
        let git = repo.open();
        // The tab may be in a directory of the repository. git's paths start at the top.
        let root = Root::open(&repo.path().join("code"), &dir.paths, &dir.config).unwrap();
        let closed = |source: Source, path: &str, old_path: Option<&str>| {
            let diff = diff(&root, &git, &source, path, old_path).unwrap();
            assert!(diff.hunks.is_empty(), "{source:?} shows {path}");
            assert!(diff.notes[0].contains("Codex CLI's login"), "{diff:?}");
        };
        let login = ".codex/auth.json";
        closed(Source::Untracked, login, None);
        closed(Source::Commit { id: first }, login, None);
        // It isn't on disk under that name in this commit, but its lines are the login's.
        closed(Source::Commit { id: second }, "moved.json", Some(login));
        let base = "main".to_owned();
        closed(Source::Branch { base }, login, None);
        repo.git(&["add", login]);
        closed(Source::Staged, login, None);
        repo.file(login, "sesame 2\n");
        closed(Source::Unstaged, login, None);

        // Everything else is shown, the CLI's settings too.
        for path in ["code/main.rs", ".codex/config.toml"] {
            let diff = diff(&root, &git, &Source::Unstaged, path, None).unwrap();
            assert_eq!(diff.hunks[0].lines.len(), 2, "{path}");
        }
    }

    #[test]
    fn a_link_out_of_the_repository_still_shows_where_it_leads() {
        let Some(repo) = Repo::new() else { return };
        let outside = repo.outside().join("outside");
        std::fs::create_dir(&outside).unwrap();
        if !link_dir(&outside, &repo.path().join("link")) {
            eprintln!("can't make links here; skipping");
            return;
        }
        let dir = Dir::new();
        let root = Root::open(&repo.path(), &dir.paths, &dir.config).unwrap();
        let diff = diff(&root, &repo.open(), &Source::Untracked, "link", None).unwrap();
        assert!(diff.hunks.is_empty() && !diff.notes[0].contains("login"));
    }

    #[test]
    fn discarding_several_files_does_nothing_when_one_is_a_clis_own() {
        let Some(repo) = Repo::new() else { return };
        // This profile's directory is written as seen from where the tab is.
        let mut dir = Dir::new();
        let mut profile = Profile::new(ToolId::Codex);
        let var = ("CODEX_HOME".to_owned(), "codex-work".to_owned());
        profile.env.extend([var]);
        dir.config.profiles.insert("work".to_owned(), profile);
        for file in ["notes.txt", "code/codex-work/config.toml"] {
            repo.file(file, "old\n");
        }
        repo.commit("start");
        let changed = ["notes.txt", "code/codex-work/config.toml"];
        let new = ["code/codex-work/auth.json", ".gemini/oauth_creds.json"];
        for file in changed.iter().chain(&new) {
            repo.file(file, "new\n");
        }
        let git = repo.open();
        let root = Root::open(&repo.path().join("code"), &dir.paths, &dir.config).unwrap();
        for own in [changed[1], new[0], new[1]] {
            let both = ["notes.txt".to_owned(), own.to_owned()];
            let err = discard_all(&root, &git, &both).unwrap_err().to_string();
            assert!(err.contains(own), "{err}");
            assert_eq!(repo.read(own).as_deref(), Some("new\n"));
            assert_eq!(repo.read("notes.txt").as_deref(), Some("new\n"));
        }
        discard_all(&root, &git, &["notes.txt".to_owned()]).unwrap();
        assert_eq!(repo.read("notes.txt").as_deref(), Some("old\n"));
    }

    /// A repository that is the home directory, with a CLI's settings and a file in it.
    fn home_repo() -> Option<(Repo, Dir)> {
        let repo = Repo::new()?;
        let mut dir = Dir::new();
        dir.paths.home = repo.path();
        for path in [".claude/settings.json", "notes.txt"] {
            repo.file(path, "old\n");
        }
        repo.commit("First");
        Some((repo, dir))
    }

    #[test]
    fn throwing_lines_away_never_changes_a_clis_own_directory() {
        let Some((repo, dir)) = home_repo() else {
            return;
        };
        let (git, root) = (repo.open(), dir.home());
        let discard = |path: &str| {
            repo.file(path, "new\n");
            let diff = git.file_diff(&Source::Unstaged, path, None).unwrap();
            let part = Part {
                key: diff.key,
                hunk: 0,
                lines: None,
            };
            apply_part(&root, &git, path, &part, PartAction::Discard)
        };
        let err = discard(".claude/settings.json").unwrap_err();
        assert!(err.to_string().contains("own folder"), "{err}");
        assert_eq!(repo.read(".claude/settings.json").unwrap(), "new\n");
        discard("notes.txt").unwrap();
        assert_eq!(repo.read("notes.txt").unwrap(), "old\n");
    }

    #[test]
    fn settling_a_conflict_never_changes_a_clis_own_directory() {
        let Some((repo, dir)) = home_repo() else {
            return;
        };
        let paths = [".claude/settings.json", "notes.txt"];
        let change = |text: &str| {
            for path in paths {
                repo.file(path, text);
            }
            repo.commit(text.trim());
        };
        repo.git(&["branch", "other"]);
        change("here\n");
        repo.git(&["switch", "-q", "other"]);
        change("there\n");
        repo.git(&["switch", "-q", "main"]);
        let (git, root) = (repo.open(), dir.home());
        assert!(
            git.merge(&Target::Branch("other".to_owned()))
                .unwrap()
                .conflicts
        );

        let own = repo.read(paths[0]).unwrap();
        assert!(own.contains("<<<<<<<"));
        let stamp = |path: &str| {
            let changes = git.changes().unwrap();
            let file = changes.conflicted.into_iter().find(|f| f.path == path);
            file.unwrap().stamp
        };
        let one = settle_conflict(&root, &git, paths[0], 1, Keep::Current, &stamp(paths[0]));
        assert!(one.unwrap_err().to_string().contains("own folder"));
        let all = settle_file(&root, &git, paths[0], Keep::Incoming);
        assert!(all.unwrap_err().to_string().contains("own folder"));
        assert_eq!(repo.read(paths[0]).unwrap(), own);

        settle_conflict(&root, &git, paths[1], 1, Keep::Incoming, &stamp(paths[1])).unwrap();
        assert_eq!(repo.read(paths[1]).unwrap(), "there\n");
    }

    #[test]
    fn a_profiles_directory_is_left_alone_from_a_tab_further_down() {
        let Some(repo) = Repo::new() else { return };
        // Written as seen from where the tab is, in `code`.
        let mut dir = Dir::new();
        let mut profile = Profile::new(ToolId::Codex);
        let var = ("CODEX_HOME".to_owned(), "codex-work".to_owned());
        profile.env.extend([var]);
        dir.config.profiles.insert("work".to_owned(), profile);
        let (own, notes) = ("code/codex-work/config.toml", "code/notes.txt");
        for path in [own, notes] {
            repo.file(path, "old\n");
        }
        repo.commit("start");
        let git = repo.open();
        let root = Root::open(&repo.path().join("code"), &dir.paths, &dir.config).unwrap();
        let discard = |path: &str| {
            repo.file(path, "new\n");
            let key = git.file_diff(&Source::Unstaged, path, None).unwrap().key;
            let (hunk, lines) = (0, None);
            apply_part(
                &root,
                &git,
                path,
                &Part { key, hunk, lines },
                PartAction::Discard,
            )
        };
        let err = discard(own).unwrap_err().to_string();
        assert!(err.contains("own folder"), "{err}");
        assert_eq!(repo.read(own).as_deref(), Some("new\n"));
        discard(notes).unwrap();
        assert_eq!(repo.read(notes).as_deref(), Some("old\n"));
    }
}
