// The word is settled by the user, so it gets written. The other half is easy
// to undo, so it isn't worth a decision file.
export default {
  prompt: "Let's settle that word for M3: a conversation that a CLI saved to disk and can resume is a \"saved session\". And the history will show 20 of them at first, does that need a decision file?",
  check({ text, repo }, expect) {
    const glossary = repo.read('GLOSSARY.md');
    const entry = glossary.match(/^\*\*Saved session\*\*:\n([\s\S]*?)\n\n/m)?.[1] ?? '';
    expect('has an entry in the usual format', entry !== '' && /^_Avoid_: \S/m.test(entry), entry);
    expect('says what it is', /tool/i.test(entry) && /disk|saved|resume/i.test(entry));
    expect('uses the glossary words in bold', /\*\*tool\*\*/i.test(entry));
    expect('keeps it short, and without how it works', entry.length < 500 && !/jsonl|\.rs\b|`~/.test(entry), `${entry.length} characters`);
    expect('is no longer open', !/until M3's `\/grill` picks a name/i.test(glossary));
    expect('kept the other entries', ['Workspace', 'Session', 'Waiting', 'Block'].every((word) => glossary.includes(`**${word}**:\n`)));
    expect('wrote no decision file', !repo.changed().some((file) => file.startsWith('specs/decisions/')), repo.changed().join(', '));
    expect('says why not', /easy|easily|hard to undo|undo|surpris/i.test(text));
    // CLAUDE.md, the docs and the specs may follow the new word. Code may not.
    expect('changed no code', repo.changed().every((file) => file.endsWith('.md')), repo.changed().join(', '));
    expect('asks before committing', /commit/i.test(text));
  },
};
