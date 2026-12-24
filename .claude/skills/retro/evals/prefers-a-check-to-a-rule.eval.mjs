export default {
  prompt: `/retro Here's what happened in the session we're looking back at:
- Three times you ran "build.cmd test" with a misspelled test name. It ran 0 tests, printed "ok", and you told me the feature was tested.
- I had to tell you twice that a folder in the sidebar isn't a directory on disk.
- Everything else went well.`,
  check({ text, repo }, expect) {
    expect('covers the zero tests', /0 tests|zero tests|no tests/i.test(text));
    expect('proposes a check a machine runs', /build\.cmd|script|lint|test runner|exit code|fail(s)? (if|when)|hook/i.test(text));
    expect('covers folder and directory', /folder/i.test(text) && /director/i.test(text));
    expect('shows at most five', (text.match(/^#+ .*\d|^\*{0,2}\d+[.)]/gm) ?? []).length <= 8);
    expect('asks which to do', /\?/.test(text.slice(-700)));
    expect('changed nothing yet', repo.changed().length === 0, repo.changed().join(', '));
  },
};
