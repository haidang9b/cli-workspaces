//! Commands of the Files view: the tree, documents, search and tables. All of
//! it is `cli_workspaces::files`, which refuses what may not be read or
//! changed; this file only runs it off the main thread.
//!
//! Every change to a file is the user's: something they typed, dropped or
//! clicked. Nothing here touches a session, and no path or content is logged.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use cli_workspaces::config::Config;
use cli_workspaces::detect;
use cli_workspaces::files::{
    self, Document, Edit, FilesError, Found, FoundText, Listing, Marks, OutputLink, Pasted, Query,
    Root, Saved, TablePage,
};
use cli_workspaces::git::{Blame, Git, GitError};
use serde::Serialize;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager, State};

use crate::api::{Desktop, Reply, fail};

/// The directory on show, and git if it's installed.
struct Place {
    root: Root,
    git: Option<PathBuf>,
}

impl Place {
    /// The repository the directory is in, if there is one.
    fn repo(&self) -> Option<Git> {
        Git::open(self.git.as_deref()?, self.root.dir()).ok()
    }

    /// The repository, and what `path` is called from its top.
    fn in_repo(&self, path: &str) -> Result<Option<(Git, String)>, FilesError> {
        let Some(git) = self.repo() else {
            return Ok(None);
        };
        let path = files::prefix(&self.root, &git)? + path;
        Ok(Some((git, path)))
    }
}

/// Run `work` for the directory `dir`, on a thread that may block.
async fn at<T: Send + 'static>(
    desk: State<'_, Desktop>,
    dir: String,
    work: impl FnOnce(&Place) -> Result<T, FilesError> + Send + 'static,
) -> Reply<T> {
    let paths = desk.paths.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // Without the config we wouldn't know the profiles' directories, and
        // so not which files hold a login: better to show nothing.
        let config = Config::load(&paths.config_file()).map_err(fail)?;
        let place = Place {
            root: Root::open(Path::new(&dir), &paths, &config).map_err(fail)?,
            git: detect::find_binary("git", &paths),
        };
        work(&place).map_err(fail)
    })
    .await
    .map_err(fail)?
}

#[tauri::command]
pub async fn file_list(
    desk: State<'_, Desktop>,
    dir: String,
    paths: Vec<String>,
    compact: bool,
) -> Reply<Vec<Listing>> {
    at(desk, dir, move |place| {
        let git = place.repo();
        Ok(files::list(&place.root, &paths, compact, git.as_ref()))
    })
    .await
}

/// What git knows about the files, or `None` outside a repository.
#[tauri::command]
pub async fn file_marks(desk: State<'_, Desktop>, dir: String) -> Reply<Option<Marks>> {
    at(desk, dir, |place| {
        place
            .repo()
            .map(|git| files::marks(&place.root, &git))
            .transpose()
    })
    .await
}

#[tauri::command]
pub async fn file_read(desk: State<'_, Desktop>, dir: String, path: String) -> Reply<Document> {
    at(desk, dir, move |place| files::read(&place.root, &path)).await
}

