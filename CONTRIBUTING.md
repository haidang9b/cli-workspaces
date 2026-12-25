# Contributing to CLI Workspaces

Thanks for your interest. Bug reports, fixes, documentation and adapters for more CLIs are all welcome.

## Before you start

For anything bigger than a small fix, please [open an issue](https://github.com/haidang9b/cli-workspaces/issues) first, so we can agree on the approach before you spend time on it.

CLI Workspaces has two hard rules. A change that breaks either one won't be merged, however useful it is:

1. **Wrap, never rewrite.** CLI Workspaces starts the real, installed CLIs in real terminals and passes keys and output through untouched. It has no chat of its own, never calls a model API, and doesn't re-implement a CLI's own features (tools, permissions, slash commands, MCP clients, login).
2. **Nothing that could put an account at risk.** No reading or reusing a CLI's credentials, no network traffic to AI providers, nothing that types into a session on its own (auto-prompt, auto-approve, auto-continue, macros, "send to agent" buttons), no switching accounts to get around limits, no patching the CLIs or their internal files, and no secrets stored anywhere.

The full text of both rules, the architecture and the conventions are in [CLAUDE.md](CLAUDE.md). It's written for Claude Code, and it's also the contributor reference: please read the rules and the part about the area you're changing. What users are promised is in [Safety and privacy](docs/safety.md).

## Set up

On Windows you need Rust and the Visual Studio C++ Build Tools; the steps are in [Install > Build from source](docs/install.md#build-from-source). Then:

```cmd
git clone https://github.com/haidang9b/cli-workspaces.git
cd cli-workspaces
.\build.cmd check
```

`build.cmd` is a thin wrapper around `cargo` for Command Prompt:

```cmd
.\build.cmd               :: debug build
.\build.cmd release       :: optimized build -> target\release\cliws.exe
.\build.cmd app           :: the desktop window, optimized -> target\release\cliws-app.exe
.\build.cmd run ws list   :: build and run cliws with args
.\build.cmd run-app       :: build and open the desktop window (debug)
.\build.cmd test [name]   :: tests, optionally filtered by name
.\build.cmd fmt           :: format
.\build.cmd check         :: fmt check + clippy (warnings are errors) + all tests
.\build.cmd e2e           :: end-to-end tests in the real window (a few minutes, two windows at a time)
.\build.cmd dist          :: release build of both programs, zipped, with release notes, in dist\ (no installer)
```

On Linux and macOS, run the same `cargo` commands directly; `check` is `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`.

VS Code is set up in `.vscode/`: rust-analyzer with clippy, build/test tasks through `build.cmd` (Ctrl+Shift+B builds), and an MSVC debugger launch config.

Set `CLIWS_HOME=<some folder>` while trying things, so your real config and workspaces stay clean.

## Making a change

- **`.\build.cmd check` must pass.** That's formatting, clippy with warnings as errors, and every test in both crates.
- **Tests never touch the real home folder.** Every path comes from `Paths`; tests build one on a temporary folder with `Paths::under`.
- **Every new feature and every fix comes with a test.** A feature someone can use also needs an end-to-end one: `tests/cli_e2e.rs`, `tests/tui_e2e.rs`, or `desktop/e2e/` for the window (`.\build.cmd e2e`, needs Node 22). A fix needs a test that failed because of the bug. Which kind goes where: [specs/test-seams.md](specs/test-seams.md).
- **No `unwrap()` / `expect()`** outside tests, except for states that can't happen, with a comment saying why.
- **Keep dependencies small.** Prefer std and small crates, and ask in the issue before adding a heavy one.
- **Tool-specific facts live in that tool's adapter** (`src/adapters/`), and nowhere else. Adding a CLI means adding one adapter file and registering it in `adapters::all()`.
- **In the desktop UI**, names and titles are untrusted text: build DOM with `textContent`, never `innerHTML`. No inline scripts, and nothing loaded from the network. [desktop/ui/README.md](desktop/ui/README.md) describes how the UI modules fit together.
- **Update the docs** in [docs/](docs/) when behavior changes, and add a line to the `(unreleased)` section of [CHANGELOG.md](CHANGELOG.md), written for people using the app.

## Pull requests

Keep a pull request to one change, describe what it does and why, and say how you tested it. For UI changes a screenshot helps a lot.

## Reporting bugs

Open an [issue](https://github.com/haidang9b/cli-workspaces/issues) with:

- what you did, what you expected and what happened,
- the output of `cliws --version` and `cliws doctor`,
- your Windows version and the terminal you use,
- anything relevant from the log in `%LOCALAPPDATA%\cli-workspaces\logs\` (run with `CLIWS_LOG=debug` for more).

Logs never contain env var values, but please read what you paste: remove any path or name you'd rather not share.

## Releases

Releases come from git tags, and are made by the maintainer. Date the version's section in [CHANGELOG.md](CHANGELOG.md), commit, and push a tag `v<version>`: GitHub Actions ([release.yml](.github/workflows/release.yml)) checks and builds it and makes a draft release with the installer, the zip and that section as its notes. The installer ([cliws-setup.iss](scripts/cliws-setup.iss), Inno Setup) is built only there, so you don't need Inno Setup on your PC. The steps are in [CLAUDE.md](CLAUDE.md) under Versioning.

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
