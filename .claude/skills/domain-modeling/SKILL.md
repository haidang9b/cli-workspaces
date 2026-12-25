---
name: domain-modeling
description: Settle what a word means in CLI Workspaces and write it in GLOSSARY.md, or record a decision and its reason in specs/decisions/. Use when a term is new, vague or used for two things, when code or docs disagree with the glossary, when a concept gets renamed, or when someone asks whether a choice should be written down.
argument-hint: "<a word, or a decision>"
---

# Words and decisions

Two files keep everyone, people and CLIs, talking about the same thing. `GLOSSARY.md` says **what a word means**. `specs/decisions/` says **why something surprising is the way it is**. Only reading them needs no skill. This one is for changing them.

## A word

1. **See how it's used now.** The glossary first, then the word and its synonyms in `src/`, `desktop/`, `docs/`, CLAUDE.md, and the text users see. Report what doesn't agree, with the place: "the glossary says X, `folders.rs` means Y".
2. **Try it on concrete cases**, the odd ones above all: "Two workspaces point at that directory. The one you remove, does its **recent folder** come back?" A meaning that can't answer isn't finished.
3. **Propose one word**, with your reason. A plain word that means two things gets its owner in front: **saved session**, not "session". If two concepts share a word, say so even when nobody asked.
4. **The user decides.** If they already have, don't ask again. Then write it down right away, not at the end.

How an entry looks:

```md
**Recent folder**:
A **directory** the user opened without saving it as a **workspace**.
_Avoid_: unsaved workspace, temporary workspace
```

- One or two sentences on what it **is**. How it works belongs in CLAUDE.md, what a feature does in its spec.
- Other glossary words in bold. Under _Avoid_, the words people would really use instead.
- Only words with a meaning of our own. "Timeout" and "thread" don't belong.
- Put it in the group it belongs to. When it settles something under **Not settled yet**, take it out of there, and drop the heading when it's empty.

**When a word changes**, search for the old one and list what still says it. Change the text about it in the glossary, specs and CLAUDE.md. Names in code and text in the app are a change of their own: offer it. A key in `config.toml` or `state.json` is never renamed along the way, because users' files have it, and cliws refuses a whole `config.toml` over one key it doesn't know.

## A decision

Write one only when **all three** are true:

1. it's **hard to undo**: later, changing it costs real work, or breaks users' files;
2. it's **surprising**: someone will look at it and want to "fix" it;
3. there was **a real alternative**, and a reason against it.

Most choices fail at least one. They belong in their feature's spec, or nowhere. Then say which one failed, and don't write a file, even if you were asked whether to.

If it passes, offer `specs/decisions/<slug>.md`, and write it when the user agrees:

```md
# <The choice, as a sentence: "Markdown is edited one block at a time, not in a WYSIWYG editor">

<YYYY-MM-DD>

<One paragraph: the situation, what we chose, why not the other way, and the price of it.>
```

- A rejected idea counts too, if it's sure to be suggested again.
- Link it from the spec it belongs to. Something every session must know also gets a line in CLAUDE.md.
- **When it changes**, rewrite the file with the new date, and name the old way as the one we left, and why. Git keeps the old text. Search for links to it.

## Finish

Say what you wrote and where, which places still use the old word, and what stays open. `build.cmd test --test skills` checks the links. Ask before committing.
