// Finding in a terminal's output (Ctrl+Shift+F), end to end. Run with `build.cmd e2e`.

import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

import { withProject } from './project.mjs';
import { WINDOWS } from './window.mjs';

/** Press the key in a terminal, and wait until the bar has the keyboard. */
async function openBar(window) {
  await window.press('f', { ctrl: true, shift: true });
  await window.waitFor('the find bar to have the keyboard', () => document.activeElement.closest('.find-bar'));
}

/** Wait until the bar that is the `nth` one in the window says `text` about its matches. */
const says = (window, text, nth = 0) =>
  window.waitFor(
    `the find bar to say ${text || 'nothing'}`,
    (text, nth) => document.querySelectorAll('.find-bar')[nth]?.querySelector('.find-count').textContent === text,
    text,
    nth,
  );

/** Wait until the match the bar stands on is `text`, in the line on the screen that has `line`, and is there to be seen. */
const standsOn = (window, line, text, { pane = 0 } = {}) =>
  window.waitFor(
    `the find bar to stand on ${text} in ${line}`,
    (line, text, pane) => {
      const { screen, size } = window.cliws.tabs().find((tab) => tab.active).panes[pane];
      const lines = screen.split('\n');
      const row = lines.findIndex((one) => one.includes(line));
      if (row < 0) return false;
      const column = lines[row].indexOf(text, lines[row].indexOf(line));
      const box = document.querySelectorAll('.tab-view:not([hidden]) .xterm-screen')[pane];
      const { x, y, width, height } = box.getBoundingClientRect();
      const at = { x: x + (column * width) / size.cols, y: y + (row * height) / size.rows };
      // The one it stands on has a line around it, the others don't.
      const mark = [...box.querySelectorAll('.xterm-find-result-decoration')].find((node) => node.style.outlineStyle === 'solid');
      if (!mark || mark.style.display === 'none') return false;
      const seen = mark.getBoundingClientRect();
      if (Math.abs(seen.x - at.x) > 2 || Math.abs(seen.y - at.y) > 2) return false;
      const over = document.elementFromPoint(seen.x + seen.width / 2, seen.y + seen.height / 2);
      return !over.closest('.find-bar');
    },
    line,
    text,
    pane,
  );

/** How many marks there are on the screen. */
const marks = (window) =>
  window.look(
    () => [...document.querySelectorAll('.xterm-find-result-decoration')].filter((node) => node.getClientRects().length).length,
  );
const barGone = (window) => window.waitFor('the find bar to go', () => !document.querySelector('.find-bar'));

