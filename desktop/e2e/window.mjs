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

/** A temp dir with CLI Workspaces' config and data (`cliws/`) and a `projects/` directory. */
export async function tempHome() {
  const root = await mkdtemp(path.join(tmpdir(), 'cliws-e2e-'));
  await mkdir(path.join(root, 'projects'));
  return {
    root,
    projects: path.join(root, 'projects'),
    config: () => readFile(path.join(root, 'cliws', 'config', 'config.toml'), 'utf8').catch(() => ''),
    // WebView2 lets go of its files a moment after the window has closed.
    remove: () => rm(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 }),
  };
}

/** Open the window on `home`. Close it with `window.stop()` (in a `finally`). */
export async function openWindow(home) {
  if (!existsSync(APP)) throw new Error(`${APP} isn't built; run: build.cmd e2e`);
  const webview = path.join(home.root, 'webview');
  await rm(path.join(webview, 'EBWebView', 'DevToolsActivePort'), { force: true });
  const child = spawn(APP, [], {
    cwd: home.projects,
    stdio: 'ignore',
    env: {
      ...process.env,
      CLIWS_HOME: path.join(home.root, 'cliws'),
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
      const waiting = this.#pending.get(message.id);
      if (!waiting) return;
      this.#pending.delete(message.id);
      if (message.error) waiting.reject(new Error(message.error.message));
      else waiting.resolve(message.result);
    };
    this.#socket.onclose = () => {
      for (const { reject } of this.#pending.values()) reject(new Error('the window closed'));
      this.#pending.clear();
    };
    // Focus works even when another window is in front.
    await this.#send('Emulation.setFocusEmulationEnabled', { enabled: true });
    await this.waitFor('the app to be ready', () => Boolean(window.cliws));
  }

  #send(method, params = {}) {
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
      await this.screenshot('failed').catch(() => {});
      throw err;
    }
  }

  /** What each tab runs and shows; see `exposeDiagnostics` in ui/app.js. */
  tabs() {
    return this.look(() => window.cliws.tabs());
  }

  /** Click the first visible `selector`, or the first whose text contains `text`. */
  async click(selector, text = '') {
    const at = await this.waitFor(
      `${selector} ${text}`.trim(),
      (selector, text) => {
        const node = [...document.querySelectorAll(selector)].find(
          (n) => n.textContent.includes(text) && n.getClientRects().length > 0,
        );
        if (!node) return null;
        node.scrollIntoView({ block: 'nearest' });
        const box = node.getBoundingClientRect();
        return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
      },
      selector,
      text,
    );
    await this.#send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...at });
    for (const type of ['mousePressed', 'mouseReleased']) {
      await this.#send('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount: 1 });
    }
  }

  /** Type `text` where the focus is, one key at a time. */
  async type(text) {
    for (const key of text) {
      await this.#send('Input.dispatchKeyEvent', { type: 'keyDown', key, text: key, unmodifiedText: key });
      await this.#send('Input.dispatchKeyEvent', { type: 'keyUp', key });
    }
  }

  /** Press one key: `press('Enter')`, `press('a', { ctrl: true })`. */
  async press(key, { ctrl = false, shift = false, alt = false } = {}) {
    const known = { Enter: 13, Escape: 27, Tab: 9, Backspace: 8, Delete: 46, ArrowUp: 38, ArrowDown: 40 };
    const letter = key.length === 1;
    const event = {
      key: letter && shift ? key.toUpperCase() : key,
      code: letter ? `Key${key.toUpperCase()}` : key,
      windowsVirtualKeyCode: letter ? key.toUpperCase().charCodeAt(0) : known[key],
      modifiers: (alt ? 1 : 0) | (ctrl ? 2 : 0) | (shift ? 8 : 0),
    };
    const text = key === 'Enter' ? '\r' : letter && !ctrl && !alt ? event.key : undefined;
    await this.#send('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', ...event, text });
    await this.#send('Input.dispatchKeyEvent', { type: 'keyUp', ...event });
  }

  /** Replace what's in the field `selector`. */
  async fill(selector, text) {
    await this.click(selector);
    await this.press('a', { ctrl: true });
    await this.press('Backspace');
    await this.type(text);
  }

  /** Save what the window shows to target/e2e/<name>.png. */
  async screenshot(name) {
    const { data } = await this.#send('Page.captureScreenshot', { format: 'png' });
    const file = path.join(TARGET, 'e2e', `${name}.png`);
    await mkdir(path.dirname(file), { recursive: true });
    await writeFile(file, Buffer.from(data, 'base64'));
    return file;
  }

  /** End the process we started, if it's still there. Only ever ours. */
  async stop() {
    if (this.#child.exitCode === null) this.#child.kill();
    await this.exited;
  }
}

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
