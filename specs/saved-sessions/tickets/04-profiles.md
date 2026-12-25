# 04: Find the saved sessions of every profile

Status: todo
Blocked by: 02
Covers: B3

## What works afterwards

Conversations of a profile with its own config directory, such as `claude:work`, are in the list too, marked with the profile, and resume with it.

## Done when

- [ ] B3: the usual place and every profile's config directory are listed, including one set with `--env CLAUDE_CONFIG_DIR=...` or `--env CODEX_HOME=...`
- [ ] Two profiles that share a config directory don't list a session twice
- [ ] Resuming one uses its profile; if several share the directory, it says which are possible instead of choosing an account
- [ ] End to end (command): two profiles, one session each; list and resume
- [ ] Docs: `docs/history.md`, CHANGELOG
- [ ] `build.cmd check` passes

## Notes

- `CLAUDE_CONFIG_DIR` is still ❓ in Tool facts: verify it first.
- `Profile::tool_dirs` in `src/config.rs` already knows both ways a profile sets the directory.
