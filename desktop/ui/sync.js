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
    let shown = null; // the comparison on screen, { id, page }
    let latest = 0; // the last one that was asked for; an older answer is dropped
    let writing = false;
    let closed = false;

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
      'Your shared instructions and MCP servers, written into the files of each CLI. Your own text and servers there stay.',
    );
    const profileRow = make('div', 'sync-profile');
    const profiles = attrs(make('select', 'folder-select'), { id: `${base}-profile` });
    profileRow.append(attrs(make('label', 'field-label', 'Write to'), { for: profiles.id }), profiles);
    profileRow.hidden = true;
    const outcome = attrs(make('div', 'sync-outcome'), { role: 'status' });
    outcome.hidden = true;
    const errorBox = attrs(make('div', 'dialog-error'), { role: 'alert' });
    errorBox.hidden = true;
    const list = make('div', 'sync-tools');
    body.append(about, profileRow, outcome, errorBox, list);

    const editButton = button('sync-edit', 'Edit shared files', 'Open instructions.md and mcp.toml in Files', () =>
      entry.close(true),
    );
    const closeButton = button('dialog-cancel', 'Close', null, () => entry.close(false));
    const applyButton = button('primary', 'Apply', 'Write these changes, after a backup of each file', () => apply());
    const actions = make('div', 'dialog-actions');
    actions.append(editButton, closeButton, applyButton);
    dialog.append(header, body, actions);
    backdrop.append(dialog);

    const update = () => {
      applyButton.disabled = writing || !shown?.page?.canApply;
      for (const node of [editButton, closeButton, profiles]) node.disabled = writing;
      dialog.toggleAttribute('aria-busy', writing);
    };
    const fail = (error) => {
      errorBox.textContent = errorText(error);
      errorBox.hidden = false;
    };

    const show = (comparison) => {
      shown = comparison;
      const { page } = comparison;
      // With a profile it knows of no others: those from before stay.
      if (page && !profiles.value) {
        profiles.replaceChildren(
          attrs(make('option', '', "The CLIs' usual folders"), { value: '' }),
          ...page.profiles.map((name) => attrs(make('option', '', `Profile ${name}`), { value: name })),
        );
        profileRow.hidden = page.profiles.length === 0;
      }
      list.replaceChildren(
        ...(page
          ? page.tools.map((tool) => toolSection(tool, page.shell))
          : [make('p', 'sync-quiet', 'There are no shared files yet. Edit shared files makes them.')]),
      );
    };

    const compare = async () => {
      const mine = ++latest;
      const profile = profiles.value || null;
      shown = null;
      outcome.hidden = true;
      errorBox.hidden = true;
      list.replaceChildren(make('p', 'sync-quiet', 'Comparing…'));
      update();
      try {
        const comparison = await api.syncCompare(profile);
        if (closed || mine !== latest) return;
        show(comparison);
      } catch (error) {
        if (closed || mine !== latest) return;
        list.replaceChildren();
        fail(error);
      }
      update();
    };

    const apply = async () => {
      if (writing || !shown?.page?.canApply) return;
      writing = true;
      outcome.hidden = true;
      errorBox.hidden = true;
      update();
      try {
        const done = await api.syncApply(shown.id);
        show(done.now);
        paintOutcome(outcome, done.outcome);
      } catch (error) {
        // Nothing was written. What is on screen may be out of date now.
        shown = null;
        list.replaceChildren();
        fail(error);
      }
      writing = false;
      update();
      if (applyButton.disabled) dialog.focus();
      body.scrollTop = 0;
    };

    profiles.addEventListener('change', compare);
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
    compare();
  });
}

function paintOutcome(node, { written, left, backup }) {
  node.replaceChildren(
    make('p', '', written.length ? `Written: ${plural(written.length, 'file')}.` : 'No file was written.'),
  );
  if (backup) node.append(make('p', '', `Backup: ${backup}`));
  for (const line of left) node.append(make('p', 'sync-warn', line));
  node.hidden = false;
}

/** Everything about one CLI: its files with their lines, its commands, and what else there is to say. */
function toolSection({ name, skipped, files, commands, notes, left }, shell) {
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
  if (commands.length) section.append(commandBlock(commands, shell));
  for (const line of left) section.append(make('p', 'sync-warn', line));
  for (const note of notes) section.append(make('p', 'sync-note', note));
  if (!files.length && !commands.length && !left.length) section.append(make('p', 'sync-quiet', 'Up to date.'));
  return section;
}

function commandBlock(commands, shell) {
  const block = make('div', 'sync-commands');
  const top = make('div', 'sync-commands-top');
  const copy = button('sync-copy', 'Copy', 'Copy these commands', async () => {
    copy.textContent = (await copyText(commands.join('\n'))) ? 'Copied' : "Couldn't copy";
  });
  top.append(
    make('p', '', `Its MCP servers are in a file that config sync never opens. Run this yourself in ${shell}:`),
    copy,
  );
  const lines = make('div', 'sync-lines');
  for (const command of commands) lines.append(make('div', '', command));
  block.append(top, lines);
  return block;
}
