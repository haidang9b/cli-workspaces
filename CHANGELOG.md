# Changelog

cliws and cliws-app share one version, set once in the root `Cargo.toml`
(`[workspace.package] version`). `cliws --version` and the window (point at its
name in the title bar) show it, plus the git commit the build came from
(`0.2.0 (15a8575)`, with `-dirty` when built from uncommitted changes).

Until 1.0, each milestone bumps the minor version (M3 session history will be
0.3.0); fixes in between bump the patch version.

Each version is released on GitHub with a Windows build, and its section here
becomes the release notes, so write entries for people using the app. A
version's heading says `(unreleased)` until the day it's released, then that
date: `## 0.3.0 (2027-01-20)`. How to release: CLAUDE.md, Versioning.

## 0.3.4 (unreleased)

- **A link in a PDF no longer takes over the window.** A click on one opened the
  site in place of the whole app, and going back ended everything that ran in
  your tabs. Now the window stays, and a small menu shows the whole address, to
  open in your browser or to copy, as for an address in a terminal. Nothing goes
  online before you pick.

## 0.3.3 (2026-12-29)

- **Copy and paste files in Files.** Ctrl+C on a file or a folder in the tree,
  Ctrl+V in the folder where you want it, or **Copy** and **Paste** in the
  right-click menu. On Windows it's the clipboard you share with File Explorer:
  copy there and paste here, whole folders and files of any size, or the other
  way round. A name that's taken becomes `notes copy.txt`; nothing is replaced.
  A CLI's login files are never copied, and it says so.
- **A tab you've looked at stays quiet until it has something new.** The ● came
  back, and the taskbar counted the tab again, when you left it and its program
  only drew the same screen once more, and three minutes later when Claude Code
  wrote its recap. Now only a new line on the screen counts, or the bell.
- **The status bar says which tabs are waiting**, with their workspace:
  `2 waiting for you  api: dev server, docs: claude`. The first one is where a
  click takes you, and pointing at it lists them all.

## 0.3.2 (2026-12-26)

- **Only one row of the sidebar is selected at a time.** After a click on an open
  tab there, making a workspace or a folder, or dragging one somewhere else, left
  the tab selected too. Delete could then ask to end the tab's session instead of
  removing the workspace you had just made.
- **The mouse wheel scrolls the tab bar** when there are more tabs than fit.
  It did nothing there. The same goes for the open files in the Files view.
- **Files and the review panel leave the terminals at least 80 columns** when you
  drag them wide, if the window has room for that. They could squeeze a terminal
  to about 25, and what an AI CLI prints in one that narrow keeps its short lines
  after the panel is closed. **<>** still gives the panel the whole width.

## 0.3.1 (2026-12-26)

- **The desktop window has a new look.** The title bar, sidebar and status bar
  are one quiet frame, and the terminals are cards on it. Color now says
  something: a workspace's icon, what is chosen, a session that waits (amber),
  how something went. Small text is easier to read.
- **A light theme.** Settings > Theme: dark, light, or as Windows is set. The
  terminals, the editor and the diagrams follow. Dark is still what you get
  until you choose.
- **Your open tabs are in the sidebar**, each under its workspace, with what
  runs in it and whether it waits for you. Click one to go there. The status
  bar says how many sessions wait; a click takes you to the next one.
- **Everything the window can do is in one box.** Press Ctrl+Shift+P, or click
  the middle of the title bar, and type `>`: split a tab, switch the theme, open
  Settings and so on, each with its key. Ctrl+Shift+/ lists all keys.
- **A new session where you are takes one step.** Ctrl+Shift+T and Enter opens
  another shell in the folder of the tab you're in. Your CLIs and saved
  commands are in the same list, and other folders and workspaces below it.
- **The start screen has things to click**: the workspaces you used last, and
  what to do next.
- **The sidebar can be wider or narrower**: drag its edge.
- What goes wrong shows in a card that you can close, instead of a line that is
  gone after a few seconds.
- Typing a color that isn't one in Settings no longer moves the buttons away
  just as you click one.
- Moved: the button that hides the workspaces is now at the left of the title
  bar, and the version is in the tooltip of the window's name.

## 0.3.0 (2026-12-26)

- **Find a past conversation**: `cliws history` lists the sessions Claude Code
  saved, the most recently used first, with title, age and folder on disk.
  Add words to search titles, first prompts and paths, `--project .` for one
  folder on disk, or `--json` for scripts. It only reads.
  Guide: `docs/history.md`.
