//! The CLI Workspaces desktop window: your workspaces on the left, sessions as tabs,
//! git status in the corner, and the real terminals inside (xterm.js).
//!
//! Like the CLI, it only manages terminals: it starts the real, installed
//! CLIs, passes your keys through, stores no secrets, and makes no
//! network calls of its own.
//! The review panel runs your own git, which goes online only when you click
//! Push, Pull or Fetch.

// No console window behind the app in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod files;
mod gitops;
mod review;
mod saved;
mod sessions;
mod sync;
mod taskbar;
mod web;

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use cli_workspaces::clipboard::Clipboard;
use cli_workspaces::paths::Paths;
use serde::Serialize;
use tauri::{Emitter, Manager, RunEvent, WindowEvent};

use api::Desktop;

/// How often session exits are checked.
const EXIT_POLL: Duration = Duration::from_millis(250);

#[derive(Clone, Serialize)]
struct SessionExit {
    id: u64,
    code: u32,
}

fn main() {
    let mut paths = match Paths::from_env() {
        Ok(paths) => paths,
        Err(err) => {
            eprintln!("cliws-app: {err:#}");
            std::process::exit(1);
        }
    };
    let _log_guard = cli_workspaces::logging::init(&paths.logs_dir());
    tracing::info!(version = cli_workspaces::version::LONG, "cliws-app started");

    // `cliws` passes the folder it was run from. Started from the Start
    // menu, the current folder means nothing, so use the home folder.
    let start_dir = std::env::var_os("CLIWS_LAUNCH_CWD")
        .map(PathBuf::from)
        .filter(|dir| dir.is_dir())
        .unwrap_or_else(|| paths.home.clone());
    paths.cwd.clone_from(&start_dir);

    let look = api::Look {
        backdrop: api::saved_backdrop(&paths),
        light: false, // the page says so if it is
    };
    // The window tests keep away from the clipboard of whoever runs them.
    let clipboard = match std::env::var_os("CLIWS_CLIPBOARD") {
        Some(file) if cfg!(debug_assertions) => Clipboard::StandIn(file.into()),
        _ => Clipboard::System,
    };
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(web::stay_on_page())
        .manage(Desktop {
            paths,
            sessions: sessions::Sessions::default(),
            start_dir,
            quitting: AtomicBool::new(false),
            unsaved: AtomicUsize::new(0),
            look: Mutex::new(look),
            clipboard,
        })
        .manage(saved::Listed::default())
        .manage(sync::Shown::default())
        .invoke_handler(tauri::generate_handler![
            api::about,
            api::overview,
            api::save_workspace,
            api::check_commands,
            api::remove_workspace,
            api::move_workspace,
            api::save_folder,
            api::remove_folder,
            api::forget_dir,
            api::remembered_tabs,
            api::remember_tabs,
            api::returning_tabs,
            api::preview_backdrop,
            api::window_theme,
            api::save_appearance,
            api::show_waiting,
            api::pick_folder,
            api::git_status,
            review::git_changes,
            review::git_changes_since,
            review::git_bases,
            review::git_diff,
            review::git_history,
            review::git_commit_detail,
            review::git_stage,
            review::git_unstage,
            review::git_discard,
            review::git_commit,
            review::git_push,
            review::git_pull,
            review::git_fetch,
            review::git_worktrees,
            review::worktree_files,
            review::add_worktree,
            review::remove_worktree,
            gitops::git_branches,
            gitops::git_switch,
            gitops::git_rename_branch,
            gitops::git_delete_branch,
            gitops::git_delete_remote_branch,
            gitops::git_sync,
            gitops::git_undo_commit,
            gitops::git_apply_part,
            gitops::git_stashes,
            gitops::git_stash_files,
            gitops::git_stash,
            gitops::git_unstash,
            gitops::git_drop_stashes,
            gitops::git_merge,
            gitops::git_rebase_rewrites,
            gitops::git_rebase,
            gitops::git_cherry_pick,
            gitops::git_revert,
            gitops::git_step,
            gitops::git_settle_conflict,
            gitops::git_settle_file,
            gitops::git_add_tag,
            gitops::git_delete_tag,
            gitops::git_push_tag,
            gitops::git_delete_remote_tag,
            gitops::git_add_remote,
            gitops::git_remove_remote,
            gitops::git_init,
            files::file_list,
            files::file_marks,
            files::file_read,
            files::file_stamps,
            files::file_save,
            files::file_create,
            files::file_rename,
            files::file_delete,
            files::file_discard,
            files::file_import,
            files::file_copy,
            files::file_paste,
            files::file_reveal,
            files::file_allow,
            files::file_find,
            files::file_search,
            files::output_links,
            files::file_committed,
            files::file_committed_bytes,
            files::file_blame,
            files::table_read,
            files::table_edit,
            files::files_unsaved,
            api::open_session,
            api::write_session,
            api::write_session_bytes,
            api::resize_session,
            api::close_session,
            api::reset_sessions,
            api::quit,
            saved::read_saved_sessions,
            saved::saved_sessions,
            saved::check_saved_session,
            saved::resume_session,
            sync::sync_compare,
            sync::sync_apply,
            sync::sync_shared_files,
            web::web_links,
            web::web_address,
            web::open_web_address,
        ])
        .setup(move |app| {
            // The saved backdrop (Mica, Acrylic) shows through the page's background.
            if let Some(window) = app.get_webview_window("main")
                && let Err(err) = look.show(&window)
            {
                tracing::warn!(%err, "couldn't set the window backdrop");
            }
            let handle = app.handle().clone();
            thread::Builder::new()
                .name("session-exits".into())
                .spawn(move || {
                    loop {
                        thread::sleep(EXIT_POLL);
                        for (id, code) in handle.state::<Desktop>().sessions.take_exits() {
                            let _ = handle.emit("session-exit", SessionExit { id, code });
                        }
                    }
                })?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let desk = window.state::<Desktop>();
                let running = desk.sessions.running();
                let unsaved = desk.unsaved.load(Ordering::SeqCst);
                if (running > 0 || unsaved > 0) && !desk.quitting.load(Ordering::SeqCst) {
                    // Let the window save and ask; it calls `quit` if the user agrees.
                    api.prevent_close();
                    let _ = window.emit("confirm-quit", running);
                }
            }
        })
        .build(tauri::generate_context!());

    match app {
        Ok(app) => app.run(|handle, event| {
            if let RunEvent::Exit = event {
                handle.state::<Desktop>().sessions.close_all();
                tracing::info!("cliws-app closed");
            }
        }),
        Err(err) => {
            tracing::error!(%err, "couldn't start the window");
            eprintln!("cliws-app: {err}");
            std::process::exit(1);
        }
    }
}
