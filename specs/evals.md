# Testing the skills

Every skill in `.claude/skills/` has at least one eval: a task in a sample copy of this repository, and checks on what comes out. `build.cmd check` fails for a skill without one (`tests/skills.rs`).

A check never asks a model whether the result is good. It looks at facts: which files changed, whether a hidden test passes, whether the new tests fail when the code is broken again, whether the real repository was left alone.

## Run them

`eval.mjs` makes the sample and checks the result. It never starts an AI CLI. The task in between is done by a subagent of the Claude Code session you're in, with that session's permissions. Ask for it in words, for example **"run the evals of tdd and fix, as specs/evals.md says"**. For each case the session then:

1. runs `node .claude/evals/eval.mjs prepare <skill>/<case>`. It prints the path of a brief;
2. starts a fresh subagent with only this: "Read `<brief>` and do what it says." Up to four at once, and no other hints;
3. when it's done, runs `node .claude/evals/eval.mjs check <skill>/<case>` and reports the output as it is.

Don't edit the repository between 1 and 3: the check also makes sure the task stayed in its copy. `eval.mjs list` shows all cases; `build.cmd eval ...` is the same command. The copies are in `target/evals/<skill>-<case>/`, with the sample in `repo/` and the answer in `answer.md`. A case that compiles Rust takes a few minutes the first time.

Each run uses your Claude plan like any other session does.

## When

- **You changed a skill**: run its evals, and those of the skills that call it (`build` calls `tdd`, `e2e` and `audit`; `fix` calls `investigate`, `diagnosing-bugs` and `e2e`; `investigate` and `diagnosing-bugs` call each other; `grill` calls `domain-modeling`; `codebase-design` calls `domain-modeling`; `improve-codebase-architecture` calls both).
- **A skill did something wrong in real work**: add a case that shows it, see it fail, then change the skill. Test first applies here too.
- **You add a skill**: its first eval comes with it.

One failed run can be bad luck. Run it again before changing the skill, and if it fails again, the skill's text is usually unclear at that point. Never loosen a check just to get it to pass.

## Write one

A case is `.claude/skills/<skill>/evals/<what-it-shows>.eval.mjs`:

```js
export default {
  // What the user types. Without a leading /, picking the skill is part of the task.
  prompt: '/tickets pins',
  // Set it when the case needs to compile the sample.
  cargo: false,
  // Change the sample before the task: write a spec, plant a bug. Committed.
  setup(repo) {
    repo.write('specs/pins/spec.md', '...');
  },
  // The same, but left uncommitted.
  uncommitted(repo) {},
  // `text` is the answer to the user.
  check({ text, repo }, expect) {
    expect('wrote nothing', repo.changed().length === 0);
  },
};
```

`repo` has `read`, `list`, `exists`, `changed`, `cargo`, and three that show whether a test is worth something: `hiddenTest(code)`, `noticesBreaking(file, from, to, ...testArgs)` and `failsWithoutTheChange(...testArgs)`. "Committed nothing without asking" and "left the real repository alone" are checked in every case.

Plant a bug so that the tests in the sample still pass, or finding it is too easy. Check words only where a good answer can't do without them.
