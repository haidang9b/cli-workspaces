// End to end in the real window: how a waiting session gets noticed. First what the taskbar button says while the
// user is in another program: the taskbar belongs to Windows and can't be read, so those tests watch what the page
// asks for. Then the way to it in the window: the sidebar and Ctrl+Shift+A.

import assert from 'node:assert/strict';
import { appendFile } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

import { withProject } from './project.mjs';
import { WINDOWS, openWindow } from './window.mjs';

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

/**
 * A program that draws its whole screen, the text of the file it's given: when that changes, and when its terminal says
 * that it lost the keyboard, as AI CLIs do. Its title counts how often.
 */
const SCREEN = `
import { readFileSync } from 'node:fs';
const [file] = process.argv.slice(2);
let known = '';
let times = 0;
const draw = () => {
  times += 1;
  process.stdout.write('\\x1b]0;drawn ' + times + '\\x07\\x1b[2J\\x1b[H' + known.replaceAll('\\n', '\\r\\n'));
};
process.stdin.setRawMode(true);
process.stdout.write('\\x1b[?1004h');
process.stdin.on('data', (keys) => String(keys).includes('\\x1b[O') && draw());
setInterval(() => {
  let text = known;
  try { text = readFileSync(file, 'utf8'); } catch {}
  if (text === known) return;
  known = text;
  draw();
}, 50);
`;

/** Start SCREEN in the front tab and wait until the user has seen `text`, a line of `file`. */
async function startScreen(window, index, file, text) {
  await window.type(`node draws.mjs ${file}`);
  await window.press('Enter');
  await isNow(window, index, text, 'seen');
}

/** How often SCREEN in tab `index` has drawn its screen. */
const draws = async (window, index) => Number((await window.tabs())[index].title.slice(6));

/**
 * Wait until SCREEN in tab `index` has drawn its screen again since the draw number `last`, then for longer than a
 * program is quiet before it waits. Returns how the tab stands then.
 */
async function drawnAndQuiet(window, index, last) {
  await window.waitFor(`tab ${index + 1} drawn again`, (index, last) => Number(window.cliws.tabs()[index].title.slice(6)) > last, index, last);
  await sleep(2200);
  return (await window.tabs())[index].activity;
}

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

/** One more workspace, `api`, in a folder inside a folder. For `before` of `withProject`. */
async function withFolders({ home, dir }) {
  const config = path.join(home.root, 'cliws', 'config', 'config.toml');
  await appendFile(config, `\n[workspaces.api]\ndir = ${JSON.stringify(dir)}\nfolder = "work/clients"\n`);
}

/** Open a tab with a shell in workspace `name`; it's number `index`. */
async function openShell(window, name, index) {
  await window.press('t', { ctrl: true, shift: true });
  await window.click('.menu-item', name);
  await window.click('.menu-item', 'Shell');
  await isPrompt(window, index, 0);
}

