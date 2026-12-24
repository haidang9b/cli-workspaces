---
name: audit
description: Review a CLI Workspaces diff on two separate questions, whether it follows CLAUDE.md's hard rules and conventions, and whether it does what its spec says. Use at the end of a ticket, or when the user asks to check a branch or change against the rules or the spec. For a general bug hunt, use code-review instead.
argument-hint: "[base commit or branch] [spec path]"
---

# Review against the rules and the spec

Two questions, answered separately, because a change can pass one and fail the other:

- **Rules**: does it keep CLAUDE.md's hard rules and conventions?
- **Spec**: does it do what was agreed, all of it, and nothing else?

It only reports. Whoever asked for the review does the fixing.

## 1. Pin the diff

- **Base**: the commit or branch you were given, else `git merge-base master HEAD`. Check that it resolves (`git rev-parse`).
- **Diff**: `git diff <base>`, which includes changes not committed yet, plus new files from `git ls-files --others --exclude-standard`.
- **Spec**: the path you were given, else the one whose tickets changed in this diff. If there's none, skip that half and say so.

If the diff is empty, stop here.

## 2. Search for red flags

```bash
bash .claude/skills/audit/red-flags.sh <base>
```

It prints added lines, new files included, that often but not always break a rule: `unwrap()` outside tests, `innerHTML`, URLs, forced git, credential names, deleted files, and code added without any test. Pass the hits to the Rules reviewer: each needs a look, and many will be fine. No hits doesn't mean no problems.

## 3. Two reviewers, side by side

Start both with the Agent tool in one message, as `general-purpose` agents with a fresh context. Give each one the base, both diff commands, and "Read only: change nothing. Report only what you checked in the code, with file and line." A small diff (roughly under 150 lines) doesn't need agents: do both halves yourself, one after the other.

**Rules reviewer** gets the red-flag hits and this list:

> Read CLAUDE.md, CONTRIBUTING.md, and desktop/ui/README.md if the UI changed. Report each place where the diff breaks a written rule, and quote the rule. Hard rules first:
> 1. Does anything write to a session that isn't the user's own key or paste, or a standard terminal answer? Does anything start a program without a click, a key or a saved layout?
> 2. Could it read, copy, show or log a credential, a token, an env value, or what a conversation says? Is a git remote URL cleaned (`git::clean_remote`) before it's shown or logged?
> 3. Is there any network traffic that CLAUDE.md doesn't explicitly allow?
> 4. Does it write to a tool's files? Only through `sync`, with backup, merge and dry run. Session files are never written, moved or locked.
> 5. Git: does anything that runs on a timer take locks (`--no-optional-locks` avoids it)? Does anything change a repository without a click, or force something?
>
> Then the conventions:
> 6. Is a tool-specific fact (name, path, env var) anywhere other than its adapter?
> 7. Is a rule or some logic written twice, or only in one surface, when it belongs in the core library?
> 8. Processes: found with `detect::find_binary`, `.cmd` shims handled, no console window from the desktop app (`detect::capture` sees to it)?
> 9. `unwrap` / `expect` outside tests without a comment saying why it can't happen? `println!` in the TUI?
> 10. UI: untrusted text only through `textContent`? Changing tooltips through `setTip`? Nothing slow in a sync Tauri command?
> 11. `config.toml` written through `ConfigFile` (keeps comments)? What does an older cliws do with a new key?
> 12. Tests: **does every new behavior and every fix have one, and a feature someone can use an end-to-end one? Missing is must fix.** Would it still pass if the behavior broke? Could it touch the real home directory, or need a tool installed? Was an existing test weakened, skipped or removed?
> 13. Did docs/, CHANGELOG.md and CLAUDE.md keep up?
>
> Skip what fmt and clippy already check. Mark each finding **must fix** (breaks a written rule) or **consider** (your judgement).

**Spec reviewer** gets the paths of the spec and the ticket:

> Read the spec, then the diff and the code around it. For each behavior the ticket covers, say **met**, **partly** or **missing**, and name the code and the test that show it. Without a test it is at most **partly**, unless the spec says it is checked by hand. Report behaviors that look done but are wrong, ticked boxes that aren't true, tests that don't check what their name says, anything built that the spec doesn't ask for or lists under Out of scope, and glossary words used wrongly in names or text. Quote the spec's line for each finding.

## 4. Report

Check each finding against the code yourself, and drop what doesn't hold. Then:

```
## Rules
<must fix first, then consider: file:line, what, which rule>

## Spec
<a line per behavior: met / partly / missing, then the other findings>
```

Keep the two apart, and don't rank one against the other. End with the count in each, and the worst one of each. If there's nothing, say that plainly.

This doesn't replace looking for bugs. After a large or risky change, suggest `/code-review` as well.
