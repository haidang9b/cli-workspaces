// Calls into the Rust backend (desktop/src/api.rs). The only module that
// touches window.__TAURI__.

const { invoke, Channel } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

export const api = {
  /** { version: '0.2.0', commit: '48cf6cb' | '48cf6cb-dirty' | '' }. */
  about: () => invoke('about'),

  /** Workspaces, tools, profiles, icons, colors and more. See README.md. */
  overview: () => invoke('overview'),

  /**
   * Create (original = null) or edit a workspace. Rejects with an error string.
   * `folder`: the sidebar folder it's in ('work/clients'), or null for the top level; always
   * send it, null moves the workspace out of its folder.
   * `layout`: a layout id ('single', 'columns', 'rows', 'main-side', 'grid'), or null to
   * leave the saved layout as it is (none for a new workspace). `panes`: one launch per
   * pane ({kind:'shell'} or {kind:'tool', tool, profile}), or null for shells.
   */
  saveWorkspace: ({ original = null, name, dir, folder, icon = null, color = null, layout = null, panes = null }) =>
    invoke('save_workspace', { original, name, dir, folder: folder ?? null, icon, color, layout, panes }),

  /** Forget a workspace. The folder itself is never touched. */
  removeWorkspace: (name) => invoke('remove_workspace', { name }),

  /** Put a workspace in a sidebar folder, or at the top level with null. */
  moveWorkspace: (name, folder) => invoke('move_workspace', { name, folder: folder ?? null }),

  /**
   * Create (original = null) or rename / move a sidebar folder and set its own color
   * (null: inherit). `path` is 'work/clients'. Resolves to the path as saved.
   */
  saveFolder: ({ original = null, path, color = null }) => invoke('save_folder', { original, path, color }),

  /** Remove a sidebar folder; its contents move up. Resolves to { workspaces, folders, into }. */
  removeFolder: (path) => invoke('remove_folder', { path }),

  /** Forget a folder from the recently opened ones (the folder itself is untouched). */
  forgetDir: (dir) => invoke('forget_dir', { dir }),

  /** Show a backdrop ('none' | 'mica' | 'acrylic') now, without saving it. */
  previewBackdrop: (backdrop) => invoke('preview_backdrop', { backdrop }),

  /** Save { folderColor, backdrop, opacity } to config.toml and show the backdrop. */
  saveAppearance: ({ folderColor = null, backdrop, opacity }) =>
    invoke('save_appearance', { folderColor, backdrop, opacity }),

  /** Native folder picker. Resolves to a path, or null if cancelled. */
  pickFolder: (start = null) => invoke('pick_folder', { start }),

  /**
   * { repo, branch, commit, hasUpstream, ahead, behind, staged, modified, untracked,
   *   conflicted, status, tone: 'good'|'warn'|'bad' } or null outside a repository.
   */
  gitStatus: (dir) => invoke('git_status', { dir }),

  // The review panel. `dir` is any folder in the repository; paths are from its top folder.
  // Those that change something are called only when the user clicks their button.

  /** What isn't committed: { root, branch, commit, ahead, behind, conflicted, staged, unstaged, … }. */
  gitChanges: (dir) => invoke('git_changes', { dir }),
  /** Files changed since this branch left `base`, uncommitted ones included. */
  gitChangesSince: (dir, base) => invoke('git_changes_since', { dir, base }),
  /** Branches to compare with: { default, all }. */
  gitBases: (dir) => invoke('git_bases', { dir }),
  /**
   * One file's lines: { hunks: [{ heading, lines: [{ kind, old, new, text, cr }] }], binary, truncated, notes }.
   * `source`: { kind: 'unstaged' | 'staged' | 'untracked' | 'conflicted' }, { kind: 'branch', base }
   * or { kind: 'commit', id }.
   */
  gitDiff: (dir, source, path, oldPath = null) => invoke('git_diff', { dir, source, path, oldPath }),
  /** { key, commits, lanes, more, changed }, or null when nothing changed since the key `known`. */
  gitHistory: (dir, all, limit, known = null) => invoke('git_history', { dir, all, limit, known }),
  gitCommitDetail: (dir, id) => invoke('git_commit_detail', { dir, id }),
  gitStage: (dir, paths) => invoke('git_stage', { dir, paths }),
  gitUnstage: (dir, paths) => invoke('git_unstage', { dir, paths }),
  /** Throws unstaged changes away. Ask first. */
  gitDiscard: (dir, paths) => invoke('git_discard', { dir, paths }),
  /** Resolves to { id, subject }. */
  gitCommit: (dir, message) => invoke('git_commit', { dir, message }),
  gitPush: (dir) => invoke('git_push', { dir }),
  gitPull: (dir) => invoke('git_pull', { dir }),
  gitFetch: (dir) => invoke('git_fetch', { dir }),
  /** { all: [{ path, branch, commit, main, current, missing, changed, ahead, behind }], folder }. */
  gitWorktrees: (dir) => invoke('git_worktrees', { dir }),
  /** Make a worktree, saved as `workspace` if given (looking `like` another one). → { dir, workspace } */
  addWorktree: (dir, { path, branch, base = null, workspace = null, like = null }) =>
    invoke('add_worktree', { dir, path, branch, base, workspace, like }),
  /** Remove a worktree's folder. Resolves to the names of the workspaces forgotten with it. */
  removeWorktree: (dir, path) => invoke('remove_worktree', { dir, path }),

  /**
   * Start a session. `launch` is {kind:'shell'} or {kind:'tool', tool, profile}.
   * `onOutput(Uint8Array)` receives everything the program prints, in order.
   * Resolves to the session id; rejects with an error string.
   */
  openSession: ({ dir, workspace = null, launch, rows, cols, onOutput }) => {
    const output = new Channel();
    output.onmessage = (data) => onOutput(new Uint8Array(data));
    return invoke('open_session', { dir, workspace, launch, rows, cols, output });
  },

  /** Keys typed by the user, as xterm.js encoded them. */
  write: (id, data) => invoke('write_session', { id, data }),
  /** Raw bytes from xterm.js's onBinary. */
  writeBytes: (id, bytes) => invoke('write_session_bytes', { id, data: Array.from(bytes) }),
  resize: (id, rows, cols) => invoke('resize_session', { id, rows, cols }),
  /** End a session (if still running) and forget it. */
  close: (id) => invoke('close_session', { id }),
  /** End sessions left over from before a page reload. */
  resetSessions: () => invoke('reset_sessions'),
  /** End every session and close the app. */
  quit: () => invoke('quit'),

  /** fn({ id, code }) when a session's program ends. Returns a promise of an unlisten fn. */
  onSessionExit: (fn) => listen('session-exit', (event) => fn(event.payload)),
  /** fn(runningCount) when the user closes the window while sessions are running. */
  onConfirmQuit: (fn) => listen('confirm-quit', (event) => fn(event.payload)),
};
