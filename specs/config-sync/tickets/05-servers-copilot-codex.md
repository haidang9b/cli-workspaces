# 05: MCP servers reach Copilot CLI and Codex CLI

Status: todo
Blocked by: 03
Covers: B6, B7, B8, B11

## What works afterwards

The same `mcp.toml` fills `~/.copilot/mcp-config.json` and `[mcp_servers.<name>]` in `~/.codex/config.toml`.

## Done when

- [ ] B6, Copilot CLI: `type` `local` or `http`, `tools` `["*"]`, variables as `${NAME}`; the file is made if it isn't there
- [ ] B6, Codex CLI: the names of `mcp.toml` as they are; comments, order and all other tables in `config.toml` stay byte for byte
- [ ] B7, B8: the user's own servers stay, ours go when they are taken out, in both
- [ ] B11: a `config.toml` that can't be parsed is left alone, with the reason and without a quote from it
- [ ] End to end (command): both, with stubs
- [ ] Docs: `docs/config-sync.md` says these two follow the official docs and weren't tried; CHANGELOG; the tool facts in CLAUDE.md, still ❓
- [ ] `build.cmd check` passes

## Notes

- Neither CLI is on the PATH of the computer this is built on. By hand, once one is: does it start, and does it list the server?
- From Copilot CLI's docs: "Configuration values support shell-style environment variable expansion", without saying in which fields. A server gets `PATH` and a few others from the environment, the rest only if listed.
- From Codex CLI's docs: `command`, `args`, `env` and `env_vars` for a program; `url`, `bearer_token_env_var` and `env_http_headers` for an address.
