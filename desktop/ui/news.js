// Whether a session's screen says something the user hasn't seen. Programs draw the same screen again all the time: when
// they lose the keyboard, for another title, for a clock in it. Only a line that wasn't there is news. No DOM.

/** Where a note of a tool ends: at an empty line, or at the frame of what is below it. */
const NOTE_END = /^\s*(?:$|[\u2500-\u257f])/;

/** `lines` without the empty ones, and without the notes that start with one of `asides`. */
function said(lines, asides) {
  let aside = false;
  return lines.filter((line) => {
    if (asides.some((start) => line.trimStart().startsWith(start))) aside = true;
    else if (NOTE_END.test(line)) aside = false;
    return !aside && line.trim();
  });
}

/**
 * Whether the screen `now` has a line that wasn't on `seen`, the screen as the user left it: a line that is new, or in
 * another place among the others. Lines that are gone, such as those that scrolled away, are no news.
 * `asides`: how the notes start that a tool writes by itself while the user is away. They are no news either.
 */
export function hasNews(seen, now, asides) {
  const known = said(seen, asides);
  let at = 0;
  return said(now, asides).some((line) => {
    at = known.indexOf(line, at) + 1;
    return !at;
  });
}
