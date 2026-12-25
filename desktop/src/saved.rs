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
use cli_workspaces::history::{self, Filter, Page, SavedSession};
use cli_workspaces::launcher::{self, Launch};
use cli_workspaces::pty::Size;
use serde::Serialize;
use tauri::State;
use tauri::ipc::{Channel, InvokeResponseBody};

use crate::api::{Desktop, Reply, fail, optional, start_session};

/// The saved sessions as they were when the list was opened, so that typing
/// doesn't read every file again. Only in memory.
#[derive(Default)]
pub struct Listed(Mutex<Arc<Vec<SavedSession>>>);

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
/// `query` finds, from what was read last. `tool`: only that CLI's.
#[tauri::command]
pub async fn saved_sessions(
    listed: State<'_, Listed>,
    query: String,
    dir: Option<String>,
    tool: Option<ToolId>,
) -> Reply<Page> {
    let all = Arc::clone(&listed.0.lock().unwrap_or_else(PoisonError::into_inner));
    off_main(move || {
        let filter = Filter::new(&query, dir.as_deref().map(Path::new)).of_tool(tool);
        Ok(history::page(&all, &filter))
    })
    .await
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
        let found = history::check(&paths, tool, &label, &id)?;
        Ok(Resumable {
            launch: found.launch,
            dir: found.dir.display().to_string(),
            may_be_running: found.may_be_running,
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
pub(crate) async fn off_main<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Reply<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(fail)?
        .map_err(fail)
}
