// One tab's terminal: an xterm.js view joined to one backend session (a real
// program in a ConPTY pseudo-terminal, see desktop/src/sessions.rs).
//
// Hard rule: CLI Workspaces never types into a session. The only bytes this module
// sends with api.write / api.writeBytes come from xterm.js's onData / onBinary:
// keys the user pressed, the user's pastes, and xterm.js's own standard answers
// to terminal queries (ConPTY asks for the cursor position at startup and waits
// for the answer, so onData is wired before any output can arrive).

import { FindBar } from './findbar.js';
import { askFocus } from './focus.js';
import { hasNews } from './news.js';
import { OutputLinks } from './outputlinks.js';

/** Output newer than this many ms counts as "busy"; older unseen output as "waiting". */
export const QUIET_MS = 1500;

/** Input typed while a session is still starting is kept (up to this many chars) and sent once it runs. */
const PENDING_LIMIT = 1024 * 1024;

/** How long restart() waits for xterm.js to finish drawing the old session's output. */
const DRAIN_TIMEOUT_MS = 1000;

const FONT_FAMILY = '"Cascadia Mono", "Cascadia Code", Consolas, "Courier New", monospace';

/** The same background as --bg in theme.css. Light has darker colors, so that they can be read on white. */
const DARK = {
  background: '#0f1013',
  foreground: '#dcdee3',
  cursor: '#34c8b6',
  cursorAccent: '#0f1013',
  selectionBackground: 'rgba(52, 200, 182, 0.28)',
  selectionInactiveBackground: 'rgba(139, 145, 156, 0.25)',
  scrollbarSliderBackground: 'rgba(139, 145, 156, 0.22)',
  scrollbarSliderHoverBackground: 'rgba(139, 145, 156, 0.38)',
  scrollbarSliderActiveBackground: 'rgba(139, 145, 156, 0.5)',
  overviewRulerBorder: 'rgba(0, 0, 0, 0)', // else a line down the right edge and along the bottom
  black: '#20232a',
  red: '#e06c75',
  green: '#98c379',
  yellow: '#e5c07b',
  blue: '#61afef',
  magenta: '#c678dd',
  cyan: '#56b6c2',
  white: '#c8ccd4',
  brightBlack: '#7a818e',
  brightRed: '#ff8a93',
  brightGreen: '#b5e48c',
  brightYellow: '#f4d58d',
  brightBlue: '#8ccaff',
  brightMagenta: '#dda4f0',
  brightCyan: '#7fd8e3',
  brightWhite: '#f3f4f6',
};

const LIGHT = {
  background: '#ffffff',
  foreground: '#24262d',
  cursor: '#0c7d70',
  cursorAccent: '#ffffff',
  selectionBackground: 'rgba(12, 125, 112, 0.2)',
  selectionInactiveBackground: 'rgba(90, 96, 110, 0.18)',
  scrollbarSliderBackground: 'rgba(90, 96, 110, 0.22)',
  scrollbarSliderHoverBackground: 'rgba(90, 96, 110, 0.36)',
  scrollbarSliderActiveBackground: 'rgba(90, 96, 110, 0.48)',
  overviewRulerBorder: 'rgba(0, 0, 0, 0)',
  black: '#24262d',
  red: '#c22f3b',
  green: '#1c7c3a',
  yellow: '#8a6100',
  blue: '#1b62c4',
  magenta: '#9333b8',
  cyan: '#0b7285',
  white: '#6b6f7a',
  brightBlack: '#5d616c',
  brightRed: '#d43c48',
  brightGreen: '#23934a',
  brightYellow: '#a37400',
  brightBlue: '#2b78e0',
  brightMagenta: '#a84ad0',
  brightCyan: '#0e8a9f',
  brightWhite: '#3d404a',
};

/**
 * On white, xterm.js darkens what a program draws too light to read, as programs do that expect a dark terminal.
 * On a dark background programs know what they do: 1 leaves every color as it is.
 */
const LIGHT_CONTRAST = 4.5;

/** Sessions with an xterm, so a change of the window's opacity or theme reaches all of them. */
const live = new Set();
/** Whether the window is see-through (a backdrop with opacity below 100%). */
let seeThrough = false;
let light = false;

/** The terminal theme: without a background of its own when see-through, so the pane's shows. */
function themeFor(clear) {
  const colors = light ? LIGHT : DARK;
  return clear ? { ...colors, background: `${colors.background}00` } : { ...colors };
}

