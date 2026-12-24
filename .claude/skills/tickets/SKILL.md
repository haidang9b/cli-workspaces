---
name: tickets
description: Cut an agreed CLI Workspaces spec into small tickets that each work on their own, in specs/<feature>/tickets/. Comes after /spec.
disable-model-invocation: true
argument-hint: "<feature>"
---

# Cut the spec into tickets

Read `specs/<feature>/spec.md`. If it isn't `agreed`, stop and say what's still open. Look at the code it touches before cutting.

## How to cut

**Each ticket is a thin slice through every layer it needs, and works when it's done.** For most features here that means the core function, one surface that shows it, an end-to-end test, and docs. Tests are part of their ticket, never a ticket of their own at the end. "All the parsing" followed by "all the UI" is the wrong cut: nothing works until the end.

- **The first ticket is the thinnest slice that proves the risky part.** For session history: list Claude Code's saved sessions with `cliws history`, before other tools, search or the window.
- **Then widen**: one more tool, one more surface, one more behavior each.
- **One session each.** A ticket should fit in a fresh session with room to spare. As a rough guide, more than about six behaviors or two surfaces is two tickets.
- **Tidying the code first** gets its own ticket at the front, with no change in behavior.
- **A rename or type change that touches everything** can't be a slice: add the new form next to the old, move callers over, then remove the old one. `build.cmd check` passes after each.
- **Unverified tool facts** (❓ in CLAUDE.md) that the feature relies on come first, as part of the ticket that needs them.
- **Every behavior (`B<n>`) is covered by at least one ticket.** Check this at the end, and say which ticket has each.

`Blocked by:` lists only tickets it truly can't start without. Fewer blockers means more can be built side by side. Two tickets that will edit the same part of the same file should block one another, even if the behavior doesn't need it.

## Agree, then write

Show the list first: for each ticket its title, what works afterwards, the behaviors it covers and what blocks it. Then ask whether anything should be merged, split or reordered. Change it until the user agrees.

Then write one file per ticket from [template.md](template.md), `specs/<feature>/tickets/<NN>-<slug>.md`, numbered from `01` with blockers first. If tickets exist already, continue the numbering and leave finished ones alone.

End with the tickets that are ready now, and the next step: `/clear`, then `/build <path of the first one>`. Don't commit unless the user asks, but point out that worktrees see the tickets only once they're committed.
