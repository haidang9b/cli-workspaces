// The jump box (Ctrl+Shift+P): one list of places to go to, that gets shorter as you type. app.js says what there
// is and goes there; what is listed, in which order, and what matches is decided here.
//
// Tab names, program titles and directories are untrusted text: textContent only. What is typed stays in the box:
// it isn't kept, and never reaches a session.
//
// A place is { id, heading, name, about, symbol, hex, icon, here, gone, go }:
//   heading   the group it's listed in
//   about     what else is known of it, shown behind the name: texts, which are searched too, and { dir }, a
//             directory, of which only the last name is searched (or "d" would find everything on D:)
//   symbol    a workspace's icon, in its color `hex`; or `icon`, one of icons.js
//   here      it's where the user already is
//   gone()    whether it closed since the box opened; without it, a place stays
//   go()      go there

import { markedSpan, matchesWords, searchWords } from './matching.js';
import { pickDialog } from './prompts.js';
import { el } from './reviewparts.js';

const WAITING = 'Waiting for you';

/** "D:\code\api" -> ["D:\code\", "api"]. */
function splitDir(dir) {
  const cut = dir.replace(/[\\/]+$/, '').search(/[^\\/]*$/);
  return [dir.slice(0, cut), dir.slice(cut)];
}

function matches(place, words) {
  return matchesWords(words, place.name, ...place.about.map((part) => (part.dir ? splitDir(part.dir)[1] : part)));
}

/** What a place's row shows, with what `words` matched marked. */
function draw(place, words) {
  const about = el('span', 'picker-detail jump-about');
  for (const part of place.about) {
    const [above, last] = part.dir ? splitDir(part.dir) : ['', part];
    if (above) about.append(el('span', 'jump-above', above));
    about.append(markedSpan('jump-part', last, words));
  }
  if (place.here) about.append(el('span', 'jump-part', 'current'));
  const nodes = [markedSpan('picker-label', place.name, words), about];
  if (place.icon) return nodes; // the list draws that one
  const symbol = el('span', 'jump-symbol', place.symbol);
  if (place.hex) symbol.style.setProperty('--ws-color', place.hex);
  return [symbol, ...nodes];
}

/**
 * `host`: what app.js provides:
 *   tabs()          the open tabs: [{ id, name, workspace, programs, symbol, hex, waiting, active, lastUsed }]
 *                   workspace: its name, or the directory's; programs: what each pane is called and says it's doing;
 *                   lastUsed: higher is later
 *   workspaces()    [{ name, dir, folder, symbol, hex }], the most recently used first
 *   recentDirs()    overview.recentDirs, the newest first
 *   hasTab(id)      whether it's still open
 *   showTab(id)     go to it
 *   openWorkspace(name), openRecent(dir)   show the menu of what to run there
 *   dismissed()     nothing was picked
 * `refresh()`: a tab closed; call it so that the open box doesn't offer it anymore.
 */
export function createJump({ host }) {
  let redraw = null; // of the box that is open

  function tabPlace(tab) {
    // The name of a tab mostly says these already.
    const about = [...new Set([tab.workspace, ...tab.programs])].filter((text) => text && !tab.name.includes(text));
    return {
      id: `tab ${tab.id}`,
      heading: tab.waiting ? WAITING : 'Tabs',
      name: tab.name,
      about,
      symbol: tab.symbol,
      hex: tab.hex,
      here: tab.active,
      gone: () => !host.hasTab(tab.id),
      go: () => host.showTab(tab.id),
    };
  }

  /** Everything there is to go to, in the order it's listed. */
  function places() {
    const tabs = host
      .tabs()
      .sort((a, b) => b.lastUsed - a.lastUsed)
      .map(tabPlace);
    return [
      ...tabs.filter((place) => place.heading === WAITING),
      ...tabs.filter((place) => place.heading !== WAITING),
      ...host.workspaces().map(({ name, dir, folder, symbol, hex }) => ({
        id: `workspace ${name}`,
        heading: 'Workspaces',
        name,
        about: [...(folder ? [folder] : []), { dir }],
        symbol,
        hex,
        go: () => host.openWorkspace(name),
      })),
      ...host.recentDirs().map(({ name, dir }) => ({
        id: `directory ${dir}`,
        heading: 'Recent folders',
        name,
        about: [{ dir }],
        icon: 'folder',
        go: () => host.openRecent(dir),
      })),
    ];
  }

  async function open() {
    // As it is now: a list that changes its order while someone picks from it can't be used.
    const all = places();
    const picked = await pickDialog({
      title: 'Go to',
      placeholder: 'Type a part of a tab, workspace or folder',
      find(text) {
        const words = searchWords(text);
        return all
          .filter((place) => !place.gone?.() && matches(place, words))
          .map((place) => ({
            id: place.id,
            heading: place.heading,
            label: place.name,
            icon: place.icon,
            here: place.here,
            tip: [place.name, ...place.about.map((part) => part.dir ?? part)].join('\n'),
            draw: () => draw(place, words),
            value: place,
          }));
      },
      opened: (again) => (redraw = again),
    });
    redraw = null;
    if (picked) await picked.value.go();
    else host.dismissed();
  }

  return { open, refresh: () => redraw?.() };
}
