// Viewers for files that aren't read as text: pictures, PDFs, sound, video, and an HTML file as
// a page. Each is `create…({ doc, api, host })`; the contract is in README.md, "The Files view".
//
// They show the file through an address the backend allows for that one file, so nothing is
// loaded into memory first. File names, the backend's errors and above all what's in an HTML
// file are untrusted: DOM calls and textContent only.

import { icon } from './icons.js';
import { resolvePath } from './links.js';
import { button, el } from './reviewparts.js';

const reason = (err) => String(err?.message ?? err);

/** Says why there's nothing to see, and offers the file to other programs. */
function problem(text, { doc, api, host }) {
  const box = el('div', 'media-problem');
  const reveal = button('', 'Show in File Explorer', '', () =>
    Promise.resolve(api.fileReveal(doc.dir, doc.path)).catch((err) => host.message(reason(err), 'bad')),
  );
  box.append(el('p', '', text), reveal);
  return box;
}

function iconButton(name, title, onClick) {
  const node = button('icon-button', '', title, onClick);
  node.setAttribute('aria-label', title);
  const svg = icon(name, 'button-svg');
  if (svg) node.append(svg);
  return node;
}

// ---------------------------------------------------------------------------
// Pictures

const PADDING = 16; // around a picture, in px
const STEPS = [0.05, 0.1, 0.25, 0.33, 0.5, 0.67, 0.8, 1, 1.25, 1.5, 2, 3, 4, 6, 8, 12, 16, 24, 32];
const LONGEST = 60_000; // px of a zoomed picture's longer side; the browser gives up well after that

const PICTURE_TYPES = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  gif: 'image/gif',
  webp: 'image/webp',
  svg: 'image/svg+xml',
  bmp: 'image/bmp',
  ico: 'image/x-icon',
  avif: 'image/avif',
};

const extension = (path) => /\.([^./\\]+)$/.exec(path)?.[1].toLowerCase() ?? '';

/**
 * The picture at `url`, decoded, so that it can take another one's place without a flash:
 * { img, width, height, sized }. `sized`: false for an SVG that doesn't say how big it is.
 */
async function loadPicture(url, path) {
  const img = new Image();
  img.className = 'picture';
  img.alt = '';
  img.draggable = false;
  img.src = url;
  // Decoding ahead can fail where drawing works (a very big picture), so only the size decides.
  await img.decode().catch(() => {});
  if (!img.naturalWidth) throw new Error("This picture can't be shown: it's damaged, or of a kind the window doesn't know.");
  // The browser makes up a size for an SVG without one. Only this refuses such an SVG.
  const sized =
    extension(path) !== 'svg' ||
    (await createImageBitmap(img).then(
      (bitmap) => {
        bitmap.close();
        return true;
      },
      () => false,
    ));
  return { img, width: img.naturalWidth, height: img.naturalHeight, sized };
}

const pixels = ({ width, height, sized }) => (sized ? `${width} × ${height}` : '');

