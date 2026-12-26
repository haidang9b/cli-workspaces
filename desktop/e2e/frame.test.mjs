// End to end in the real window: the frame around the terminals. The open tabs in the sidebar and its width, how much
// room the panel on the right leaves, what the jump box and the start screen can do, the list of keys, the theme, the
// status bar and its messages.

import assert from 'node:assert/strict';
import { appendFile, mkdir, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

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

/** What the list of workspaces shows, from the top: folders end in "/" ("+" when closed), an open tab is "-". */
const listed = (window) =>
  window.look(() =>
    [...document.querySelectorAll('#workspace-list > li')].map(({ dataset, classList }) => {
      if (dataset.kind === 'session') return '-';
      return dataset.kind === 'folder' ? `${dataset.folder}/${classList.contains('collapsed') ? '+' : ''}` : dataset.name;
    }),
  );

/** Check that the list of workspaces gets these rows; it is drawn a moment after a key. */
async function lists(window, rows) {
  for (let i = 0; i < 50 && (await listed(window)).join() !== rows.join(); i++) await sleep(100);
  assert.deepEqual(await listed(window), rows);
}

/** For `withProject`: the workspaces api and web in the folder work, next to demo. */
const WITH_A_FOLDER = {
  files: { ...FILES, 'api/b.txt': 'b\n', 'web/c.txt': 'c\n' },
  before: ({ home, dir }) =>
    appendFile(
      path.join(home.root, 'cliws', 'config', 'config.toml'),
      ['api', 'web'].map((name) => `\n[workspaces.${name}]\ndir = ${JSON.stringify(path.join(dir, name))}\nfolder = "work"\n`).join(''),
    ),
};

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

  test('goes by the keys: along the rows, in and out of a folder, to its form and to remove it', async () => {
    await withProject({ ...WITH_A_FOLDER, shell: false }, async (window) => {
      const FOLDER = 'form.dialog-folder';
      const keys = async (...pressed) => {
        for (const key of pressed) await window.press(key);
        return chosen(window);
      };
      await window.look(() => document.querySelector('#workspace-list').focus());
      await lists(window, ['work/', 'api', 'web', 'demo']);
      assert.deepEqual(await keys('Home'), ['work']);
      assert.deepEqual(await keys('ArrowDown'), ['api']);
      assert.deepEqual(await keys('End'), ['demo']);
      assert.deepEqual(await keys('ArrowUp'), ['web']);
      assert.deepEqual(await keys('ArrowLeft'), ['work'], 'from a workspace to the folder it is in');

      await window.press('ArrowLeft');
      await lists(window, ['work/+', 'demo']);
      await window.reload();
      await lists(window, ['work/+', 'demo']);
      await window.look(() => document.querySelector('#workspace-list').focus());
      await keys('Home', 'ArrowRight');
      await lists(window, ['work/', 'api', 'web', 'demo']);
      assert.deepEqual(await keys('ArrowRight'), ['api'], 'and from an open folder into it');

      // A closed folder that gets another name stays closed.
      await keys('Home', 'ArrowLeft', 'F2');
      await window.fill(`${FOLDER} input[id$="-name"]`, 'jobs');
      await window.click(`${FOLDER} button[type="submit"]`);
      await lists(window, ['jobs/+', 'demo']);
      assert.deepEqual(await chosen(window), ['jobs']);

      await window.look(() => document.querySelector('#workspace-list').focus());
      await window.press('Delete');
      await window.waitFor('the question', () => /2 workspaces move up to the top level/.test(document.querySelector('.dialog-confirm')?.textContent ?? ''));
      await window.click('.dialog-confirm button', 'Remove');
      await window.waitFor('no folder', () => !document.querySelector('.folder-item') && !document.querySelector('.backdrop'));
      assert.deepEqual((await listed(window)).sort(), ['api', 'demo', 'web']);
      assert.deepEqual(await window.tabs(), [], 'none of it starts anything');
      assert.deepEqual(window.problems, []);
    });
  });

  test('finds a workspace by what is typed in the list, and is whole again once it is opened', async () => {
    await withProject({ ...WITH_A_FOLDER, shell: false }, async (window) => {
      const count = () => window.look(() => document.querySelector('#ws-count').textContent);
      const all = ['work/', 'api', 'web', 'demo'];
      await window.look(() => document.querySelector('#workspace-list').focus());
      await window.type('work');
      await lists(window, ['work/', 'api', 'web']);
      assert.equal(await count(), '2/3');
      await window.type(' ap');
      await lists(window, ['work/', 'api']);
      assert.deepEqual(await window.look(() => [...document.querySelectorAll('#workspace-list mark')].map((mark) => mark.textContent)), ['work', 'ap']);
      await window.screenshot('sidebar-search');

      // Enter in the search box: the menu of the first workspace. The search stays until something is opened there.
      await window.press('Enter');
      await window.waitFor('its menu', () => document.querySelector('.menu .menu-title')?.textContent === 'api');
      await window.press('Escape');
      await window.waitFor('no menu', () => !document.querySelector('.menu'));
      assert.deepEqual(await listed(window), ['work/', 'api']);
      await window.click('#ws-search');
      await window.press('Enter');
      await window.click('.menu-item', 'Shell');
      await lists(window, ['work/', 'api', '-', 'web', 'demo']);
      assert.equal(await window.look(() => document.querySelector('#ws-search').value), '');
      assert.equal(await count(), '3');

      await window.fill('#ws-search', 'nowhere');
      await window.waitFor('that nothing matches', () => /“nowhere”/.test(document.querySelector('#ws-search-empty:not([hidden])')?.textContent ?? ''));
      // The key for searching, once more: what is typed there gets chosen, to type over it.
      await window.press('f', { ctrl: true });
      assert.equal(await window.look(() => document.querySelector('#ws-search').selectionStart), 0);
      await window.press('Escape');
      await lists(window, [...all.slice(0, 2), '-', ...all.slice(2)]);
      await window.press('Escape');
      await window.waitFor('the keyboard in the terminal', () => document.activeElement.closest('.terminal-pane'));
      assert.deepEqual(window.problems, []);
    });
  });

  test('has the recent folders below, which the user can hide and forget', async () => {
    const before = async ({ home, dir }) => {
      const now = Math.floor(Date.now() / 1000);
      const dirs = ['one', 'two'].map((name) => path.join(dir, name));
      for (const one of dirs) await mkdir(one);
      await mkdir(path.dirname(home.stateFile), { recursive: true });
      await writeFile(home.stateFile, JSON.stringify({ dir_used: { [dirs[0]]: now, [dirs[1]]: now - 60 } }));
    };
    await withProject({ files: FILES, shell: false, before }, async (window) => {
      const recent = () => window.look(() => [...document.querySelectorAll('#recent-list .recent-name')].map((name) => name.textContent));
      const showing = () => window.look(() => document.querySelector('#recent-list').getClientRects().length > 0);
      assert.deepEqual(await recent(), ['one', 'two']);
      await window.click('#recent-toggle');
      assert.equal(await showing(), false);
      await window.reload();
      assert.equal(await showing(), false);
      await window.click('#recent-toggle');
      assert.equal(await showing(), true);

      // A tab opened there is listed under it.
      await window.click('#recent-list .recent-item', 'one');
      await window.click('.menu-item', 'Shell');
      await window.waitFor('its tab', () => document.querySelector('#recent-list .recent-item + .session-item'));

      await window.look(() => [...document.querySelectorAll('#recent-list .recent-item')].at(-1).focus());
      await window.press('Delete');
      await window.waitFor('one left', () => document.querySelectorAll('#recent-list .recent-item').length === 1);
      assert.deepEqual(await recent(), ['one']);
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

describe('The panel on the right', { concurrency: WINDOWS }, () => {
  /** Its width, and how many columns the terminal has next to it, once both stay the same. */
  async function widths(window) {
    const now = () =>
      window.look(() => ({
        panel: Math.round(document.querySelector('.review').getBoundingClientRect().width),
        columns: window.cliws.tabs()[0].panes[0].size.cols,
      }));
    let last = await now();
    for (let same = 0; same < 5; ) {
      await sleep(100);
      const next = await now();
      same = next.panel === last.panel && next.columns === last.columns ? same + 1 : 0;
      last = next;
    }
    return last;
  }

  /** Pull its edge to the left, over the sidebar: as wide as it gets. */
  const pullWide = (window) => window.pull(['.review-divider'], ['#sidebar']);

  test('leaves the terminal 80 columns when it is dragged wide, also with larger text', async () => {
    await withProject({ files: FILES }, async (window) => {
      await window.resize(1920, 1040);
      const { columns: alone } = await widths(window);
      await window.click('#toggle-files');
      const usual = await widths(window);
      await pullWide(window);
      const wide = await widths(window);
      assert.ok(wide.panel > usual.panel, `it got wider: ${usual.panel} -> ${wide.panel}`);
      assert.ok(wide.columns >= 80 && wide.columns < 85, `${wide.columns} columns are left`);

      for (let i = 0; i < 2; i += 1) await window.press('=', { ctrl: true });
      const larger = await widths(window);
      assert.ok(larger.columns >= 80 && larger.columns < 85, `${larger.columns} columns are left with larger text`);
      await window.press('0', { ctrl: true });

      await window.click('#toggle-files');
      assert.deepEqual(await widths(window), { panel: 0, columns: alone });
      assert.deepEqual(window.problems, []);
    });
  });

  test('opens as wide as ever in a window without room for that, and gets no wider', async () => {
    await withProject({ files: FILES }, async (window) => {
      await window.resize(1280, 800);
      await window.click('#toggle-files');
      const usual = await widths(window);
      assert.equal(usual.panel, 589); // 46% of the window
      await pullWide(window);
      assert.deepEqual(await widths(window), usual);
      await window.pull(['.review-divider'], ['#toggle-files']);
      assert.equal((await widths(window)).panel, 340); // it still gets narrower, down to this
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

  test('has the repository of what is chosen, its branch and what changed, and a click shows that', async () => {
    const project = { files: { ...FILES, 'b.txt': 'b\n' }, uncommitted: { 'a.txt': 'changed\n', 'new.txt': 'new\n' }, shell: false };
    // A workspace outside the repository.
    const before = async ({ home }) => {
      const plain = path.join(home.root, 'plain');
      await mkdir(plain);
      await appendFile(path.join(home.root, 'cliws', 'config', 'config.toml'), `\n[workspaces.plain]\ndir = ${JSON.stringify(plain)}\n`);
    };
    await withProject({ ...project, before }, async (window) => {
      const shows = (text) =>
        window.waitFor(`${text} in the status bar`, (text) => [...document.querySelectorAll('#status-right > *')].map((item) => item.textContent).join(' | ') === text, text);
      await shows('projects | main | ~1 ?1');
      assert.equal(await window.look(() => document.querySelector('#review-count').textContent), '2');
      assert.equal(await window.look(() => document.querySelector('#status-right .git-changes').classList.contains('tone-warn')), true);

      await window.look(() => document.querySelector('#workspace-list').focus());
      await window.click('#workspace-list li', 'plain');
      await window.waitFor('the menu', () => document.querySelector('.menu-item'));
      await window.press('Escape');
      await shows('not a git repository');
      assert.equal(await window.look(() => document.querySelector('#review-count').hidden), true);

      await window.click('#workspace-list li', 'demo');
      await window.waitFor('the menu', () => document.querySelector('.menu-item'));
      await window.press('Escape');
      await shows('projects | main | ~1 ?1');
      await window.click('#status-right .git-changes');
      await window.waitFor('the changes', () => document.querySelectorAll('#review:not([hidden]) .file-row').length === 2);
      assert.deepEqual(window.problems, []);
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