/** Wait for the prompt in the pane the user is in, and until it counts as seen: else leaving it would leave a dot. */
function isPrompt(window, index, pane) {
  return window.waitFor(
    `a prompt in tab ${index + 1}, pane ${pane + 1}`,
    (index, pane) => {
      const shown = window.cliws.tabs()[index]?.panes[pane];
      return /[>$#%]$/.test(shown?.screen.trim() ?? '') && shown.activity === 'seen';
    },
    index,
    pane,
  );
}

/** Wait until pane `pane` of tab `index` waits with `text` on its screen. */
function waits(window, index, pane, text) {
  return window.waitFor(
    `${text} in tab ${index + 1}, pane ${pane + 1}, waiting`,
    (index, pane, text) => {
      const shown = window.cliws.tabs()[index].panes[pane];
      return shown.activity === 'waiting' && shown.screen.includes(text);
    },
    index,
    pane,
    text,
  );
}

/** The rows of the sidebar from top to bottom, an open tab as '> its workspace', with their dot if they show one: ['work', 'api', '> api ●']. */
function rows(window) {
  return window.look(() =>
    [...document.querySelectorAll('#workspace-list > li')].map((row) => {
      const dots = [...row.querySelectorAll('.waiting')].filter((dot) => dot.getClientRects().length > 0);
      const name = row.dataset.name ?? row.dataset.folder ?? `> ${row.dataset.workspace}`;
      return [name, ...dots.map((dot) => dot.textContent)].join(' ');
    }),
  );
}

/** Wait until tab `index` is in front, with the keyboard in its pane `pane`. */
function isAt(window, index, pane) {
  return window.waitFor(
    `the keyboard in tab ${index + 1}, pane ${pane + 1}`,
    (index, pane) => {
      const front = window.cliws.tabs().find((tab) => tab.active);
      const box = document.querySelectorAll('.tab-view:not([hidden]) .split-pane')[pane];
      return front.index === index && front.focus === pane && box?.contains(document.activeElement);
    },
    index,
    pane,
  );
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

describe('the taskbar button', { concurrency: WINDOWS }, () => {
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
      assert.equal(await window.closes(() => window.click('.dialog-confirm .dialog-actions button:not(.dialog-cancel)')), 0);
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

describe('a waiting session', { concurrency: WINDOWS }, () => {
  test('is one key away, in tab order from the tab in front, and in the pane that waits', async () => {
    await withProject({ files: { 'says.mjs': PROGRAM }, repo: false, before: withFolders }, async (window, project) => {
      await startProgram(window, 0, 'one.txt');
      await openShell(window, 'demo', 1);
      await openShell(window, 'api', 2);
      await startProgram(window, 2, 'two.txt');
      await window.press('l', { ctrl: true, shift: true });
      await window.click('.menu-item', '2 side by side');
      await window.click('.pane-choice', 'Shell');
      await isPrompt(window, 2, 1);

      // From the second tab: the third one comes before the first.
      await window.click('#tabs .tab:nth-child(2)');
      await project.write('one.txt', 'may I');
      await project.write('two.txt', 'so may I');
      await waits(window, 0, 0, 'may I');
      await waits(window, 2, 0, 'so may I');
      await window.press('a', { ctrl: true, shift: true });
      await isAt(window, 2, 0);
      await window.screenshot('waiting-next');
      await window.press('a', { ctrl: true, shift: true });
      await isAt(window, 0, 0);

      // Also to the other pane of the tab in front. All of a tab counts as seen in its first 4 seconds: this goes on longer.
      await window.click('#tabs .tab:nth-child(3)');
      await window.press('ArrowRight', { alt: true });
      await isAt(window, 2, 1);
      await project.write('two.txt', `${'still at it|'.repeat(100)}one more`);
      await waits(window, 2, 0, 'one more');
      await window.press('a', { ctrl: true, shift: true });
      await isAt(window, 2, 0);
      assert.deepEqual(window.problems, []);
    });
  });

  test('that is not there leaves the user where they are, and the status bar says so', async () => {
    await withProject({ files: {}, repo: false }, async (window) => {
      await isPrompt(window, 0, 0);
      await openShell(window, 'demo', 1);
      await window.click('#tabs .tab:nth-child(1)');
      await window.click('#ws-search');
      await window.press('a', { ctrl: true, shift: true });
      await window.waitFor('the message', () =>
        document.querySelector('#status-left').textContent.includes('No session is waiting for you.'),
      );
      const [first, second] = await window.tabs();
      assert.deepEqual([first.active, second.active], [true, false]);
      assert.equal(await window.look(() => document.activeElement.id), 'ws-search');
      assert.deepEqual(window.problems, []);
    });
  });

  test('has a dot on its row in the sidebar, or on the closed folder around it, until it is seen', async () => {
    await withProject({ files: { 'says.mjs': PROGRAM }, repo: false, before: withFolders }, async (window, project) => {
      await isPrompt(window, 0, 0);
      await openShell(window, 'api', 1);
      await startProgram(window, 1, 'one.txt');
      await window.click('#tabs .tab:nth-child(1)');
      await project.write('one.txt', 'may I');
      await waits(window, 1, 0, 'may I');
      await window.waitFor('the dot', () => document.querySelector('#workspace-list .waiting'));
      // demo is saved for the same directory, but nothing waits in it.
      assert.deepEqual(await rows(window), ['work', 'work/clients', 'api', '> api ●', 'demo', '> demo']);
      await window.screenshot('waiting-workspace');
      await window.click('#workspace-list li', 'clients');
      assert.deepEqual(await rows(window), ['work', 'work/clients ●', 'demo', '> demo']);
      await window.click('#workspace-list li', 'work');
      assert.deepEqual(await rows(window), ['work ●', 'demo', '> demo']);
      await window.screenshot('waiting-folder');

      await window.click('#tabs .tab:nth-child(2)');
      assert.deepEqual(await rows(window), ['work', 'demo', '> demo']);
      await window.click('#workspace-list li', 'work');
      await window.click('#workspace-list li', 'clients');
      assert.deepEqual(await rows(window), ['work', 'work/clients', 'api', '> api', 'demo', '> demo']);
      assert.deepEqual(window.problems, []);
    });
  });

  test('is not one whose program only draws the same screen again after the user left it', async () => {
    const files = { 'draws.mjs': SCREEN, 'screen.txt': 'the answer\n>' };
    await withProject({ files, repo: false }, async (window, project) => {
      await isPrompt(window, 0, 0);
      await startScreen(window, 0, 'screen.txt', 'the answer');
      const seen = await draws(window, 0);
      await openShell(window, 'demo', 1);
      assert.equal(await drawnAndQuiet(window, 0, seen), 'seen');

      await project.write('screen.txt', 'the answer\nmay I run it?\n>');
      await waits(window, 0, 0, 'may I run it?');
      // Back and away again: that is seen too, and drawn once more.
      await window.click('#tabs .tab:nth-child(1)');
      await isNow(window, 0, 'may I run it?', 'seen');
      const again = await draws(window, 0);
      await window.click('#tabs .tab:nth-child(2)');
      assert.equal(await drawnAndQuiet(window, 0, again), 'seen');
      assert.deepEqual(window.problems, []);
    });
  });

  test("is not one where Claude Code only wrote its recap for the user's return", async () => {
    const rule = '─'.repeat(40);
    const answer = Array.from({ length: 80 }, (_, i) => `answer ${i + 1}`); // more than the screen has room for
    const screen = (...more) => [...answer, ...more, '', rule, '>', rule].join('\n');
    const recap = ['', '※ recap: the login test is fixed, and the next', '  step is to run all of them.'];
    await withProject({ files: { 'draws.mjs': SCREEN, 'screen.txt': screen() }, repo: false }, async (window, project) => {
      await isPrompt(window, 0, 0);
      await startScreen(window, 0, 'screen.txt', 'answer 80');
      await openShell(window, 'demo', 1);
      const left = await draws(window, 0);
      await project.write('screen.txt', screen(...recap));
      await window.waitFor('the recap', () => window.cliws.tabs()[0].screen.includes('recap:'));
      assert.equal(await drawnAndQuiet(window, 0, left), 'seen');

      // What comes with it or after it is news as ever.
      await project.write('screen.txt', screen(...recap, '', 'may I run it?'));
      await waits(window, 0, 0, 'may I run it?');
      assert.deepEqual(window.problems, []);
    });
  });

  test('is not one that printed its last line in front of the user, just before they went to another tab', async () => {
    await withProject({ files: { 'says.mjs': PROGRAM }, repo: false }, async (window, project) => {
      await twoPrograms(window);
      // The window looks at its tabs twice a second. Here never again, so that it's always between two looks.
      await window.look(() => {
        for (let id = window.setInterval(() => {}, 1e6); id > 0; id--) window.clearInterval(id);
      });
      await project.write('two.txt', 'done');
      await window.waitFor('done on the screen', () => window.cliws.tabs()[1].screen.includes('done'));
      await window.click('#tabs .tab:nth-child(1)');
      await sleep(2200);
      await isNow(window, 1, 'done', 'seen');

      // What comes right after they left is news.
      await window.click('#tabs .tab:nth-child(2)');
      await window.click('#tabs .tab:nth-child(1)');
      await project.write('two.txt', 'one more');
      await isNow(window, 1, 'one more', 'waiting');
      assert.deepEqual(window.problems, []);
    });
  });

  test('is named in the status bar with its workspace, the one a click goes to first', async () => {
    const files = { 'draws.mjs': SCREEN, 'one.txt': 'ready', 'two.txt': 'ready' };
    await withProject({ files, repo: false, before: withFolders }, async (window, project) => {
      // SCREEN counts in its title, which is the name of a tab without one of its own: here it's always 'drawn N'.
      const status = () =>
        window.look(() => {
          const item = document.querySelector('#status-waiting');
          const text = item.innerText.replace(/\s+/g, ' ').trim();
          const plain = (text) => text.replace(/drawn \d+/, 'drawn N');
          return item.getClientRects().length ? { text: plain(text), tip: item.dataset.tip.split('\n').map(plain) } : null;
        });
      await isPrompt(window, 0, 0);
      await startScreen(window, 0, 'one.txt', 'ready');
      await openShell(window, 'api', 1);
      await startScreen(window, 1, 'two.txt', 'ready');
      await window.press('r', { ctrl: true, shift: true });
      await window.waitFor('the name box', () => document.activeElement?.matches('.rename-input'));
      await window.type('dev server');
      await window.press('Enter');
      await openShell(window, 'demo', 2);
      assert.equal(await status(), null);

      await project.write('two.txt', 'so may I');
      await waits(window, 1, 0, 'so may I');
      await window.waitFor('the name', () => document.querySelector('#status-waiting').textContent.includes('api'));
      assert.deepEqual(await status(), {
        text: '1 waiting for you api: dev server',
        tip: ['Go to the next one (Ctrl+Shift+A)', 'api: dev server'],
      });
      await project.write('one.txt', 'may I');
      await waits(window, 0, 0, 'may I');
      await window.waitFor('both names', () => document.querySelector('#status-waiting').textContent.includes('demo'));
      assert.deepEqual(await status(), {
        text: '2 waiting for you demo: drawn N, api: dev server',
        tip: ['Go to the next one (Ctrl+Shift+A)', 'demo: drawn N', 'api: dev server'],
      });
      await window.screenshot('waiting-named');

      await window.click('#status-waiting');
      await isAt(window, 0, 0);
      await window.waitFor('the other one', () => !document.querySelector('#status-waiting').textContent.includes('demo'));
      assert.equal((await status()).text, '1 waiting for you api: dev server');
      await window.click('#status-waiting');
      await isAt(window, 1, 0);
      await window.waitFor('no one', () => !document.querySelector('#status-waiting').getClientRects().length);
      assert.deepEqual(window.problems, []);
    });
  });

  test('gets its dot without losing the click that is going on in the sidebar', async () => {
    await withProject({ files: { 'says.mjs': PROGRAM }, repo: false, before: withFolders }, async (window, project) => {
      const appears = (text, row) => async () => {
        await project.write('one.txt', text);
        await window.waitFor(`the dot on ${row}`, (row) => {
          const item = [...document.querySelectorAll('#workspace-list > li')].find((li) => li.dataset.workspace === row || li.dataset.folder === row);
          return item?.querySelector('.waiting');
        }, row);
      };
      await isPrompt(window, 0, 0);
      await openShell(window, 'api', 1);
      await startProgram(window, 1, 'one.txt');
      await window.click('#tabs .tab:nth-child(1)');

      await window.click('#workspace-list li', 'api', { holding: appears('may I', 'api') });
      await window.waitFor('the menu of api', () => document.querySelector('.menu')?.textContent.includes('api'));
      await window.press('Escape');
      await window.waitFor('the menu to close', () => !document.querySelector('.menu'));

      // On the very row that gets it, too.
      await window.click('#tabs .tab:nth-child(2)');
      await window.click('#tabs .tab:nth-child(1)');
      await window.click('.session-item[data-workspace="api"]', '', { holding: appears('or this', 'api') });
      await isAt(window, 1, 0);

      await window.click('#tabs .tab:nth-child(1)');
      await window.click('#workspace-list li', 'work');
      assert.deepEqual(await rows(window), ['work', 'demo', '> demo']);
      await window.click('#workspace-list li', 'work', { holding: appears('please', 'work') });
      assert.deepEqual(await rows(window), ['work', 'work/clients', 'api', '> api ●', 'demo', '> demo']);
      assert.deepEqual(window.problems, []);
    });
  });
});
