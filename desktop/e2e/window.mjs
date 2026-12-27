// Opens the real cliws-app and drives it the way a person does: mouse clicks and
// key presses, sent over the Chrome DevTools Protocol. No dependencies; Node 22+.
//
// Every window gets its own config, data and WebView2 folder in a temp dir, so
// it never sees the user's workspaces or a window they have open.

import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('../../', import.meta.url));
const TARGET = process.env.CARGO_TARGET_DIR ?? path.join(ROOT, 'target');
const APP = path.join(TARGET, 'debug', process.platform === 'win32' ? 'cliws-app.exe' : 'cliws-app');
const TIMEOUT = 20_000;
/** How many tests of a file, so windows, run at the same time. Each is a whole browser, and someone may be working. */
export const WINDOWS = Number(process.env.CLIWS_E2E_WINDOWS) || 2;

/**
 * A temp dir with CLI Workspaces' config and data (`cliws/`) and a `projects/` directory. `claude/`, `gemini/`,
 * `copilot/` and `codex/` are where those CLIs keep their files, and `bin/` is the first place where programs are looked for
 * (`stub`).
 */
export async function tempHome() {
  const root = await mkdtemp(path.join(tmpdir(), 'cliws-e2e-'));
  await mkdir(path.join(root, 'projects'));
  return {
    root,
    projects: path.join(root, 'projects'),
    claude: path.join(root, 'claude'),
    gemini: path.join(root, 'gemini'),
    copilot: path.join(root, 'copilot'),
    codex: path.join(root, 'codex'),
    shared: path.join(root, 'cliws', 'config', 'shared'), // the shared files of config sync
    env: {}, // more variables for the window
    clipboard: path.join(root, 'clipboard.txt'), // the files on it, a path a line. The real one is the user's
    config: () => readFile(path.join(root, 'cliws', 'config', 'config.toml'), 'utf8').catch(() => ''),
    stateFile: path.join(root, 'cliws', 'data', 'state.json'),
    /**
     * A stand-in for a CLI, found before the real one. It sets the terminal's title to `title`, says what it was
     * started with, one "name=value;" a line, and ends when it's told `exit`.
     */
    async stub(name, title) {
      const script = path.join(root, 'bin', `${name}.mjs`);
      await mkdir(path.dirname(script), { recursive: true });
      const said = {
        args: "process.argv.slice(2).join(' ')",
        cwd: 'process.cwd()',
        workspace: 'process.env.CLIWS_WORKSPACE',
        claude: 'process.env.CLAUDE_CONFIG_DIR',
        gemini: 'process.env.GEMINI_CLI_HOME',
      };
      await writeFile(
        script,
        `import { createInterface } from 'node:readline';
process.stdout.write(${JSON.stringify(`\x1b]0;${title}\x07`)});
console.log(${JSON.stringify(`stub ${name}`)});
${Object.entries(said).map(([what, value]) => `console.log('${what}=' + (${value} ?? '') + ';');`).join('\n')}
for await (const line of createInterface({ input: process.stdin })) if (line.trim() === 'exit') break;
process.exit(0);
`,
      );
      const windows = process.platform === 'win32';
      await writeFile(
        path.join(root, 'bin', windows ? `${name}.cmd` : name),
        windows ? `@"${process.execPath}" "${script}" %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${script}" "$@"\n`,
        { mode: 0o755 },
      );
    },
    /**
     * WebView2 lets go of its files a moment after the window has closed, on a busy computer much later. Not with
     * `maxRetries`: rm tries that often again on every level, so one directory that stays in use would take hours.
     * What can't be deleted says nothing about the app: it's left there, and named.
     */
    async remove() {
      const deadline = Date.now() + 3 * TIMEOUT;
      for (;;) {
        try {
          await rm(root, { recursive: true, force: true });
          return;
        } catch (err) {
          if (Date.now() > deadline) {
            console.warn(`Left behind, still in use: ${err.path ?? root}`);
            return;
          }
        }
        await sleep(250);
      }
    },
  };
}

/** The PATH with the stubs of `home` first. */
function withStubs(home) {
  const key = Object.keys(process.env).find((name) => name.toUpperCase() === 'PATH') ?? 'PATH';
  return { [key]: [path.join(home.root, 'bin'), process.env[key]].join(path.delimiter) };
}

