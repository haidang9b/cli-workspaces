// Dark or light: which theme the window is drawn in. The colors themselves are in theme.css.
//
// What the user chose is 'dark', 'light' or 'system' (as Windows is set). Only this window needs to know, so it's
// remembered here and not in config.toml. index.html loads this before anything is drawn, so nothing flashes.

const KEY = 'cliws.theme';
const CHOICES = ['dark', 'light', 'system'];
const light = matchMedia('(prefers-color-scheme: light)');
const listeners = new Set();
let choice = saved();
let shown = null;

function saved() {
  try {
    const value = localStorage.getItem(KEY);
    return CHOICES.includes(value) ? value : 'dark';
  } catch {
    return 'dark';
  }
}

function apply() {
  const next = choice === 'system' ? (light.matches ? 'light' : 'dark') : choice;
  if (next === shown) return;
  shown = next;
  document.documentElement.dataset.theme = next;
  for (const changed of listeners) changed(next);
}

/** What the user chose: 'dark', 'light' or 'system'. */
export const themeChoice = () => choice;

/** What is on screen: 'dark' or 'light'. */
export const theme = () => shown;

/** Draw the window in another theme. It's kept for the next start with `remember`. */
export function setTheme(next, { remember = false } = {}) {
  choice = CHOICES.includes(next) ? next : 'dark';
  if (remember) {
    try {
      localStorage.setItem(KEY, choice);
    } catch {
      // Not remembered, then.
    }
  }
  apply();
}

/** `changed(theme)` is called whenever the window is drawn in the other one: what has colors of its own follows. */
export function onTheme(changed) {
  listeners.add(changed);
}

light.addEventListener('change', apply);
apply();
