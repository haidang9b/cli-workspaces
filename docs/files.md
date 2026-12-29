[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Browsing and editing files

![Files next to a terminal: the tree with git's colors, and a README shown as a page with tasks, a tip and a diagram](images/files.png)

**Files** shows the folder of the tab you're in, next to the terminal the AI CLI runs in. Open it with **Ctrl+Shift+E** or its button in the title bar. It follows you from tab to tab, works with or without git, and keeps up by itself while a CLI makes, changes and deletes files.

Drag its left edge to resize it, or press **<>** to give it the whole width. In a window that's wide enough, the terminals keep at least 80 columns next to it: what an AI CLI prints in a narrower terminal often keeps its short lines afterwards.

## Find a file

- **Browse** the tree. A name's color says what git knows: green **U** is new, green **S** staged, yellow **M** modified, red **!** has conflicts, and gray is ignored. A dot on a closed folder means something in it changed.
- **Type in the box** (Ctrl+P while you're in Files) to list the files whose path matches, from every folder.
- **From anywhere**, also from a terminal: **Ctrl+Shift+P**, a few letters of the name or the path, Enter. The box finds [tabs and workspaces](desktop-window.md) too; files come below them.
- **Search in the files** with Ctrl+Enter or the **Text** switch. **Aa** matches case, **.\*** is for regular expressions, and *Find in this folder* in a folder's menu narrows it down. Click a result to open the file at that line.
- **From the terminal:** Ctrl+click a path in its output, such as `src/main.rs:12:5`, `"main.py", line 12` or `main.ts(12,5)`, to open the file at that place. The path counts from the folder the terminal was started in, even after a `cd`, and the file has to be in there. Put a path with spaces in quotes. A CLI's login file is never a link.

The box, the search and Ctrl+Shift+P leave out what git ignores.

## Tidy up

Right-click for **New file**, **New folder**, **Copy** (Ctrl+C), **Paste** (Ctrl+V), **Rename** (F2), **Delete** (Del), **Copy path**, **Show in File Explorer**, and **Stage**, **Unstage** or **Discard**. Drag a file onto a folder to move it.

**Copy a file or a folder** with Ctrl+C, select the folder where you want it, and press Ctrl+V. On Windows this works together with File Explorer: copy there and paste here, or the other way round. Any number of files, whole folders, any size. Links in a folder are left out, and so are a CLI's login files; a message names what wasn't copied. On Linux and macOS, copy and paste work inside the window only.

You can also drop files from Explorer on the tree to copy them there (up to 25 MB each; not folders).

Nothing is ever overwritten. Pasting where the name is taken makes `notes copy.txt`, then `notes copy 2.txt`; everything else refuses a taken name. Deleted files go to the Recycle Bin.

## Edit

A click opens a file under the tree, or beside it when the panel is wide. Open files are listed above the text; close one with × or a middle click.

**It saves by itself**, a second after you stop typing. If a CLI changed the same file meanwhile, nothing is written over it. You choose:

| Button | What happens |
|---|---|
| **Compare** | Shows the version on disk next to yours |
| **Reload** | Takes the version on disk; your edits are gone |
| **Keep my edits** | They stay in the window, and aren't saved until you decide |
| **Overwrite** | Saves yours over the version on disk |

Files you haven't edited simply follow what's on disk.

Saving changes only what you typed: line endings and the like stay as they were. A file that mixes Windows and Unix line endings asks first. **⋯** has word wrap, the minimap, and a final newline when saving.

It's an editor, not an IDE: no completion from your code, no go to definition, no formatting on save.

## What changed, and who changed it

- **Changes** compares the file with the last commit, and you can keep editing. For a picture it shows both.
- The line at the bottom names the commit that last changed the line you're on. Click it to open the commit in History.
- *Comment on these lines* in the text's right-click menu adds a comment to your [review](review.md), if the folder is in a git repository. **Copy review** puts it on the clipboard with the others.

## Files that aren't code

| Files | How they show |
|---|---|
| Markdown | A page, with tasks, tables, callouts and Mermaid diagrams. **Double-click a block to edit it**, click a task to tick it. Ctrl+Shift+M switches between page and text |
| CSV, TSV | A table. Double-click a cell to edit; right-click for rows and columns. Paste or empty many cells at once. Sorting and filtering don't change the file. From 1 MB on it's only for reading |
| Images | Fit to the panel, with zoom |
| PDF, sound, video | The usual viewer and players |
| HTML | Text, or **Page** to see it without its scripts |
| Notebooks (`.ipynb`) | Cells and their saved outputs. They aren't run |
| Mermaid (`.mmd`) | The diagram, with zoom |

Nothing is loaded from the internet: a Markdown page shows the address of a remote picture instead of the picture, and a click on a web link copies it. A web link in a PDF shows its whole address first, to open in your browser or to copy.

While you're clicked into a PDF or an HTML page, keys go to that page. Click anywhere else to get the window's own shortcuts back.

## What it won't open

- Anything outside the tab's folder, including links that lead out of it.
- The CLIs' **login files**. They don't show up in a search either. The rest of a CLI's own folder (`~/.claude` and the like) can be read and copied, but not changed, moved or deleted.
- A web page that only calls itself a PDF.
- As text: files over 10 MB, and files that aren't text. A text file that isn't UTF-8 opens read-only.

## Keys

| Key | Does |
|---|---|
| Ctrl+Shift+E | Show / hide Files |
| Ctrl+P | Find a file by name (when you're in Files) |
| Ctrl+Shift+P | Find a file by name from anywhere, also a tab or a workspace |
| Ctrl+Enter in the box | Search in the files |
| ↑ ↓ ← → / Enter | Move in the tree / open |
| Ctrl+C / Ctrl+V | Copy the file or folder / paste into the selected folder |
| F2 / Del | Rename / delete |
| Ctrl+S | Save now |
| Ctrl+Z / Ctrl+Y | Take the last edit back / make it again, also on pages and in tables |
| Ctrl+F | Find in the file |
| Ctrl+D | Select the next same word, to edit both |
| Alt+Z | Word wrap |
| Ctrl+Shift+M | Page or text |
| F1 | All the editor's commands |
