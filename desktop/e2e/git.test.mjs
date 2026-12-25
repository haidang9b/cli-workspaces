// Branches, stash, merge and the rest of git, end to end. Run with `build.cmd e2e`.
// What git does in each case is tested in src/git; here it's whether someone can get there.

import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

import { git, justDrawn, openText, waitForDocument, withProject } from './project.mjs';
import { WINDOWS } from './window.mjs';

const MIDDLE = ['two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine'].join('\n');
const text = (first, last) => `${first}\n${MIDDLE}\n${last}\n`;
const FILES = { 'app.txt': text('one', 'ten'), 'notes.txt': 'notes\n' };

// The app's git, like ours, goes without the settings of the person running the tests.
process.env.GIT_CONFIG_GLOBAL = process.platform === 'win32' ? 'NUL' : '/dev/null';
process.env.GIT_CONFIG_NOSYSTEM = '1';

/** A window on a repository, with nothing running. */
function inRepository(options, check) {
  return withProject({ files: FILES, shell: false, ...options }, async (window, project) => {
    const run = (...args) => git(project.dir, '--no-optional-locks', ...args).trim();
    await check(window, {
      ...project,
      git: run,
      /** Wait until git answers this. */
      async gitSays(expected, ...args) {
        const now = () => {
          try {
            return run(...args);
          } catch {
            return null; // what it asks about isn't there yet
          }
        };
        for (let i = 0; i < 100 && now() !== expected; i++) await sleep(100);
        assert.equal(run(...args), expected);
      },
    });
  });
}

/** Who commits, for the commits the app makes. */
function identify(run) {
  run('config', 'user.name', 'Ada Example');
  run('config', 'user.email', 'ada@example.com');
}

const openPanel = async (window, view = 'Changes') => {
  await window.press('g', { ctrl: true, shift: true });
  await window.click('.review-tab', view);
  await window.waitFor('the branch button', () => document.querySelector('.branch-button')?.getClientRects().length);
};

/** Go through the ⋯ menu. */
async function menu(window, ...labels) {
  await window.click('.repo-bar .icon-button');
  for (const label of labels) await window.click('.menu-item:not(.disabled)', label);
}

/** Click a button that a row shows under the pointer. */
async function rowAction(window, row, text, action) {
  const button = `${row}:hover [aria-label^="${action}"]`;
  const shows = () => window.look((button, row, text) => document.querySelector(button)?.closest(row).textContent.includes(text), button, row, text);
  // The list may redraw just then, with the row somewhere else: point at it again.
  for (let i = 0; i < 100; i++) {
    await window.hover(row, text);
    if (await shows()) break;
    await sleep(100);
  }
  await window.click(button);
}

/** Answer the list that is open. */
async function pick(window, name) {
  await window.waitFor('the list', () => document.querySelector('.picker-item'));
  await window.type(name);
  await window.waitFor(`${name} first`, (name) => document.querySelector('.picker-item[aria-selected="true"]')?.textContent.startsWith(name), name);
  await window.press('Enter');
}

const says = (window, selector, pattern) =>
  window.waitFor(
    `${pattern} in ${selector}`,
    (selector, pattern) =>
      [...document.querySelectorAll(selector)].some((node) => node.getClientRects().length && new RegExp(pattern).test(node.textContent)),
    selector,
    pattern,
  );
const gone = (window, selector) =>
  window.waitFor(`no ${selector}`, (selector) => ![...document.querySelectorAll(selector)].some((node) => node.getClientRects().length), selector);