describe('Find in the output', { concurrency: WINDOWS }, () => {
  test('a line that has scrolled away is found, and Enter goes from match to match', async () => {
    const errors = { 40: 'error: no such file', 120: 'Error: again', 250: 'error: and again', 490: 'error: the last one' };
    const log = Array.from({ length: 500 }, (_, i) => `line ${i + 1} ${errors[i + 1] ?? 'fine'}\n`).join('');
    // Prints it, and one more once there is a file `go`.
    const program = `import { existsSync, readFileSync, writeFileSync } from 'node:fs';
process.stdout.write(readFileSync('log.txt', 'utf8'));
while (!existsSync('go')) await new Promise((resolve) => setTimeout(resolve, 50));
console.log('line 501 error: while nobody looked');
writeFileSync('done', '');
`;
    await withProject({ files: { 'log.txt': log, 'log.mjs': program } }, async (window, project) => {
      await window.type('node log.mjs');
      await window.press('Enter');
      await window.waitFor('the last line', () => window.cliws.tabs()[0].screen.includes('line 500 fine'));

      await openBar(window);
      await says(window, '');
      assert.equal(await marks(window), 0, 'nothing to find yet');
      await window.type('error');
      // The nearest one is on the screen already.
      await says(window, '4 of 4');
      await standsOn(window, 'line 490', 'error');
      await window.press('Enter');
      await says(window, '1 of 4');
      await standsOn(window, 'line 40 ', 'error');
      await window.screenshot('find-in-output');
      await window.press('Enter');
      await says(window, '2 of 4');
      await standsOn(window, 'line 120 ', 'Error');
      await window.press('Enter', { shift: true });
      await window.press('Enter', { shift: true });
      await says(window, '4 of 4');
      await window.click('.find-bar button[aria-label^="Next"]');
      await says(window, '1 of 4');

      // Upper and lower case: the button minds them, and the bar stays where it is.
      await window.click('.find-bar .find-option');
      await says(window, '1 of 3');
      await window.press('Enter');
      await standsOn(window, 'line 250 ', 'error');
      await window.click('.find-bar .find-option');
      await says(window, '3 of 4');

      await window.type(' in the moon');
      await says(window, 'No results');
      assert.equal(await marks(window), 0);
      await window.screenshot('find-no-results');
      await window.press('Enter');
      await says(window, 'No results');
      await window.press('a', { ctrl: true });
      await window.press('Backspace');
      await says(window, '');
      assert.equal(await marks(window), 0);

      // Here a text field has the keyboard, and not a program: no page reload, no second find bar from the browser, and
      // the menu for copy and paste.
      const left = await window.look(() => {
        const field = document.querySelector('.find-bar input');
        const ask = (event) => field.dispatchEvent(event);
        const made = { bubbles: true, cancelable: true };
        return {
          reload: ask(new KeyboardEvent('keydown', { ...made, key: 'F5' })),
          find: ask(new KeyboardEvent('keydown', { ...made, key: 'f', ctrlKey: true })),
          menu: ask(new MouseEvent('contextmenu', made)),
        };
      });
      assert.deepEqual(left, { reload: false, find: false, menu: true });

      await window.type('error');
      await says(window, '3 of 4');

      // What came in while another tab was in front is found when this one is back.
      await window.press('t', { ctrl: true, shift: true });
      await window.click('.menu-item', 'demo');
      await window.click('.menu-item', 'Shell');
      await window.waitFor('the other tab', () => window.cliws.tabs()[1]?.active);
      await project.write('go', '');
      await project.becomes('done', '');
      await sleep(500); // it's still on its way to the terminal
      await window.click('.tab', 'demo');
      await window.waitFor('the first tab', () => window.cliws.tabs()[0].active);
      await says(window, '3 of 5');
      await openBar(window);
      await window.press('Escape');
      await barGone(window);
      assert.equal(await marks(window), 0);
      await window.type('echo back');
      await window.waitFor('the keys in the terminal', () => window.cliws.tabs()[0].screen.endsWith('echo back'));

      // Elsewhere the key is for the sidebar's search, as before.
      await window.click('#workspace-list li', 'demo');
      await window.waitFor('the menu', () => document.querySelector('.menu-item'));
      await window.press('Escape');
      await window.press('f', { ctrl: true, shift: true });
      assert.equal(await window.look(() => document.activeElement.id), 'ws-search');
      assert.deepEqual(window.problems, []);
    });
  });

  test('a busy program goes on below the bar and hears nothing of it', async () => {
    // Prints more than a terminal keeps, then a line every 400 ms, or every 50 ms once there is a file `fast`.
    const program = `import { appendFileSync, existsSync, writeFileSync } from 'node:fs';
process.stdin.setRawMode(true);
process.stdin.on('data', (data) => appendFileSync('heard.txt', JSON.stringify(String(data))));
writeFileSync('heard.txt', '');
const lines = Array.from({ length: 10_500 }, (_, i) => (i % 1000 === 999 ? 'needle ' : 'line ') + i);
process.stdout.write(lines.join('\\r\\n') + '\\r\\n');
let turn = 0;
let tick = 0;
setInterval(() => {
  if (turn++ % 8 && !existsSync('fast')) return;
  process.stdout.write('tick ' + ++tick + '\\r\\n');
  writeFileSync('ticks.txt', String(tick));
}, 50);
`;
    await withProject({ files: { 'busy.mjs': program } }, async (window, project) => {
      const ticks = async () => Number(await project.read('ticks.txt').catch(() => 0));
      const moreTicks = async (count) => {
        const until = (await ticks()) + count;
        for (let i = 0; i < 300 && (await ticks()) < until; i++) await sleep(100);
        assert.ok((await ticks()) >= until, 'the program goes on');
      };
      await window.catchCopies();
      await window.type('node busy.mjs');
      await window.press('Enter');
      await window.waitFor('the program', () => /^tick 2$/m.test(window.cliws.tabs()[0].screen));
      await openBar(window);
      await window.type('needle');
      await says(window, '10 of 10');
      await window.press('Enter', { shift: true });
      await says(window, '9 of 10');
      await standsOn(window, 'needle 8999', 'needle');

      // Every new line takes away the oldest one. The bar stays, on the same match.
      await moreTicks(5);
      await standsOn(window, 'needle 8999', 'needle');
      await says(window, '9 of 10');
      assert.equal(await window.look(() => document.activeElement.closest('.find-bar') && document.activeElement.value), 'needle');

      // What the user selects stays selected, whatever is found meanwhile.
      await window.clickOutput('8995', { count: 2 });
      await moreTicks(4);
      await window.press('c', { ctrl: true, shift: true });
      assert.equal(await window.copied(1), '8995');
      await window.clickOutput('8995'); // with it still selected, Ctrl+C would copy it

      // New lines are found too, also when the program never pauses.
      await openBar(window);
      await window.type('tick');
      await project.write('fast', '');
      await window.waitFor('matches', () => / of \d+$/.test(document.querySelector('.find-count').textContent));
      const count = () => window.look(() => Number(document.querySelector('.find-count').textContent.split(' ').pop()));
      const before = await count();
      await moreTicks(40);
      assert.ok((await count()) >= before + 20, `${await count()} now, ${before} before 40 more`);
      await window.screenshot('find-while-busy');

      // Esc closes the bar, also when it's held a moment too long. The program would take it for a no.
      await window.press('Escape', { held: 3 });
      await barGone(window);
      assert.equal(await project.read('heard.txt'), '', 'the program heard something');
      // And Ctrl+C stops a program again, instead of copying the match.
      await window.press('c', { ctrl: true });
      for (let i = 0; i < 50 && !(await project.read('heard.txt')); i++) await sleep(100);
      assert.equal(await project.read('heard.txt'), '"\\u0003"');
      assert.equal(await window.look(() => window.copies.length), 1);
      assert.deepEqual(window.problems, []);
    });
  });

  test('each pane of a split tab has a bar of its own, which is never in the way of its match', async () => {
    const files = { 'left.txt': `${' '.repeat(30)}apple\n1\n2\n3 apple\n4 apple\n`, 'right.txt': 'an apple\na pear\nthe other apple\n' };
    await withProject({ files }, async (window) => {
      const show = async (name, pane) => {
        await window.type(process.platform === 'win32' ? `cls & type ${name}` : `clear; cat ${name}`);
        await window.press('Enter');
        await window.waitFor(
          `only ${name} on the screen`,
          (pane) => /^[^>$]*apple/.test(window.cliws.tabs()[0].panes[pane].screen),
          pane,
        );
      };
      await window.press('l', { ctrl: true, shift: true });
      await window.click('.menu-item', '2 side by side');
      await window.click('.pane-choice', 'Shell');
      await window.waitFor('the second shell', () => /[>$#%]$/.test(window.cliws.tabs()[0].panes[1].screen.trim()));
      await show('right.txt', 1);
      await openBar(window);
      await window.type('apple');
      await says(window, '2 of 2');

      await window.press('ArrowLeft', { alt: true });
      await show('left.txt', 0);
      await openBar(window);
      await says(window, '', 0);
      await window.type('apple');
      await says(window, '3 of 3', 0);
      await window.press('Enter');
      await says(window, '1 of 3', 0);
      await standsOn(window, 'apple', 'apple');
      await says(window, '2 of 2', 1);
      await window.screenshot('find-in-panes');
      // What gives the keyboard back to a terminal leaves it in its bar: these keys aren't for the program.
      await window.click('.tab-view:not([hidden]) .pane-divider', '', { count: 2 });
      await window.type('s');
      await says(window, 'No results', 0);
      await window.press('Backspace');
      await says(window, '3 of 3', 0);

      await window.press('Escape');
      await window.waitFor('only the other bar', () => document.querySelectorAll('.find-bar').length === 1);
      await says(window, '2 of 2');
      // The space: where the prompt just fills the line, cmd doesn't show the first key. And there it wraps.
      await window.type(' echo left');
      await window.waitFor('the keys in the left pane', () =>
        window.cliws.tabs()[0].panes[0].screen.replaceAll('\n', '').endsWith('echo left'),
      );
      assert.deepEqual(window.problems, []);
    });
  });
});
