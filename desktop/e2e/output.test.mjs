// What a terminal's output offers, end to end. Run with `build.cmd e2e`.
// Which parts of a line name a file is tested in src/files/output.rs.

import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

import { waitForDocument, withProject } from './project.mjs';

const PRINT = process.platform === 'win32' ? 'type' : 'cat';
const LINK = '.xterm-screen.xterm-cursor-pointer'; // xterm.js's own mark, next to the underline it draws
const FILES = {
  'src/app.js': Array.from({ length: 40 }, (_, i) => `const line${i + 1} = ${i + 1};\n`).join(''),
  // Not one of the user's own: it's in a directory with a CLI's name.
  '.codex/auth.json': '{"token":"sesame"}\n',
};

/** Print the file `name` in the shell in front. */
async function print(window, name) {
  await window.type(`${PRINT} ${name}`);
  await window.press('Enter');
}

/**
 * Wait until `text`, which the pointer is on, is a link. The computer's own mouse, or a window that opens, can take the
 * pointer away meanwhile: then it goes back there.
 */
async function link(window, text) {
  for (let tries = 1; ; tries++) {
    for (let i = 0; i < 40; i++) {
      if (await window.look((link) => Boolean(document.querySelector(link)), LINK)) return;
      await sleep(50);
    }
    if (tries === 5) break;
    await window.pointAt(text);
  }
  await window.screenshot('failed-link');
  throw new Error(`${text} isn't a link`);
}
const noLink = (window) => window.waitFor('no link under the pointer', (link) => !document.querySelector(link), LINK);
/** How often the window asked which files a line names. */
const asked = (window) =>
  window.look(() => performance.getEntriesByType('resource').filter(({ name }) => name.endsWith('/output_links')).length);
const filesOpen = (window) => window.look(() => document.querySelector('.files-view').getClientRects().length > 0);

