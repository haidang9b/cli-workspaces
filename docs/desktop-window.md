[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# The desktop window

![The CLI Workspaces window: workspaces in folders on the left with their open tabs under them, four session tabs, the last one split into two terminals, and the git status in the bottom right corner](images/desktop-window.png)

Run `cliws` with no command (or start `cliws-app.exe` from the Start menu) to open the window. It starts in the folder you ran `cliws` from.

While no tab is open, the **start screen** has the workspaces you used last and what to do next, each with its key. Nothing starts until you pick it.

- **Left: your workspaces**, in [folders](workspaces.md#folders) if you made any (folders first, then workspaces, most recently used first), with **New workspace** at the top. Drag the sidebar's right edge to make it wider or narrower; double-click the edge for the usual width. Click a workspace and pick what to open there: its saved layout, a shell, any installed CLI, one of your profiles, a [command](workspaces.md#commands) you saved in it, or **Resume…**, which lists the [conversations your CLIs saved](history.md#in-the-window) there and goes on with the one you pick. Double-click opens it right away: its [saved layout](workspaces.md#layouts) if it has one (marked with a small layout icon), otherwise a shell. The **⋯** button (or right-click) edits or removes a workspace. Removing one never touches the folder.
- **Your open tabs are there too**, each under its workspace, with what runs in it and how it stands. Click one to go to it; its **×**, or a middle-click, closes it. While you search, only workspaces and folders are listed.
- **Folders** show as a tree in their colors, with how many workspaces each holds. Click one to open or close it. **Drag** a workspace or a folder onto a folder to move it there, or onto empty space to move it to the top level. The folder button next to **Workspaces** makes a new folder (inside the selected one); a folder's **⋯** menu has New workspace here, New folder inside, Edit (rename, move, color) and Remove (what's inside moves up; no workspace is removed).
- **New workspace** asks for a name, the folder it goes **in** (the selected one by default), its **path** on disk (type it or click **Browse…**), an icon, a color, its commands and a layout, with a live preview. Under **Commands**, add what you start there every day, such as `dev` for `npm run dev`; editing the workspace later changes, renames or removes them. Under **Layout**, pick one of the five layouts and what each pane runs: the commands above are among the choices as soon as you type them. It saves exactly like `cliws ws add` and `cliws ws set`, with the same checks, and saving starts nothing.

  ![The dialog of a workspace: three commands with their names, and a layout of two panes, one with Claude Code and one with the command dev](images/workspace-commands.png)

  A command that can't be saved, such as one with a token in it, says why below its field, and the dialog stays open ([which ones, and why](workspaces.md#commands)). Rename a command, and the panes and open tabs that run it follow. One that a pane of the layout runs can't be removed: choose something else for that pane first.
- **Open any folder** without saving it: the open-folder button next to **Workspaces** (or Ctrl+Shift+O) asks for a folder, then what to run there. Folders you opened this way are listed under **Recent folders** at the bottom of the sidebar (and in the **+** menu) until you remove them; their **⋯** menu, or right-clicking such a tab, offers **Save as workspace…** if you want to keep one.
- **Top: one tab per session**, in its workspace's icon and color. A tab is named after its workspace and what its program says it's doing, from the title the program sets for its terminal (as Windows Terminal shows it): `api: ✳ Fix the login test` while Claude Code works on that, `api: cmd - npm test` while cmd runs `npm test`, or `api: claude` until the program sets a title. Paths to programs are shortened to their names (`C:\WINDOWS\system32\cmd.exe` reads `cmd`). **Double-click a tab** (or right-click it, or press Ctrl+Shift+R) to give it a name of your own, such as `dev server`; Enter keeps it, Esc cancels, and an empty name goes back to the automatic one. The tooltip still shows what the program says. When many tabs share the bar, a tab with an icon leaves out the workspace's name. A tab in the background shows **●** when its program went quiet after printing something you haven't seen, or rang the bell. It's probably waiting for you. The same screen drawn again doesn't count, and neither does the recap Claude Code writes when you've been away for three minutes. **Ctrl+Shift+A** goes to the next tab with a ●, and in a split tab to the pane that waits; press it again for the one after that. Such a tab has the ● in the sidebar too, and a closed folder has it for the tabs inside. The status bar counts and names them, workspace first (**1 waiting for you** api: dev server): a click there does what Ctrl+Shift+A does, and pointing at it lists them all. **○** means it's still printing, and **✕** means its program ended: press Enter in it to start it again (it keeps its name). Middle-click closes a tab.
- **Go anywhere** with Ctrl+Shift+P: a box lists the tabs waiting for you, your other tabs, workspaces and recent folders, the ones you used last first. Type a few letters of a name, of what a program says it's doing, of a sidebar folder or of the folder on disk (`da nang` finds `Đà Nẵng`), and press Enter. A tab comes to the front; a workspace or recent folder shows the menu of what to run there. The files of the active tab's folder are listed below the rest, a moment later: type parts of the name or the path (`tui render` finds `src/tui/render.rs`), and Enter opens one in [Files](files.md). Without typing, Enter goes to the first tab that's waiting, or else to the tab you were in before. Esc puts you back where you were. The box in the middle of the title bar opens it as well.
- **Do anything** from the same box: type **>** for a list of everything the window can do, such as splitting a tab, switching between dark and light or opening Settings, each with its key. The start of a word finds one without the > too, below the files.
- **Middle: the session**, a real terminal. Every key goes straight to the program, except the shortcuts below. Pastes arrive as one paste. Hold Ctrl and point at a path in the output, such as `src/main.rs:12`: if it's a file in the folder the terminal was started in, it's underlined, and a click opens it in [Files](files.md) at that line. The keyboard stays in the terminal. A click without Ctrl does what it always did.
- **Web addresses in the output:** Ctrl+click one, such as `http://localhost:5173`, for a small menu with **Open in browser** and **Copy address**. Nothing opens before you pick. The menu shows the whole address, with the site it leads to in bold. That is the address that opens, also when a program put it behind a link with another text. A program can print anything, so what could mislead you is easy to see: invisible characters and letters outside a-z appear as codes (`%E2%80%8B`), a name with letters that look like others is shown both ways (`xn--pple-43d.com` reads `аpple.com`), and a user name before the site is pointed out. Only `http` and `https` addresses are links. The window itself never looks at the page; your browser does, once you choose.

  ![The menu of a link whose text says shop.example. It shows the address it really leads to, other.example, with Open in browser and Copy address](images/web-address.png)
- **Find in the output** with Ctrl+Shift+F while you're in a terminal. A small bar opens in its corner: type, and every match in what the terminal still has (the last 10,000 lines) is marked, with the one you're at in orange and its number, such as `3 of 12`. It starts at the nearest match, at the bottom of what you see or above it. Enter goes to the next one, Shift+Enter to the previous, and **Aa** minds upper and lower case. Esc closes the bar and puts you back in the terminal. What you type in the bar never reaches the program, which keeps running; new output is searched too. From 1,000 matches on it says `1000+`, and marks only the oldest 1,000 and the one you're at. Each pane of a split tab has a bar of its own.

  ![The find bar over a terminal: the match it's at in orange, the others in brown, and "21 of 22"](images/find-in-output.png)
- **Split tabs.** The layout button at the right of the tab bar (or Ctrl+Shift+L) splits the active tab into 2, 3 or 4 terminals: 2 side by side, 2 stacked, 1 big + 2, or a 2 × 2 grid. A new pane starts empty and lists what can run there (a shell, a CLI, a profile, a saved command, or **Resume…** for a saved conversation; press its number). Drag the lines between panes to resize them (double-click one for even sizes), click a pane or press Alt+Arrow to move between them, and use a pane's **×** to end what runs in it. Each pane's header shows what it runs and, dimmer, what its program says it's doing; double-click it (or right-click it) to name the pane. A split tab is named after its focused pane. In a split tab only the pane you're in counts as seen: another pane that goes quiet after new output shows **●** in its header and on the tab. **Save as the layout of …** in the same menu saves the tab's layout and programs to its workspace. A pane that still waits for your choice after [reopening](#reopening-the-tabs-of-last-time) is saved with the CLI or command that ran in it.
- **Bottom left: your sessions**, how many there are and how many wait for you. Short messages show next to that. When something goes wrong, a card above the status bar says what; it stays a while, or until you close it.
- **Bottom right: git**, like VS Code's status bar: the repository, the branch (with a branch icon), commits to pull and push (`1↓ 2↑`), and changed files (`+` staged, `~` modified, `?` untracked, `!` conflicts, ✓ clean). Hover any of them for details; click the branch to [switch to another one](review.md#branches) or make one, or the changes to review them. It follows the active tab's folder and refreshes every 3 seconds.
- **Right: [Files](files.md)** (the button with the tree in the title bar, or Ctrl+Shift+E): the active tab's folder, to browse, read and edit next to the terminal.
- **In the same place: the [review panel](review.md)** (the button with the number of changed files in the title bar, or Ctrl+Shift+G): what changed in the active tab's repository, its history as a graph, and its worktrees.
- **Title bar:** a button to show or hide the workspaces, the active tab's workspace and folder in the middle (click it to go somewhere else), the files, review and settings buttons, and minimize / maximize / close. Drag it to move the window and double-click it to maximize. Hover **CLI Workspaces** for the version and the git commit the build came from.
- **Taskbar:** the window's taskbar button shows **how many tabs are waiting** (the ones with a ●, `9+` above nine), also while the window is minimized or covered. When a session starts waiting while you're in another program, the button flashes: once per session, until you've looked at it. Nothing a session says is shown there. Windows can hide both for every program: Settings > Personalization > Taskbar > Taskbar behaviors, "Show badges on taskbar apps" and "Show flashing on taskbar apps".

  ![The window's taskbar button three times: as usual, flashing with a 1 on it, and with a 2](images/taskbar-button.png)
- **Settings** (the sliders button, or Ctrl+,): the **theme** (dark, light, or as Windows is set; the terminals, the editor and the diagrams follow, and the window remembers it by itself), the window **backdrop** (None, **Mica**: your wallpaper blurred, Windows 11; **Acrylic**: what's behind the window, blurred), how opaque the window's background is over it (text always stays solid), and the **default folder color** for folders without one. Changes show as you make them; Cancel puts the old look back. They're saved in `config.toml` under [`[appearance]`](configuration.md). **Taskbar button** turns its flashing off (see above); the window remembers that by itself, not in `config.toml`. **Config sync…** gives your [shared instructions and MCP servers](config-sync.md#in-the-window) to every CLI.

## Keys

| Key | Does |
|---|---|
| Ctrl+Shift+P | Go to a tab, a workspace, a recent folder or a file of the active tab by typing a part of its name. After a **>**: everything the window can do |
| Ctrl+Shift+/ | All these keys, with a box to find one |
| Ctrl+Shift+A | Go to the next session that's waiting for you (●), in the order of the tabs |
| Ctrl+Shift+F | In a terminal: find in its output. Elsewhere: search the workspaces and folders |
| Ctrl+Shift+T | New session where you are: a shell (Enter), a CLI, a saved command or **Resume…**; or pick another folder or workspace first |
| Ctrl+Shift+N | New workspace |
| Ctrl+Shift+O | Open a folder without saving it as a workspace |
| Ctrl+, | Settings: theme, backdrop, opacity, default folder color, taskbar flash, config sync |
| Ctrl+Shift+W | Close the tab, with all its panes (asks first if anything is still running) |
| Ctrl+Shift+Z | [Bring back the tab you closed last](#bringing-back-a-tab-you-closed) (while you type in a text field or a document, it's redo) |
| Ctrl+Shift+B | Show / hide the workspaces |
| Ctrl+Shift+E | Show / hide [Files](files.md) |
| Ctrl+Shift+G | Show / hide the [review panel](review.md) |
| Ctrl+Shift+L | Layout of the active tab: split it, even sizes, or save it to the workspace |
| Ctrl+Shift+R | Rename the active tab (empty: the automatic name again) |
| Alt+←/→/↑/↓ | Move to the pane in that direction (split tabs only; otherwise the key goes to the program) |
| Ctrl+Tab, Ctrl+Shift+Tab | Next / previous tab (also Ctrl+PgDn / Ctrl+PgUp) |
| Ctrl+1 … Ctrl+9 | Go to tab 1-9 |
| Ctrl+= / Ctrl+- / Ctrl+0 | Bigger / smaller / normal text |
| Ctrl+C | Copies when text is selected; otherwise goes to the program as usual |
| Ctrl+Shift+C | Copy the selection |
| Ctrl+V, Ctrl+Shift+V | Paste |
| Ctrl+click on a path in the output | Open that file in [Files](files.md), at its line |
| Ctrl+click on a web address in the output | Show all of it, with **Open in browser** and **Copy address** |

Right-click in a terminal also copies the selection. In the workspace list: ↑/↓ choose, Enter opens (a workspace's menu, a folder, or goes to a tab), → / ← open / close a folder (← on a workspace goes to its folder), F2 edits, Delete removes. On a tab there, F2 renames it and Delete closes it.

## Bringing back a tab you closed

**Ctrl+Shift+Z** brings back the tab you closed last, also one whose program had ended: in its place among the other tabs, with its layout and the names you gave. Press it again for the one closed before that, up to ten. **Reopen closed tab** in a tab's right-click menu does the same.

It's the same tab, but not the same programs: those ended when it closed. A shell starts again. A pane that ran a CLI or a saved command comes back empty, with that on top of its list, so nothing starts that you didn't choose. For a CLI, **Resume…** comes before it, to [go on with the conversation](#going-on-with-the-conversation). When the tab's folder on disk is gone, the status bar says so, and the next press brings back the one before it.

Closed tabs are only kept while the window is open.

## Reopening the tabs of last time

Closing the window ends the programs in its tabs, so it asks first while any are still running. They also end when the window crashes. The tabs themselves are remembered, also when the window crashed or the computer restarted. The next time the window opens, the start screen lists them:

- **Reopen 4 tabs** brings them back in the same order, with their layouts and the names you gave them, and the tab you were in in front. Shells start again. A pane that ran a CLI comes back empty, and its list starts with **Resume…**, to [go on with the conversation](#going-on-with-the-conversation), and then that CLI, for a new one.
- **Forget them** removes the offer.

Nothing opens or starts until you click. If you open something else first, the offer is still there when you close it, unless you close the window with other tabs open: then those are remembered instead. With two windows open, it's mostly the one you close last.

A tab whose folder on disk is gone isn't opened, and stays on offer until you forget it, in case the folder is on a drive that isn't connected. A pane that ran a CLI with a profile that is gone comes back empty. The status bar says which.

What is remembered: each tab's folder and workspace, its layout, what each pane ran, and names you gave. Never what was on the screen, what a program said it was doing, or which conversation it was. It's in `state.json`, see [Files and settings](configuration.md).

### Going on with the conversation

In a pane that ran a CLI, press **1** for **Resume…**. It lists the conversations that CLI saved in the tab's folder on disk, the most recent first, and the one you pick goes on in that pane. CLI Workspaces doesn't know which one ran there, so it never picks for you, also when there is only one.

- **After a CLI with a profile**, the list has that CLI's conversations of every profile, each marked with its own, such as `claude:work`. The one you pick goes on with the profile it is marked with, whatever ran in the pane before.
- **The switch** at the top shows what every CLI saved, in every folder on disk.
- **Resume…** is at the end of the list instead, for the conversations of every CLI, when the one that ran there can't resume from here yet (GitHub Copilot CLI) or isn't installed.

More about this list: [Saved sessions](history.md#in-the-window).