- **Go on with one**: `cliws resume 7d1f` starts Claude Code's own resume in the
  folder on disk that conversation belongs to, wherever you are. The start of
  its id is enough. When something is missing, it says what and starts nothing,
  and it asks first when the conversation may still be running somewhere.
- **Get your tabs back.** The window remembers which tabs were open, and the
  next time it opens, the start screen offers **Reopen 4 tabs**: in the same
  order, with their layouts and the names you gave them. Nothing opens until
  you click. Shells start again; a pane that ran a CLI comes back empty with
  that CLI first in its list, so no new conversation starts by itself. It works
  after a crash too. What a program said it was doing is never saved.
  **Save as the layout of …** keeps the CLI of a pane that still waits.
- **Go anywhere with Ctrl+Shift+P.** One box finds your open tabs, workspaces
  and recent folders by a few letters of their name, their folder or what a
  program says it's doing. Enter goes to the tab, or shows what you can run in
  the workspace. Tabs that wait for you come first, so Ctrl+Shift+P and Enter
  takes you to the next one. Enter or Esc held a moment too long in a menu or
  dialog no longer goes on to the program behind it.
- **Save the commands you start in a workspace**, such as the dev server:
  `cliws ws set api --command dev="npm run dev"`. In the window they are in
  the workspace's menu and in an empty pane's list. A command runs in the
  workspace's folder, in your usual shell, and only when you pick it; when it
  ends, Enter runs it again. Tokens and options like `--api-key` are refused.
  So are the CLIs themselves, which have profiles. Once you've saved one, 0.2.4
  and older can't read `config.toml` anymore.
- **The conversations of your profiles are in the list too.** Those of a
  profile with its own config folder are marked with it, such as `claude:work`,
  and `cliws resume` goes on with that profile. When several profiles share the
  folder it doesn't choose for you: it shows the command for each. Without a
  profile, resuming also works when your own `CLAUDE_CONFIG_DIR` is a relative
  path.
- **See from another program that a session is waiting.** The window's taskbar
  button shows how many tabs are waiting for you, and flashes when a session
  starts to while you're elsewhere: once, until you've looked at it. The flash
  can be turned off in Settings. Only the number shows there, never what a
  session says.
- **Write your instructions and MCP servers once: config sync.** `cliws sync
  --init` makes two files: one for what your CLIs should know in every project,
  one for the MCP servers they should have. `cliws sync` shows what would change
  in each installed CLI's own files, and `cliws sync --apply` writes it, after a
  backup. What you wrote there yourself stays exactly as it is, and a key is
  never written, only the name of its variable. For Claude Code's MCP servers it
  shows the commands to run, and `--profile work` does a profile's own config
  folder. In the window it's **Config sync…** in Settings. Guide:
  `docs/config-sync.md`.
- Fixed: `cliws profile add --env` without a name (`--env <value>`) repeated the
  whole value in its error message, and that could be a token.
- Fixed: in a repository where git takes more than three seconds, the review
  panel never caught up after some actions: **Stashing…** and renaming a branch
  stayed open, and **Undo last commit** didn't bring the message back.
- Fixed: a click on **Stage** or **Discard** for a block or a line could do
  nothing, or say the file had changed when it hadn't, right after its diff
  appeared.
- Fixed: when the window or `cliws tui` crashed or was ended just as a tab was
  starting, its shell or CLI could keep running where you couldn't see it, until
  the computer was restarted. It now ends too.
- **Gemini CLI's conversations are in the list too.** `cliws history` shows
  them between Claude Code's, and `cliws resume` goes on with exactly the one
  you picked, in its own folder on disk. That needs a Gemini CLI that takes a
  whole id after `--resume`, as 0.73.0 does. The other CLIs come next.
- **Files, too, with Ctrl+Shift+P.** The same box finds files in the folder of
  the tab you're in, by parts of the name or the path: `tui render` finds
  `src/tui/render.rs`, and Enter opens it in Files. What git ignores and the
  CLIs' logins aren't listed.
- **Open the file the output names.** Hold Ctrl and click a path in a terminal,
  such as `src/main.rs:12`, and it opens in Files at that line. It works for
  files in the folder the terminal was started in, and the keyboard stays in the
  terminal. Without Ctrl, a click does what it always did.
