// The Files view, end to end: browse, edit, organize, search. Run with `build.cmd e2e`.
// Viewers other than the editor are in viewers.test.mjs.

import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

import { git, openText, treeNames, waitForDocument, waitForRow, withProject } from './project.mjs';
import { WINDOWS } from './window.mjs';

const BANNER = '.doc-banner:not([hidden])';
const NEXT_LOOK = 4000; // ms: by then the window has looked at the disk again, which it does every 3 s
const FILES = {
  '.gitignore': 'out/\n',
  'src/main/app.js': "import { add } from './math.js';\n\nconsole.log(add(1, 2));\n",
  'src/main/math.js': 'export function add(a, b) {\n  return a + b;\n}\n',
  'docs/file10.txt': 'ten\n',
  'docs/file2.txt': 'two\n',
  'notes.txt': 'one\r\ntwo\r\nthree\r\n',
  'out/built.txt': 'built\n',
};

/**
 * Do `edit`, and wait until the document in front was marked as not saved. It's saved a second after the last key, so
 * on a busy computer looking for the dot afterwards can be too late.
 */
async function showsDot(window, edit) {
  await window.look(() => {
    globalThis.dotShown = false;
    const look = () => (globalThis.dotShown ||= Boolean(document.querySelector('.doc-tab[aria-selected="true"] .doc-dot:not([hidden])')));
    new MutationObserver(look).observe(document.body, { subtree: true, childList: true, attributeFilter: ['hidden'] });
  });
  await edit();
  await window.waitFor('the dot', () => globalThis.dotShown);
}