// Each has its own window and directory, so they can run at the same time.
describe('Git', { concurrency: WINDOWS }, () => {
  test('switch branches from the status bar, with changes in the way, then make, rename and delete one', async () => {
    await inRepository({}, async (window, project) => {
      identify(project.git);
      project.git('switch', '-q', '-c', 'feature');
      await project.write('app.txt', text('one', 'feature'));
      project.git('commit', '-qam', 'On the feature');
      project.git('switch', '-q', 'main');
      await project.write('app.txt', text('mine', 'ten'));

      // The panel is closed, and stays closed.
      await window.click('#status-right .git-branch', 'main');
      await window.waitFor('the branches', () => document.querySelector('.picker-item'));
      await window.screenshot('git-branches');
      await pick(window, 'feature');
      await says(window, '.dialog', 'in the way of feature[^]*app\\.txt');
      await window.screenshot('git-in-the-way');
      assert.equal(project.git('branch', '--show-current'), 'main');
      await window.click('.dialog-actions button', 'Take them along');
      await project.gitSays('feature', 'branch', '--show-current');
      await project.becomes('app.txt', text('mine', 'feature'));
      await says(window, '#status-right .git-branch', '^feature');
      assert.equal(await window.look(() => document.querySelector('.branch-button')?.getClientRects().length ?? 0), 0);

      // The status bar asks git by itself, so it can be ahead of the switch, which may have a hook to run still.
      await window.waitFor('git to be done', () => !document.querySelector('.branch-button').disabled);
      // A name that is taken is refused where it was typed; spaces become dashes.
      await window.click('#status-right .git-branch');
      await window.click('.picker-item', 'New branch…');
      await window.waitFor('the name', () => document.activeElement?.matches('.dialog-prompt input'));
      await window.type('main');
      await window.press('Enter');
      await says(window, '.dialog-prompt .dialog-error', 'main');
      await window.fill('.dialog-prompt input', 'my new idea');
      await says(window, '.dialog-prompt', 'my-new-idea');
      await window.press('Enter');
      await project.gitSays('my-new-idea', 'branch', '--show-current');
      await project.becomes('app.txt', text('mine', 'feature'));
      await gone(window, '.dialog');

      await openPanel(window);
      await menu(window, 'Branch', 'Rename this branch…');
      await window.fill('.dialog-prompt input', 'idea');
      await window.press('Enter');
      await project.gitSays('idea', 'branch', '--show-current');
      await says(window, '.branch-button', '^idea$');

      // One that is merged goes, one with commits of its own stays.
      project.git('branch', 'old', 'main');
      await menu(window, 'Branch', 'Delete a branch…');
      await pick(window, 'old');
      await project.gitSays('feature\nidea\nmain', 'branch', '--format=%(refname:short)');
      project.git('stash', '-q');
      project.git('switch', '-q', 'main');
      await says(window, '.branch-button', '^main$');
      await window.press('g', { ctrl: true, shift: true });
      await gone(window, '.branch-button');
      await window.press('g', { ctrl: true, shift: true });
      await menu(window, 'Branch', 'Delete a branch…');
      await pick(window, 'idea');
      await says(window, '.review-error', 'git branch -D');
      await project.gitSays('feature\nidea\nmain', 'branch', '--format=%(refname:short)');
      assert.deepEqual(window.problems, []);
    });
  });

  test('an error opens the panel, and stays until it is closed', async () => {
    await inRepository({}, async (window, project) => {
      project.git('branch', 'other');
      // Another git is busy, as far as git can tell.
      await window.click('#status-right .git-branch', 'main');
      await window.waitFor('the branches', () => document.querySelector('.picker-item'));
      await project.write('.git/index.lock', '');
      await pick(window, 'other');
      await says(window, '.review-error', 'index\\.lock');
      await sleep(3500); // The panel looks again every few seconds.
      await says(window, '.review-error', 'index\\.lock');
      await window.click('.review-error button');
      await gone(window, '.review-error');
      assert.equal(project.git('branch', '--show-current'), 'main');
    });
  });

  test('stash changes and new files, look into the stash, and bring them back', async () => {
    await inRepository({ uncommitted: { 'app.txt': text('mine', 'ten'), 'new.txt': 'new\n' } }, async (window, project) => {
      identify(project.git);
      await openPanel(window);
      await menu(window, 'Stash', 'Stash changes and new files…');
      await window.waitFor('the message', () => document.activeElement?.matches('.dialog-prompt input'));
      await window.type('Half an idea');
      await window.press('Enter');
      await says(window, '.stash-row', 'Half an idea');
      await project.gitSays('', 'status', '--porcelain');

      await window.click('.stash-row', 'Half an idea');
      await says(window, '.file-row.in-stash', 'app\\.txt');
      await says(window, '.diff-line.added', 'mine');
      await window.click('.file-row.in-stash', 'new.txt');
      await says(window, '.diff-line.added', 'new');
      await window.screenshot('git-stash');

      // Apply keeps it, and pop doesn't.
      await rowAction(window, '.stash-row', '', 'Apply');
      await project.becomes('app.txt', text('mine', 'ten'));
      await project.becomes('new.txt', 'new\n');
      await project.gitSays('1', 'rev-list', '--walk-reflogs', '--count', 'refs/stash');
      project.git('checkout', '-q', '--', 'app.txt');
      project.git('clean', '-qf');
      await says(window, '.files', 'No uncommitted changes');
      await rowAction(window, '.stash-row', '', 'Pop');
      await project.becomes('new.txt', 'new\n');
      await gone(window, '.stash-row');
      await project.gitSays('', 'stash', 'list');

      // Dropping asks.
      await menu(window, 'Stash', 'Stash changes…');
      await window.waitFor('the message', () => document.activeElement?.matches('.dialog-prompt input'));
      await window.press('Enter');
      await says(window, '.stash-row', 'First version');
      await rowAction(window, '.stash-row', '', 'Drop');
      await says(window, '.dialog', 'Drop this stash');
      await window.press('Escape');
      await gone(window, '.dialog');
      assert.notEqual(project.git('stash', 'list'), '');
      await rowAction(window, '.stash-row', '', 'Drop');
      await window.click('.dialog-actions button', 'Drop');
      await project.gitSays('', 'stash', 'list');
      assert.deepEqual(window.problems, []);
    });
  });

  test('merge a branch, settle its conflicts, and continue; and abort one', async () => {
    await inRepository({}, async (window, project) => {
      identify(project.git);
      project.git('switch', '-q', '-c', 'theirs');
      await project.write('app.txt', text('their one', 'their ten'));
      await project.write('notes.txt', 'their notes\n');
      project.git('commit', '-qam', 'Theirs');
      project.git('switch', '-q', 'main');
      await project.write('app.txt', text('our one', 'our ten'));
      await project.write('notes.txt', 'our notes\n');
      project.git('commit', '-qam', 'Ours');
      const before = project.git('rev-parse', 'HEAD');

      await openPanel(window);
      const merge = async () => {
        await menu(window, 'Merge into this branch…');
        await pick(window, 'theirs');
        await says(window, '.operation', 'Merging[^]*2 files with conflicts');
      };
      await merge();
      await window.click('.operation button', 'Abort…');
      await window.click('.dialog-actions button', 'Abort it');
      await gone(window, '.operation');
      await project.becomes('app.txt', text('our one', 'our ten'));

      await merge();
      await window.click('.file-row', 'app.txt');
      await says(window, '.conflict-bar', 'Accept incoming');
      await window.screenshot('git-conflict');
      await window.click('.conflict-bar button', 'Accept incoming');
      await window.waitFor('one conflict left', () => document.querySelectorAll('.conflict-bar').length === 1);
      assert.match(await project.read('app.txt'), /^their one\ntwo\n/);
      await window.click('.conflict-bar button', 'Accept both');
      await project.becomes('app.txt', `their one\n${MIDDLE}\nour ten\ntheir ten\n`);
      await rowAction(window, '.file-row', 'app.txt', 'Stage');
      await says(window, '.operation', '1 file with conflicts');
      await says(window, '.file-row[data-section="staged"]', 'app\\.txt'); // the list follows the bar
      assert.equal(await window.look(() => [...document.querySelectorAll('.operation button')].find((b) => b.textContent === 'Continue').disabled), true);

      // The other one as a whole.
      await rowAction(window, '.file-row', 'notes.txt', 'Take one side');
      await window.click('.menu-item', 'Accept all current');
      await window.click('.dialog-actions button', 'Accept current');
      await says(window, '.operation', 'No conflicts left');
      assert.equal(await project.read('notes.txt'), 'our notes\n');
      await window.click('.operation button', 'Continue');
      await gone(window, '.operation');
      await project.gitSays(`${before} ${project.git('rev-parse', 'theirs')}`, 'log', '-1', '--format=%P');
      assert.deepEqual(window.problems, []);
    });
  });

  test('a click counts while the panel is still catching up with the last one', async () => {
    const names = ['a.txt', 'b.txt', 'c.txt', 'slow.txt'];
    const all = (text) => Object.fromEntries(names.map((name) => [name, text]));
    const files = { ...all('old\n'), '.gitattributes': 'slow.txt filter=slow\n' };
    await inRepository({ files, uncommitted: all('new\n') }, async (window, project) => {
      identify(project.git);
      // Every look at the changes takes a moment now, as in a big repository. Staging a.txt doesn't.
      project.git('config', 'filter.slow.clean', 'sleep 0.5; cat');
      await openPanel(window);
      await window.waitFor('the files', () => document.querySelectorAll('.file-row').length === 4);
      const staged = () => window.look(() => document.querySelectorAll('.file-row[data-section="staged"]').length);
      await rowAction(window, '.file-row', 'a.txt', 'Stage');
      await project.gitSays('a.txt', 'diff', '--cached', '--name-only');
      assert.equal(await staged(), 0, 'the panel is behind');
      await rowAction(window, '.file-row', 'c.txt', 'Stage');
      await project.gitSays('a.txt\nc.txt', 'diff', '--cached', '--name-only');
      await window.waitFor('both', () => document.querySelectorAll('.file-row[data-section="staged"]').length === 2);
      assert.deepEqual(window.problems, []);
    });
  });

  test('the panel catches up in a repository where a look takes longer than the pause between two', async () => {
    const files = { 'a.txt': 'old\n', 'slow.txt': 'old\n', '.gitattributes': 'slow.txt filter=slow\n' };
    await inRepository({ files, uncommitted: { 'a.txt': 'new\n', 'slow.txt': 'new\n' } }, async (window, project) => {
      identify(project.git);
      project.git('commit', '-q', '-m', 'A second one', 'a.txt');
      // git runs it several times for one look, which then takes about 5 s. The panel asks for one every 3 s.
      project.git('config', 'filter.slow.clean', 'sleep 0.7; cat');
      await openPanel(window);
      await window.waitFor('the files', () => document.querySelectorAll('.file-row').length === 1);
      await menu(window, 'Undo last commit');
      await window.waitFor('the message back', () => document.querySelector('.commit-message').value === 'A second one');
      assert.deepEqual(window.problems, []);
    });
  });

  test("a row's buttons take the click that comes just as the list is drawn anew", async () => {
    await inRepository({}, async (window, project) => {
      await project.write('app.txt', text('ONE', 'ten'));
      project.git('stash', '-q');
      await project.write('notes.txt', 'changed\n');
      await openPanel(window);
      await says(window, '.stash-row', 'First version');

      await window.hover('.file-row', 'notes.txt');
      const another = () => project.write('zz.txt', 'new\n');
      await window.click('.file-row [aria-label="Stage"]', '', { aimed: justDrawn(window, '.file-row', another) });
      await project.gitSays('notes.txt', 'diff', '--cached', '--name-only');
      await says(window, '.file-row[data-section="staged"]', 'notes.txt');

      await window.hover('.stash-row');
      const longer = () => project.write('zz.txt', 'new\nand longer\n');
      await window.click('.stash-row [aria-label^="Apply"]', '', { aimed: justDrawn(window, '.stash-row', longer) });
      await project.gitSays('app.txt', 'diff', '--name-only');
      assert.notEqual(project.git('stash', 'list'), '');
    });
  });

  test('stage one block, unstage it, stage one line, discard the rest', async () => {
    await inRepository({ uncommitted: { 'app.txt': text('one\nnew a\nnew b', 'TEN') } }, async (window, project) => {
      identify(project.git);
      await openPanel(window);
      await window.click('.file-row', 'app.txt');
      await window.waitFor('two blocks', () => document.querySelectorAll('.hunk-head').length === 2);
      await window.screenshot('git-blocks');
      await window.click('.hunk-head .hunk-action', 'Stage');
      await project.gitSays(text('one\nnew a\nnew b', 'ten').trim(), 'show', ':app.txt');
      assert.equal(await project.read('app.txt'), text('one\nnew a\nnew b', 'TEN'));

      await window.click('.file-row[data-section="staged"]');
      await window.click('.hunk-head .hunk-action', 'Unstage');
      await project.gitSays(FILES['app.txt'].trim(), 'show', ':app.txt');

      await gone(window, '.file-row[data-section="staged"]');
      await window.click('.file-row[data-section="unstaged"]');
      await says(window, '.hunk-action', '^Stage$');
      await window.click('.diff-line.added .diff-gutter');
      await window.click('.comment-editor .hunk-action', 'Stage');
      await project.gitSays(text('one\nnew a', 'ten').trim(), 'show', ':app.txt');

      // Throwing away asks, and takes only that block.
      await window.waitFor('the line to be gone', () => document.querySelector('.diff-line.added .diff-code')?.textContent === 'new b');
      await window.click('.hunk-head .hunk-action', 'Discard…');
      await says(window, '.dialog', 'Discard these changes');
      assert.equal(await project.read('app.txt'), text('one\nnew a\nnew b', 'TEN'));
      await window.click('.dialog-actions button', 'Discard');
      await project.becomes('app.txt', text('one\nnew a', 'TEN'));
      assert.deepEqual(window.problems, []);
    });
  });

  test('a diff that was asked for twice is drawn once, so no button moves under the pointer', async () => {
    await inRepository({ uncommitted: { 'app.txt': text('one\nnew a', 'TEN') } }, async (window) => {
      await openPanel(window);
      // Asked again before the first answer is there, as when the list is loaded again just after a click on a file.
      // The second answer comes late.
      await window.look(async () => {
        const { api } = await import('/api.js');
        const ask = api.gitDiff;
        let asked = 0;
        let askedAgain;
        const again = new Promise((resolve) => (askedAgain = resolve));
        api.gitDiff = async (...args) => {
          const turn = ++asked;
          if (turn === 2) askedAgain();
          const answer = await ask(...args);
          if (turn === 1) await again;
          if (turn === 2) await new Promise((resolve) => (globalThis.letItCome = resolve));
          return answer;
        };
      });
      await window.click('.file-row', 'app.txt', { count: 2 });
      await window.waitFor('two blocks', () => document.querySelectorAll('.hunk-head').length === 2);
      await window.click('.diff-line.added .diff-gutter');
      await window.waitFor('the second answer', () => document.querySelector('.comment-editor') && globalThis.letItCome);
      await window.look(() => {
        globalThis.block = document.querySelector('.hunk-head');
        globalThis.letItCome();
      });
      await sleep(300);
      assert.ok(await window.look(() => document.querySelector('.comment-editor .comment-note').hidden), 'nothing changed in the file');
      await window.click('.comment-editor button', 'Cancel');
      assert.ok(await window.look(() => globalThis.block.isConnected), 'the diff is the one that was there');
      assert.deepEqual(window.problems, []);
    });
  });

  test('from a commit in History: cherry-pick, tag, revert, check out; then undo the last commit', async () => {
    await inRepository({}, async (window, project) => {
      identify(project.git);
      project.git('switch', '-q', '-c', 'topic');
      await project.write('extra.txt', 'extra\n');
      project.git('add', '-A');
      project.git('commit', '-qm', 'Add the extra');
      project.git('switch', '-q', 'main');
      await openPanel(window, 'History');
      const commit = async (subject, action) => {
        await window.click('.commit-row', subject, { button: 'right' });
        await window.click('.menu-item', action);
      };
      await window.click('.segment', 'All branches');
      await window.click('.commit-row', 'Add the extra', { button: 'right' });
      await says(window, '.menu', 'Cherry-pick');
      await window.screenshot('git-commit-menu');
      await window.click('.menu-item', 'Cherry-pick');
      await project.gitSays('Add the extra\nFirst version', 'log', '--format=%s', 'main');
      await project.becomes('extra.txt', 'extra\n');

      await commit('First version', 'New tag here…');
      await window.waitFor('the name', () => document.activeElement?.matches('.dialog-prompt input'));
      await window.type('v1');
      await window.press('Enter');
      await project.gitSays(project.git('rev-parse', 'main~1'), 'rev-parse', 'v1');
      await gone(window, '.dialog');

      await commit('Add the extra', 'Revert');
      await project.gitSays('Revert "Add the extra"\nAdd the extra\nFirst version', 'log', '--format=%s', 'main');

      await window.click('.review-tab', 'Changes');
      await menu(window, 'Undo last commit');
      await project.gitSays('Add the extra\nFirst version', 'log', '--format=%s', 'main');
      await project.gitSays('D  extra.txt', 'status', '--porcelain');
      await window.waitFor('the message back', () => document.querySelector('.commit-message').value.startsWith('Revert "Add the extra"'));
      project.git('reset', '-q', '--hard');

      await window.click('.review-tab', 'History');
      await commit('First version', 'Check out this commit');
      await project.gitSays('', 'branch', '--show-current');
      await says(window, '.branch-button', 'on no branch');
      assert.deepEqual(window.problems, []);
    });
  });

  test('a new repository: make it, commit everything, publish it, and rebase with a warning', async () => {
    await inRepository({ repo: false }, async (window, project) => {
      await window.press('g', { ctrl: true, shift: true });
      await window.click('.review-tab', 'Changes');
      await window.click('.review-none button', 'Make it a repository');
      await window.click('.dialog-actions button', 'Make it one');
      await window.waitFor('the branch button', () => document.querySelector('.branch-button')?.getClientRects().length);
      identify(project.git);
      project.git('symbolic-ref', 'HEAD', 'refs/heads/main');
      const remote = path.join(project.home.root, 'remote.git');
      await mkdir(remote);
      git(remote, 'init', '-q', '--bare');
      project.git('remote', 'add', 'origin', remote);

      await window.fill('.commit-message', 'Start');
      await window.click('.commit-more-button');
      await says(window, '.menu', 'signed off');
      await window.screenshot('git-commit-ways');
      await window.click('.menu-item', 'Commit everything');
      await project.gitSays('Start', 'log', '--format=%s');
      assert.equal(project.git('status', '--porcelain'), '');
      await window.click('.commit-actions button', 'Push branch');
      await project.gitSays('origin/main', 'rev-parse', '--abbrev-ref', 'main@{upstream}');

      // Main was pushed, so putting it on top of something else makes new commits of it.
      const nothing = '4b825dc642cb6eb9a060e54bf8d69288fbee4904'; // git's own id for no files
      project.git('branch', 'base', project.git('commit-tree', nothing, '-m', 'Base'));
      const before = project.git('rev-parse', 'main');
      await menu(window, 'Rebase this branch…');
      await pick(window, 'base');
      await says(window, '.dialog', 'force push');
      await window.press('Escape');
      await gone(window, '.dialog');
      assert.equal(project.git('rev-parse', 'main'), before);
      await menu(window, 'Rebase this branch…');
      await pick(window, 'base');
      await window.click('.dialog-actions button', 'Rebase anyway');
      await project.gitSays('Start\nBase', 'log', '--format=%s');
      assert.deepEqual(window.problems, []);
    });
  });

  test('what is typed in Files is saved before git switches', async () => {
    await inRepository({}, async (window, project) => {
      identify(project.git);
      project.git('switch', '-q', '-c', 'other');
      await project.write('app.txt', text('one', 'other'));
      project.git('commit', '-qam', 'Other');
      project.git('switch', '-q', 'main');
      await window.press('e', { ctrl: true, shift: true });
      await openText(window, 'notes.txt');
      await window.click('.code-view:not([hidden]) .view-line');
      await window.press('End');
      await window.type(' typed');
      // Right away, before it saves by itself.
      await window.click('#status-right .git-branch', 'main');
      await pick(window, 'other');
      await project.gitSays('other', 'branch', '--show-current');
      assert.equal(await project.read('notes.txt'), 'notes typed\n');
      await waitForDocument(window, 'notes.txt', { dirty: false });
      assert.deepEqual(window.problems, []);
    });
  });
});
