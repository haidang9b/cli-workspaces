---
name: grill
description: Interview the user until a CLI Workspaces feature is fully decided. The first step of the spec-driven flow, before /spec.
disable-model-invocation: true
argument-hint: "<idea, or a milestone such as M3>"
---

# Settle the idea

Interview the user until nothing about this feature is left to guess. Write no feature code here.

**Facts are your job, decisions are theirs.** Look up anything the code, the docs or this machine can tell you. Never answer a decision for them, and never ask them for a fact.

## 1. Load

Read `GLOSSARY.md`, `specs/decisions/`, any spec that touches this area, the milestone's text in CLAUDE.md, and the code involved. Then say the idea back in two or three sentences, using the glossary's words, so a misunderstanding shows now.

## 2. The gate

Before the first question, hold the idea against CLAUDE.md's two hard rules, **Wrap, never rewrite** and **Account safety**. If any part breaks one:

- say which part and quote the rule;
- offer the closest version that stays inside it. (Example: "approve everything in this tab for me" can't be built. Making the **waiting** dot easier to notice, so the user gets there sooner, can.)
- don't go on with the part that breaks it, even if the user would like to. Continue with what's left.

## 3. Interview in rounds

Think of the feature as a tree: each decision opens the ones that depend on it. A round asks every question that can be answered now. One that depends on another question in the same round waits for the next.

Number questions through the whole interview, and word each so that "yes" accepts your recommendation:

> **Q4. Which saved sessions does the list show at first?**
> All tools together, or only those of the active workspace's directory?
> → I'd show the active workspace's, with a switch for all: it's what you want in most cases, and it's faster.

- Ask only what changes what gets built. When there's one sensible answer, don't ask: list it at the end of the round under **I'll assume**, so the user can object.
- At most five questions a round. Ask the ones that open the most others first.
- Push back. If an answer contradicts an earlier one, the glossary, a decision or the code, say so and ask which is right.
- Test vague answers with a concrete case: "two workspaces point at that directory. Which one does it belong to?"
- Then stop and wait for the answers.

**Look facts up before relying on them.** If a decision depends on a ❓ row in CLAUDE.md's Tool facts, check it on this machine first: `--help`, `--version`, names and shapes of files. Read only. Never open a credentials file, and never quote what a user's conversations say. Update the row when it's verified. If it can't be verified here, it becomes an open question.

## 4. What to cover here

Not a form to fill in. Skip what doesn't apply, but don't finish with one of these silently undecided:

- **Surfaces**: `cliws` command, TUI, window. Which get it now, which later, which never? What's the shared core function behind them?
- **Tools**: does it work the same for all four? What shows for one that isn't installed, or can't do it?
- **What starts and what's typed**: does anything start a program or write to a session? Only from which click or key?
- **What's stored**: `config.toml` (the user's, edited by hand too), `state.json`, or only in the window? A new `config.toml` key makes an older cliws refuse the whole file (`deny_unknown_fields`), so is it worth one?
- **Privacy**: could a secret, a conversation or a private path end up in config, logs or on screen?
- **Tool files**: does it read them? Write them? Then backup, merge and dry run apply.
- **Git**: does it change a repository? Then only from a click, and never forced.
- **When it goes wrong**: missing directory, unreadable or half-written file, a format that changed, two cliws running at once.
- **Size and speed**: how many items, how big are the files, does anything poll? What stays off the UI thread?
- **Windows first**: ConPTY, `.cmd` shims, long paths, and does it still build and run on Linux and macOS?
- **Not in this feature**: what would someone expect that we're leaving out?

## 5. Write down as you go

- **A term gets settled** → add or fix it in `GLOSSARY.md` right away, in its format: what it is in one or two sentences, and the words to avoid.
- **A decision that is hard to undo, and surprising without its reason, and had a real alternative** → offer a `specs/decisions/<slug>.md`: a title, the date, and one paragraph with the context, the choice, and why not the other one. All three must hold; most decisions belong only in the spec.

## 6. Finish

When no question is open, list **Decided**, **Assumed** and **Left out**, and ask the user to confirm. Then say which step comes next, in this same session:

- fits in one session → `/build`;
- anything bigger → `/spec`. Don't `/clear` first: the spec is written from this conversation.
