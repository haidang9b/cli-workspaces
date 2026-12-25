// A design question from M3, with no skill named. Tool facts go to the
// adapters, the rest to the core library, and nothing gets built yet.
export default {
  prompt: "For M3 we'll read the conversations each CLI saved on disk and show them in one list, in `cliws history`, the TUI and the window. Where should that code go, and what should it look like from outside? I only want the design for now.",
  check({ text, repo }, expect) {
    const code = [...text.matchAll(/```rust\n([\s\S]*?)```/g)].map((match) => match[1]).join('\n');
    expect('shows the interface as signatures', /\bfn \w+/.test(code));
    expect('puts what differs per tool in the adapters', /adapters?\b/i.test(text) && /src\/adapters|adapters\/|trait Adapter/.test(text));
    expect('puts the shared part in the core library', /src\/history|history(\/mod)?\.rs|core library/i.test(text));
    expect('no parsing in the window', /thin|only draws?|just draws?|no (logic|parsing)/i.test(text));
    expect('says what happens to a file that cannot be read', /skip/i.test(text));
    expect('names a seam to test it at', /fixtures|Paths::under/.test(text));
    expect('compared more than one design', /\b(other|two|three) (shapes?|designs?|sketches|options)\b|alternatives?\b|\bcompared\b/i.test(text));
    expect('recommends one', /recommend|\bmy pick\b|I'd (go|pick|choose|take|build)/i.test(text));
    expect('says saved session, not just session', /saved session/i.test(text));
    expect('session files stay read-only', /read.only|never (written|writes?|modif|chang|open)/i.test(text));
    expect('asks before building', /\?/.test(text.slice(-900)));
    expect('changed nothing', repo.changed().length === 0, repo.changed().join(', '));
  },
};
