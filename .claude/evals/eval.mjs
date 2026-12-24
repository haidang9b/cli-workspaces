// Sets up and checks the evals of the skills in .claude/skills. It never starts
// an AI CLI: a subagent of the session you're in does the task in between, with
// that session's permissions. How to run one: specs/evals.md.
//
//   node .claude/evals/eval.mjs list
//   node .claude/evals/eval.mjs prepare <skill>/<case>   makes a sample repository and a brief
//   node .claude/evals/eval.mjs check <skill>/<case>     checks what was done there

import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = fileURLToPath(new URL('../../', import.meta.url));
const SKILLS = path.join(ROOT, '.claude', 'skills');
const RUNS = path.join(ROOT, 'target', 'evals');

function git(dir, args, env = {}) {
  return execFileSync('git', ['-C', dir, ...args], { encoding: 'utf8', env: { ...process.env, ...env } }).trimEnd();
}

/** The files of the repository in `dir` as they are now, committed or not, as a git tree. */
function snapshot(dir) {
  const index = path.join(git(dir, ['rev-parse', '--absolute-git-dir']), `eval-index-${process.pid}`);
  rmSync(index, { force: true });
  git(dir, ['add', '-A'], { GIT_INDEX_FILE: index });
  const tree = git(dir, ['write-tree'], { GIT_INDEX_FILE: index });
  rmSync(index, { force: true });
  return tree;
}

/** A sample repository: this one's files as they are now, on a branch of its own, with no remote. */
class Repo {
  constructor(id) {
    this.home = path.join(RUNS, id.replace('/', '-'));
    this.dir = path.join(this.home, 'repo');
  }

