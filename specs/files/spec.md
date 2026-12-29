# Files: browse, read and edit next to the terminal

Status: shipped
Milestone: none (after M2.6, before M3)
Written: 2026-12-25

Agreed in advance: the user asked for Orca's [editor](https://orca.dev/docs/editing/monaco), [Markdown](https://orca.dev/docs/editing/markdown), [viewers](https://orca.dev/docs/editing/viewers) and [file explorer](https://orca.dev/docs/editing/file-explorer) to be built with the recommended choice for every open question, without being asked. They haven't read this page yet, so the choices under **Decisions** are the ones to look at first.

## Problem

A CLI writes files, and to read one, fix a typo in it or look at the image it made you leave for another program. The review panel shows what changed, but not the rest of the file, and nothing at all outside a repository.

## What you get

**Files** (Ctrl+Shift+E), a view in the panel next to the terminal: the directory of the tab you're in as a tree that keeps up with the CLI, and the file you click under it or beside it. Code opens in an editor that saves by itself and never writes over what a CLI changed meanwhile. Markdown opens as a page, and images, PDFs, sound, video, HTML, CSV files and notebooks open as what they are.

## Behaviors

All in the **window**.

### The tree

- **B1.** Files is the panel's first view. Ctrl+Shift+E or its title bar button opens the panel there, and closes it when it is already there. It shows the active tab's directory, else the selected workspace's, whether or not that is in a repository. Ctrl+Shift+G does the same for the review views.
- **B2.** Directories come first, then files, in natural order without regard to case: `file2` before `file10`. `.git` isn't listed.
- **B3.** A directory is read when it's opened. Of a very big one, the first 2000 entries are listed, and a last row says there are more. One that can't be read says why, and the rest of the tree still works.
- **B4.** A chain of directories that each hold only one directory is one row (`src/main/java`). The ⋯ menu turns that off.
- **B5.** The tree refreshes by itself: files a CLI makes, renames or deletes show up within a few seconds, and open directories, the selection and the scroll position stay. A click counts even if the tree, or the list of open documents, changes while the button is down.
- **B6.** Names are colored by what git knows: new, modified, staged, conflicted, ignored. A closed directory shows that something in it changed.
- **B7.** New file, new folder, rename (F2) and move (drag onto a directory) work in the tree. Nothing is ever overwritten: a taken or impossible name is refused, and the reason is shown.
- **B8.** Delete asks first, then moves to the Recycle Bin (Trash).
- **B9.** Files dropped from Explorer onto the tree are copied there, up to 25 MB each. Taken names are refused, not overwritten. Directories aren't copied, and it says so.
- **B10.** A right-click offers what fits the row: new file, new folder, rename, delete, copy path, copy relative path, reveal in File Explorer, find in folder, stage, unstage, discard.

- **B44.** (Added 2026-12-27.) Ctrl+C or **Copy** puts the selected file or directory on the clipboard, and Ctrl+V or **Paste** copies what's there into the selected directory, or the one of the selected file. On Windows it's the system's clipboard, so it works with File Explorer in both directions, with several files, whole directories and any size. A taken name becomes `notes copy.txt`, then `notes copy 2.txt`. A directory pasted onto itself lands next to it; into itself is refused. A CLI's login is never copied, on its own or with a directory it's in, links are left out, and a message names what wasn't copied. Nothing is pasted into a CLI's own directory or `.git`.

### Finding

- **B11.** Typing in the filter lists the files whose path matches, from the whole directory and not only the opened parts, without the ones git ignores.
- **B12.** Ctrl+Enter (or the switch) searches in the files instead, as plain text or as a regular expression, with or without case, in everything or one directory. A click opens the file at that line. Too many results are cut, and it says so.

### What it won't open

- **B13.** Nothing outside the directory can be read or changed: absolute paths, `..` and links that lead out are refused.
- **B14.** A CLI's login files are never read: they can't be opened, searched, found by name or previewed. Everything else in a CLI's own config directory (`~/.claude`, a profile's directory, the one its own variable names, also when a profile sets that variable) can be read, not changed: not discarded either, nor moved or deleted with a directory it's in. The review panel keeps to the same: no diff shows a login, whether it's uncommitted, staged or committed, and Discard does nothing if one of the files is a CLI's own.

### Text

