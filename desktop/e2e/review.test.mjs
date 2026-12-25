// The review panel, end to end. Run with `build.cmd e2e`.

import assert from 'node:assert/strict';
import { test } from 'node:test';

import { withProject } from './project.mjs';

/** Wait until the diff on show says `text`. */
const waitForDiff = (window, text) =>
  window.waitFor(
    `a diff with ${text}`,
    (text) => [...document.querySelectorAll('.diff-view')].some((view) => view.getClientRects().length && view.textContent.includes(text)),
    text,
  );

const confirm = '.dialog-confirm .dialog-actions button:not(.dialog-cancel)';

test('the review panel shows what changed, but no login, and leaves a CLI\'s own directory alone', async () => {
  const files = {
    'notes.txt': 'one\n',
    // Committed by mistake.
    '.codex/auth.json': '{"token":"sesame-committed"}\n',
    'codex-work/config.toml': 'model = "a"\n',
  };
  const uncommitted = {
    'notes.txt': 'two\n',
    '.codex/auth.json': '{"token":"sesame-changed"}\n',
    'codex-work/auth.json': '{"token":"sesame-new"}\n',
    'codex-work/config.toml': 'model = "b"\n',
  };
  // A profile that keeps Codex's own directory in the project.
  const profiles = [{ name: 'work', tool: 'codex', env: { CODEX_HOME: 'codex-work' } }];
  await withProject({ files, uncommitted, shell: false, profiles }, async (window, project) => {
    const noLogin = async () => assert.doesNotMatch(await window.look(() => document.body.textContent), /sesame/);
    const discard = async (path, action) => {
      await window.click(`.file-row[data-path="${path}"]`); // its buttons show while the pointer is on it
      await window.click(`.file-row[data-path="${path}"] [aria-label="${action}"]`);
      await window.click(confirm);
    };
    await window.click('#toggle-review');

    await window.click('.file-row[data-path="codex-work/auth.json"]');
    await waitForDiff(window, "codex-work/auth.json can hold Codex CLI's login");
    await noLogin();
    await window.click('.file-row[data-path=".codex/auth.json"]');
    await waitForDiff(window, ".codex/auth.json can hold Codex CLI's login");
    await noLogin();
    await window.screenshot('review-login');
    // The rest of that directory can be read, not changed.
    await window.click('.file-row[data-path="codex-work/config.toml"]');
    await waitForDiff(window, 'model = "b"');

    for (const [path, action] of [
      ['codex-work/config.toml', 'Discard its changes…'],
      ['codex-work/auth.json', 'Delete this new file…'],
    ]) {
      await discard(path, action);
      await window.waitFor('why it stays', () => /Codex CLI/.test(document.querySelector('.review-error:not([hidden])')?.textContent ?? ''));
      assert.equal(await project.read(path), uncommitted[path]);
      await window.click('.review-error button');
    }
    await discard('notes.txt', 'Discard its changes…');
    await project.becomes('notes.txt', files['notes.txt']);

    await window.click('.review-tab', 'History');
    await window.click('.commit-row', 'First version');
    await window.click('.commit-detail .file-row[data-path=".codex/auth.json"]');
    await waitForDiff(window, ".codex/auth.json can hold Codex CLI's login");
    await noLogin();
    assert.deepEqual(window.problems, []);
  });
});
