[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Saved sessions

The AI CLIs save your conversations. `cliws history` lists them in one place, the most recently used first, so you can find one again without remembering where you had it. For now it knows **Claude Code's**; the other CLIs, and resuming one from here, come next.

```cmd
cliws history                        :: the newest 20
cliws history login test             :: only those with both words
cliws history --project .            :: only this folder on disk (and what is inside it)
cliws history -n 100                 :: more of them
cliws history --tool claude --json   :: for scripts
```

```
claude  7d1f0c52  5m ago  Fix the login test                D:\code\shop
claude  b03e9a14  3h ago  /build docs/plan.md               D:\code\shop\api
claude  52c8d7e0  2d ago  why is the start page so slow?    D:\code\docs

3 saved sessions.
```

Each line has the CLI, the start of the saved session's id, when it was last used, its title, and its folder on disk.

- **The title** is the one the CLI gave it. Without one, it's the first line of your first prompt, and without that, the id.
- **Words** are looked for in the title, your first prompt and the path of the folder on disk. Case and accents don't matter: `da nang` finds "Đà Nẵng".
- **Not listed**: saved sessions without a prompt from you, those of the CLI's own subagents, and runs without a person (`claude -p`, or a program that uses Claude Code). Claude Code's own list leaves those runs out too.
- **Where it looks**: `~/.claude`, or the folder in `CLAUDE_CONFIG_DIR` if you set that. Those of [profiles](running-clis.md#profiles) with their own config folder aren't listed yet.
- **Long ones**: only the start and the end of a file are read. When your first prompt is very long, such as one with a big picture in it, the saved session may show its id and not be found by that prompt.
- **How long they're kept** is up to the CLI. Claude Code deletes old ones after 30 days, unless you change `cleanupPeriodDays` in its settings.

To go on with one of Claude Code's, use its id: `claude --resume <id>`. `--json` prints the whole id.

**It only reads.** The CLIs' files are never changed, moved or locked, and nothing in them is copied into CLI Workspaces' own files. Lines and files it can't read are skipped; with `CLIWS_LOG=debug` the [log](configuration.md) names those files. The very first time can take a few seconds, because Windows checks every file for viruses when it's first opened.