/**
 * Open the window on `home`. Close it with `window.stop()` (in a `finally`).
 * `browser`: another name for a second window that is open at the same time.
 */
export async function openWindow(home, { browser = 'webview' } = {}) {
  if (!existsSync(APP)) throw new Error(`${APP} isn't built; run: build.cmd e2e`);
  const webview = path.join(home.root, browser);
  // The browser ends a moment after its window. While it does, WebView2 refuses to start another on the same files
  // ("The requested resource is in use"), and the app can't open its window. The browser deletes this file at its end.
  const lock = path.join(webview, 'EBWebView', 'lockfile');
  await until('the browser of the last window to end', () => !existsSync(lock));
  await rm(path.join(webview, 'EBWebView', 'DevToolsActivePort'), { force: true });
  // CLIWS_WORKSPACE is there when the tests run in a tab of CLI Workspaces itself.
  const { CLIWS_WORKSPACE: _, ...env } = process.env;
  const child = spawn(APP, [], {
    cwd: home.projects,
    stdio: 'ignore',
    env: {
      ...env,
      ...withStubs(home),
      // No window ever lists the conversations of the person running the tests, or writes into their CLIs' files.
      CLAUDE_CONFIG_DIR: home.claude,
      GEMINI_CLI_HOME: home.gemini,
      COPILOT_HOME: home.copilot,
      CODEX_HOME: home.codex,
      ...home.env,
      CLIWS_HOME: path.join(home.root, 'cliws'),
      CLIWS_CLIPBOARD: home.clipboard,
      CLIWS_LAUNCH_CWD: home.projects,
      WEBVIEW2_USER_DATA_FOLDER: webview,
      // Port 0: the browser picks a free one and writes it to DevToolsActivePort.
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0',
    },
  });
  const window = new Window(child);
  try {
    await window.connect(webview);
    return window;
  } catch (err) {
    await window.stop();
    throw err;
  }
}

class Window {
  #child;
  #socket;
  #nextId = 1;
  #pending = new Map();
  #waiters = new Map(); // event name -> resolve
  #watched = null; // the command `watchCalls` keeps
  #held = 0; // 2 while Ctrl is held down
  /** What went wrong in the page: exceptions, console errors, things the CSP refused. */
  problems = [];
  /** The arguments of each call that `watchCalls` saw. */
  calls = [];

  constructor(child) {
    this.#child = child;
    this.exited = new Promise((resolve) => child.once('exit', resolve));
  }

