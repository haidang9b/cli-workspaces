# <Feature>

Status: draft
Milestone: <M3, or "none">
Written: <YYYY-MM-DD>

## Problem

<What's annoying or impossible today, from the user's side. Two or three sentences.>

## What you get

<What it's like once this exists, in the words the docs would use. No implementation.>

## Behaviors

<Numbered through the whole spec, grouped by surface. Each one can be checked on its own.>

### Everywhere

- **B1.** <...>
- **B2.** <...>

### `cliws` command

- **B3.** `cliws <...>` prints <...>.

### TUI

### Window

## Hard rules

<How this stays inside CLAUDE.md's rules, in terms of this feature. "Not affected" is fine when it's true.>

| Rule | Here |
|---|---|
| Wrap, never rewrite | <...> |
| No credentials, no secrets stored or logged | <which files are read; what is never opened> |
| Nothing typed into a session | <...> |
| No network | <...> |
| Tool files: read-only, or backup + merge + dry run | <...> |
| Git: a repository changes only on a click, nothing forced | <...> |

## Decisions

- <The choice, and why. Link `../decisions/<slug>.md` when there is one.>

## Where it lives

<Modules that change or appear, and what each is responsible for. New config or state keys, with their defaults, and what an older cliws does with them.>

## Test seams

| Seam | Covers |
|---|---|
| <from specs/test-seams.md> | B1, B2 |
| End to end, <surface>: <the journey, in a sentence> | B1, B5 |

## Out of scope

- <What someone might expect that this doesn't do, and why.>

## Open questions

- <Must be empty before the spec is `agreed`.>
