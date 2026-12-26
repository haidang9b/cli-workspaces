// Mermaid diagrams (specs/files/spec.md, B35): the ```mermaid blocks of a page, and .mmd files with
// zoom and pan.
//
// The library is 3.5 MB, so it's loaded with the first diagram, into a hidden frame of its own:
// next to Monaco's AMD loader it takes that `define` for its own and breaks, and out there a
// diagram's styles can't touch the window while it's being measured. What it draws is shown as a
// picture (an <img> with a data: URL), in which nothing can run or load.

import { icon } from './icons.js';
import { button, el } from './reviewparts.js';
import { onTheme, theme } from './theme.js';

const LIBRARY = new URL('./vendor/mermaid/mermaid.min.js', import.meta.url).href;
const MAX_CACHED = 60;

/** The frame's page. The window's own CSP applies in it too; a diagram needs no pictures at all. */
const FRAME =
  '<!DOCTYPE html><meta http-equiv="Content-Security-Policy" content="img-src data:; font-src data:; connect-src \'none\'; frame-src \'none\'">';

let library = null;
let count = 0;
/** source -> what draw() resolved to, oldest first. */
const drawn = new Map();
/** The theme Mermaid was set up for, and what each picture on show was drawn from. */
let setUpFor = null;
const sources = new WeakMap();

onTheme(async () => {
  drawn.clear();
  for (const img of document.querySelectorAll('.diagram-picture')) {
    const result = await draw(sources.get(img) ?? '');
    if (!result.error) img.src = result.url; // the same size: only its colors changed
  }
});

function loadLibrary() {
  library ??= new Promise((resolve, reject) => {
    const frame = el('iframe');
    frame.setAttribute('aria-hidden', 'true');
    frame.tabIndex = -1;
    // Laid out, because Mermaid measures its text, but never seen.
    frame.style.cssText = 'position: fixed; left: 0; top: 0; width: 960px; height: 600px; border: 0; visibility: hidden; pointer-events: none; z-index: -1;';
    frame.srcdoc = FRAME;
    frame.onload = () => {
      const script = frame.contentDocument.createElement('script');
      script.src = LIBRARY;
      script.onload = () => resolve(frame.contentWindow.mermaid);
      script.onerror = () => {
        library = null; // the next diagram tries again
        frame.remove();
        reject(new Error("The diagram library couldn't be loaded."));
      };
      frame.contentDocument.head.append(script);
    };
    document.body.append(frame);
  });
  return library;
}

/** What theme.css has no name for: notes, errors, tasks, and quiet versions of the series, that text can be read on. */
const OWN = {
  dark: {
    page: '#0f1013',
    tint: 'rgba(255, 255, 255, 0.04)',
    note: ['#3a3220', '#f3e3b8', '#6b5a2e'],
    error: ['#3b1d20', '#fba5ab'],
    quiet: ['#1d4a46', '#1c4056', '#553d12', '#3c3266', '#1b4a2c', '#552a45', '#4c4110', '#55272f'],
  },
  light: {
    page: '#ffffff',
    tint: 'rgba(20, 24, 36, 0.04)',
    note: ['#fdf3d7', '#4d3a08', '#e3cb8c'],
    error: ['#fde8ea', '#a8232f'],
    quiet: ['#cfeeea', '#d3e6fa', '#fbe6c5', '#e4dcfb', '#d2efda', '#f9dcec', '#f3ecc0', '#fbdadd'],
  },
};

