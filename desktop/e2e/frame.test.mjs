// End to end in the real window: the frame around the terminals. The open tabs in the sidebar and its width, what the
// jump box and the start screen can do, the list of keys, the theme, the status bar and its messages.

import assert from 'node:assert/strict';
import { rm } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';

import { withProject } from './project.mjs';
import { WINDOWS } from './window.mjs';

const FILES = { 'a.txt': 'a\n' };

/** One more tab: a shell in the directory of the tab in front, which is what Enter picks. */
async function oneMoreShell(window, count) {
  await window.press('t', { ctrl: true, shift: true });
  await window.waitFor('the menu', () => document.querySelector('.menu-item'));
  await window.press('Enter');
  await window.waitFor(`the prompt in tab ${count}`, (count) => /[>$#%]$/.test(window.cliws.tabs()[count - 1]?.screen.trim() ?? ''), count);
}

/** The names of the open tabs in the sidebar, the one in front with a "*". */
const sessions = (window) =>
  window.look(() =>
    [...document.querySelectorAll('#workspace-list .session-item')].map(
      (row) => row.querySelector('.session-name').textContent + (row.hasAttribute('aria-current') ? '*' : ''),
    ),
  );

const active = async (window) => (await window.tabs()).findIndex((tab) => tab.active);

/** The chosen rows of the sidebar: there is never more than one. */
const chosen = (window) =>
  window.look(() =>
    [...document.querySelectorAll('#workspace-list [aria-selected="true"]')].map(
      ({ dataset }) => (dataset.kind === 'session' ? 'an open tab' : (dataset.name ?? dataset.folder)),
    ),
  );

/** The entries of the jump box, as they are now. */
const offered = (window) => window.look(() => [...document.querySelectorAll('.picker-item .picker-label')].map((label) => label.textContent));

const width = (window) => window.look(() => Math.round(document.querySelector('#sidebar').getBoundingClientRect().width));

/** The theme of the page, and whether the terminal is light or dark. */
const look = (window) =>
  window.look(() => {
    const lightness = (color) => (color.match(/\d+/g).slice(0, 3).reduce((sum, one) => sum + Number(one), 0) > 380 ? 'light' : 'dark');
    return [document.documentElement.dataset.theme, lightness(getComputedStyle(document.querySelector('.terminal-host')).backgroundColor)];
  });

describe('The sidebar', { concurrency: WINDOWS }, () => {
  test('lists the open tabs under their workspace, to go to and to close', async () => {
    await withProject({ files: FILES }, async (window) => {
      await oneMoreShell(window, 2);
      await oneMoreShell(window, 3);
      assert.equal((await sessions(window)).length, 3);
      assert.match((await sessions(window))[2], /\*$/);

      await window.click('#workspace-list .session-item:nth-of-type(2)');
      await window.waitFor('the first tab', () => window.cliws.tabs()[0].active);
      assert.match((await sessions(window))[0], /\*$/);

      // With the keys: into the list, down to the next tab, and there.
      await window.look(() => document.querySelector('#workspace-list').focus());
      await window.press('ArrowDown');
      await window.press('Enter');
      await window.waitFor('the second tab', () => window.cliws.tabs()[1].active);
      await window.screenshot('sidebar-sessions');

      // Searching is for workspaces: the list is what was found, and the tabs come back after it.
      await window.fill('#ws-search', 'demo');
      await window.waitFor('only the workspace', () => !document.querySelector('.session-item'));
      await window.press('Escape');
      await window.waitFor('the tabs', () => document.querySelectorAll('.session-item').length === 3);

      await window.hover('#workspace-list .session-item:nth-of-type(4)');
      await window.click('#workspace-list .session-item:nth-of-type(4) .session-close');
      await window.click('.dialog-confirm button', 'End'); // a shell still runs in it
      await window.waitFor('two tabs', () => window.cliws.tabs().length === 2);
      assert.equal((await sessions(window)).length, 2);
      assert.equal(await active(window), 1, 'closing another tab leaves the user where they are');
      assert.deepEqual(window.problems, []);
    });
  });

  test('has one row chosen, also after something was made or moved while an open tab was', async () => {
    await withProject({ files: FILES, repo: false }, async (window) => {
      const FOLDER = 'form.dialog-folder';
      const WORKSPACE = 'form.dialog-workspace';
      const rows = {};
      /** Choose the open tab, do `act`, and note what is chosen once `name` is. */
      const fromTheTab = async (what, name, act) => {
        await window.click('#workspace-list .session-item');
        assert.deepEqual(await chosen(window), ['an open tab']);
        await act();
        await window.waitFor(
          `${name} to be chosen`,
          (name) =>
            !document.querySelector('.backdrop') &&
            [...document.querySelectorAll('#workspace-list [aria-selected="true"]')].some(
              ({ dataset }) => (dataset.name ?? dataset.folder) === name,
            ),
          name,
        );
        rows[what] = await chosen(window);
      };
      const newFolder = async (name) => {
        await window.click('#new-folder');
        await window.fill(`${FOLDER} input[id$="-name"]`, name);
        await window.click(`${FOLDER} button[type="submit"]`);
      };

      await fromTheTab('a new folder', 'work', () => newFolder('work'));
      await fromTheTab('a moved workspace', 'demo', () => window.drag(['.workspace-item', 'demo'], ['.folder-item', 'work']));
      await fromTheTab('another folder', 'play', () => newFolder('play'));
      await fromTheTab('a moved folder', 'work/play', () => window.drag(['.folder-item', 'play'], ['.folder-item', 'work']));
      await fromTheTab('a new workspace', 'other', async () => {
        await window.press('n', { ctrl: true, shift: true });
        await window.fill(`${WORKSPACE} input[id$="-name"]`, 'other');
        await window.click(`${WORKSPACE} button[type="submit"]`);
      });
      await window.screenshot('sidebar-one-row');

      // It comes after the open tab in the list, and the keys are for it.
      await window.click('#ws-search');
      await window.press('ArrowDown');
      await window.press('Delete');
      rows['asked by Delete'] = await window.waitFor('the question', () => document.querySelector('.dialog-confirm .dialog-title')?.textContent);
      await window.click('.dialog-confirm .dialog-cancel');

      assert.deepEqual(rows, {
        'a new folder': ['work'],
        'a moved workspace': ['demo'],
        'another folder': ['play'],
        'a moved folder': ['work/play'],
        'a new workspace': ['other'],
        'asked by Delete': 'Remove workspace',
      });
      assert.equal((await window.tabs())[0].running, true);
      assert.deepEqual(window.problems, []);
    });
  });

  test('is as wide as the user makes it, also after a restart', async () => {
    await withProject({ files: FILES, shell: false }, async (window) => {
      const usual = await width(window);
      await window.look(() => document.querySelector('.sidebar-divider').focus());
      for (let i = 0; i < 4; i += 1) await window.press('ArrowRight');
      assert.equal(await width(window), usual + 64);
      await window.reload();
      assert.equal(await width(window), usual + 64);
      await window.click('.sidebar-divider', '', { count: 2 });
      assert.equal(await width(window), usual);
      assert.deepEqual(window.problems, []);
    });
  });
});

describe('Actions', { concurrency: WINDOWS }, () => {
  test('are in the jump box: all of them after a ">", or by a word of their name', async () => {
    await withProject({ files: FILES, shell: false }, async (window) => {
      await window.click('#command-center');
      await window.type('>');
      await window.waitFor('the actions', () => document.querySelector('.picker-heading')?.textContent === 'Actions');
      const without = await offered(window);
      assert.ok(without.includes('New session…') && without.includes('Settings…'), without.join());
      assert.ok(!without.includes('Close this tab'), 'there is no tab to close');
      await window.type('review');
      await window.waitFor('one action', () => document.querySelectorAll('.picker-item').length === 1);
      await window.screenshot('jump-actions');
      await window.press('Enter');
      await window.waitFor('the review panel', () => document.querySelector('.review-tab')?.getClientRects().length);

      // No ">": the names of places come first, and only the start of a word finds an action.
      await window.press('p', { ctrl: true, shift: true });
      await window.type('mal');
      await window.waitFor('nothing', () => !document.querySelector('.picker-item'));
      await window.fill('.picker-input', 'short');
      await window.waitFor('the action', () => document.querySelector('.picker-item')?.textContent.includes('Keyboard shortcuts'));
      await window.press('Enter');
      await window.waitFor('the keys', () => document.querySelector('.dialog-shortcuts'));
      assert.deepEqual(window.problems, []);
    });
  });

  test('have their keys in one list, which finds one by name', async () => {
    await withProject({ files: FILES, shell: false }, async (window) => {
      await window.press('/', { ctrl: true, shift: true });
      await window.waitFor('the keys', () => document.querySelector('.dialog-shortcuts'));
      const sideways = () => window.look(() => [...document.querySelectorAll('.dialog-shortcuts, .dialog-shortcuts *')].some((one) => one.scrollWidth > one.clientWidth + 1 && getComputedStyle(one).overflowX === 'auto'));
      assert.equal(await sideways(), false, 'nothing is off to the side');
      await window.screenshot('shortcuts');
      await window.type('split');
      const shown = () => window.look(() => [...document.querySelectorAll('.shortcut')].filter((row) => row.getClientRects().length).map((row) => row.querySelector('dt').textContent));
      assert.deepEqual(await shown(), ['Split this tab…', 'Move between the panes of a split tab']);
      await window.press('Escape');
      await window.waitFor('it to close', () => !document.querySelector('.dialog'));
      assert.deepEqual(window.problems, []);
    });
  });

  test('are on the start screen, with the workspaces used last', async () => {
    await withProject({ files: { ...FILES, 'api/b.txt': 'b\n' }, also: { api: 'api' }, shell: false }, async (window) => {
      const names = await window.look(() => [...document.querySelectorAll('.start-item .start-name')].map((name) => name.textContent));
      assert.deepEqual(names.slice(0, 2).sort(), ['api', 'demo']);
      assert.ok(names.includes('Open a folder…'), names.join());
      await window.screenshot('start-screen');
      await window.click('.start-item', 'api');
      await window.click('.menu-item', 'Shell');
      await window.waitFor('its shell', () => /api>?[>$#%]?$/.test(window.cliws.tabs()[0]?.screen.trim() ?? ''));
      assert.deepEqual(window.problems, []);
    });
  });
});

describe('The theme', { concurrency: WINDOWS }, () => {
  test('is dark until the user picks light, which shows at once and stays', async () => {
    await withProject({ files: FILES }, async (window) => {
      assert.deepEqual(await look(window), ['dark', 'dark']);
      const pick = async (name) => {
        await window.click('#open-settings');
        await window.click('.dialog-settings .choice', name);
      };
      await pick('Light');
      assert.deepEqual(await look(window), ['light', 'light']);
      await window.click('.dialog-settings .dialog-cancel');
      assert.deepEqual(await look(window), ['dark', 'dark'], 'Cancel takes it back');

      await pick('Light');
      await window.click('.dialog-settings .primary');
      await window.waitFor('the dialog to close', () => !document.querySelector('.dialog'));
      assert.deepEqual(await look(window), ['light', 'light']);
      await window.screenshot('theme-light');
      await window.reload();
      assert.equal((await look(window))[0], 'light');
      assert.deepEqual(window.problems, []);
    });
  });

  test('keeps a see-through window as see-through as the user asked, behind the terminal too', async () => {
    await withProject({ files: FILES }, async (window) => {
      await window.click('#open-settings');
      await window.click('.dialog-settings .backdrop-choice', 'Acrylic'); // at 80%
      await window.click('.dialog-settings .primary');
      await window.waitFor('the dialog to close', () => !document.querySelector('.dialog'));
      // How much of what is behind the window is left at a point, under everything that is painted there.
      const covered = (x, y) =>
        window.look(
          (x, y) => {
            const layers = document.elementsFromPoint(innerWidth * x, innerHeight * y).map((one) => {
              const color = getComputedStyle(one).backgroundColor;
              const alpha = /(?:rgba\(.*,|\/)\s*([\d.]+)\)$/.exec(color)?.[1];
              return alpha === undefined ? 1 : Number(alpha);
            });
            return 1 - layers.reduce((left, alpha) => left * (1 - alpha), 1);
          },
          x,
          y,
        );
      const [frame, terminal] = [await covered(0.1, 0.8), await covered(0.6, 0.6)];
      assert.ok(Math.abs(frame - 0.8) < 0.01, `the frame: ${frame}`);
      assert.ok(terminal >= 0.8 && terminal < 0.92, `the terminal: ${terminal}`);
      assert.deepEqual(window.problems, []);
    });
  });
});

describe('The status bar', { concurrency: WINDOWS }, () => {
  test('has what went wrong above it, until the user closes that', async () => {
    await withProject({ files: { ...FILES, 'api/b.txt': 'b\n' }, also: { api: 'api' }, shell: false }, async (window, { dir }) => {
      await window.click('#workspace-list li', 'api');
      await window.waitFor('the menu', () => document.querySelector('.menu-item'));
      await rm(path.join(dir, 'api'), { recursive: true });
      await window.click('.menu-item', 'Shell');
      await window.waitFor('the problem', () => document.querySelector('#status-left .status-message.tone-bad'));
      await window.screenshot('status-problem');
      await window.click('.status-message .status-close');
      await window.waitFor('it to close', () => !document.querySelector('.status-message'));
    });
  });

  test('says how many tabs are open and which wait, and a click goes there', async () => {
    const files = { ...FILES, 'later.mjs': "setTimeout(() => console.log('your turn'), 6000);\nsetInterval(() => {}, 1000);\n" };
    await withProject({ files }, async (window) => {
      await window.type('node later.mjs');
      await window.press('Enter');
      await oneMoreShell(window, 2);
      assert.match(await window.look(() => document.querySelector('#status-sessions').textContent), /^2 sessions/);
      await window.waitFor('the one that waits', () => /1/.test(document.querySelector('#status-waiting')?.textContent ?? '') && document.querySelector('#status-waiting').getClientRects().length);
      await window.screenshot('status-waiting');
      await window.click('#status-waiting');
      await window.waitFor('the first tab', () => window.cliws.tabs()[0].active);
      await window.waitFor('nothing to wait', () => !document.querySelector('#status-waiting').getClientRects().length);
      assert.deepEqual(window.problems, []);
    });
  });
});
