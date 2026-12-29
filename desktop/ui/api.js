// Calls into the Rust backend (desktop/src/api.rs). The only module that
// touches window.__TAURI__.

const { invoke, Channel, convertFileSrc } = window.__TAURI__.core;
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
   * pane ({kind:'shell'}, {kind:'tool', tool, profile} or {kind:'command', name}), or null for shells.
   * `commands`: saved commands to add or change ([{ name, value }], `value` is the line). `removeCommands`: names to
   * remove. Both in one go rename one, together with the panes that run it.
   */
  saveWorkspace: ({
    original = null, name, dir, folder, icon = null, color = null, layout = null, panes = null, commands = [], removeCommands = [],
  }) =>
    invoke('save_workspace', {
      original, name, dir, folder: folder ?? null, icon, color, layout, panes, commands, removeCommands,
    }),

  /**
   * What is wrong with these commands of one workspace ([{ name, value }]), before they're saved: for each one
   * { name, line }, a message or null. At most 4 characters of what looks like a secret are in it.
   */
  checkCommands: (commands) => invoke('check_commands', { commands }),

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

  /** The tabs that were open last time: [{ dir, workspace, name, layout, panes: [{ launch, name }], front }]. */
  rememberedTabs: () => invoke('remembered_tabs'),

  /** Remember these tabs in place of the ones from before. Names the user gave only, never a program's title. */
  rememberTabs: (tabs) => invoke('remember_tabs', { tabs }),

  /**
   * What can come back of remembered tabs, as things are now; it opens nothing. { tabs, missing }:
   * tabs: [{ dir, workspace, name, layout, front, panes: [{ name, start, first, gone, resume }] }], with for each pane
   * the launch to start (only ever a shell), or for one that comes back empty the launch to list first, or the profile
   * that is gone. resume: the CLI that ran there, if it can resume its saved sessions. missing: the tabs whose
   * directory is gone, as they were given.
   */
  returningTabs: (tabs) => invoke('returning_tabs', { tabs }),

  /** Show a backdrop ('none' | 'mica' | 'acrylic') now, without saving it. */
  previewBackdrop: (backdrop) => invoke('preview_backdrop', { backdrop }),
  /** Which theme the page is drawn in now: the backdrop has a dark and a light look too. */
  windowTheme: (light) => invoke('window_theme', { light }),

  /** Save { folderColor, backdrop, opacity } to config.toml and show the backdrop. */
  saveAppearance: ({ folderColor = null, backdrop, opacity }) =>
    invoke('save_appearance', { folderColor, backdrop, opacity }),

  /** The window's taskbar button: how many tabs are waiting (0: no number), and whether to flash now. */
  showWaiting: (tabs, flash) => invoke('show_waiting', { tabs, flash }),

  /** Native folder picker. Resolves to a path, or null if cancelled. */
  pickFolder: (start = null) => invoke('pick_folder', { start }),

  /**
   * { repo, branch, commit, hasUpstream, ahead, behind, staged, modified, untracked,
   *   conflicted, status, tone: 'good'|'warn'|'bad' } or null outside a repository.
   */
  gitStatus: (dir) => invoke('git_status', { dir }),

  // The review panel. `dir` is any folder in the repository; paths are from its top folder.
  // Those that change something are called only when the user clicks their button.

  /**
   * What isn't committed: { root, branch, commit, ahead, behind, conflicted, staged, unstaged, … }.
   * `unsettled`: paths that still have conflict markers. `operation`: an unfinished merge or the
   * like, { kind: 'merge' | 'rebase' | 'cherryPick' | 'revert' | 'applyMail', what, branch, step, total }, or null.
   */
  gitChanges: (dir) => invoke('git_changes', { dir }),
  /** Files changed since this branch left `base`, uncommitted ones included. */
  gitChangesSince: (dir, base) => invoke('git_changes_since', { dir, base }),
  /** Branches to compare with: { default, all }. */
  gitBases: (dir) => invoke('git_bases', { dir }),
  /**
   * One file's lines: { hunks: [{ heading, lines: [{ kind, old, new, text, cr }] }], binary, truncated, notes, key }.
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
  /** Stage, unstage or discard part of a file: { key, hunk, lines: [first, last] | null }. Ask before 'discard'. */
  gitApplyPart: (dir, path, part, action) => invoke('git_apply_part', { dir, path, part, action }),
  /** Resolves to { id, subject }. `all`: stage everything first. */
  gitCommit: (dir, message, { all = false, signoff = false } = {}) =>
    invoke('git_commit', { dir, message, options: { all, signoff } }),
  /** Take back the last commit, `id`. Resolves to its message. */
  gitUndoCommit: (dir, id) => invoke('git_undo_commit', { dir, id }),
  /** { kind: 'done' }, or { kind: 'whichRemote', remotes } when a first push needs `remote`. */
  gitPush: (dir, remote = null) => invoke('git_push', { dir, remote }),
  /** { kind: 'done' }, or { kind: 'diverged', upstream: target, ahead, behind }: nothing happened. */
  gitPull: (dir) => invoke('git_pull', { dir }),
  /** Pull, then push. The same answers as gitPull. */
  gitSync: (dir) => invoke('git_sync', { dir }),
  gitFetch: (dir, { all = false, prune = false } = {}) => invoke('git_fetch', { dir, all, prune }),

  // Branches, stash, merging (desktop/src/gitops.rs). A target is { kind: 'head' }, or
  // { kind: 'branch' | 'remote' | 'tag' | 'commit', name }. What may stop at conflicts
  // resolves to { conflicts, moved }.

  /** { current, loose, local, remote, tags, remotes: [{ name, url }] }; branches: { name, id, time, subject, upstream, worktree }. */
  gitBranches: (dir) => invoke('git_branches', { dir }),
  /**
   * Check out `target`, or a new branch `create` that starts there. `carry`: 'ask' | 'stash' | 'along'.
   * { kind: 'done', branch, conflicts }, { kind: 'blocked', files } or { kind: 'elsewhere', branch, path }.
   */
  gitSwitch: (dir, target, { create = null, carry = 'ask' } = {}) => invoke('git_switch', { dir, target, create, carry }),
  gitRenameBranch: (dir, from, to) => invoke('git_rename_branch', { dir, from, to }),
  gitDeleteBranch: (dir, name) => invoke('git_delete_branch', { dir, name }),
  /** `name`: 'origin/feat'. Ask first. */
  gitDeleteRemoteBranch: (dir, name) => invoke('git_delete_remote_branch', { dir, name }),
  /** [{ id, message, on, branch, time }], newest first. */
  gitStashes: (dir) => invoke('git_stashes', { dir }),
  /** { files, untracked, untrackedId }. */
  gitStashFiles: (dir, id) => invoke('git_stash_files', { dir, id }),
  /** `what`: 'tracked' | 'all' | 'staged'. */
  gitStash: (dir, message, what) => invoke('git_stash', { dir, message, what }),
  gitUnstash: (dir, id, drop) => invoke('git_unstash', { dir, id, drop }),
  /** Ask first. */
  gitDropStashes: (dir, ids) => invoke('git_drop_stashes', { dir, ids }),
  gitMerge: (dir, target) => invoke('git_merge', { dir, target }),
  /** How many pushed commits a rebase would make anew. */
  gitRebaseRewrites: (dir, target) => invoke('git_rebase_rewrites', { dir, target }),
  gitRebase: (dir, target) => invoke('git_rebase', { dir, target }),
  gitCherryPick: (dir, id) => invoke('git_cherry_pick', { dir, id }),
  gitRevert: (dir, id) => invoke('git_revert', { dir, id }),
  /** `kind`: an operation's. `step`: 'continue' | 'skip' | 'abort'. */
  gitStep: (dir, kind, step) => invoke('git_step', { dir, kind, step }),
  /** `keep`: 'current' | 'incoming' | 'both'. `line`: where its <<<<<<< is. `stamp`: the file's. */
  gitSettleConflict: (dir, path, line, keep, stamp) => invoke('git_settle_conflict', { dir, path, line, keep, stamp }),
  /** Ask first. */
  gitSettleFile: (dir, path, keep) => invoke('git_settle_file', { dir, path, keep }),
  gitAddTag: (dir, name, message, at = null) => invoke('git_add_tag', { dir, name, message, at }),
  gitDeleteTag: (dir, name) => invoke('git_delete_tag', { dir, name }),
  gitPushTag: (dir, remote, name) => invoke('git_push_tag', { dir, remote, name }),
  gitDeleteRemoteTag: (dir, remote, name) => invoke('git_delete_remote_tag', { dir, remote, name }),
  gitAddRemote: (dir, name, url) => invoke('git_add_remote', { dir, name, url }),
  gitRemoveRemote: (dir, name) => invoke('git_remove_remote', { dir, name }),
  gitInit: (dir) => invoke('git_init', { dir }),

  /** { all: [{ path, branch, commit, main, current, missing, changed, ahead, behind }], folder }. */
  gitWorktrees: (dir) => invoke('git_worktrees', { dir }),
  /**
   * What a new worktree would get besides what's in git, or null when the repository has no .worktreeinclude:
   * { files, bytes, large, logins, outside, other }. All but `bytes` and `large` are { count, first: [names] };
   * the last three are left out.
   */
  worktreeFiles: (dir) => invoke('worktree_files', { dir }),
  /**
   * Make a worktree, saved as `workspace` if given (looking `like` another one). `copy`: with those files.
   * → { dir, workspace, copied: null | { files, bytes, kept, failed, problem: null | text } }
   */
  addWorktree: (dir, { path, branch, base = null, workspace = null, like = null, copy = false }) =>
    invoke('add_worktree', { dir, path, branch, base, workspace, like, copy }),
  /** Remove a worktree's folder. Resolves to the names of the workspaces forgotten with it. */
  removeWorktree: (dir, path) => invoke('remove_worktree', { dir, path }),

  // The Files view. `dir` is the directory it shows, `path` a path in it with '/'. The backend
  // refuses anything outside `dir`, and every CLI's login files.

  /**
   * What's in some directories ('' is `dir` itself), in the order asked:
   * [{ path, entries: [{ name, path, dir, ignored }], more, error }]. `compact`: a chain of
   * directories with nothing else in them is one entry ('a/b/c').
   */
  fileList: (dir, paths, compact = true) => invoke('file_list', { dir, paths, compact }),
  /**
   * What git knows: { prefix, files: [{ path, mark, kind, staged, unstaged }] } or null outside a
   * repository. mark: 'new' | 'modified' | 'staged' | 'conflicted'. `prefix` + path is the
   * path for gitStage and friends.
   */
  fileMarks: (dir) => invoke('file_marks', { dir }),
  /**
   * { file, stamp, size, kind: 'text' | 'binary' | 'large', text, eol: 'lf' | 'crlf' | 'mixed' | 'none',
   *   bom, readOnly }. `file`: its full path; `stamp`: another one whenever it changes on disk;
   * `readOnly`: why it can't be saved, or null.
   */
  fileRead: (dir, path) => invoke('file_read', { dir, path }),
  /** The stamps of some files now; null for one that's gone. */
  fileStamps: (dir, paths) => invoke('file_stamps', { dir, paths }),
  /**
   * Write `text` if the file still has `stamp` (null: write whatever is there now).
   * Resolves to { saved, stamp }; saved is false, and nothing written, when it had changed
   * (stamp is then what's there now, null if it's gone).
   */
  fileSave: (dir, path, { text, bom = false, stamp = null }) => invoke('file_save', { dir, path, text, bom, stamp }),
  /** New file or directory. Never replaces one. */
  fileCreate: (dir, path, isDir = false) => invoke('file_create', { dir, path, isDir }),
  /** Rename or move. Never replaces anything. */
  fileRename: (dir, from, to) => invoke('file_rename', { dir, from, to }),
  /** To the Recycle Bin. Ask first. */
  fileDelete: (dir, path) => invoke('file_delete', { dir, path }),
  /** Throw away the unstaged changes of one file; a new one is deleted. Ask first. */
  fileDiscard: (dir, path) => invoke('file_discard', { dir, path }),
  /** Save a dropped file (a Uint8Array) as a new one. */
  fileImport: (dir, path, bytes) =>
    invoke('file_import', bytes, { headers: { 'x-dir': encodeURIComponent(dir), 'x-path': encodeURIComponent(path) } }),
  /** Put a file or directory on the clipboard, for filePaste or File Explorer. */
  fileCopy: (dir, path) => invoke('file_copy', { dir, path }),
  /**
   * Copy the files on the clipboard into the directory `into`, whatever program they were copied in. Never replaces
   * one: a taken name gets a number. Resolves to { made: [path], problem }: the copies, and what isn't there and why,
   * or null.
   */
  filePaste: (dir, into) => invoke('file_paste', { dir, into }),
  /** Show it in File Explorer. */
  fileReveal: (dir, path) => invoke('file_reveal', { dir, path }),
  /** A URL for <img> or <video>, which the backend allows for this one file. `pdf`: for a frame, only a real PDF. */
  fileUrl: async (dir, path, stamp = '', { pdf = false } = {}) => {
    const file = await invoke('file_allow', { dir, path, pdf });
    return `${convertFileSrc(file)}?v=${encodeURIComponent(stamp)}`;
  },
  /** Files whose path contains every word of `query`: { files: [path], more }. */
  fileFind: (dir, query) => invoke('file_find', { dir, query }),
  /**
   * Search in the files: { files: [{ path, lines: [{ line, start, end, text }] }], more }.
   * start / end: where the first match is in `text`, in UTF-16 units. `inside`: only in this directory ('' everywhere).
   */
  fileSearch: (dir, { text, regex = false, matchCase = false, inside = '' }) =>
    invoke('file_search', { dir, query: { text, regex, matchCase, dir: inside } }),
  /**
   * The files that one line of a program's output names, for a program started in `dir`:
   * [{ start, end, path, line, column }]. start / end: where in `text`, in UTF-16 units. line / column: or null.
   */
  outputLinks: (dir, text) => invoke('output_links', { dir, text }),
  /** The web addresses in one line of a program's output: [{ start, end }], in UTF-16 units. */
  webLinks: (text) => invoke('web_links', { text }),
  /**
   * What opens for an address as a program wrote it: { address, host: [start, end], signsIn, letters }.
   * address: all of it, in plain ASCII. host: where it leads, by its place in `address`. signsIn: a user name stands
   * before the host. letters: the host as it reads, when it has others than a-z, or null.
   */
  webAddress: (text) => invoke('web_address', { text }),
  /** Open an `address` from `webAddress` in the user's browser. Only when they picked that. */
  openWebAddress: (address) => invoke('open_web_address', { address }),
  /** The file in the last commit: { text } (null: not text), or null when it isn't in there. */
  fileCommitted: (dir, path) => invoke('file_committed', { dir, path }),
  /** The same as an ArrayBuffer, for pictures (empty when it isn't in there). */
  fileCommittedBytes: (dir, path) => invoke('file_committed_bytes', { dir, path }),
  /** Who last changed a line: { id, author, time, subject } (time in seconds), or null when nobody committed it yet. */
  fileBlame: (dir, path, line) => invoke('file_blame', { dir, path, line }),
  /**
   * Rows of a CSV or TSV file: { stamp, delimiter: ',' | ';' | '\t', rows: [[cell]], from, total, columns, readOnly }.
   * `delimiter`: null to recognize it.
   */
  tableRead: (dir, path, { delimiter = null, from = 0, count = 5000 } = {}) =>
    invoke('table_read', { dir, path, delimiter, from, count }),
  /**
   * Change a table and nothing else in the file. `edits`, one after the other: { kind: 'cell', row, column, value },
   * { kind: 'insertRow' | 'deleteRow', row } or { kind: 'insertColumn' | 'deleteColumn', column }.
   * All of them are written, or none. Resolves like fileSave.
   */
  tableEdit: (dir, path, { delimiter, stamp, edits }) => invoke('table_edit', { dir, path, delimiter, stamp, edits }),
  /** How many documents have edits that aren't saved: closing the window then asks the page first. */
  filesUnsaved: (count) => invoke('files_unsaved', { count }),

  // Saved sessions: the conversations the CLIs keep on disk (desktop/src/saved.rs). Titles are untrusted text, and
  // nothing here may save or log one.

  /** Read the CLIs' files, once when a list opens. Can take seconds the first time. */
  readSavedSessions: () => invoke('read_saved_sessions'),
  /**
   * Those that `query` finds in what was read, latest first: { items: [{ tool, label, id, title, dir, used }], more }.
   * `label`: "claude", or with the profiles it belongs to: "claude:work". `dir`: only those of this directory and what
   * is inside it; null: of every one. `tool`: only that CLI's, with any profile; null: every one's.
   */
  savedSessions: (query, dir = null, tool = null) => invoke('saved_sessions', { query, dir, tool }),
  /**
   * { launch, dir, mayBeRunning } of one as it is now. Rejects when something it needs is missing, and when several
   * profiles share it: then the message has a line with a command for each. Starts nothing.
   */
  checkSavedSession: (tool, label, id) => invoke('check_saved_session', { tool, label, id }),

  /**
   * Config sync: compare the shared files with each CLI's own, or with one profile's in its own config directory. Writes
   * nothing. { id, comparison }: null without shared files, else { tools: [{ name, skipped, files: [{ path, isNew,
   * lines: [[sign, text]] }], commands, allCommands, notes, left }], profiles, shell, canApply }. `commands` are those
   * that weren't shown before, { lines, notes }. Rejects when a shared file can't be used, such as one with a key in it.
   */
  syncCompare: (profile = null) => invoke('sync_compare', { profile }),
  /**
   * Write the comparison `id`, as far as nothing changed since, and remember that its commands were shown. They are
   * never run. { written, left, backup }: `left` says what wasn't written and why. Rejects when nothing was.
   */
  syncApply: (id) => invoke('sync_apply', { id }),
  /** Make the shared files that aren't there yet. Resolves to their directory. */
  syncSharedFiles: () => invoke('sync_shared_files'),

  /**
   * Start a session. `launch` is {kind:'shell'}, {kind:'tool', tool, profile} or {kind:'command', name}.
   * With `resume`, the id of a saved session of that tool, it goes on with that one, in its own directory: ask
   * `checkSavedSession` first whether it may still be running.
   * `onOutput(Uint8Array)` receives everything the program prints, in order.
   * Resolves to the session id; rejects with an error string.
   */
  openSession: ({ dir, workspace = null, launch, rows, cols, onOutput }) => {
    const output = new Channel();
    output.onmessage = (data) => onOutput(new Uint8Array(data));
    if (launch.resume) {
      return invoke('resume_session', { launch, id: launch.resume, workspace, rows, cols, output });
    }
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
  /** fn(address) when a link, such as one in a PDF, would have replaced the whole window. It's what the file says. */
  onLinkRefused: (fn) => listen('link-refused', (event) => fn(event.payload)),

  /** Where the pointer is on the page, { x, y }, also over a frame that keeps its clicks to itself. */
  pointer: async () => {
    const { cursorPosition, getCurrentWindow } = window.__TAURI__.window;
    const [pointer, page] = await Promise.all([cursorPosition(), getCurrentWindow().innerPosition()]);
    return { x: (pointer.x - page.x) / window.devicePixelRatio, y: (pointer.y - page.y) / window.devicePixelRatio };
  },
};
