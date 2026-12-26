// Finding names by what was typed: every word of it, ignoring case and accents. The sidebar's search and the jump
// box (jump.js) share this.

/**
 * `text` in lower case without accents ("Đà Nẵng" -> "da nang"), for matching, plus where each
 * character of it came from in `text` (from `from[i]` up to `to[i]`), for marking the matches.
 */
export function foldText(text) {
  let folded = '';
  const from = [];
  const to = [];
  let at = 0;
  for (const ch of String(text ?? '')) {
    const plain = ch.normalize('NFD').replace(/\p{M}+/gu, '').toLowerCase().replace(/đ/g, 'd');
    for (let i = 0; i < plain.length; i += 1) {
      from.push(at);
      to.push(at + ch.length);
    }
    folded += plain;
    at += ch.length;
  }
  return { folded, from, to };
}

/** The words of a search, folded for matching; none for an empty one. */
export function searchWords(text) {
  return foldText(text).folded.split(/\s+/).filter(Boolean);
}

/** Every one of `words` is in one of `texts` (null ones are skipped). */
export function matchesWords(words, ...texts) {
  const folded = texts.filter(Boolean).map((text) => foldText(text).folded);
  return words.every((word) => folded.some((text) => text.includes(word)));
}

/** Every one of `words` is how a word in one of `texts` starts: "al" finds "Always", not "Smaller". */
export function startsWords(words, ...texts) {
  const known = texts.flatMap(searchWords);
  return words.every((word) => known.some((one) => one.startsWith(word)));
}

/** Where `words` are in `text`: sorted [start, end) ranges that don't overlap. */
function searchHits(words, text) {
  if (!words.length) return [];
  const { folded, from, to } = foldText(text);
  const ranges = [];
  for (const word of words) {
    for (let i = folded.indexOf(word); i >= 0; i = folded.indexOf(word, i + word.length)) {
      ranges.push([from[i], to[i + word.length - 1]]);
    }
  }
  ranges.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const merged = [];
  for (const [start, end] of ranges) {
    const last = merged[merged.length - 1];
    if (last && start <= last[1]) last[1] = Math.max(last[1], end);
    else merged.push([start, end]);
  }
  return merged;
}

/** A span showing `text`, with what `words` matched in it marked. */
export function markedSpan(className, text, words) {
  const span = document.createElement('span');
  span.className = className;
  const value = String(text ?? '');
  let at = 0;
  for (const [start, end] of searchHits(words, value)) {
    if (start > at) span.append(value.slice(at, start));
    const mark = document.createElement('mark');
    mark.className = 'search-hit';
    mark.textContent = value.slice(start, end);
    span.append(mark);
    at = end;
  }
  if (at < value.length) span.append(value.slice(at));
  return span;
}
