// Config sync…: what each CLI would get from the user's shared files, and Apply, which writes it. The backend compares,
// writes and says everything (src/sync/); this shows it, the same as `cliws sync` prints.
//
// Paths, lines, names and commands are text from files: textContent only. Claude Code's commands are for the user to
// run. Nothing here runs them or types them into a session (CLAUDE.md).

import { attrs, closeOverlay, openOverlay, trapTab } from './dialogs.js';
import { button, el, errorText, plural } from './parts.js';
import { copyText } from './terminals.js';

let nextId = 0;

/** Show the comparison. Resolves to true when the user wants to edit the shared files, else to false. */
export function configSyncDialog({ api }) {
  return new Promise((resolve) => {
    const base = `config-sync-${++nextId}`;
    let shown = null; // the comparison on screen, { id, comparison }
    let latest = 0; // the last one that was asked for; an older answer is dropped
    let writing = false;
    let closed = false;
    const wereNew = new Set(); // "profile/CLI" whose commands were new in this dialog

    const backdrop = el('div', 'backdrop');
    const dialog = attrs(el('div', 'dialog dialog-sync'), {
      role: 'dialog',
      'aria-modal': 'true',
      'aria-labelledby': `${base}-title`,
      tabindex: '-1',
    });
    const header = el('div', 'dialog-header');
    header.append(attrs(el('h2', 'dialog-title', 'Config sync'), { id: `${base}-title` }));

    const body = el('div', 'dialog-body');
    const about = el(
      'div',
      'field-hint',
      'Puts your shared instructions and MCP servers into the files of each CLI. What you wrote in those files yourself stays.',
    );
    const profileRow = el('div', 'sync-profile');
    const profiles = attrs(el('select', 'folder-select'), { id: `${base}-profile` });
    profileRow.append(attrs(el('label', 'field-label', 'Write to'), { for: profiles.id }), profiles);
    profileRow.hidden = true;
    const outcomeBox = attrs(el('div', 'sync-outcome'), { role: 'status' });
    outcomeBox.hidden = true;
    const errorBox = attrs(el('div', 'dialog-error'), { role: 'alert' });
    errorBox.hidden = true;
    const list = el('div', 'sync-tools');
    body.append(about, profileRow, outcomeBox, errorBox, list);

    const editButton = button('sync-edit', 'Edit shared files', 'Open instructions.md and mcp.toml in Files', () =>
      entry.close(true),
    );
    const closeButton = button('dialog-cancel', 'Close', null, () => entry.close(false));
    const applyButton = button('primary', 'Apply', 'Write these changes, after a backup of each file', () => apply());
    const actions = el('div', 'dialog-actions');
    actions.append(editButton, closeButton, applyButton);
    dialog.append(header, body, actions);
    backdrop.append(dialog);

    const canApply = () => Boolean(shown?.comparison?.canApply);
    const update = () => {
      applyButton.disabled = writing || !canApply();
      for (const node of [editButton, closeButton, profiles]) node.disabled = writing;
      if (writing) dialog.setAttribute('aria-busy', 'true');
      else dialog.removeAttribute('aria-busy');
    };
    const fail = (error) => {
      errorBox.textContent = errorText(error);
      errorBox.hidden = false;
    };

    const show = ({ comparison }) => {
      if (!comparison) {
        list.replaceChildren(el('p', 'sync-quiet', 'There are no shared files yet. Press "Edit shared files" to make them.'));
        return;
      }
      // With a profile it knows of no others: those from before stay.
      if (!profiles.value) {
        profiles.replaceChildren(
          attrs(el('option', '', "The CLIs' usual folders"), { value: '' }),
          ...comparison.profiles.map((name) => attrs(el('option', '', `Profile ${name}`), { value: name })),
        );
        profileRow.hidden = comparison.profiles.length === 0;
      }
      list.replaceChildren(
        ...comparison.tools.map((tool) => {
          const key = `${profiles.value}/${tool.name}`;
          if (tool.commands.lines.length) wereNew.add(key);
          return toolSection(tool, comparison.shell, wereNew.has(key));
        }),
      );
    };

    /** Compare, and show it. Resolves to false when it couldn't be done. */
    const compare = async () => {
      const mine = ++latest;
      shown = null;
      list.replaceChildren(el('p', 'sync-quiet', 'Comparing…'));
      update();
      try {
        const answer = await api.syncCompare(profiles.value || null);
        if (closed || mine !== latest) return true;
        shown = answer;
        show(answer);
      } catch (error) {
        if (closed || mine !== latest) return true;
        list.replaceChildren();
        fail(error);
        return false;
      } finally {
        if (!closed && mine === latest) update();
      }
      return true;
    };
    const compareAnew = () => {
      outcomeBox.hidden = true;
      errorBox.hidden = true;
      return compare();
    };

    const apply = async () => {
      if (writing || !canApply()) return;
      const { id } = shown;
      writing = true;
      outcomeBox.hidden = true;
      errorBox.hidden = true;
      update();
      let outcome = null;
      let failure = null;
      try {
        outcome = await api.syncApply(id);
      } catch (error) {
        failure = error;
      }
      // What was written stays on screen, also when this fails.
      const compared = await compare();
      if (outcome) paintOutcome(outcomeBox, outcome, canApply());
      else if (compared) fail(failure);
      writing = false;
      update();
      dialog.focus(); // not Apply: a held Enter would write what nobody has looked at yet
      body.scrollTop = 0;
    };

    profiles.addEventListener('change', compareAnew);
    backdrop.addEventListener('mousedown', (event) => {
      if (event.target === backdrop) event.preventDefault();
    });

    const entry = {
      kind: 'dialog',
      el: backdrop,
      panel: dialog,
      done: (value) => {
        closed = true;
        resolve(value);
      },
      close: (value) => closeOverlay(entry, value),
      onKey(event) {
        if (event.key === 'Escape') {
          if (!writing) entry.close(false);
        } else if (event.key === 'Tab') trapTab(event, dialog);
        else return; // Enter and Space press the button that has the focus
        event.preventDefault();
        event.stopPropagation();
      },
    };
    openOverlay(entry);
    dialog.focus();
    compareAnew();
  });
}

