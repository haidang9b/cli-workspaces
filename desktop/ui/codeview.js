// The code editor: Monaco (vendored), loaded the first time a text is shown.
// It's an editor and nothing more: no language services except the JSON checker,
// no links to follow, nothing fetched (see specs/decisions/vendored-editor.md).

import { el } from './reviewparts.js';
import { onTheme, theme } from './theme.js';

const BASE = new URL('vendor/monaco/vs', document.baseURI).href;
/** Monaco's name for each of the window's themes. One is on show at a time, for every editor. */
const THEMES = { dark: 'cliws', light: 'cliws-light' };
const themeName = () => THEMES[theme()];
const COLORIZE_LIMIT = 100_000; // characters; longer code on a page stays plain

/** Languages Monaco doesn't recognize by the file's name. */
const NAMES = [
  [/^\.(bashrc|bash_profile|bash_aliases|bash_logout|profile|zshrc|zshenv|zprofile|zlogin|kshrc|envrc)$/i, 'shell'],
  [/\.(zsh|ksh|bats|command)$/i, 'shell'],
  [/^\.env(\..+)?$|^\.(npmrc|editorconfig|gitconfig|gitmodules)$|\.(conf|cfg|service)$/i, 'ini'],
  [/^(cargo\.lock|poetry\.lock|uv\.lock)$|\.toml$/i, 'ini'],
  [/^(\.prettierrc|\.eslintrc|\.babelrc|\.swcrc)$|\.(jsonc|json5|webmanifest|code-workspace)$/i, 'json'],
  [/\.(qmd|rmd)$/i, 'markdown'],
  [/^(containerfile|dockerfile\..+)$/i, 'dockerfile'],
  [/\.(mts|cts)$/i, 'typescript'],
  [/\.(vue|svelte|astro)$/i, 'html'],
  [/\.(csproj|vbproj|fsproj|props|targets|xaml|resx|plist)$/i, 'xml'],
];
/** Config files that may have comments although JSON says no. */
const JSON_WITH_COMMENTS = /^(tsconfig|jsconfig)(\..+)?\.json$|\.(jsonc|json5|code-workspace)$|^\.(eslintrc|swcrc|babelrc)/i;

let loading = null;

function script(src) {
  return new Promise((resolve, reject) => {
    const node = document.createElement('script');
    node.src = src;
    node.onload = resolve;
    node.onerror = () => reject(new Error(`couldn't load ${src}`));
    document.head.append(node);
  });
}

/** Monaco, ready to use. */
export function loadMonaco() {
  loading ??= (async () => {
    await script(`${BASE}/loader.js`);
    // Its own way of starting a worker goes through a blob: URL, which the CSP refuses.
    window.MonacoEnvironment = {
      getWorker: (_id, label) => new Worker(`${BASE}/base/worker/workerMain.js`, { name: label }),
    };
    const amd = window.require;
    amd.config({ paths: { vs: BASE } });
    await new Promise((resolve, reject) => amd(['vs/editor/editor.main'], resolve, reject));
    setUp(window.monaco);
    return window.monaco;
  })();
  loading.catch(() => {
    loading = null; // try again next time
  });
  return loading;
}

function setUp(monaco) {
  // Work it stops when a text is closed ends as a promise nobody handles.
  window.addEventListener('unhandledrejection', (event) => {
    if (event.reason?.name === 'Canceled') event.preventDefault();
  });
  const { languages } = monaco;
  // These need workers we don't ship. The colors work without.
  for (const defaults of [
    languages.typescript.typescriptDefaults,
    languages.typescript.javascriptDefaults,
    languages.css.cssDefaults,
    languages.css.scssDefaults,
    languages.css.lessDefaults,
    languages.html.htmlDefaults,
    languages.html.handlebarDefaults,
    languages.html.razorDefaults,
  ]) {
    defaults.setModeConfiguration({});
  }
  languages.json.jsonDefaults.setDiagnosticsOptions({
    validate: true,
    enableSchemaRequest: false, // no network
    schemaValidation: 'ignore',
    comments: 'error',
    trailingCommas: 'error',
  });
  // The colors of theme.css.
  defineTheme(monaco, THEMES.dark, 'vs-dark', {
    clear: '#0f101300',
    text: '#dcdee3',
    faint: '#6f737e',
    accent: '#34c8b6',
    widget: '#1f2126',
    border: '#383b43',
    field: '#131417',
    line: '#ffffff08',
    added: '#4abd74',
    removed: '#f0616d',
  });
  defineTheme(monaco, THEMES.light, 'vs', {
    clear: '#ffffff00',
    text: '#24262d',
    faint: '#868a95',
    accent: '#0c7d70',
    widget: '#ffffff',
    border: '#cbcdd5',
    field: '#ffffff',
    line: '#14182408',
    added: '#1aa046',
    removed: '#dc3241',
  });
  monaco.editor.setTheme(themeName());
  onTheme(() => monaco.editor.setTheme(themeName()));
}

