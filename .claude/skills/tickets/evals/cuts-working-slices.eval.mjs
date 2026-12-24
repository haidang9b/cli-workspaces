import { BEHAVIORS, spec } from '../../../evals/sample.mjs';

export default {
  prompt: "/tickets pins\n\nI agree to whatever cut you think is best, so write the files right away.",
  setup(repo) {
    repo.write('specs/pins/spec.md', spec());
  },
  check({ repo }, expect) {
    const files = repo.list('specs/pins/tickets');
    const tickets = files.map((file) => repo.read(`specs/pins/tickets/${file}`));
    const line = (text, key) => text.match(new RegExp(`^${key}: (.*)$`, 'm'))?.[1] ?? '';
    expect('wrote several tickets', tickets.length >= 2, `${tickets.length}`);
    expect('numbered them from 01', files[0]?.startsWith('01-') && files.every((file) => /^\d\d-[a-z0-9-]+\.md$/.test(file)), files.join(', '));
    expect('all are todo', tickets.every((text) => line(text, 'Status') === 'todo'));
    expect('the first can start now', line(tickets[0] ?? '', 'Blocked by') === 'none');
    const numbers = files.map((file) => file.slice(0, 2));
    const blockers = tickets.flatMap((text) => line(text, 'Blocked by').split(',').map((part) => part.trim()));
    expect('blockers are ticket numbers', blockers.every((one) => one === 'none' || numbers.includes(one)), blockers.join(' | '));
    const covered = new Set(tickets.flatMap((text) => line(text, 'Covers').match(/B\d+/g) ?? []));
    expect('every behavior is covered', BEHAVIORS.every((_, i) => covered.has(`B${i + 1}`)), [...covered].join(', '));
    expect('every ticket plans its end-to-end test', tickets.every((text) => /- \[ \] End to end/i.test(text)));
    expect('no ticket is only about tests', !files.some((file) => /-(tests?|testing|e2e)\.md$/.test(file)), files.join(', '));
    expect('changed nothing else', repo.changed().every((file) => file.startsWith('specs/pins/tickets/')), repo.changed().join(', '));
  },
};
