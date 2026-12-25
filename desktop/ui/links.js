// Addresses in files: what `../pic.png` in `docs/a.md` means.

/** `path` as written in the file `from`, as a path of the directory. Null when it leads out of it. */
export function resolvePath(from, path) {
  const parts = path.startsWith('/') ? [] : from.split('/').slice(0, -1);
  for (const part of path.split('/')) {
    if (part === '..') {
      if (!parts.length) return null;
      parts.pop();
    } else if (part && part !== '.') {
      parts.push(part);
    }
  }
  return parts.join('/');
}