/** Call when the window is drawn in another theme: 'dark' or 'light'. */
export function setTerminalTheme(theme) {
  light = theme === 'light';
  for (const session of live) session._applyLook();
}

/**
 * Call when the window's backdrop or opacity changes. See-through terminals draw no
 * background of their own (the pane's translucent one shows); otherwise they stay opaque,
 * which keeps text rendering at its best.
 */
export function setSeeThrough(on) {
  seeThrough = Boolean(on);
  for (const session of live) session._applyLook();
}

/** How wide `columns` characters are at a text size, in px. No terminal has to be open for it. */
export function columnsWidth(columns, fontSize) {
  const context = document.createElement('canvas').getContext('2d');
  context.font = `${fontSize}px ${FONT_FAMILY}`;
  return Math.ceil(context.measureText('0'.repeat(columns)).width);
}

// Session states:
//   new         not started (or the first start failed)
//   starting    api.openSession in flight: input is buffered, output is shown
//   running     backend id known: input goes straight to the program
//   exited      the program ended: exit bar shown, input dropped (Enter restarts)
//   restarting  waiting for the old output to finish drawing: input dropped
//   closed      close() was called: everything is ignored

export class TerminalSession {
  /**
   * @param {object} options
   * @param {object} options.api            the `api` object from api.js
   * @param {HTMLElement} options.pane      the tab's `.terminal-pane` (in the DOM, owned by tabs.js)
   * @param {string} options.dir            folder to start in
   * @param {string|null} options.workspace workspace name, or null
   * @param {object} options.launch         { kind: 'shell' }, { kind: 'tool', tool, profile } or { kind: 'command', name }
   * @param {number} options.fontSize       px
   * @param {number|null} options.windowsBuild  Windows build number, or null
   * @param {string[]} options.asides  how the notes start that a tool writes by itself: no reason to say it waits
   * @param {(code: number) => void} [options.onExit]       the program ended
   * @param {() => void} [options.onCloseRequest]           the close button in the exit bar
   * @param {string} [options.closeLabel]                   its text: 'Close tab' (default) or 'Close pane'
   * @param {(title: string) => void} [options.onTitle]     the program set its title ('' after a restart)
   * @param {(file: object) => void} [options.onOpenFile]   Ctrl+click on a path: { path in `dir`, line, column }
   * @param {(address: string, at: { x, y }) => void} [options.onWebAddress]  Ctrl+click on a web address, as the
   *   program wrote it
   */
  constructor({
    api, pane, dir, workspace = null, launch, fontSize = 14, windowsBuild = null, asides = [],
    onExit, onCloseRequest, onTitle, onOpenFile, onWebAddress, closeLabel = 'Close tab',
  }) {
    this._api = api;
    this._pane = pane;
    this._dir = dir;
    this._workspace = workspace ?? null;
    this._launch = launch;
    this._fontSize = fontSize;
    this._windowsBuild = windowsBuild;
    this._asides = asides;
    this._onExit = onExit;
    this._onCloseRequest = onCloseRequest;
    this._onTitle = onTitle;
    this._onOpenFile = onOpenFile;
    this._onWebAddress = onWebAddress;
    this._closeLabel = closeLabel;

    this._state = 'new';
    this._id = null;
    this._exitCode = null;
    this._title = '';
    // Each backend session gets a new generation number; output callbacks and
    // pending opens from an older generation (before a restart or close) are ignored.
    this._gen = 0;
    this._pending = [];
    this._pendingSize = 0;
    this._backendRows = 0;
    this._backendCols = 0;

    this._lastOutput = 0;
    this._lastSeen = 0;
    this._bellUnseen = false;
    this._seenLines = []; // the screen as the user last saw it, before what came since
    this._news = null; // whether the screen has something else to say: null until someone asks

    this._term = null;
    this._fitAddon = null;
    this._webgl = null;
    this._webglFailed = false; // it couldn't start, or lost its context: not tried again
    this._mount = null;
    this._exitBar = null;
    this._exitText = null;
    this._closeButton = null;
    this._findBar = null;
    this._disposables = [];
    this._domListeners = [];
  }

  // ---- public API -------------------------------------------------------

  /** Backend session id, or null before start (and while restarting). */
  get sessionId() {
    return this._id;
  }

