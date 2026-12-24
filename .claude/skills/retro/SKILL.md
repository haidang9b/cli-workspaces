---
name: retro
description: Look back at a CLI Workspaces build session and propose what to change in the checks, tests, rules or skills so the next one goes better.
disable-model-invocation: true
argument-hint: "[what went wrong, if you already know]"
---

# Look back

Improve what the next session starts with, not the feature. Run this in the session that did the work, before `/clear`.

1. **Find what cost something in this session.** Point at the moment, not at a feeling:
   - something the user had to correct, or explain twice;
   - a bug that got past the tests, or that only the review or the user found;
   - a long search for a file or a fact;
   - a command that failed for the same reason more than once;
   - a spec or a ticket that turned out wrong, too big, or in the wrong order;
   - an instruction in CLAUDE.md or a skill that was ignored, unclear or out of date.

2. **For each, choose the cheapest place that prevents it**, starting from the top:

   | Fix | For |
   |---|---|
   | A type or an API that makes the mistake impossible | Two things that keep getting mixed up |
   | A test, or a lint in `Cargo.toml` or `clippy.toml`, that `build.cmd check` runs | Anything a machine can see |
   | A line in `/audit`: its search or its list | Judgement a reviewer can apply to a diff |
   | A question in `/grill`, or a line in a template | Something that should have been decided earlier |
   | `specs/test-seams.md`, `GLOSSARY.md`, the Tool facts table | A missing fact |
   | A rule in CLAUDE.md | Only what every session has to know |

   CLAUDE.md is long already and loaded every time, so a new line there should replace one or be worth its cost. Look for lines to **remove** as well: outdated, repeated, or enforced by a check now.

3. **Show at most five**, the most costly first: what happened, the change, and the exact text or test. If the session went well, say so and stop. Don't invent any.

4. **Change only what the user picks**, then run `build.cmd check` if code or lints changed. Ask before committing.
