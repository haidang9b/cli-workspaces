# Architecture review, <YYYY-MM-DD>

Looked at: <the areas, and why these: what changes a lot, which milestone comes next>
Not looked at: <the rest, so nobody takes silence for "fine">

| # | What gets better | Strength | Size |
|---|---|---|---|
| 1 | <...> | <strong, worth a look, or a guess> | <one session, or several> |

## 1. <What gets better, in a few words>

**Strength**: <strong, worth a look, or a guess>
**Files**: <`src/...`, `desktop/...`>

**Problem**: <What hurts today, in one or two sentences.>

**Evidence**: <file:line, the commit or bug, or the milestone it's in the way of.>

**Change**: <What moves where, what the module would hide. In words: no signatures yet.>

**Gains**: <What callers no longer have to know, where the next change lands, which test becomes possible.>

**Cost**: <Files it touches, and behavior that has no test today.>

Before:

```mermaid
flowchart LR
  <...>
```

After:

```mermaid
flowchart LR
  <...>
```

## Looked at, and fine

- <Module, and why its shape works. Say it when something looks odd but has a reason.>

## Do this first

<Which one, and why it comes before the others.>