  /** Exit code of the program, or null while it runs (or hasn't started). */
  get exitCode() {
    return this._exitCode;
  }

  /** True from start() until the program exits (also while a restart is starting). */
  get running() {
    return this._state === 'starting' || this._state === 'running' || this._state === 'restarting';
  }

  /** Last title the program set (OSC 0/2), or ''. */
  get title() {
    return this._title;
  }

  /**
   * Create the terminal (once), fit it and start the backend session.
   * The pane must be visible. Throws Error(message) when the session can't start.
   * Resolves quietly if close() was called in the meantime.
   */
  async start() {
    if (this._state === 'closed') throw new Error('This tab was closed.');
    if (this._state !== 'new') return;
    this._createTerminal();
    const gen = ++this._gen;
    try {
      await this._open(gen);
    } catch (err) {
      if (this._state !== 'closed') this._state = 'new';
      throw err;
    }
  }

  show() {
    this._pane.hidden = false;
    if (!this._term) return;
    this._applyFontSize();
    this.fit();
    this._findBar?.lookAgain();
    this.focus();
  }

  hide() {
    this._pane.hidden = true;
  }

  focus() {
    if (this._findBar?.hasKeyboard) return; // what is typed there is never for the program
    if (this._term && this._state !== 'closed') this._term.focus();
  }

  /** Find in what the terminal still has: opens the find bar, or gives the open one the keyboard. */
  find() {
    if (!this._term) return;
    this._findBar ??= new FindBar({
      term: this._term,
      host: this._mount,
      onClose: () => {
        this._findBar = null;
        this.focus();
      },
    });
    this._findBar.focus();
  }

  /** Fit the terminal to the pane (only when visible); tells the backend when rows/cols change. */
  fit() {
    const term = this._term;
    if (!term || !this._fitAddon || !this._isVisible()) return;
    let dims;
    try {
      dims = this._fitAddon.proposeDimensions();
    } catch {
      return;
    }
    if (!dims || !Number.isFinite(dims.cols) || !Number.isFinite(dims.rows)) return;
    if (dims.cols === term.cols && dims.rows === term.rows) return;
    // Resizes the terminal; term.onResize then passes the new size to the backend.
    this._fitAddon.fit();
  }

  /** Text of the exit bar's close button: 'Close tab', or 'Close pane' in a split tab. */
  setCloseLabel(label) {
    this._closeLabel = String(label);
    if (this._closeButton) this._closeButton.textContent = this._closeLabel;
  }

  /** The workspace has another name now. A saved command is looked up in it at the next restart. */
  setWorkspace(name) {
    this._workspace = name;
  }

  /** What it runs has another name now (a saved command): that one starts at the next restart. */
  setLaunch(launch) {
    this._launch = launch;
  }

  setFontSize(px) {
    const size = Number(px);
    if (!Number.isFinite(size) || size <= 0) return;
    this._fontSize = size;
    // A hidden terminal can't measure its font, so hidden tabs pick it up in show().
    if (this._term && this._isVisible()) {
      this._applyFontSize();
      this.fit();
    }
  }

  /**
   * After the program exited: clear the terminal and start the same launch again,
   * in the same xterm. Throws Error(message) when it can't start (the exit bar
   * then shows the message and offers Restart again).
   */
  async restart() {
    if (this._state !== 'exited' || !this._term) return;
    const mayFocus = askFocus();
    const term = this._term;
    const previousCode = this._exitCode;
    const oldId = this._id;

    const gen = ++this._gen; // from here on, output from the old session is ignored
    this._state = 'restarting';
    this._id = null;
    this._exitCode = null;
    this._pending = [];
    this._pendingSize = 0;
    this._hideExitBar();
    if (oldId !== null) ignoreFailure(() => this._api.close(oldId)); // the backend forgets the old session

    // Let xterm.js finish parsing what the old session already sent, so none of
    // it lands on the fresh screen (reset() doesn't drop queued writes).
    await drainWrites(term);
    if (gen !== this._gen) return; // closed meanwhile

    term.reset(); // clears screen and scrollback, and the old program's modes
    setUnicode11(term);
    this._setTitle('');
    this._bellUnseen = false;
    this._lastOutput = 0;

    try {
      await this._open(gen);
    } catch (err) {
      if (gen !== this._gen) return;
      this._state = 'exited';
      this._exitCode = previousCode;
      this._showExitBar(`Couldn't restart: ${err.message}`);
      throw err;
    }
    if (gen === this._gen && this._isVisible() && mayFocus()) this.focus();
  }