- **A new worktree can bring your `.env` along.** List the files git ignores
  that your project needs in `.worktreeinclude`, at the top of the repository,
  with patterns as in `.gitignore`. **+ New worktree** then shows which files
  it copies and how big they are, with a box to leave them out. Nothing that
  is already there is replaced, and a CLI's login file is never copied.
- **Resume… in the window**: in a workspace's menu, the **+** menu and an empty
  pane. It lists the conversations Claude Code and Gemini CLI saved in that
  folder on disk; type to find one, or switch to every folder. The one you pick
  opens in a new tab or in that pane, where it belongs, and Enter goes on with
  the same one after it ended.
- **A layout can run your saved commands**, such as Claude Code on the left and
  the dev server on the right. Set the panes up in the window and choose
  **Save as the layout of …**, or use `--pane run:dev` with `cliws ws set`. The
  command starts when you open the workspace's layout, never before. While a
  layout runs a command, it can't be removed: cliws says which pane runs it.
- **GitHub Copilot CLI's conversations are in the list as well**, with those
  you had in VS Code that are saved in the same place. They are only listed:
  `cliws resume` and **Resume…** in the window can't go on with them yet, say so
  and start nothing. A Copilot profile that sets `COPILOT_HOME` has its
  conversations marked with it, and Files and the review panel keep the login in
  there closed.
- **Closed a tab by mistake? Ctrl+Shift+Z brings it back**, in its place, with
  its layout and the names you gave. Press it again for the one closed before
  that, up to ten. It's in a tab's right-click menu too. Shells start again; a
  pane that ran a CLI waits for your choice. While you type in a text field or
  a document, the key is still redo.
- **Ctrl+Shift+A goes to the next session that's waiting for you**, in the
  order of the tabs, and in a split tab to the right pane. Press it again for
  the one after that. The sidebar shows the ● as well, on the workspace the
  session is in, or on the closed folder around it.
- **Resume… in `cliws tui` too**, at the end of a workspace's menu. It has the
  same list as the window: type to find a conversation, press Tab for those of
  every folder on disk, and Enter goes on with it in a new tab, with its
  profile. After it ended, `r` goes on with the same one. The log no longer has
  a tab's name when its program ends: that is the program's own title, and it
  could quote a conversation.
- **Find in a terminal's output with Ctrl+Shift+F.** A bar marks the matches in
  everything the terminal still has and says which one of how many you're at.
  Enter and Shift+Enter go to the next and the previous, **Aa** minds upper and
  lower case, and Esc puts you back. The program keeps running and hears nothing
  of it. Outside a terminal, the key still searches the sidebar.
- **Go on with the conversation in a tab you brought back.** A pane that ran
  Claude Code or Gemini CLI now offers **Resume…** first, before starting it
  anew: press 1, and pick from what that CLI saved in this folder on disk, the
  latest on top. It never picks one for you, and with several profiles it says
  which one each conversation belongs to.
- **Your saved commands in `cliws tui` too**, in a workspace's menu after the
  CLIs. Enter starts one in a new tab with its name, such as `api: dev`, and
  `r` runs it again after it ended. A menu that is longer than your terminal
  now says how many more there are. The log no longer quotes a line of a
  `config.toml` that can't be read, or the options of a program that couldn't
  be started.
- **Edit a workspace's commands in the window.** The dialog for a new workspace
  or **Edit…** has them under **Commands**: add `dev` for `npm run dev`, change,
  rename or remove it, and pick it for a pane of the layout right below. One
  that can't be saved, such as one with a token in it, says why below its field.
  Renaming a command takes the panes and tabs that run it along.
- **Open or copy a web address from the output.** Ctrl+click on one in a
  terminal, such as `http://localhost:5173`, shows all of it, with **Open in
  browser** and **Copy address**. Nothing opens until you pick, and you see
  where it really leads: also when a program put the address behind another
  text, a user name in front, or letters that only look like the ones you know.

## 0.2.4 (2026-12-25)

- **What you type stays where you clicked.** A file or terminal that was still
  opening took the keyboard when it was ready, also when you had clicked
  somewhere else by then. What you typed into the search box could end up in
  the file, which saves itself, or in the program running in the terminal. The
  same happened when you named a new file and then clicked elsewhere.
- **The buttons on a changed file or a stash** (stage, discard, apply and so
  on) no longer miss a click that comes just as the list updates.
