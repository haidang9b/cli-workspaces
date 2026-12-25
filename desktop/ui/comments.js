// Review comments: where they're kept, how they follow their lines when the
// file changes, and the text "Copy review" puts on the clipboard. No DOM here.
//
// A comment: { id, scope, path, lines, body, whole }
//   scope: 'work' (uncommitted changes, or the branch) or a commit's full id
//   lines: the diff lines it's about, [{ kind, old, new, text }]; empty: the whole file
//   whole: made in Files, on lines of the file that needn't have changed
//
// Comments live in sessionStorage: they survive a page reload and are gone when
// the window closes. They quote source code, so they're never written to our
// config, state or logs.

const KEY = 'cliws.review';
const QUOTE_LINES = 12; // quoted lines per comment in the copied text
const SHORT_TEXT = 4; // a quote this short ("}") appears everywhere...
const SHORT_REACH = 10; // ...so it's only looked for this many lines around

const MARKS = { added: '+', removed: '-', same: ' ' };

/** The line number people look for: the new one, or the old one for a removed line. */
const numberOf = (line) => line.new ?? line.old ?? 0;

export class CommentStore {
  #storage;
  /** root -> comments */
  #all = new Map();
  #nextId = 1;

  constructor(storage = globalThis.sessionStorage) {
    this.#storage = storage;
    try {
      const saved = JSON.parse(storage?.getItem(KEY) ?? '[]');
      for (const [root, comments] of saved) {
        this.#all.set(root, comments);
        for (const comment of comments) this.#nextId = Math.max(this.#nextId, comment.id + 1);
      }
    } catch {
      this.#all.clear(); // unreadable: start empty
    }
  }

  #save() {
    try {
      this.#storage?.setItem(KEY, JSON.stringify([...this.#all]));
    } catch {
      // Storage can be full or unavailable; the comments still work until a reload.
    }
  }

  /** Every comment of a repository, by file and line. */
  list(root) {
    return [...(this.#all.get(root) ?? [])].sort(
      (a, b) =>
        Number(a.scope !== 'work') - Number(b.scope !== 'work') ||
        a.scope.localeCompare(b.scope) ||
        a.path.localeCompare(b.path) ||
        (a.lines.length ? numberOf(a.lines[0]) : -1) - (b.lines.length ? numberOf(b.lines[0]) : -1) ||
        a.id - b.id,
    );
  }

  forFile(root, scope, path) {
    return this.list(root).filter((comment) => comment.scope === scope && comment.path === path);
  }

  add(root, { scope, path, lines, body, whole = false }) {
    const comment = { id: this.#nextId++, scope, path, lines, body, whole };
    this.#all.set(root, [...(this.#all.get(root) ?? []), comment]);
    this.#save();
    return comment;
  }

  update(root, id, changes) {
    const comment = this.#all.get(root)?.find((one) => one.id === id);
    if (!comment) return;
    Object.assign(comment, changes);
    this.#save();
  }

  remove(root, id) {
    this.#all.set(root, (this.#all.get(root) ?? []).filter((one) => one.id !== id));
    this.#save();
  }

  clear(root) {
    this.#all.delete(root);
    this.#save();
  }
}

/**
 * Where a comment's lines are in `rows` (every line of the diff, each with its `hunk`):
 * { start, end }, or null when they're gone. The closest match wins. Lines that are
 * the same text but, say, committed by now still match.
 */
export function locate(comment, rows) {
  const { lines } = comment;
  if (!lines.length) return null;
  const from = numberOf(lines[0]);
  const text = lines.map((line) => line.text.trim()).join('');
  const reach = text.length < SHORT_TEXT ? SHORT_REACH : Infinity;
  for (const sameKind of [true, false]) {
    let best = null;
    let bestDistance = Infinity;
    for (let start = 0; start + lines.length <= rows.length; start++) {
      const fits = lines.every((line, i) => {
        const row = rows[start + i];
        return row.text === line.text && row.hunk === rows[start].hunk && (!sameKind || row.kind === line.kind);
      });
      if (!fits) continue;
      const distance = Math.abs(numberOf(rows[start]) - from);
      if (distance <= reach && distance < bestDistance) {
        best = { start, end: start + lines.length - 1 };
        bestDistance = distance;
      }
    }
    if (best) return best;
  }
  return null;
}

/** "line 42", "lines 42-44", "removed line 7", or "whole file". */
export function placeText(comment) {
  if (!comment.lines.length) return 'whole file';
  const fresh = comment.lines.filter((line) => line.new !== null).map((line) => line.new);
  const numbers = fresh.length ? fresh : comment.lines.map((line) => line.old);
  const [first, last] = [Math.min(...numbers), Math.max(...numbers)];
  const what = fresh.length ? '' : 'removed ';
  return first === last ? `${what}line ${first}` : `${what}lines ${first}-${last}`;
}

/** All comments as one text, for the user to paste into their CLI. */
export function reviewText(comments) {
  const parts = comments.map((comment, index) => {
    const where = comment.scope === 'work' ? '' : ` (in commit ${comment.scope.slice(0, 7)})`;
    const quote = comment.lines.slice(0, QUOTE_LINES).map((line) => `> ${MARKS[line.kind] ?? ' '}${line.text}`);
    if (comment.lines.length > QUOTE_LINES) quote.push(`> … ${comment.lines.length - QUOTE_LINES} more lines`);
    const head = `${index + 1}. ${comment.path}, ${placeText(comment)}${where}`;
    return [head, ...quote, ...(quote.length ? [''] : []), comment.body.trim()].join('\n');
  });
  return `Review comments on your changes:\n\n${parts.join('\n\n')}\n`;
}
