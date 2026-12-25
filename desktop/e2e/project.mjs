// A directory with files for the tests of the Files view, open in the window.

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';

import { openWindow, tempHome } from './window.mjs';

/** git in `dir`, without the settings of the person running the tests. */
export function git(dir, ...args) {
  return execFileSync('git', args, {
    cwd: dir,
    encoding: 'utf8',
    env: {
      ...process.env,
      GIT_CONFIG_GLOBAL: process.platform === 'win32' ? 'NUL' : '/dev/null',
      GIT_CONFIG_NOSYSTEM: '1',
      GIT_AUTHOR_NAME: 'Ada Example',
      GIT_AUTHOR_EMAIL: 'ada@example.com',
      GIT_COMMITTER_NAME: 'Ada Example',
      GIT_COMMITTER_EMAIL: 'ada@example.com',
    },
  });
}

/**
 * Run `check` on a window with a shell open in a directory holding `files` ({ path: content }).
 * `shell: false`: only select the workspace, and start nothing.
 * `also`: more workspaces, { name: directory inside this one }.
 * `profiles`: [{ name, tool, env: { VARIABLE: directory inside this one } }].
 * `commands`: the workspace's saved commands, { name: line }.
 * `before(project)`: what has to be there when the window opens, such as saved sessions.
 */
export async function withProject(
  { files, repo = true, uncommitted = {}, shell = true, also = {}, profiles = [], commands = {}, before = null },
  check,
) {
  const home = await tempHome();
  const dir = home.projects;
  const project = {
    home,
    dir,
    read: (name) => readFile(path.join(dir, name), 'utf8'),
    bytes: (name) => readFile(path.join(dir, name)),
    /** Check that a file gets this text; writing ends a moment after the window shows it. */
    async becomes(name, text) {
      const now = () => project.read(name).catch(() => null);
      for (let i = 0; i < 50 && (await now()) !== text; i++) await sleep(100);
      assert.equal(await project.read(name), text);
    },
    /** Check that a file keeps this text, giving a wrong write the time to happen. */
    async stays(name, text) {
      await sleep(1500);
      assert.equal(await project.read(name), text);
    },
    async write(name, content) {
      const file = path.join(dir, name);
      await mkdir(path.dirname(file), { recursive: true });
      await writeFile(file, content);
    },
    /** End the window, whatever runs in it, and open it again. Resolves to the new one. */
    async restart() {
      await window.stop();
      window = await openWindow(home);
      return window;
    },
  };
  let window;
  try {
    for (const [name, content] of Object.entries(files)) await project.write(name, content);
    if (repo) {
      git(dir, 'init', '-q', '-b', 'main');
      git(dir, 'config', 'core.autocrlf', 'false');
      git(dir, 'add', '-A');
      git(dir, 'commit', '-q', '-m', 'First version');
    }
    for (const [name, content] of Object.entries(uncommitted)) await project.write(name, content);
    // The workspace itself is tested in workspaces.test.mjs.
    const config = path.join(home.root, 'cliws', 'config');
    await mkdir(config, { recursive: true });
    const workspaces = Object.entries({ demo: '', ...also }).map(
      ([name, inside]) => `[workspaces.${name}]\ndir = ${JSON.stringify(path.join(dir, inside))}\n`,
    );
    const saved = profiles.map(({ name, tool, env }) => {
      const lines = Object.entries(env).map(([key, inside]) => `${key} = ${JSON.stringify(path.join(dir, inside))}\n`);
      return `[profiles.${name}]\ntool = "${tool}"\n[profiles.${name}.env]\n${lines.join('')}`;
    });
    const lines = Object.entries(commands).map(([name, line]) => `${name} = ${JSON.stringify(line)}\n`);
    if (lines.length) saved.push(`[workspaces.demo.commands]\n${lines.join('')}`);
    await writeFile(path.join(config, 'config.toml'), [...workspaces, ...saved].join('\n'));
    await before?.(project);
    window = await openWindow(home);
    await window.click('#workspace-list li', 'demo');
    if (shell) {
      await window.click('.menu-item', 'Shell');
      // Not only the banner above it, which comes first.
      await window.waitFor('the shell prompt', () => /[>$#%]$/.test(window.cliws.tabs()[0]?.screen.trim() ?? ''));
    } else {
      await window.waitFor('the menu', () => document.querySelector('.menu-item'));
      await window.press('Escape');
      await window.waitFor('the menu to close', () => !document.querySelector('.menu'));
    }
    await check(window, project);
  } finally {
    await window?.stop();
    await home.remove();
  }
}

/** The names in the tree, in order; directories end in "/". */
export function treeNames(window) {
  return window.look(() =>
    [...document.querySelectorAll('.file-tree .tree-row')].map(
      (row) => row.querySelector('.tree-name').textContent + (row.classList.contains('dir') ? '/' : ''),
    ),
  );
}

/** Wait until the tree has (or no longer has) `name`. */
export function waitForRow(window, name, there = true) {
  return window.waitFor(
    `${name} ${there ? 'in' : 'gone from'} the tree`,
    (name, there) =>
      [...document.querySelectorAll('.file-tree .tree-name')].some((node) => node.textContent === name) === there,
    name,
    there,
  );
}

/** Wait until the document on show is `name`, and return what `window.cliws.documents()` says of it. */
export function waitForDocument(window, name, ready = {}) {
  return window.waitFor(
    `${name} on show ${JSON.stringify(ready)}`,
    (name, ready) => {
      const doc = window.cliws.documents().find((one) => one.active);
      return doc?.path === name && Object.entries(ready).every(([key, value]) => doc[key] === value) ? doc : null;
    },
    name,
    ready,
  );
}

/** Click a file in the tree and wait for its text in the editor. */
export async function openText(window, name) {
  await window.click('.file-tree .tree-row.file', name.split('/').pop());
  await waitForDocument(window, name);
  await window.waitFor('the editor', () => document.querySelector('.code-view:not([hidden]) .view-line'));
  // In its first few frames Monaco takes a click but doesn't move the cursor. Nobody clicks that fast.
  await sleep(250);
}

/**
 * For `aimed` of `window.click`: `change` makes the list that `row` is in draw itself anew, and the button goes
 * down before the next frame. The pointer hasn't moved, and what is under it now doesn't know yet that it's there.
 */
export function justDrawn(window, row, change) {
  return async () => {
    const drawn = window.look(
      (row) =>
        new Promise((resolve, reject) => {
          setTimeout(() => reject(new Error(`the list with ${row} wasn't drawn anew`)), 10_000);
          new MutationObserver((_, observer) => {
            observer.disconnect();
            resolve();
            // The answer goes out first. Then the page is busy until the press is waiting for it.
            let turns = 20;
            const hold = () => {
              if (turns--) return queueMicrotask(hold);
              for (const until = performance.now() + 400; performance.now() < until; );
            };
            hold();
          }).observe(document.querySelector(row).parentElement, { childList: true });
        }),
      row,
    );
    await change();
    await drawn;
  };
}