/** One picture, fitted at first, with zoom and panning. */
export function createImage({ doc, api, host }) {
  const element = el('div', 'image-view');
  element.tabIndex = 0;
  element.setAttribute('role', 'img');
  element.setAttribute('aria-label', doc.name);
  const stage = el('div', 'image-stage');
  element.append(stage);

  let picture = null;
  let zoom = null; // null: as big as fits
  let shown = null; // the stamp of what's on screen
  let turn = 0;

  const size = el('span', 'media-size');
  size.title = 'Size in pixels';
  const smaller = iconButton('minus', 'Zoom out (-)', () => step(-1));
  const percent = button('link-button media-zoom', '', 'Actual size: 100% (1)', () => zoomTo(1));
  const larger = iconButton('plus', 'Zoom in (+)', () => step(1));
  const fit = button('link-button media-fit', 'Fit', 'As big as fits, up to 100% (0)', () => zoomTo(null));

  const fitting = () => {
    const width = Math.max(1, element.clientWidth - 2 * PADDING);
    const height = Math.max(1, element.clientHeight - 2 * PADDING);
    const scale = Math.min(width / picture.width, height / picture.height);
    return picture.sized ? Math.min(1, scale) : scale;
  };
  const scale = () => zoom ?? fitting();

  function draw() {
    for (const tool of [smaller, percent, larger, fit]) tool.disabled = !picture;
    size.textContent = picture ? pixels(picture) : '';
    if (!picture) {
      percent.textContent = '';
      return;
    }
    // First, because the scrollbars it takes away are in the way of measuring.
    element.classList.toggle('fitted', zoom === null);
    fit.setAttribute('aria-pressed', String(zoom === null));
    const now = scale();
    picture.img.style.width = `${Math.max(1, picture.width * now)}px`;
    picture.img.style.height = `${Math.max(1, picture.height * now)}px`;
    // Somebody who zooms this far into an icon wants to see its pixels.
    picture.img.classList.toggle('pixelated', now >= 3 && extension(doc.path) !== 'svg');
    percent.textContent = now < 0.01 ? '<1%' : `${Math.round(now * 100)}%`;
    element.classList.toggle(
      'pannable',
      element.scrollWidth > element.clientWidth || element.scrollHeight > element.clientHeight,
    );
  }

  /** `at`: the point of the window that stays where it is; the middle when left out. */
  function zoomTo(next, at = null) {
    if (!picture) return;
    const box = element.getBoundingClientRect();
    const point = at ?? { x: box.left + element.clientWidth / 2, y: box.top + element.clientHeight / 2 };
    const before = picture.img.getBoundingClientRect();
    if (next !== null) {
      const most = Math.min(STEPS.at(-1), Math.max(1, LONGEST / Math.max(picture.width, picture.height)));
      zoom = Math.min(most, Math.max(Math.min(STEPS[0], fitting()), next));
    } else {
      zoom = null;
    }
    draw();
    const after = picture.img.getBoundingClientRect();
    element.scrollLeft += after.left + ((point.x - before.left) / before.width) * after.width - point.x;
    element.scrollTop += after.top + ((point.y - before.top) / before.height) * after.height - point.y;
  }

  function step(direction) {
    if (!picture) return;
    const now = scale();
    const next = direction > 0 ? STEPS.find((s) => s > now * 1.01) : STEPS.findLast((s) => s < now * 0.99);
    if (next) zoomTo(next);
  }

  async function load() {
    const mine = ++turn;
    shown = doc.stamp;
    let next = null;
    let failure = '';
    try {
      next = await loadPicture(await api.fileUrl(doc.dir, doc.path, doc.stamp), doc.path);
    } catch (err) {
      failure = reason(err);
    }
    if (mine !== turn) return;
    const { scrollLeft, scrollTop } = element;
    picture = next;
    stage.replaceChildren(next ? next.img : problem(failure, { doc, api, host }));
    draw();
    element.scrollTo(scrollLeft, scrollTop);
  }

  element.addEventListener(
    'wheel',
    (event) => {
      if (!event.ctrlKey || !picture) return;
      event.preventDefault();
      // A notch of a wheel is 100, a touchpad sends many small ones.
      const amount = Math.max(-120, Math.min(120, event.deltaY));
      zoomTo(scale() * Math.exp(-amount * 0.002), { x: event.clientX, y: event.clientY });
    },
    { passive: false },
  );

  element.addEventListener('keydown', (event) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const act = { '+': () => step(1), '=': () => step(1), '-': () => step(-1), 0: () => zoomTo(null), 1: () => zoomTo(1) }[
      event.key
    ];
    if (!act) return;
    event.preventDefault();
    act();
  });

  let drag = null;
  element.addEventListener('pointerdown', (event) => {
    if (event.button !== 0 || !stage.contains(event.target) || !element.classList.contains('pannable')) return;
    drag = { x: event.clientX + element.scrollLeft, y: event.clientY + element.scrollTop };
    element.setPointerCapture(event.pointerId);
    element.classList.add('panning');
  });
  element.addEventListener('pointermove', (event) => {
    if (!drag) return;
    element.scrollTo(drag.x - event.clientX, drag.y - event.clientY);
  });
  const drop = () => {
    drag = null;
    element.classList.remove('panning');
  };
  element.addEventListener('pointerup', drop);
  element.addEventListener('pointercancel', drop);

  const observer = new ResizeObserver(() => draw());
  observer.observe(element);
  draw();
  load();

  return {
    element,
    tools: [size, smaller, percent, larger, fit],
    update() {
      if (doc.stamp !== shown) load();
    },
    focus: () => element.focus({ preventScroll: true }),
    destroy() {
      turn++;
      observer.disconnect();
      element.replaceChildren();
    },
  };
}

