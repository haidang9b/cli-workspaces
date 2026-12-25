//! The files of one directory, for the window's Files view: list them, read
//! and save text, find things, edit CSV tables.
//!
//! Everything goes through a [`Root`], which decides what may be touched.
//! Nothing outside its directory can be reached, the CLIs' login files are
//! never read, and a CLI's own config directory is read-only. File contents
//! and paths are never logged.

mod guard;
mod remove;
mod search;
mod table;
mod text;
mod tree;

pub use guard::Root;
pub use remove::{remove, reveal};
pub use search::{Found, FoundText, Query, TextFile, TextLine, find, search};
pub use table::{Edit, TablePage, edit_table, read_table};
pub use text::{Content, Document, Eol, Saved, read, save, stamp};
pub use tree::{
    Entry, Listing, MAX_IMPORT, Mark, Marked, Marks, create, import, list, marks, rename,
};

use std::io::Read;

use crate::git::GitError;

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
pub fn discard(root: &Root, git: &crate::git::Git, path: &str) -> Result<()> {
    root.writable(path)?;
    let path = prefix(root, git)? + path;
    Ok(git.discard(&[path])?)
}

/// `bytes` as text without the byte order mark, or `None` when they aren't text.
pub fn as_text(bytes: &[u8]) -> Option<String> {
    text::decode(bytes).map(|decoded| decoded.text)
}

/// Where the root is in git's repository: `` or `sub/dir/`.
pub fn prefix(root: &Root, git: &crate::git::Git) -> Result<String> {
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
mod testing {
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
    use super::testing::Dir;
    use super::*;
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
}