/** Mermaid in the window's colors (theme.css). */
function setUp(mermaid) {
  const style = getComputedStyle(document.documentElement);
  const color = (name) => style.getPropertyValue(name).trim();
  const { page, tint, note, error, quiet } = OWN[theme()];
  const text = color('--text');
  const dim = color('--text-dim');
  const box = color('--panel-2');
  const raised = color('--panel-3');
  const line = color('--border-hover');
  const accent = color('--accent');
  const series = Array.from({ length: 8 }, (_, n) => color(`--graph-${n}`));
  mermaid.initialize({
    startOnLoad: false,
    securityLevel: 'strict',
    suppressErrorRendering: true,
    // Text as SVG text: an <img> doesn't show HTML inside a drawing everywhere.
    htmlLabels: false,
    flowchart: { htmlLabels: false },
    class: { htmlLabels: false },
    // What a diagram may not change with its own settings.
    secure: ['secure', 'securityLevel', 'startOnLoad', 'maxTextSize', 'suppressErrorRendering', 'maxEdges', 'htmlLabels', 'themeCSS', 'fontFamily', 'altFontFamily'],
    fontFamily: '"Segoe UI", system-ui, sans-serif',
    theme: 'base',
    themeVariables: {
      darkMode: theme() === 'dark',
      fontFamily: '"Segoe UI", system-ui, sans-serif',
      fontSize: '14px',
      background: page,
      primaryColor: box,
      primaryTextColor: text,
      primaryBorderColor: line,
      secondaryColor: raised,
      secondaryTextColor: text,
      secondaryBorderColor: line,
      tertiaryColor: color('--panel-solid'),
      tertiaryTextColor: text,
      tertiaryBorderColor: line,
      lineColor: dim,
      textColor: text,
      titleColor: text,
      edgeLabelBackground: page,
      clusterBkg: tint,
      clusterBorder: line,
      noteBkgColor: note[0],
      noteTextColor: note[1],
      noteBorderColor: note[2],
      actorBkg: box,
      actorBorder: line,
      actorTextColor: text,
      actorLineColor: line,
      signalColor: dim,
      signalTextColor: text,
      labelBoxBkgColor: raised,
      labelBoxBorderColor: line,
      labelTextColor: text,
      loopTextColor: text,
      activationBkgColor: raised,
      activationBorderColor: line,
      sequenceNumberColor: page,
      errorBkgColor: error[0],
      errorTextColor: error[1],
      ...Object.fromEntries(series.flatMap((hex, i) => [[`git${i}`, hex], [`gitBranchLabel${i}`, page], [`pie${i + 1}`, hex]])),
      // Mind maps, timelines and journeys.
      ...Object.fromEntries(
        [...quiet, ...quiet.slice(0, 4)].flatMap((hex, i) => [
          [`cScale${i}`, hex],
          [`cScaleLabel${i}`, text],
          [`cScaleInv${i}`, line],
          [`cScalePeer${i}`, line],
          [`fillType${i}`, hex],
        ]),
      ),
      taskBkgColor: quiet[1],
      taskBorderColor: color('--info'),
      taskTextColor: text,
      taskTextLightColor: text,
      taskTextDarkColor: text,
      taskTextOutsideColor: text,
      activeTaskBkgColor: quiet[0],
      activeTaskBorderColor: accent,
      doneTaskBkgColor: raised,
      doneTaskBorderColor: line,
      critBkgColor: quiet[7],
      critBorderColor: color('--bad'),
      sectionBkgColor: tint,
      sectionBkgColor2: tint,
      altSectionBkgColor: 'transparent',
      gridColor: line,
      todayLineColor: color('--accent-2'),
      xyChart: {
        backgroundColor: 'transparent',
        titleColor: text,
        plotColorPalette: series.join(','),
        ...Object.fromEntries(['x', 'y'].flatMap((axis) => [
          [`${axis}AxisLabelColor`, text],
          [`${axis}AxisTitleColor`, text],
          [`${axis}AxisTickColor`, dim],
          [`${axis}AxisLineColor`, dim],
        ])),
      },
      pieTitleTextColor: text,
      pieSectionTextColor: page,
      pieLegendTextColor: text,
      pieStrokeColor: page,
      pieOuterStrokeColor: line,
      pieOpacity: '0.9',
      commitLabelColor: text,
      commitLabelBackground: box,
      tagLabelColor: text,
      tagLabelBackground: raised,
      tagLabelBorder: line,
    },
  });
  setUpFor = theme();
}

