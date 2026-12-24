---
name: next
description: Show where every CLI Workspaces spec and ticket stands, and which step of the spec-driven flow comes next.
disable-model-invocation: true
argument-hint: "[feature]"
---

# Where things stand

Read only: change no file, and don't start the next step yourself.

1. Read `specs/README.md` for the steps and what each status means.
2. Collect the `Status:` and `Blocked by:` lines of every `specs/*/spec.md` and `specs/*/tickets/*.md`. If the user named a feature, only that one.
3. Look at `git worktree list` and `git branch --no-merged master`. A ticket may be further along on another branch: compare with `git show <branch>:<ticket path>` when the names suggest it.
4. Report, one block per feature that isn't `shipped`:
   - the spec's status, and its open questions if it has any;
   - tickets: how many are done, which are in progress (and on which branch), which are **ready**, which are blocked and by what;
   - anything inconsistent: a ticket `done` with unticked boxes, `in progress` with no branch or changes to show for it, a blocker that doesn't exist, a behavior (`B<n>`) no ticket covers, a spec still `agreed` with every ticket finished.
5. End with **one** next step, as a command to type, such as `/build specs/session-history/tickets/02-list-gemini.md`.

With no specs yet, say so in one line, name the next milestone in CLAUDE.md, and suggest `/grill` for it.

| Situation | Next step |
|---|---|
| Only an idea | `/grill <idea>` |
| Grilled in this session, not written down | `/spec` |
| Spec is `draft` | Settle its open questions, then the user says yes |
| Spec is `agreed`, no tickets | `/tickets <feature>` |
| A ticket is ready | `/clear`, then `/build <ticket>` |
| Several are ready | The same, each in its own worktree |
| All finished | `/retro` in the session that built the last one |
