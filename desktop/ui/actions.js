// Everything the window can do from the keyboard, in one list: the shortcuts themselves (app.js looks a pressed key
// up here), the actions in the jump box, the start screen and the list of keys all come from it, so they can't
// disagree. What an action does is in app.js, under its id.
//
// "Action" and not "command": a command is a line the user saved in a workspace. No action writes to a session.

import { el } from './reviewparts.js';

/**
 * { id, group, name, keys, icon, needs, hidden }
 *   needs: 'tab'   only offered while a tab is open
 *   hidden         not offered in the jump box: it only makes sense as a key
 */
export const ACTIONS = [
  { id: 'new-session', group: 'Sessions', name: 'New session…', keys: 'Ctrl+Shift+T', icon: 'terminal' },
  { id: 'resume', group: 'Sessions', name: 'Resume a saved session…', icon: 'history' },
  { id: 'next-waiting', group: 'Sessions', name: 'Go to the next session that is waiting', keys: 'Ctrl+Shift+A', icon: 'bell' },
  { id: 'layout', group: 'Sessions', name: 'Split this tab…', keys: 'Ctrl+Shift+L', icon: 'layout', needs: 'tab' },
  { id: 'rename-tab', group: 'Sessions', name: 'Rename this tab…', keys: 'Ctrl+Shift+R', icon: 'pencil', needs: 'tab' },
  { id: 'close-tab', group: 'Sessions', name: 'Close this tab', keys: 'Ctrl+Shift+W', icon: 'close', needs: 'tab' },
  { id: 'reopen-tab', group: 'Sessions', name: 'Bring back the tab closed last', keys: 'Ctrl+Shift+Z', icon: 'undo' },
  { id: 'jump', group: 'Find your way', name: 'Go to a tab, workspace or file, or run an action', keys: 'Ctrl+Shift+P', hidden: true },
  { id: 'find', group: 'Find your way', name: 'Find in the output, or search the workspaces', keys: 'Ctrl+Shift+F', icon: 'search' },
  { id: 'new-workspace', group: 'Workspaces', name: 'New workspace…', keys: 'Ctrl+Shift+N', icon: 'plus' },
  { id: 'open-folder', group: 'Workspaces', name: 'Open a folder…', keys: 'Ctrl+Shift+O', icon: 'folderOpen' },
  { id: 'new-folder', group: 'Workspaces', name: 'New folder for workspaces…', icon: 'folderPlus' },
  { id: 'files', group: 'Window', name: 'Show or hide Files', keys: 'Ctrl+Shift+E', icon: 'files' },
  { id: 'review', group: 'Window', name: 'Show or hide the review panel', keys: 'Ctrl+Shift+G', icon: 'review' },
  { id: 'sidebar', group: 'Window', name: 'Show or hide the workspaces', keys: 'Ctrl+Shift+B', icon: 'sidebar' },
  { id: 'theme', group: 'Window', name: 'Switch between the dark and the light theme', icon: 'theme' },
  { id: 'bigger', group: 'Window', name: 'Bigger text', keys: 'Ctrl+=', icon: 'plus' },
  { id: 'smaller', group: 'Window', name: 'Smaller text', keys: 'Ctrl+-', icon: 'minus' },
  { id: 'normal-size', group: 'Window', name: 'Normal text size', keys: 'Ctrl+0', icon: 'refresh' },
  { id: 'settings', group: 'Window', name: 'Settings…', keys: 'Ctrl+,', icon: 'settings' },
  { id: 'config-sync', group: 'Window', name: 'Config sync: shared instructions and MCP servers…', icon: 'refresh' },
  { id: 'shortcuts', group: 'Window', name: 'Keyboard shortcuts', keys: 'Ctrl+Shift+/', icon: 'keyboard' },
];

/** Keys that aren't an action of their own, for the list of keys. */
export const MORE_KEYS = [
  { group: 'Sessions', name: 'Next or previous tab', keys: ['Ctrl+Tab', 'Ctrl+Shift+Tab'] },
  { group: 'Sessions', name: 'Go to tab 1 to 9', keys: ['Ctrl+1', 'Ctrl+9'], between: 'to' },
  { group: 'Sessions', name: 'Move between the panes of a split tab', keys: ['Alt+←', 'Alt+→', 'Alt+↑', 'Alt+↓'] },
  { group: 'In a terminal', name: 'Copy the selection', keys: ['Ctrl+C', 'Ctrl+Shift+C'] },
  { group: 'In a terminal', name: 'Paste', keys: ['Ctrl+V', 'Ctrl+Shift+V'] },
  { group: 'In a terminal', name: 'Open a path or a web address in the output', keys: ['Ctrl+Click'] },
  { group: 'In the list of workspaces', name: 'Open', keys: ['Enter'] },
  { group: 'In the list of workspaces', name: 'Edit', keys: ['F2'] },
  { group: 'In the list of workspaces', name: 'Remove', keys: ['Del'] },
  { group: 'In the list of workspaces', name: 'Open or close a folder', keys: ['→', '←'] },
];

export const action = (id) => ACTIONS.find((one) => one.id === id);

/** The action behind a key, such as 'Ctrl+Shift+T', or undefined. */
export const actionFor = (keys) => ACTIONS.find((one) => one.keys === keys);

/** 'Ctrl+Shift+T' as key caps. */
export function keyCaps(keys) {
  const caps = el('span', 'keys');
  caps.append(...keys.split('+').map((key) => el('kbd', null, key)));
  return caps;
}
