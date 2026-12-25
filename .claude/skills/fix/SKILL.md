---
name: fix
description: Fix a bug in CLI Workspaces test-first, with a regression test that fails before the fix and passes after it. Use when the user reports something broken and wants it fixed.
argument-hint: "<what goes wrong, or the cause if known>"
---

# Fix it, test first

**No fix without a test that failed because of the bug.** It proves you fixed this bug, and keeps it from coming back.

1. **Know the cause.** If it isn't proven yet, call the Skill tool with `investigate`, and go on when it has a cause. "This looks wrong" isn't proven.

2. **Red.** Write the regression test at the seam that sees the bug **as the user met it** (`specs/test-seams.md`), and name it after what should happen: `a_workspace_in_work2_is_not_in_work`. Run it, and see it fail with the reported symptom. If no seam can reach the bug, say so: that's a finding of its own. Use an end-to-end test then (Skill tool, `e2e`).

3. **Green.** Make the smallest change that removes the cause, where the cause is, not where it shows. No cleanups along the way, and no check that only hides the symptom. Run the test: green. Run the tests around it.

4. **Make sure the test is what catches it.** Take the fix out for a moment, see red again, and put it back.

5. **Look for its relatives.** Search for the same mistake elsewhere: the other surface, the other tools' adapters, the code next to it. Fix each with its own test, or list what you left and why.

6. **Finish.** `build.cmd check` passes, and the original reproduction no longer shows the bug. Add a line to the `(unreleased)` section of `CHANGELOG.md` that says what works now, for people using the app. If the bug came from a spec that was wrong or silent, correct the spec too.

7. **Report** the cause, the fix, the test with its red and green result, and the relatives. Ask before committing. The commit message says what went wrong for the user, then why.

**Never** change what an existing test expects so that it passes, unless the test itself was wrong. In that case say so, and why.

If the same bug survives two fixes, stop. The cause isn't what you think: tell the user, and call the Skill tool with `diagnosing-bugs`.
