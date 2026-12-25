# 06: Config sync for a profile

Status: done
Blocked by: 04
Covers: B16

## What works afterwards

`cliws sync --profile work --apply` writes into that profile's config directory, and only there.

## Done when

- [x] B16: only the profile's CLI and its own config directory are touched, whether it comes from `--config-dir` or from the CLI's variable
- [x] B16: without `--profile` no profile's own directory is touched, and the output names those left out
- [x] B16: refused with the reason: a profile without a config directory of its own, one that doesn't exist, and `--profile` with `--tool`
- [x] B16: Claude Code's commands start with `cliws run claude --profile work --`, and their arguments arrive whole
- [x] The saved sessions still find every config directory: the shared code of `src/history/places.rs` moves without a change in behavior
- [x] End to end (command): a profile next to the usual directory; each gets its own
- [x] Docs: `docs/config-sync.md`, `docs/running-clis.md`, CHANGELOG; the CLI surface in CLAUDE.md
- [x] `build.cmd check` passes

## Notes

For 07 (the window):

- `sync::plan(paths, options)` and `sync::apply(paths, plan)` are all it needs. `Options::profile` for a profile; `plan.other_profiles` names those that can be picked.
- A profile whose directory isn't there yet is in `other_profiles` too, and picking it is refused with the reason.
- Of the places a config directory can come from, only `Paths::profile_config_dir` moved out of `places.rs`: that is the part both need.
- `--profile` shows all of Claude Code's commands each time, like `--tool`.
