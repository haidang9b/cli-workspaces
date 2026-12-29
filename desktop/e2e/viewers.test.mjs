// The Files view's pages, end to end: Markdown, diagrams, tables, notebooks,
// pictures, PDFs, sound and HTML. Run with `build.cmd e2e`.

import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { describe, test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { crc32, deflateSync } from 'node:zlib';

import { waitForDocument, withProject } from './project.mjs';
import { WINDOWS } from './window.mjs';

/** A PNG of one color. */
function png(width, height, [r, g, b]) {
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
    const length = Buffer.alloc(4);
    length.writeUInt32BE(data.length);
    const sum = Buffer.alloc(4);
    sum.writeUInt32BE(crc32(body));
    return Buffer.concat([length, body, sum]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 2, 0, 0, 0], 8);
  const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array(width).fill([r, g, b]).flat())]);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', head),
    chunk('IDAT', deflateSync(Buffer.concat(Array(height).fill(row)))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

/** Two seconds of a quiet tone. */
function wav() {
  const rate = 8000;
  const samples = Buffer.from(Array.from({ length: rate * 2 }, (_, i) => 128 + Math.round(10 * Math.sin(i / 3))));
  const head = Buffer.alloc(44);
  head.write('RIFF', 0, 'latin1');
  head.writeUInt32LE(36 + samples.length, 4);
  head.write('WAVEfmt ', 8, 'latin1');
  head.writeUInt32LE(16, 16);
  head.writeUInt16LE(1, 20);
  head.writeUInt16LE(1, 22);
  head.writeUInt32LE(rate, 24);
  head.writeUInt32LE(rate, 28);
  head.writeUInt16LE(1, 32);
  head.writeUInt16LE(8, 34);
  head.write('data', 36, 'latin1');
  head.writeUInt32LE(samples.length, 40);
  return Buffer.concat([head, samples]);
}

/** One page saying "Hello". `link`: a tall one, and wherever it's clicked, that leads there. */
function pdf({ link = '' } = {}) {
  const box = link ? '[0 0 300 2000]' : '[0 0 300 200]';
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    `<< /Type /Page /Parent 2 0 R /MediaBox ${box} /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >>${link && ' /Annots [6 0 R]'} >>`,
    '<< /Length 41 >>\nstream\nBT /F1 36 Tf 80 90 Td (Hello) Tj ET\n     \nendstream',
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
  ];
  if (link) objects.push(`<< /Type /Annot /Subtype /Link /Rect ${box} /Border [0 0 0] /A << /S /URI /URI (${link}) >> >>`);
  let text = '%PDF-1.4\n';
  const at = objects.map((object, i) => {
    const start = text.length;
    text += `${i + 1} 0 obj\n${object}\nendobj\n`;
    return start;
  });
  const table = text.length;
  const size = objects.length + 1;
  text += `xref\n0 ${size}\n0000000000 65535 f \n${at.map((n) => `${String(n).padStart(10, '0')} 00000 n \n`).join('')}`;
  return `${text}trailer\n<< /Size ${size} /Root 1 0 R >>\nstartxref\n${table}\n%%EOF\n`;
}

