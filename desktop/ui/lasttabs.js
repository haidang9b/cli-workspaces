// The tabs of last time: the window remembers its open tabs, and offers them on the start screen
// when it opens again. Nothing is opened or started before the user clicks. What can come back of
// a tab, and what can't, is decided in src/tabs.rs.
// Also the tabs closed in this window, to bring back the last one with a key. Those are only in memory.

import { askFocus } from './focus.js';
import { button, el, plural } from './reviewparts.js';

const PROBLEM_MS = 20000; // how long the message about what couldn't come back stays
const CLOSED_MAX = 10; // how many closed tabs can be brought back

/**
 * `root`: the element for the offer. `host`:
 * - `tabs()`: the open tabs as they're remembered: { dir, workspace, name, layout, panes: [{ launch, name }], front }
 * - `describe(tab)`: about a remembered one: { place: its workspace or directory, ran: 'api: claude + shell', symbol, hex }
 * - `open(tabs, mayFocus, place)`: opens what came back from api.returningTabs, at the end or in `place` (see
 *   `closing`); resolves to how many panes couldn't start
 * - `message(text, tone, ms)`
 */
export function createLastTabs({ root, api, host }) {
  /** Remembered tabs that were neither reopened nor forgotten. */
  let offer = [];
  /** What state.json has of ours, as JSON; null when that isn't known. */
  let saved = null;
  let loaded = false;
  /** While tabs are being saved: when that's done. */
  let saving = null;
  /** Tabs closed in this window, the last one at the end: { tab, place }. */
  let closed = [];
  /** Done when the closed tab asked for last is back. */
  let turn = Promise.resolve();

  /** What the next start should offer: the open tabs, or without any, what is still on offer now. */
  function wanted() {
    const open = host.tabs();
    return open.length ? open : offer;
  }

  async function save() {
    await null; // several changes in one go are one save
    // One at a time, so an older list never lands on a newer one. A change made meanwhile gets another round.
    for (let tabs = wanted(); JSON.stringify(tabs) !== saved; tabs = wanted()) {
      try {
        await api.rememberTabs(tabs);
        saved = JSON.stringify(tabs);
      } catch (err) {
        console.warn('remember tabs', err); // tried again with the next change
        break;
      }
    }
    saving = null;
  }

  /** The open tabs may have changed. Resolves when they are remembered. */
  function changed() {
    if (!loaded) return Promise.resolve();
    saving ??= save();
    return saving;
  }

  /** Before the window quits: its tabs are the ones to offer, even if another window saved its own since. */
  function quitting() {
    if (host.tabs().length) saved = null;
    return changed();
  }

  async function load() {
    try {
      offer = await api.rememberedTabs();
      saved = JSON.stringify(offer);
    } catch (err) {
      console.warn('remembered tabs', err);
    }
    loaded = true;
    show();
  }

  function row(tab) {
    const { ran, symbol, hex } = host.describe(tab);
    const node = el('li', 'last-tab');
    node.title = `${ran}\n${tab.dir}`;
    if (hex) node.style.setProperty('--ws-color', hex);
    node.append(
      el('span', 'last-tab-icon', symbol ?? ''),
      el('span', 'last-tab-name', tab.name || ran),
      el('span', 'last-tab-dir', tab.dir),
    );
    return node;
  }

  function show() {
    root.hidden = offer.length === 0;
    if (!offer.length) {
      root.replaceChildren();
      return;
    }
    const list = el('ul', 'last-tabs-list');
    list.append(...offer.map(row));
    const actions = el('div', 'last-tabs-actions');
    actions.append(
      button('primary', `Reopen ${plural(offer.length, 'tab')}`, 'Shells start again. Where a CLI ran, you choose what to run', reopen),
      button('', offer.length === 1 ? 'Forget it' : 'Forget them', "Don't offer this again", forget),
    );
    root.replaceChildren(el('h2', 'last-tabs-title', 'Open last time'), list, actions);
  }

  function forget() {
    offer = [];
    show();
    changed();
  }

  async function reopen() {
    const mayFocus = askFocus();
    for (const one of root.querySelectorAll('button')) one.disabled = true;
    try {
      const back = await api.returningTabs(offer);
      offer = back.missing; // a directory may be back later, as with a drive that isn't connected
      show();
      await openReturned(back, mayFocus);
    } catch (err) {
      host.message(`Couldn't reopen the tabs: ${err?.message ?? err}`, 'bad');
      show(); // its buttons work again
    }
  }

  /** Opens what came back, and says what didn't. */
  async function openReturned({ tabs, missing }, mayFocus, place) {
    const failed = host.open(tabs, mayFocus, place);
    const problems = [...missingText(missing), ...goneText(tabs)];
    if (problems.length) host.message(problems.join(' '), 'warn', PROBLEM_MS);
    const count = await failed;
    if (count) host.message(`${plural(count, 'pane')} couldn't start. ${count === 1 ? 'It says' : 'They say'} why.`, 'warn');
  }

  /**
   * The user closes `tab`, given as it's remembered. `place`: { id, left }: which tab it is, and which ones are
   * left of it, the nearest first. It has the same id when it's back, for the `place` of others.
   */
  function closing(tab, place) {
    closed = [...closed, { tab, place }].slice(-CLOSED_MAX);
  }

  /** Brings back the tab closed last, in its place. One at a time: the key can be pressed faster than they open. */
  function reopenClosed() {
    const mayFocus = askFocus();
    turn = turn.then(() => bringBack(mayFocus));
    return turn;
  }

  async function bringBack(mayFocus) {
    const last = closed.pop();
    if (!last) {
      host.message('No closed tab to bring back.', 'info');
      return;
    }
    try {
      const back = await api.returningTabs([last.tab]);
      // Its directory may be back later. Until then the tabs closed before it aren't stuck behind it.
      if (back.missing.length) closed.unshift(last);
      // Not waiting for its shells: the next one can come meanwhile.
      openReturned(back, mayFocus, last.place).catch(cantOpen);
    } catch (err) {
      closed.push(last);
      cantOpen(err);
    }
  }

  function cantOpen(err) {
    host.message(`Couldn't bring back the tab: ${err?.message ?? err}`, 'bad');
  }

  function missingText(missing) {
    if (!missing.length) return [];
    const which = missing.map((tab) => tab.dir).join(', ');
    return missing.length === 1
      ? [`A tab wasn't reopened, because its folder doesn't exist anymore: ${which}.`]
      : [`${missing.length} tabs weren't reopened, because their folders don't exist anymore: ${which}.`];
  }

  function goneText(tabs) {
    return tabs.flatMap((tab) =>
      tab.panes
        .filter((pane) => pane.gone)
        .map((pane) => `The profile ${pane.gone} is gone: choose what to run in ${tab.name || host.describe(tab).place}.`),
    );
  }

  return { load, changed, quitting, closing, reopenClosed };
}
