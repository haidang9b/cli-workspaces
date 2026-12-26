// How wide the sidebar is: dragged at its edge, or moved with the arrow keys; a double-click gives the usual width
// back. Remembered in this window. A small window keeps room for the terminals whatever was chosen (style.css).

const KEY = 'cliws.sidebarWidth';
const USUAL = 256;
const MIN = 180;
const MAX = 520;
const STEP = 16;

/** `sidebar`: what gets the edge to drag. `resized()`: it has another width now. */
export function initSidebarWidth({ sidebar, resized }) {
  const app = sidebar.parentElement;
  const divider = document.createElement('div');
  divider.className = 'sidebar-divider';
  divider.title = 'Drag to resize; double-click for the usual width';
  divider.tabIndex = 0;
  divider.setAttribute('role', 'separator');
  divider.setAttribute('aria-orientation', 'vertical');
  divider.setAttribute('aria-label', 'Width of the list of workspaces');
  divider.setAttribute('aria-valuemin', String(MIN));
  divider.setAttribute('aria-valuemax', String(MAX));

  let width = USUAL;
  const show = (px) => {
    width = Math.round(Math.min(MAX, Math.max(MIN, px)));
    app.style.setProperty('--side-width', `${width}px`);
    divider.setAttribute('aria-valuenow', String(width));
  };
  const keep = () => {
    try {
      if (width === USUAL) localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, String(width));
    } catch {
      // Not remembered, then.
    }
    resized();
  };

  divider.addEventListener('pointerdown', (event) => {
    if (event.button !== 0) return;
    event.preventDefault(); // the keyboard stays where it is
    divider.setPointerCapture(event.pointerId);
    const left = sidebar.getBoundingClientRect().left;
    const move = (at) => show(at.clientX - left);
    divider.addEventListener('pointermove', move);
    divider.addEventListener(
      'lostpointercapture',
      () => {
        divider.removeEventListener('pointermove', move);
        keep();
      },
      { once: true },
    );
  });
  divider.addEventListener('dblclick', () => {
    show(USUAL);
    keep();
  });
  divider.addEventListener('keydown', (event) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key === 'ArrowLeft') show(width - STEP);
    else if (event.key === 'ArrowRight') show(width + STEP);
    else if (event.key === 'Home') show(USUAL);
    else return;
    event.preventDefault();
    keep();
  });

  let saved = USUAL;
  try {
    saved = Number.parseInt(localStorage.getItem(KEY) ?? '', 10) || USUAL;
  } catch {
    // The usual width, then.
  }
  show(saved);
  sidebar.append(divider);
}
