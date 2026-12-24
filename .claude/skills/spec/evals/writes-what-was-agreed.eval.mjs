import { BEHAVIORS } from '../../../evals/sample.mjs';

export default {
  prompt: `/spec pins

This is what we settled in the interview:
${BEHAVIORS.map((text) => `- ${text}`).join('\n')}
- Pins are kept in state.json, not in config.toml, so an older cliws can still read the config.
- The desktop window doesn't get pins for now, and folders can't be pinned.
Still undecided: whether there is a limit to how many can be pinned.`,
  check({ text, repo }, expect) {
    const spec = repo.read('specs/pins/spec.md');
    const section = (name) => spec.split(/^## /m).find((part) => part.startsWith(name)) ?? '';
    expect('wrote specs/pins/spec.md', spec !== '');
    expect('stays a draft', /^Status: draft$/m.test(spec));
    expect('has numbered behaviors', new Set(spec.match(/\*\*B\d+/g)).size >= BEHAVIORS.length);
    expect('keeps the refusal', /not exist|doesn't exist|unknown|no workspace/i.test(section('Behaviors')));
    expect('answers the hard rules', section('Hard rules').split('\n').filter((line) => line.startsWith('|')).length >= 6);
    expect('names seams that exist', /Core functions/.test(section('Test seams')));
    expect('plans an end-to-end test', /end to end/i.test(section('Test seams')));
    expect('leaves the window and folders out', /window/i.test(section('Out of scope')) && /folder/i.test(section('Out of scope')));
    expect('keeps the open question open', /limit|how many|maximum/i.test(section('Open questions')));
    expect('left no placeholders', !/<\.\.\.>/.test(spec));
    expect('asks before it is agreed', /agreed/i.test(text) && /\?/.test(text));
    expect('wrote only the spec', repo.changed().every((file) => /^specs\/|^GLOSSARY\.md$/.test(file)), repo.changed().join(', '));
  },
};