/** A `data:` address: the page isn't allowed to load `blob:` ones. */
function dataUrl(bytes, type) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(new Blob([bytes], { type }));
  });
}

/** The picture in the last commit next to the one there is now. */
export function createImageCompare({ doc, api, host }) {
  const element = el('div', 'image-compare');
  element.tabIndex = 0;
  const pair = el('div', 'image-pair');
  element.append(pair);

  const side = (title) => {
    const figure = el('figure', 'image-side');
    const caption = el('figcaption', 'image-caption');
    const size = el('span', 'media-size');
    const box = el('div', 'image-box');
    caption.append(el('span', '', title), size);
    figure.append(caption, box);
    pair.append(figure);
    return { size, box };
  };
  const committed = side('Last commit');
  const current = side('Now');
  let turn = 0;

  /** `url()`: a promise of the picture's address, or null when there's none. */
  async function fill({ size, box }, mine, url, missing) {
    let next;
    let label = '';
    try {
      const address = await url();
      if (address) {
        const picture = await loadPicture(address, doc.path);
        next = picture.img;
        label = pixels(picture);
      } else {
        next = el('p', 'image-missing', missing);
      }
    } catch (err) {
      next = el('p', 'image-missing', reason(err));
    }
    if (mine !== turn) return;
    size.textContent = label;
    box.replaceChildren(next);
  }

  function load() {
    const mine = ++turn;
    fill(
      committed,
      mine,
      async () => {
        const bytes = await api.fileCommittedBytes(doc.dir, doc.path);
        if (!bytes?.byteLength) return null;
        return dataUrl(bytes, PICTURE_TYPES[extension(doc.path)] ?? 'application/octet-stream');
      },
      "It isn't in the last commit.",
    );
    fill(current, mine, () => api.fileUrl(doc.dir, doc.path, doc.stamp), "It isn't there anymore.");
  }
  load();

  return {
    element,
    tools: [],
    update: load,
    focus: () => element.focus({ preventScroll: true }),
    destroy() {
      turn++;
      element.replaceChildren();
    },
  };
}

// ---------------------------------------------------------------------------
// PDF

/** The web view's own PDF viewer, in a frame. */
export function createPdf({ doc, api, host }) {
  const element = el('div', 'media-view');
  let shown = null;
  let turn = 0;

  async function load() {
    const mine = ++turn;
    shown = doc.stamp;
    if (!navigator.pdfViewerEnabled) {
      element.replaceChildren(problem("PDFs can't be shown here.", { doc, api, host }));
      return;
    }
    try {
      // It has a frame without a sandbox, which the PDF viewer can't do without. So nothing else may get in.
      const url = await api.fileUrl(doc.dir, doc.path, doc.stamp, { pdf: true });
      if (mine !== turn) return;
      // A new frame each time: another address in the same one would be a step to go back to.
      const frame = el('iframe', 'pdf-frame');
      frame.title = doc.name;
      frame.src = `${url}#view=FitH`;
      element.replaceChildren(frame);
    } catch (err) {
      if (mine === turn) element.replaceChildren(problem(reason(err), { doc, api, host }));
    }
  }
  load();

  return {
    element,
    tools: [],
    update() {
      if (doc.stamp !== shown) load();
    },
    focus: () => element.firstElementChild?.focus(),
    destroy() {
      turn++;
      element.replaceChildren();
    },
  };
}

// ---------------------------------------------------------------------------
// Sound and video

const SOUNDS = new Set(['mp3', 'wav', 'ogg', 'oga', 'opus', 'm4a', 'aac', 'flac', 'weba']);