function defineTheme(monaco, name, base, { clear, text, faint, accent, widget, border, field, line, added, removed }) {
  monaco.editor.defineTheme(name, {
    base,
    inherit: true,
    rules: [],
    colors: {
      // Nothing behind the text: the panel's own background shows, also see-through.
      'editor.background': clear,
      'editorGutter.background': clear,
      'minimap.background': clear,
      'editor.foreground': text,
      'editorLineNumber.foreground': faint,
      'editorLineNumber.activeForeground': text,
      'editorCursor.foreground': accent,
      'editor.selectionBackground': `${accent}44`,
      'editor.inactiveSelectionBackground': `${accent}22`,
      'editor.lineHighlightBackground': line,
      'editor.lineHighlightBorder': '#00000000',
      'editorWidget.background': widget,
      'editorWidget.border': border,
      'editorHoverWidget.background': widget,
      'editorSuggestWidget.background': widget,
      'input.background': field,
      focusBorder: accent,
      // As in the review panel.
      'diffEditor.insertedLineBackground': `${added}1c`,
      'diffEditor.insertedTextBackground': `${added}40`,
      'diffEditor.removedLineBackground': `${removed}1c`,
      'diffEditor.removedTextBackground': `${removed}40`,
      'quickInput.background': widget,
    },
  });
}

/** The language of a file by its name, or undefined to let Monaco decide. */
function languageOf(name) {
  return NAMES.find(([pattern]) => pattern.test(name))?.[1];
}

/** Monaco's name for what people write after ``` ("js", "rs", "bash"). */
function languageNamed(monaco, name) {
  const wanted = name.toLowerCase();
  const known = monaco.languages
    .getLanguages()
    .find(
      (language) =>
        language.id === wanted ||
        language.aliases?.some((alias) => alias.toLowerCase() === wanted) ||
        language.extensions?.includes(`.${wanted}`),
    );
  return known?.id ?? { bash: 'shell', zsh: 'shell', console: 'shell', toml: 'ini', jsonc: 'json' }[wanted] ?? null;
}

/** Color the code in `node` in place. Never fails: it stays plain then. */
export async function colorize(node, language) {
  const text = node.textContent;
  if (!language || !text.trim() || text.length > COLORIZE_LIMIT) return;
  try {
    const monaco = await loadMonaco();
    const id = languageNamed(monaco, language);
    if (!id || node.textContent !== text) return;
    await monaco.editor.colorizeElement(node, { theme: themeName(), mimeType: id });
    // Monaco draws spaces as no-break spaces, which would end up in what people copy.
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) walker.currentNode.data = walker.currentNode.data.replaceAll('\u00a0', ' ');
  } catch (err) {
    console.warn('colorize', err);
  }
}

/**
 * One editor and one comparison, shared by all text documents. `on`:
 *   edited(doc), blurred(doc), cursor(doc, { line, column }), menu(doc, { x, y })
 */
export class CodeView {
  #on;
  #monaco = null;
  #editor = null;
  #diff = null;
  #comparison = null; // what the comparison shows, worked out by Monaco: { model: { original, modified }, dispose }
  #shown = null; // { doc, diff }
  #options;
  #seq = 0;
  #made = 0; // models, for names of their own

  constructor({ on, options }) {
    this.#on = on;
    this.#options = options;
    this.element = el('div', 'code-view');
    this.plain = el('div', 'code-host');
    this.compared = el('div', 'code-host');
    this.compared.hidden = true;
    this.element.append(this.plain, this.compared);
  }

