// Resume…: pick one of the conversations the CLIs saved. The backend reads their files, filters them and starts the
// CLI's own resume; this only says which one was picked: its CLI, what it's marked with ("claude:work") and its id.
//
// Titles and prompts are untrusted text (pickDialog and confirmDialog use textContent). They are on screen only: never
// in localStorage, a tab's name or anything else that is saved.

import { confirmDialog } from './dialogs.js';
import { choiceDialog, pickDialog } from './prompts.js';

/**
 * Let the user pick a saved session of the directory `dir` (`name` on screen), or of any other. `only`: a CLI,
 * { id, name }, to start with just its own. Nothing is chosen for them, and nothing is started. Resolves to null, or to
 * { launch, dir }: the launch that resumes it, for `startPane` or `openTab` in tabs.js, and the directory it runs in.
 * Rejects with what is missing.
 */
export async function pickSavedSession({ api, dir, name, only = null }) {
  const read = api.readSavedSessions();
  const picked = await pickDialog({
    title: only ? `Resume a saved session of ${only.name}` : 'Resume a saved session',
    placeholder: 'A word of the title, the first prompt or the path',
    toggle: only
      ? `Every CLI and every folder on disk, not only ${only.name} in ${name}`
      : `Every folder on disk, not only ${name}`,
    async search(text, everywhere) {
      await read;
      const { items, more } = await (everywhere ? api.savedSessions(text) : api.savedSessions(text, dir, only?.id));
      const where = everywhere ? '' : `${only ? ` of ${only.name}` : ''} in ${name}`;
      return {
        items: items.map((one) => ({
          label: one.title,
          detail: one.used,
          under: [one.label, one.dir].filter(Boolean).join(' · '),
          value: one,
        })),
        more,
        none: text ? `No saved session${where} has those words.` : `No saved sessions${where}.`,
      };
    },
  });
  if (!picked) return null;
  const { tool, label, id, title } = picked.value;
  // As it is now: the list may have been open for a while.
  let now;
  try {
    now = await api.checkSavedSession(tool, label, id);
  } catch (err) {
    const why = err instanceof Error ? err.message : String(err);
    if (!why.includes('\n')) throw err;
    // More than the status bar can hold: the commands to choose from when several profiles share it.
    await choiceDialog({ title: 'Resume', message: why });
    return null;
  }
  if (now.mayBeRunning) {
    const sure = await confirmDialog({
      title: 'Resume',
      message:
        `"${title}" changed less than a minute ago, so it may still be running somewhere. ` +
        'Two at once would write to the same file. Resume it anyway?',
      confirmLabel: 'Resume anyway',
      danger: true,
    });
    if (!sure) return null;
  }
  return { launch: { ...now.launch, resume: id }, dir: now.dir };
}
