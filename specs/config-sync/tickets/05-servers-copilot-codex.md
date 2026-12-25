# 05: MCP servers reach Copilot CLI and Codex CLI

Status: done
Blocked by: 03
Covers: B6, B7, B8, B11

## What works afterwards

The same `mcp.toml` fills `~/.copilot/mcp-config.json` and `[mcp_servers.<name>]` in `~/.codex/config.toml`.

## Done when

- [x] B6, Copilot CLI: `type` `local` or `http`, `tools` `["*"]`, variables as `${NAME}`; the file is made if it isn't there
- [x] B6, Codex CLI: the names of `mcp.toml` as they are; comments, order and all other tables in `config.toml` stay byte for byte
- [x] B7, B8: the user's own servers stay, ours go when they are taken out, in both
- [x] B11: a `config.toml` that can't be parsed is left alone, with the reason and without a quote from it
- [x] End to end (command): both, with stubs
- [x] Docs: `docs/config-sync.md` says these two follow the official docs and weren't tried; CHANGELOG; the tool facts in CLAUDE.md, still ❓
- [x] `build.cmd check` passes

## Notes

- Neither CLI is on the PATH of the computer this is built on. By hand, once one is: does it start, and does it list the server?
- From Copilot CLI's docs: "Configuration values support shell-style environment variable expansion", without saying in which fields. A server gets `PATH` and a few others from the environment, the rest only if listed.
- From Codex CLI's docs: `command`, `args`, `env` and `env_vars` for a program; `url`, `bearer_token_env_var` and `env_http_headers` for an address.
- `toml_edit` writes a file back with other line endings, without its byte order mark and with a last line ending. So `src/sync/toml.rs` takes only the places of tables from it, cuts the text, and then compares the meaning of the whole file before and after. A file where that doesn't come out right, such as one with all servers in one inline table, is left alone.
- A new server goes to the end of `config.toml`. When the file didn't end with a line ending, it has one afterwards, also once the server is gone.
- A comment inside a table that config sync wrote is counted (`#`), because comparing what the file means doesn't see it. Then the file is left alone.
