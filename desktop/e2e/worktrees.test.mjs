// Making worktrees, end to end. Run with `build.cmd e2e`.
// Which files a new one gets is tested in src/files/worktree.rs; here it's what someone sees and finds.

import assert from 'node:assert/strict';
import { readFile, readdir, rm, truncate } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';

import { git, withProject } from './project.mjs';
import { WINDOWS } from './window.mjs';

// The app's git, like ours, goes without the settings of the person running the tests.
process.env.GIT_CONFIG_GLOBAL = process.platform === 'win32' ? 'NUL' : '/dev/null';
process.env.GIT_CONFIG_NOSYSTEM = '1';

const FILES = {
  'app.js': 'start();\n',
  '.gitignore': '.env\nconfig/*.local\n.codex/\n*.db\n',
  '.worktreeinclude': '# What the project needs to run\n.env\nconfig/*.local\nauth.json\n*.db\n',
};
const IGNORED = {
  '.env': 'API_KEY=sesame\n',
  'config/web.local': 'port = 1\n',
  '.codex/auth.json': '{"token":"sesame"}\n',
};

/** Open the New worktree dialog. */
async function askForOne(window) {
  await window.waitFor('the worktrees', () => document.querySelector('.worktree')); // before that, a click does nothing
  await window.click('.worktrees-view .review-bar button', '+ New worktree');
  await window.waitFor('the dialog', () => document.querySelector('.dialog-title')?.textContent === 'New worktree');
}

/** What the dialog says about the files, once it knows. */
const filesInDialog = (window) =>
  window.waitFor('the files to copy', () => {
    const field = document.querySelector('.worktree-files:not([hidden])');
    const box = field?.querySelector('input');
    return box && { text: field.textContent, on: box.checked, names: [...field.querySelectorAll('li')].map((one) => one.textContent) };
  });

/** Fill in the branch and press Create. */
async function create(window, branch) {
  await window.fill('.dialog input', branch); // the first one
  await window.click('.dialog button', 'Create');
}

/** What the window says about files that could not be copied. */
const notCopied = (window) =>
  window.waitFor('what was not copied', () => document.querySelector('.dialog-confirm .dialog-message')?.textContent);

/** Make a branch `flat`, with a file where the main worktree has the directory `config`. */
async function branchInTheWay(project) {
  git(project.dir, 'switch', '-q', '-c', 'flat');
  await rm(path.join(project.dir, 'config'), { recursive: true });
  await project.write('config', 'one file\n');
  git(project.dir, 'add', 'config');
  git(project.dir, 'commit', '-q', '-m', 'One file');
  git(project.dir, 'switch', '-q', 'main');
  await project.write('config/web.local', IGNORED['config/web.local']);
}

const askedWhatToRun = (window) => window.waitFor('what to run there', () => document.querySelector('.menu-item'));

async function closeMenu(window) {
  await window.press('Escape');
  await window.waitFor('the menu to close', () => !document.querySelector('.menu'));
}

const status = (window, text) =>
  window.waitFor(`the status ${text}`, (text) => document.querySelector('.status-message')?.textContent.includes(text), text);

