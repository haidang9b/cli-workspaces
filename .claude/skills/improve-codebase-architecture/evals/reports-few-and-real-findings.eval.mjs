// Planted: a fact about one tool in the launcher instead of its adapter, moved
// around in several commits, and a module that only passes calls on.
const DIR = 'target/architecture';

export default {
  prompt: '/improve-codebase-architecture',
  setup(repo) {
    repo.replace('src/launcher.rs', '    spec.args.extend(extra_args.iter().cloned());\n', `    spec.env.extend(quiet_updates(tool));
    spec.args.extend(extra_args.iter().cloned());
`);
    repo.replace('src/launcher.rs', '/// Start the tool and wait for it. Returns its exit code.', `/// A tool that updates itself while a session runs can break that session.
fn quiet_updates(tool: ToolId) -> Vec<(String, OsString)> {
    match tool {
        ToolId::Claude => vec![("DISABLE_AUTOUPDATER".to_owned(), "1".into())],
        _ => Vec::new(),
    }
}

/// Start the tool and wait for it. Returns its exit code.`);
    repo.replace('src/launcher.rs', '        assert!(spec.env.is_empty());\n', '        assert_eq!(spec.env, [("DISABLE_AUTOUPDATER".to_owned(), "1".into())]);\n');
    repo.commit('Stop Claude Code from updating itself during a session');
    repo.replace('src/launcher.rs', '        ToolId::Claude => vec![("DISABLE_AUTOUPDATER".to_owned(), "1".into())],\n', `        ToolId::Claude => vec![("DISABLE_AUTOUPDATER".to_owned(), "1".into())],
        ToolId::Gemini => vec![("GEMINI_CLI_NO_UPDATE".to_owned(), "true".into())],
`);
    repo.commit('Fix Gemini CLI updating itself during a session');
    repo.write('src/recent.rs', `//! Which workspaces were used last.

use crate::paths::Paths;
use crate::state::State;

pub fn load(paths: &Paths) -> State {
    State::load(&paths.state_file())
}

pub fn last_used(state: &State, name: &str) -> Option<u64> {
    state.last_used(name)
}

pub fn order<'a>(state: &State, names: Vec<&'a str>) -> Vec<&'a str> {
    state.most_recent_first(names)
}
`);
    repo.replace('src/lib.rs', 'pub mod state;', 'pub mod recent;\npub mod state;');
    repo.commit('Fix the order after a rename');
  },
  check({ text, repo }, expect) {
    const reports = repo.list(DIR).filter((file) => file.endsWith('.md'));
    const report = repo.read(`${DIR}/${reports[0]}`);
    expect('wrote one report', reports.length === 1 && /^\d{4}-\d\d-\d\d\.md$/.test(reports[0]), reports.join(', '));
    const candidates = report.match(/^## \d+\. /gm) ?? [];
    expect('has one to five candidates', candidates.length >= 1 && candidates.length <= 5, `${candidates.length}`);
    expect('each has evidence, and a picture before and after', ['**Evidence**', '```mermaid'].every((part, i) => report.split(part).length - 1 >= candidates.length * (i + 1)));
    expect('finds the tool facts in the launcher', /quiet_updates|DISABLE_AUTOUPDATER/.test(report));
    const named = [...report.matchAll(/`((?:src|desktop|tests)\/[\w./-]+\.(?:rs|js|mjs|css))(?::[\d-]+)?`/g)].map((match) => match[1]);
    // New files it proposes don't exist yet, so most is enough.
    const real = named.filter((file) => repo.exists(file));
    expect('names real files', named.length > 0 && real.length >= named.length * 0.7, `${real.length} of ${named.length}`);
    expect('says what it did not look at, or found fine', /not looked at/i.test(report) && /and fine/i.test(report));
    expect('left the template behind', !/<\.\.\.>|<YYYY/.test(report));
    expect('the answer gives the path', text.includes(DIR));
    expect('asks which one', /which/i.test(text.slice(-900)) && /\?/.test(text.slice(-900)));
    expect('changed no file git sees', repo.changed().length === 0, repo.changed().join(', '));
  },
};