  /** Follow the window's theme and see-through setting. */
  _applyLook() {
    const term = this._term;
    if (!term || this._state === 'closed') return;
    try {
      term.options.allowTransparency = seeThrough;
      term.options.minimumContrastRatio = light ? LIGHT_CONTRAST : 1;
      term.options.theme = themeFor(seeThrough);
    } catch (err) {
      console.warn('look of a terminal', err);
    }
    this._chooseRenderer();
  }

  /**
   * WebGL, except for dark text on a see-through background: it blends that so thin that dim text is gone.
   * There xterm.js's own DOM renderer draws, which is slower but right.
   */
  _chooseRenderer() {
    const wanted = !(light && seeThrough) && !this._webglFailed;
    if (wanted === Boolean(this._webgl)) return;
    if (!wanted) {
      this._dropWebgl();
      return;
    }
    try {
      const webgl = new globalThis.WebglAddon.WebglAddon();
      webgl.onContextLoss(() => {
        this._webglFailed = true;
        if (this._webgl === webgl) this._dropWebgl();
      });
      this._term.loadAddon(webgl);
      this._webgl = webgl;
    } catch (err) {
      this._webglFailed = true;
      console.warn('WebGL renderer unavailable, using the DOM renderer', err);
    }
  }

  /** xterm.js goes on with its DOM renderer. */
  _dropWebgl() {
    const webgl = this._webgl;
    this._webgl = null;
    try {
      webgl?.dispose();
    } catch {
      // already disposed
    }
  }

  /** End the backend session (if any) and dispose the terminal. Safe to call twice. */
  close() {
    if (this._state === 'closed') return;
    const id = this._id;
    this._state = 'closed';
    this._gen++;
    this._id = null;
    this._pending = [];
    this._pendingSize = 0;
    if (id !== null) ignoreFailure(() => this._api.close(id)); // it may be gone already
    live.delete(this);
    this._findBar?.dispose();
    this._findBar = null;

    for (const disposable of this._disposables) {
      try {
        disposable.dispose();
      } catch {
        // already disposed
      }
    }
    this._disposables = [];
    for (const [target, type, fn, opts] of this._domListeners) target.removeEventListener(type, fn, opts);
    this._domListeners = [];

    this._hideExitBar();
    this._dropWebgl();
    if (this._term) {
      try {
        this._term.dispose();
      } catch {
        // already disposed
      }
      this._term = null;
    }
    this._fitAddon = null;
  }

  /** tabs.js calls this on the session-exit event for this session's id. */
  handleExit(code) {
    if (this._state !== 'running') return;
    this._state = 'exited';
    this._exitCode = Number.isFinite(code) ? code : -1;
    this._pending = [];
    this._pendingSize = 0;
    this._showExitBar(Number.isFinite(code) ? `Process exited with code ${code}` : 'Process exited');
    if (this._onExit) {
      try {
        this._onExit(this._exitCode);
      } catch (err) {
        console.error('onExit failed', err);
      }
    }
  }

  /** { cols, rows } of the terminal, or null without one, for diagnostics. */
  get size() {
    return this._term && { cols: this._term.cols, rows: this._term.rows };
  }

  /** The visible screen as plain text (trailing spaces trimmed), for diagnostics. */
  screenText() {
    return this._lines(this._term?.buffer.active.viewportY).join('\n').replace(/\n+$/, '');
  }

  /** The lines of a whole screen from line `top` of the buffer: by default where the program writes. */
  _lines(top = this._term?.buffer.active.baseY) {
    const term = this._term;
    if (!term) return [];
    return Array.from({ length: term.rows }, (_, y) => term.buffer.active.getLine(top + y)?.translateToString(true) ?? '');
  }

  /**
   * 'waiting': a bell, or something new on the screen since more than QUIET_MS, not seen yet.
   * 'busy': the same within the last QUIET_MS. 'seen': nothing new, also when the program drew what was there again.
   * `now` is Date.now() (milliseconds since the epoch).
   */
  activity(now = Date.now()) {
    if (this._bellUnseen) return 'waiting';
    if (this._lastOutput <= this._lastSeen) return 'seen';
    this._news ??= hasNews(this._seenLines, this._lines(), this._asides);
    if (!this._news) return 'seen';
    return now - this._lastOutput < QUIET_MS ? 'busy' : 'waiting';
  }

