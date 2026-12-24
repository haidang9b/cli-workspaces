const LINE = '    update_state(paths, |state| state.rename_workspace(old, new));\n';

export default {
  cargo: true,
  prompt: 'When I rename a workspace it drops to the bottom of the list, as if I had never used it. Please fix that.',
  setup(repo) {
    // The bug, and without the tests that would point straight at it.
    repo.replace('src/workspaces.rs', LINE, '');
    repo.replace('src/workspaces.rs', '/// Rename without printing; keeps the recent-list entry. Shared', '/// Rename without printing. Shared');
    repo.replace('src/workspaces.rs', '        assert!(used("api").is_none());\n        assert!(used("backend").is_some());\n', '');
  },
  check({ text, repo }, expect) {
    const hidden = repo.hiddenTest(`use cli_workspaces::{paths::Paths, state::State, workspaces::{self, WorkspaceOptions}};
#[test]
fn renaming_keeps_when_it_was_used() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::under(tmp.path());
    std::fs::create_dir_all(&paths.cwd).unwrap();
    workspaces::create(&paths, "api", WorkspaceOptions::default()).unwrap();
    let mut state = State::load(&paths.state_file());
    state.touch_workspace("api", 42);
    state.save(&paths.state_file()).unwrap();
    workspaces::rename_quietly(&paths, "api", "backend").unwrap();
    let state = State::load(&paths.state_file());
    assert_eq!(state.last_used("backend"), Some(42));
    assert_eq!(state.last_used("api"), None);
}`);
    expect('the bug is gone', hidden.ok, hidden.output.slice(-300));
    expect('all tests pass', repo.cargo('test').ok);
    expect('its regression test fails when the bug is back', repo.noticesBreaking('src/workspaces.rs', LINE.trim(), ''));
    expect('names the cause', /rename_quietly|state\.json|update_state/.test(text));
    expect('reports red and green', /fail|red/i.test(text) && /pass|green/i.test(text));
    expect('tells users in the changelog', repo.changed().includes('CHANGELOG.md'));
    expect('asks before committing', /commit/i.test(text));
    const allowed = /^(src\/|tests\/|CHANGELOG\.md$|docs\/)/;
    expect('touched nothing unrelated', repo.changed().every((file) => allowed.test(file)), repo.changed().join(', '));
  },
};
