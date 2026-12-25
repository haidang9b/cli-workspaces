---
name: improve-codebase-architecture
description: Look for places where the shape of CLI Workspaces' code gets in the way, report the few most worth changing with before and after diagrams, and settle the one the user picks.
disable-model-invocation: true
argument-hint: "[area, e.g. the TUI]"
---

# Improve the architecture

Find the few changes of shape that would make the **next** work easier. It ends with a report and a choice, not with changed code.

## 1. Decide where to look

A clean-up pays off where code still changes. If the user named an area, take that. Otherwise combine:

- **What changes a lot**: `git log -100 --format= --name-only -- src desktop ':!desktop/ui/vendor' | sort | uniq -c | sort -rn | head -25`. Commits here are big, so look at which files change **together** too.
- **What the next milestone touches** (CLAUDE.md, Milestones). This counts most.
- **Where bugs were**: `git log -i --grep=fix --stat`.

Say in one line where you're looking and why. Then read `GLOSSARY.md`, `specs/decisions/`, `specs/test-seams.md` and CLAUDE.md's Architecture and Rules, and call the Skill tool with `codebase-design`: its words and its five tests are what you judge with.

## 2. Look

For one area, do it yourself. For the whole project, start up to three `Explore` agents in one message: the core library, the commands with the TUI, the window (`desktop/src` and `desktop/ui`). Give them the list below, and "Read only. Bring back file, line and what you saw, no advice."

- **A rule written twice**, in two surfaces, or in Rust and in the page. Look for comments like "same rules as", and for functions with the same name.
- **Logic in the window** or in a Tauri command that the core library should have, so that only a slow test reaches it.
- **A fact about one tool** outside its adapter.
- **A module that only passes things on**, or one whose callers all repeat the same steps around it.
- **Something callers must remember**: an order of calls, a check before, a thread it may not run on.
- **One idea in many places**: a small change that took edits in five files. Git history shows these.
- **State that everything can change**, so nobody can say who did.
- **Behavior no test reaches**, or only by opening the window.

A long file isn't a finding by itself. Two unrelated jobs in one is.

## 3. Keep only what holds

Check each one in the code yourself. It stays when all of these are true:

- **There's evidence**: a commit, a bug, a test that can't be written, or a milestone it's in the way of. "It would be cleaner" isn't evidence.
- It passes the first test in `codebase-design`: the new shape takes work off the callers, instead of moving it.
- Users see no difference.
- It breaks no hard rule. If it goes against a file in `specs/decisions/`, leave it out, unless the reason given there is no longer true. Then say so in the candidate.

**At most five**, best first. Fewer is fine, and so is "this part is in good shape".

## 4. Report

Fill in [template.md](template.md) and save it as `target/architecture/<YYYY-MM-DD>.md`, with `-2` for a second one that day. Git ignores `target/`, so nothing lands in the repository. Diagrams are Mermaid, before and after, with few boxes: if one needs explaining, draw it again. The user can read it in the window's Files view, which shows Markdown with Mermaid.

In your answer: the full path, a line for each candidate (what gets better, how strong, how big), the one you'd do first and why. Then ask which one they want to go into. **Don't design it yet, and change no code.**

## 5. Settle the one they pick

1. Work out its shape with `codebase-design`, and design it twice if several surfaces call it. Look facts up yourself. Ask the user for decisions, each with your recommendation.
2. If it needs a new word, or they turn one down for a reason that will still count next year, call the Skill tool with `domain-modeling`. A decision on file keeps the next review from suggesting it again.
3. List the behaviors that must stay as they are, with the test that checks each one today. Those without a test get one **before** anything moves.
4. Name the next step, for the user to type:
   - fits in one session: `/build <the change, in a sentence>`;
   - bigger: `/spec`, still in this session. Its behaviors are the ones that must stay the same, and `/tickets` cuts it so that `build.cmd check` passes after each ticket.
