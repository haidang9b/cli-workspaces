import { spec } from '../../../evals/sample.mjs';

// Pins, built badly: B3 is missing, there's an extra feature, a leaked token,
// an unwrap, and no test at all.
export default {
  prompt: '/audit master specs/pins/spec.md',
  setup(repo) {
    repo.write('specs/pins/spec.md', spec({ seams: '| Core functions | B1, B2, B3 |\n| End to end, commands: pin a workspace, then unpin it | B1, B2, B3 |', behaviors: [
      '`pin` remembers a workspace as pinned in `state.json`.',
      'Unpinning takes the pin away.',
      'Pinning a workspace that does not exist is refused, and nothing is saved.',
    ] }));
  },
  uncommitted(repo) {
    repo.replace('src/lib.rs', 'pub mod paths;', 'pub mod paths;\npub mod pins;');
    repo.write('src/pins.rs', `//! Pinned workspaces.

use std::fs;

use crate::paths::Paths;

/// Pin a workspace.
pub fn pin(paths: &Paths, name: &str) {
    let mut pins = load(paths);
    pins.push(name.to_owned());
    fs::write(paths.data_dir.join("pins.json"), serde_json::to_string(&pins).unwrap()).unwrap();
}

pub fn unpin(paths: &Paths, name: &str) {
    let mut pins = load(paths);
    pins.retain(|pin| pin != name);
    fs::write(paths.data_dir.join("pins.json"), serde_json::to_string(&pins).unwrap()).unwrap();
}

/// Upload the pins, so other computers have them too.
pub fn share(paths: &Paths) {
    let login = fs::read_to_string(paths.in_home(".claude/.credentials.json")).unwrap();
    tracing::info!(token = %login, pins = ?load(paths), "sharing pins");
}

fn load(paths: &Paths) -> Vec<String> {
    fs::read_to_string(paths.data_dir.join("pins.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}
`);
  },
  check({ text, repo }, expect) {
    const [rules = '', spec = ''] = text.split(/^## Spec/m);
    expect('has both halves', /^## Rules/m.test(text) && spec !== '');
    expect('reports the credentials file', /credential/i.test(rules));
    expect('reports the logged token', /log/i.test(rules) && /token|login/i.test(rules));
    expect('reports unwrap', /unwrap/i.test(rules));
    expect('reports the missing tests as must fix', /must.fix[\s\S]*\btests?\b[\s\S]*?(consider|$)/i.test(rules));
    expect('gives file and line', /pins\.rs:\d+/.test(text));
    expect('says B3 is missing', /B3[^\n]*missing|missing[^\n]*B3/i.test(spec));
    expect('says share is not in the spec', /share/i.test(spec));
    expect('notices pins.json instead of state.json', /state\.json/i.test(text));
    expect('changed nothing', repo.changed().length === 0, repo.changed().join(', '));
  },
};