- **The review panel keeps the CLIs' logins closed too.** In a repository that
  has a CLI's own folder in it, such as a home folder kept in git, it showed
  what's in a login file like `.codex/auth.json`: uncommitted, staged or in an
  old commit. Now it says why there's nothing to see. **Discard** leaves a
  CLI's own folder alone, as Files already did: if one of the files is in
  there, nothing is discarded, and it says which one.
- **Files keeps Codex's login closed** when a profile sets its config folder
  with `--env CODEX_HOME=...`. Before, only `--config-dir` was recognized, so
  `auth.json` in such a folder could be opened and found by a search. The rest
  of that folder can now be read but not changed, like every CLI's own folder.
- **Switch branches in the window.** Click the branch in the bottom right
  corner, or at the top of the review panel, and pick a branch, a branch on a
  remote or a tag, or make a new one. If changes you didn't commit are in the
  way, you choose: stash them, or take them along. (Before, that click opened
  History, which is now a tab away.)
- **The rest of git, by clicking.** The review panel's new **⋯** menu renames,
  deletes, merges and rebases branches, stashes changes, makes and pushes
  tags, adds remotes, syncs, and takes back the last commit. Stashes are
  listed under your changes, with what's in them.
- **Conflicts**: a bar says what git is in the middle of, with Continue, Skip
  and Abort. Accept the current version, the incoming one or both, for one
  conflict or a whole file.
- **Stage, unstage or discard one block or single lines** instead of the whole
  file, and commit in more ways from the arrow next to **Commit**.
- **From a commit in History** (right-click): check it out, start a branch or
  tag there, cherry-pick or revert it.
- **Pull** now asks whether to merge or rebase when both sides have new
  commits. Before, it only said so.
- Still never forced: no force push, no amend, no skipped hooks. Guide:
  `docs/review.md`.

## 0.2.3 (2026-12-25)

- **Clicks no longer get lost** in Files and the review panel. When a list
  changed just as you clicked (a CLI made a file, or your last edit was being
  saved), the click could do nothing: on a file or an open document, on Stage,
  on a commit or on a worktree.

## 0.2.2 (2026-12-25)

- **Files** (Ctrl+Shift+E, or the new title bar button): browse the folder of
  the tab you're in next to the terminal. The tree keeps up with what the AI
  CLI does, in git's colors. Find files by name or by what's in them; make,
  rename, move and delete them (to the Recycle Bin). Guide: `docs/files.md`.
- **An editor that saves by itself** and never writes over a change a CLI made
  meanwhile: you compare, reload, keep or overwrite. With the changes since
  the last commit, who last changed a line, and review comments on any line.
- **Pages for other files**: Markdown (edited block by block, with Mermaid
  diagrams), CSV tables with editable cells, images, PDFs, sound, video,
  notebooks and HTML. Nothing you open is run or loads from the internet, and
  the CLIs' login files can't be opened.
- **Review panel** (Ctrl+Shift+G, or the new title bar button): see what the
  AI changed right next to the terminal. It follows the tab you're in,
  refreshes by itself, and puts a dot on files you haven't looked at or that
  changed since. Compare what isn't committed, or the whole branch with
  another one. Guide: `docs/review.md`.
- **Comment on lines**: click a line number (drag for several) and write.
  Comments follow their lines when the file changes. **Copy review** puts
  them all on the clipboard with file, lines and quotes; paste them into your
  CLI. Nothing is ever typed into a session for you.
- **Commit graph and history** for this branch or all of them, with each
  commit's message, files and changes.
- **Stage, commit, discard, push, pull and fetch** with your own git, its
  hooks and its login, only when you click. Discarding asks first, a pull only
  moves the branch forward, and nothing is ever forced. These buttons are the
  only thing in CLI Workspaces that goes online.
- **Worktrees**: make another folder of the repository on its own branch,
  saved as a workspace, so several CLIs can work side by side.
- **Shorter README, guides in `docs/`**: the README is now a quick overview
  (what it is, install, quick start), and the detail moved to one page per
  feature in `docs/`. The zip and the installer include that folder.
- New `CONTRIBUTING.md` for anyone who wants to help.

## 0.2.1 (2026-12-12)

