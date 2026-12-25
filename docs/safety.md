[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Safety and privacy

CLI Workspaces is built so that, to Anthropic, GitHub, Google or OpenAI, it looks exactly like you running their official CLI by hand. Nothing in it could get an account flagged:

- **It wraps, never rewrites.** It starts the real, installed CLIs and passes your keystrokes through untouched. It has no chat of its own.
- **No AI or API traffic.** CLI Workspaces makes no network calls of its own. The one thing that goes online is **your own git**, with its own login, when you click something in the [review panel](review.md) that says so: push, pull, sync, fetch, adding a remote, or a branch or tag on a remote. Nothing is fetched in the background.
- **No credentials.** It never reads, copies or reuses a CLI's login files or tokens. Each CLI logs in by itself.
- **No secrets stored.** No keys, tokens or passwords in config, state, logs or the OS keyring. Profiles and saved commands refuse them.
- **No automation.** It never types into a session, auto-approves, retries, or switches accounts for you. The only bytes it sends a program on its own are the standard answers every terminal gives when a program asks (cursor position, terminal type). Windows' console needs them to start.
- **Your review stays yours.** **Copy review** puts your comments on the clipboard; you paste them into a CLI yourself. Comments quote your code, so they're kept only while the window is open and never written to config, state or logs.
- **Tabs are remembered, not what was in them.** To [reopen your tabs](desktop-window.md#reopening-the-tabs-of-last-time), CLI Workspaces saves their folders, layouts, which CLI ran and the names you gave. Never what was on the screen, nor a program's own title, because that can quote a conversation.
- **git changes only on your click.** Status, diffs and history are read-only and take no locks. Everything else, from staging to switching branches, happens when you click it, and nothing is ever forced: no force push, no amend, no deleting a branch that isn't merged. A merge or rebase starts only when you pick it. What throws work away asks first.
- **Read-only for the CLIs' files.** On its own it only checks that their config and session files exist. [`cliws history`, and Resume… in the window and in `cliws tui`](history.md), read the start and the end of the session files, Gemini CLI's list of the folders it was used in, and Copilot's few lines about each session (`workspace.yaml`), to list your conversations by title; they show them on screen and save nothing of them. They never open a CLI's database. In [Files](files.md) and the [review panel](review.md) you can open them yourself, to read and not to change. Their login files are never opened, found by a search, previewed, or shown in a diff.
- **Your files change only when you edit them.** Files saves what you type, never over a change something else made meanwhile, and deleting goes to the Recycle Bin. Nothing you open is run: HTML shows without its scripts, notebooks aren't executed, and nothing is loaded from the internet.
- **A project's `.env` goes from your folder to your folder.** If you list such files in [`.worktreeinclude`](review.md#files-git-ignores-such-as-env), a new worktree gets a copy when you click **Create**. CLI Workspaces shows their names and sizes, never what's in them, writes only the numbers to its log, and keeps nothing of them. A CLI's login file is never copied.
- **Local only.** Everything stays on your machine.
