# 06: Config sync for a profile

Status: todo
Blocked by: 04
Covers: B16

## What works afterwards

`cliws sync --profile work --apply` writes into that profile's config directory, and only there.

## Done when

- [ ] B16: only the profile's CLI and its own config directory are touched, whether it comes from `--config-dir` or from the CLI's variable
- [ ] B16: without `--profile` no profile's own directory is touched, and the output names those left out
- [ ] B16: refused with the reason: a profile without a config directory of its own, one that doesn't exist, and `--profile` with `--tool`
- [ ] B16: Claude Code's commands start with `cliws run claude --profile work --`, and their arguments arrive whole
- [ ] The saved sessions still find every config directory: the shared code of `src/history/places.rs` moves without a change in behavior
- [ ] End to end (command): a profile next to the usual directory; each gets its own
- [ ] Docs: `docs/config-sync.md`, `docs/running-clis.md`, CHANGELOG; the CLI surface in CLAUDE.md
- [ ] `build.cmd check` passes

## Notes

