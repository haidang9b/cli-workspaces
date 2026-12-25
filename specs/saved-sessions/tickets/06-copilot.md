# 06: Copilot CLI's saved sessions

Status: done
Blocked by: 02
Covers: B1, B7

## What works afterwards

Copilot's conversations are in the same list. Resuming one says that it can't yet, and starts nothing.

## Done when

- [x] B1: listed with title or first prompt, directory and age
- [x] B7: `session-store.db` is never opened
- [x] End to end (command): with and without a stub `copilot`
- [x] Docs: `docs/history.md`, CHANGELOG; Tool facts in CLAUDE.md
- [x] `build.cmd check` passes

## Notes

- **Why resuming is left out.** `copilot` isn't on PATH here, and every session that can be read here was made by VS Code. So neither `copilot --resume <id>` nor whether it finds one made in VS Code could be checked. `Copilot` has no `resume_spec`, and `Adapter::resumes_saved_sessions` (new) says so for the whole tool, so the message is "CLI Workspaces can't resume the saved sessions of GitHub Copilot CLI yet".
- **Resuming (B9, B10) is ticket 09**, which the user split off because nothing here can check it.
- **Sessions made in VS Code are listed.** On this computer all 7 with a `workspace.yaml` have `client_name: vscode-agent-host`. They are in Copilot's own directory in the same form, a person typed in them, and the spec's problem is finding a conversation again. The file also keeps a `last_client_name`, so a session can go from one program to another, and "made in VS Code" isn't "belongs to VS Code". Claude Code's from its VS Code extension are listed too. Leaving them out would make the list empty here without a word about why. Not a sign that they can be resumed.

Where the facts come from: the names of the fields were looked up on this computer before this ticket (the real `~/.copilot` wasn't opened while building it). The rest was read in the type docs of the Copilot SDK that VS Code installs (`resources/app/node_modules.asar.unpacked/@microsoft/copilot-sdk-win32-x64/copilot-sdk`, 2.0.12-unstable), not tried:

- **`COPILOT_HOME`** is the "base directory for Copilot data (session state, config, etc.)", `~/.copilot` without it. It names the directory itself, like `CLAUDE_CONFIG_DIR`, so it is the adapter's `config_dir_var`. The list, profiles and Files' protection of login files follow it. `cliws profile add --config-dir` stays refused for Copilot (`Adapter::config_dir_has_login`, the user's decision): it may keep its login in the system's keychain, outside that directory, and then two profiles that look like two accounts have the same one. `--env COPILOT_HOME=...` works, as it did.
- **`COPILOT_HOME` keeps every test off the real `~/.copilot`**, which on Windows nothing else does: `Home::env` in `tests/cli_e2e.rs`, `Driver::start` in `tests/tui_e2e.rs` and `openWindow` in `desktop/e2e/window.mjs` set it. The TUI and the window don't list saved sessions on this branch yet. Tests in the library use `Paths::under`.
- `name` is the title, given by Copilot or, with `user_named: true`, by the user.
- A `user.message` with `data.source` `skill-...` or `agent-...` isn't the user's, and doesn't count as a prompt. `user`, none, or anything else does: the docs say not to infer anything from others. `parentAgentTaskId` is for telemetry and says nothing about who typed, so it isn't looked at.
- `detachedFromSpawningParentSessionId` in `session.start`: a session Copilot runs by itself after another one ended. The SDK says such ones "should be hidden from normal resume lists", and this list leaves them out too (B6).
- Runs without a person (`copilot -p`): nothing known tells them apart, so they are listed (B6).

How it's built:

- The id is the directory's name, not `sessionId` in the file: a fork could start with the events of the one it was made from.
- `workspace.yaml` is read by a few lines of our own: `key: value`, quoted values, and long ones over several lines. A YAML crate wasn't worth it for two keys. What can't be read falls back to `session.start` for the directory, and to the first prompt for the title.
- The age is that of the last `user.message` or `assistant.message` in the last 64 KB, else of the last event there, else the file's.
- A first prompt after the first 64 KB isn't found. Whether Copilot writes its `system.message`, which can be long, before the first prompt isn't known. 5 of the 7 here have a `name`, so little would be lost.
- B5: 1,000 made-up sessions of 175 KB take 0.35 s in a debug build. The first time they were opened it was 22 s (virus scanner).
- **How B7 is tested**: the databases in the test hold something that would be listed, and are locked against other programs. A session's file that is locked the same way shows up in the log as skipped; no database does. That shows none is tried through the code that reads sessions. An attempt that fails and is swallowed without a log line would go unnoticed.
