// End to end in the real window: what its taskbar button says while the user is in another program.
// The taskbar belongs to Windows and can't be read, so these tests watch what the page asks for.

import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

import { withProject } from './project.mjs';
import { openWindow } from './window.mjs';

/** A program that prints what the test writes to the file it's given, one line every 50 ms. */
const PROGRAM = `
import { readFileSync } from 'node:fs';
const [file] = process.argv.slice(2);
let known = '';
const lines = ['ready'];
setInterval(() => {
  let text = '';
  try { text = readFileSync(file, 'utf8'); } catch {}
  if (text !== known) lines.push(...text.split('|'));
  known = text;
  if (lines.length) console.log(lines.shift());
}, 50);
`;

/** Start PROGRAM in the front tab and wait until the user has seen it. */
async function startProgram(window, index, file) {
  await window.type(`node says.mjs ${file}`);
  await window.press('Enter');
  await isNow(window, index, 'ready', 'seen');
}

/** Wait until tab `index` shows `text` and is 'seen' or 'waiting'. */
async function isNow(window, index, text, activity) {
  await window.waitFor(
    `${text} in tab ${index + 1}, ${activity}`,
    (index, text, activity) => {
      const tab = window.cliws.tabs()[index];
      return tab?.screen.split('\n').some((line) => line.trim() === text) && tab.activity === activity;
    },
    index,
    text,
    activity,
  );
}

/** Two tabs, each with PROGRAM in it; the second one (two.txt) is in front. */
async function twoPrograms(window) {
  await startProgram(window, 0, 'one.txt');
  await window.press('t', { ctrl: true, shift: true });
  await window.click('.menu-item', 'demo');
  await window.click('.menu-item', 'Shell');
  await window.waitFor('the second shell prompt', () => /[>$#%]$/.test(window.cliws.tabs()[1]?.screen.trim() ?? ''));
  await startProgram(window, 1, 'two.txt');
}

/** Wait until the page has asked the taskbar for `count` things since `watchCalls`, and return them all. */
async function asked(window, count) {
  for (let i = 0; i < 100 && window.calls.length < count; i++) await sleep(100);
  return window.calls;
}

/** Stop the page's clock, `ms` after the first time: on a busy computer half a second is over too soon. */
function clockAt(window, ms) {
  return window.look((ms) => {
    window.stoppedAt ??= Date.now();
    Date.now = () => window.stoppedAt + ms;
  }, ms);
}

describe('the taskbar button', { concurrency: true }, () => {
  test('flashes once for a session that waits while the user is elsewhere, and counts the tabs until they are seen', async () => {
    await withProject({ files: { 'says.mjs': PROGRAM }, repo: false }, async (window, project) => {
      await twoPrograms(window);
      await window.watchCalls('show_waiting');

      await window.leave();
      await project.write('one.txt', 'may I');
      await isNow(window, 0, 'may I', 'waiting');
      assert.deepEqual(await asked(window, 1), [{ tabs: 1, flash: true }]);

      // It goes on, and waits again: the number follows, but they know already, so no second flash.
      await project.write('one.txt', 'please');
      assert.deepEqual((await asked(window, 3)).slice(1), [{ tabs: 0, flash: false }, { tabs: 1, flash: false }]);
      // Another session is news.
      await project.write('two.txt', 'so may I');
      assert.deepEqual((await asked(window, 4)).slice(3), [{ tabs: 2, flash: true }]);

      // Back in the window, the front tab is seen at once and the other one with a click.
      await window.comeBack();
      assert.deepEqual((await asked(window, 5)).slice(4), [{ tabs: 1, flash: false }]);
      await window.click('#tabs .tab');
      assert.deepEqual((await asked(window, 6)).slice(5), [{ tabs: 0, flash: false }]);

      // Seen, so the next time it waits is news again. It goes on for a second after they left.
      await window.leave();
      await project.write('one.txt', `${'still at it|'.repeat(20)}one more`);
      assert.deepEqual((await asked(window, 7)).slice(6), [{ tabs: 1, flash: true }]);
      assert.deepEqual(window.problems, []);
    });
  });

  test('only gets the number while the window is in front, and nothing for what the user is looking at', async () => {
    await withProject({ files: { 'says.mjs': PROGRAM }, repo: false }, async (window, project) => {
      await twoPrograms(window);
      await window.watchCalls('show_waiting');

      await project.write('two.txt', 'in front');
      await isNow(window, 1, 'in front', 'seen');
      await project.write('one.txt', 'behind it');
      assert.deepEqual(await asked(window, 1), [{ tabs: 1, flash: false }]);

      // It was waiting before they left, and is news when it starts to again.
      await window.leave();
      await project.write('one.txt', 'again');
      assert.deepEqual((await asked(window, 3)).slice(1), [{ tabs: 0, flash: false }, { tabs: 1, flash: true }]);

      // Loading the page again ends the sessions, and takes the number away.
      await window.reload();
      assert.deepEqual((await asked(window, 4)).slice(3), [{ tabs: 0, flash: false }]);
      assert.deepEqual(window.problems, []);
    });
  });

  test('says nothing about what a program printed just as the user left it', async () => {
    await withProject({ files: { 'says.mjs': PROGRAM }, repo: false }, async (window, project) => {
      await twoPrograms(window);
      await window.watchCalls('show_waiting');

      await clockAt(window, 0);
      await window.leave();
      await clockAt(window, 400); // a program may draw its screen anew because it lost the focus
      await project.write('two.txt', 'bye');
      await window.waitFor('bye on the screen', () => window.cliws.tabs()[1].screen.includes('bye'));
      await clockAt(window, 5000);
      await isNow(window, 1, 'bye', 'seen');

      await project.write('two.txt', 'news');
      await window.waitFor('news on the screen', () => window.cliws.tabs()[1].screen.includes('news'));
      await clockAt(window, 9000);
      assert.deepEqual(await asked(window, 1), [{ tabs: 1, flash: true }]);
      assert.deepEqual(window.problems, []);
    });
  });

  test('flashes no more once that is turned off in the settings, also after a restart, and still shows the number', async () => {
    await withProject({ files: { 'says.mjs': PROGRAM }, repo: false }, async (window, project) => {
      const flashes = (window) =>
        window.waitFor('the switch', () => {
          const box = document.querySelector('.dialog-settings input[type="checkbox"]');
          return box && { on: box.checked };
        });
      await twoPrograms(window);
      await window.click('#open-settings');
      assert.deepEqual(await flashes(window), { on: true });
      await window.click('.dialog-settings label', 'Flash');
      await window.screenshot('settings-taskbar');
      await window.click('.dialog-settings button[type="submit"]');
      await window.waitFor('the settings to be saved', () => !document.querySelector('.dialog-settings'));

      await window.watchCalls('show_waiting');
      await window.leave();
      await project.write('one.txt', 'quietly');
      assert.deepEqual(await asked(window, 1), [{ tabs: 1, flash: false }]);
      assert.deepEqual(window.problems, []);

      await window.comeBack();
      await window.click('#win-close');
      await window.click('.dialog-confirm .dialog-actions button:not(.dialog-cancel)');
      assert.equal(await window.exited, 0);
      const next = await openWindow(project.home);
      try {
        await next.click('#open-settings');
        assert.deepEqual(await flashes(next), { on: false });
      } finally {
        await next.stop();
      }
    });
  });
});