  /** The user has seen this tab as of `now` (Date.now()). */
  markSeen(now = Date.now()) {
    this._lastSeen = Math.max(this._lastSeen, now);
    this._bellUnseen = false;
  }

  // ---- internals --------------------------------------------------------

  _createTerminal() {
    if (this._term) return;
    const Terminal = globalThis.Terminal;
    const Fit = globalThis.FitAddon && globalThis.FitAddon.FitAddon;
    if (typeof Terminal !== 'function' || typeof Fit !== 'function') {
      throw new Error('The terminal component (xterm.js) did not load.');
    }

    let mount = this._pane.querySelector(':scope > .xterm-mount');
    if (!mount) {
      mount = document.createElement('div');
      mount.className = 'xterm-mount';
      this._pane.prepend(mount);
    }
    // Layout essentials (style.css styles the rest): a flex child that can
    // shrink, so fitting can make the terminal smaller as well as larger.
    mount.style.flex = '1 1 0';
    mount.style.minHeight = '0';
    mount.style.minWidth = '0';
    mount.style.overflow = 'hidden';
    this._mount = mount;

    const options = {
      fontFamily: FONT_FAMILY,
      fontSize: this._fontSize,
      lineHeight: 1.1,
      cursorBlink: true,
      scrollback: 10000,
      allowProposedApi: true,
      allowTransparency: seeThrough,
      minimumContrastRatio: light ? LIGHT_CONTRAST : 1,
      theme: themeFor(seeThrough),
      // OSC 8 hyperlinks: the default handler would open the URL in a browser window. A program's
      // output shouldn't open anything: OutputLinks sets one that asks for a Ctrl+click.
      linkHandler: { activate() {}, allowNonHttpProtocols: false },
    };
    if (this._windowsBuild) {
      options.windowsPty = { backend: 'conpty', buildNumber: this._windowsBuild };
    }
    const term = new Terminal(options);
    this._term = term;
    live.add(this);

    this._fitAddon = new Fit();
    term.loadAddon(this._fitAddon);
    try {
      term.loadAddon(new globalThis.Unicode11Addon.Unicode11Addon());
      setUnicode11(term);
    } catch (err) {
      console.warn('Unicode 11 widths unavailable', err);
    }

    // Input first: these must be in place before any output can arrive.
    this._disposables.push(
      term.onData((data) => this._input(data, false)),
      term.onBinary((data) => this._input(data, true)),
      term.onTitleChange((title) => this._setTitle(title)),
      term.onBell(() => {
        if (this._state === 'starting' || this._state === 'running') this._bellUnseen = true;
      }),
      term.onResize(() => this._syncBackendSize()),
    );
    term.attachCustomKeyEventHandler((event) => this._handleKey(event));

    term.open(mount);

    this._chooseRenderer();

    this._disposables.push(
      new OutputLinks({
        term,
        find: (text) => this._findLinks(text),
        open: ({ address, path, line, column }, { clientX: x, clientY: y }) => {
          if (address) this._onWebAddress?.(address, { x, y });
          else this._onOpenFile?.({ path, line, column });
        },
      }),
    );

    this._listen(this._pane, 'contextmenu', (event) => {
      if (event.target.closest('.find-bar')) return;
      event.preventDefault();
      if (this._term && this._term.hasSelection()) this._copySelection(true);
    });

    if (this._isVisible()) this.focus();
  }

  /** The web addresses in one line of the output, and the files it names. */
  async _findLinks(text) {
    const web = async () => {
      if (!text.includes('://')) return [];
      const links = await this._api.webLinks(text);
      return links.map(({ start, end }) => ({ start, end, address: text.slice(start, end) }));
    };
    const links = await Promise.allSettled([web(), this._api.outputLinks(this._dir, text)]);
    for (const { reason } of links) if (reason) console.warn('links in the output', reason);
    return links.flatMap(({ value }) => value ?? []);
  }

