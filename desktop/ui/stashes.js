// The stashes under the changed files: a row each, and the files of the one that is open.

import { icon } from './icons.js';
import { shortAge } from './history.js';
import { el, fileRow } from './reviewparts.js';

/** What to call a stash. */
export function stashName({ message, on }) {
  // Without a message git names the commit it was made on: leave out the id.
  return message || `Changes on “${on.replace(/^[0-9a-f]+ /, '')}”`;
}

export class StashList {
  #api;
  #list = [];
  #open = null; // the id of the one whose files are listed
  #files = null; // api.gitStashFiles of that one

  constructor(api) {
    this.#api = api;
  }

  get list() {
    return this.#list;
  }

  clear() {
    this.#list = [];
    this.#open = null;
    this.#files = null;
  }

  /** Ask git again. `current()`: whether the answer is still wanted. */
  async load(dir, current) {
    const list = await this.#api.gitStashes(dir);
    if (!current()) return;
    this.#list = list;
    if (!list.some((stash) => stash.id === this.#open)) this.close();
  }

  /** Different whenever the rows are. */
  key() {
    return [this.#list.map((stash) => stash.id), this.#open, this.#files !== null];
  }

  close() {
    this.#open = null;
    this.#files = null;
  }

  /** Open a stash, or close it. Resolves to its first entry, or null. */
  async toggle(dir, id) {
    if (this.#open === id) {
      this.close();
      return null;
    }
    this.#open = id;
    this.#files = null;
    const files = await this.#api.gitStashFiles(dir, id);
    if (this.#open !== id) return null;
    this.#files = files;
    return this.entries()[0] ?? null;
  }

  /** The files of the open one, like the panel's other files: [{ section, source, file }]. */
  entries() {
    if (!this.#files) return [];
    const { files, untracked, untrackedId } = this.#files;
    const from = (list, id) => list.map((file) => ({ section: 'stash', source: { kind: 'commit', id }, file }));
    return [...from(files, this.#open), ...from(untracked, untrackedId)];
  }

  /** `selected`: { section, path }. `actions(stash)`: the buttons of its row. */
  nodes({ selected, actions }) {
    if (!this.#list.length) return [];
    const title = el('div', 'section-title');
    title.append(el('span', null, 'Stashes'), el('span', 'count', this.#list.length));
    const nodes = [title];
    for (const stash of this.#list) {
      const open = stash.id === this.#open;
      const row = el('div', `stash-row${open ? ' open' : ''}`);
      row.dataset.id = stash.id;
      row.setAttribute('aria-expanded', String(open));
      const chevron = icon('chevron', 'git-icon stash-chevron');
      if (chevron) row.append(chevron);
      const buttons = el('span', 'file-actions');
      buttons.append(...actions(stash));
      row.append(
        el('span', 'file-name', stashName(stash)),
        el('span', 'file-dir', stash.branch ?? ''),
        el('span', 'stash-age', shortAge(stash.time)),
        buttons,
      );
      row.title = `${stashName(stash)}\n${stash.branch ? `Made on ${stash.branch}` : 'Made on no branch'}. Click to see its files`;
      nodes.push(row);
      if (!open) continue;
      for (const { section, file } of this.entries()) {
        const node = fileRow(file, { selected: selected.section === section && selected.path === file.path });
        node.classList.add('in-stash');
        node.dataset.section = section;
        nodes.push(node);
      }
    }
    return nodes;
  }
}
