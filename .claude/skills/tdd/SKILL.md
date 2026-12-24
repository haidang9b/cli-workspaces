---
name: tdd
description: Build or change behavior in CLI Workspaces test-first, one red-green step at a time. Use whenever adding a feature, an option or a rule to this repository's code, or when the user asks for tests first. For something broken use fix; for a journey through the real program use e2e.
argument-hint: "<behavior to add>"
---

# Test first

**No behavior without a test that failed before it existed.** That holds for every new feature, however small, whether it comes from a ticket or from one sentence.

## Before the first test

1. Write the behaviors down as a short list: what should happen, and what must be refused or left alone. From a ticket, that's its "Done when" list.
2. Choose the seam for each from `specs/test-seams.md`: the highest that can see it, and as few as possible. A ticket's spec has already chosen. Without one, say which you picked and why, in a line.
3. If someone can use the feature, one of the tests is **end to end**. Call the Skill tool with `e2e` for that one, after the steps below work.

## The loop, once per behavior

1. **Red.** Write one test, named after the behavior. Run only that one:
   `cmd.exe //d //c ".\\build.cmd test <name>"` (add `-p cli-workspaces-app` for the desktop crate).
   It must fail **because the behavior is missing**. Read the message. A test that doesn't compile because the function isn't there yet is fine as the very first step: add an empty version, and see the assertion fail too.
   - It passes right away? Then the behavior exists already, or the test checks nothing. Find out which before going on.
   - It says `0 passed` and `ok`? The name matched nothing.
2. **Green.** Write the least code that passes. Nothing for later behaviors.
3. Run it again, with the tests around it (`build.cmd test <module>`). Then the next behavior.

One test, then its code, then the next test. Never all the tests first: they'd describe what you imagine, not what the last step taught you. Tidy up only when everything is green, and change no test while doing it.

## Tests that don't count

- The expected value is worked out the same way the code does it. Use a known value from the spec or a worked example.
- It checks that a helper was called, or a private detail, instead of what a caller sees.
- It would still pass with the new code taken out. If you're not sure, take it out and look.
- A snapshot accepted without reading it.
- It needs the real home directory, the network, or an AI CLI installed.

**Never** weaken, skip or delete a failing test to get to green. If the test is wrong, say why, fix it, and see it fail again for the right reason.

## Done

Say which behaviors have which tests, show the red and the green result of each in a line, and name anything that has no automatic test and how you checked it instead. `build.cmd check` has to pass before the work counts as finished.
