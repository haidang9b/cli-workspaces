// Small line icons drawn in the current text color (stroke: currentColor), built
// with DOM calls so no markup string is ever parsed. 16x16 grid, like VS Code's.

const SVG_NS = 'http://www.w3.org/2000/svg';

/** name -> list of [tag, attributes]. */
const ICONS = {
  // Git branch: two commits on a line, and a branch curving off to the right.
  branch: [
    ['circle', { cx: 4.5, cy: 3.5, r: 1.6 }],
    ['circle', { cx: 4.5, cy: 12.5, r: 1.6 }],
    ['circle', { cx: 11.5, cy: 4.5, r: 1.6 }],
    ['path', { d: 'M4.5 5.1v5.8' }],
    ['path', { d: 'M11.5 6.1c0 3.4-7 2.4-7 4.8' }],
  ],
  // A single commit (detached HEAD).
  commit: [
    ['circle', { cx: 8, cy: 8, r: 2.6 }],
    ['path', { d: 'M1 8h4.4M10.6 8H15' }],
  ],
  // Layout: a window split into panes.
  layout: [
    ['rect', { x: 1.5, y: 2.5, width: 13, height: 11, rx: 1.5 }],
    ['path', { d: 'M8 2.5v11M8 8h6.5' }],
  ],
  // Repository: a book.
  repo: [
    ['path', { d: 'M12.5 11.5V1.5H5A1.5 1.5 0 0 0 3.5 3v10A1.5 1.5 0 0 0 5 14.5h7.5v-3H5A1.5 1.5 0 0 0 3.5 13' }],
    ['path', { d: 'M6 4.5h4' }],
  ],
};

/** An inline SVG icon, or null for an unknown name. */
export function icon(name, className = 'icon') {
  const parts = ICONS[name];
  if (!parts) return null;
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('class', className);
  svg.setAttribute('aria-hidden', 'true');
  for (const [tag, attrs] of parts) {
    const node = document.createElementNS(SVG_NS, tag);
    for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, String(value));
    svg.append(node);
  }
  return svg;
}