// Each has its own window and directory, so they can run at the same time.
describe('Files', { concurrency: WINDOWS }, () => {
  test('open ones that have no room are reached with the mouse wheel', async () => {
    const names = Array.from({ length: 8 }, (_, i) => `a file with a long name ${i + 1}.txt`);
    await withProject({ files: Object.fromEntries(names.map((name) => [name, 'text\n'])) }, async (window) => {
      await window.press('e', { ctrl: true, shift: true });
      for (const name of names) await openText(window, name);
      await window.inRow('.doc-strip', '.doc-tab:last-child');
      for (let i = 0; i < 20; i += 1) await window.wheel('.doc-strip', -100);
      await window.inRow('.doc-strip', '.doc-tab:first-child');
      for (let i = 0; i < 20; i += 1) await window.wheel('.doc-strip', 100);
      await window.inRow('.doc-strip', '.doc-tab:last-child');
      assert.deepEqual(window.problems, []);
    });
  });

  test('the tree shows the directory, keeps up with it, and organizes it', async () => {
    await withProject({ files: FILES, uncommitted: { 'fresh.txt': 'new\n', 'notes.txt': 'one\r\n2\r\nthree\r\n' } }, async (window, project) => {
      await window.press('e', { ctrl: true, shift: true });
      await waitForRow(window, 'notes.txt');
      assert.deepEqual(await treeNames(window), ['docs/', 'out/', 'src/main/', '.gitignore', 'fresh.txt', 'notes.txt']);
      const marks = await window.look(() =>
        Object.fromEntries(
          [...document.querySelectorAll('.tree-row')].map((row) => [
            row.querySelector('.tree-name').textContent,
            [...row.classList].filter((name) => name.startsWith('mark-') || name === 'ignored').join(),
          ]),
        ),
      );
      assert.deepEqual(marks, {
        docs: '',
        out: 'ignored',
        'src/main': '',
        '.gitignore': '',
        'fresh.txt': 'mark-new',
        'notes.txt': 'mark-modified',
      });

      await window.click('.tree-row.dir', 'docs');
      await waitForRow(window, 'file2.txt');
      assert.deepEqual((await treeNames(window)).slice(0, 3), ['docs/', 'file2.txt', 'file10.txt']);

      // Something else makes and deletes files: a CLI, here the shell.
      await window.click('.terminal-host, .xterm');
      await window.type('echo hi> docs/from-the-shell.txt');
      await window.press('Enter');
      await waitForRow(window, 'from-the-shell.txt');
      await rm(path.join(project.dir, 'docs', 'file2.txt'));
      await waitForRow(window, 'file2.txt', false);

      // A new file, named in the tree.
      await window.click('.tree-row.dir', 'src/main', { button: 'right' });
      await window.click('.menu-item', 'New file');
      await window.waitFor('the name box', () => document.activeElement?.matches('.tree-input'));
      await window.type('util.js');
      await window.press('Enter');
      await waitForRow(window, 'util.js');
      await waitForDocument(window, 'src/main/util.js');
      assert.equal(await project.read('src/main/util.js'), '');

      // Renaming to a taken name is refused, and the box stays to correct it.
      await window.click('.tree-row.file', 'util.js');
      await window.press('F2');
      await window.waitFor('the name box', () => document.activeElement?.matches('.tree-input'));
      await window.press('a', { ctrl: true });
      await window.type('math.js');
      await window.press('Enter');
      await window.waitFor('the reason', () => /exist|already/i.test(document.querySelector('#message')?.textContent ?? document.body.textContent));
      assert.equal(await project.read('src/main/math.js'), FILES['src/main/math.js']);
      await window.press('a', { ctrl: true });
      await window.type('helpers.js');
      await window.press('Enter');
      await waitForRow(window, 'helpers.js');
      await waitForRow(window, 'util.js', false);
      assert.ok(existsSync(path.join(project.dir, 'src/main/helpers.js')));
      await waitForDocument(window, 'src/main/helpers.js');

      // Drag it into docs, and drop a file from Explorer there.
      await window.drag(['.tree-row.file', 'helpers.js'], ['.tree-row.dir', 'docs']);
      await window.waitFor('the move', () =>
        window.cliws.documents().some((doc) => doc.path === 'docs/helpers.js'),
      );
      assert.ok(existsSync(path.join(project.dir, 'docs/helpers.js')));
      assert.ok(!existsSync(path.join(project.dir, 'src/main/helpers.js')));
      await waitForDocument(window, 'docs/helpers.js');
      const outside = path.join(project.home.root, 'dropped.txt');
      await writeFile(outside, 'from Explorer');
      // A CLI makes a file just before the button is let go: the row under the pointer has to stay.
      const holding = async () => {
        await project.write('docs/meanwhile.txt', 'm\n');
        await window.look(async () => {
          document.querySelector('.review button[aria-label^="Refresh"], .review button[aria-label^="Look"]').click();
          await new Promise((done) => setTimeout(done, 400));
        });
      };
      await window.dropFiles([outside], '.tree-row.dir', 'docs', { holding });
      await waitForRow(window, 'dropped.txt');
      await waitForRow(window, 'meanwhile.txt');
      assert.equal(await project.read('docs/dropped.txt'), 'from Explorer');

      // Delete asks; Cancel keeps it.
      await window.click('.tree-row.file', 'dropped.txt');
      await waitForDocument(window, 'docs/dropped.txt');
      await window.press('Delete');
      await window.click('.dialog-confirm .dialog-cancel');
      assert.ok(existsSync(path.join(project.dir, 'docs/dropped.txt')));

      await window.click('.tree-row.file', 'fresh.txt', { button: 'right' });
      await window.click('.menu-item', 'Stage');
      await window.waitFor('the staged mark', () =>
        [...document.querySelectorAll('.tree-row.mark-staged')].some((row) => row.textContent.includes('fresh.txt')),
      );
      assert.match(git(project.dir, 'status', '--porcelain', 'fresh.txt'), /^A /);
      await window.screenshot('files-tree');

      // Too big to go through the window: it says so, and nothing is copied.
      const big = path.join(project.home.root, 'big.bin');
      await writeFile(big, Buffer.alloc(25 * 1024 * 1024 + 1));
      await window.dropFiles([big], '.tree-row.dir', 'docs');
      await window.waitFor('the limit', () => /big\.bin is over 25 MB/.test(document.body.textContent));
      assert.ok(!existsSync(path.join(project.dir, 'docs/big.bin')));
      assert.deepEqual(window.problems, []);
    });
  });

  test('files are copied and pasted in the tree, and from File Explorer', async () => {
    await withProject({ files: FILES, shell: false }, async (window, project) => {
      const selected = (name) =>
        window.waitFor(`${name} selected`, (name) => document.querySelector('.tree-row[aria-selected="true"]')?.dataset.path === name, name);
      const pick = async (row, item) => {
        await window.click('.tree-row', row, { button: 'right' });
        await window.click('.menu-item', item);
      };
      await window.click('#toggle-files');
      await openText(window, 'notes.txt');
      await window.click('.tree-row.file', 'notes.txt');

      // By keys, into the folder that is selected then.
      await window.press('c', { ctrl: true });
      await window.waitFor('that it is copied', () => /Copied notes\.txt/.test(document.querySelector('#status-left').textContent));
      assert.equal(await readFile(project.home.clipboard, 'utf8'), path.join(project.dir, 'notes.txt'));
      await window.click('.tree-row.dir', 'docs');
      await window.press('v', { ctrl: true });
      await selected('docs/notes.txt');
      assert.equal(await project.read('docs/notes.txt'), FILES['notes.txt']);
      assert.equal(await project.read('notes.txt'), FILES['notes.txt']);

      // Once more in the same place: nothing is replaced.
      await window.press('v', { ctrl: true });
      await selected('docs/notes copy.txt');
      assert.deepEqual((await treeNames(window)).slice(0, 5), ['docs/', 'file2.txt', 'file10.txt', 'notes copy.txt', 'notes.txt']);

      // By menu, a whole folder.
      await pick('docs', 'Copy');
      await pick('out', 'Paste');
      await selected('out/docs');
      assert.equal(await project.read('out/docs/file2.txt'), 'two\n');

      // From File Explorer: a folder and a file over the 25 MB that can be dropped. What can't be copied is named.
      const desktop = path.join(project.home.root, 'desktop');
      await mkdir(path.join(desktop, 'photos', 'summer'), { recursive: true });
      await writeFile(path.join(desktop, 'photos', 'summer', 'beach.txt'), 'sand');
      await writeFile(path.join(desktop, 'big.bin'), Buffer.alloc(26 * 1024 * 1024));
      await mkdir(project.home.codex);
      await writeFile(path.join(project.home.codex, 'auth.json'), 'sesame');
      const copied = [path.join(desktop, 'photos'), path.join(desktop, 'big.bin'), path.join(project.home.codex, 'auth.json')];
      await writeFile(project.home.clipboard, copied.join('\n'));
      await pick('src/main', 'Paste');
      await waitForRow(window, 'big.bin');
      await window.waitFor('the reason', () => /auth\.json can hold Codex CLI's login/.test(document.querySelector('#status-left').textContent));
      await window.screenshot('files-paste');
      assert.equal(await project.read('src/main/photos/summer/beach.txt'), 'sand');
      assert.equal((await project.bytes('src/main/big.bin')).length, 26 * 1024 * 1024);
      assert.ok(!existsSync(path.join(project.dir, 'src/main/auth.json')));

      // Nothing to paste: it says what to do.
      await rm(project.home.clipboard);
      await window.click('.tree-row.file', '.gitignore');
      await window.press('v', { ctrl: true });
      await window.waitFor('what to do', () => /Copy a file or a folder first/.test(document.querySelector('#status-left').textContent));
      assert.deepEqual(window.problems, []);
    });
  });

  test('edits save themselves, and never over a change made meanwhile', async () => {
    const more = Object.fromEntries(Array.from({ length: 12 }, (_, i) => [`z${i + 1}.txt`, 'z\n']));
    await withProject({ files: { ...FILES, ...more } }, async (window, project) => {
      await window.click('#toggle-files');
      await openText(window, 'z12.txt');
      const inView = await window.look(() => {
        const row = document.querySelector('.tree-row[aria-selected="true"]').getBoundingClientRect();
        const tree = document.querySelector('.file-tree').getBoundingClientRect();
        return row.top >= tree.top && row.bottom <= tree.bottom + 1;
      });
      assert.ok(inView, 'the document makes the tree shorter; its row is still in sight');
      await window.click('.doc-close');
      await openText(window, 'notes.txt');

      // By itself, a moment after the last key; only the edit changes.
      await window.click('.view-line', 'two');
      await window.press('End');
      await showsDot(window, () => window.type(' and a half'));
      await waitForDocument(window, 'notes.txt', { dirty: false });
      assert.equal(await project.read('notes.txt'), 'one\r\ntwo and a half\r\nthree\r\n');

      // Without edits it follows the disk, and the cursor stays.
      const before = (await waitForDocument(window, 'notes.txt')).cursor;
      await project.write('notes.txt', 'one\r\ntwo and a half\r\nthree\r\nfour\r\n');
      await window.waitFor('line four', () => window.cliws.documents()[0].text.includes('four'));
      assert.deepEqual((await waitForDocument(window, 'notes.txt', { dirty: false })).cursor, before);

      // Someone else writes while there are edits: nothing is lost on either side.
      await window.type('!');
      await project.write('notes.txt', 'theirs\r\n');
      await window.waitFor('the banner', (banner) => document.querySelector(banner)?.textContent.includes('changed on disk'), BANNER);
      assert.equal(await project.read('notes.txt'), 'theirs\r\n');
      await window.click(`${BANNER} button`, 'Compare');
      await window.waitFor('the comparison', () => document.querySelector('.monaco-diff-editor')?.textContent.includes('theirs'));
      await window.screenshot('files-conflict');
      await window.click(`${BANNER} button`, 'Keep my edits');
      await window.waitFor('the reminder', () => document.querySelector('.doc-state:not([hidden])'));
      assert.equal(await project.read('notes.txt'), 'theirs\r\n');
      await window.click('.doc-state');
      await window.click(`${BANNER} button`, 'Overwrite');
      await waitForDocument(window, 'notes.txt', { dirty: false, conflict: false });
      assert.equal(await project.read('notes.txt'), 'one\r\ntwo and a half!\r\nthree\r\nfour\r\n');

      // And the other way: take theirs.
      await window.click('.view-line', 'three');
      await window.type('x');
      await project.write('notes.txt', 'theirs again\r\n');
      await window.click(`${BANNER} button`, 'Reload');
      assert.equal((await waitForDocument(window, 'notes.txt', { dirty: false, conflict: false })).text, 'theirs again\r\n');

      // Settings are remembered; Ctrl+S saves at once.
      await window.click('.doc-bar button[aria-label="More"]');
      await window.click('.menu-item', 'Add a final newline');
      await window.click('.tree-row.dir', 'docs');
      await openText(window, 'docs/file2.txt');
      await window.click('.view-line', 'two');
      await window.press('a', { ctrl: true });
      await window.type('no newline');
      await window.press('s', { ctrl: true });
      await waitForDocument(window, 'docs/file2.txt', { dirty: false });
      assert.equal(await project.read('docs/file2.txt'), 'no newline\n');

      // Closing the window right after typing saves too; the shell makes it ask.
      await window.press('Home', { ctrl: true });
      await window.type('last words, ');
      await window.click('#win-close');
      assert.equal(await window.closes(() => window.click('.dialog-confirm .dialog-actions button:not(.dialog-cancel)')), 0);
      assert.equal(await project.read('docs/file2.txt'), 'last words, no newline\n');
      assert.deepEqual(window.problems, []);
    });
  });

  test('line endings stay as they are, and mixed ones until the user agrees', async () => {
    const mixed = 'one\r\ntwo\nthree\r\n';
    await withProject({ files: { 'mixed.txt': mixed, 'other.txt': 'other\n' } }, async (window, project) => {
      await window.click('#toggle-files');
      await openText(window, 'mixed.txt');
      await window.waitFor('the question', (banner) => document.querySelector(banner)?.textContent.includes('mixes line endings'), BANNER);
      await window.click('.view-line', 'two');
      await window.type('x');
      await window.press('s', { ctrl: true });
      await openText(window, 'other.txt');
      await openText(window, 'mixed.txt');
      assert.equal((await waitForDocument(window, 'mixed.txt')).dirty, false);
      await project.stays('mixed.txt', mixed);

      await window.click(`${BANNER} button`, 'Edit anyway');
      await window.click('.view-line', 'two');
      await window.press('End');
      await window.type('!');
      await window.waitFor('the edit', () => window.cliws.documents().some((doc) => doc.text.includes('two!')));
      await waitForDocument(window, 'mixed.txt', { dirty: false });
      assert.equal(await project.read('mixed.txt'), 'one\r\ntwo!\r\nthree\r\n');

      // New files get the system's line endings, except shell scripts.
      const usual = process.platform === 'win32' ? '\r\n' : '\n';
      for (const [name, eol] of [['new.txt', usual], ['new.sh', '\n']]) {
        await window.click('.files-bar button[aria-label="New file"]');
        await window.waitFor('the name box', () => document.activeElement?.matches('.tree-input'));
        await window.type(name);
        await window.press('Enter');
        await waitForDocument(window, name);
        await window.waitFor('the empty file in the editor', () => document.activeElement?.closest('.monaco-editor') !== null);
        await window.type('a');
        await window.press('Enter');
        await window.type('b');
        await project.becomes(name, `a${eol}b`);
      }
      assert.deepEqual(window.problems, []);
    });
  });

  test('files are found by name and by text, and git tells about lines', async () => {
    await withProject({ files: FILES }, async (window, project) => {
      await window.click('#toggle-files');
      await waitForRow(window, 'notes.txt');
      const found = () => window.look(() => [...document.querySelectorAll('.file-results [role="option"]')].map((row) => row.textContent));

      await window.click('.files-find');
      await window.type('math');
      await window.waitFor('math.js', () => document.querySelector('.file-results .found-name')?.textContent.includes('math.js'));
      assert.equal((await found()).length, 1);
      await window.press('Enter');
      await waitForDocument(window, 'src/main/math.js');

      await window.fill('.files-find', 'RETURN A');
      await window.press('Enter', { ctrl: true });
      await window.waitFor('the line', () => document.querySelector('.found-line'));
      assert.deepEqual(await found(), ['2return a + b;']);
      await window.click('.find-option', 'Aa');
      await window.waitFor('no match with case', () => document.querySelector('.file-results')?.textContent.includes('Nothing found'));
      await window.fill('.files-find', 'add\\(\\d');
      await window.click('.find-option', '.*');
      await window.waitFor('the regular expression', () => document.querySelector('.found-line')?.textContent.includes('add(1, 2)'));
      await window.click('.found-line');
      assert.equal((await waitForDocument(window, 'src/main/app.js', { mode: 'text' })).cursor.line, 3);

      // Who wrote the line, and what changed since.
      await window.waitFor('the author', () => document.querySelector('.doc-blame')?.textContent.includes('Ada Example'));
      await window.click('.view-line', 'console');
      await window.press('End');
      await window.type(' // sum');
      await waitForDocument(window, 'src/main/app.js', { dirty: false });
      await window.click('.doc-changes');
      await window.waitFor('the comparison', () => document.querySelector('.monaco-diff-editor .line-insert'));
      await window.screenshot('files-changes');

      // A comment on that line goes into the review.
      await window.click('.doc-bar button[aria-label="More"]');
      await window.click('.menu-item', 'Comment on the selected lines');
      await window.type('Say why.');
      await window.press('Enter', { ctrl: true });
      await window.waitFor('the comment', () => /1 comment/.test(document.querySelector('.review-notes:not([hidden])')?.textContent ?? ''));
      await window.catchCopies();
      await window.click('.review-notes button', 'Copy review');
      const review = await window.copied(1);
      assert.match(review, /src\/main\/app\.js, line 3\b/);
      assert.match(review, /console\.log\(add\(1, 2\)\); \/\/ sum/);
      assert.match(review, /Say why\./);

      await window.click('.doc-changes');
      await window.click('.view-line', 'import');
      await window.waitFor('the author', () => !document.querySelector('.doc-blame')?.disabled);
      await window.click('.doc-blame');
      await window.waitFor('the commit', () => document.querySelector('.detail-subject')?.textContent === 'First version');

      // From the review to the whole file.
      await window.click('.review-tab', 'Changes');
      await window.click('.diff-head button', 'Open file');
      await waitForDocument(window, 'src/main/app.js');
      assert.equal(git(project.dir, 'status', '--porcelain'), ' M src/main/app.js\n');
      assert.deepEqual(window.problems, []);
    });
  });

  test('a comparison closed before it was worked out leaves no error', async () => {
    await withProject({ files: FILES, uncommitted: { 'notes.txt': 'one\r\n2\r\nthree\r\n' } }, async (window) => {
      await window.click('#toggle-files');
      // The editor's worker answers only when it's told to, like one that is still starting on a busy computer.
      await window.look(() => {
        const { set, get } = Object.getOwnPropertyDescriptor(Worker.prototype, 'onmessage');
        const waiting = [];
        globalThis.answers = () => {
          globalThis.answers = null;
          for (const answer of waiting) answer();
        };
        Object.defineProperty(Worker.prototype, 'onmessage', {
          configurable: true,
          get,
          set(listener) {
            const later = (event) => (globalThis.answers ? waiting.push(() => listener(event)) : listener(event));
            set.call(this, listener && later);
          },
        });
      });
      await openText(window, 'notes.txt');
      await window.click('.doc-changes');
      await window.waitFor('the comparison', () => document.querySelector('.monaco-diff-editor')?.textContent.includes('two'));
      await window.click('.doc-changes');
      await window.waitFor('the text alone', () => document.querySelector('.code-view:not([hidden]) .view-line'));
      await sleep(100); // Monaco lets go of the comparison a moment later
      await window.look(() => globalThis.answers());
      await sleep(1000);
      assert.deepEqual(window.problems, []);

      // The next one works.
      await window.click('.doc-changes');
      await window.waitFor('the changed line', () => document.querySelector('.monaco-diff-editor .line-insert'));
      assert.deepEqual(window.problems, []);
    });
  });

  const editorShows = (window) => window.waitFor('the editor', () => document.querySelector('.code-view:not([hidden]) .view-line'));

  test('a file that is still loading leaves the keys where the user went', async () => {
    await withProject({ files: FILES, shell: false }, async (window, project) => {
      await window.click('#toggle-files');
      await window.click('.files-find');
      await window.type('math');
      await window.waitFor('math.js', () => document.querySelector('.file-results .found-name')?.textContent.includes('math.js'));
      await window.press('Enter');
      await window.click('.files-find'); // before the editor is there
      await editorShows(window);
      await sleep(500);
      await window.type('s');
      assert.equal(await window.look(() => document.querySelector('.files-find').value), 'maths');
      await project.stays('src/main/math.js', FILES['src/main/math.js']);

      // Whoever stays gets the editor.
      await window.fill('.files-find', 'file2');
      await window.waitFor('file2.txt', () => document.querySelector('.file-results .found-name')?.textContent.includes('file2.txt'));
      await window.press('Enter');
      await window.waitFor('the keys in the editor', () => document.activeElement.closest('.code-view'));
    });
  });

  test('a file that opens never takes the keys from the terminal', async () => {
    await withProject({ files: FILES, uncommitted: { 'notes.txt': 'one\r\n2\r\n' } }, async (window, project) => {
      const inTerminal = () => window.look(() => Boolean(document.activeElement.closest('.terminal-host')));
      await window.click('#toggle-review');
      await window.click('.file-row', 'notes.txt');
      await window.click('.diff-head button', 'Open file');
      await window.click('.xterm'); // Files and the editor are still loading
      await editorShows(window);
      await sleep(500);
      assert.ok(await inTerminal(), 'after Open file');

      // Clicking elsewhere keeps the name that was typed, and opens the new file.
      await window.click('.files-view button[aria-label="New file"], button[aria-label="New file"]');
      await window.waitFor('the name', () => document.activeElement.matches('.tree-input'));
      await window.type('ideas.txt');
      await window.click('.xterm');
      await waitForDocument(window, 'ideas.txt');
      await sleep(500);
      assert.ok(await inTerminal(), 'after naming a new file');
      await window.type('echo typed> here.txt');
      await window.press('Enter');
      await waitForRow(window, 'here.txt');
      await project.stays('ideas.txt', '');
    });
  });

  test('Files works outside a repository, and stays out of the terminal', async () => {
    await withProject({ files: { 'a.json': '{\n  "a": 1\n}\n', 'latin.txt': Buffer.from([0x63, 0x61, 0x66, 0xe9]) }, repo: false }, async (window, project) => {
      // The panel makes the terminal narrower, which wraps its lines.
      const typed = async () => (await window.tabs())[0].screen.replace(/\s+/g, '');
      const screen = await typed();
      await window.press('e', { ctrl: true, shift: true });
      await openText(window, 'a.json');
      await window.click('.view-line', '"a"');
      await window.press('End');
      await window.type(',');
      await window.waitFor('the mistake', () => document.querySelector('.squiggly-error'));
      await waitForDocument(window, 'a.json', { dirty: false });
      assert.equal(await project.read('a.json'), '{\n  "a": 1,\n}\n');

      await openText(window, 'latin.txt');
      await window.waitFor('why it is read-only', (banner) => /read-only/i.test(document.querySelector(banner)?.textContent ?? ''), BANNER);
      await window.click('.view-line');
      await window.type('x');
      assert.equal((await project.bytes('latin.txt')).length, 4);

      await window.press('e', { ctrl: true, shift: true });
      await window.waitFor('the panel to close', () => document.querySelector('.review[hidden], #review[hidden]'));
      assert.equal(await typed(), screen, 'nothing was typed into the session');
      assert.deepEqual(window.problems, []);
    });
  });

  // What a list shows can change between pressing the button and letting it go.
  const meanwhile = (change, wait = NEXT_LOOK) => ({
    holding: async () => {
      await change();
      await sleep(wait);
    },
  });

  test('a click on the tree counts when a file appears during it', async () => {
    await withProject({ files: FILES }, async (window, project) => {
      await window.click('#toggle-files');
      await waitForRow(window, 'notes.txt');
      await window.click('.tree-row.dir', 'docs', meanwhile(() => project.write('zz-new.txt', 'z\n')));
      await waitForRow(window, 'file10.txt');
      await waitForRow(window, 'zz-new.txt');
    });
  });

  test('a click on an open file counts when another one is saved during it', async () => {
    await withProject({ files: FILES }, async (window, project) => {
      await window.click('#toggle-files');
      await openText(window, 'notes.txt');
      await openText(window, '.gitignore');
      await window.click('.view-line');
      await showsDot(window, () => window.type('X'));
      await window.click('.doc-tab', 'notes.txt', meanwhile(() => project.becomes('.gitignore', 'out/X\n'), 300));
      await waitForDocument(window, 'notes.txt');
      await window.waitFor('no dot', () => !document.querySelector('.doc-tab .doc-dot:not([hidden])'));
    });
  });

  test('Stage counts when another file changes during the click', async () => {
    await withProject({ files: FILES, uncommitted: { 'notes.txt': 'one\r\n2\r\n' } }, async (window, project) => {
      await window.click('#toggle-review');
      await window.click('.file-row', 'notes.txt'); // its buttons show while the pointer is on it
      await window.click('.file-row [aria-label="Stage"]', '', meanwhile(() => project.write('fresh.txt', 'new\n')));
      await window.waitFor('the staged file', () => document.querySelector('.file-row[data-section="staged"][data-path="notes.txt"]'));
      await window.waitFor('the new file', () => document.querySelector('.file-row[data-path="fresh.txt"]'));
    });
  });

  test('a click on a commit counts when another one is made during it', async () => {
    await withProject({ files: FILES }, async (window, project) => {
      await window.click('#toggle-review');
      await window.click('.review-tab', 'History');
      const commit = () => git(project.dir, 'commit', '-q', '--allow-empty', '-m', 'Second version');
      await window.click('.commit-row', 'First version', meanwhile(commit));
      await window.waitFor('the commit', () => document.querySelector('.commit-detail').textContent.includes('First version'));
      await window.waitFor('the new commit', () => document.querySelector('.commit-list').textContent.includes('Second version'));
    });
  });

  test('a click on a worktree counts when another one is made during it', async () => {
    await withProject({ files: FILES }, async (window, project) => {
      await window.click('#toggle-review');
      await window.click('.review-tab', 'Worktrees');
      const add = () => git(project.dir, 'worktree', 'add', '-q', '-b', 'other', path.join(project.home.root, 'other'));
      await window.click('.worktree button', 'Open…', meanwhile(add));
      await window.waitFor('the menu', () => document.querySelector('.menu-item'));
      await window.waitFor('the new worktree', () => document.querySelectorAll('.worktree').length === 2);
    });
  });

  test('git from the tree: stage, unstage, discard, and only in one directory', async () => {
    const files = { ...FILES, 'src/other.js': 'let sum;\n', '.codex/config.toml': 'model = "a"\n' };
    const uncommitted = { 'src/main/math.js': 'changed\n', '.codex/config.toml': 'model = "b"\n' };
    await withProject({ files, uncommitted }, async (window, project) => {
      const menu = async (row, item) => {
        await window.click('.tree-row', row, { button: 'right' });
        await window.click('.menu-item', item);
      };
      // Without its lock on the index, or the app's git, started by the click just now, may find it taken.
      const now = () => git(project.dir, '--no-optional-locks', 'status', '--porcelain', 'src');
      const status = async (expected) => {
        for (let i = 0; i < 50 && now() !== expected; i++) await sleep(100);
        assert.equal(now(), expected);
      };
      await window.click('#toggle-files');
      await waitForRow(window, 'notes.txt');
      assert.ok(await window.look(() => document.querySelector('.tree-row.mark-inside[data-path="src"]')), 'a closed directory says something changed in it');
      await window.click('.tree-row.dir', 'src');
      await window.click('.tree-row.dir', 'main');
      await waitForRow(window, 'math.js');

      await window.catchCopies();
      await menu('math.js', 'Copy relative path');
      assert.equal(await window.copied(1), 'src/main/math.js');
      await menu('math.js', 'Copy path');
      assert.equal(await window.copied(2), path.join(project.dir, 'src', 'main', 'math.js'));
      await menu('math.js', 'Stage');
      await status('M  src/main/math.js\n');
      await window.waitFor('the staged mark', () => document.querySelector('.tree-row.mark-staged'));
      await menu('math.js', 'Unstage');
      await status(' M src/main/math.js\n');
      await window.waitFor('the changed mark', () => document.querySelector('.tree-row.file.mark-modified'));
      await menu('math.js', 'Discard changes');
      await window.click('.dialog-confirm .dialog-cancel');
      assert.equal(await project.read('src/main/math.js'), 'changed\n');
      await menu('math.js', 'Discard changes');
      await window.click('.dialog-confirm .dialog-actions button:not(.dialog-cancel)');
      await project.becomes('src/main/math.js', FILES['src/main/math.js']);

      // What is selected and where the tree is scrolled to stay when something appears.
      await window.click('.tree-row.dir', 'docs');
      await waitForRow(window, 'file10.txt');
      await openText(window, 'notes.txt');
      const place = () =>
        window.look(() => {
          const tree = document.querySelector('.file-tree');
          return [tree.scrollTop, tree.querySelector('[aria-selected="true"]')?.dataset.path];
        });
      const before = await place();
      assert.ok(before[0] > 0, 'the tree is scrolled');
      await project.write('zz-last.txt', 'z\n');
      await waitForRow(window, 'zz-last.txt');
      assert.deepEqual(await place(), before);

      const found = () => window.look(() => [...document.querySelectorAll('.file-results .found-line')].map((row) => row.dataset.path));
      await menu('main', 'Find in this folder');
      await window.type('add');
      await window.waitFor('what is found', () => document.querySelectorAll('.found-line').length === 3);
      await window.fill('.files-find', 'sum');
      await window.waitFor('nothing there', () => /Nothing found/.test(document.querySelector('.file-results').textContent));
      await window.click('.files-scope button');
      await window.waitFor('it everywhere', () => document.querySelector('.found-line'));
      assert.deepEqual(await found(), ['src/other.js']);
      assert.deepEqual(window.problems, []);
    });
  });

  test('the same file in two workspaces never brings an old text back', async () => {
    await withProject({ files: { 'src/a.txt': 'old\n', 'src/b.txt': 'b\n' }, also: { inner: 'src' } }, async (window, project) => {
      await window.click('#toggle-files');
      await window.click('.tree-row.dir', 'src');
      await openText(window, 'src/a.txt');

      // Another tab, on the directory inside; meanwhile a CLI writes the file.
      await window.click('#workspace-list li', 'inner');
      await window.click('.menu-item', 'Shell');
      await waitForRow(window, 'a.txt');
      await waitForRow(window, 'src', false);
      await project.write('src/a.txt', 'from the CLI\n');
      await openText(window, 'a.txt');
      assert.equal((await waitForDocument(window, 'a.txt', { dirty: false })).text, 'from the CLI\n');
      await window.waitFor('it in the editor', () => document.querySelector('.view-line')?.textContent.includes('from'));
      await window.click('.view-line', 'CLI');
      await openText(window, 'b.txt');
      await project.stays('src/a.txt', 'from the CLI\n');

      // An edit here shows up there.
      await openText(window, 'a.txt');
      await window.click('.view-line', 'CLI');
      await window.press('End');
      await window.type('!');
      await project.becomes('src/a.txt', 'from the CLI!\n');
      await window.press('Tab', { ctrl: true });
      await waitForDocument(window, 'src/a.txt', { dirty: false, text: 'from the CLI!\n' });
      await project.stays('src/a.txt', 'from the CLI!\n');
      assert.deepEqual(window.problems, []);
    });
  });

  test('what it won\'t open, and files deleted meanwhile', async () => {
    const files = {
      '.codex/auth.json': '{"token":"sesame"}',
      'codex-work/auth.json': '{"token":"sesame"}',
      'huge.md': Buffer.alloc(10 * 1024 * 1024 + 1, 'x\n'),
      'gone.txt': 'still here\n',
    };
    // A profile that keeps Codex's login somewhere else.
    const profiles = [{ name: 'work', tool: 'codex', env: { CODEX_HOME: 'codex-work' } }];
    await withProject({ files, repo: false, shell: false, profiles }, async (window, project) => {
      await window.press('e', { ctrl: true, shift: true });
      await window.click('.tree-row.dir', 'codex-work');
      await window.click('.tree-row.file', 'auth.json');
      await window.waitFor('why the profile\'s login stays closed', () => /codex-work\/auth\.json can hold/.test(document.body.textContent));
      await window.click('.tree-row.dir', 'codex-work');
      await waitForRow(window, 'auth.json', false);
      await window.click('.tree-row.dir', '.codex');
      await window.click('.tree-row.file', 'auth.json');
      await window.waitFor('why it stays closed', () => /\.codex\/auth\.json can hold/.test(document.body.textContent));
      assert.deepEqual(await window.look(() => window.cliws.documents()), []);
      await window.click('.files-find');
      await window.type('auth');
      await window.waitFor('that nothing has that name', () => /No file has that/.test(document.querySelector('.file-results').textContent));
      await window.press('Escape');

      // Too big for a page as well: it doesn't pretend to be empty.
      await window.click('.tree-row.file', 'huge.md');
      await window.waitFor('the reason', () => /too big/.test(document.querySelector('.doc-note:not([hidden])')?.textContent ?? ''));

      await openText(window, 'gone.txt');
      await rm(path.join(project.dir, 'gone.txt'));
      await window.waitFor('that it is gone', (banner) => /gone\.txt was deleted/.test(document.querySelector(banner)?.textContent ?? ''), BANNER);
      await window.click(`${BANNER} button`, 'Save it again');
      await project.becomes('gone.txt', 'still here\n');

      // Edits kept aside: Ctrl+S asks again, and the window doesn't close over them.
      await window.click('.view-line', 'still');
      await window.type('x');
      await project.write('gone.txt', 'theirs\n');
      await window.click(`${BANNER} button`, 'Keep my edits');
      await window.waitFor('the banner to go', () => document.querySelector('.doc-banner[hidden]'));
      await window.click('.view-line', 'still');
      const asked = await window.look(async () => {
        const at = document.activeElement;
        at.dispatchEvent(new KeyboardEvent('keydown', { key: 's', ctrlKey: true, bubbles: true, cancelable: true }));
        await new Promise((done) => setTimeout(done, 300));
        return !document.querySelector('.doc-banner').hidden;
      });
      assert.ok(asked, 'Ctrl+S shows the question at once');
      await window.click('#win-close');
      await window.click('.dialog-confirm .dialog-cancel');
      assert.equal(await project.read('gone.txt'), 'theirs\n');
      assert.deepEqual(window.problems, []);
    });
  });

  test('the editor finds, edits twice at once, wraps, and remembers that', async () => {
    const long = `${'word '.repeat(80)}\n`;
    await withProject({ files: { 'a.txt': `one two one\n${long}`, 'b.txt': 'b\n', 'c.txt': 'c1\nc2\n' } }, async (window, project) => {
      await window.click('#toggle-files');
      await openText(window, 'a.txt');

      await window.click('.view-line', 'two');
      await window.press('f', { ctrl: true });
      await window.waitFor('the search box', () => document.querySelector('.find-widget.visible'));
      await window.press('Escape');
      await window.press('Home', { ctrl: true });
      await window.press('d', { ctrl: true });
      await window.press('d', { ctrl: true });
      await window.type('1');

      // Leaving the editor saves at once, not only a second after the last key.
      await window.look(() => {
        const dot = () => document.querySelector('.doc-tab .doc-dot:not([hidden])');
        window.typed = performance.now();
        const timer = setInterval(() => {
          if (dot()) return;
          clearInterval(timer);
          window.took = performance.now() - window.typed;
        }, 5);
      });
      await window.click('.terminal-host, .xterm');
      const took = await window.waitFor('the save', () => window.took);
      assert.ok(took < 950, `saved ${took} ms after the last key`);
      assert.equal(await project.read('a.txt'), `1 two 1\n${long}`);

      // Word wrap and the minimap stay the way they were left.
      const wrapped = () => document.querySelectorAll('.code-host:not([hidden]) .view-line').length > 4;
      await window.waitFor('wrapped lines', wrapped);
      await window.click('.view-line', 'two');
      await window.press('z', { alt: true });
      await window.waitFor('long lines', () => document.querySelectorAll('.code-host:not([hidden]) .view-line').length <= 3);
      await window.click('.doc-bar button[aria-label="More"]');
      await window.click('.menu-item', 'Minimap');
      await window.waitFor('the minimap', () => document.querySelector('.minimap')?.clientWidth > 0);
      await window.reload();
      await window.click('#workspace-list li', 'demo');
      await window.press('Escape');
      await openText(window, 'a.txt'); // the panel is open again by itself
      await window.waitFor('the minimap again', () => document.querySelector('.minimap')?.clientWidth > 0);
      assert.ok(await window.look(() => document.querySelectorAll('.code-host:not([hidden]) .view-line').length <= 3), 'still not wrapped');

      // A middle click closes a document.
      await openText(window, 'b.txt');
      await window.click('.doc-tab', 'a.txt', { button: 'middle' });
      await window.waitFor('only b.txt', () => window.cliws.documents().map((doc) => doc.path).join() === 'b.txt');

      // Line endings that get mixed while the file is on show: it asks, and only then edits.
      await openText(window, 'c.txt');
      await project.write('c.txt', 'c1\nc2\nc3\r\n');
      await window.waitFor('the question', (banner) => /mixes line endings/.test(document.querySelector(banner)?.textContent ?? ''), BANNER);
      await window.click('.view-line', 'c3');
      await window.type('x');
      assert.equal((await waitForDocument(window, 'c.txt')).text.includes('x'), false, "it doesn't take what it can't save");
      await window.click(`${BANNER} button`, 'Edit anyway');
      await window.click('.view-line', 'c3');
      await window.press('End');
      await window.type('!');
      await project.becomes('c.txt', 'c1\nc2\nc3!\n');
      assert.deepEqual(window.problems, []);
    });
  });
});
