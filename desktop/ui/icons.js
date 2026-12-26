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
  // A branch on a remote, and a tag.
  cloud: [['path', { d: 'M4.6 12.5a3.1 3.1 0 0 1-.4-6.2 4 4 0 0 1 7.7.7 2.8 2.8 0 0 1-.3 5.5z' }]],
  tag: [
    ['path', { d: 'M8.6 2H14v5.4l-6.6 6.4a1 1 0 0 1-1.4 0L2.2 10a1 1 0 0 1 0-1.4z' }],
    ['circle', { cx: 11.2, cy: 4.8, r: 0.8 }],
  ],
  // Take a stash back, keeping it or not.
  apply: [['path', { d: 'M8 2v7M5 6.3 8 9.3l3-3M2.5 13.5h11' }]],
  pop: [['path', { d: 'M8 9.5v-7M5 5.2 8 2.2l3 3M2.5 9.5v4h11v-4' }]],
  trash: [['path', { d: 'M2.5 4h11M6 4V2.5h4V4M4 4l.7 9.5h6.6L12 4M6.8 6.5v4.5M9.2 6.5v4.5' }]],
  // Layout: a window split into panes.
  layout: [
    ['rect', { x: 1.5, y: 2.5, width: 13, height: 11, rx: 1.5 }],
    ['path', { d: 'M8 2.5v11M8 8h6.5' }],
  ],
  // A folder of workspaces in the sidebar.
  folder: [['path', { d: 'M1.5 4A1.5 1.5 0 0 1 3 2.5h3.2l1.6 1.6H13a1.5 1.5 0 0 1 1.5 1.5V12a1.5 1.5 0 0 1-1.5 1.5H3A1.5 1.5 0 0 1 1.5 12z' }]],
  // An open folder: open a folder on disk without saving it.
  folderOpen: [
    ['path', { d: 'M1.5 12V4A1.5 1.5 0 0 1 3 2.5h3.2l1.6 1.6H12a1.5 1.5 0 0 1 1.5 1.5V7' }],
    ['path', { d: 'M1.5 12.4 3.6 7.5h11l-2.1 5.4a1 1 0 0 1-.9.6H2.4a.9.9 0 0 1-.9-1.1z' }],
  ],
  // A folder with a plus: a new sidebar folder.
  folderPlus: [
    ['path', { d: 'M1.5 4A1.5 1.5 0 0 1 3 2.5h3.2l1.6 1.6H13a1.5 1.5 0 0 1 1.5 1.5V12a1.5 1.5 0 0 1-1.5 1.5H3A1.5 1.5 0 0 1 1.5 12z' }],
    ['path', { d: 'M8 6.6v4.6M5.7 8.9h4.6' }],
  ],
  // A chevron pointing right; turned down (by CSS) when a folder is open.
  chevron: [['path', { d: 'M6 3.8 10.2 8 6 12.2' }]],
  // The Files view: a tree of files.
  files: [
    ['path', { d: 'M3 2v10.5h4M3 6h4' }],
    ['rect', { x: 7, y: 4, width: 7, height: 4, rx: 1 }],
    ['rect', { x: 7, y: 10.5, width: 7, height: 4, rx: 1 }],
  ],
  // A file, and a new one.
  file: [['path', { d: 'M4 1.5h5L12.5 5v9a.5.5 0 0 1-.5.5H4a.5.5 0 0 1-.5-.5V2a.5.5 0 0 1 .5-.5zM9 1.5V5h3.5' }]],
  filePlus: [['path', { d: 'M4 1.5h5L12.5 5v9a.5.5 0 0 1-.5.5H4a.5.5 0 0 1-.5-.5V2a.5.5 0 0 1 .5-.5zM9 1.5V5h3.5M8 7.2v4.6M5.7 9.5h4.6' }]],
  // A Markdown page: its headings, edit a block, its front matter.
  outline: [['path', { d: 'M2 3.5h9.5M5 8h9M5 12.5h6.5' }]],
  pencil: [['path', { d: 'M10.9 2.6 13.4 5.1 5.5 13 2.3 13.7 3 10.5zM9.3 4.2l2.5 2.5' }]],
  frontMatter: [
    ['rect', { x: 2.5, y: 1.5, width: 11, height: 13, rx: 1.5 }],
    ['path', { d: 'M2.5 6h11M5 3.8h4' }],
  ],
  // More: three dots.
  more: [
    ['circle', { cx: 3.2, cy: 8, r: 0.7 }],
    ['circle', { cx: 8, cy: 8, r: 0.7 }],
    ['circle', { cx: 12.8, cy: 8, r: 0.7 }],
  ],
  // Settings: three sliders.
  settings: [
    ['path', { d: 'M2 4h5.2M10.8 4H14M2 8h1.7M7.3 8H14M2 12h6.7M12.3 12H14' }],
    ['circle', { cx: 9, cy: 4, r: 1.8 }],
    ['circle', { cx: 5.5, cy: 8, r: 1.8 }],
    ['circle', { cx: 10.5, cy: 12, r: 1.8 }],
  ],
  // The jump box's actions and the start screen: a terminal, earlier sessions, a bell, the keys, the workspaces, a theme.
  terminal: [
    ['rect', { x: 1.5, y: 2.5, width: 13, height: 11, rx: 1.5 }],
    ['path', { d: 'M4.3 6 6.5 8l-2.2 2M8.2 10.4h3.3' }],
  ],
  history: [
    ['path', { d: 'M2.6 5.6A5.8 5.8 0 1 1 2.2 8M2.3 2.6v3.1h3.1' }],
    ['path', { d: 'M8 4.8V8l2.3 1.4' }],
  ],
  bell: [['path', { d: 'M8 2a4 4 0 0 0-4 4c0 3.4-1.5 4.8-1.5 4.8h11S12 9.4 12 6a4 4 0 0 0-4-4zM6.7 13.2a1.5 1.5 0 0 0 2.6 0' }]],
  keyboard: [
    ['rect', { x: 1, y: 4, width: 14, height: 8.5, rx: 1.5 }],
    ['path', { d: 'M3.6 6.7h.1M6.2 6.7h.1M8.8 6.7h.1M11.4 6.7h.1M5 9.8h6' }],
  ],
  sidebar: [
    ['rect', { x: 1.5, y: 2.5, width: 13, height: 11, rx: 1.5 }],
    ['path', { d: 'M5.5 2.5v11' }],
  ],
  theme: [
    ['circle', { cx: 8, cy: 8, r: 5.8 }],
    ['path', { d: 'M8 2.2v11.6M8 5l3-1.9M8 8l5-3.2M8 11l5.4-3.4' }],
  ],
  // Search: a magnifying glass.
  search: [
    ['circle', { cx: 7, cy: 7, r: 4.5 }],
    ['path', { d: 'M10.4 10.4 14 14' }],
  ],
  // The review panel: a page with a plus and a minus.
  review: [
    ['rect', { x: 2.5, y: 1.5, width: 11, height: 13, rx: 1.5 }],
    ['path', { d: 'M8 4.2v4M6 6.2h4M6 11.2h4' }],
  ],
  // A comment on a line.
  comment: [
    ['path', { d: 'M2 3.5A1.5 1.5 0 0 1 3.5 2h9A1.5 1.5 0 0 1 14 3.5v6a1.5 1.5 0 0 1-1.5 1.5H8l-3.2 2.8V11H3.5A1.5 1.5 0 0 1 2 9.5z' }],
    ['path', { d: 'M8 4.4v4.2M5.9 6.5h4.2' }],
  ],
  // Stage, unstage, discard.
  plus: [['path', { d: 'M8 3.5v9M3.5 8h9' }]],
  minus: [['path', { d: 'M3.5 8h9' }]],
  undo: [
    ['path', { d: 'M3 6.5h6.5a3.5 3.5 0 0 1 0 7H6' }],
    ['path', { d: 'M5.8 3.5 2.8 6.5l3 3' }],
  ],
  refresh: [
    ['path', { d: 'M13.2 8a5.2 5.2 0 1 1-1.6-3.8' }],
    ['path', { d: 'M13.4 1.8v3h-3' }],
  ],
  // Use the whole width, and back.
  expand: [['path', { d: 'M6.5 3 2 8l4.5 5M9.5 3 14 8l-4.5 5' }]],
  close: [['path', { d: 'M3.5 3.5l9 9M12.5 3.5l-9 9' }]],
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
