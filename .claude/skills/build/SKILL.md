---
name: build
description: Build one CLI Workspaces ticket test-first, up to a passing build.cmd check, updated docs and a review. Comes after /tickets.
disable-model-invocation: true
argument-hint: "<ticket path, or a small change in words>"
---

# Build one ticket

One ticket per session. Without a ticket (a small change, or straight from `/grill`), write the "Done when" list in the conversation, get a yes, and skip the steps about ticket files.

## 1. Get ready

1. Read the ticket, its spec, the decisions the spec links to, `GLOSSARY.md` and `specs/test-seams.md`. Say the ticket's title.
2. **Stop and tell the user** if the spec isn't `agreed`, a blocker isn't `done`, or the ticket is `in progress` somewhere else (`git worktree list`, other branches).
3. Check the tree. On `master`, suggest a branch such as `feat/<feature>`. With changes that aren't part of this ticket, ask before touching anything. Other sessions may be working in other worktrees: stay in this one, and never use a bare `git stash`.
4. Note the starting commit (`git rev-parse HEAD`) for the review, and set the ticket to `Status: in progress`.
5. If the ticket depends on a ❓ tool fact, verify it now (read only, never credentials) and update the table in CLAUDE.md. If it turns out false, go to "When the plan is wrong".

## 2. Red, then green

Call the Skill tool with `tdd`, and take the "Done when" list one line at a time, at the seams the spec chose. **Every behavior the ticket covers gets a test that was red first.** Don't write tests ahead, and don't build for later tickets.

When they're green, call the Skill tool with `e2e` for the journey the ticket makes possible. Only a ticket nobody can see yet, such as tidying up first, goes without one, and then its Notes say so.

A bug that turns up on the way, in code that was there before: use `fix` if this ticket needs it, else write it down for the user.

Where code goes: rules and logic in the core library, so that the command, the TUI and the window call the same function. Tool facts go only in that tool's adapter. The window's commands stay thin wrappers.

## 3. Prove it

1. Run `cmd.exe //d //c ".\\build.cmd check"` (Bash tool). It covers both crates and must pass. If anything under `desktop/` changed, run `build.cmd e2e` too. Report a failure as it is, even one that looks unrelated.
2. Use the thing: run the command, or open the TUI or the window, with `CLIWS_HOME` set to a scratch directory. For the window, look at the screenshots in `target/e2e/` and give the user their full paths.
3. Update what the change made out of date:
   - the page in `docs/`, and `docs/safety.md` if a promise there is affected;
   - the `(unreleased)` section of `CHANGELOG.md`, for people using the app;
   - CLAUDE.md: the CLI surface, the architecture tree, the milestone;
   - `desktop/ui/README.md` when UI modules changed.

## 4. Review

Call the Skill tool with `audit`, giving it the starting commit and the spec. Fix what it finds, or say why not, and run `build.cmd check` again if code changed.

## 5. Finish

1. Tick the boxes that are really true, fill in **Notes** with what the next ticket should know, and set `Status: done`. If it was the last one, set the spec to `shipped`.
2. Tell the user what works now and how to try it, which test covers which behavior and what has none, and which tickets just became ready.
3. **Ask before committing.** Suggest a message in this repository's style: a plain sentence about what changed for the user, then the why. The ticket file goes in the same commit. Never push on your own.

## When the plan is wrong

If the code or a tool turns out to work differently than the spec says, stop building. Tell the user what you found and what you suggest. Once they agree, change the spec first, then the ticket, then the code. Never make a test pass by quietly building something else, and never tick a box for it.

If a behavior would break one of CLAUDE.md's hard rules, don't build it, whatever the ticket says.