- **B15.** A click opens a document in the panel. Open documents are listed above it, per directory; × or a middle click closes one. The terminals keep running, and nothing is typed into them.
- **B16.** Code is colored by file name, with line numbers, find (Ctrl+F), multiple cursors (Ctrl+D) and folding. The text has the size and font of the terminal.
- **B17.** Edits are saved by themselves: a second after the last key, when the editor loses the focus, on Ctrl+S, and before the document or the window closes.
- **B18.** A save first checks that the file is still the one that was read. If something else changed or deleted it, nothing is written, and a banner offers **Compare**, **Reload**, **Keep my edits** (saving waits) and **Overwrite**.
- **B19.** A document without edits follows the file when it changes on disk, and the cursor stays.
- **B20.** Saving changes only what was typed: the line endings, the byte order mark and the last line stay as they were. A file that mixes line endings is read-only until the user agrees to make them the same. **Add a final newline** is a setting, off at first.
- **B21.** A new file gets CRLF on Windows and LF elsewhere; shell scripts always get LF.
- **B22.** A file that isn't UTF-8 opens read-only. One that isn't text, or is over 10 MB, isn't opened as text or as a page made from its text, and it says so.
- **B23.** Word wrap (Alt+Z), the minimap and the final newline are switched in the ⋯ menu and remembered.
- **B24.** JSON is checked while typing. No schema is fetched.

### What git knows about a document

- **B25.** **Changes** shows the document next to the last commit, still editable, and goes back to the same place. For an image it shows both pictures.
- **B26.** The line under the editor names the commit that last changed the cursor's line, its author and age. A click opens it in History.
- **B27.** The Changes view of the review panel can open the file it shows.
- **B28.** Lines selected in a document's text can get a review comment, which **Copy review** includes like the others. That needs a repository, like the review itself.

### Markdown

