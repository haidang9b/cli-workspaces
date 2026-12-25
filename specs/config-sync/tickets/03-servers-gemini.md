# 03: MCP servers reach Gemini CLI

Status: todo
Blocked by: 02
Covers: B1, B2, B3, B4, B6, B7, B8, B11

## What works afterwards

A server written once in `shared/mcp.toml` shows up under `mcpServers` in Gemini CLI's `settings.json`, next to the user's own.

## Done when

- [ ] B1: `--init` makes `mcp.toml` too, with an example in comments that works once the `#` are taken away
- [ ] B3: a `command` or a `url`; refused with the server and the key named: both or neither, an unknown key, a bad or reserved name. Then nothing is written anywhere, instructions included
- [ ] B4: a key in `env`, `args` or the address is refused, also a password in `https://user:password@...`; the message says to use `env_vars`
- [ ] B6: a variable is written as `$NAME`; an address becomes `httpUrl`, with `Authorization: Bearer $NAME`. The rest of `settings.json` stays byte for byte, whatever its indentation and line endings, also when `mcpServers` wasn't there
- [ ] B7: a server of the user's, or one changed since, stays and is named in the output
- [ ] B8: one taken out of `mcp.toml` goes, if it is still as written. B2: so do all of them with an empty `mcp.toml`, and none with a missing one
- [ ] B11: a `settings.json` with comments, or one that can't be parsed, is left alone, with the reason and without a quote from it
- [ ] End to end (command): two servers next to one of the user's; change one, remove one
- [ ] Docs: `docs/config-sync.md` (the format, and keys through variables), CHANGELOG; the tool facts in CLAUDE.md
- [ ] `build.cmd check` passes

## Notes

- `sync.json` in the data directory keeps what was written, for each config directory and server.
- From Gemini CLI 0.73.0's installed docs: variables are filled in for text values all over `settings.json`; a variable that isn't set becomes empty; a server gets variables with names like `*TOKEN*` or `*KEY*` only when its `env` lists them; `_` in a server's name breaks the rules for its tools.
- `src/files/table.rs` changes one cell of a CSV file and keeps every other byte. The same idea fits here: find where the entry is, and replace only that.
