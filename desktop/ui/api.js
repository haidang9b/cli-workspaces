// Calls into the Rust backend (desktop/src/api.rs). The only module that
// touches window.__TAURI__.

const { invoke, Channel } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

export const api = {
  /** Workspaces, tools, profiles, icons, colors and more. See README.md. */
  overview: () => invoke('overview'),

  /** Create (original = null) or edit a workspace. Rejects with an error string. */
  saveWorkspace: ({ original = null, name, dir, icon = null, color = null }) =>
    invoke('save_workspace', { original, name, dir, icon, color }),

  /** Forget a workspace. The folder itself is never touched. */
  removeWorkspace: (name) => invoke('remove_workspace', { name }),

  /** Native folder picker. Resolves to a path, or null if cancelled. */
  pickFolder: (start = null) => invoke('pick_folder', { start }),

  /** { repo, status, tone: 'good'|'warn'|'bad' } or null outside a repository. */
  gitStatus: (dir) => invoke('git_status', { dir }),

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
