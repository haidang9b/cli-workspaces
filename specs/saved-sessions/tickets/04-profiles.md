# 04: Find the saved sessions of every profile

Status: done
Blocked by: 02
Covers: B3

## What works afterwards

Conversations of a profile with its own config directory, such as `claude:work`, are in the list too, marked with the profile, and resume with it.

## Done when

- [x] B3: the usual place and every profile's config directory are listed, including one set with `--env CLAUDE_CONFIG_DIR=...` or `--env CODEX_HOME=...`
- [x] Two profiles that share a config directory don't list a session twice
- [x] Resuming one uses its profile; if several share the directory, it says which are possible instead of choosing an account
- [x] End to end (command): two profiles, one session each; list and resume
- [x] Docs: `docs/history.md`, CHANGELOG
- [x] `build.cmd check` passes

## Notes

- `CLAUDE_CONFIG_DIR`: Claude Code's docs say settings and sessions move there. Not tried on this machine, so still ❓ in Tool facts. If it turns out false, a profile's saved sessions are simply not found.

What "the usual place, no profile" means:

- **The usual place** is the config directory the tool uses when nobody picks a profile: the user's own `CLAUDE_CONFIG_DIR`, else `~/.claude`. A saved session found only there is resumed without a profile.
- **A profile counts for a config directory only when it names one.** One with only arguments, a start directory or other variables uses the usual place, and nothing in the files says it was there. If it counted, one such profile would make every ordinary saved session one to refuse. So those show no profile and resume without one; the login is the same, but variables of such a profile (such as another provider's) aren't set. `docs/history.md` says how to resume with it by hand.
- **When a profile names the usual place itself**, there are two ways to start it: without a profile, and with it. That's a choice like the one between two profiles, so nothing is started. It isn't quite the same either: by what is known of Claude Code, it looks for `.claude.json` elsewhere once the variable is set (not checked here).

How it's built, for the tickets that use it:

- `SavedSession::starts` has every way to start the tool that finds the session again (`history::Start`: a profile or none, and what the config-dir variable has to say). `history::list` fills it in; an adapter leaves it empty (`starts: Vec::new()`).
- The signatures of `history::list`, `history::matching` and `launcher::resume_plan` are as they were. `resume_plan` takes the profile from the session. With several ways, its error names them with a command for each, in several lines. `spec.profile` is the one it uses, for a tab's label.
- **`spec.env` has to reach the program now**: the profile's config directory is in it. It was always empty before.
- `SavedSession::label()` is what to show: `claude`, `claude:work`, or `claude:home, claude:work`. `profiles()` has only the names, as in `--json`.
- `list` can't return an error: when `config.toml` can't be read, it leaves out the profiles' and says so in the log, without the reason, which would quote the config. The commands use `list_with` with a config they read themselves, and refuse.
- The same id in two config directories, as after copying `~/.claude`: both are listed, and `matching` returns both, also for a whole id. A surface that picks by id has to say so, or also compare `label()` and `dir`.
- A relative config directory, in a profile or in the user's own variable, is taken as `cliws run` would from here (a profile's own start directory first), and is passed on in full when resuming. This settles the note in ticket 02. In the window, "here" is where `cliws-app` was started. Not handled: when several profiles share a directory and give it as a relative path, the commands shown mean another one once you run them in the session's directory.
- With `config_dir` and a variable in the same profile, `config_dir` wins, as in `launcher::plan`. A variable for another tool, such as `CODEX_HOME` in a Claude profile, doesn't count: `codex` can't be started with that profile.
- `CODEX_HOME` and `~/.codex` are already looked in; the Codex adapter only has to read them (ticket 08).
- The log names a file it skips, as B4 asks, so with `CLIWS_LOG=debug` the path of a profile's config directory can be in it. No other value of a profile's variables is.
- Not covered by a test: two config directories whose `projects` are one directory through a link. Those are listed twice, with the same id, so resuming refuses.
