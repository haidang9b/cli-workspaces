[CLI Workspaces](../README.md) › [Documentation](../README.md#-documentation)

# Safety and privacy

CLI Workspaces is built so that, to Anthropic, GitHub, Google or OpenAI, it looks exactly like you running their official CLI by hand. Nothing in it could get an account flagged:

- **It wraps, never rewrites.** It starts the real, installed CLIs and passes your keystrokes through untouched. It has no chat of its own.
- **No AI or API traffic.** CLI Workspaces makes no network calls at all.
- **No credentials.** It never reads, copies or reuses a CLI's login files or tokens. Each CLI logs in by itself.
- **No secrets stored.** No keys, tokens or passwords in config, state, logs or the OS keyring. Profiles refuse them.
- **No automation.** It never types into a session, auto-approves, retries, or switches accounts for you. The only bytes it sends a program on its own are the standard answers every terminal gives when a program asks (cursor position, terminal type). Windows' console needs them to start.
- **Read-only where it matters.** git is only read; the CLIs' config and session files are only checked for existence.
- **Local only.** Everything stays on your machine.
