// The status bar: how many sessions there are and how many wait, messages, and the git status of a directory. Names of
// branches and messages are untrusted text: they go in through textContent only.

import { icon } from './icons.js';
import { el, errorText, plural, setText } from './parts.js';
import { setTip } from './tooltip.js';

const MESSAGE_MS = 6000; // how long a message stays
const PROBLEM_MS = 12000; // and one about something that went wrong
const TONES = new Set(['good', 'warn', 'bad', 'info']);

/**
 * `host`: what app.js provides:
 *   dir()             the directory whose git status to show, or null
 *   goToWaiting()     to the next tab that waits
 *   showBranches(), showChanges()   what a click on the git status opens
 */
export function createStatusBar({ api, host }) {
  const byId = (id) => document.getElementById(id);
  const dom = {
    statusSessions: byId('status-sessions'),
    statusWaiting: byId('status-waiting'),
    waitingCount: byId('waiting-count'),
    waitingNames: byId('waiting-names'),
    statusLeft: byId('status-left'),
    statusRight: byId('status-right'),
    reviewCount: byId('review-count'), // on the button of the review panel
  };
  let message = null; // { text, tone, problem, ms }
  let messageTimer = 0;
  const git = { busy: false, again: false, shownDir: null, shownKey: null };

  /**
   * Tell the user something. What went well is a quiet line in the status bar; what went wrong floats over the corner
   * until it's closed or its time is over, which waits while the pointer is on it.
   */
  function showMessage(text, tone = 'info', ms = null) {
    const problem = tone === 'bad' || tone === 'warn';
    message = { text: String(text), tone: TONES.has(tone) ? tone : 'info', problem, ms: ms ?? (problem ? PROBLEM_MS : MESSAGE_MS) };
    renderMessage();
    endMessageLater();
  }

  function endMessageLater() {
    clearTimeout(messageTimer);
    if (message) messageTimer = setTimeout(endMessage, message.ms);
  }

  function endMessage() {
    clearTimeout(messageTimer);
    message = null;
    renderMessage();
  }

  function renderMessage() {
    if (!message) {
      dom.statusLeft.replaceChildren();
      return;
    }
    const { text, tone, problem } = message;
    const box = el('span', `status-message tone-${tone}`, problem ? null : text);
    if (problem) {
      const close = el('button', 'status-close icon-button');
      close.type = 'button';
      close.title = 'Close';
      close.setAttribute('aria-label', 'Close');
      close.append(icon('close', 'button-svg'));
      close.addEventListener('mousedown', (event) => event.preventDefault()); // the keyboard stays where it is
      close.addEventListener('click', endMessage);
      box.append(el('span', 'status-text', text), close);
      box.addEventListener('pointerenter', () => clearTimeout(messageTimer));
      box.addEventListener('pointerleave', endMessageLater);
    } else {
      box.title = text;
    }
    dom.statusLeft.replaceChildren(box);
  }

  /**
   * At the left of the status bar: how many tabs are open and working, and the ones waiting, to go to with a click.
   * `kinds`: how each of them stands, as `tabActivity` in tabs.js says it. `waiting`: what the waiting ones are called,
   * the one that a click goes to first.
   */
  function countSessions(kinds, waiting) {
    const busy = kinds.filter((kind) => kind === 'busy').length;
    setText(dom.statusSessions, [plural(kinds.length, 'session'), busy ? `${busy} working` : ''].filter(Boolean).join(', '));
    dom.statusSessions.hidden = !kinds.length;
    setText(dom.waitingCount, `${waiting.length} waiting for you`);
    setText(dom.waitingNames, waiting.join(', '));
    setTip(dom.statusWaiting, ['Go to the next one (Ctrl+Shift+A)', ...waiting].join('\n'));
    dom.statusWaiting.hidden = !waiting.length;
  }

  /** result: undefined = nothing to show (yet), null = not a repository, else the git view. */
  function renderGit(dir, result, error = null) {
    const key = JSON.stringify([dir, result ?? null, result === undefined, error]);
    git.shownDir = dir;
    if (key === git.shownKey) return;
    git.shownKey = key;
    dom.statusRight.title = dir ?? '';
    const changed = result ? result.staged + result.modified + result.untracked + result.conflicted : 0;
    dom.reviewCount.textContent = changed > 99 ? '99+' : String(changed);
    dom.reviewCount.hidden = !changed;

    if (!dir || result === undefined) {
      dom.statusRight.replaceChildren();
    } else if (error !== null) {
      const span = el('span', 'git-none', 'git status unavailable');
      span.title = error;
      dom.statusRight.replaceChildren(span);
    } else if (result === null) {
      dom.statusRight.replaceChildren(el('span', 'git-none', 'not a git repository'));
    } else {
      dom.statusRight.replaceChildren(...gitParts(result));
    }
  }

  /** One status bar item: an optional icon and a text, with its own tooltip. */
  function gitItem(className, iconName, text, title) {
    const item = el('button', `git-item ${className}`);
    item.type = 'button';
    const svg = iconName ? icon(iconName, 'git-icon') : null;
    if (svg) item.append(svg);
    item.append(el('span', 'git-text', text));
    item.title = title;
    return item;
  }

  /** VS Code-style git items: repository, branch, sync (behind/ahead), changes. */
  function gitParts(status) {
    const tone = TONES.has(status.tone) ? status.tone : 'warn';
    const parts = [gitItem('git-repo', 'repo', status.repo ?? '', `Repository ${status.repo ?? ''}`)];

    if (status.branch) {
      parts.push(gitItem('git-branch', 'branch', status.branch, `Branch ${status.branch}\nClick to switch to another one, or make one`));
    } else if (status.commit) {
      parts.push(gitItem('git-branch', 'commit', status.commit, `No branch is checked out: this is commit ${status.commit}\nClick to switch to a branch`));
    } else {
      parts.push(gitItem('git-branch', 'branch', 'no commits', 'No commits yet'));
    }

    if (status.behind || status.ahead) {
      const pull = status.behind ? plural(status.behind, 'commit') + ' to pull' : '';
      const push = status.ahead ? plural(status.ahead, 'commit') + ' to push' : '';
      parts.push(gitItem('git-sync', null, `${status.behind}↓ ${status.ahead}↑`, [pull, push].filter(Boolean).join(', ')));
    }

    const counts = [
      ['+', status.staged, 'staged'],
      ['~', status.modified, 'modified'],
      ['?', status.untracked, 'untracked'],
      ['!', status.conflicted, 'conflicted'],
    ].filter(([, n]) => n > 0);
    if (counts.length) {
      const text = counts.map(([mark, n]) => `${mark}${n}`).join(' ');
      const title = `${counts.map(([, n, what]) => `${plural(n, 'file')} ${what}`).join(', ')}\nClick to review them`;
      parts.push(gitItem(`git-changes tone-${tone}`, null, text, title));
    } else {
      parts.push(gitItem(`git-changes tone-${tone}`, null, '✓', 'No changes'));
    }
    return parts;
  }

  /** The status bar's git items: the branch opens the list of branches, the rest the changes. */
  function onGitClick(event) {
    const item = event.target instanceof Element ? event.target.closest('.git-item') : null;
    if (item?.matches('.git-branch')) host.showBranches();
    else if (item) host.showChanges();
  }

  /** Asks for the git status of host.dir(). One request at a time; stale answers are dropped. */
  async function refreshGit() {
    const dir = host.dir();
    // Another folder now: clear the old folder's status right away.
    if (dir !== git.shownDir) renderGit(dir, undefined);
    if (git.busy) {
      git.again = true;
      return;
    }
    if (!dir) return;

    git.busy = true;
    try {
      const result = await api.gitStatus(dir);
      if (host.dir() === dir) renderGit(dir, result ?? null);
    } catch (err) {
      if (host.dir() === dir) renderGit(dir, null, errorText(err));
    } finally {
      git.busy = false;
      if (git.again) {
        git.again = false;
        refreshGit();
      }
    }
  }

  dom.statusLeft.setAttribute('aria-live', 'polite');
  dom.statusWaiting.addEventListener('mousedown', (event) => event.preventDefault());
  dom.statusWaiting.addEventListener('click', () => host.goToWaiting());
  dom.statusRight.addEventListener('click', onGitClick);

  return {
    showMessage,
    countSessions,
    refreshGit,
    /** The branch, to open a menu at. */
    branch: () => dom.statusRight.querySelector('.git-branch') ?? dom.statusRight,
  };
}
