[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Config sync

Write your instructions once, and let CLI Workspaces put them into the file your CLI reads in **every project**. For now that is **Claude Code's** `CLAUDE.md`. The other CLIs and your MCP servers come next.

```cmd
cliws sync --init     :: makes the file you write them in
cliws sync            :: shows what would change, and writes nothing
cliws sync --apply    :: writes it, after a backup
```

1. `cliws sync --init` makes an empty `instructions.md` in `%APPDATA%\cli-workspaces\shared\` and prints where it is. If it's there already, it stays as it is.
2. Write in it what your CLI should know wherever you work, such as "Answer in simple English" or "Write the test first".
3. `cliws sync` shows the lines that would be added (`+`) and taken out (`-`):

```
Claude Code: C:\Users\you\.claude\CLAUDE.md
  - Use tabs.
  + Use spaces.

Nothing is written yet. `cliws sync --apply` writes it, after a backup.
```

Run it again whenever you change `instructions.md`. It never runs by itself.

For instructions that belong to **one project**, use that project's own `CLAUDE.md` or `AGENTS.md`. Config sync leaves those alone.

## Your own text stays

Your instructions go between two lines. That is the **shared part**, and only it is ever changed:

```
<!-- cliws:begin -->
Use spaces.
<!-- cliws:end -->
```

- **Everything around them stays exactly as it is.** Write there what only this CLI should know. You can move the shared part, with its two lines, to another place in the file; it stays where you put it.
- **Change the shared part in `instructions.md`**, not here: the next `--apply` replaces what is between the two lines. `cliws sync` shows that first.
- **If one of the two lines is missing, or they are there twice**, nothing is written, and the message says so.
- **Lines outside the shared part are never shown** by `cliws sync`, because one of them might hold a key. A line inside it that looks like it has a key isn't shown either when it goes away.

## Backups

Before a file changes, it's copied to `%LOCALAPPDATA%\cli-workspaces\backups\<time>\<cli>\`, and `--apply` prints where. The time is in UTC. To go back, copy the file from there. The backups of the last 10 runs are kept. A file that didn't exist before has no backup. If writing stops halfway, for example because the disk is full, the message says where the backup is.

A backup is a full copy. If you had typed a key into that file, it's in the backup as well. Everything stays on your computer.

## No keys

CLI Workspaces never stores a key, so `instructions.md` can't have one: if a line has something that looks like a key, a token or a password, nothing is written, and the message names the line and shows at most 4 characters of it. Write the name of an environment variable instead, such as "the key is in `STAGING_KEY`".

It knows the usual ways to write one, such as `ghp_…`, `API_KEY=…`, `password: …` or `https://name:password@…`. It can't know every password, so don't rely on it alone.
