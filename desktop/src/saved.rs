//! Commands of Resume…: list the conversations the CLIs saved, and go on with
//! one. Reading, filtering and what would be started are
//! `cli_workspaces::history` and `launcher`, the same as for `cliws history`
//! and `cliws resume`; this file only runs them off the main thread.
//!
//! The page says which saved session it means by its CLI, what it's marked with
//! (`claude:work`) and its id. What is started, where, and with which config
//! directory is found anew here. Titles and prompts go to the page
//! and nowhere else: never into config, state or logs.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use cli_workspaces::adapters::ToolId;
use cli_workspaces::config::Config;
use cli_workspaces::history::{self, Filter, SavedSession};
use cli_workspaces::launcher::{self, Launch};
use cli_workspaces::pty::Size;
use cli_workspaces::state;
use cli_workspaces::term::truncate;
use serde::Serialize;
use tauri::State;
use tauri::ipc::{Channel, InvokeResponseBody};

use crate::api::{Desktop, Reply, fail, optional, short_ago, start_session};

/// How many the list shows. Typing finds the others.
const SHOWN: usize = 200;
/// Screen cells of a title. Without one it's a line of the first prompt, which
/// can be a whole page.
const TITLE_MAX: usize = 200;

/// The saved sessions as they were when the list was opened, so that typing
/// doesn't read every file again. Only in memory.
#[derive(Default)]
pub struct Listed(Mutex<Arc<Vec<SavedSession>>>);

#[derive(Serialize)]
pub struct SavedPage {
    items: Vec<SavedView>,
    /// How many more there are.
    more: usize,
}

#[derive(Serialize)]
pub struct SavedView {
    tool: ToolId,
    /// "claude", or with the profiles it belongs to: "claude:work"
    label: String,
    id: String,
    title: String,
    dir: String,
    /// "now", "5m", "3h", "2d"
    used: String,
}

impl From<&SavedSession> for SavedView {
    fn from(session: &SavedSession) -> Self {
        let dir = session.dir.as_deref().unwrap_or(Path::new(""));
        Self {
            tool: session.tool,
            label: session.label(),
            id: session.id.clone(),
            title: truncate(&session.title(), TITLE_MAX),
            dir: dir.display().to_string(),
            used: short_ago(Some(session.used)),
        }
    }
}

/// Those that `query` finds, in `dir` and what is inside it or everywhere, the
/// most recently used first.
fn page(all: &[SavedSession], query: &str, dir: Option<&Path>) -> SavedPage {
    let filter = Filter::new(query, dir);
    let found: Vec<&SavedSession> = all.iter().filter(|one| filter.matches(one)).collect();
    let shown = &found[..found.len().min(SHOWN)];
    SavedPage {
        items: shown.iter().copied().map(SavedView::from).collect(),
        more: found.len() - shown.len(),
    }
}

/// Read the CLIs' files, for a list that is being opened.
#[tauri::command]
pub async fn read_saved_sessions(desk: State<'_, Desktop>, listed: State<'_, Listed>) -> Reply<()> {
    let paths = desk.paths.clone();
    // Without the config those of profiles would be missing: say why instead.
    let all = off_main(move || {
        let config = Config::load(&paths.config_file())?;
        Ok(history::list_with(&paths, &config, None))
    })
    .await?;
    // A panic while holding the lock leaves the list itself intact.
    *listed.0.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(all);
    Ok(())
}