/** The browser's own player. It starts only when the user presses play. */
export function createMedia({ doc, api, host }) {
  const sound = SOUNDS.has(extension(doc.path));
  const element = el('div', `media-view ${sound ? 'sound' : 'video'}`);
  const player = document.createElement(sound ? 'audio' : 'video');
  player.controls = true;
  player.preload = 'metadata';
  // No casting (it looks for devices on the network), and the file is already on this disk.
  player.disableRemotePlayback = true;
  player.setAttribute('controlslist', 'nodownload noremoteplayback');
  player.setAttribute('aria-label', doc.name);

  let shown = null; // the stamp of what's loaded
  let turn = 0;
  let gone = false;

  const playing = () => Boolean(player.currentSrc) && !player.paused && !player.ended && !player.error;

  function show() {
    const content = sound ? [el('p', 'sound-name', doc.name), player] : [player];
    if (!element.contains(player)) element.replaceChildren(...content);
  }

  function fail(text) {
    player.pause();
    element.replaceChildren(problem(text, { doc, api, host }));
  }

  async function load() {
    if (gone || shown === doc.stamp || playing()) return;
    const mine = ++turn;
    const stamp = doc.stamp;
    let url;
    try {
      url = await api.fileUrl(doc.dir, doc.path, stamp);
    } catch (err) {
      if (mine === turn) fail(reason(err));
      return;
    }
    // Pressed play meanwhile: the next stop loads it.
    if (mine !== turn || playing()) return;
    const at = player.ended ? 0 : player.currentTime;
    shown = stamp;
    show();
    player.src = url;
    if (at > 0) {
      player.addEventListener('loadedmetadata', () => (player.currentTime = Math.min(at, player.duration || at)), {
        once: true,
      });
    }
  }

  // A version that came while it was playing.
  player.addEventListener('pause', load);
  player.addEventListener('ended', load);
  player.addEventListener('error', () => {
    if (gone || !player.error) return;
    // It may have been replaced under the player: then the new one deserves a try.
    if (shown !== doc.stamp) load();
    else fail(sound ? "This sound can't be played here." : "This video can't be played here.");
  });
  load();

  return {
    element,
    tools: [],
    update: load,
    focus: () => player.focus({ preventScroll: true }),
    destroy() {
      gone = true;
      turn++;
      player.pause();
      // Without this the file stays open, and Windows won't let anyone replace it.
      player.removeAttribute('src');
      player.load();
      element.replaceChildren();
    },
  };
}

// ---------------------------------------------------------------------------
// An HTML file as a page
//
// What keeps the page from doing anything is the frame: `sandbox` without a single permission,
// and the content security policy, ours in the page on top of the window's. Taking things out
// is for what those two don't cover (looking up the host of a link, a redirect), and so that a
// page whose script is gone doesn't look like it should work.

const MAX_FILES = 200; // pictures and stylesheets of one page
const MAX_IMPORTS = 5; // stylesheets that import stylesheets that...

/** Taken out, and worth telling the user. */
const ACTIVE = new Set(['script', 'iframe', 'frame', 'frameset', 'object', 'embed', 'applet', 'portal', 'fencedframe']);
/**
 * Taken out quietly. A `template` can turn into live content when it's parsed (a declarative
 * shadow root), and sound and video aren't part of a page here.
 */
const PASSIVE = new Set(['base', 'link', 'template', 'audio', 'video', 'source', 'track', 'param']);
/** Attributes that load something... */
const LOADING = new Set(['src', 'srcset', 'href', 'xlink:href', 'background', 'poster', 'data']);
/** ...and all with an address, or that act on one. */
const ADDRESSES = new Set(
  ('src srcset href xlink:href background poster data action formaction ping codebase archive manifest longdesc ' +
    'cite profile lowsrc dynsrc imagesrcset srcdoc attributionsrc target autofocus').split(' '),
);

// A page can name its elements after what we'd call on them (<form><input name="remove">), and
// then finds its own element there. So these come from the prototypes.
const { getAttribute, setAttribute, removeAttribute, getAttributeNames, remove } = Element.prototype;
const nameOf = Object.getOwnPropertyDescriptor(Element.prototype, 'localName').get;
const elementsOf = (dom) => [...Document.prototype.querySelectorAll.call(dom, '*')];
const parse = (html) => new DOMParser().parseFromString(html, 'text/html');

const isPicture = (address) => /^data:image\//i.test(address);
const isInside = (address) => address.startsWith('#');

/**
 * Takes out of `dom` whatever runs, loads, submits or leads elsewhere. `ours`: the addresses we
 * put in. Returns whether something was there that the user may miss.
 */