function paintOutcome(node, { written, left, backup }, more) {
  const what = written.length ? `Written: ${plural(written.length, 'file')}.` : 'No file was changed.';
  node.replaceChildren(el('p', '', what));
  if (backup) node.append(el('p', '', `Backup: ${backup}`));
  for (const line of left) node.append(el('p', 'sync-warn', sentence(line)));
  if (left.length && more) node.append(el('p', '', 'Below is how it is now. Press Apply again to write that.'));
  node.hidden = false;
}

/** Everything about one CLI: its files with their lines, its commands, and what else there is to say. */
function toolSection({ name, skipped, files, commands, allCommands, notes, left }, shell, wereNew) {
  const section = el('section', 'sync-tool');
  section.append(el('h3', 'sync-name', name));
  if (skipped) {
    section.append(el('p', 'sync-quiet', "Skipped, it isn't installed."));
    return section;
  }
  for (const file of files) {
    const path = el('div', 'sync-path', file.path);
    if (file.isNew) path.append(el('span', 'sync-new', 'new'));
    const lines = el('div', 'sync-lines');
    for (const [sign, text] of file.lines) {
      lines.append(el('div', sign === '+' ? 'sync-added' : 'sync-removed', `${sign} ${text}`));
    }
    section.append(path, lines);
  }
  if (commands.lines.length) section.append(...commandParts(commands, shell));
  for (const line of left) section.append(el('p', 'sync-warn', sentence(line)));
  for (const note of notes) section.append(el('p', 'sync-note', sentence(note)));
  if (!files.length && !commands.lines.length && !left.length) {
    section.append(el('p', 'sync-quiet', notes.length ? 'Everything else is up to date.' : 'Up to date.'));
  }
  if (!commands.lines.length && allCommands.lines.length) {
    const before = attrs(el('details', 'sync-before'), { open: wereNew });
    before.append(el('summary', '', 'Commands for its MCP servers that you have seen'), ...commandParts(allCommands, shell));
    section.append(before);
  }
  return section;
}

/** Lines to run, with Copy, and what they do besides. */
function commandParts({ lines, notes }, shell) {
  const top = el('div', 'sync-commands-top');
  const copy = button('sync-copy', 'Copy', 'Copy these commands', async () => {
    copy.textContent = (await copyText(lines.join('\n'))) ? 'Copied' : "Couldn't copy";
  });
  top.append(
    el('p', '', `Its MCP servers are in a file that config sync never opens. To change them, run this yourself in ${shell}:`),
    copy,
  );
  const text = el('div', 'sync-lines sync-commands');
  for (const line of lines) text.append(el('div', '', line));
  return [top, text, ...notes.map((note) => el('p', 'sync-note', sentence(note)))];
}

/** The backend's notes are written to follow a name and a colon. */
const sentence = (text) => `${text.slice(0, 1).toUpperCase()}${text.slice(1)}${/[.!?]$/.test(text) ? '' : '.'}`;