/// Those of `dir` and what is inside it (`None`: of every directory) that
/// `query` finds, from what was read last.
#[tauri::command]
pub async fn saved_sessions(
    listed: State<'_, Listed>,
    query: String,
    dir: Option<String>,
) -> Reply<SavedPage> {
    let all = Arc::clone(&listed.0.lock().unwrap_or_else(PoisonError::into_inner));
    off_main(move || Ok(page(&all, &query, dir.as_deref().map(Path::new)))).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resumable {
    /// What goes on with it: its CLI, with the profile it belongs to.
    launch: Launch,
    /// Where it goes on.
    dir: String,
    /// Something wrote to it just now: ask before two programs do.
    may_be_running: bool,
}

/// Whether the saved session that was picked can be resumed, as things are
/// now. The error says what is missing. Starts nothing.
#[tauri::command]
pub async fn check_saved_session(
    desk: State<'_, Desktop>,
    tool: ToolId,
    label: String,
    id: String,
) -> Reply<Resumable> {
    let paths = desk.paths.clone();
    off_main(move || {
        let session = history::find(&paths, tool, &label, &id)?;
        // Refuses when several profiles share it, so there is one at most.
        let spec = launcher::resume_session_spec(&paths, None, &session)?;
        let profile = session.profiles().next().map(str::to_owned);
        Ok(Resumable {
            launch: Launch::Tool { tool, profile },
            dir: spec.cwd.display().to_string(),
            may_be_running: session.may_be_running(state::now()),
        })
    })
    .await
}

/// Go on with a saved session: its CLI's own resume, in its directory and with
/// the profile in `launch`, like `open_session`. Doesn't ask whether it may
/// still be running: one that ended in this window has just been written to.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn resume_session(
    desk: State<'_, Desktop>,
    launch: Launch,
    id: String,
    workspace: Option<String>,
    rows: u16,
    cols: u16,
    output: Channel<InvokeResponseBody>,
) -> Reply<u64> {
    let Launch::Tool { tool, .. } = launch else {
        return Err("only a CLI has saved sessions".to_owned());
    };
    let paths = desk.paths.clone();
    let workspace = optional(workspace);
    let name = workspace.clone();
    let label = launch.label();
    let what = label.clone();
    let spec = off_main(move || {
        let session = history::find(&paths, tool, &label, &id)?;
        launcher::resume_session_spec(&paths, name.as_deref(), &session)
    })
    .await?;
    let size = Size::new(rows, cols);
    start_session(&desk, &spec, workspace.as_deref(), &what, size, output)
}

/// Run `work` on a thread that may block.
async fn off_main<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Reply<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(fail)?
        .map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: usize, title: &str, dir: &str) -> SavedSession {
        SavedSession {
            tool: ToolId::Claude,
            id: id.to_string(),
            name: Some(title.to_owned()),
            prompt: Some("the sign-in test fails".to_owned()),
            dir: Some(dir.into()),
            used: state::now() - 300,
            changed: 0,
            starts: Vec::new(),
        }
    }

    #[test]
    fn the_list_is_what_cliws_history_finds_in_a_directory_or_everywhere() {
        let all = [
            session(1, "Sửa trang Đà Nẵng", "/code/shop/api"),
            session(2, "Write the guide", "/code/docs"),
        ];
        let ids = |query: &str, dir: Option<&str>| -> Vec<String> {
            let found = page(&all, query, dir.map(Path::new));
            found.items.into_iter().map(|view| view.id).collect()
        };
        assert_eq!(ids("", None), ["1", "2"]);
        assert_eq!(ids("", Some("/code/shop")), ["1"]);
        assert_eq!(ids("da nang", None), ["1"]);
        assert_eq!(ids("SIGN-IN docs", None), ["2"]);
        assert!(ids("guide", Some("/code/shop")).is_empty());

        let first = page(&all, "", None).items.remove(0);
        assert_eq!(first.label, "claude");
        assert_eq!(first.title, "Sửa trang Đà Nẵng");
        assert_eq!(first.used, "5m");
        assert_eq!(Path::new(&first.dir), Path::new("/code/shop/api"));
    }

    #[test]
    fn a_first_prompt_of_a_page_is_cut_to_a_title() {
        let all = [session(1, &"long ".repeat(5_000), "/code")];
        let title = &page(&all, "", None).items[0].title;
        assert_eq!(title.chars().count(), 200);
        assert!(title.ends_with('…'), "{title}");
    }

    #[test]
    fn a_long_list_says_how_many_more_there_are() {
        let all: Vec<_> = (0..SHOWN + 7).map(|n| session(n, "x", "/code")).collect();
        let found = page(&all, "", None);
        assert_eq!((found.items.len(), found.more), (SHOWN, 7));
        assert_eq!(found.items[0].id, "0");
    }
}
