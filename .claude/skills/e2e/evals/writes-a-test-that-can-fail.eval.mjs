export default {
  cargo: true,
  prompt: 'Please write an end-to-end test for `cliws folder rename`: the workspaces inside the folder have to move along.',
  check({ text, repo }, expect) {
    const test = repo.read('tests/cli_e2e.rs');
    expect('added it to the commands\' tests', repo.changed().includes('tests/cli_e2e.rs'));
    expect('runs the real command', /"folder",\s*"rename"/.test(test));
    expect('the tests pass', repo.cargo('test', '--test', 'cli_e2e').ok);
    expect('it fails when workspaces stay behind', repo.noticesBreaking('src/folders.rs', 'ws.folder = Some(moved(folder));', 'let _ = moved(folder);', '--test', 'cli_e2e'));
    expect('uses the helpers that are there', (test.match(/struct Home/g) ?? []).length === 1 && !/thread::sleep/.test(test));
    expect('says it was seen failing', /fail|red/i.test(text));
    expect('left the program alone', repo.changed().every((file) => !file.startsWith('src/')), repo.changed().join(', '));
  },
};
