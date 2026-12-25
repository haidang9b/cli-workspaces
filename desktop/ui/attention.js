// What the window's taskbar button says about sessions that are waiting: how many tabs, and a flash
// when another session starts to. Only numbers go out, never a title or a line of a session.
// And which waiting session is the next one to go to.

/**
 * `show(tabs, flash)` tells the taskbar; it is called only when there is something new to say.
 * `flashes()`: whether the user wants it to flash. The number shows either way.
 */
export function createAttention({ show, flashes }) {
  /** Sessions that were waiting at the last update. */
  let waiting = new Set();
  /** Sessions that flashed, until the user has seen them. */
  const flashed = new Set();
  /** The number on the taskbar button. Not known at first: the page may have been loaded again. */
  let shown = null;

  return {
    /**
     * `tabs`: how many tabs are waiting. `sessions`: what each one does, a Map of session -> 'waiting', 'busy', …
     * `away`: whether the user is in another program. While they are here, the dots on the tabs are enough.
     */
    update({ tabs, sessions, away }) {
      // Printing more isn't being seen: only 'busy' and 'waiting' keep a session in there.
      for (const session of flashed) {
        if (!['busy', 'waiting'].includes(sessions.get(session))) flashed.delete(session);
      }
      const now = [...sessions.keys()].filter((session) => sessions.get(session) === 'waiting');
      const news = away ? now.filter((session) => !waiting.has(session) && !flashed.has(session)) : [];
      for (const session of news) flashed.add(session);
      waiting = new Set(now);

      const flash = news.length > 0 && flashes();
      if (tabs === shown && !flash) return;
      shown = tabs;
      show(tabs, flash);
    },
  };
}

/**
 * The next waiting pane as { tab, pane }, or null. It goes round the tabs from the one after `front`; `front`
 * itself comes last. `tabs`: for each tab, what each of its panes does ('waiting', 'busy', …).
 */
export function nextWaiting(tabs, front) {
  for (let step = 1; step <= tabs.length; step += 1) {
    const tab = (front + step) % tabs.length;
    const pane = tabs[tab].indexOf('waiting');
    if (pane >= 0) return { tab, pane };
  }
  return null;
}