/** Run `check(address, asked)` with a site of our own, so no test goes online. `asked`: what was asked of it. */
async function withSite(check) {
  const asked = [];
  const server = createServer((request, response) => {
    asked.push(request.url);
    response.end('The site');
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  try {
    await check(`http://127.0.0.1:${server.address().port}`, asked);
  } finally {
    server.close();
    server.closeAllConnections();
  }
}

/** Click the link of the PDF in front (`pdf`) until `done()` in the page. The viewer takes a moment to draw it. */
async function followPdfLink(window, done) {
  for (let i = 0; i < 20 && !(await window.look(done)); i++) {
    await window.click('.pdf-frame');
    await sleep(500);
  }
}

async function openFile(window, name) {
  await window.click('.file-tree .tree-row.file', name);
  await waitForDocument(window, name);
}

describe('Viewers', { concurrency: WINDOWS }, () => {
  test('Markdown reads as a page, and a block is edited in place', async () => {
    const text = [
      '---',
      'title: Demo',
      '---',
      '',
      '# Hello',
      '',
      'A   paragraph with *odd*   spacing.',
      '',
      '- [ ] first',
      '- [x] second',
      '',
      '> [!NOTE]',
      '> Mind this.',
      '',
      '```js',
      'const a = 1;',
      '```',
      '',
      '```mermaid',
      'graph TD; Start-->Stop;',
      '```',
      '',
      '![local](pic.png) ![remote](https://example.com/x.png)',
      '',
      '<details><summary>More</summary>inside</details>',
      '<script>window.pwned = 1</script><img src="x" onerror="window.pwned = 2">',
      '',
      '[code](main.js) and [web](https://example.com/)',
      '',
    ].join('\r\n');
    const files = { 'README.md': text, 'main.js': 'let x;\n', 'pic.png': png(20, 10, [200, 80, 80]) };
    await withProject({ files }, async (window, project) => {
      await window.click('#toggle-files');
      await openFile(window, 'README.md');
      await window.waitFor('the page', () => document.querySelector('.md-page h1')?.textContent.includes('Hello'));
      await window.waitFor('the diagram', () => document.querySelector('.md-page .md-diagram img, .md-page .md-diagram svg'));
      await window.waitFor('the local picture', () => [...document.querySelectorAll('.md-page img')].some((img) => img.naturalWidth === 20));
      const page = await window.look(() => ({
        text: document.querySelector('.md-page').textContent,
        tasks: [...document.querySelectorAll('.md-page input[type="checkbox"]')].map((box) => box.checked),
        remote: [...document.querySelectorAll('.md-page img')].filter((img) => /example\.com/.test(img.src)).length,
        details: document.querySelectorAll('.md-page details').length,
        scripts: document.querySelectorAll('.md-page script').length,
        pwned: window.pwned ?? null,
      }));
      assert.deepEqual(page.tasks, [false, true]);
      assert.match(page.text, /https:\/\/example\.com\/x\.png/, 'where the remote picture is');
      assert.deepEqual([page.remote, page.details, page.scripts, page.pwned], [0, 1, 0, null]);
      await window.screenshot('viewer-markdown');

      // A task, then a paragraph: only their lines change.
      await window.click('.md-page input[type="checkbox"]');
      await window.waitFor('the tick', () => window.cliws.documents()[0].text.includes('- [x] first'));
      await waitForDocument(window, 'README.md', { dirty: false });
      const ticked = text.replace('- [ ] first', '- [x] first');
      assert.equal(await project.read('README.md'), ticked);
      await window.click('.md-page p', 'paragraph', { count: 2 });
      await window.waitFor('the block editor', () => document.activeElement?.matches('.md-editor textarea'));
      assert.equal(await window.look(() => document.activeElement.value), 'A   paragraph with *odd*   spacing.');
      await window.press('End', { ctrl: true });
      await window.type(' Edited.');
      await window.press('Enter', { ctrl: true });
      await window.waitFor('the edit', () => window.cliws.documents()[0].text.includes('Edited.'));
      await waitForDocument(window, 'README.md', { dirty: false });
      const edited = ticked.replace('spacing.', 'spacing. Edited.');
      assert.equal(await project.read('README.md'), edited);

      // Ctrl+Z takes back the paragraph, but never a change someone else made.
      await window.press('z', { ctrl: true });
      await project.becomes('README.md', ticked);
      await window.press('z', { ctrl: true, shift: true });
      await project.becomes('README.md', edited);
      await project.write('README.md', `${edited}Theirs.\r\n`);
      await window.waitFor('their change', () => document.querySelector('.md-page').textContent.includes('Theirs.'));
      await window.press('z', { ctrl: true });
      await project.stays('README.md', `${edited}Theirs.\r\n`);
      await project.write('README.md', edited);
      await window.waitFor('it without their change', () => !document.querySelector('.md-page').textContent.includes('Theirs.'));

      // A block from the menu, below the one the pointer is on; and the list of headings.
      await window.click('.md-page h1', 'Hello');
      await window.click('.md-grip button[aria-label^="Add"], .md-grip button');
      await window.click('.menu-item', 'Tasks');
      await window.waitFor('the block editor', () => document.activeElement?.matches('.md-editor textarea'));
      await window.press('Enter', { ctrl: true });
      const added = edited.replace('# Hello\r\n', '# Hello\r\n\r\n- [ ] First\r\n- [ ] Second\r\n');
      await project.becomes('README.md', added);
      await window.press('z', { ctrl: true });
      await project.becomes('README.md', edited);
      await window.click('.doc-tools button[aria-label="Table of contents"]');
      await window.click('.md-contents-row', 'Hello');

      // Text and back; the choice is kept for the next file.
      await window.press('m', { ctrl: true, shift: true });
      await waitForDocument(window, 'README.md', { mode: 'text' });
      await window.press('m', { ctrl: true, shift: true });
      await waitForDocument(window, 'README.md', { mode: 'page' });

      // A half-typed block is saved when another file is opened.
      await window.click('.md-page h1', 'Hello', { count: 2 });
      await window.waitFor('the block editor', () => document.activeElement?.matches('.md-editor textarea'));
      await window.press('End', { ctrl: true });
      await window.type(' again');
      await window.click('.md-page a', 'code');
      await waitForDocument(window, 'main.js');
      await window.waitFor('the heading', () => {
        const page = window.cliws.documents().find((doc) => doc.path === 'README.md');
        return page.text.includes('# Hello again') && !page.dirty;
      });
      assert.equal(await project.read('README.md'), edited.replace('# Hello', '# Hello again'));
      assert.deepEqual(window.problems, []);
    });
  });

  test('a half-typed block survives Alt+F4, without any session open', async () => {
    await withProject({ files: { 'README.md': '# Title\n\nText.\n' }, shell: false }, async (window, project) => {
      await window.press('e', { ctrl: true, shift: true });
      await openFile(window, 'README.md');
      await window.click('.md-page p', 'Text.', { count: 2 });
      await window.waitFor('the block editor', () => document.activeElement?.matches('.md-editor textarea'));
      await window.press('End', { ctrl: true });
      await window.type(' Half');
      // Alt+F4 goes to the system, not to the page. This is the same close request, and leaves the focus alone.
      assert.equal(await window.closes(() => window.look(() => void window.__TAURI__.window.getCurrentWindow().close())), 0);
      assert.equal(await project.read('README.md'), '# Title\n\nText. Half\n');
      assert.deepEqual(window.problems, []);
    });
  });

  test('a CSV file is a table, and editing a cell changes only that cell', async () => {
    const csv = 'name;note\r\n"Ada";"says ""hi"""\r\nBob;  spaced \r\n';
    await withProject({ files: { 'people.csv': csv } }, async (window, project) => {
      await window.click('#toggle-files');
      await openFile(window, 'people.csv');
      await window.waitFor('the table', () => document.querySelector('.table-view')?.textContent.includes('says "hi"'));
      await window.screenshot('viewer-table');
      await window.click('.table-cell', 'Bob', { count: 2 });
      await window.waitFor('the cell editor', () => document.activeElement?.matches('.table-editor'));
      await window.press('a', { ctrl: true });
      await window.type('Bo;b');
      await window.press('Enter');
      await window.waitFor('the new cell', () => [...document.querySelectorAll('.table-cell')].some((cell) => cell.textContent === 'Bo;b'));
      await project.becomes('people.csv', csv.replace('Bob', '"Bo;b"'));

      // Emptying a cell can be taken back, and so can the edit before it.
      await window.click('.table-cell', 'Bo;b');
      await window.press('Delete');
      await project.becomes('people.csv', csv.replace('Bob', '""'));
      await window.press('z', { ctrl: true });
      await project.becomes('people.csv', csv.replace('Bob', '"Bo;b"'));
      await window.press('z', { ctrl: true });
      await project.becomes('people.csv', csv);
      await window.press('z', { ctrl: true, shift: true });
      await project.becomes('people.csv', csv.replace('Bob', '"Bo;b"'));
      await window.waitFor('the cell again', () => [...document.querySelectorAll('.table-cell')].some((cell) => cell.textContent === 'Bo;b'));

      // Taking it back at once, while it's still being written.
      await window.click('.table-cell', 'Ada');
      await window.press('Delete');
      await window.press('z', { ctrl: true });
      await project.stays('people.csv', csv.replace('Bob', '"Bo;b"'));
      assert.ok(await window.look(() => [...document.querySelectorAll('.table-cell')].some((cell) => cell.textContent === 'Ada')));
      assert.equal((await waitForDocument(window, 'people.csv')).conflict, false);

      // Sorting only looks different; a new row goes where the pointer is.
      const cells = () => window.look(() => [...document.querySelectorAll('.table-canvas .table-cell')].map((cell) => cell.textContent));
      const edited = csv.replace('Bob', '"Bo;b"');
      await window.click('.table-name .table-sort');
      await window.click('.table-name .table-sort');
      await window.waitFor('Bo;b first', () => document.querySelector('.table-canvas .table-cell:not(.table-name)')?.textContent === 'Bo;b');
      await project.stays('people.csv', edited);
      await window.click('.table-name .table-sort');
      await window.waitFor('the usual order', () => document.querySelector('.table-canvas .table-cell:not(.table-name)')?.textContent === 'Ada');
      await window.click('.table-cell', 'Ada', { button: 'right' });
      await window.click('.menu-item', 'Insert row below');
      await project.becomes('people.csv', edited.replace('"Bo;b"', ';\r\n"Bo;b"'));
      await window.press('z', { ctrl: true });
      await project.becomes('people.csv', edited);
      assert.ok((await cells()).includes('Bo;b'));

      // A cell still being typed is saved when the window closes.
      await window.click('.table-cell', 'Ada', { count: 2 });
      await window.waitFor('the cell editor', () => document.activeElement?.matches('.table-editor'));
      await window.press('End');
      await window.type(' L');
      await window.click('#win-close');
      assert.equal(await window.closes(() => window.click('.dialog-confirm .dialog-actions button:not(.dialog-cancel)')), 0);
      assert.equal(await project.read('people.csv'), csv.replace('Bob', '"Bo;b"').replace('"Ada"', '"Ada L"'));
      assert.deepEqual(window.problems, []);
    });
  });

  test('pictures, PDFs, sound and HTML show as what they are', async () => {
    const files = {
      'pic.png': png(64, 32, [40, 160, 90]),
      'doc.pdf': pdf(),
      'tone.wav': wav(),
      'broken.mp4': 'not a video',
      'site.css': 'h1 { color: rgb(1, 2, 3); }',
      'page.html': '<link rel="stylesheet" href="site.css"><h1>Static</h1><script>document.title = "ran"</script>',
      'data.bin': Buffer.from([0, 1, 2, 3, 0, 255]),
    };
    await withProject({ files, uncommitted: { 'pic.png': png(48, 48, [90, 40, 160]) } }, async (window) => {
      await window.click('#toggle-files');
      await openFile(window, 'pic.png');
      await window.waitFor('the size', () => document.querySelector('.doc-tools .media-size')?.textContent === '48 × 48');
      await window.click('.doc-changes');
      await window.waitFor('both pictures', () => {
        const sizes = [...document.querySelectorAll('.image-compare .media-size')].map((node) => node.textContent);
        return sizes.join() === '64 × 32,48 × 48';
      });
      await window.screenshot('viewer-pictures');

      await openFile(window, 'doc.pdf');
      await window.waitFor('the PDF frame', () => document.querySelector('.pdf-frame')?.src.includes('doc.pdf'));
      await openFile(window, 'tone.wav');
      await window.waitFor('the sound', () => document.querySelector('audio')?.duration === 2);
      await openFile(window, 'broken.mp4');
      await window.waitFor('why it does not play', () => document.querySelector('.media-problem')?.getClientRects().length > 0);

      await openFile(window, 'page.html');
      await waitForDocument(window, 'page.html', { mode: 'text' });
      await window.click('.doc-bar .segment', 'Page');
      const frame = await window.waitFor('the page', () => {
        const node = document.querySelector('.page-frame');
        return node && { sandbox: node.getAttribute('sandbox'), html: node.srcdoc };
      });
      assert.equal(frame.sandbox, '', 'no scripts, no forms, no way out');
      assert.match(frame.html, /rgb\(1, 2, 3\)/, 'its stylesheet');

      await openFile(window, 'data.bin');
      await window.waitFor('that it is not text', () => /isn't text/.test(document.querySelector('.doc-note:not([hidden])')?.textContent ?? ''));
      // The broken video is the only thing that may complain.
      assert.deepEqual(window.problems.filter((text) => !/broken\.mp4/.test(text)), []);
    });
  });

  test('a link in a PDF shows where it leads, and the window stays where it is', async () => {
    await withSite(async (site, asked) => {
      const files = { 'web.pdf': pdf({ link: `${site}/page` }), 'mail.pdf': pdf({ link: 'mailto:ada@example.com' }) };
      await withProject({ files }, async (window) => {
        await window.catchOpens();
        await window.click('#toggle-files');
        await openFile(window, 'web.pdf');
        await followPdfLink(window, () => !window.cliws || document.querySelector('.menu'));
        assert.deepEqual([await window.look(() => Boolean(window.cliws)), asked], [true, []], 'the window is still the app');
        const address = await window.look(() => document.querySelector('.menu .web-address-text')?.textContent);
        assert.equal(address, `${site}/page`);
        await window.screenshot('viewer-pdf-link');
        await window.click('.menu .menu-item', 'Open in browser');
        await window.waitFor('the browser', () => window.opens.length === 1);
        assert.deepEqual(await window.opened(), [`${site}/page`]);

        // What isn't for a browser doesn't open, and says so.
        await openFile(window, 'mail.pdf');
        const status = () => document.querySelector('#status-left').textContent;
        await followPdfLink(window, () => /only http and https/.test(document.querySelector('#status-left').textContent));
        assert.match(await window.look(status), /only http and https/);

        const running = (await window.tabs()).map((tab) => tab.running);
        assert.deepEqual([running, asked], [[true], []], 'its shell still runs, and nobody went to the site');
        assert.deepEqual(window.problems, []);
      });
    });
  });

  test('notebooks and diagrams show, and a wrong diagram says why', async () => {
    const notebook = {
      nbformat: 4,
      nbformat_minor: 5,
      metadata: { language_info: { name: 'python' } },
      cells: [
        { cell_type: 'markdown', metadata: {}, source: ['# Analysis'] },
        {
          cell_type: 'code',
          metadata: {},
          execution_count: 4,
          source: ['plot()'],
          outputs: [
            { output_type: 'display_data', metadata: {}, data: { 'image/png': png(30, 20, [200, 120, 40]).toString('base64') } },
          ],
        },
        {
          cell_type: 'code',
          metadata: {},
          execution_count: 3,
          source: ['print(1 + 1)'],
          outputs: [{ output_type: 'stream', name: 'stdout', text: ['2\n'] }],
        },
      ],
    };
    const files = {
      'work.ipynb': JSON.stringify(notebook),
      'flow.mmd': 'graph LR; Read-->Write;\n',
      'wrong.mmd': 'graph LR; -->-->\n',
      'other.ipynb': 'not a notebook\n',
    };
    await withProject({ files }, async (window, project) => {
      await window.click('#toggle-files');
      await openFile(window, 'work.ipynb');
      const text = await window.waitFor('the output', () => {
        const node = document.querySelector('.nb-cells');
        return [...(node?.querySelectorAll('.nb-outputs') ?? [])].some((one) => one.textContent.includes('2')) && node.textContent;
      });
      await window.waitFor('the plot', () => document.querySelector('.nb-picture')?.naturalWidth === 30);
      assert.match(text, /Analysis/);
      assert.match(text, /print\(1 \+ 1\)/);
      await window.screenshot('viewer-notebook');
      await openFile(window, 'other.ipynb');
      await waitForDocument(window, 'other.ipynb', { mode: 'text' });
      await openFile(window, 'flow.mmd');
      await window.waitFor('the diagram', () => document.querySelector('.diagram-view .diagram-picture, .diagram-view img, .diagram-view svg'));
      await window.screenshot('viewer-diagram');
      await openFile(window, 'wrong.mmd');
      await window.waitFor('the reason', () => document.querySelector('.diagram-error'));
      assert.equal(await project.read('work.ipynb'), files['work.ipynb'], 'looking changes nothing');
      assert.deepEqual(window.problems, []);
    });
  });

  test('a page goes where its links and contents say, and keeps its place', async () => {
    const filler = Array.from({ length: 60 }, (_, i) => `Paragraph ${i}.\n`).join('\n');
    const files = {
      'one.md': `---\ntitle: One\n---\n\n# One\n\n[down](#far-away), [there](two.md#usage) and [away](https://example.com/a)\n\n${filler}\n## Far away\n\nHere.\n\n${filler}`,
      'two.md': `---\ntitle: Two\n---\n\n# Two\n\n${filler}\n## Usage\n\nLike this.\n\n${filler}`,
      'mixed.md': '# Mixed\r\n\nFirst.\r\n\nSecond.\n',
      'long.md': `# Long\n\n${'A line of a very long file.\n'.repeat(26_000)}`,
    };
    await withProject({ files, shell: false }, async (window, project) => {
      /** Whether that heading of the page on show is near its top. */
      const atTop = (text) =>
        window.waitFor(
          `"${text}" at the top`,
          (text) => {
            const scroller = [...document.querySelectorAll('.md-scroll')].find((node) => node.getClientRects().length);
            const head = [...(scroller?.querySelectorAll('h1, h2') ?? [])].find((node) => node.textContent.includes(text));
            const at = head && head.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
            return scroller?.scrollTop > 0 && at >= 0 && at < 60;
          },
          text,
        );
      /** Ctrl+Home, until the page has stopped: it glides there, and what is clicked meanwhile moves away. */
      const toTop = async () => {
        await window.press('Home', { ctrl: true });
        await window.waitFor('the top of the page', () =>
          [...document.querySelectorAll('.md-scroll')].some((node) => node.getClientRects().length && node.scrollTop === 0),
        );
      };
      await window.press('e', { ctrl: true, shift: true });
      await openFile(window, 'one.md');
      await window.click('.md-page a, .md-page [data-href]', 'down');
      await atTop('Far away');
      await toTop();
      // A web link is copied: nothing here opens a browser, or goes online.
      await window.catchCopies();
      await window.click('.md-page a, .md-page [data-href]', 'away');
      assert.equal(await window.copied(1), 'https://example.com/a');
      await window.click('.md-page a, .md-page [data-href]', 'there');
      await waitForDocument(window, 'two.md');
      await atTop('Usage');
      await window.click('.doc-tab', 'one.md');
      await window.click('.doc-tools button[aria-label="Table of contents"]');
      await window.click('.md-contents-link', 'Far away');
      await atTop('Far away');

      // The front matter of one file, hidden: the other one keeps its own.
      const front = () => window.look(() => [...document.querySelectorAll('.md-front')].filter((node) => node.getClientRects().length).length);
      assert.equal(await front(), 1);
      await window.click('.doc-tools button[aria-label="Front matter"]');
      await window.waitFor('it to hide', () => ![...document.querySelectorAll('.md-front')].some((node) => node.getClientRects().length));
      await window.click('.doc-tab', 'two.md');
      assert.equal(await front(), 1);

      // Esc drops what was typed in a block.
      await toTop();
      await window.click('.md-page h1', 'Two', { count: 2 });
      await window.waitFor('the block editor', () => document.activeElement?.matches('.md-editor textarea'));
      await window.type('nothing');
      await window.press('Escape');
      await window.waitFor('it to close', () => !document.querySelector('.md-editor'));
      await project.stays('two.md', files['two.md']);

      // The view chosen last is the one the next file opens in; a very long one is text anyway.
      await window.press('m', { ctrl: true, shift: true });
      await waitForDocument(window, 'two.md', { mode: 'text' });
      await openFile(window, 'mixed.md');
      await waitForDocument(window, 'mixed.md', { mode: 'text' });
      await window.waitFor('the editor', () => document.querySelector('.code-view:not([hidden]) .view-line')?.textContent.includes('Mixed'));

      // Seen as text and back, a block is still saved, and only its line changes.
      await window.click('.doc-bar .segment', 'Page');
      await waitForDocument(window, 'mixed.md', { mode: 'page' });
      await window.click('.md-page p', 'First.', { count: 2 });
      await window.waitFor('the block editor', () => document.activeElement?.matches('.md-editor textarea'));
      await window.press('End', { ctrl: true });
      await window.type(' More');
      await window.press('Enter', { ctrl: true });
      await project.becomes('mixed.md', '# Mixed\r\n\nFirst. More\r\n\nSecond.\n');
      await openFile(window, 'long.md');
      await waitForDocument(window, 'long.md', { mode: 'text' });

      // Changes shows text; leaving it by hand isn't undone by looking at the changes again.
      await window.click('.doc-tab', 'mixed.md');
      await window.click('.doc-changes');
      await waitForDocument(window, 'mixed.md', { mode: 'text' });
      await window.click('.doc-changes');
      await waitForDocument(window, 'mixed.md', { mode: 'page' });
      await window.click('.doc-changes');
      await waitForDocument(window, 'mixed.md', { mode: 'text' });
      await window.click('.doc-bar .segment', 'Page');
      await waitForDocument(window, 'mixed.md', { mode: 'page' });
      await window.click('.doc-bar .segment', 'Text');
      await waitForDocument(window, 'mixed.md', { mode: 'text' });
      await window.click('.doc-changes');
      await window.waitFor('the comparison', () => document.querySelector('.doc-changes[aria-pressed="true"]'));
      await window.click('.doc-changes');
      await window.waitFor('the end of it', () => document.querySelector('.doc-changes[aria-pressed="false"]'));
      assert.equal((await waitForDocument(window, 'mixed.md')).mode, 'text');
      assert.deepEqual(window.problems, []);
    });
  });

  test('a table filters, grows, and finishes writing before the window closes', async () => {
    const rows = Array.from({ length: 300 }, (_, i) => `row ${i},${i},x`);
    const csv = `name,number,note\n${rows.join('\n')}\n`;
    await withProject({ files: { 'big.csv': csv, 'small.csv': 'a,b\n1,2\n' }, shell: false }, async (window, project) => {
      await window.press('e', { ctrl: true, shift: true });
      await openFile(window, 'big.csv');
      await window.click('.table-filter');
      await window.type('row 29');
      await window.waitFor('fewer rows', () => /\b13 of 300/.test([...document.querySelectorAll('.doc-tools span')].map((node) => node.textContent).join('')));
      await project.stays('big.csv', csv);

      await openFile(window, 'small.csv');
      await window.click('.table-cell', '2', { button: 'right' });
      await window.click('.menu-item', 'Insert column right');
      await project.becomes('small.csv', 'a,b,\n1,2,\n');

      // Everything emptied at once, header included. Closing right after waits until it's written.
      await openFile(window, 'big.csv');
      await window.press('Escape');
      await window.fill('.table-filter', '');
      await window.waitFor('all rows', () => /(^|\D)300 rows/.test([...document.querySelectorAll('.doc-tools span')].map((node) => node.textContent).join('')));
      await window.click('.table-canvas .table-cell', 'row 3'); // it stayed at the row that was selected
      await window.press('a', { ctrl: true });
      await window.press('Delete');
      assert.equal(await window.closes(() => window.look(() => void window.__TAURI__.window.getCurrentWindow().close())), 0);
      assert.equal(await project.read('big.csv'), ',,\n'.repeat(301));
      assert.deepEqual(window.problems, []);
    });
  });

  test('pictures and diagrams zoom, and nothing that only looks harmless runs', async () => {
    const files = {
      'pic.png': png(64, 32, [40, 160, 90]),
      'flow.mmd': 'graph LR; Read-->Write;\n',
      'huge.mmd': Buffer.alloc(10 * 1024 * 1024 + 1, 'x\n'),
      'remote.html': '<h1>Hi</h1><img src="https://example.com/x.png"><img src="pic.png"><a href="https://example.com/">out</a>',
      'fake.pdf': '<!DOCTYPE html><h1>Not a PDF</h1><script>parent.postMessage("ran", "*"); fetch("https://example.com/")</script>',
    };
    await withProject({ files, shell: false }, async (window) => {
      await window.press('e', { ctrl: true, shift: true });
      await openFile(window, 'pic.png');
      const percent = () => window.look(() => [...document.querySelectorAll('.doc-tools .media-zoom, .doc-tools .diagram-zoom')].map((node) => node.textContent).join());
      await window.waitFor('the size', () => document.querySelector('.doc-tools .media-zoom')?.textContent === '100%');
      await window.click('.doc-tools button[aria-label^="Zoom in"], .doc-tools button[aria-label^="Larger"]');
      assert.match(await percent(), /^1[2-9]\d%$|^[2-9]\d\d%$/);
      await window.click('.media-fit');
      assert.equal(await percent(), '100%');

      await openFile(window, 'flow.mmd');
      const place = () => window.look(() => {
        const box = document.querySelector('.diagram-view .diagram-picture, .diagram-view img, .diagram-view svg')?.getBoundingClientRect();
        return box?.width ? { x: box.x, width: box.width } : null;
      });
      await window.waitFor('the diagram', () => document.querySelector('.diagram-view .diagram-picture, .diagram-view img, .diagram-view svg')?.getBoundingClientRect().width > 0);
      const before = await place();
      await window.click('.doc-tools button[aria-label^="Zoom in"]');
      const larger = await place();
      assert.ok(larger.width > before.width * 1.1, 'larger');
      await window.click('.diagram-view');
      await window.press('ArrowRight');
      assert.notEqual((await place()).x, larger.x, 'it moves');
      await openFile(window, 'remote.html');
      await window.click('.doc-bar .segment', 'Page');
      await window.waitFor('that something is left out', () => /remote content/.test(document.querySelector('.page-note:not([hidden])')?.textContent ?? ''));
      const html = await window.look(() => document.querySelector('.page-frame').srcdoc);
      assert.doesNotMatch(html, /example\.com/);
      assert.match(html, /pic\.png/, 'its own picture is there');

      // A web page named .pdf would run its scripts in the PDF's frame.
      await window.look(() => {
        window.ran = false;
        window.addEventListener('message', (event) => (window.ran ||= event.data === 'ran'));
      });
      await openFile(window, 'fake.pdf');
      await window.waitFor('why not', () => /isn't a PDF/.test(document.querySelector('.doc-body').textContent));
      assert.deepEqual(await window.look(() => [document.querySelectorAll('.pdf-frame').length, window.ran]), [0, false]);

      // Too big for a page: it says so instead of showing an empty one.
      await openFile(window, 'huge.mmd');
      await window.waitFor('the reason', () => /too big/.test(document.querySelector('.doc-note:not([hidden])')?.textContent ?? ''));
      assert.deepEqual(window.problems, []);
    });
  });
});
