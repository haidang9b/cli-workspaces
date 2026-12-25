# Specs

How bigger changes to CLI Workspaces get built: agree on the behavior first, write it down, then build it in small pieces that each work on their own. The steps are Claude Code skills in [`.claude/skills/`](../.claude/skills/). Type them in order:

| Step | What happens | What it leaves behind |
|---|---|---|
| `/grill <idea>` | Checks the idea against the hard rules, then interviews you until every decision is made | Terms in [GLOSSARY.md](../GLOSSARY.md), sometimes a file in `decisions/` |
| `/spec` | Writes down what was agreed. You read it and say yes | `<feature>/spec.md` |
| `/tickets <feature>` | Cuts the spec into tickets that can each be built in one session | `<feature>/tickets/NN-<slug>.md` |
| `/build <ticket>` | Builds one ticket test-first, runs `build.cmd check`, updates the docs, reviews itself | Code, tests, docs, a ticket marked `done` |
| `/audit [base]` | Checks a diff against CLAUDE.md's rules and against the spec. `/build` runs it for you | A report |
| `/retro` | After a build: what should change so the next one goes better | Proposed checks, tests or rules |

`/next` shows where every feature stands and which step is next.

The rest work on their own, with or without a spec. Claude also uses them by itself when they fit, except the last, which you type:

| Skill | What for |
|---|---|
| `/tdd <behavior>` | Any new behavior: a test that fails, the code that makes it pass, then the next one |
| `/e2e <journey>` | A test that uses the real `cliws`, TUI or window the way a person does |
| `/investigate <what goes wrong>` | Reproduces a bug and proves its cause. Changes nothing |
| `/diagnosing-bugs <what goes wrong>` | A hard bug: only sometimes, only on one computer, slow, or back after a fix. Finds a check that shows it, for `/investigate` to go on with |
| `/fix <what goes wrong>` | Finds the cause, writes a test that fails because of it, then fixes it |
| `/domain-modeling <word or decision>` | Settles what a word means, or records why something is the way it is |
| `/codebase-design <what>` | The shape of a module: what it offers, what it hides, where it lives, how it's tested |
| `/improve-codebase-architecture [area]` | Finds the few places where the code's shape gets in the way, reports them with diagrams, and settles the one you pick |

**Every new feature and every fix comes with a test.** A feature someone can use also gets an end-to-end one. `/build` writes them, `/audit` reports a missing one as a must-fix.

Run grill, spec and tickets in **one session**, so the later steps still have the reasons behind each decision. Then `/clear`, and start each ticket fresh: a ticket and its spec are all a build needs.

## When to skip it

- **A bug**: `/fix`. **A small change** with one obvious result: `/tdd`. Docs, CHANGELOG and `build.cmd check` still apply.
- **Something that fits in one session** but has open questions: `/grill`, then `/build` straight away, no spec.
- **Code that's hard to change or test**: `/improve-codebase-architecture`. The change you pick goes to `/build`, or through `/spec` when it's big.
- **Anything bigger**, such as a milestone, a new panel, or a change in all three surfaces: the whole flow.

## Files

```
specs/
  README.md            # this page
  test-seams.md        # where tests go in this repository, and how to run them
  evals.md             # how the skills themselves are tested
  decisions/<slug>.md  # one decision each: hard to undo, surprising, and a real trade-off
  <feature>/
    spec.md            # what it does, as numbered behaviors (B1, B2, ...)
    tickets/NN-<slug>.md
```

Features and decisions are named, not numbered, so two branches never pick the same number. Everything here is tracked in git and travels with the code.

Specs live here and not in `docs/` because `docs/` is the user guide: `dist.ps1` puts that whole folder into the zip and the installer.

## Statuses

Each file has a `Status:` line near the top. These are the only values:

| File | Status | Means |
|---|---|---|
| `spec.md` | `draft` | Still being written, or has open questions. Don't build it |
| | `agreed` | The user said yes. Only the user can move it here |
| | `shipped` | Every ticket is `done` or `dropped` |
| ticket | `todo` | Nobody has started |
| | `in progress` | A session is on it |
| | `done` | Its boxes are ticked and `build.cmd check` passed |
| | `dropped` | Won't be built; the ticket says why |

A ticket is **ready** when it is `todo`, its spec is `agreed`, and everything in its `Blocked by:` line is `done`.

**When the plan turns out wrong** while building, change the spec first and say so to the user, then the code. A changed behavior keeps its number; a removed one is struck through, not renumbered, because tickets point at it.

**After shipping**, a spec is a record of what was agreed. The code, `docs/` and CLAUDE.md say what is true now.

## Several tickets at once

Ready tickets that don't block each other can be built side by side, each in its own git worktree, saved as a workspace:

```cmd
git worktree add ..\cliws-list-gemini -b feat/list-gemini
cliws ws add list-gemini ..\cliws-list-gemini --folder cliws --pane claude
```

Open the workspace, and type `/build <ticket>` in its session. The specs and tickets must be committed first, or the worktree won't have them. Each session edits only its own ticket file, so tickets don't conflict when the branches are merged.

You start each session and type each command yourself. That's the "no automation of the conversation" rule, and it holds for our own work too.

In a CLI that doesn't load Claude Code skills, ask it to follow the file, for example `.claude/skills/build/SKILL.md`. They are plain Markdown.

## Credits

The flow, the interview in `/grill`, and the four skills about design, words and hard bugs are adapted from [mattpocock/skills](https://github.com/mattpocock/skills) (MIT, © 2026 Matt Pocock), rewritten for this repository.