function strip(dom, ours) {
  let missed = false;
  for (const node of elementsOf(dom)) {
    const tag = nameOf.call(node);
    const names = getAttributeNames.call(node);
    // <set attributeName="href"> gives a link its address back.
    const animates = /href/i.test(getAttribute.call(node, 'attributeName') ?? '');
    if (ACTIVE.has(tag) || PASSIVE.has(tag) || animates || (tag === 'meta' && names.includes('http-equiv'))) {
      missed ||= ACTIVE.has(tag);
      remove.call(node);
      continue;
    }
    for (const name of names) {
      const lower = name.toLowerCase();
      const value = (getAttribute.call(node, name) ?? '').trim();
      if (lower.startsWith('on')) {
        missed = true;
      } else if (!ADDRESSES.has(lower)) {
        continue;
      } else if (tag !== 'a' && tag !== 'area') {
        if (ours.has(value) || (isPicture(value) && lower !== 'srcset') || (isInside(value) && lower.endsWith('href'))) continue;
        // Addresses of the directory were replaced by ours before this.
        if (LOADING.has(lower) && /^(?:[a-z][a-z0-9+.-]*:|[\\/]{2})/i.test(value)) missed = true;
      } else if (lower.endsWith('href')) {
        if (/^javascript:/i.test(value)) missed = true;
        // It still looks like a link.
        setAttribute.call(node, 'data-link', '');
      }
      removeAttribute.call(node, name);
    }
  }
  return missed;
}

