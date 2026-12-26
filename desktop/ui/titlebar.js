// The window's own title bar (the native one is turned off in tauri.conf.json),
// styled like VS Code's: icon, name and the sidebar toggle on the left, where you are in
// the middle (a button that opens the jump box; app.js), and minimize / maximize / close on the right.
// Dragging the empty parts moves the window and double-clicking maximizes it
// (Tauri's data-tauri-drag-region). Close goes through the normal close
// request, so CLI Workspaces still asks before ending running sessions.

import { setTip } from './tooltip.js';

const appWindow = window.__TAURI__.window.getCurrentWindow();

const $ = (id) => document.getElementById(id);

let shownTitle = null;

/** Wire the buttons. `onToggleSidebar` is app.js's sidebar toggle. */
export function initTitlebar({ onToggleSidebar }) {
  const press = (id, action) => {
    const button = $(id);
    // Keep focus where it was (usually a terminal) when a title bar button is clicked.
    button.addEventListener('mousedown', (event) => event.preventDefault());
    button.addEventListener('click', () => {
      Promise.resolve(action()).catch((err) => console.error(`title bar: ${id}`, err));
    });
  };
  press('win-min', () => appWindow.minimize());
  press('win-max', () => appWindow.toggleMaximize());
  press('win-close', () => appWindow.close());
  press('toggle-sidebar', () => onToggleSidebar());

  const syncMaximized = async () => {
    const maximized = await appWindow.isMaximized();
    document.body.classList.toggle('maximized', maximized);
    const label = maximized ? 'Restore' : 'Maximize';
    $('win-max').title = label;
    $('win-max').setAttribute('aria-label', label);
  };
  appWindow.onResized(() => {
    syncMaximized().catch(() => {});
  });
  syncMaximized().catch(() => {});

  // Dim the title bar while another window is active, like native ones.
  const syncFocus = () => document.body.classList.toggle('window-inactive', !document.hasFocus());
  window.addEventListener('focus', syncFocus);
  window.addEventListener('blur', syncFocus);
  syncFocus();
}

// The native window title (taskbar, Alt+Tab) is set at most this often: programs
// such as Claude Code animate their titles, and each change is a call to the backend.
const NATIVE_TITLE_MS = 500;
let nativeTitle = null;
let nativeTimer = 0;
let nativeAt = 0;

const NOWHERE = 'Go to a tab, workspace or file';

/**
 * Say what the user is looking at: `text`, such as "api: claude — D:\code\api", as the window title (taskbar,
 * Alt+Tab), and `place`, such as "api — D:\code\api", in the title bar. Both '' without a tab.
 */
export function setContextTitle(text, place) {
  const shown = place || NOWHERE;
  if ($('titlebar-title').textContent !== shown) $('titlebar-title').textContent = shown;
  setTip($('command-center'), [text, 'Go to a tab, workspace or file, or run an action (Ctrl+Shift+P)'].filter(Boolean).join('\n'));
  if (text === shownTitle) return;
  shownTitle = text;
  if (nativeTimer) return; // the pending update will pick up the latest text
  const wait = Math.max(0, nativeAt + NATIVE_TITLE_MS - Date.now());
  nativeTimer = setTimeout(syncNativeTitle, wait);
}

function syncNativeTitle() {
  nativeTimer = 0;
  nativeAt = Date.now();
  const title = shownTitle ? `${shownTitle} — CLI Workspaces` : 'CLI Workspaces';
  if (title === nativeTitle) return;
  nativeTitle = title;
  appWindow.setTitle(title).catch(() => {});
}
