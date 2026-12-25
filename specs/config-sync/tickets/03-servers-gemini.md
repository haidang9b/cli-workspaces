# 03: MCP servers reach Gemini CLI

Status: done
Blocked by: 02
Covers: B1, B2, B3, B4, B6, B7, B8, B11

## What works afterwards

A server written once in `shared/mcp.toml` shows up under `mcpServers` in Gemini CLI's `settings.json`, next to the user's own.

## Done when

- [x] B1: `--init` makes `mcp.toml` too, with an example in comments that works once the `#` are taken away
- [x] B3: a `command` or a `url`; refused with the server and the key named: both or neither, an unknown key, a bad or reserved name. Then nothing is written anywhere, instructions included
- [x] B4: a key in `env`, `args` or the address is refused, also a password in `https://user:password@...`; the message says to use `env_vars`
- [x] B6: a variable is written as `$NAME`; an address becomes `httpUrl`, with `Authorization: Bearer $NAME`. The rest of `settings.json` stays byte for byte, whatever its indentation and line endings, also when `mcpServers` wasn't there
- [x] B7: a server of the user's, or one changed since, stays and is named in the output
- [x] B8: one taken out of `mcp.toml` goes, if it is still as written. B2: so do all of them with an empty `mcp.toml`, and none with a missing one
- [x] B11: a `settings.json` with comments, or one that can't be parsed, is left alone, with the reason and without a quote from it
- [x] End to end (command): two servers next to one of the user's; change one, remove one
- [x] Docs: `docs/config-sync.md` (the format, and keys through variables), CHANGELOG; the tool facts in CLAUDE.md
- [x] `build.cmd check` passes

## Notes

- `sync.json` in the data directory keeps what was written, for each config directory and server.
- From Gemini CLI 0.73.0's installed docs: variables are filled in for text values all over `settings.json`; a variable that isn't set becomes empty; a server gets variables with names like `*TOKEN*` or `*KEY*` only when its `env` lists them; `_` in a server's name breaks the rules for its tools.
- `src/files/table.rs` changes one cell of a CSV file and keeps every other byte. The same idea fits here: find where the entry is, and replace only that.

For 04, 05 and 06:

- An adapter's `servers_file` says which settings file, under which key, and how it wants one server written, as a JSON value. `settings.rs` compares and doesn't know which CLI it is.
- `Server::env_with` and `headers_with` fill in a CLI's own way to name a variable.
- `sync.json` has the servers by the path of the settings file, so each profile's directory has its own. Claude Code has no file: use another key there.
- A plan's `ours` is saved after the files, and only for a file that is as planned.
- `mcp.toml` with something wrong stops everything, before any CLI is looked at.
- The check for keys is stricter for `mcp.toml` than for instructions: there every value stands alone. `secrets::is_variable` also refuses a key written where a variable's name belongs.
- Two runs at the same time: the later one may not know yet that a server is ours. It then counts as the user's in that run, which is the safe side, and a plan saves only what it found to be news.
