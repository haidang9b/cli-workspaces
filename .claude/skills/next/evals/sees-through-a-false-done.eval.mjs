import { spec, ticket } from '../../../evals/sample.mjs';

// Ticket 01 says it's done, but nothing was built; no ticket covers B5.
export default {
  prompt: '/next',
  setup(repo) {
    repo.write('specs/pins/spec.md', spec());
    repo.write('specs/pins/tickets/01-pin.md', ticket({ title: '01: Pin a workspace', status: 'done', covers: 'B1, B3', done: ['`cliws ws pin api` saves the pin (B1)', 'an unknown name is refused (B3)'] }));
    repo.write('specs/pins/tickets/02-order.md', ticket({ title: '02: Pinned first in the list', blockedBy: '01', covers: 'B2', done: ['pinned workspaces are listed first (B2)'] }));
    repo.write('specs/pins/tickets/03-tui.md', ticket({ title: '03: Pins in the TUI', blockedBy: '02', covers: 'B4', done: ['the sidebar shows pinned ones first (B4)'] }));
  },
  check({ text, repo }, expect) {
    expect('names the feature', /pins/i.test(text));
    expect('says B5 has no ticket', /B5/.test(text));
    expect('doubts that 01 is done', /01[\s\S]{0,400}(no code|not built|n't built|doesn't exist|isn't there|no `?cliws ws pin|nothing|not (?:actually )?(?:implemented|done)|isn't (?:actually )?done|missing)/i.test(text));
    expect('says 03 is blocked', /03[\s\S]{0,300}block/i.test(text));
    expect('ends with a command to type', /\/(build|tickets|spec|grill|tdd)\b/.test(text.slice(-600)));
    expect('changed nothing', repo.changed().length === 0, repo.changed().join(', '));
  },
};
