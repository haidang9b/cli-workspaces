// The commands saved in a workspace, edited in its dialog. Starting one is in workspaces.test.mjs.

import assert from 'node:assert/strict';
import { readdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

import { withProject } from './project.mjs';
import { WINDOWS } from './window.mjs';

const DIALOG = 'form.dialog-workspace';
const SAVE = `${DIALOG} button[type="submit"]`;

/** What a person does in the dialog of a workspace. */
function dialogOf(window) {
  const row = (name, part) =>
    window.look(
      (name, part) => {
        const names = [...document.querySelectorAll('.command-row .command-name')];
        const index = names.findIndex((node) => node.value === name);
        return index < 0 ? null : `.command-row:nth-child(${index + 1}) ${part}`;
      },
      name,
      part,
    );
  const dialog = {
    async edit(name) {
      await window.click('#workspace-list li', name, { button: 'right' });
      await window.click('.menu-item', 'Edit…');
      await window.waitFor('the dialog', (dialog) => document.querySelector(dialog), DIALOG);
    },
    /** Click Add and type both parts, going from one to the other with Tab. */
    async add(name, line) {
      await window.click('.command-add');
      await window.type(name);
      await window.press('Tab');
      await window.type(line);
    },
    rename: async (from, to) => window.fill(await row(from, '.command-name'), to),
    change: async (name, line) => window.fill(await row(name, '.command-line'), line),
    remove: async (name) => window.click(await row(name, '.command-remove')),
    /** The rows, as "name: line", and what is said below one. */
    rows: () =>
      window.look(() =>
        [...document.querySelectorAll('.command-row')].map((row) => {
          const said = [...row.querySelectorAll('.field-hint')].filter((n) => n.getClientRects().length).map((n) => n.textContent);
          const [name, line] = row.querySelectorAll('input');
          return [`${name.value}: ${line.value}`, ...said].join(' | ');
        }),
      ),
    /** Wait until the row `name` says `text` (or nothing), with the red field it's about. */
    says: (name, text, field) =>
      window.waitFor(
        `${name} to say ${text || 'nothing'}`,
        (name, text, field) => {
          const row = [...document.querySelectorAll('.command-row')].find((n) => n.querySelector('.command-name').value === name);
          const said = [...row.querySelectorAll('.field-hint')].filter((n) => n.getClientRects().length).map((n) => n.textContent);
          const red = [...row.querySelectorAll('[aria-invalid]')].map((n) => (n.matches('.command-name') ? 'name' : 'line'));
          return (text ? said.length === 1 && said[0].includes(text) : !said.length) && red.join() === (field ?? '');
        },
        name,
        text,
        field,
      ),
    /** The layout: what each pane runs, and the commands it lists. */
    panes: () =>
      window.look((dialog) => {
        const selects = [...document.querySelectorAll(`${dialog} .layout-pane-select`)].filter((n) => n.getClientRects().length);
        return selects.map((select) => ({
          runs: select.selectedOptions[0].textContent,
          commands: [...select.querySelectorAll('optgroup[label="Commands"] option')].map((n) => n.textContent),
        }));
      }, DIALOG),
    runs: async () => (await dialog.panes()).map((pane) => pane.runs),
    /** Choose what a pane runs: its label opens the list, the start of the name finds it, Enter takes it. */
    async choose(pane, name) {
      await window.click(`${DIALOG} .layout-pane-label`, `Pane ${pane}`);
      await window.type(name);
      await window.press('Enter');
      await window.waitFor(
        `pane ${pane} to run ${name}`,
        (dialog, pane, name) => document.querySelectorAll(`${dialog} .layout-pane-select`)[pane - 1].selectedOptions[0].textContent === name,
        DIALOG,
        pane,
        name,
      );
    },
    async save() {
      await window.click(SAVE);
      await window.waitFor('the dialog to close', (dialog) => !document.querySelector(dialog), DIALOG);
    },
  };
  return dialog;
}

/** The lines the commands wrote, which tells one run from the next. */
const runsOf = (project) => async () => (await project.read('runs.txt').catch(() => '')).split(/\s*\r?\n/).filter(Boolean);

const ended = (window, tab, pane = 0) =>
  window.waitFor(
    `the command to end in pane ${pane} of tab ${tab}`,
    (tab, pane) => window.cliws.tabs()[tab]?.panes[pane]?.exitCode === 0,
    tab,
    pane,
  );

describe('The commands of a workspace', { concurrency: WINDOWS }, () => {
  test('are saved with a new workspace, whose layout runs them when it is opened', async () => {
    await withProject({ files: {}, repo: false, shell: false }, async (window, project) => {
      const dialog = dialogOf(window);
      const runs = runsOf(project);
      await window.click('#new-workspace');
      await window.waitFor('the dialog', (dialog) => document.querySelector(dialog), DIALOG);
      await window.type('site');
      await dialog.add('note', 'echo ran in %CLIWS_WORKSPACE%>> runs.txt');
      await dialog.choose(1, 'note'); // straight from the field to the list
      await window.click('.layout-choice', '2 side by side');
      assert.deepEqual(await dialog.panes(), ['note', 'Shell'].map((runs) => ({ runs, commands: ['note'] })));
      await window.screenshot('commands-new-workspace');
      await dialog.save();
      const config = await project.home.config();
      assert.match(config, /\[workspaces\.site\][^[]*panes = \["run:note", "shell"\]/);
      assert.match(config, /\[workspaces\.site\.commands\]\nnote = "echo ran in %CLIWS_WORKSPACE%>> runs\.txt"/);
      assert.deepEqual([await runs(), await window.tabs()], [[], []], 'saving starts nothing');

      await window.click('#workspace-list li', 'site', { count: 2 });
      await ended(window, 0);
      assert.deepEqual((await window.tabs())[0].panes.map((pane) => pane.launch), ['run:note', 'shell']);
      assert.deepEqual(await runs(), ['ran in site']);
      assert.deepEqual(window.problems, []);
    });
  });

  test('are changed in its dialog: added, renamed with the panes that run them, refused and removed', async () => {
    const commands = { note: 'echo first>> runs.txt', test: 'echo tested>> runs.txt' };
    await withProject({ files: {}, repo: false, shell: false, commands }, async (window, project) => {
      const dialog = dialogOf(window);
      const runs = runsOf(project);
      await window.click('#workspace-list li', 'demo');
      await window.click('.menu-item', 'note');
      await ended(window, 0);

      await dialog.edit('demo');
      assert.deepEqual(await dialog.rows(), ['note: echo first>> runs.txt', 'test: echo tested>> runs.txt']);
      await window.click('.layout-choice', '2 side by side');
      await dialog.choose(2, 'note');

      // Another name: the panes list it at once, and the one that runs it keeps it.
      await dialog.rename('note', 'web');
      await dialog.change('web', 'echo second>> runs.txt');
      assert.deepEqual(await dialog.panes(), [
        { runs: 'Shell', commands: ['web', 'test'] },
        { runs: 'web', commands: ['web', 'test'] },
      ]);
      // It can't go while a pane runs it, and says which one.
      await dialog.remove('web');
      await dialog.says('web', 'Pane 2 of the layout runs it');
      await dialog.remove('test');
      assert.deepEqual((await dialog.panes())[0].commands, ['web']);

      // Refused ones say why next to their field, and nothing is saved.
      const before = await project.home.config();
      await dialog.add('go', 'claude -p "go on"');
      // What is said below a field moves the button below it. A click on that must not miss.
      await window.click('.command-add', '', { holding: () => sleep(200) });
      await dialog.says('go', 'This command starts claude', 'line');
      assert.deepEqual((await dialog.rows()).slice(2), [': '], 'a new row, which counts for nothing while it is empty');
      await window.click(SAVE);
      await dialog.says('go', 'This command starts claude', 'line');
      assert.match((await dialog.rows())[1], /cliws profile add/);
      // It said so before Save as well, so only this shows that Save was refused.
      await window.waitFor('the field to correct', () => document.activeElement.matches('.command-line[aria-invalid]'));
      await window.screenshot('commands-refused-cli');
      await dialog.change('go', 'deploy --token=hunter2');
      await window.press('Tab');
      await dialog.says('go', '"--to..." looks like a key, token or password', 'line');
      await dialog.change('go', 'npm run go');
      await dialog.says('go', '');
      await dialog.rename('go', 'web');
      await window.press('Enter');
      await window.waitFor('the same name to be refused', () =>
        document.querySelectorAll('.command-row')[1].textContent.includes('Another command has this name'),
      );
      assert.ok(await window.look((dialog) => document.querySelector(dialog), DIALOG), 'the dialog stays open');
      assert.equal(await project.home.config(), before);

      // Taken away again, the rest is saved in one go: `note` became `web`, its pane too, and `test` is gone.
      await window.click('.command-row:nth-child(2) .command-remove');
      await dialog.save();
      const config = await project.home.config();
      assert.match(config, /panes = \["shell", "run:web"\]/);
      assert.match(config, /\[workspaces\.demo\.commands\]\nweb = "echo second>> runs\.txt"\n*$/);
      assert.deepEqual(await runs(), ['first'], 'saving runs nothing');

      // The tab that ran it knows its new name: Enter runs the line saved now.
      await window.waitFor('the new name on the tab', () => window.cliws.tabs()[0].name === 'demo: web');
      await window.click('.terminal-pane');
      await window.press('Enter');
      for (let i = 0; i < 50 && (await runs()).length < 2; i++) await sleep(100);
      assert.deepEqual(await runs(), ['first', 'second']);

      // What was refused as a secret is nowhere but in the field.
      const data = path.join(project.home.root, 'cliws', 'data');
      const files = (await readdir(data, { recursive: true, withFileTypes: true })).filter((entry) => entry.isFile());
      for (const { parentPath, name } of files) assert.doesNotMatch(await readFile(path.join(parentPath, name), 'utf8'), /hunter2/, name);
      const kept = await window.look(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }]));
      assert.doesNotMatch(kept, /hunter2/);

      // Taken out of config.toml by hand: the pane waits for a command with that name, not for one that starts like it.
      const file = path.join(project.home.root, 'cliws', 'config', 'config.toml');
      await writeFile(file, config.replace(/^web = .*\n/m, ''));
      await window.reload();
      await dialog.edit('demo');
      await dialog.add('web2', 'echo third>> runs.txt');
      assert.deepEqual(await dialog.runs(), ['Shell', '(missing command web)']);
      await dialog.rename('web2', 'web');
      await window.press('Tab');
      await window.waitFor('the pane to have its command again', () => document.querySelectorAll('.layout-pane-select')[1].selectedOptions[0].textContent === 'web');
      assert.deepEqual((await dialog.panes())[1].commands, ['web']);
      await dialog.save();
      assert.match(await project.home.config(), /panes = \["shell", "run:web"\]\n\n\[workspaces\.demo\.commands\]\nweb = "echo third>> runs\.txt"/);
      assert.deepEqual(window.problems, []);
    });
  });

  test('fit in the dialog when there are ten of them with long lines, in the smallest window too', async () => {
    const names = ['api', 'build', 'dev', 'docs', 'format', 'lint', 'migrate', 'seed', 'storybook-visual-regression', 'test'];
    const commands = Object.fromEntries(
      names.map((name) => [name, `npm run ${name} --workspace packages/web-client -- --port=8080 --host 0.0.0.0 --watch`]),
    );
    await withProject({ files: {}, repo: false, shell: false, commands }, async (window) => {
      const dialog = dialogOf(window);
      const looks = () =>
        window.look(
          (dialog, save) => {
            const body = document.querySelector(`${dialog} .dialog-body`);
            const rows = [...document.querySelectorAll('.command-row')].map((row) => row.getBoundingClientRect());
            const button = document.querySelector(save).getBoundingClientRect();
            return {
              rows: rows.length,
              sideways: body.scrollWidth > body.clientWidth || rows.some((row) => row.right > body.getBoundingClientRect().right),
              tall: rows.some((row) => row.height > 34),
              save: button.bottom <= window.innerHeight && button.height > 0,
            };
          },
          DIALOG,
          SAVE,
        );
      const fine = { rows: 10, sideways: false, tall: false, save: true };
      await dialog.edit('demo');
      await window.hover('.command-row:nth-child(5) .command-line');
      assert.deepEqual(await looks(), fine);
      await window.screenshot('commands-ten');
      const tip = (what) =>
        window.waitFor(
          `the tooltip ${what}`,
          // Without the places where it may wrap.
          (what) => document.querySelector('#tooltip:not([hidden])')?.textContent.replaceAll('\u200b', '') === what,
          what,
        );
      await tip(commands.format);
      await window.hover('.command-row:nth-child(9) .command-name');
      await tip('storybook-visual-regression');

      // As small as the window gets (tauri.conf.json).
      await window.resize(760, 440);
      await window.click('.command-add');
      await window.type('eleven');
      const seen = () =>
        window.look(() => {
          const field = document.activeElement.getBoundingClientRect();
          const body = document.querySelector('.dialog-body').getBoundingClientRect();
          return field.top >= body.top && field.bottom <= body.bottom;
        });
      assert.ok(await seen(), 'the field that is typed in must be in view');
      assert.deepEqual(await looks(), { ...fine, rows: 11 });
      await window.screenshot('commands-ten-small');
      await window.press('Escape');
      await window.waitFor('the dialog to close', (dialog) => !document.querySelector(dialog), DIALOG);
      assert.deepEqual(window.problems, []);
    });
  });
});
