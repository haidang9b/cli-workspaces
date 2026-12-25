// End to end: Config sync… in the real window. The CLIs are stubs, and their files are in the temp home.

import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

import { treeNames, waitForRow, withProject } from './project.mjs';
import { WINDOWS } from './window.mjs';

const SERVERS = `[mcp_servers.issues]
command = "npx"
args = ["-y", "issues <img src=x onerror='window.hacked = 1'>"]
env_vars = ["ISSUES_TOKEN"]
`;
const MINE = '{\n  "theme": "hunter2",\n  "mcpServers": {\n    "mine": {"command": "mine"}\n  }\n}\n';

/** A window with every CLI installed (as a stub) and nothing open. `shared`: { file: text }. */
function withClis({ shared = {}, ...project }, check) {
  return withProject(
    {
      files: { 'a.txt': '' },
      repo: false,
      shell: false,
      ...project,
      before: async ({ home }) => {
        for (const name of ['claude', 'copilot', 'gemini', 'codex']) await home.stub(name, name);
        await write(path.join(home.gemini, '.gemini', 'settings.json'), MINE);
        for (const [name, text] of Object.entries(shared)) await write(path.join(home.shared, name), text);
      },
    },
    check,
  );
}

async function write(file, text) {
  await mkdir(path.dirname(file), { recursive: true });
  await writeFile(file, text);
}

const text = (...parts) => readFile(path.join(...parts), 'utf8');

/** Settings > Config sync…, and wait for the comparison. */
async function openSync(window) {
  await window.click('#open-settings');
  await window.click('.settings-sync', 'Config sync…');
  await compared(window);
}

const compared = (window) =>
  window.waitFor('the comparison', () => {
    const dialog = document.querySelector('.dialog-sync');
    return dialog && !dialog.textContent.includes('Comparing…') && !dialog.hasAttribute('aria-busy');
  });

/** What the dialog says about each CLI: { name: text }. */
const shownFor = (window) =>
  window.look(() =>
    Object.fromEntries(
      [...document.querySelectorAll('.sync-tool')].map((node) => [
        node.querySelector('.sync-name').textContent,
        [...node.children].slice(1).map((part) => part.textContent).join('\n'),
      ]),
    ),
  );

const outcome = (window) =>
  window.waitFor('what was written', () => {
    const node = document.querySelector('.sync-outcome');
    return node && !node.hidden && node.textContent;
  });

/** Claude Code's commands on screen, and whether they are folded away: { lines, folded }. */
const commands = (window) =>
  window.look(() => {
    const node = document.querySelector('.sync-tool .sync-commands');
    return node && { lines: node.textContent, folded: !node.checkVisibility() };
  });

const canApply = (window) => window.look(() => !document.querySelector('.dialog-sync .primary').disabled);

