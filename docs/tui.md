[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Inside a terminal: cliws tui

Run `cliws tui` for the same thing inside a terminal, for example over SSH or in VS Code's terminal. CLI Workspaces draws the frame; the middle is the real terminal of the session you're looking at.

```
 Workspaces 3              │ 1 ★ api: claude │ 2 ★ api: shell ● │ 3 ✎ docs: gemini … │
 + New workspace           │
›★  api                 2m │  ▐▛███▛█   Claude Code
 ✎  docs                3h │  (the real CLI's screen, exactly as it draws it)
 🧪 scratch             2d │
                           │  ❯ _
 Ctrl+] then: n new · w workspaces · 1-9 tab · x close · ? help    shop (api) main ^1 ~2 ?1
```

- **Left: your workspaces**, in their [folders](workspaces.md#folders) (▾ open, ▸ closed), most recently used first, with **+ New workspace** at the top. Press Enter (or click) on a workspace and pick what to open there: a shell, any installed CLI, one of your profiles, a [command](workspaces.md#commands) you saved in it, or [**Resume…**](#going-on-with-a-saved-session). When the menu is longer than your terminal, it says how many more there are and scrolls. Enter or a click on a folder opens or closes it; → / ← do too. **+ New workspace** asks for a name, a dir (the current one by default), an icon, a color and a folder; ←/→ browse the built-in icons, colors and existing folders, and a preview shows the result. It saves exactly like `cliws ws add`.
- **Top: one tab per session**, in its workspace's icon and color, named like in the window: the workspace and what was started (`api: dev` for the command `dev`), or what the program's own title says once it has one (`api: ✳ Fix the login test`, `api: cmd - npm test`), or a name you give it with Ctrl+] then `,`. A tab in the background shows **●** when its program went quiet after printing something you haven't seen, or rang the bell. It's probably waiting for you. **…** means it's still printing, and **✕** means its program ended (press `r` to restart it, `x` to close it; one you [resumed](#going-on-with-a-saved-session) goes on with the same conversation, and a saved command runs again).
- **Middle: the session.** Every key you press goes straight to the program, except the prefix key. A multi-line paste arrives as one paste, so a long prompt isn't sent line by line. Shift+Enter sends a line feed, which claude, gemini and codex take as "new line".
- **Bottom right: git.** The repository and status of the active tab's folder (or of the selected workspace while you're in the list), refreshed every 3 seconds. The marks are the same as in [Repository and branch](workspaces.md#repository-and-branch).

## Keys

Press **Ctrl+]**, let go, then:

| Key | Does |
|---|---|
| `n` | New session: pick a folder (the current one or a workspace), then a shell, a CLI or a saved command |
| `w` | Go to the workspace list |
| `a` | New workspace |
| `1`-`9` | Go to tab 1-9 |
| `←` `→` | Previous / next tab |
| `x` | Close the tab (asks first if its program is still running) |
| `,` | Rename the tab: Enter keeps the name, Esc cancels, empty goes back to the automatic name |
| `r` | Restart a tab whose program ended |
| `b` | Show / hide the workspace list |
| `[` | Scroll back through the session's history: ↑↓ PgUp PgDn Home End, any other key returns |
| `?` | Show the keys |
| `q` | Quit (asks first if anything is still running) |
| `Ctrl+]` | Send Ctrl+] itself to the program |

In the workspace list: ↑/↓ choose, Enter open, → / ← open / close a folder (← on a workspace goes to its folder), `a` new workspace, Esc back to the tab, `q` quit.

**Mouse:** click workspaces, **+ New workspace**, tabs, menu items and saved sessions. The wheel scrolls a session's history, or goes to the program if the program uses the mouse. Hold **Shift** while dragging to select text.

Don't like Ctrl+]? Set `prefix` in the [`[tui]` settings](configuration.md), for example `"ctrl+q"`.

## Going on with a saved session

**Resume…** at the end of a workspace's menu lists the [conversations your CLIs saved](history.md) in that folder on disk and what is inside it, the most recently used first: the CLI (with its profile, such as `claude:work`), how long ago, the title, and the folder on disk.

| Key | Does |
|---|---|
| any text | Finds those with these words in the title, your first prompt or the path. Case and accents don't matter |
| `Ctrl+U` | Empties the field |
| `Tab` | Shows those of every folder on disk, or only this one's again |
| `↑` `↓` `PgUp` `PgDn` | Choose |
| `Enter`, or a click | Goes on with it in a new tab |
| `Esc` | Closes the list |

The tab opens in the folder on disk the conversation belongs to, under the workspace of that folder if you have one, and with the profile it was had with. When its program has ended, `r` goes on with the same conversation; it doesn't start a new one.

It asks first when the conversation changed less than a minute ago and may still be running somewhere: only `y` goes on. When it can't be resumed, a box says why and nothing is started. If several profiles share it, the box has the command for each; hold **Shift** while dragging to copy one.

Quitting CLI Workspaces ends the programs in its tabs. Claude Code saves conversations as it goes, so **Resume…** brings one back.