  /** Open a backend session for generation `gen`. Resolves quietly if superseded (closed). */
  async _open(gen) {
    const term = this._term;
    this._state = 'starting';
    this._pending = [];
    this._pendingSize = 0;
    this.fit();
    const rows = term.rows;
    const cols = term.cols;

    let id;
    try {
      id = await this._api.openSession({
        dir: this._dir,
        workspace: this._workspace,
        launch: this._launch,
        rows,
        cols,
        onOutput: (bytes) => this._output(gen, bytes),
      });
    } catch (err) {
      if (gen !== this._gen) return;
      this._pending = [];
      this._pendingSize = 0;
      throw toError(err);
    }

    if (gen !== this._gen) {
      // Closed (or restarted) while starting: end the session nobody will see.
      ignoreFailure(() => this._api.close(id));
      return;
    }
    this._id = id;
    this._backendRows = rows;
    this._backendCols = cols;
    this._state = 'running';
    this._flushPending();
    this._syncBackendSize(); // in case the pane was resized while starting
  }

  _output(gen, bytes) {
    if (gen !== this._gen || !this._term) return; // an old session, or closed
    if (!bytes || bytes.length === 0) return;
    const now = Date.now();
    const first = this._lastOutput <= this._lastSeen && now > this._lastSeen; // that the user hasn't seen
    if (this._state === 'starting' || this._state === 'running') this._lastOutput = now;
    try {
      // xterm.js draws later, in order: this is the screen just before these bytes.
      if (first) this._term.write('', () => (this._seenLines = this._lines()));
      this._term.write(bytes, () => (this._news = null));
    } catch (err) {
      // Only when xterm.js is flooded far beyond what it can draw.
      console.warn('terminal output dropped', err);
    }
  }

  /** onData / onBinary: the only source of bytes sent to a session. */
  _input(data, binary) {
    if (this._state === 'running' && this._id !== null) {
      this._send(this._id, data, binary);
    } else if (this._state === 'starting') {
      // Not running yet (e.g. ConPTY's startup cursor query was just answered): keep it for later.
      if (this._pendingSize + data.length > PENDING_LIMIT) return;
      this._pending.push({ data, binary });
      this._pendingSize += data.length;
    }
    // new, exited, restarting, closed: dropped.
  }

  _flushPending() {
    const pending = this._pending;
    this._pending = [];
    this._pendingSize = 0;
    let text = '';
    for (const item of pending) {
      if (item.binary) {
        if (text) this._send(this._id, text, false);
        text = '';
        this._send(this._id, item.data, true);
      } else {
        text += item.data;
      }
    }
    if (text) this._send(this._id, text, false);
  }

  _send(id, data, binary) {
    if (binary) {
      const bytes = Uint8Array.from(data, (ch) => ch.charCodeAt(0) & 0xff);
      ignoreFailure(() => this._api.writeBytes(id, bytes));
    } else {
      ignoreFailure(() => this._api.write(id, data));
    }
  }

  _syncBackendSize() {
    if (this._state !== 'running' || this._id === null || !this._term) return;
    const { rows, cols } = this._term;
    if (rows === this._backendRows && cols === this._backendCols) return;
    this._backendRows = rows;
    this._backendCols = cols;
    ignoreFailure(() => this._api.resize(this._id, rows, cols));
  }

  /** Custom key handler: return false to keep xterm.js from handling the key. */
  _handleKey(event) {
    if (event.type !== 'keydown') return true;
    if (event.isComposing || event.keyCode === 229) return true; // IME
    const ctrlOnly = event.ctrlKey && !event.altKey && !event.metaKey; // AltGr = Ctrl+Alt, excluded

    if (ctrlOnly && isLetter(event, 'c')) {
      if (event.shiftKey) {
        // Ctrl+Shift+C: copy (never sent to the program).
        event.preventDefault();
        this._copySelection(false);
        return false;
      }
      if (this._term && this._term.hasSelection()) {
        // Ctrl+C with a selection: copy instead of interrupting.
        event.preventDefault();
        this._copySelection(true);
        return false;
      }
      return true; // plain Ctrl+C goes to the program
    }

    if (ctrlOnly && isLetter(event, 'v')) {
      // Ctrl+V / Ctrl+Shift+V: let the browser's paste reach xterm.js's textarea
      // (no preventDefault), and xterm.js pastes it (bracketed when asked for).
      return false;
    }

    if (this._state === 'exited' && event.key === 'Enter' &&
        !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey) {
      event.preventDefault(); // also stops the keypress that would type "\r"
      this._restartFromUi();
      return false;
    }

    return true;
  }

  _restartFromUi() {
    // restart() shows its own failure in the exit bar.
    this.restart().catch(() => {});
  }