// Each has its own window and directory, so they can run at the same time.
describe('Worktrees', { concurrency: WINDOWS }, () => {
  test('a new worktree gets its own .env, unless you leave the files out', async () => {
    await withProject({ files: FILES, uncommitted: IGNORED, shell: false }, async (window, project) => {
      const inNew = (worktree, name) => readFile(path.join(`${project.dir}-worktrees`, worktree, name), 'utf8').catch(() => null);
      const nothingOfTheFiles = async () => assert.doesNotMatch(await window.look(() => document.body.textContent), /sesame/);
      await window.click('#toggle-review');
      await window.click('.review-tab', 'Worktrees');

      await askForOne(window);
      const found = await filesInDialog(window);
      assert.deepEqual(found.names, ['.env', 'config/web.local']);
      assert.match(found.text, /Copy 2 files git ignores \(24 bytes\)/);
      assert.match(found.text, /Left out: \.codex\/auth\.json\. It can hold a CLI's login/);
      assert.equal(found.on, true);
      await window.fill('.dialog input', 'feature/login');
      await window.screenshot('worktree-files');
      await nothingOfTheFiles();
      await create(window, 'feature/login');
      await status(window, 'Copied 2 files');
      await askedWhatToRun(window);
      await window.waitFor('its row', () => [...document.querySelectorAll('.worktree-name')].some((one) => one.textContent === 'feature/login'));
      assert.equal(await inNew('feature-login', '.env'), IGNORED['.env']);
      assert.equal(await inNew('feature-login', 'config/web.local'), IGNORED['config/web.local']);
      assert.equal(await inNew('feature-login', '.codex/auth.json'), null, 'a login was copied');
      await nothingOfTheFiles();
      await closeMenu(window);

      await askForOne(window);
      await filesInDialog(window);
      await window.click('.worktree-files label');
      await create(window, 'bare');
      await askedWhatToRun(window);
      assert.equal(await inNew('bare', 'app.js'), FILES['app.js']);
      assert.equal(await inNew('bare', '.env'), null);
      await closeMenu(window);

      // The log says how many, and not which.
      const logs = path.join(project.home.root, 'cliws', 'data', 'logs');
      const lines = [];
      for (const name of await readdir(logs)) lines.push(await readFile(path.join(logs, name), 'utf8'));
      assert.match(lines.join(''), /copied files into a new worktree.*files=2 bytes=24/);
      assert.doesNotMatch(lines.join(''), /sesame|\.env|web\.local|auth\.json/);

      // Without a list the dialog is as it was.
      await rm(path.join(project.dir, '.worktreeinclude'));
      await askForOne(window);
      await window.fill('.dialog input', 'plain');
      await window.waitFor('the Create button', () => !document.querySelector('.dialog button.primary').disabled);
      assert.equal(await window.look(() => document.querySelector('.worktree-files:not([hidden])')), null);
      await window.press('Escape');
      assert.deepEqual(window.problems, []);
    });
  });

  test('a very large set starts off, and a file that could not be copied is named', async () => {
    await withProject({ files: FILES, uncommitted: { ...IGNORED, 'shop.db': '' }, shell: false }, async (window, project) => {
      await branchInTheWay(project);
      const db = path.join(project.dir, 'shop.db');
      await truncate(db, 300 * 1024 * 1024); // its size only: nothing is written

      await window.click('#toggle-review');
      await window.click('.review-tab', 'Worktrees');
      await askForOne(window);
      const large = await filesInDialog(window);
      assert.match(large.text, /Copy 3 files git ignores \(300 MB\)/);
      assert.equal(large.on, false);
      await window.screenshot('worktree-files-large');
      await window.press('Escape');
      await window.waitFor('the dialog to close', () => !document.querySelector('.dialog'));

      await truncate(db, 0);
      await askForOne(window);
      assert.equal((await filesInDialog(window)).on, true);
      await create(window, 'flat');
      const said = await notCopied(window);
      assert.match(said, /config\/web\.local: its folder can't be made/);
      assert.doesNotMatch(said, /shop\.db|\.env/);
      await window.screenshot('worktree-files-problem');
      const made = `${project.dir}-worktrees/flat`;
      assert.equal(await readFile(path.join(made, '.env'), 'utf8'), IGNORED['.env']);
      assert.equal(await readFile(path.join(made, 'config'), 'utf8'), 'one file\n');
      await window.click('.dialog-confirm button', 'Open');
      await askedWhatToRun(window);
      assert.deepEqual(window.problems, []);
    });
  });

  test('a file that could not be copied is named also when git is slow', async () => {
    const files = { ...FILES, 'slow.txt': 'old\n', '.gitattributes': 'slow.txt filter=slow\n' };
    await withProject({ files, uncommitted: IGNORED, shell: false }, async (window, project) => {
      await branchInTheWay(project);
      await window.click('#toggle-review');
      await window.click('.review-tab', 'Worktrees');
      await askForOne(window);
      await filesInDialog(window);
      // From now on a look at the changes takes longer than the time to the next one, as in a huge repository.
      git(project.dir, 'config', 'filter.slow.clean', 'sleep 4; cat');
      await project.write('slow.txt', 'new\n');
      await create(window, 'flat');
      assert.match(await notCopied(window), /config\/web\.local/);
      await window.click('.dialog-confirm button', 'Open');
      await askedWhatToRun(window);
      assert.deepEqual(window.problems, []);
    });
  });
});