describe('Output', { concurrency: 2 }, () => {
  test('Ctrl+click on a path opens the file at that line', async () => {
    const out = 'error at src/app.js:12:7 here\nmissing src/gone.js:3 here\nlogin .codex/auth.json:1 here\n';
    await withProject({ files: { ...FILES, 'out.txt': out } }, async (window, project) => {
      await print(window, 'out.txt');
      // Pointing at it shows nothing, until Ctrl is held.
      await window.pointAt('src/app.js:12:7');
      await sleep(500);
      assert.equal(await window.look((link) => document.querySelector(link), LINK), null);
      assert.equal(await asked(window), 0, 'and nothing is looked up');
      await window.holdingCtrl(async () => {
        await link(window, 'src/app.js:12:7');
        await window.screenshot('output-path');
        // Away, and back to the very same place.
        await window.hover('.tab');
        await noLink(window);
        await window.pointAt('src/app.js:12:7');
        await window.waitFor('the link again', (link) => document.querySelector(link), LINK);
        // Two that are no links: a file that isn't there, and one with a login.
        for (const text of ['src/gone.js:3', '.codex/auth.json:1']) {
          const before = await asked(window);
          await window.pointAt(text);
          await noLink(window);
          await window.waitFor('the answer', (before) => performance.getEntriesByType('resource').filter(({ name }) => name.endsWith('/output_links')).length > before, before);
          await sleep(300);
          assert.equal(await window.look((link) => document.querySelector(link), LINK), null, text);
        }
        await window.pointAt('src/app.js:12:7');
        await link(window, 'src/app.js:12:7');
      });
      await noLink(window);
      assert.equal(await filesOpen(window), false);

      await window.holdingCtrl(async () => {
        await window.pointAt('src/app.js:12:7');
        await link(window, 'src/app.js:12:7');
        await window.clickOutput('src/app.js:12:7');
        await waitForDocument(window, 'src/app.js');
      });
      const cursorAt = (line, column) =>
        window.waitFor(
          `the cursor at ${line}:${column}`,
          (line, column) => {
            const { cursor } = window.cliws.documents().find((doc) => doc.active);
            return cursor?.line === line && cursor.column === column;
          },
          line,
          column,
        );
      await cursorAt(12, 7);
      await window.waitFor('that line in the editor', () =>
        [...document.querySelectorAll('.code-view .view-line')].some((line) => /const\s+line12\b/.test(line.textContent)),
      );
      await window.screenshot('output-path-opened');
      // The keyboard stays where it was: what is typed now is for the shell, not for the file.
      await window.type('echo still-here');
      await window.press('Enter');
      await window.waitFor('the keys in the shell', () => /^still-here/m.test(window.cliws.tabs()[0].screen));
      await project.stays('src/app.js', FILES['src/app.js']);

      // A path that goes on in the next row is one link.
      const { cols } = await window.look(() => window.cliws.tabs()[0].panes[0].size);
      await project.write('wide.txt', `${'-'.repeat(cols - 8)} src/app.js:20 there\n`);
      await print(window, 'wide.txt');
      await window.holdingCtrl(async () => {
        await window.pointAt('.js:2');
        await link(window, '.js:2');
        await window.screenshot('output-path-wrapped');
        await window.clickOutput('.js:2');
        await cursorAt(20, 1);
      });
      assert.deepEqual(window.problems, []);
    });
  });

  test('output that rushes by is looked at when it stops', async () => {
    const rush = `import { existsSync } from 'node:fs';
console.log('first src/app.js:12');
let line = 0;
const timer = setInterval(() => {
  if (!line && !existsSync('go.txt')) return;
  console.log('at src/app.js:' + ++line);
  if (line === 300) clearInterval(timer);
}, 10);
`;
    await withProject({ files: { ...FILES, 'rush.mjs': rush } }, async (window, project) => {
      await window.type('node rush.mjs');
      await window.press('Enter');
      await window.pointAt('src/app.js:12');
      await window.holdingCtrl(async () => {
        await link(window, 'src/app.js:12');
        await window.look(() => performance.setResourceTimingBufferSize(10_000)); // or it stops counting at 250
        const before = await asked(window);
        const started = performance.now();
        await project.write('go.txt', '');
        await window.waitFor('the last line', () => window.cliws.tabs()[0].screen.includes('at src/app.js:300'));
        await link(window, 'at src/app.js:300');
        const more = (await asked(window)) - before;
        // Only a line that stayed for 60 ms is looked up. On a busy computer the output takes longer, with more pauses.
        const most = Math.ceil((performance.now() - started) / 60);
        assert.ok(more > 0 && more <= most, `asked ${more} times during 300 lines, ${most} would be fine`);
      });
      assert.deepEqual(window.problems, []);
    });
  });

  test('without Ctrl a click selects, or goes to the program, as ever', async () => {
    // A program that follows the mouse, and writes down what it hears.
    const program = `import { appendFileSync } from 'node:fs';
process.stdin.setRawMode(true);
process.stdin.on('data', (data) => appendFileSync('heard.txt', JSON.stringify(String(data)) + '\\n'));
appendFileSync('heard.txt', '');
process.stdout.write('\\x1b[?1003h\\x1b[?1006hmouse on, see src/app.js:12\\r\\n');
`;
    const files = { ...FILES, 'out.txt': 'see src/app.js:12 now\n', 'mouse.mjs': program };
    await withProject({ files }, async (window, project) => {
      await window.catchCopies();
      await print(window, 'out.txt');
      await window.clickOutput('src/app.js:12', { count: 2 });
      await window.press('c', { ctrl: true, shift: true });
      assert.match(await window.copied(1), /src\/app\.js/);
      assert.equal(await filesOpen(window), false);

      await window.type('node mouse.mjs');
      await window.press('Enter');
      await window.waitFor('the program to want the mouse', () => document.querySelector('.xterm.enable-mouse-events'));
      await window.clickOutput('src/app.js:12');
      const heard = () => project.read('heard.txt');
      for (let i = 0; i < 50 && !/\[<0;\d+;\d+m/.test(await heard()); i++) await sleep(100);
      const click = await heard();
      assert.match(click, /\[<35;\d+;\d+M/, 'the pointer that comes');
      assert.match(click, /\[<0;\d+;\d+M.*\[<0;\d+;\d+m/s, 'the press and the release');
      assert.equal(await filesOpen(window), false);

      await window.holdingCtrl(async () => {
        await window.pointAt('src/app.js:12');
        await link(window, 'src/app.js:12');
        await window.clickOutput('src/app.js:12');
        await waitForDocument(window, 'src/app.js');
      });
      await sleep(500);
      // At most that the pointer is still there, now with Ctrl.
      const [, cell] = /<0;(\d+;\d+)M/.exec(click);
      const more = (await heard()).slice(click.length).split('\n').filter((line) => line && !line.includes(`[<51;${cell}M`));
      assert.deepEqual(more, [], 'a click on a link is not for the program');
      assert.deepEqual(window.problems, []);
    });
  });
});