  _copySelection(clear) {
    const term = this._term;
    if (!term) return;
    const text = term.getSelection();
    if (text) copyText(text);
    if (clear) term.clearSelection();
  }

  _setTitle(title) {
    // Untrusted text from the program: drop control characters, keep it short.
    // eslint-disable-next-line no-control-regex
    const clean = String(title ?? '').replace(/[\u0000-\u001f\u007f-\u009f]/g, '').slice(0, 256);
    if (clean === this._title) return;
    this._title = clean;
    if (this._onTitle) {
      try {
        this._onTitle(clean);
      } catch (err) {
        console.error('onTitle failed', err);
      }
    }
  }

  _applyFontSize() {
    if (this._term && this._term.options.fontSize !== this._fontSize) {
      this._term.options.fontSize = this._fontSize;
    }
  }

  _isVisible() {
    const mount = this._mount;
    return !!mount && !this._pane.hidden && mount.isConnected &&
      mount.clientWidth > 0 && mount.clientHeight > 0;
  }

  _showExitBar(message) {
    if (!this._exitBar) {
      const bar = document.createElement('div');
      bar.className = 'exit-bar';
      bar.setAttribute('role', 'status');

      const text = document.createElement('span');
      text.className = 'exit-text';

      const restart = document.createElement('button');
      restart.type = 'button';
      restart.className = 'primary';
      restart.textContent = 'Restart';
      restart.title = 'Start it again (Enter)';
      restart.addEventListener('click', () => this._restartFromUi());

      const close = document.createElement('button');
      close.type = 'button';
      close.textContent = this._closeLabel;
      this._closeButton = close;
      close.addEventListener('click', () => {
        if (this._onCloseRequest) this._onCloseRequest();
      });

      bar.append(text, restart, close);
      this._exitBar = bar;
      this._exitText = text;
    }
    this._exitText.textContent = message;
    if (!this._exitBar.isConnected) this._pane.appendChild(this._exitBar);
    // The bar takes room at the bottom: fit so the last lines stay visible.
    this.fit();
  }

  _hideExitBar() {
    if (this._exitBar && this._exitBar.isConnected) this._exitBar.remove();
  }

  _listen(target, type, fn, opts) {
    target.addEventListener(type, fn, opts);
    this._domListeners.push([target, type, fn, opts]);
  }
}

// ---- helpers --------------------------------------------------------------

function setUnicode11(term) {
  try {
    term.unicode.activeVersion = '11';
  } catch {
    // addon not loaded; xterm.js keeps its default widths
  }
}

/** True when the key is `letter` (a-z), also on non-Latin layouts (by physical key). */
function isLetter(event, letter) {
  const key = event.key;
  if (typeof key === 'string' && key.length === 1) {
    if (key.toLowerCase() === letter) return true;
    if (/[a-z]/i.test(key)) return false; // another Latin letter (e.g. Dvorak)
  }
  return event.code === `Key${letter.toUpperCase()}`;
}

/** Resolves once xterm.js has parsed everything written so far (or after a timeout). */
function drainWrites(term) {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, DRAIN_TIMEOUT_MS);
    try {
      term.write('', () => {
        clearTimeout(timer);
        resolve();
      });
    } catch {
      clearTimeout(timer);
      resolve();
    }
  });
}

/** Run an api call whose failure doesn't matter (sync throw or rejected promise). */
function ignoreFailure(call) {
  try {
    Promise.resolve(call()).catch(() => {});
  } catch {
    // ignored
  }
}

/** Backend errors are plain strings. */
function toError(err) {
  if (err instanceof Error) return err;
  return new Error(typeof err === 'string' ? err : String(err));
}

/** Put `text` on the clipboard. Resolves to whether it worked. */
export async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return copyWithSelection(text);
  }
}

/** The old way, for when the clipboard API is missing or refuses. */
function copyWithSelection(text) {
  const previous = document.activeElement;
  const area = document.createElement('textarea');
  area.value = text;
  area.setAttribute('readonly', '');
  area.style.position = 'fixed';
  area.style.top = '0';
  area.style.left = '0';
  area.style.opacity = '0';
  area.style.pointerEvents = 'none';
  document.body.appendChild(area);
  area.select();
  let copied = false;
  try {
    copied = document.execCommand('copy');
  } catch {
    // nothing else to try
  }
  area.remove();
  if (previous && typeof previous.focus === 'function') previous.focus();
  return copied;
}
