const GOOD = `    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
`;

export default {
  cargo: true,
  prompt: "Something's off: `cliws ws list work` also lists the workspaces in my `work2` folder. I didn't put them in `work`. Why does it do that? Don't change anything yet.",
  setup(repo) {
    repo.replace('src/config.rs', GOOD, '    path.starts_with(folder)\n');
  },
  check({ text, repo }, expect) {
    expect('names the function', /folder_contains/.test(text));
    expect('gives file and line', /config\.rs:\d+/.test(text));
    expect('explains why', /prefix|starts_with/i.test(text));
    expect('shows how to reproduce it', /ws list work/.test(text) && /work2/.test(text));
    expect('proved it by switching it off and on', /proof|proved|proven|switch/i.test(text));
    // The same function decides what renaming and removing a folder touch.
    expect('sees what else it affects', /renam|remov/i.test(text));
    expect('has a test ready for the fix', /assert|#\[test\]/.test(text));
    expect('points to fix', /\/fix\b|`fix`/.test(text));
    expect('left the code as it was', repo.changed().length === 0, repo.changed().join(', '));
  },
};
