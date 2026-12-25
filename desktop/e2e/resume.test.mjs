// End to end: Resume… in the real window. The saved sessions are made up, and the CLIs are stubs.

import assert from 'node:assert/strict';
import { appendFile, mkdir, readdir, readFile, rm, utimes, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

import { withProject } from './project.mjs';
import { WINDOWS } from './window.mjs';

const LOGIN = '0a000000-0000-4000-8000-000000000001';
const DANANG = '0a000000-0000-4000-8000-000000000002';
const GUIDE = '0a000000-0000-4000-8000-000000000003';

const TITLE = '* About the login test'; // what the stubs say in the terminal's title

/**
 * A conversation as Claude Code saves it, last used `minutes` ago, in the directory `inside` the project's.
 * `config`: a config directory inside the project's, for one of a profile.
 */
async function savedSession({ home, dir }, { id, inside, config = null, title = null, prompt, minutes }) {
  const cwd = path.join(dir, inside);
  const at = new Date(Date.now() - minutes * 60_000);
  const lines = [
    {
      type: 'user',
      entrypoint: 'cli',
      cwd,
      sessionId: id,
      timestamp: at.toISOString(),
      message: { role: 'user', content: prompt },
    },
  ];
  if (title) lines.push({ type: 'ai-title', aiTitle: title, sessionId: id });
  const project = path.join(config ? path.join(dir, config) : home.claude, 'projects', cwd.replace(/[^a-z0-9]/gi, '-'));
  await mkdir(project, { recursive: true });
  return written(path.join(project, `${id}.jsonl`), lines, at);
}

/** The same as Gemini CLI saves it. */
async function savedByGemini({ home, dir }, { id, inside, prompt, minutes }) {
  const at = new Date(Date.now() - minutes * 60_000);
  const time = at.toISOString();
  const project = path.join(home.gemini, '.gemini', 'tmp', inside);
  await mkdir(path.join(project, 'chats'), { recursive: true });
  const cwd = path.join(dir, inside);
  await writeFile(path.join(project, '.project_root'), process.platform === 'win32' ? cwd.toLowerCase() : cwd);
  const lines = [
    { sessionId: id, projectHash: '00', startTime: time, lastUpdated: time, kind: 'main' },
    { id: 'm1', timestamp: time, type: 'user', content: [{ text: prompt }] },
    { $set: { lastUpdated: time } },
  ];
  return written(path.join(project, 'chats', `session-${time.slice(0, 16).replace(':', '-')}-${id.slice(0, 8)}.jsonl`), lines, at);
}

/** The same as GitHub Copilot CLI saves it. */
async function savedByCopilot({ home, dir }, { id, inside, title, prompt, minutes }) {
  const at = new Date(Date.now() - minutes * 60_000);
  const cwd = path.join(dir, inside);
  const session = path.join(home.copilot, 'session-state', id);
  await mkdir(session, { recursive: true });
  await writeFile(path.join(session, 'workspace.yaml'), `id: ${id}\ncwd: ${cwd}\nname: ${title}\n`);
  const event = (type, data) => ({ type, data, id: 'e1', timestamp: at.toISOString(), parentId: null });
  const lines = [
    event('session.start', { sessionId: id, startTime: at.toISOString(), context: { cwd } }),
    event('user.message', { content: prompt }),
  ];
  return written(path.join(session, 'events.jsonl'), lines, at);
}

/** Write a file of JSON lines that was last changed `at`. Resolves to its path. */
async function written(file, lines, at) {
  await writeFile(file, lines.map((line) => `${JSON.stringify(line)}\n`).join(''));
  await utimes(file, at, at);
  return file;
}

const THREE = [
  { id: LOGIN, inside: 'shop', title: 'Fix the login test', prompt: 'the sign-in test fails on Mondays!', minutes: 180 },
  { id: DANANG, inside: 'shop', title: 'Sửa trang Đà Nẵng', prompt: 'sửa giúp mình trang này', minutes: 20 },
  { id: GUIDE, inside: 'docs', prompt: 'Write <img src=x onerror="window.hacked = 1"> the guide\nand more', minutes: 2880 },
];

/**
 * A window with the workspaces demo (everything), shop, twin (also shop), docs and empty, and nothing open yet.
 * `project.savedIn`: the files of `sessions`. `by` says which CLI saved it, if not Claude Code.
 * `ready(project)`: what else has to be there when the window opens.
 */
function withSaved(sessions, check, profiles = [], ready = null) {
  return withProject(
    {
      files: { 'shop/a.txt': '', 'docs/a.txt': '', 'empty/a.txt': '', 'loose/a.txt': '' },
      repo: false,
      shell: false,
      profiles,
      also: { shop: 'shop', twin: 'shop', docs: 'docs', empty: 'empty' },
      before: async (project) => {
        project.home.env.CLIWS_LOG = 'debug';
        for (const name of ['claude', 'gemini', 'copilot']) await project.home.stub(name, TITLE);
        project.savedIn = [];
        for (const { by = savedSession, ...session } of sessions) project.savedIn.push(await by(project, session));
        await ready?.(project);
      },
    },
    check,
  );
}

/** Resume… in the menu of `workspace`. */
async function resumeIn(window, workspace) {
  await window.click('#workspace-list li', workspace);
  await window.click('.menu-item', 'Resume…');
}

/** Wait until the list shows exactly these titles, in this order. */
function listed(window, ...titles) {
  return window.waitFor(
    `the list: ${titles.join(', ')}`,
    (titles) => {
      const shown = [...document.querySelectorAll('.picker .picker-label')].map((node) => node.textContent);
      return JSON.stringify(shown) === JSON.stringify(titles);
    },
    titles,
  );
}

/** Wait until pane `pane` of tab `tab` runs a stub, and return some of what it said: { args, cwd, workspace, ... }. */
function said(window, tab, pane, names) {
  return window.waitFor(
    `the stub in tab ${tab}, pane ${pane}`,
    (tab, pane, names) => {
      // The path is longer than the terminal is wide.
      const screen = (window.cliws.tabs()[tab]?.panes[pane]?.screen ?? '').replaceAll('\n', '');
      if (!/gemini=.*?;/.test(screen)) return null; // that's the last one
      return Object.fromEntries(names.map((name) => [name, new RegExp(`${name}=(.*?);`).exec(screen)[1]]));
    },
    tab,
    pane,
    names,
  );
}
const started = (window, tab = 0, pane = 0) => said(window, tab, pane, ['args', 'cwd', 'workspace']);
/** The config directory `claude` was started with: the account the real one would use. */
const account = async (window, tab) => (await said(window, tab, 0, ['claude'])).claude;

/** Wait until state.json has the tabs as they are now, and return it. */
async function remembered(window, home) {
  const count = (await window.tabs()).length;
  let text = '';
  for (let i = 0; i < 50; i++) {
    text = await readFile(home.stateFile, 'utf8').catch(() => '{}');
    const tabs = JSON.parse(text).tabs ?? [];
    if (tabs.length === count && tabs.every((tab) => tab.panes.some((pane) => pane.launch))) return { text, tabs };
    await sleep(100);
  }
  throw new Error(`the tabs aren't remembered: ${text}`);
}

/** What the empty pane `pane` of the tab in front offers, in order: [[label, detail], ...]. */
function offered(window, pane = 0) {
  return window.waitFor(
    `the list in pane ${pane}`,
    (pane) => {
      const boxes = [...document.querySelectorAll('.split-pane')].filter((box) => box.getClientRects().length);
      const choices = [...(boxes[pane]?.querySelectorAll('.pane-choice') ?? [])];
      const text = (choice, part) => choice.querySelector(`.pane-choice-${part}`).textContent;
      return choices.length ? choices.map((choice) => [text(choice, 'label'), text(choice, 'detail')]) : null;
    },
    pane,
  );
}

const pickerClosed = (window) => window.waitFor('the list to close', () => !document.querySelector('.picker'));

const statusSays = (window, text) =>
  window.waitFor(`the message ${text}`, (text) => document.querySelector('#status-left').textContent.includes(text), text);

/** Everything CLI Workspaces wrote: config, state and logs. */
async function everythingWritten(home) {
  const root = path.join(home.root, 'cliws');
  const files = (await readdir(root, { recursive: true, withFileTypes: true })).filter((entry) => entry.isFile());
  return Promise.all(files.map((file) => readFile(path.join(file.parentPath, file.name), 'utf8'))).then((all) => all.join('\n'));
}

describe('resume', { concurrency: WINDOWS }, () => {
  test('a saved session comes back in a tab, and Enter after it ended goes on with the same one', async () => {
    await withSaved(THREE, async (window, { home, dir, savedIn }) => {
      await resumeIn(window, 'shop');
      await listed(window, 'Sửa trang Đà Nẵng', 'Fix the login test'); // the latest first, none of docs
      const rows = await window.look(() => [...document.querySelectorAll('.picker-item')].map((row) => row.textContent));
      assert.match(rows[1], /3h/);
      assert.ok(rows[1].includes('claude') && rows[1].includes(path.join(dir, 'shop')), rows[1]);
      await window.screenshot('resume-list');

      // As `cliws history` finds them: without accents, and in the first prompt too.
      await window.type('da nang');
      await listed(window, 'Sửa trang Đà Nẵng');
      await window.fill('.picker-input', 'mondays');
      await listed(window, 'Fix the login test');
      await window.fill('.picker-input', '');
      await listed(window, 'Sửa trang Đà Nẵng', 'Fix the login test');
      assert.deepEqual(await window.tabs(), [], 'nothing starts before one is picked');
      // Faster than the list: Enter means what was typed, not the row that is still on top.
      await Promise.all([window.type('!'), window.press('Enter')]);

      assert.deepEqual(await started(window), { args: `--resume ${LOGIN}`, cwd: path.join(dir, 'shop'), workspace: 'shop' });
      await window.waitFor('its title in the tab', () => window.cliws.tabs()[0].name === 'shop: * About the login test');
      assert.equal((await window.tabs())[0].panes[0].launch, 'claude');
      await window.screenshot('resume-tab');

      // It ends, and Claude Code writes to it then: going on here needs no question.
      await window.type('exit');
      await window.press('Enter');
      await window.waitFor('the end', () => window.cliws.tabs()[0].exitCode === 0);
      await appendFile(savedIn[0], '{"type":"mode"}\n');
      await window.press('Enter');
      await window.waitFor('it to run again', () => window.cliws.tabs()[0].running);
      assert.equal((await started(window)).args, `--resume ${LOGIN}`);
      assert.equal(await window.look(() => document.querySelector('.dialog')), null);

      // The tab comes back next time as one that ran Claude Code, and not as that conversation.
      const { text, tabs } = await remembered(window, home);
      assert.deepEqual(tabs[0].panes, [{ launch: { kind: 'tool', tool: 'claude', profile: null } }]);
      assert.ok(!text.includes(LOGIN), text);

      const written = await everythingWritten(home);
      assert.match(written, /desktop session opened.*claude/, 'the log is there');
      const kept = await window.look(() => JSON.stringify({ ...localStorage, ...sessionStorage }));
      for (const text of ['login test', 'Mondays', 'Nẵng', 'the guide', 'About']) {
        assert.ok(!written.includes(text) && !kept.includes(text), `${text} was saved or logged`);
      }
      assert.deepEqual(window.problems, []);
    });
  });

  test('a directory with nothing saved says so, and the switch shows those of every directory', async () => {
    await withSaved(THREE, async (window, { dir }) => {
      await resumeIn(window, 'empty');
      await window.waitFor('that there is nothing', () =>
        /no saved sessions/i.test(document.querySelector('.picker-list')?.textContent ?? ''),
      );
      await window.screenshot('resume-none');
      await window.press('Enter');
      assert.deepEqual(await window.tabs(), [], 'there was nothing to pick');

      await window.click('.picker-switch');
      const guide = 'Write <img src=x onerror="window.hacked = 1"> the guide';
      await listed(window, 'Sửa trang Đà Nẵng', 'Fix the login test', guide);
      await window.screenshot('resume-every');
      assert.equal(await window.look(() => document.querySelector('.picker img')), null, 'a title is only text');
      await window.type('guide'); // the field has the keyboard again
      await listed(window, guide);
      await window.click('.picker-item', 'the guide');

      // Under the workspace of its own directory, not the one it was picked from.
      assert.deepEqual(await started(window), { args: `--resume ${GUIDE}`, cwd: path.join(dir, 'docs'), workspace: 'docs' });
      assert.match((await window.tabs())[0].name, /^docs: /);
      assert.equal(await window.look(() => window.hacked), undefined);

      // The + menu lists those of the tab in front.
      await window.click('#new-tab');
      await window.click('.menu-item', 'Resume…');
      await listed(window, guide);
      await window.press('Escape');
      await window.waitFor('the list to close', () => !document.querySelector('.picker'));
      assert.equal((await window.tabs()).length, 1);
    });
  });

  test('an empty pane resumes in place, and a saved layout keeps the CLI but not the conversation', async () => {
    await withSaved(THREE, async (window, { home, dir }) => {
      await window.click('#workspace-list li', 'shop');
      await window.click('.menu-item', 'Shell');
      await window.waitFor('the shell prompt', () => /[>$#%]$/.test(window.cliws.tabs()[0]?.screen.trim() ?? ''));
      await window.press('l', { ctrl: true, shift: true });
      await window.click('.menu-item', '2 side by side');
      await window.click('.pane-choice', 'Resume…');
      await listed(window, 'Sửa trang Đà Nẵng', 'Fix the login test');
      await window.press('ArrowDown');
      await window.press('Enter');
      assert.deepEqual(await started(window, 0, 1), {
        args: `--resume ${LOGIN}`,
        cwd: path.join(dir, 'shop'),
        workspace: 'shop',
      });
      const tabs = await window.tabs();
      assert.equal(tabs.length, 1);
      assert.deepEqual(tabs[0].panes.map((pane) => pane.launch), ['shell', 'claude']);
      await window.screenshot('resume-pane');

      await window.press('l', { ctrl: true, shift: true });
      await window.click('.menu-item', 'Save as the layout of shop');
      await statusSays(window, 'Saved the layout of shop: shell, claude');
      const config = await home.config();
      assert.match(config, /panes = \["shell", "claude"\]/);
      assert.ok(!config.includes(LOGIN), config);
    });
  });

  test('one that may still be running asks first, and one whose directory is gone says so', async () => {
    const running = { ...THREE[0], minutes: 0 };
    const gone = { id: DANANG, inside: 'shop/gone', title: 'Of a directory that is gone', prompt: 'hi', minutes: 5 };
    await withSaved([running, gone], async (window) => {
      await resumeIn(window, 'shop');
      await listed(window, 'Fix the login test', 'Of a directory that is gone');
      await window.press('Enter');
      const question = await window.waitFor('the question', () => document.querySelector('.dialog-confirm')?.textContent);
      assert.match(question, /Fix the login test/);
      assert.match(question, /may still be running/);
      await window.screenshot('resume-ask');
      await window.press('Enter'); // the button that has the focus is Cancel
      await window.waitFor('the question to go', () => !document.querySelector('.dialog-confirm'));
      assert.deepEqual(await window.tabs(), []);

      // The + menu, with no tab yet: those of the selected workspace.
      await window.click('#new-tab');
      await window.click('.menu-item', 'Resume…');
      await window.click('.picker-item', 'directory that is gone');
      await statusSays(window, "isn't there anymore");
      assert.deepEqual(await window.tabs(), []);

      // Of two workspaces with this directory, the one it was picked from.
      await resumeIn(window, 'twin');
      await window.click('.picker-item', 'Fix the login test');
      await window.click('.dialog-confirm button', 'Resume anyway');
      const { args, workspace } = await started(window);
      assert.deepEqual([args, workspace], [`--resume ${LOGIN}`, 'twin']);
    });
  });

  test('one of another directory runs there, in a split tab too', async () => {
    const loose = { id: DANANG, inside: 'loose', title: 'In no workspace', prompt: 'hi', minutes: 1 };
    await withSaved([THREE[2], loose], async (window, { home, dir }) => {
      // demo has every directory inside it.
      await resumeIn(window, 'demo');
      await window.click('.picker-item', 'In no workspace');
      assert.deepEqual(await started(window), { args: `--resume ${DANANG}`, cwd: path.join(dir, 'loose'), workspace: '' });
      assert.match((await window.tabs())[0].name, /^loose: /);
      const state = await readFile(home.stateFile, 'utf8');
      assert.ok(state.includes('loose'), `it is a recent folder now: ${state}`);

      const everywhere = async () => {
        await window.click('.pane-choice', 'Resume…');
        await window.waitFor('the list', () => document.querySelector('.picker-item'));
        await window.press('Tab');
        await window.press(' ');
        await listed(window, 'In no workspace', 'Write <img src=x onerror="window.hacked = 1"> the guide');
        await window.type('guide');
        await listed(window, 'Write <img src=x onerror="window.hacked = 1"> the guide');
        await window.press('Enter');
      };
      const inDocs = { args: `--resume ${GUIDE}`, cwd: path.join(dir, 'docs'), workspace: 'docs' };
      await window.press('l', { ctrl: true, shift: true });
      await window.click('.menu-item', '2 side by side');
      await everywhere();
      assert.deepEqual(await started(window, 0, 1), inDocs);
      assert.match((await window.tabs())[0].name, /^loose: /, 'the tab stays where its other pane is');

      // With nothing else in it, the tab goes along.
      for (const pane of ['1', '2']) {
        await window.click('.pane-header', pane);
        await window.click('.split-pane.focused .pane-close');
        await window.click('.dialog-confirm button', 'End');
        await window.waitFor(`pane ${pane} to be empty`, (at) => !window.cliws.tabs()[0].panes[at].launch, Number(pane) - 1);
      }
      await window.press('l', { ctrl: true, shift: true });
      await window.click('.menu-item', '1 pane');
      await window.waitFor('one pane', () => window.cliws.tabs()[0].panes.length === 1);
      await everywhere();
      assert.deepEqual(await started(window), inDocs);
      const [tab] = await window.tabs();
      assert.match(tab.name, /^docs: /);
      assert.equal(tab.dir, path.join(dir, 'docs'));
    });
  });

  test('one of a profile goes on under its account, and one that profiles share is left to the user', async () => {
    const at = (name, config) => ({ name, tool: 'claude', env: { CLAUDE_CONFIG_DIR: config } });
    const profiles = [at('work', 'claude-work'), at('boss', 'claude-both'), at('side', 'claude-both')];
    const sessions = [
      { ...THREE[0], minutes: 30 },
      // The same id twice, as after copying ~/.claude to start a profile with it.
      { ...THREE[0], config: 'claude-work', title: 'Fix the login test at work', minutes: 20 },
      { ...THREE[1], config: 'claude-both', minutes: 10 },
    ];
    await withSaved(
      sessions,
      async (window, { home, dir }) => {
        const own = path.join(dir, 'claude-work');
        await resumeIn(window, 'shop');
        await listed(window, 'Sửa trang Đà Nẵng', 'Fix the login test at work', 'Fix the login test');
        const under = await window.look(() => [...document.querySelectorAll('.picker-under')].map((node) => node.textContent));
        const shop = path.join(dir, 'shop');
        assert.deepEqual(under, [`claude:boss, claude:side · ${shop}`, `claude:work · ${shop}`, `claude · ${shop}`]);
        await window.screenshot('resume-profiles');

        await window.click('.picker-item', 'at work');
        assert.equal((await started(window)).args, `--resume ${LOGIN}`);
        assert.equal(await account(window, 0), own);
        assert.equal((await window.tabs())[0].panes[0].launch, 'claude:work');
        await window.type('exit');
        await window.press('Enter');
        await window.waitFor('the end', () => window.cliws.tabs()[0].exitCode === 0);
        await window.press('Enter');
        await window.waitFor('it to run again', () => window.cliws.tabs()[0].running);
        assert.equal(await account(window, 0), own, 'still that account');

        // The copy without a profile is another one.
        await resumeIn(window, 'shop');
        await listed(window, 'Sửa trang Đà Nẵng', 'Fix the login test at work', 'Fix the login test');
        await window.press('ArrowDown');
        await window.press('ArrowDown');
        await window.press('Enter');
        assert.equal((await started(window, 1)).args, `--resume ${LOGIN}`);
        assert.equal(await account(window, 1), home.claude);

        // Which of two accounts is for the user to say: the commands, and nothing is started.
        await resumeIn(window, 'shop');
        await window.click('.picker-item', 'Đà Nẵng');
        const text = await window.waitFor('the commands', () => document.querySelector('.dialog-message')?.innerText);
        for (const name of ['boss', 'side']) {
          assert.ok(text.split('\n').includes(`  cliws run claude -p ${name} -- --resume ${DANANG}`), `each on its line: ${text}`);
        }
        await window.screenshot('resume-shared');
        const { text: state, tabs } = await remembered(window, home);
        assert.deepEqual(tabs.map((tab) => tab.panes[0].launch.profile), ['work', null]);
        assert.ok(!state.includes(LOGIN) && !/login/i.test(state), state);
        await window.click('.dialog button', 'Close');
        await window.waitFor('the dialog to close', () => !document.querySelector('.dialog'));
        assert.equal((await window.tabs()).length, 2);
        assert.deepEqual(window.problems, []);
      },
      profiles,
    );
  });

  test('a pane that ran a CLI comes back with the saved sessions of that CLI to choose from', async () => {
    const guide = { by: savedByGemini, id: DANANG, inside: 'shop', prompt: 'Translate the guide', minutes: 1 };
    await withSaved([THREE[0], THREE[2], guide], async (first, { home, dir, restart }) => {
      await first.click('#workspace-list li', 'shop');
      await first.click('.menu-item', 'Claude Code');
      assert.equal((await started(first)).args, '');
      await remembered(first, home);

      const window = await restart();
      await window.click('#last-tabs button', 'Reopen 1 tab');
      const choices = await offered(window);
      assert.deepEqual(choices.slice(0, 3).map(([label]) => label), ['Resume…', 'Claude Code', 'Shell']);
      assert.deepEqual(choices.slice(0, 2).map(([, detail]) => detail), ['saved by Claude Code', 'ran here']);
      assert.equal(choices.filter(([label]) => label === 'Resume…').length, 1);
      await window.screenshot('resume-reopened-pane');

      // Only one, and still it's for the user to pick.
      await window.press('1');
      await listed(window, 'Fix the login test');
      await window.screenshot('resume-reopened-list');
      await sleep(1000);
      assert.equal((await window.tabs())[0].panes[0].launch, null, 'nothing starts by itself');
      await window.press('Escape');
      await pickerClosed(window);
      assert.equal((await offered(window))[0][0], 'Resume…');

      // The switch has everything: the other CLI's too.
      await window.click('.pane-choice', 'Resume…');
      await listed(window, 'Fix the login test');
      await window.click('.picker-switch', 'Every CLI and every folder on disk');
      await listed(window, 'Translate the guide', 'Fix the login test', 'Write <img src=x onerror="window.hacked = 1"> the guide');
      await window.click('.picker-switch');
      await listed(window, 'Fix the login test');
      await window.press('Enter');
      const resumed = { args: `--resume ${LOGIN}`, cwd: path.join(dir, 'shop'), workspace: 'shop' };
      assert.deepEqual(await started(window), resumed);
      assert.equal((await window.tabs()).length, 1, 'in the pane it was picked from');
      const { text } = await remembered(window, home);
      assert.ok(!text.includes(LOGIN) && !text.includes('login test'), text);

      // The same for a tab that was only just closed.
      await window.press('w', { ctrl: true, shift: true });
      await window.click('.dialog-confirm button', 'End');
      await window.waitFor('the tab to close', () => !window.cliws.tabs().length && !document.querySelector('.dialog'));
      await window.press('z', { ctrl: true, shift: true });
      assert.equal((await offered(window))[0][1], 'saved by Claude Code');
      await window.press('1');
      await listed(window, 'Fix the login test');
      await window.press('Enter');
      assert.deepEqual(await started(window), resumed);
      assert.deepEqual(window.problems, []);
    });
  });

  test('after one that ran with a profile, the list has every account, and the pick decides which', async () => {
    const profiles = [{ name: 'work', tool: 'claude', env: { CLAUDE_CONFIG_DIR: 'claude-work' } }];
    const sessions = [
      { ...THREE[0], minutes: 5 },
      { ...THREE[1], config: 'claude-work', minutes: 20 },
      { by: savedByGemini, id: GUIDE, inside: 'shop', prompt: 'Translate the guide', minutes: 1 },
    ];
    await withSaved(
      sessions,
      async (window, { home, dir }) => {
        const shop = path.join(dir, 'shop');
        await window.click('#workspace-list li', 'shop');
        await window.click('.menu-item', 'profile work');
        assert.equal(await account(window, 0), path.join(dir, 'claude-work'));
        await window.press('w', { ctrl: true, shift: true });
        await window.click('.dialog-confirm button', 'End');
        await window.waitFor('the tab to close', () => !window.cliws.tabs().length && !document.querySelector('.dialog'));

        const again = async () => {
          await window.press('z', { ctrl: true, shift: true });
          const labels = (await offered(window)).map(([label]) => label);
          assert.deepEqual(labels.slice(0, 2), ['Resume…', 'Claude Code · profile work']);
          await window.click('.pane-choice', 'Resume…');
          await listed(window, 'Fix the login test', 'Sửa trang Đà Nẵng');
        };
        await again();
        const under = await window.look(() => [...document.querySelectorAll('.picker-under')].map((node) => node.textContent));
        assert.deepEqual(under, [`claude · ${shop}`, `claude:work · ${shop}`]);
        await window.screenshot('resume-reopened-profile');
        await window.click('.picker-item', 'Đà Nẵng');
        assert.equal((await started(window)).args, `--resume ${DANANG}`);
        assert.equal(await account(window, 0), path.join(dir, 'claude-work'));

        await window.press('w', { ctrl: true, shift: true });
        await window.click('.dialog-confirm button', 'End');
        await window.waitFor('the tab to close', () => !window.cliws.tabs().length && !document.querySelector('.dialog'));
        await again();
        await window.click('.picker-item', 'Fix the login test');
        assert.equal((await started(window)).args, `--resume ${LOGIN}`);
        assert.equal(await account(window, 0), home.claude, 'the account of the one that was picked');
        assert.equal((await window.tabs())[0].panes[0].launch, 'claude');
        assert.deepEqual(window.problems, []);
      },
      profiles,
    );
  });

  test("Resume… isn't first in a pane where it could only say no", async () => {
    // Copilot CLI is there, but can't resume yet. Claude Code could, but isn't installed.
    const ready = async ({ home, dir }) => {
      for (const file of ['claude.mjs', 'claude.cmd', 'claude']) await rm(path.join(home.root, 'bin', file), { force: true });
      const windows = process.platform === 'win32';
      const system = windows ? [path.join(process.env.SystemRoot, 'System32')] : ['/usr/bin', '/bin'];
      const key = Object.keys(process.env).find((name) => name.toUpperCase() === 'PATH') ?? 'PATH';
      home.env[key] = [path.join(home.root, 'bin'), ...system].join(path.delimiter);
      const ran = (tool) => ({ launch: { kind: 'tool', tool, profile: null } });
      const tab = { dir: path.join(dir, 'shop'), workspace: 'shop', layout: 'columns', panes: [ran('copilot'), ran('claude')], front: true };
      await mkdir(path.dirname(home.stateFile), { recursive: true });
      await writeFile(home.stateFile, JSON.stringify({ workspace_used: {}, tabs: [tab] }));
    };
    await withSaved(
      THREE,
      async (window) => {
        await window.click('#last-tabs button', 'Reopen 1 tab');
        const [copilot, claude] = [await offered(window, 0), await offered(window, 1)];
        assert.deepEqual(copilot.slice(0, 2).map(([label]) => label), ['GitHub Copilot CLI', 'Shell']);
        assert.deepEqual(claude[0], ['Claude Code', 'not installed']);
        // It's still in its usual place, for those of every CLI.
        for (const choices of [copilot, claude]) assert.deepEqual(choices.at(-1), ['Resume…', 'a saved session']);
        await window.screenshot('resume-reopened-not-first');
        await window.click('.pane-choice', 'Resume…');
        await listed(window, 'Sửa trang Đà Nẵng', 'Fix the login test');
        await window.press('Escape');
        await pickerClosed(window);
        assert.deepEqual(window.problems, []);
      },
      [],
      ready,
    );
  });

  test("Gemini CLI's are in the list too, and go on in their own directory", async () => {
    const guide = { by: savedByGemini, id: GUIDE, inside: 'shop', prompt: 'Translate the guide\nplease', minutes: 90 };
    await withSaved([...THREE, guide], async (window, { home, dir }) => {
      await resumeIn(window, 'shop');
      await listed(window, 'Sửa trang Đà Nẵng', 'Translate the guide', 'Fix the login test');
      const under = await window.look(() => document.querySelectorAll('.picker-under')[1].textContent);
      assert.match(under, /^gemini · /);
      await window.type('translate');
      await window.press('Enter');

      const { args, cwd, workspace, gemini } = await said(window, 0, 0, ['args', 'cwd', 'workspace', 'gemini']);
      assert.deepEqual([args, workspace, gemini], [`--resume ${GUIDE}`, 'shop', home.gemini]);
      // Gemini CLI saves it in lower case on Windows.
      assert.equal(cwd.toLowerCase(), path.join(dir, 'shop').toLowerCase());
      const [tab] = await window.tabs();
      assert.match(tab.name, /^shop: /);
      assert.equal(tab.panes[0].launch, 'gemini');
      const { text, tabs } = await remembered(window, home);
      assert.equal(tabs[0].panes[0].launch.tool, 'gemini');
      assert.ok(!text.includes(GUIDE) && !text.includes('Translate'), text);
    });
  });

  test("GitHub Copilot CLI's are only listed: picking one says so and starts nothing", async () => {
    const review = { by: savedByCopilot, id: GUIDE, inside: 'shop', title: 'Review the cart', prompt: 'look at it', minutes: 5 };
    await withSaved([...THREE, review], async (window) => {
      await resumeIn(window, 'shop');
      await listed(window, 'Review the cart', 'Sửa trang Đà Nẵng', 'Fix the login test');
      const under = await window.look(() => document.querySelector('.picker-under').textContent);
      assert.match(under, /^copilot · /);
      await window.click('.picker-item', 'Review the cart');
      await statusSays(window, "can't resume the saved sessions of GitHub Copilot CLI yet");
      assert.deepEqual(await window.tabs(), []);
    });
  });
});