- **B29.** Markdown opens as a page: headings, lists, tasks, tables, colored code, callouts (`> [!NOTE]`), `<details>`, front matter. Ctrl+Shift+M or the switch shows it as text and back; the last choice is the default for the next file. Over 600 KB it opens as text.
- **B30.** Double-clicking a block edits its Markdown in place. Ctrl+Enter or clicking elsewhere saves it, Esc doesn't. Only that block's lines change in the file. A click on a task ticks it. Ctrl+Z takes these edits back, until something else changes the file.
- **B31.** A block can be added from a menu: heading, list, tasks, table, code, callout, toggle, Mermaid diagram.
- **B32.** A table of contents lists the headings, and a click goes there. Front matter can be hidden.
- **B33.** Images from the directory are shown. Remote ones aren't loaded: their address is shown. A link to a file opens it as a document, a link to a heading goes there, also in another file, and a web link is copied, not opened.
- **B34.** HTML in Markdown shows only harmless tags (`details`, `img`, `kbd`, `br`, ...). Scripts, styles, frames and event handlers are dropped.
- **B35.** ` ```mermaid ` blocks and `.mmd` files show their diagram, with zoom and pan for the files. A wrong one shows the error and its source.

### Other files

- **B36.** Images (png, jpg, gif, webp, svg, bmp, ico, avif) fit the panel, with zoom and their size in pixels.
- **B37.** PDFs open in the web view's own viewer. A file that is only named `.pdf` isn't shown. (Added 2026-12-29.) A click on a web link in one never replaces the window: it opens the menu of a web address in the output, with all of it, to open in the browser or copy. Any other kind of address isn't opened, and the status bar says so.
- **B38.** Sound and video play with the usual controls, without loading the whole file first. One that can't be played says so.
- **B39.** HTML opens as text; **Page** shows it without scripts, forms or network, with the images and stylesheets of the directory.
- **B40.** CSV and TSV files open as a table. The delimiter is recognized, or picked. Cells can be edited and rows and columns added or removed, which changes only those bytes: quoting, line endings and byte order mark stay. Sorting and filtering are only for looking. Several cells can be copied, pasted and emptied at once, which is one write. Ctrl+Z takes an edit back, as on a page. From 1 MB on it is read-only and loads as it scrolls; from 200 MB on it isn't shown.
- **B41.** Notebooks show their cells and saved outputs. They aren't run.

### Always

- **B42.** Closing the window saves first. If a document can't be saved, it asks.
- **B43.** Nothing in Files writes to a session, runs a file, or goes online.

## Hard rules

| Rule | Here |
|---|---|
| Wrap, never rewrite | An editor for the user's files. It knows nothing about what a CLI is doing |
| No credentials, no secrets stored or logged | Adapters name each CLI's login files, and the core refuses them for every operation, search included (B14). File contents are never logged; paths aren't logged either |
| Nothing typed into a session | Copy path fills the clipboard. No "send to CLI", no dropping paths into a terminal |
| No network | Remote images, web fonts and schemas aren't loaded. Web links are copied; one in a PDF is shown first, and opens in the user's browser when they pick that. The web view itself can't reach any host |
| Tool files: read-only, or backup + merge + dry run | A CLI's own config directory is read-only here; `sync` stays the only thing that writes there |
| Git: a repository changes only on a click, nothing forced | Status, search, blame and old versions are reads without locks. Stage, unstage and discard are the review panel's own, from a click, and discard asks |

## Decisions

- **In the panel, not in the tab bar.** Tabs hold sessions, and the point is to see the file *and* the terminal. The panel can take the whole width.
- **Markdown by block**: [markdown-blocks](../decisions/markdown-blocks.md). **Monaco 0.52.2**: [vendored-editor](../decisions/vendored-editor.md).
- **Settings in the window's localStorage**, like the text size. A `config.toml` key would make an older cliws refuse the whole file.
- **Polling, not a file watcher**: the open directories and documents, with the panel's 3 second refresh and only while it's visible. No new dependency, and it works on network drives.
- **`git grep` for searching**, also outside a repository (`--no-index`). It's already required, fast, and knows what's ignored.
- **The Recycle Bin instead of deleting**, through Windows' own shell call (`windows-sys` is already here), `gio trash` on Linux and `trash` on macOS. The `trash` crate does the same but is no longer maintained.
- **Pictures, PDFs, sound and video through Tauri's asset protocol**, each file allowed on its own, when the user opens it or a page that shows it.

## Where it lives

- `src/files/`: `mod.rs`, `guard.rs` (`Root`: a directory, and what in it may be read or changed), `tree.rs` (listing, order, create, rename), `text.rs` (read, save, stamps, line endings), `search.rs` (names and contents), `table.rs` (CSV without touching other bytes), `remove.rs` (the Recycle Bin, reveal), `copy.rs` (copy and paste). `src/clipboard.rs`: the files on the clipboard.
- `src/git/`: `file.rs` (a file as committed, blame, what's ignored).
- `src/adapters/`: each adapter names its config directory and login files.
- `desktop/src/files.rs`: thin commands, reveal, asset scope.
- `desktop/ui/`: `files.js` (the view and the tree), `documents.js` (open documents, saving), `codeview.js` (Monaco), `markdown.js`, `diagram.js`, `notebook.js`, `media.js`, `tableview.js`, `files.css` and one stylesheet per viewer. `vendor/monaco`, `vendor/markdown-it`, `vendor/mermaid`.
- No new config or state keys.

## Test seams

| Seam | Covers |
|---|---|
| Core functions (`src/files`, temp directory) | B2, B3, B4, B7, B9, B10 (discard), B11, B13, B14, B18, B20, B21, B22, B37, B40, B44 |
| Adapter | B14 |
| Git (temp repository) | B6, B12, B25, B26 |
| End to end, window: browse, edit, conflict, organize, search | B1, B5 to B7, B8 (up to the question), B9 to B12, B14 to B23, B25 to B28, B42, B44 |
| End to end, window: a page, a table, pictures and the rest | B24 to B41 |

By hand: that a deleted file lands in the Recycle Bin (a test would leave one there on every run; the rest of B8 is tested), and that video plays smoothly.

## Out of scope

From the Orca pages, and why:

- **Broken rules**: public artifact links, web fonts, remote images, the SchemaStore and an HTML preview that browses the web (no network); sending notes or video frames to an agent and dropping files onto its prompt (nothing typed into a session).
- **Runs programs by itself**: format on save, notebook kernels, HTML scripts. Use a terminal.
- **Needs what we don't have**: SSH, WSL and paired hosts, downloads from them, go to definition, find references, outline and hover (no language servers).
- **Left for later**: Vim keys, inline blame beside every line, wiki links, typing straight into the rendered page (see the decision), cutting files (dragging moves them), sharing the clipboard with the file manager on Linux and macOS, opening Markdown from Explorer, remembering a PDF's zoom, the CLI and TUI.

## Open questions

None.
