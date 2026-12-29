// The menu of a web address in a terminal's output or a PDF: all of the address, then what can be done with it.
//
// Both are untrusted: a program can print any address, and hide one behind other text. So what is shown here, and
// opened or copied, is what the backend made of it (src/web.rs), in plain ASCII, never the program's own text.
// Hard rule (CLAUDE.md): the window doesn't go online, not even to look whether an address exists. Only the user's
// browser does, and only when they pick that here.

import { showMenu } from './dialogs.js';
import { el } from './parts.js';
import { copyText } from './terminals.js';

/**
 * Show where `text`, an address as a program or a PDF wrote it, leads, and do what the user picks.
 * `at`: where it was clicked, { x, y }, or null for the middle of the window. `message(text, tone)`: the status bar.
 */
export async function showWebAddress({ api, text, at, message }) {
  const shown = await api.webAddress(text);
  const picked = await showMenu({
    anchor: at,
    title: 'Web address',
    details: details(shown),
    items: [
      { label: 'Open in browser', value: 'open' },
      { label: 'Copy address', value: 'copy' },
    ],
  });
  if (picked === 'open') await api.openWebAddress(shown.address);
  else if (picked === 'copy') {
    if (await copyText(shown.address)) message('Copied the address.', 'good');
    else message("Couldn't copy the address.", 'bad');
  }
}

function details({ address, host: [start, end], signsIn, letters }) {
  const node = el('div', 'web-address');
  const site = () => el('strong', '', address.slice(start, end));
  const whole = el('div', 'web-address-text');
  whole.append(address.slice(0, start), site(), address.slice(end));
  node.append(whole);
  if (signsIn) {
    // Says it again: a long name in front can push the site out of what shows without scrolling.
    const note = el('p', 'web-address-note', 'What stands before the @ is a user name. This leads to ');
    note.append(site(), '.');
    node.append(note);
  }
  if (letters) {
    const note = el('p', 'web-address-note', 'It reads ');
    // Letters that run from right to left stay in their place.
    note.append(el('bdi', '', letters), '. Not all of these letters are a-z, so it may not be the site it looks like.');
    node.append(note);
  }
  return node;
}
