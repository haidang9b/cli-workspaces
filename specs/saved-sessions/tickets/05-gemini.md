# 05: Gemini CLI's saved sessions

Status: done
Blocked by: 02
Covers: B1, B9, B10

## What works afterwards

Gemini's conversations are in the same list, and resume in their directory.

## Done when

- [x] B1: listed with title or first prompt, directory and age
- [x] B9: resumes the one that was picked, also when a newer one was saved in between
- [x] B10: one that can't be matched to Gemini's own list says so and starts nothing
- [x] End to end (command): a stub `gemini` on PATH
- [x] Docs: `docs/history.md`, CHANGELOG; Tool facts in CLAUDE.md
- [x] `build.cmd check` passes

## Notes

Read on 2026-12-25 in the installed program, Gemini CLI 0.73.0 (open source, `bundle/`). Read, not tried: `gemini` was never started, and nothing here opened the real `~/.gemini`.

- **Resuming is by id, not by index.** `--resume <whole id>` is in its docs (`docs/cli/session-management.md`) and in `SessionSelector.findSession`: whole ids are compared first, only then is a number a place in the list. So a newer session in between changes nothing (B9), and nothing has to be mapped. Only its `--help` still speaks of an index.
- `latest`, and an id of digits only, are refused: `--resume` could take them for another conversation. `gemini --session-id` lets a user choose such an id.
- It looks only among the sessions of the directory it's started in. Which one that is: `projects.json` maps the directory to a name under `tmp/`, and `tmp/<name>/.project_root` has the directory; both in lower case on Windows, so that's how it's listed. When neither knows it, or `projects.json` maps the directory to another name, the session is listed without a directory, and resuming says so and starts nothing (B10).
- Its own list leaves out: files that aren't `chats/session-*.json(l)`, those without an id, `kind: "subagent"`, and those without a message to go on from (also when all were taken back). So does ours, plus those without a prompt from the user (B6). `gemini -p` writes the same `kind: "main"` as a person's session, so such runs are listed.
- The title is `summary`, which Gemini makes up when it's started the next time in that directory, for sessions with at least two `user` records. The others show their first prompt. What Gemini puts in the user's messages itself isn't one: `<session_context>`, `<hook_context>`, and the editor's context in VS Code.
- It keeps old files when it changes how it saves: a `.json` next to its `.jsonl` once resumed, and a copy in a directory named with a hash. They are listed once. An older `.json` is one object, so it's read only when it fits in both ends (128 KB); longer ones are left out, and the log names them.
- B5: 1,000 made-up files of 100 to 220 KB take 0.55 s in a debug build, on a busy computer. The first time they are opened it was 18 s (virus scanner, and other builds running).

How it's built, for the tickets that use it:

- **Gemini's directory can be moved, against what ticket 01 says**: `GEMINI_CLI_HOME`, in its docs. It names a home directory, and `.gemini` is in there. That's the adapter's new `home_dir_var`, and `Paths::tool_dirs` has the result, so the list and Files' protection of login files follow the user's own setting. It is also what keeps the tests off the real one: `Home::env` in `tests/cli_e2e.rs` and `openWindow` in `desktop/e2e/window.mjs` set it. A new harness that lists saved sessions (ticket 07: `tests/tui_e2e.rs`) needs it as well as `CLAUDE_CONFIG_DIR`.
- A profile can set it with `--env GEMINI_CLI_HOME=...`. Its sessions are listed and resumed with that profile, and Files protects its `.gemini` (`Adapter::config_dir_from`, `env_for_config_dir`; added when this was merged with ticket 04). `--config-dir` is still refused for Gemini.
- `entries` and `seconds` moved from `claude.rs` to `adapters/mod.rs`, for every adapter that reads session files.
- In a macOS sandbox (`sandbox-exec`) Gemini saves in `~/.cache/.gemini`. Not looked at.
