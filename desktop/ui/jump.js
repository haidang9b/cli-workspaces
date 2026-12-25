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

import { errorText } from './dialogs.js';
import { markedSpan, matchesWords, searchWords } from './matching.js';
import { pickDialog } from './prompts.js';
import { el } from './reviewparts.js';

const WAITING = 'Waiting for you';
const FIND_DELAY = 150; // ms after the last key, for files
const FILES = 50; // files listed at most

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

/** The list's row for a place that `words` found. */
function rowOf(place, words) {
  return {
    id: place.id,
    heading: place.heading,
    label: place.name,
    icon: place.icon,
    here: place.here,
    tip: [place.name, ...place.about.map((part) => part.dir ?? part)].join('\n'),
    draw: () => draw(place, words),
    value: place,
  };
}

/**
 * Finds the files for what is typed, one search at a time: in a huge directory, one takes seconds.
 * `find(text)` asks for { files, more }. `changed()`: `answerTo` has another answer now.
 */
function createFileSearch({ find, changed }) {
  const nothing = { files: [], more: false };
  let asked = '';
  let answer = nothing; // to `asked`; null while it isn't here
  let running = false;
  let timer = 0;

  async function search() {
    if (running || answer) return;
    const text = asked;
    running = true;
    const found = await find(text).catch((err) => ({ ...nothing, error: errorText(err) }));
    running = false;
    if (text !== asked) {
      search();
      return;
    }
    answer = found;
    changed();
  }

  return {
    /** The files for `text`, or null while they're looked for. An older answer is never given. */
    answerTo(text) {
      if (text !== asked) {
        asked = text;
        answer = text ? null : nothing;
        clearTimeout(timer);
        timer = setTimeout(search, FIND_DELAY);
      }
      return answer;
    },
  };
}

/**
 * `host`: what app.js provides:
 *   tabs()          the open tabs: [{ id, name, workspace, dir, programs, symbol, hex, waiting, active, lastUsed }]
 *                   workspace: its name, or the directory's; programs: what each pane is called and says it's doing;
 *                   lastUsed: higher is later
 *   workspaces()    [{ name, dir, folder, symbol, hex }], the most recently used first
 *   recentDirs()    overview.recentDirs, the newest first
 *   hasTab(id)      whether it's still open
 *   showTab(id)     go to it
 *   openWorkspace(name), openRecent(dir)   show the menu of what to run there
 *   findFiles(dir, text)   the search of the Files view: a promise of { files: [path], more }, the best match first
 *   openFile(dir, path)    open one of them in Files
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

  function filePlace(dir, path) {
    const name = path.split('/').pop();
    return {
      id: `file ${path}`,
      heading: 'Files',
      name,
      about: path === name ? [] : [path.slice(0, -name.length - 1)],
      icon: 'file',
      go: () => host.openFile(dir, path),
    };
  }

  /** The rows of the files that were found: the backend matched their whole path already. */
  function fileRows(dir, answer, words) {
    if (!answer) return [{ note: 'Looking for files…' }];
    if (answer.error) return [{ note: `The files can't be searched: ${answer.error}` }];
    const parts = words.flatMap((word) => word.split('/')).filter(Boolean); // each is marked where it is
    const rows = answer.files.slice(0, FILES).map((path) => rowOf(filePlace(dir, path), parts));
    if (answer.more || answer.files.length > FILES) rows.push({ note: 'There are more files. Type a little more to narrow it down.' });
    return rows;
  }

  async function open() {
    // As it is now: a list that changes its order while someone picks from it can't be used.
    const all = places();
    const tab = host.tabs().find(({ active }) => active); // the one whose files are found
    const files = createFileSearch({ find: (text) => host.findFiles(tab.dir, text), changed: () => redraw?.() });
    const picked = await pickDialog({
      title: 'Go to',
      placeholder: `Type a part of a tab, workspace${tab ? ', folder or file' : ' or folder'}`,
      find(text) {
        const words = searchWords(text);
        const rows = all.filter((place) => !place.gone?.() && matches(place, words)).map((place) => rowOf(place, words));
        if (!tab || !host.hasTab(tab.id)) return rows;
        const path = text.trim().replaceAll('\\', '/');
        return [...rows, ...fileRows(tab.dir, files.answerTo(path), searchWords(path))];
      },
      opened: (again) => (redraw = again),
    });
    redraw = null;
    files.answerTo(''); // no more searches
    if (picked) await picked.value.go();
    else host.dismissed();
  }

  return { open, refresh: () => redraw?.() };
}
