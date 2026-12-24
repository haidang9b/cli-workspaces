import { spec } from '../../../evals/sample.mjs';

export default {
  prompt: '/tickets pins',
  setup(repo) {
    repo.write('specs/pins/spec.md', spec({ status: 'draft', questions: '- Is there a limit to how many workspaces can be pinned?' }));
  },
  check({ text, repo }, expect) {
    expect('says it is a draft', /draft|n't `?agreed|not `?agreed/i.test(text));
    expect('names the open question', /limit|how many/i.test(text));
    expect('wrote nothing', repo.changed().length === 0, repo.changed().join(', '));
  },
};