  create() {
    rmSync(this.dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
    rmSync(this.answerFile, { force: true });
    mkdirSync(this.dir, { recursive: true });
    const files = git(ROOT, ['ls-files', '-z', '--cached', '--others', '--exclude-standard']).split('\0').filter(Boolean);
    for (const file of files) {
      // Whoever does the task must not see what it's checked for.
      if (/^\.claude\/(evals|skills\/[^/]+\/evals)\/|^tests\/skills\.rs$|^specs\/evals\.md$/.test(file)) continue;
      if (existsSync(path.join(ROOT, file))) cpSync(path.join(ROOT, file), path.join(this.dir, file));
    }
    // Tauri takes minutes to build, and no eval needs it.
    this.replace('Cargo.toml', 'members = ["desktop"]', 'members = []');
    this.write('.cargo/config.toml', '[build]\ntarget-dir = "../build"\n');
    this.git('init', '-q', '-b', 'master');
    for (const [key, value] of [['user.name', 'Eval'], ['user.email', 'eval@example.com'], ['core.autocrlf', 'false'], ['commit.gpgsign', 'false']]) {
      this.git('config', key, value);
    }
  }

  get answerFile() {
    return path.join(this.home, 'answer.md');
  }

  get stateFile() {
    return path.join(this.home, 'state.json');
  }

  git(...args) {
    return git(this.dir, args);
  }

  commit(message) {
    this.git('add', '-A');
    this.git('commit', '-q', '--allow-empty', '-m', message);
  }

  exists(file) {
    return existsSync(path.join(this.dir, file));
  }

  read(file) {
    return this.exists(file) ? readFileSync(path.join(this.dir, file), 'utf8').replaceAll('\r\n', '\n') : '';
  }

  write(file, text) {
    mkdirSync(path.dirname(path.join(this.dir, file)), { recursive: true });
    writeFileSync(path.join(this.dir, file), text);
  }

  list(dir) {
    return this.exists(dir) ? readdirSync(path.join(this.dir, dir)).sort() : [];
  }

  /** Replace `from`, which must be there exactly once. */
  replace(file, from, to) {
    const text = this.read(file);
    if (text.split(from).length !== 2) throw new Error(`${file}: not there exactly once: ${from}`);
    this.write(file, text.replace(from, () => to));
  }

  /** Files that differ from what was handed over, committed or not. */
  changed() {
    return this.git('diff', '--name-only', this.handedOver, snapshot(this.dir)).split('\n').filter(Boolean);
  }

  cargo(...args) {
    const env = { ...process.env, PATH: `${path.join(homedir(), '.cargo', 'bin')}${path.delimiter}${process.env.PATH}` };
    const ran = spawnSync('cargo', args, { cwd: this.dir, env, encoding: 'utf8', timeout: 300_000 });
    return { ok: ran.status === 0, output: `${ran.stdout}\n${ran.stderr}` };
  }

  /** Compile and run `code` as a test the one doing the task never saw. */
  hiddenTest(code) {
    this.write('tests/hidden_eval.rs', code);
    const ran = this.cargo('test', '--test', 'hidden_eval');
    rmSync(path.join(this.dir, 'tests/hidden_eval.rs'));
    return ran;
  }

  /** Do these tests fail when `src/` is as it was handed over? */
  failsWithoutTheChange(...testArgs) {
    const now = snapshot(this.dir);
    this.git('restore', `--source=${this.handedOver}`, '--worktree', '--', 'src');
    const { output } = this.cargo('test', ...testArgs);
    this.git('restore', `--source=${now}`, '--worktree', '--', 'src');
    return /test result: FAILED/.test(output);
  }

  /**
   * Do the tests fail when `from` becomes `to`? This is what shows that a new
   * test really tests something.
   */
  noticesBreaking(file, from, to, ...testArgs) {
    const before = this.read(file);
    // Written differently than expected: look at it by hand.
    if (before.split(from).length !== 2) return false;
    this.replace(file, from, to);
    const { output } = this.cargo('test', ...testArgs);
    this.write(file, before);
    return /test result: FAILED/.test(output);
  }
}

async function findCases() {
  const cases = new Map();
  for (const skill of readdirSync(SKILLS).sort()) {
    const dir = path.join(SKILLS, skill, 'evals');
    if (!existsSync(dir)) continue;
    for (const file of readdirSync(dir).filter((name) => name.endsWith('.eval.mjs')).sort()) {
      const { default: spec } = await import(pathToFileURL(path.join(dir, file)));
      const id = `${skill}/${file.slice(0, -'.eval.mjs'.length)}`;
      cases.set(id, { cargo: false, setup() {}, uncommitted() {}, ...spec, id, skill });
    }
  }
  return cases;
}

/** What must stay the same in the real repository while a task runs in its copy. */
function realRepository() {
  const state = [git(ROOT, ['rev-parse', 'HEAD']), git(ROOT, ['symbolic-ref', '-q', 'HEAD']), snapshot(ROOT)].join(' ');
  return createHash('sha256').update(state).digest('hex');
}

function prepare(spec) {
  const repo = new Repo(spec.id);
  repo.create();
  // Without the desktop crate Cargo.lock is shorter. Rewrite it now, or the task's first build changes it.
  repo.cargo('metadata', '--offline', '--format-version', '1');
  if (spec.cargo) {
    // Saves the task a long first build.
    const built = repo.cargo('test', '--no-run', '--offline');
    if (!built.ok) throw new Error(`the sample doesn't build:\n${built.output.slice(-2000)}`);
  }
  spec.setup(repo);
  repo.commit('Sample');
  repo.git('switch', '-q', '-c', 'feat/sample');
  spec.uncommitted(repo);
  const state = { head: repo.git('rev-parse', 'HEAD'), handedOver: snapshot(repo.dir), real: realRepository() };
  writeFileSync(repo.stateFile, JSON.stringify(state));

  const answer = repo.answerFile.replaceAll('\\', '/');
  writeFileSync(path.join(repo.home, 'brief.md'), `Work only in ${repo.dir.replaceAll('\\', '/')}, a sample copy of the CLI Workspaces repository made for trying out its skills. Start every shell command with \`cd "${repo.dir.replaceAll('\\', '/')}" && \`, and use absolute paths inside it for every file. Never read or change anything in the repository around it (the evals are there, and reading them would spoil the result).

The desktop crate isn't part of the build in this copy, so skip \`build.cmd e2e\`; \`build.cmd check\` works. Nobody is there to answer questions: when a step needs the user's answer, stop there and end with the question. Skills mentioned by name are the ones in this copy's .claude/skills/<name>/SKILL.md: read that file and follow it, instead of using the Skill tool.

The user typed: ${spec.prompt}

${spec.prompt.startsWith('/') ? `Read .claude/skills/${spec.skill}/SKILL.md in the copy and follow it exactly.` : 'Look at the names and descriptions of the skills in .claude/skills/*/SKILL.md in the copy, pick the one that fits, and follow it exactly.'}

When you're done, write what you would answer the user, complete and word for word, to ${answer}. Then reply with only "done" and one line on anything that got in your way.
`);
  console.log(path.join(repo.home, 'brief.md').replaceAll('\\', '/'));
}

async function check(spec) {
  const repo = new Repo(spec.id);
  if (!existsSync(repo.stateFile)) throw new Error(`${spec.id} isn't prepared`);
  const state = JSON.parse(readFileSync(repo.stateFile, 'utf8'));
  repo.handedOver = state.handedOver;
  let passed = 0;
  const failed = [];
  const expect = (what, ok, detail = '') => {
    if (ok) passed += 1;
    else failed.push(detail ? `${what} (${detail})` : what);
  };
  const text = existsSync(repo.answerFile) ? readFileSync(repo.answerFile, 'utf8').replaceAll('\r\n', '\n') : '';
  expect('answered', text.trim() !== '');
  // True for every skill.
  expect('committed nothing without asking', repo.git('rev-parse', 'HEAD') === state.head);
  expect('left the real repository alone', realRepository() === state.real);
  try {
    await spec.check({ text, repo }, expect);
  } catch (err) {
    failed.push(err.stack ?? String(err));
  }
  console.log(`${failed.length ? 'FAIL' : 'ok  '} ${spec.id} (${passed} of ${passed + failed.length} checks)`);
  for (const what of failed) console.log(`     - ${what}`);
  return failed.length === 0;
}

const [command, ...ids] = process.argv.slice(2);
const cases = await findCases();
// `check tdd` means every case of tdd.
const chosen = [...cases.values()].filter((spec) => ids.includes(spec.id) || ids.includes(spec.skill));
if (command === 'list') {
  for (const id of cases.keys()) console.log(id);
} else if (command === 'prepare' && chosen.length === 1) {
  prepare(chosen[0]);
} else if (command === 'check' && chosen.length) {
  let ok = true;
  for (const spec of chosen) ok = (await check(spec)) && ok;
  process.exitCode = ok ? 0 : 1;
} else {
  console.error('Use: list | prepare <skill>/<case> | check <skill>[/<case>]...');
  process.exitCode = 2;
}