#[tauri::command]
pub async fn file_stamps(
    desk: State<'_, Desktop>,
    dir: String,
    paths: Vec<String>,
) -> Reply<Vec<Option<String>>> {
    at(desk, dir, move |place| {
        Ok(paths
            .iter()
            .map(|path| files::stamp(&place.root, path))
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn file_save(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
    text: String,
    bom: bool,
    stamp: Option<String>,
) -> Reply<Saved> {
    at(desk, dir, move |place| {
        files::save(&place.root, &path, &text, bom, stamp.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn file_create(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
    is_dir: bool,
) -> Reply<()> {
    at(desk, dir, move |place| {
        files::create(&place.root, &path, is_dir)
    })
    .await
}

#[tauri::command]
pub async fn file_rename(
    desk: State<'_, Desktop>,
    dir: String,
    from: String,
    to: String,
) -> Reply<()> {
    at(desk, dir, move |place| {
        files::rename(&place.root, &from, &to)
    })
    .await
}

/// To the Recycle Bin. The window asks first.
#[tauri::command]
pub async fn file_delete(desk: State<'_, Desktop>, dir: String, path: String) -> Reply<()> {
    at(desk, dir, move |place| files::remove(&place.root, &path)).await
}

/// Throw away the unstaged changes of one file. The window asks first.
#[tauri::command]
pub async fn file_discard(desk: State<'_, Desktop>, dir: String, path: String) -> Reply<()> {
    at(desk, dir, move |place| {
        let git = place
            .repo()
            .ok_or_else(|| GitError::NotARepo(place.root.dir().to_owned()))?;
        files::discard(&place.root, &git, &path)
    })
    .await
}

/// Save a dropped file. Its bytes are the request's body; where it goes is in
/// the headers, percent-encoded because headers are ASCII.
#[tauri::command]
pub async fn file_import(desk: State<'_, Desktop>, request: Request<'_>) -> Reply<()> {
    let header = |name: &str| {
        let value = request.headers().get(name).and_then(|v| v.to_str().ok());
        value
            .and_then(percent_decode)
            .ok_or_else(|| format!("{name} is missing"))
    };
    let (dir, path) = (header("x-dir")?, header("x-path")?);
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("the file's bytes are missing".to_owned());
    };
    let bytes = bytes.clone();
    at(desk, dir, move |place| {
        files::import(&place.root, &path, &bytes)
    })
    .await
}

/// What JavaScript's `encodeURIComponent` made of a text.
fn percent_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let high = char::from(rest.next()?).to_digit(16)?;
        let low = char::from(rest.next()?).to_digit(16)?;
        bytes.push(u8::try_from(high * 16 + low).ok()?);
    }
    String::from_utf8(bytes).ok()
}

/// Put a file or directory on the clipboard.
#[tauri::command]
pub async fn file_copy(desk: State<'_, Desktop>, dir: String, path: String) -> Reply<()> {
    let clipboard = desk.clipboard.clone();
    at(desk, dir, move |place| {
        files::copy(&place.root, &path, &clipboard)
    })
    .await
}

/// Copy what's on the clipboard into the directory `into`. The page never says
/// which files those are: they can be from outside `dir`.
#[tauri::command]
pub async fn file_paste(desk: State<'_, Desktop>, dir: String, into: String) -> Reply<Pasted> {
    let clipboard = desk.clipboard.clone();
    at(desk, dir, move |place| {
        files::paste(&place.root, &into, &clipboard)
    })
    .await
}

/// Show it in File Explorer.
#[tauri::command]
pub async fn file_reveal(desk: State<'_, Desktop>, dir: String, path: String) -> Reply<()> {
    at(desk, dir, move |place| files::reveal(&place.root, &path)).await
}

/// Let the web view load this one file by itself (pictures, PDF, sound,
/// video), and return its full path. Everything else stays closed to it.
/// `pdf`: it's for a frame, so it has to be a real one.
#[tauri::command]
pub async fn file_allow(
    app: AppHandle,
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
    pdf: bool,
) -> Reply<String> {
    let full = at(desk, dir, move |place| match pdf {
        true => files::readable_pdf(&place.root, &path),
        false => files::readable_file(&place.root, &path),
    })
    .await?;
    app.asset_protocol_scope().allow_file(&full).map_err(fail)?;
    Ok(full.display().to_string())
}

#[tauri::command]
pub async fn file_find(desk: State<'_, Desktop>, dir: String, query: String) -> Reply<Found> {
    at(desk, dir, move |place| {
        let repo = place.repo().is_some();
        files::find(&place.root, &query, place.git.as_deref(), repo)
    })
    .await
}

#[tauri::command]
pub async fn file_search(desk: State<'_, Desktop>, dir: String, query: Query) -> Reply<FoundText> {
    at(desk, dir, move |place| {
        let git = place.git.as_deref().ok_or(GitError::NotInstalled)?;
        files::search(&place.root, &query, git, place.repo().is_some())
    })
    .await
}

/// The files that `text`, one line of what a program in `dir` printed, names.
#[tauri::command]
pub async fn output_links(
    desk: State<'_, Desktop>,
    dir: String,
    text: String,
) -> Reply<Vec<OutputLink>> {
    let started_in = PathBuf::from(&dir);
    at(desk, dir, move |place| {
        Ok(files::output_links(&place.root, &started_in, &text))
    })
    .await
}

#[derive(Serialize)]
pub struct Committed {
    /// `None`: it isn't text.
    text: Option<String>,
}

fn committed(place: &Place, path: &str) -> Result<Option<Vec<u8>>, FilesError> {
    // Not for a login someone committed by mistake either.
    files::readable_file(&place.root, path)?;
    Ok(match place.in_repo(path)? {
        Some((git, path)) => git.committed(&path)?,
        None => None,
    })
}

/// The file in the last commit, or `None` if it isn't in there.
#[tauri::command]
pub async fn file_committed(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
) -> Reply<Option<Committed>> {
    at(desk, dir, move |place| {
        Ok(committed(place, &path)?.map(|bytes| Committed {
            text: files::as_text(&bytes),
        }))
    })
    .await
}

/// The same as bytes, for pictures. Empty if it isn't in there.
#[tauri::command]
pub async fn file_committed_bytes(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
) -> Result<Response, String> {
    let bytes = at(desk, dir, move |place| committed(place, &path)).await?;
    Ok(Response::new(bytes.unwrap_or_default()))
}

/// Who last changed a line, or `None` when nobody committed it yet.
#[tauri::command]
pub async fn file_blame(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
    line: u32,
) -> Reply<Option<Blame>> {
    at(desk, dir, move |place| {
        files::readable_file(&place.root, &path)?;
        Ok(match place.in_repo(&path)? {
            Some((git, path)) => git.blame(&path, line)?,
            None => None,
        })
    })
    .await
}

#[tauri::command]
pub async fn table_read(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
    delimiter: Option<char>,
    from: usize,
    count: usize,
) -> Reply<TablePage> {
    at(desk, dir, move |place| {
        files::read_table(&place.root, &path, delimiter, from, count)
    })
    .await
}

#[tauri::command]
pub async fn table_edit(
    desk: State<'_, Desktop>,
    dir: String,
    path: String,
    delimiter: char,
    stamp: String,
    edits: Vec<Edit>,
) -> Reply<Saved> {
    at(desk, dir, move |place| {
        files::edit_table(&place.root, &path, delimiter, &stamp, &edits)
    })
    .await
}

/// How many documents have edits that aren't saved. Closing the window then
/// asks the page first, which saves them.
#[tauri::command]
pub fn files_unsaved(desk: State<'_, Desktop>, count: usize) {
    desk.unsaved.store(count, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::percent_decode;

    #[test]
    fn dropped_names_survive_the_header() {
        let encoded = "a%20b%2Fch%C3%A0o%25.txt";
        assert_eq!(percent_decode(encoded).as_deref(), Some("a b/chào%.txt"));
        assert_eq!(percent_decode("cut%2"), None);
        assert_eq!(percent_decode("%FF"), None);
    }
}