/** Mermaid's SVG as a picture: { url, width, height }. */
function toPicture(svg) {
  // Its markup comes from the DOM (so `<br>` may be open): read it as HTML, write it as XML. Nothing
  // in a parsed document runs or loads.
  const root = new DOMParser().parseFromString(svg, 'text/html').querySelector('svg');
  if (!root) throw new Error('Nothing was drawn.');
  const box = (root.getAttribute('viewBox') ?? '').split(/[\s,]+/).map(Number);
  const width = Math.max(1, Math.ceil(box[2] || Number.parseFloat(root.getAttribute('width')) || 300));
  const height = Math.max(1, Math.ceil(box[3] || Number.parseFloat(root.getAttribute('height')) || 150));
  root.setAttribute('width', width);
  root.setAttribute('height', height);
  root.style.removeProperty('max-width');
  // Mermaid 11 puts the middle of these mind map nodes at the start of their text, unless it's HTML.
  for (const text of root.querySelectorAll('.mindmap-node > .label[transform^="translate(0,"] text')) {
    text.setAttribute('text-anchor', 'middle');
  }
  const xml = new XMLSerializer().serializeToString(root);
  return { url: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(xml)}`, width, height };
}

/** A diagram's picture, or { error }. The same source is only drawn once. */
function draw(source) {
  let result = drawn.get(source);
  drawn.delete(source); // to the end: the oldest go first
  result ??= (async () => {
    if (!source.trim()) return { error: 'The diagram is empty.' };
    let mermaid;
    try {
      mermaid = await loadLibrary();
      if (setUpFor !== theme()) setUp(mermaid);
    } catch (err) {
      drawn.delete(source);
      return { error: err.message };
    }
    count += 1;
    try {
      const { svg } = await mermaid.render(`diagram-${count}`, source);
      return toPicture(svg);
    } catch (err) {
      // "Expecting 'SQE', 'PIPE', ..." are names from inside its parser; the line above shows the place.
      const message = String(err?.message ?? err).split('\n').filter((line) => !line.startsWith("Expecting '"));
      return { error: message.join('\n').trim() || 'Mermaid gave no reason.' };
    }
  })();
  drawn.set(source, result);
  if (drawn.size > MAX_CACHED) drawn.delete(drawn.keys().next().value);
  return result;
}

function picture({ url, width, height }, source) {
  const img = el('img', 'diagram-picture');
  sources.set(img, source);
  img.alt = 'Diagram';
  img.draggable = false;
  img.width = width;
  img.height = height;
  img.src = url;
  return img;
}

function failure(error, source) {
  const box = el('div', 'diagram-error');
  box.append(el('div', 'diagram-error-title', "This diagram can't be drawn"), el('pre', 'diagram-error-text', error));
  if (source.trim()) box.append(el('pre', 'diagram-error-source', source));
  return box;
}

/** An element with the diagram, or with what's wrong and the source. Never rejects. */
export async function diagramNode(source) {
  const result = await draw(source);
  return result.error ? failure(result.error, source) : picture(result, source);
}

const MIN_SCALE = 0.05;
const MAX_SCALE = 8;
const EDGE = 24; // px around a fitted diagram

/** A .mmd file: the diagram, with zoom (wheel, buttons, + - 0) and pan (drag, arrows). */
export function createDiagram({ doc, host }) {
  const element = el('div', 'diagram-view');
  element.tabIndex = 0;
  element.setAttribute('aria-label', 'Diagram');
  let shown = null; // the source that's drawn, or being drawn
  let img = null;
  let size = { width: 0, height: 0 };
  let fitted = true; // follows the panel's size until the user zooms or pans
  const at = { x: 0, y: 0, scale: 1 };

  const place = () => {
    if (!img) return;
    // A width instead of a scale(): the drawing stays sharp.
    img.style.width = `${size.width * at.scale}px`;
    img.style.height = `${size.height * at.scale}px`;
    img.style.transform = `translate(${Math.round(at.x)}px, ${Math.round(at.y)}px)`;
    reset.textContent = `${Math.round(at.scale * 100)}%`;
  };

  const center = (scale) => {
    at.scale = scale;
    at.x = (element.clientWidth - size.width * scale) / 2;
    at.y = (element.clientHeight - size.height * scale) / 2;
    place();
  };

  const fit = () => {
    fitted = true;
    const room = Math.min((element.clientWidth - 2 * EDGE) / size.width, (element.clientHeight - 2 * EDGE) / size.height);
    center(Math.min(Math.max(room, MIN_SCALE), 1.5)); // a tiny diagram isn't blown up
  };

  /** Zoom by `factor` and keep the point x, y (in the element) where it is. */
  const zoom = (factor, x = element.clientWidth / 2, y = element.clientHeight / 2) => {
    if (!img) return;
    const scale = Math.min(MAX_SCALE, Math.max(MIN_SCALE, at.scale * factor));
    at.x = x - ((x - at.x) * scale) / at.scale;
    at.y = y - ((y - at.y) * scale) / at.scale;
    at.scale = scale;
    fitted = false;
    place();
  };

  const pan = (dx, dy) => {
    // Some of it always stays in view.
    const keep = (value, room, length) => Math.min(room - 40, Math.max(40 - length, value));
    at.x = keep(at.x + dx, element.clientWidth, size.width * at.scale);
    at.y = keep(at.y + dy, element.clientHeight, size.height * at.scale);
    fitted = false;
    place();
  };

  const tool = (name, text, title, onClick) => {
    const node = button('icon-button', null, title, onClick);
    node.setAttribute('aria-label', title);
    node.append(icon(name, 'button-svg') ?? text);
    return node;
  };
  const smaller = tool('minus', '−', 'Zoom out (-)', () => zoom(1 / 1.25));
  const reset = button('link-button diagram-scale', '100%', 'Full size (1)', () => {
    if (!img) return;
    fitted = false;
    center(1);
  });
  const larger = tool('plus', '+', 'Zoom in (+)', () => zoom(1.25));
  const whole = button('link-button', 'Fit', 'Fit the whole diagram (0)', () => img && fit());
  const tools = [smaller, reset, larger, whole];

  const update = async () => {
    const source = doc.text ?? '';
    if (source === shown) return;
    shown = source;
    const result = await draw(source);
    if (shown !== source) return; // changed again meanwhile
    const failed = Boolean(result.error);
    for (const node of tools) node.disabled = failed;
    element.classList.toggle('failed', failed);
    if (failed) {
      img = null;
      element.replaceChildren(failure(result.error, source));
      return;
    }
    size = result;
    img = picture(result, source);
    element.replaceChildren(img);
    if (fitted) fit();
    else place();
  };

  element.addEventListener('wheel', (event) => {
    if (!img) return;
    event.preventDefault();
    const box = element.getBoundingClientRect();
    // A mouse wheel sends 100 or 120 a notch, a touchpad many small ones; some send lines.
    const delta = event.deltaY * (event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 33 : 1);
    zoom(Math.exp(-Math.max(-200, Math.min(200, delta)) / 500), event.clientX - box.left, event.clientY - box.top);
  }, { passive: false });
  element.addEventListener('pointerdown', (event) => {
    if (!img || event.button > 1) return;
    event.preventDefault();
    element.focus({ preventScroll: true });
    element.setPointerCapture(event.pointerId);
    element.classList.add('panning');
  });
  element.addEventListener('pointermove', (event) => {
    if (element.classList.contains('panning')) pan(event.movementX, event.movementY);
  });
  const drop = () => element.classList.remove('panning');
  element.addEventListener('pointerup', drop);
  element.addEventListener('pointercancel', drop);
  element.addEventListener('dblclick', () => img && fit());
  element.addEventListener('keydown', (event) => {
    if (!img || event.ctrlKey || event.altKey || event.metaKey) return;
    const step = event.shiftKey ? 160 : 40;
    const act = {
      '+': () => zoom(1.25),
      '=': () => zoom(1.25),
      '-': () => zoom(1 / 1.25),
      0: fit,
      1: () => reset.click(),
      ArrowLeft: () => pan(step, 0),
      ArrowRight: () => pan(-step, 0),
      ArrowUp: () => pan(0, step),
      ArrowDown: () => pan(0, -step),
    }[event.key];
    if (!act) return;
    event.preventDefault();
    act();
  });

  const observer = new ResizeObserver(() => {
    if (img && fitted && element.clientWidth) fit();
  });
  observer.observe(element);
  element.append(el('div', 'md-diagram-wait', 'Drawing the diagram…'));
  update();

  return {
    element,
    tools,
    update,
    focus: () => element.focus({ preventScroll: true }),
    destroy: () => {
      shown = null;
      observer.disconnect();
    },
  };
}