  /** The editor on show. */
  get #current() {
    if (!this.#shown) return null;
    return this.#shown.diff ? this.#diff.getModifiedEditor() : this.#editor;
  }

  #settings() {
    const { fontSize, wordWrap, minimap } = this.#options;
    return {
      fontSize,
      fontFamily: getComputedStyle(document.documentElement).getPropertyValue('--font-mono').trim(),
      wordWrap: wordWrap ? 'on' : 'off',
      minimap: { enabled: minimap },
    };
  }

  setOptions(options) {
    Object.assign(this.#options, options);
    this.#editor?.updateOptions(this.#settings());
    this.#diff?.updateOptions(this.#settings());
  }

  #common() {
    return {
      ...this.#settings(),
      theme: themeName(),
      automaticLayout: true,
      contextmenu: false, // ours, see documents.js
      links: false,
      scrollBeyondLastLine: false,
      stickyScroll: { enabled: false },
      wordBasedSuggestions: 'off',
      dropIntoEditor: { enabled: false },
      unusualLineTerminators: 'off',
      unicodeHighlight: { ambiguousCharacters: false },
      padding: { top: 6, bottom: 12 },
      fixedOverflowWidgets: true,
      renderLineHighlight: 'line',
      lineNumbersMinChars: 4,
      smoothScrolling: false,
    };
  }

  #listen(editor) {
    const shown = () => this.#shown?.doc;
    editor.onDidBlurEditorWidget(() => shown() && this.#on.blurred(shown()));
    editor.onDidChangeCursorPosition(({ position }) => {
      if (shown()) this.#on.cursor(shown(), { line: position.lineNumber, column: position.column });
    });
    editor.onContextMenu(({ event }) => {
      event.preventDefault();
      if (shown()) this.#on.menu(shown(), { x: event.posx, y: event.posy });
    });
  }

  /**
   * The model of a document, made from its text the first time. A file open in two workspaces has two:
   * a shared one would pass the text of one off as what the other had read from the disk.
   */
  #modelFor(doc) {
    if (doc.model) return doc.model;
    const monaco = this.#monaco;
    const uri = monaco.Uri.file(doc.file).with({ query: String(++this.#made) });
    const model = monaco.editor.createModel(doc.content, languageOf(doc.name), uri);
    if (doc.eol !== 'mixed') this.#setEol(model, doc.eol);
    if (JSON_WITH_COMMENTS.test(doc.name)) monaco.editor.setModelLanguage(model, 'javascript');
    model.onDidChangeContent(() => this.#on.edited(doc));
    // The model has one kind of line ending: that alone is no edit.
    doc.savedVersion = doc.content === doc.base ? model.getAlternativeVersionId() : -1;
    doc.model = model;
    doc.content = null;
    return model;
  }

  #setEol(model, eol) {
    const { EndOfLineSequence } = this.#monaco.editor;
    model.setEOL(eol === 'crlf' ? EndOfLineSequence.CRLF : EndOfLineSequence.LF);
  }

  /**
   * Show a document. `original`: null, or the text to compare it with. `goTo`: { lineNumber, column } to go to.
   * Resolves to whether it's on show (another one may have been asked for meanwhile).
   */
  async show(doc, { original = null, goTo = null } = {}) {
    const seq = ++this.#seq;
    this.#monaco = await loadMonaco();
    if (seq !== this.#seq || doc.closed) return false;
    const model = this.#modelFor(doc);
    const diff = original !== null;
    const before = this.#shown;
    const position = before?.doc === doc ? this.#current?.getPosition() : null;
    if (before && !before.diff && before.doc.model && this.#editor) before.doc.viewState = this.#editor.saveViewState();
    this.#shown = { doc, diff };
    this.plain.hidden = diff;
    this.compared.hidden = !diff;
    const readOnly = { readOnly: Boolean(doc.locked), readOnlyMessage: { value: doc.locked ?? '' } };
    if (diff) {
      if (!this.#diff) {
        this.#diff = this.#monaco.editor.createDiffEditor(this.compared, {
          ...this.#common(),
          originalEditable: false,
          renderOverviewRuler: false,
          renderSideBySideInlineBreakpoint: 760,
          hideUnchangedRegions: { enabled: false },
        });
        this.#listen(this.#diff.getModifiedEditor());
      }
      const now = this.#comparison?.model;
      if (now?.original.getValue() !== original || now.modified !== model) {
        const left = this.#monaco.editor.createModel(original, model.getLanguageId());
        this.#compare(this.#diff.createViewModel({ original: left, modified: model }));
      }
      this.#diff.updateOptions(readOnly);
    } else {
      if (!this.#editor) {
        this.#editor = this.#monaco.editor.create(this.plain, { ...this.#common(), model: null });
        this.#listen(this.#editor);
      }
      if (this.#editor.getModel() !== model) {
        this.#editor.setModel(model);
        if (doc.viewState) this.#editor.restoreViewState(doc.viewState);
      }
      this.#editor.updateOptions(readOnly);
      // Let go of a comparison nobody sees.
      this.#compare(null);
    }
    const editor = this.#current;
    if (goTo) {
      editor.setPosition(goTo);
      editor.revealPositionInCenter(goTo);
    } else if (position && before.diff !== diff) {
      editor.setPosition(position);
      editor.revealPositionInCenterIfOutsideViewport(position);
    }
    const at = editor.getPosition() ?? { lineNumber: 1, column: 1 };
    this.#on.cursor(doc, { line: at.lineNumber, column: at.column });
    return true;
  }

  focus() {
    this.#current?.focus();
  }

  /** Another text for a document, changing only the part that differs, so the cursor stays. */
  replace(doc, text, eol = null) {
    const { model } = doc;
    if (eol && eol !== 'mixed' && eol !== 'none') this.#setEol(model, eol);
    const old = model.getValue();
    if (old === text) return;
    let start = 0;
    const shorter = Math.min(old.length, text.length);
    while (start < shorter && old[start] === text[start]) start++;
    let end = 0;
    while (end < shorter - start && old[old.length - 1 - end] === text[text.length - 1 - end]) end++;
    // Not between the halves of a line ending or of a character.
    const splits = (string, at) => /[\r\ud800-\udbff]/.test(string[at - 1] ?? '');
    if (splits(old, start) || splits(text, start)) start--;
    if (end && (splits(old, old.length - end) || splits(text, text.length - end))) end--;
    const from = model.getPositionAt(start);
    const to = model.getPositionAt(old.length - end);
    const range = new this.#monaco.Range(from.lineNumber, from.column, to.lineNumber, to.column);
    model.pushStackElement();
    model.pushEditOperations([], [{ range, text: text.slice(start, text.length - end) }], () => null);
    model.pushStackElement();
  }

  /** Add a line ending at the end if the last line has none. The cursor stays. */
  endWithNewline(doc) {
    const { model } = doc;
    const line = model.getLineCount();
    const column = model.getLineMaxColumn(line);
    if (column === 1) return;
    const range = new this.#monaco.Range(line, column, line, column);
    model.pushEditOperations([], [{ range, text: model.getEOL(), forceMoveMarkers: false }], () => null);
  }

  /** The lines selected in the editor, or the cursor's: [{ number, text }]. */
  selectedLines() {
    const editor = this.#current;
    const selection = editor?.getSelection();
    if (!selection) return [];
    const { startLineNumber: first, endLineNumber, endColumn } = selection;
    // A selection that ends at the start of a line doesn't include it.
    const last = endColumn === 1 && endLineNumber > first ? endLineNumber - 1 : endLineNumber;
    const model = editor.getModel();
    return Array.from({ length: last - first + 1 }, (_, i) => ({ number: first + i, text: model.getLineContent(first + i) }));
  }

  /** Run one of Monaco's commands. */
  run(id) {
    this.focus();
    this.#current?.trigger('menu', id, null);
  }

  /**
   * Show this comparison, or none, and let go of the one before it. Monaco keeps those it makes by itself, and goes on
   * working out what differs in texts that are gone.
   */
  #compare(next) {
    const before = this.#comparison;
    this.#comparison = next;
    this.#diff?.setModel(next);
    before?.dispose();
    before?.model.original.dispose();
  }

  /** Let go of a document's model: it's closed, or shown as something else. */
  drop(doc) {
    if (this.#shown?.doc === doc) {
      this.#seq++;
      this.#editor?.setModel(null);
      this.#compare(null);
      this.#shown = null;
    }
    const { model } = doc;
    doc.model = null;
    doc.viewState = null;
    model?.dispose();
  }
}