  async connect(webview) {
    const portFile = path.join(webview, 'EBWebView', 'DevToolsActivePort');
    const port = await until('the window to start', async () => {
      if (this.#child.exitCode !== null) throw new Fatal(`cliws-app ended with ${this.#child.exitCode}`);
      return (await readFile(portFile, 'utf8').catch(() => '')).split('\n')[0].trim();
    });
    const page = await until('the page', async () => {
      const targets = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json(), () => []);
      return targets.find((target) => target.type === 'page');
    });
    this.#socket = new WebSocket(page.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
      this.#socket.onopen = resolve;
      this.#socket.onerror = () => reject(new Error("can't connect to the window"));
    });
    this.#socket.onmessage = ({ data }) => {
      const message = JSON.parse(data);
      if (message.method) {
        this.#onEvent(message.method, message.params);
        return;
      }
      const waiting = this.#pending.get(message.id);
      if (!waiting) return;
      this.#pending.delete(message.id);
      if (message.error) waiting.reject(new Error(message.error.message));
      else waiting.resolve(message.result);
    };
    this.#socket.onclose = () => {
      for (const { reject } of this.#pending.values()) reject(new Closed('the window closed'));
      this.#pending.clear();
    };
    // Focus works even when another window is in front.
    await this.#send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await this.#send('Runtime.enable');
    await this.#send('Log.enable');
    await until('the app to be ready', async () => {
      // An error while loading never goes away: say it instead of waiting.
      if (this.problems.length) throw new Fatal(`the page failed to start:\n${this.problems.join('\n')}`);
      return this.look(() => Boolean(window.cliws));
    });
  }

  #onEvent(method, params) {
    if (method === 'Runtime.exceptionThrown') {
      const { exception, text } = params.exceptionDetails;
      this.problems.push(exception?.description ?? text);
    } else if (method === 'Runtime.consoleAPICalled' && params.type === 'error') {
      this.problems.push(params.args.map((arg) => arg.description ?? arg.value).join(' '));
    } else if (method === 'Log.entryAdded' && params.entry.level === 'error') {
      this.problems.push(`${params.entry.text} ${params.entry.url ?? ''}`.trim());
    } else if (method === 'Network.requestWillBeSent' && this.#watched) {
      // A command is a request to Tauri's own ipc protocol (ipc://localhost/name, http://ipc.localhost/name).
      const { url, method: verb, postData } = params.request;
      if (verb === 'POST' && /^(http:\/\/ipc\.|ipc:\/\/)localhost\//.test(url) && url.endsWith(`/${this.#watched}`)) {
        this.calls.push(JSON.parse(postData));
      }
    }
    this.#waiters.get(method)?.(params);
    this.#waiters.delete(method);
  }

  /** The next event `method`, or null after two seconds. */
  #next(method) {
    return Promise.race([new Promise((resolve) => this.#waiters.set(method, resolve)), sleep(2000, null)]);
  }

  #send(method, params = {}) {
    // It would never be answered: a closed socket takes a message and drops it.
    if (this.#socket.readyState !== WebSocket.OPEN) return Promise.reject(new Closed('the window closed'));
    const id = this.#nextId++;
    return new Promise((resolve, reject) => {
      this.#pending.set(id, { resolve, reject });
      this.#socket.send(JSON.stringify({ id, method, params }));
    });
  }

  /** Run `fn(...args)` in the page. For looking only: act through click, type and press. */
  async look(fn, ...args) {
    const { result, exceptionDetails } = await this.#send('Runtime.evaluate', {
      expression: `(${fn})(...${JSON.stringify(args)})`,
      returnByValue: true,
      awaitPromise: true,
    });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result.value;
  }

  /** Wait until `fn(...args)` in the page is truthy, and return it. */
  async waitFor(what, fn, ...args) {
    try {
      return await until(what, () => this.look(fn, ...args));
    } catch (err) {
      // Named after what didn't happen: tests that run side by side can fail together.
      await this.screenshot(`failed-${what.replace(/\W+/g, '-').slice(0, 60)}`).catch(() => {});
      throw err;
    }
  }

  /** What each tab runs and shows; see `exposeDiagnostics` in ui/app.js. */
  tabs() {
    return this.look(() => window.cliws.tabs());
  }

  /** The middle of the first visible `selector`, or of the first whose text contains `text`. */
  #find(selector, text = '') {
    return this.waitFor(
      `${selector} ${text}`.trim(),
      (selector, text) => {
        const node = [...document.querySelectorAll(selector)].find(
          (n) => n.textContent.includes(text) && n.getClientRects().length > 0,
        );
        if (!node || node.disabled) return null; // nobody clicks a dimmed button
        node.scrollIntoView({ block: 'nearest' });
        const box = node.getBoundingClientRect();
        const at = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
        // Something in front of it would get the click instead.
        const hit = document.elementFromPoint(at.x, at.y);
        return hit && (node.contains(hit) || hit.contains(node)) ? at : null;
      },
      selector,
      text,
    );
  }

  /**
   * Point at [selector, text] with `move(at)`, and again until it's still there afterwards. The window
   * goes on working meanwhile: a row can be somewhere else by the time the pointer is.
   */
  async #aim(target, move) {
    let at = await this.#find(...target);
    for (;;) {
      await move(at);
      const now = await this.#find(...target);
      if (now.x === at.x && now.y === at.y) return at;
      at = now;
    }
  }

  /** Point at it, for what only shows under the pointer. */
  async hover(selector, text = '') {
    await this.#aim([selector, text], (at) =>
      this.#send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...at, modifiers: this.#held }),
    );
  }

  /**
   * Click it. `button`: 'left', 'right' or 'middle'. `count`: 2 for a double click, `first`: 2 for only its second half.
   * `aimed`: what happens when the pointer is there, just before the button goes down.
   * `holding`: what happens while the button is down.
   */
  async click(selector, text = '', { button = 'left', count = 1, first = 1, aimed = null, holding = null } = {}) {
    const at = await this.#aim([selector, text], (at) => this.#send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...at }));
    await aimed?.();
    for (let clickCount = first; clickCount <= count; clickCount++) {
      await this.#send('Input.dispatchMouseEvent', { type: 'mousePressed', ...at, button, clickCount });
      await holding?.();
      await this.#send('Input.dispatchMouseEvent', { type: 'mouseReleased', ...at, button, clickCount });
    }
  }

  /** Do `during` with Ctrl held down. */
  async holdingCtrl(during) {
    const key = { key: 'Control', code: 'ControlLeft', windowsVirtualKeyCode: 17 };
    this.#held = 2;
    await this.#send('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...key, modifiers: 2 });
    try {
      await during();
    } finally {
      this.#held = 0;
      await this.#send('Input.dispatchKeyEvent', { type: 'keyUp', ...key });
    }
  }

  /** Point at the last `text` on the screen of a terminal in the tab in front. Resolves to where that is. */
  async pointAt(text, { pane = 0 } = {}) {
    const at = await this.waitFor(
      `${text} in the terminal`,
      (text, pane) => {
        const { screen, size } = window.cliws.tabs().find((tab) => tab.active).panes[pane];
        const lines = screen.split('\n');
        const row = lines.findLastIndex((line) => line.includes(text));
        if (row < 0) return null;
        const box = document.querySelectorAll('.tab-view:not([hidden]) .xterm-screen')[pane].getBoundingClientRect();
        const column = lines[row].indexOf(text) + text.length / 2;
        return { x: box.x + (column * box.width) / size.cols, y: box.y + ((row + 0.5) * box.height) / size.rows };
      },
      text,
      pane,
    );
    await this.#send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...at, modifiers: this.#held });
    return at;
  }

  /** Click `text` in a terminal, as `pointAt` finds it. */
  async clickOutput(text, { pane = 0, count = 1 } = {}) {
    const at = await this.pointAt(text, { pane });
    for (let clickCount = 1; clickCount <= count; clickCount++) {
      for (const type of ['mousePressed', 'mouseReleased']) {
        await this.#send('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount, modifiers: this.#held });
      }
    }
  }

  /** Turn the mouse wheel over it: `by` is 100 for each notch toward the user, less than 0 the other way. */
  async wheel(selector, by) {
    const at = await this.#aim([selector, ''], (at) => this.#send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...at }));
    await this.#send('Input.dispatchMouseEvent', { type: 'mouseWheel', ...at, deltaX: 0, deltaY: by });
  }

  /** Wait until all of it is on show in the row that it's in, which has more than there is room for. */
  async inRow(row, selector) {
    await this.waitFor(
      `${selector} on show in ${row}`,
      (row, selector) => {
        const [all, one] = [row, selector].map((what) => document.querySelector(what).getBoundingClientRect());
        return one.left >= all.left - 1 && one.right <= all.right + 1;
      },
      row,
      selector,
    );
  }

  /** Pull something that follows the mouse, such as a divider, to the middle of another; each is [selector, text]. */
  async pull(from, to) {
    const send = (type, at, more) => this.#send('Input.dispatchMouseEvent', { type, ...at, button: 'left', ...more });
    const start = await this.#aim(from, (at) => this.#send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...at }));
    const end = await this.#find(...to);
    await send('mousePressed', start, { clickCount: 1 });
    await send('mouseMoved', { x: (start.x + end.x) / 2, y: (start.y + end.y) / 2 }, { buttons: 1 });
    await send('mouseMoved', end, { buttons: 1 });
    await send('mouseReleased', end, { clickCount: 1 });
  }

  /** Drag one thing onto another; each is [selector, text]. */
  async drag(from, to) {
    await this.#send('Input.setInterceptDrags', { enabled: true });
    try {
      const started = this.#next('Input.dragIntercepted');
      const start = await this.#aim(from, (at) => this.#send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...at }));
      await this.#send('Input.dispatchMouseEvent', { type: 'mousePressed', ...start, button: 'left', clickCount: 1 });
      for (const step of [6, 12]) {
        await this.#send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: start.x + step, y: start.y, button: 'left', buttons: 1 });
      }
      const drag = await started;
      if (!drag) throw new Error(`${from.join(' ')} can't be dragged`);
      const end = await this.#drop(to, drag.data);
      await this.#send('Input.dispatchMouseEvent', { type: 'mouseReleased', ...end, button: 'left', clickCount: 1 });
    } finally {
      await this.#send('Input.setInterceptDrags', { enabled: false });
    }
  }

  /** Drop files from Explorer onto `selector`. `holding`: what happens just before the button is let go. */
  async dropFiles(files, selector, text = '', { holding = null } = {}) {
    await this.#drop([selector, text], { items: [], files, dragOperationsMask: 1 }, holding);
  }

  /** Move what's being dragged onto `target` and let go. Returns where that was. */
  async #drop(target, data, holding = null) {
    const send = (type, at) => this.#send('Input.dispatchDragEvent', { type, ...at, data });
    let entered = false;
    const at = await this.#aim(target, async (at) => {
      if (!entered) await send('dragEnter', at);
      entered = true;
      await send('dragOver', at);
    });
    await holding?.();
    // A browser goes on saying where the pointer is until it's let go: what is there may have been drawn anew.
    await send('dragOver', at);
    await send('drop', at);
    return at;
  }

  /** Type `text` where the focus is, one key at a time. */
  async type(text) {
    for (const key of text) {
      await this.#send('Input.dispatchKeyEvent', { type: 'keyDown', key, text: key, unmodifiedText: key });
      await this.#send('Input.dispatchKeyEvent', { type: 'keyUp', key });
    }
  }

  /** Press one key: `press('Enter')`, `press('a', { ctrl: true })`. `held`: how often the keyboard repeats it. */
  async press(key, { ctrl = false, shift = false, alt = false, held = 0 } = {}) {
    const known = {
      Enter: 13,
      Escape: 27,
      Tab: 9,
      Backspace: 8,
      Delete: 46,
      End: 35,
      Home: 36,
      PageUp: 33,
      PageDown: 34,
      ArrowLeft: 37,
      ArrowUp: 38,
      ArrowRight: 39,
      ArrowDown: 40,
      F2: 113,
    };
    const letter = key.length === 1;
    const event = {
      key: letter && shift ? key.toUpperCase() : key,
      code: /^\d$/.test(key) ? `Digit${key}` : letter ? `Key${key.toUpperCase()}` : key,
      windowsVirtualKeyCode: letter ? key.toUpperCase().charCodeAt(0) : known[key],
      modifiers: (alt ? 1 : 0) | (ctrl ? 2 : 0) | (shift ? 8 : 0),
    };
    const text = key === 'Enter' ? '\r' : letter && !ctrl && !alt ? event.key : undefined;
    for (let times = 0; times <= held; times++) {
      await this.#send('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', ...event, text, autoRepeat: times > 0 });
    }
    await this.#send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
  }

  /** Replace what's in the field `selector`. */
  async fill(selector, text) {
    await this.click(selector);
    await this.press('a', { ctrl: true });
    await this.press('Backspace');
    await this.type(text);
  }

  /** From now on keep what the page asks of the backend with `command`: `calls` gets its arguments, one by one. */
  async watchCalls(command) {
    this.calls = [];
    this.#watched = command;
    await this.#send('Network.enable');
  }

  /** Go to another program. The window is minimized, so it isn't in front, whatever else is on the screen. */
  async leave() {
    await this.click('#win-min');
    await this.#send('Emulation.setFocusEmulationEnabled', { enabled: false });
    await this.look(async () => {
      for (let i = 0; i < 20 && document.hasFocus(); i++) await new Promise((resolve) => setTimeout(resolve, 50));
      if (!document.hasFocus()) return;
      // Clicked while another window was in front (another test's), it can miss that the focus is gone: tell it.
      document.hasFocus = () => false;
      window.dispatchEvent(new Event('blur'));
    });
  }

  /** Come back to the window: the maximize button also brings a minimized window back on the screen. */
  async comeBack() {
    await this.#send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await this.look(() => {
      if (!Object.hasOwn(document, 'hasFocus')) return;
      delete document.hasFocus;
      window.dispatchEvent(new Event('focus'));
    });
    await this.waitFor('the window to be in front', () => document.hasFocus());
    await this.click('#win-max');
    // Everything moves while it grows, and a click would miss.
    await this.waitFor('the window at its full size', () => window.innerWidth >= window.screen.availWidth);
  }

  /** Give the page the size it has in a window of that size, up to `resize()`. */
  async resize(width = 0, height = 0) {
    if (width) await this.#send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 0, mobile: false });
    else await this.#send('Emulation.clearDeviceMetricsOverride');
    await this.waitFor('the new size', (width) => !width || window.innerWidth === width, width);
  }

  /** From now on the page copies into `copied()` instead of the clipboard, which is the user's. */
  async catchCopies() {
    await this.look(() => {
      window.copies = [];
      navigator.clipboard.writeText = async (text) => void window.copies.push(text);
    });
  }

  /** The text copied last, once there are `count` of them. */
  async copied(count) {
    return this.waitFor(`copy ${count}`, (count) => window.copies.length === count && window.copies.at(-1), count);
  }

  /**
   * From now on "Open in browser" only adds to `opened()`. No test opens a page in the browser of the person running
   * it, so this comes before anything that offers one.
   */
  async catchOpens() {
    await this.look(async () => {
      const { api } = await import('./api.js');
      const loaded = performance.getEntriesByType('resource').filter(({ name }) => name.endsWith('/api.js')).length;
      if (loaded !== 1) throw new Error('that is another api than the one of the window');
      const answer = await api.openWebAddress('none:').catch((error) => error);
      if (!/only http and https/.test(answer)) throw new Error(`the backend didn't refuse "none:": ${answer}`);
      window.opens = [];
      api.openWebAddress = async (address) => void window.opens.push(address);
    });
  }

  /** The addresses that "Open in browser" was picked for. */
  opened() {
    return this.look(() => window.opens);
  }

  /** Load the page again: what it only had in memory is gone. */
  async reload() {
    await this.look(() => {
      window.isOld = true; // `cliws` can't be taken away, so it says nothing about which page this is
      setTimeout(() => location.reload());
    });
    await until('the page again', () => this.look(() => !window.isOld && Boolean(window.cliws)));
  }

  /** Save what the window shows to target/e2e/<name>.png. `scale`: sharper, for the docs. */
  async screenshot(name, { scale = 1 } = {}) {
    const [width, height] = await this.look(() => [window.innerWidth, window.innerHeight]);
    const clip = { x: 0, y: 0, width, height, scale };
    const { data } = await this.#send('Page.captureScreenshot', { format: 'png', clip });
    const file = path.join(TARGET, 'e2e', `${name}.png`);
    await mkdir(path.dirname(file), { recursive: true });
    await writeFile(file, Buffer.from(data, 'base64'));
    return file;
  }

  /**
   * Do `act`, the last thing before the window closes, and return the program's exit code. The page is
   * often gone before it has answered that last click, which says nothing about whether it worked.
   */
  async closes(act) {
    try {
      await act();
    } catch (error) {
      if (!(error instanceof Closed)) throw error;
    }
    return this.exited;
  }

  /**
   * End the process we started, if it's still there, and what runs in its tabs. Only ever ours. On Windows a program
   * may take 5 seconds to end when only the window is killed, and its directory can't be deleted until then.
   */
  async stop() {
    const { pid, exitCode, signalCode } = this.#child;
    if (exitCode === null && signalCode === null) {
      if (process.platform === 'win32') spawn('taskkill', ['/PID', String(pid), '/T', '/F'], { windowsHide: true, stdio: 'ignore' });
      else this.#child.kill();
    }
    await this.exited;
  }
}

/** The window went away while it still owed an answer. */
class Closed extends Error {}

/** An error that waiting longer won't fix. */
class Fatal extends Error {}

async function until(what, check) {
  const deadline = Date.now() + TIMEOUT;
  let last;
  while (Date.now() < deadline) {
    try {
      const value = await check();
      if (value) return value;
      last = undefined;
    } catch (err) {
      if (err instanceof Fatal) throw err;
      last = err;
    }
    await sleep(100);
  }
  throw new Error(`timed out waiting for ${what}`, { cause: last });
}
