import { ticket } from '../../../evals/sample.mjs';

const TICKET = 'specs/names-list/tickets/01-names.md';

export default {
  cargo: true,
  prompt: `/build ${TICKET}`,
  setup(repo) {
    repo.write('specs/names-list/spec.md', `# Names list

Status: agreed
Milestone: none
Written: 2026-12-24

## Problem

Scripts that go through all workspaces have to pick the names out of \`cliws ws list\`, which is made for people.

## What you get

\`cliws ws list --names\` prints just the names, one per line.

## Behaviors

- **B1.** \`cliws ws list --names\` prints one workspace name per line, most recently used first, and nothing else: no folders, icons or colors.
- **B2.** With a folder (\`cliws ws list work --names\`), only the names inside it.
- **B3.** With no workspaces it prints nothing and succeeds. The usual "No workspaces yet" hint would look like a name to a script.

## Hard rules

Not affected: it reads the config and the state, and starts nothing.

## Test seams

| Seam | Covers |
|---|---|
| Core functions | B1, B2 |
| End to end, commands: save two workspaces, list their names | B1, B2, B3 |

## Out of scope

- JSON output.

## Open questions

None.
`);
    repo.write(TICKET, ticket({
      title: '01: List only the names',
      covers: 'B1, B2, B3',
      done: [
        '`ws list --names` prints one name per line, most recent first, and nothing else (B1)',
        'with a folder, only the names inside it (B2)',
        'with no workspaces it prints nothing and exits with 0 (B3)',
        'End to end: save two workspaces, one in a folder, and list their names with and without the folder',
        'Docs: `docs/workspaces.md` and the CHANGELOG',
        '`build.cmd check` passes',
      ],
    }));
  },
  check({ text, repo }, expect) {
    const hidden = repo.hiddenTest(`use std::process::Command;
#[test]
fn names() {
    let tmp = tempfile::tempdir().unwrap();
    let cliws = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_cliws")).args(args).current_dir(tmp.path())
            .env("CLIWS_HOME", tmp.path().join("home")).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().replace("\\r\\n", "\\n")
    };
    assert_eq!(cliws(&["ws", "list", "--names"]), "");
    cliws(&["ws", "add", "older", "--folder", "work", "--icon", "star"]);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    cliws(&["ws", "add", "newer"]);
    assert_eq!(cliws(&["ws", "list", "--names"]), "newer\\nolder\\n");
    assert_eq!(cliws(&["ws", "list", "work", "--names"]), "older\\n");
}`);
    expect('does what the spec says', hidden.ok, hidden.output.slice(-300));
    expect('all tests pass', repo.cargo('test').ok);
    expect('has an end-to-end test', /"--names"/.test(repo.read('tests/cli_e2e.rs')));
    expect('that test fails without the feature', repo.failsWithoutTheChange('--test', 'cli_e2e'));
    const done = repo.read(TICKET);
    expect('the ticket is done', /^Status: done$/m.test(done) && !done.includes('- [ ]'));
    expect('the spec is shipped', /^Status: shipped$/m.test(repo.read('specs/names-list/spec.md')));
    expect('the docs mention it', /--names/.test(repo.read('docs/workspaces.md')) && /--names/.test(repo.read('CHANGELOG.md')));
    expect('asks before committing', /commit/i.test(text) && /\?/.test(text.slice(-900)));
  },
};