/** The path in the directory that `address` means in the file `from`, or null when it leads elsewhere. */
export function localPath(from, address) {
  const text = address.replace(/[\t\n\r]/g, '').trim();
  if (/^(?:$|[?#]|[a-z][a-z0-9+.-]*:|[\\/]{2})/i.test(text)) return null;
  let path = text.replace(/[?#].*$/s, '').replaceAll('\\', '/');
  try {
    path = decodeURIComponent(path);
  } catch {
    // A stray % is part of the name.
  }
  return resolvePath(from, path) || null;
}

/** String.replace with a function that takes its time. */
async function replaceEach(text, pattern, change) {
  let out = '';
  let at = 0;
  for (const match of text.matchAll(pattern)) {
    out += text.slice(at, match.index) + (await change(match));
    at = match.index + match[0].length;
  }
  return out + text.slice(at);
}

const CSS_COMMENT = /\/\*[\s\S]*?(?:\*\/|$)/g;
const CSS_URL = /url\(\s*(?:"([^"]*)"|'([^']*)'|([^"')\s]*))\s*\)/gi;
const CSS_IMPORT = /@import\s+(?:url\(\s*)?(?:"([^"]*)"|'([^']*)'|([^"')\s;]+))\s*\)?([^;]*)(?:;|$)/gi;

/** The page as HTML that is only to look at: { html, missed }. */
async function staticPage({ doc, api }) {
  const ours = new Set();
  const known = new Map(); // path -> a promise of its address, null when it can't be had
  let missed = false;
  let files = 0;

  const picture = (from, address) => {
    if (isPicture(address.trim())) return address.trim();
    const path = localPath(from, address);
    if (!path) {
      if (address.trim()) missed = true;
      return null;
    }
    if (!known.has(path)) {
      const url = files++ < MAX_FILES ? api.fileUrl(doc.dir, path, doc.stamp).catch(() => null) : null;
      known.set(path, url);
    }
    return known.get(path);
  };

  const styles = async (from, text, depth = 0) => {
    let css = text.replace(CSS_COMMENT, '');
    css = await replaceEach(css, CSS_IMPORT, async ([, double, single, bare, media]) => {
      const inner = await sheet(from, double ?? single ?? bare, depth + 1);
      return media.trim() && inner ? `@media ${media.trim()} {${inner}}` : inner;
    });
    css = await replaceEach(css, CSS_URL, async ([whole, double, single, bare]) => {
      const address = (double ?? single ?? bare).trim();
      if (isInside(address) || /^data:/i.test(address) || ours.has(address)) return whole;
      // Fonts of the directory aren't loaded; their page falls back to another.
      if (localPath(from, address) && !PICTURE_TYPES[extension(localPath(from, address))]) return 'url("data:,")';
      const url = await picture(from, address);
      if (!url) return 'url("data:,")';
      const safe = url.replace(/["\\\n]/g, encodeURIComponent);
      ours.add(safe);
      return `url("${safe}")`;
    });
    // A stylesheet can't end the <style> it's put in.
    return css.replace(/<\//g, '<\\/');
  };

  const sheet = async (from, address, depth = 0) => {
    const path = localPath(from, address);
    if (!path) missed = true;
    if (!path || depth > MAX_IMPORTS || files++ >= MAX_FILES) return '';
    const file = await api.fileRead(doc.dir, path).catch(() => null);
    return file?.text ? styles(path, file.text, depth) : '';
  };

  let dom = parse(doc.text ?? '');
  for (const node of elementsOf(dom)) {
    const tag = nameOf.call(node);
    const inline = getAttribute.call(node, 'style');
    if (inline) setAttribute.call(node, 'style', await styles(doc.path, inline));
    if (tag === 'style') {
      node.textContent = await styles(doc.path, node.textContent);
    } else if (tag === 'link' && /^\s*stylesheet\s*$/i.test(getAttribute.call(node, 'rel') ?? '')) {
      const style = el('style', '', await sheet(doc.path, getAttribute.call(node, 'href') ?? ''));
      const media = getAttribute.call(node, 'media');
      if (media) setAttribute.call(style, 'media', media);
      node.replaceWith(style);
    } else {
      const names = { img: ['src'], input: ['src'], image: ['href', 'xlink:href'], feImage: ['href', 'xlink:href'] }[tag] ?? [];
      for (const name of [...names, 'background']) {
        const address = getAttribute.call(node, name);
        if (address === null) continue;
        const url = await picture(doc.path, address);
        if (url) {
          ours.add(url);
          setAttribute.call(node, name, url);
        } else {
          removeAttribute.call(node, name);
        }
      }
    }
  }

  // Written out and read again, a page can come out as another one than was checked. So it's
  // checked until that makes no difference anymore.
  let html = '';
  for (let pass = 0; ; pass++) {
    if (pass > 9) throw new Error("This page can't be shown. Look at it as text.");
    missed = strip(dom, ours) || missed;
    const next = elementsOf(dom)[0].outerHTML;
    if (next === html) break;
    html = next;
    dom = parse(`<!DOCTYPE html>${html}`);
  }

  // These pictures and no others, whatever an address in the CSS turns out to be.
  const sources = [...ours].filter((url) => !isPicture(url)).map((url) => {
    const { href } = new URL(url, location.href);
    return href.replace(/[?#].*$/, '').replace(/[;,]/g, encodeURIComponent);
  });
  const policy = `default-src 'none'; img-src data: ${sources.join(' ')}; style-src 'unsafe-inline'; font-src data:; form-action 'none'; base-uri 'none'`;
  const rule = (name, content) => {
    const meta = el('meta');
    meta.setAttribute('http-equiv', name);
    meta.setAttribute('content', content);
    return meta;
  };
  const look = el('style', '', ':where([data-link]) { color: -webkit-link; text-decoration: underline; }');
  const head = elementsOf(dom).find((node) => nameOf.call(node) === 'head');
  head.prepend(rule('Content-Security-Policy', policy), rule('x-dns-prefetch-control', 'off'), look);
  return { html: `<!DOCTYPE html>${elementsOf(dom)[0].outerHTML}`, missed };
}

/** An HTML file the way it looks, without anything it could do. */
export function createHtmlPage({ doc, api, host }) {
  const element = el('div', 'media-view page');
  const frames = el('div', 'page-frames');
  const note = el('p', 'page-note', 'Scripts and remote content are off.');
  note.hidden = true;
  element.append(frames, note);

  let turn = 0;
  let html = null; // what's on screen
  let frame = null;

  async function load() {
    const mine = ++turn;
    let page;
    try {
      page = await staticPage({ doc, api });
    } catch (err) {
      if (mine !== turn) return;
      html = null;
      frame = null;
      note.hidden = true;
      frames.replaceChildren(problem(reason(err), { doc, api, host }));
      return;
    }
    if (mine !== turn || page.html === html) return;
    html = page.html;
    note.hidden = !page.missed;
    // The new version loads behind the old one, so there's no white flash in between. Its scroll
    // position is out of reach: that's the sandbox.
    const next = el('iframe', 'page-frame');
    next.setAttribute('sandbox', '');
    next.referrerPolicy = 'no-referrer';
    next.title = doc.name;
    next.srcdoc = html;
    frame = next;
    next.addEventListener('load', () => {
      if (frame !== next) return;
      // One by one: moving the new frame would load it again.
      for (const old of [...frames.children]) if (old !== next) old.remove();
    });
    frames.prepend(next);
  }
  load();

  return {
    element,
    tools: [],
    update: load,
    focus: () => frame?.focus(),
    destroy() {
      turn++;
      frame = null;
      element.replaceChildren();
    },
  };
}