describe('config sync', { concurrency: WINDOWS }, () => {
  test('shows what each CLI would get, and writes it when Apply is pressed', async () => {
    await withClis({ shared: { 'instructions.md': 'Be brief.\n', 'mcp.toml': SERVERS } }, async (window, { home }) => {
      await window.catchCopies();
      await openSync(window);
      const shown = await shownFor(window);
      assert.deepEqual(Object.keys(shown), ['Claude Code', 'GitHub Copilot CLI', 'Gemini CLI', 'Codex CLI']);
      for (const one of Object.values(shown)) assert.match(one, /\+ Be brief\./);
      assert.match(shown['Codex CLI'], /\+ mcp_servers\.issues = \{ command = "npx", .*<img src=x/);
      assert.match(shown['Claude Code'], /never opens\. To change them, run this yourself in /);
      // The user's own lines aren't shown, and nothing is written yet.
      assert.doesNotMatch(JSON.stringify(shown), /hunter2/);
      await window.screenshot('config-sync');
      const settings = [home.gemini, '.gemini', 'settings.json'];
      assert.equal(await text(...settings), MINE);
      assert.ok(!existsSync(path.join(home.claude, 'CLAUDE.md')));

      await window.click('.dialog-sync .primary', 'Apply');
      const done = await outcome(window);
      assert.match(done, /Written: 7 files\.Backup: .*backups/);
      assert.match(await text(home.claude, 'CLAUDE.md'), /Be brief\./);
      assert.match(await text(home.codex, 'config.toml'), /^\[mcp_servers\.issues\]\ncommand = "npx"\n/);
      const gemini = JSON.parse(await text(...settings));
      assert.equal(gemini.theme, 'hunter2');
      assert.deepEqual(Object.keys(gemini.mcpServers), ['mine', 'issues']);
      const backup = done.split('Backup: ')[1];
      assert.equal(await text(backup, 'gemini', 'settings.json'), MINE);

      // Nothing more to do, but the commands stay until the dialog closes: nobody ran them.
      assert.equal(await canApply(window), false);
      const after = await shownFor(window);
      assert.equal(after['Codex CLI'], 'Up to date.');
      const { lines, folded } = await commands(window);
      // Through cliws on Windows, because of the <.
      assert.match(lines, /^(cliws run claude '--'|claude) mcp add --scope user --env /);
      assert.equal(folded, false);
      await window.click('.sync-copy', 'Copy');
      assert.equal(await window.copied(1), lines);
      await window.screenshot('config-sync-written');
      assert.deepEqual(await window.tabs(), []); // it isn't typed or run anywhere
      assert.equal(await window.look(() => window.hacked), undefined);

      // Settings is still there behind it. The next time those commands aren't news, but still there.
      await window.press('Escape');
      await window.waitFor('only Settings', () => !document.querySelector('.dialog-sync') && document.querySelector('.dialog-settings'));
      await window.click('.settings-sync');
      await compared(window);
      assert.deepEqual(await commands(window), { lines, folded: true });
      // With the keyboard: the button inside comes only once it's open.
      const focused = () => window.look(() => document.activeElement.className || document.activeElement.localName);
      await window.press('Tab');
      assert.equal(await focused(), 'summary');
      await window.press('Tab');
      assert.equal(await focused(), 'sync-edit');
      await window.click('.sync-before summary');
      assert.deepEqual(await commands(window), { lines, folded: false });
      await window.press('Tab');
      assert.equal(await focused(), 'sync-copy');
      assert.deepEqual(window.problems, []);
    });
  });

  test("doesn't write what changed while the dialog was open, and shows it as it is now", async () => {
    const servers = '[mcp_servers.mine]\ncommand = "ours"\n';
    await withClis({ shared: { 'instructions.md': 'Be brief.\n', 'mcp.toml': servers } }, async (window, { home }) => {
      const config = path.join(home.codex, 'config.toml');
      await write(config, 'model = hunter2\n');
      await openSync(window);
      // What stays as it is, and why.
      const shown = await shownFor(window);
      assert.match(shown['Gemini CLI'], /\+ Be brief\.[^]*The server "mine" in .*settings\.json isn't from config sync/);
      assert.match(shown['Codex CLI'], /Left as it is: .*config\.toml: it isn't valid TOML, see line 1\./);
      assert.doesNotMatch(JSON.stringify(shown), /hunter2/);
      const { lines } = await commands(window);
      assert.match(lines, /mcp add .* mine '--' ours$/);
      await write(path.join(home.claude, 'CLAUDE.md'), 'My own.\n');
      await window.click('.dialog-sync .primary', 'Apply');
      const done = await outcome(window);
      assert.match(done, /Written: 4 files\./);
      assert.match(done, /Left as it is: .*CLAUDE\.md: it changed since it was compared/);
      assert.equal(await text(home.claude, 'CLAUDE.md'), 'My own.\n');
      assert.match(done, /Press Apply again/);
      assert.match((await shownFor(window))['Claude Code'], /\+ Be brief\./);
      await window.screenshot('config-sync-changed');

      // A shared file counts too: what is written is what was shown.
      await write(path.join(home.shared, 'instructions.md'), 'Be nice.\n');
      await window.click('.dialog-sync .primary', 'Apply');
      await window.waitFor('the new text', () => document.querySelector('.sync-tools').textContent.includes('+ Be nice.'));
      assert.equal(await text(home.claude, 'CLAUDE.md'), 'My own.\n');
      assert.match(await text(home.codex, 'AGENTS.md'), /Be brief\./);
      await window.click('.dialog-sync .primary', 'Apply');
      await window.waitFor('all of it', () => document.querySelector('.sync-outcome').textContent.includes('Written: 4 files.'));
      assert.match(await text(home.claude, 'CLAUDE.md'), /Be nice\.[^]*My own\.\n$/);
      // Nobody has run these yet, however often Apply was pressed.
      assert.deepEqual(await commands(window), { lines, folded: false });

      // With a key in it nothing is written, and it says why.
      await write(path.join(home.shared, 'instructions.md'), 'Use ghp_hunter2hunter2.\n');
      await window.press('Escape');
      await window.click('.settings-sync');
      const why = await window.waitFor('the reason', () => {
        const box = document.querySelector('.dialog-sync .dialog-error');
        return box && !box.hidden && box.textContent;
      });
      assert.match(why, /instructions\.md, line 1.*ghp_\.\.\./);
      assert.doesNotMatch(why, /hunter/);
      assert.equal(await canApply(window), false);
      assert.deepEqual(window.problems, []);
    });
  });

  test("writes into a profile's own folder only when that profile is picked", async () => {
    const profiles = [{ name: 'work', tool: 'claude', env: { CLAUDE_CONFIG_DIR: 'claude-work' } }];
    const files = { 'claude-work/a.txt': '' };
    const shared = { 'instructions.md': 'Be brief.\n', 'mcp.toml': SERVERS };
    await withClis({ files, profiles, shared }, async (window, { home, dir }) => {
      await openSync(window);
      assert.equal(await window.look(() => document.querySelector('.sync-profile select').value), '');
      await window.press('Tab');
      await window.waitFor('the list to have the focus', () => document.activeElement?.matches('.sync-profile select'));
      await window.type('P'); // picks "Profile work"
      await window.waitFor('the profile', () => document.querySelectorAll('.sync-tool').length === 1);
      const shown = await shownFor(window);
      assert.ok(shown['Claude Code'].includes(path.join(dir, 'claude-work', 'CLAUDE.md')), JSON.stringify(shown));
      assert.match(shown['Claude Code'], /cliws run claude --profile work '--' mcp add/);
      await window.screenshot('config-sync-profile');
      await window.click('.dialog-sync .primary', 'Apply');
      assert.match(await outcome(window), /Written: 1 file\./);
      assert.match(await text(dir, 'claude-work', 'CLAUDE.md'), /Be brief\./);
      assert.ok(!existsSync(path.join(home.claude, 'CLAUDE.md')));

      // Back to the usual ones, which still get theirs.
      await window.press('Tab');
      await window.type('T');
      await window.waitFor('the four CLIs', () => document.querySelectorAll('.sync-tool').length === 4);
      assert.equal(await canApply(window), true);
      assert.deepEqual(window.problems, []);
    });
  });

  test('makes the shared files and opens them, and no change in Settings gets lost on the way', async () => {
    await withClis({}, async (window, { home }) => {
      await openSync(window);
      assert.match(await window.look(() => document.querySelector('.sync-tools').textContent), /no shared files yet/);
      assert.equal(await canApply(window), false);
      await window.press('Escape');
      await window.click('.dialog-settings label', 'Flash');
      await window.click('.settings-sync');
      await compared(window);
      await window.click('.sync-edit', 'Edit shared files');
      // Settings has a change: it asks, and Cancel goes back to it.
      await window.click('.dialog-choice button', 'Cancel');
      const flash = () => window.look(() => document.querySelector('.dialog-settings input[type="checkbox"]')?.checked);
      assert.equal(await flash(), false);
      assert.ok(!existsSync(home.shared));

      await window.click('.settings-sync');
      await compared(window);
      await window.click('.sync-edit', 'Edit shared files');
      await window.waitFor('the question to have come up', () => !document.getAnimations().length);
      await window.screenshot('config-sync-unsaved');
      await window.click('.dialog-choice .primary', 'Save');
      await waitForRow(window, 'mcp.toml');
      assert.deepEqual(await treeNames(window), ['instructions.md', 'mcp.toml']);
      await window.screenshot('config-sync-files');
      assert.equal((await window.tabs()).length, 1);
      assert.match(await text(home.shared, 'mcp.toml'), /mcp_servers/);

      // It was saved, and the next time the same tab is used.
      await openSync(window);
      assert.equal(await flash(), false);
      await window.click('.sync-edit', 'Edit shared files');
      await window.waitFor('the dialogs to close', () => !document.querySelector('.dialog'));
      assert.equal((await window.tabs()).length, 1);

      // Settings that can't be saved stay open, and Cancel is Cancel: nothing opens after it.
      await window.press('w', { ctrl: true, shift: true });
      await window.waitFor('no tab', () => !window.cliws.tabs().length || document.querySelector('.dialog-confirm'));
      if ((await window.tabs()).length) await window.click('.dialog-confirm .dialog-actions button:not(.dialog-cancel)');
      await window.waitFor('no tab', () => !window.cliws.tabs().length);
      await window.click('#open-settings');
      await window.click('.dialog-settings label', 'Flash');
      await window.click('.dialog-settings input[type="text"]');
      await window.type('#12');
      await window.click('.settings-sync');
      await compared(window);
      await window.click('.sync-edit', 'Edit shared files');
      await window.click('.dialog-choice .primary', 'Save');
      await window.waitFor('Settings alone', () => document.querySelectorAll('.dialog').length === 1);
      await window.click('.dialog-settings .dialog-cancel', 'Cancel');
      await window.waitFor('no dialog', () => !document.querySelector('.dialog'));
      await sleep(1000); // long enough for a tab to open
      assert.deepEqual(await window.tabs(), []);
      assert.deepEqual(window.problems, []);
    });
  });
});