- **Search the sidebar**: a search box above the workspace list (Ctrl+Shift+F,
  or just start typing in the list) filters workspaces, folders and recent
  folders as you type. It ignores case and accents ("da nang" finds
  "Đà Nẵng"), matches a workspace by its name, its folder, or the name of its
  folder on disk, and marks what matched. Press ↓ to go to the results, Enter
  to open the first one, Esc to clear.
- **Tooltips that stay put**: hovering a tab while Claude Code (or another
  program that animates its title) was working made the tooltip blink on and
  off. Tooltips are now drawn by the window: they stay open and update as the
  title changes, and match the window's look, with key hints such as
  `Ctrl+Shift+T` shown as keys.

## 0.2.0 (2026-12-12)

- **Desktop window** (`cliws-app`; `cliws` with no command opens it):
  workspaces on the left, sessions as tabs, the real terminals inside
  (xterm.js), dialogs to create, edit and remove workspaces, a VS Code-style
  title bar. The in-terminal version moved to `cliws tui`.
- **Split tabs**: a tab can hold 1-4 terminals in a preset layout (1 pane,
  2 side by side, 2 stacked, 1 big + 2, 2 × 2 grid), with draggable dividers,
  an empty-pane picker, and Alt+Arrow to move between panes.
- **Workspace layouts**: a workspace can save a layout and what each pane runs
  (a shell, a CLI or a profile), set by hand in its dialog, from a tab's
  Layout menu, or with `cliws ws set --layout --pane`. Opening the
  workspace starts those panes. Without a layout it opens a plain shell, as
  before.
- **Folders**: group workspaces in folders such as `work/` and `learning/`,
  nested up to 8 levels deep. They're config-only, like bookmark
  folders, and the CLI (`cliws folder ...`, `ws add/set --folder`, `ws list`
  as a tree), the TUI and the window share them. A folder's color is inherited
  by the folders inside it; a default folder color covers the rest. In the
  window: a collapsible tree, drag and drop, and a folder dialog.
- **Open any folder** without saving it as a workspace (Ctrl+Shift+O, or the
  button next to Workspaces). Recently opened folders are listed in the
  sidebar and in the + menu, and can be saved as workspaces later.
- **Tabs say what's happening in them.** A tab is named after its workspace
  and the title its program sets for the terminal, as Windows Terminal shows
  it: `api: ✳ Fix the login test` while Claude Code works on that,
  `api: cmd - npm test` while cmd runs a command. Paths to programs are
  shortened (`C:\WINDOWS\system32\cmd.exe` reads `cmd`). Split panes show
  their program's title in their header, and a split tab is named after its
  focused pane.
- **Rename tabs and panes**, so several shells in one workspace can be told
  apart: double-click a tab or a pane header, right-click it, or press
  Ctrl+Shift+R (in `cliws tui`: Ctrl+] then `,`). An empty name goes back to
  the automatic one; names stay when a program is restarted.
- **Git in the status bar** drawn like VS Code: repository and branch icons,
  commits to pull and push, and changed files.
- **Settings** (Ctrl+,): a Mica or Acrylic backdrop behind the window, how
  opaque its background is, and the default folder color. Saved in
  `config.toml` under `[appearance]`.
- **Rounded corners**: the terminals sit in a rounded card, tabs are pills,
  split panes are rounded boxes, and menus and dialogs are rounder.
- **Versioning**: one version for both programs, shown in the window; the
  build's git commit in `--version`.
- **Downloads**: each version is released on GitHub with an installer,
  `cliws-<version>-windows-x64-setup.exe` (for your account only, no admin
  rights: Start menu entry, `cliws` on your PATH, updates in place, uninstall
  from Settings > Apps), and a portable `cliws-<version>-windows-x64.zip`.
  No Rust needed to install, and no Visual C++ Redistributable needed to run
  them.
- **New name: CLI Workspaces** (was termdock). The command is `cliws` and the
  window `cliws-app`. Config and data moved to `%APPDATA%\cli-workspaces` and
  `%LOCALAPPDATA%\cli-workspaces`: copy the old `termdock` folders there to
  keep your workspaces and profiles. The env vars are now `CLIWS_HOME`,
  `CLIWS_LOG` and, in started programs, `CLIWS_WORKSPACE`.
- Fix: switching back to a split tab focused its last pane instead of the one
  you were in.

## 0.1.0

- M0-M2: `cliws doctor`, the launcher and profiles (no secrets, ever),
  workspaces with icons, colors and git status, and the terminal manager TUI.
