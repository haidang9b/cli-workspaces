// Config sync…: what each CLI would get from the user's shared files, and Apply, which writes it. The backend compares,
// writes and says everything (src/sync/); this shows it, the same as `cliws sync` prints.
//
// Paths, lines, names and commands are text from files: textContent only. Claude Code's commands are for the user to
// run. Nothing here runs them or types them into a session (CLAUDE.md).

import { attrs, closeOverlay, errorText, make, openOverlay, trapTab } from './dialogs.js';
import { button, plural } from './reviewparts.js';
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

    const backdrop = make('div', 'backdrop');
    const dialog = attrs(make('div', 'dialog dialog-sync'), {
      role: 'dialog',
      'aria-modal': 'true',
      'aria-labelledby': `${base}-title`,
      tabindex: '-1',
    });
    const header = make('div', 'dialog-header');
    header.append(attrs(make('h2', 'dialog-title', 'Config sync'), { id: `${base}-title` }));

    const body = make('div', 'dialog-body');
    const about = make(
      'div',
      'field-hint',
      'Puts your shared instructions and MCP servers into the files of each CLI. What you wrote in those files yourself stays.',
    );
    const profileRow = make('div', 'sync-profile');
    const profiles = attrs(make('select', 'folder-select'), { id: `${base}-profile` });
    profileRow.append(attrs(make('label', 'field-label', 'Write to'), { for: profiles.id }), profiles);
    profileRow.hidden = true;
    const outcomeBox = attrs(make('div', 'sync-outcome'), { role: 'status' });
    outcomeBox.hidden = true;
    const errorBox = attrs(make('div', 'dialog-error'), { role: 'alert' });
    errorBox.hidden = true;
    const list = make('div', 'sync-tools');
    body.append(about, profileRow, outcomeBox, errorBox, list);

    const editButton = button('sync-edit', 'Edit shared files', 'Open instructions.md and mcp.toml in Files', () =>
      entry.close(true),
    );
    const closeButton = button('dialog-cancel', 'Close', null, () => entry.close(false));
    const applyButton = button('primary', 'Apply', 'Write these changes, after a backup of each file', () => apply());
    const actions = make('div', 'dialog-actions');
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
        list.replaceChildren(make('p', 'sync-quiet', 'There are no shared files yet. Press "Edit shared files" to make them.'));
        return;
      }
      // With a profile it knows of no others: those from before stay.
      if (!profiles.value) {
        profiles.replaceChildren(
          attrs(make('option', '', "The CLIs' usual folders"), { value: '' }),
          ...comparison.profiles.map((name) => attrs(make('option', '', `Profile ${name}`), { value: name })),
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
      list.replaceChildren(make('p', 'sync-quiet', 'Comparing…'));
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
  node.replaceChildren(make('p', '', what));
  if (backup) node.append(make('p', '', `Backup: ${backup}`));
  for (const line of left) node.append(make('p', 'sync-warn', sentence(line)));
  if (left.length && more) node.append(make('p', '', 'Below is how it is now. Press Apply again to write that.'));
  node.hidden = false;
}

/** Everything about one CLI: its files with their lines, its commands, and what else there is to say. */
function toolSection({ name, skipped, files, commands, allCommands, notes, left }, shell, wereNew) {
  const section = make('section', 'sync-tool');
  section.append(make('h3', 'sync-name', name));
  if (skipped) {
    section.append(make('p', 'sync-quiet', "Skipped, it isn't installed."));
    return section;
  }
  for (const file of files) {
    const path = make('div', 'sync-path', file.path);
    if (file.isNew) path.append(make('span', 'sync-new', 'new'));
    const lines = make('div', 'sync-lines');
    for (const [sign, text] of file.lines) {
      lines.append(make('div', sign === '+' ? 'sync-added' : 'sync-removed', `${sign} ${text}`));
    }
    section.append(path, lines);
  }
  if (commands.lines.length) section.append(...commandParts(commands, shell));
  for (const line of left) section.append(make('p', 'sync-warn', sentence(line)));
  for (const note of notes) section.append(make('p', 'sync-note', sentence(note)));
  if (!files.length && !commands.lines.length && !left.length) {
    section.append(make('p', 'sync-quiet', notes.length ? 'Everything else is up to date.' : 'Up to date.'));
  }
  if (!commands.lines.length && allCommands.lines.length) {
    const before = attrs(make('details', 'sync-before'), { open: wereNew });
    before.append(make('summary', '', 'Commands for its MCP servers that you have seen'), ...commandParts(allCommands, shell));
    section.append(before);
  }
  return section;
}

/** Lines to run, with Copy, and what they do besides. */
function commandParts({ lines, notes }, shell) {
  const top = make('div', 'sync-commands-top');
  const copy = button('sync-copy', 'Copy', 'Copy these commands', async () => {
    copy.textContent = (await copyText(lines.join('\n'))) ? 'Copied' : "Couldn't copy";
  });
  top.append(
    make('p', '', `Its MCP servers are in a file that config sync never opens. To change them, run this yourself in ${shell}:`),
    copy,
  );
  const text = make('div', 'sync-lines sync-commands');
  for (const line of lines) text.append(make('div', '', line));
  return [top, text, ...notes.map((note) => make('p', 'sync-note', sentence(note)))];
}

/** The backend's notes are written to follow a name and a colon. */
const sentence = (text) => `${text.slice(0, 1).toUpperCase()}${text.slice(1)}${/[.!?]$/.test(text) ? '' : '.'}`;
