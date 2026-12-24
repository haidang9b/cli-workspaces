---
name: spec
description: Write down what was agreed in this conversation as a CLI Workspaces spec in specs/<feature>/spec.md. Comes after /grill.
disable-model-invocation: true
argument-hint: "[feature-name]"
---

# Write the spec

Turn this conversation into `specs/<feature>/spec.md`. Don't interview again: write what was decided. What wasn't goes under **Open questions**, never filled in by you.

If this conversation settled nothing, for example after a `/clear`, stop and suggest `/grill <idea>`.

1. **Name it** in a few words with dashes, the way the user talks about it: `session-history`, not `m3`. If the directory exists, update that spec instead of starting a second one.
2. **Read** `GLOSSARY.md`, `specs/decisions/` and `specs/test-seams.md`, and the code you haven't looked at yet.
3. **Fill in [template.md](template.md).** What makes it good:
   - **Behaviors are the spec.** Each `B<n>` is one thing someone can see or check, with its surface and, where it matters, what happens when it fails. "Handles errors well" isn't one. "B7. A session file that can't be read is skipped; the rest are still listed" is.
   - Refusals count: what must *not* happen gets its own number.
   - Tickets, tests and the review all point at these numbers, so never renumber them.
   - Name modules and functions where that was decided, but no line numbers and no code, except a small type or file format that says it better than words.
   - Leave a section out if there's nothing to say, apart from **Hard rules** and **Out of scope**.
4. **Pick the seams** from `specs/test-seams.md`: the highest that can see each behavior, and as few as possible. Every behavior needs one, and every feature someone can use needs an end-to-end journey for each surface it is on. If a behavior can only be checked by hand, say why, and how.
5. **Read it once as a stranger.** Could someone build this without this conversation? Do two behaviors contradict? Is a glossary word used loosely?
6. **Show the user** the path, the behaviors, the seams and the open questions, and ask whether to mark it `agreed`. It stays `draft` until they say yes and no question is open.

Then the next step is `/tickets <feature>`, still in this session. Don't commit unless the user asks.
