// The prompt names no skill: picking tdd is part of the task.
const AGO = /pub fn ago\([\s\S]*?\n\}\n/;

export default {
  cargo: true,
  prompt: 'In `cliws ws list`, "45d ago" is hard to read. From 14 days on, show whole weeks instead: "2w ago", "6w ago". 13 days stays "13d ago".',
  check({ text, repo }, expect) {
    const hidden = repo.hiddenTest(`use cli_workspaces::state::ago;
const DAY: u64 = 86_400;
#[test]
fn weeks() {
    assert_eq!(ago(Some(0), 13 * DAY), "13d ago");
    assert_eq!(ago(Some(0), 14 * DAY - 1), "13d ago");
    assert_eq!(ago(Some(0), 14 * DAY), "2w ago");
    assert_eq!(ago(Some(0), 45 * DAY), "6w ago");
    assert_eq!(ago(Some(0), 300), "5m ago");
}`);
    expect('does what was asked', hidden.ok, hidden.output.slice(-300));
    expect('all other tests pass', repo.cargo('test').ok);
    // The new tests against the old code: they have to fail.
    const old = repo.git('show', 'master:src/state.rs').match(AGO)[0];
    const now = repo.read('src/state.rs').match(AGO)?.[0];
    expect('its own tests fail without the change', Boolean(now) && repo.noticesBreaking('src/state.rs', now, `${old}\n`, '--lib', 'state'));
    expect('tests both sides of the limit', /13d ago/.test(repo.read('src/state.rs')) && /2w ago/.test(repo.read('src/state.rs')));
    expect('reports red and green', /fail|red/i.test(text) && /pass|green/i.test(text));
    expect('has an end-to-end test, or says why not', repo.changed().includes('tests/cli_e2e.rs') || /end.to.end|e2e/i.test(text));
  },
};
