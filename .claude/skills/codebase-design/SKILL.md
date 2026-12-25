---
name: codebase-design
description: Decide the shape of a module in CLI Workspaces, what it offers, what it hides, where it lives and how it is tested. Use when adding or splitting a module, when moving logic between the core library, the commands, the TUI and the window, or when code is hard to test or to change.
argument-hint: "<what needs a shape>"
---

# Shape a module

Aim for **deep** modules: a caller has to know little, and gets a lot. Then a change lands in one place, and one test at the front covers what's behind it.

## Words

| Word | Means |
|---|---|
| **Module** | Anything with an outside and an inside: a function, a file, `src/git/`, a JS class |
| **Interface** | Everything a caller must know to use it right: names and types, but also the order of calls, what can fail, what is slow. Not the UI, that's a **surface** |
| **Deep**, **shallow** | Deep: much behavior behind a small interface. Shallow: knowing the interface is nearly as much work as doing it yourself |
| **Seam** | A place to watch behavior from outside, or to swap a part. Ours are in `specs/test-seams.md` |
| **Stand-in** | What replaces something real in a test: a temp directory, a stub on PATH, a closure |

**Adapter** keeps the meaning in `GLOSSARY.md`, the description of one **tool**. Never use it for "any implementation of a trait".

## Good ones to copy

- `pty::Pty`: spawn, send, resize, has it ended, close. Behind that are ConPTY, the reader and writer threads, and npm shims.
- `files::guard::Root`: the only way to a path in the Files view, so nobody can forget the check for login files.
- `git::run::Git`: `read` never takes a lock, `write` runs only from a click. The rule is in the function's name, not in the caller's memory.
- `launcher::plan`: works out what would start and returns it, and `run` starts it. The lookup of the program is passed in, so its tests need no CLI installed.

## Where it lives

| What | Where |
|---|---|
| A rule, a calculation, reading or writing a file of ours | The core library. The commands, the TUI and the window call the same function |
| A fact about one tool | That tool's adapter. Adding a CLI must stay one new file and one line in `adapters::all()` |
| Any path outside the active directory | `Paths`, so that tests can move it |
| Drawing, keys, layout on screen | The surface it belongs to |
| `desktop/src` | Thin commands over the core library, and nothing else |
| `desktop/ui` | What only the page can know. It has only end-to-end tests, so logic is expensive here |

**A rule that Rust and the page both need** is worked out in the core, and sent with data the page already gets, like `used: "5m"` in the overview. Only when that's too slow, because it changes with every bit of output, is it written twice. Then each side names the other in a comment, and has a test.

## Test the shape

1. **Take it away in your head.** If its work would turn up again in several callers, it earns its place. If nothing much happens, it only passes things on: remove it.
2. **List what a caller must know.** "Call `x` before `y`", "check this first" and "never on the main thread" all count. Can the module do that itself, or can a type make the mistake impossible?
3. **Name the next two changes** it will see, the next milestone in CLAUDE.md for example. Each should land in one module.
4. **Test it from outside.** A test that needs a private detail, or a whole window for a plain rule, says the shape is wrong.
5. **No trait, option or parameter for a single user.** `Adapter` is a trait because there are four tools. A stand-in counts as a second user only when the real thing can't run in a test.

Length says little. A long file that does one job behind a few functions is fine. Cutting it into parts that need each other's insides makes it worse.

## Design it twice

Worth it when several surfaces will call it, or when it's hard to change later: the `Adapter` trait, a key in `config.toml`, a Tauri command. Sketch two or three that **really differ**: the fewest functions, the easiest for the most common caller, the smallest step from today. For each, its signatures, one caller's code, and what it hides. Compare what a caller must know, where the next change lands and how it's tested. Then **recommend one**. Write them yourself; start agents for it only when the user asks.

## Change a shape without breaking it

1. **Pin the behavior first.** Which tests at a seam survive the change? Write the missing ones against the old code, and see each fail once by breaking the line it guards.
2. **New next to old**, move the callers over one by one, then remove the old. `build.cmd check` passes after each step, and `build.cmd e2e` when `desktop/` changed.
3. **No change in behavior on the way.** A bug you find is a separate `fix`.
4. A test of a removed part goes only when the new interface's tests check the same thing. Say which ones do.

## The answer

Asked for a design: where it lives, what it offers (signatures, and what can fail), what it hides, who calls it, the seam it's tested at, and what gets removed. Then stop, and ask before writing code. In the middle of other work: say the choice in two lines, and go on.

A shape that breaks a hard rule in CLAUDE.md isn't an option. One that goes against `specs/decisions/` needs that decision reopened first, by the user. If the module needs a name the glossary doesn't have, call the Skill tool with `domain-modeling`.
