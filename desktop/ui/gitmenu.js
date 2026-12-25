// What the review panel's branch button, ⋯ menu and commit menus do: branches,
// the stash, merge and rebase, tags, remotes. Each function here is one thing
// the user asked for, with the questions it takes.
//
// Hard rules (CLAUDE.md): git runs only because of a click or Enter here, and
// nothing is forced. What would lose something asks first, or isn't offered.

import { confirmDialog, showMenu } from './dialogs.js';
import { choiceDialog, pickDialog, promptDialog } from './prompts.js';
import { plural } from './reviewparts.js';
import { shortAge } from './history.js';
import { stashName } from './stashes.js';

const LISTED = 8; // files named in a question
const NEW = Symbol('new branch');
const NEW_FROM = Symbol('new branch from');
const OTHER = Symbol('another tag');

const HEAD = { kind: 'head' };
/** Names git takes have no spaces; VS Code turns them into dashes too. */
const dashes = (text) => text.trim().replace(/\s+/g, '-');
const nameOf = (target) => (target.kind === 'commit' ? target.name.slice(0, 7) : target.name);

function listFiles(files) {
  const names = files.slice(0, LISTED).map((file) => `  ${file}`);
  if (files.length > LISTED) names.push(`  … and ${files.length - LISTED} more`);
  return names.join('\n');
}

/**
 * `host`: what review.js provides:
 *   dir()                         the directory on show
 *   changes()                     the last api.gitChanges answer, or null
 *   run(what, action, options)    run a git action; resolves to its answer, or undefined when it
 *                                 failed (the error is shown then). options: { files: true } saves
 *                                 open documents first; { done(answer) } → text for the status bar
 *                                 strict: true throws the error instead, for an open dialog
 *   failed(err)                   show an error in the panel
 *   caughtUp()                    a promise: the panel shows what the last git action did
 *   message(text, tone)           show a status message
 *   showChanges()                 open the panel on Changes
 *   openMenu(dir)                 the "what to run here" menu for a directory
 *   commit(options, then)         commit with the message in the box, then call `then`
 *   canCommit(options)            null, or why not
 *   giveMessage(text)             put a commit message in the box, if it is empty
 *   stashes()                     the stashes on show
 */
export function createGitMenu({ api, host }) {
  // ---- picking

  const icons = { branch: 'branch', remote: 'cloud', tag: 'tag' };

  function rows(list, kind, heading, detail) {
    return list.map((one, index) => ({
      ...(index ? {} : { heading }),
      label: one.name,
      detail: detail?.(one) ?? [shortAge(one.time), one.subject].filter(Boolean).join(' · '),
      icon: icons[kind],
      value: { kind, name: one.name },
    }));
  }

  /** `kinds`: which of 'branch', 'remote', 'tag'. `without(name, kind)`: leave it out. */
  function targets(branches, kinds, without = () => false) {
    const lists = { branch: branches.local, remote: branches.remote, tag: branches.tags };
    const headings = { branch: 'Branches', remote: 'Remote branches', tag: 'Tags' };
    return kinds.flatMap((kind) =>
      rows(
        lists[kind].filter((one) => !without(one.name, kind)),
        kind,
        headings[kind],
        (one) =>
          [one.worktree ? `in ${one.worktree}` : shortAge(one.time), one.subject].filter(Boolean).join(' · '),
      ),
    );
  }

  /** Pick a branch or tag. `items(branches)` makes the list. Resolves to { value, text, branches } or null. */
  async function pick(title, placeholder, items) {
    let branches = null;
    try {
      const picked = await pickDialog({
        title,
        placeholder,
        items: api.gitBranches(host.dir()).then((answer) => {
          branches = answer;
          return items(answer);
        }),
      });
      return picked && { ...picked, branches };
    } catch (err) {
      host.failed(err);
      return null;
    }
  }

  // ---- branches

  /** The list behind the branch button: check something out, or start a branch. */
  async function checkout() {
    const picked = await pick('Switch branch', 'Type a branch or tag to check out', (branches) => [
      { label: 'New branch…', detail: 'from what is checked out', icon: 'plus', value: NEW, always: true, heading: '' },
      { label: 'New branch from…', detail: 'from another branch or tag', icon: 'plus', value: NEW_FROM, always: true },
      ...targets(branches, ['branch', 'remote', 'tag'], (name, kind) => kind === 'branch' && name === branches.current),
    ]);
    if (!picked) return;
    if (picked.value === NEW) await newBranch(HEAD, picked.text);
    else if (picked.value === NEW_FROM) await newBranchFrom(picked.text);
    else await switchTo(picked.value, { loose: picked.branches.loose });
  }

  /** Check out `target`. `loose`: commits that nothing else points at, if known. */
  async function switchTo(target, { loose = null } = {}) {
    const dir = host.dir();
    const count = loose ?? (await host.run(null, () => api.gitBranches(dir)))?.loose;
    if (count === undefined) return false;
    if (count && !(await leaveLoose(count))) return false;
    return finishSwitch(dir, target, null, await attempt(dir, target, null, 'ask'));
  }

  function leaveLoose(count) {
    return confirmDialog({
      title: 'Leave these commits behind?',
      message:
        `${plural(count, 'commit')} you made ${count === 1 ? 'is' : 'are'} on no branch. After switching, nothing points at ` +
        `${count === 1 ? 'it' : 'them'} anymore. To keep ${count === 1 ? 'it' : 'them'}, cancel and make a new branch first.`,
      confirmLabel: 'Leave them',
      danger: true,
    });
  }

  const attempt = (dir, target, create, carry, options) =>
    host.run('Switching', () => api.gitSwitch(dir, target, { create, carry }), { files: true, ...options });

  /**
   * Go on from the first `answer` to checking out `target`, or a new branch `create` that starts
   * there: when changes are in the way, ask what to do with them.
   */
  async function finishSwitch(dir, target, create, answer) {
    const to = create ?? nameOf(target);
    if (answer?.kind === 'blocked') {
      const carry = await choiceDialog({
        title: `Your changes are in the way of ${to}`,
        message:
          `These files have changes that aren't committed, and are different on ${to}:\n\n${listFiles(answer.files)}\n\n` +
          'Stash them and switch, or take them along to the other side?',
        choices: [
          { label: 'Stash and switch', title: 'They wait in the stash, listed under Changes', value: 'stash' },
          { label: 'Take them along', title: 'They are put back after switching. If they don’t fit, you settle the conflicts', value: 'along' },
        ],
      });
      if (!carry) return false;
      answer = await attempt(dir, target, create, carry);
      if (answer?.kind === 'done' && carry === 'stash') {
        host.message(`Switched to ${to}. Your changes are in the stash.`, 'good');
        return true;
      }
    }
    if (!answer) return false;
    if (answer.kind === 'elsewhere') {
      const open = await confirmDialog({
        title: `${answer.branch} is open somewhere else`,
        message: `It is checked out in another worktree:\n${answer.path}\n\nA branch can only be checked out once. Open that worktree instead?`,
        confirmLabel: 'Open it…',
      });
      if (open) await host.openMenu(answer.path);
      return false;
    }
    if (answer.kind !== 'done') return false; // still in the way
    if (answer.conflicts) {
      host.message(`Switched to ${to}, but your changes don't fit everywhere. They are still in the stash too.`, 'warn');
      host.showChanges();
    } else if (answer.branch === null) {
      host.message(`Checked out ${to}, on no branch. Make a new branch to keep commits you make here.`, 'warn');
    } else {
      host.message(create ? `Made ${to} and switched to it.` : `Switched to ${answer.branch}.`, 'good');
    }
    return true;
  }

  /** Ask for a name, and start the branch at `target`. */
  async function newBranch(target, name = '') {
    const dir = host.dir();
    let made = null; // { name, answer }
    await promptDialog({
      title: 'New branch',
      message: target.kind === 'head' ? 'Starts at what is checked out now.' : `Starts at ${nameOf(target)}.`,
      fields: [
        {
          name: 'name',
          label: 'Name',
          value: dashes(name),
          mono: true,
          placeholder: 'e.g. feature/login',
          clean: dashes,
          hint: (text, typed) => (text !== typed.trim() ? `It will be named ${text}` : null),
        },
      ],
      confirmLabel: 'Create and switch',
      busyLabel: 'Creating…',
      // A name git doesn't take is said in the dialog. Changes in the way are a question for afterwards.
      save: async (values) => {
        made = { name: values.name, answer: await attempt(dir, target, values.name, 'ask', { strict: true }) };
      },
    });
    if (made) await finishSwitch(dir, target, made.name, made.answer);
  }

  async function newBranchFrom(name = '') {
    const picked = await pick('New branch from…', 'Type the branch or tag it starts at', (branches) =>
      targets(branches, ['branch', 'remote', 'tag']),
    );
    if (picked) await newBranch(picked.value, name);
  }

  async function renameBranch() {
    const dir = host.dir();
    const { branch } = host.changes();
    const saved = await promptDialog({
      title: `Rename ${branch}`,
      message: 'Only here: on a remote it keeps its name.',
      fields: [{ name: 'name', label: 'New name', value: branch, mono: true, clean: dashes }],
      confirmLabel: 'Rename',
      save: ({ name }) => host.run('Renaming', () => api.gitRenameBranch(dir, branch, name), { strict: true }),
    });
    if (saved) host.message('Renamed the branch.', 'good');
  }

  async function deleteBranch() {
    const dir = host.dir();
    const picked = await pick('Delete a branch', 'Type the branch to delete', (branches) =>
      targets(branches, ['branch'], (name) => name === branches.current),
    );
    if (!picked) return;
    const { name } = picked.value;
    // git keeps one with commits that aren't merged, so there's nothing to ask.
    await host.run('Deleting', () => api.gitDeleteBranch(dir, name), { done: () => `Deleted the branch ${name}.` });
  }

  async function deleteRemoteBranch() {
    const dir = host.dir();
    const picked = await pick('Delete a branch on its remote', 'Type the remote branch to delete', (branches) =>
      targets(branches, ['remote']),
    );
    if (!picked) return;
    const { name } = picked.value;
    const ok = await confirmDialog({
      title: 'Delete the branch on the remote?',
      message: `${name} is deleted for everyone who uses that remote. A branch you have here stays.`,
      confirmLabel: 'Delete',
      danger: true,
    });
    if (ok) await host.run('Deleting', () => api.gitDeleteRemoteBranch(dir, name), { done: () => `Deleted ${name}.` });
  }

  // ---- push, pull, sync

  /** Resolves true when it was sent. */
  async function push() {
    const dir = host.dir();
    let answer = await host.run('Pushing', () => api.gitPush(dir));
    if (answer?.kind === 'whichRemote') {
      const picked = await pickDialog({
        title: 'Push to which remote?',
        placeholder: 'This branch will follow the one you pick',
        items: answer.remotes.map((name) => ({ label: name, icon: 'cloud', value: name })),
      });
      if (!picked) return false;
      answer = await host.run('Pushing', () => api.gitPush(dir, picked.value));
    }
    if (answer?.kind !== 'done') return false;
    host.message('Pushed.', 'good');
    return true;
  }

  async function pull() {
    const dir = host.dir();
    const answer = await host.run('Pulling', () => api.gitPull(dir), { files: true });
    if (answer?.kind === 'done') host.message('Up to date with the remote.', 'good');
    else if (answer?.kind === 'diverged') await bringTogether(answer);
  }

  async function sync() {
    if (!host.changes()?.hasUpstream) return push();
    const dir = host.dir();
    const answer = await host.run('Syncing', () => api.gitSync(dir), { files: true });
    if (answer?.kind === 'done') {
      host.message('In sync with the remote.', 'good');
      return true;
    }
    return answer?.kind === 'diverged' && (await bringTogether(answer)) && push();
  }

  /** Both sides have new commits. Resolves true when they were brought together. */
  async function bringTogether({ upstream, ahead, behind }) {
    const how = await choiceDialog({
      title: 'Both sides have new commits',
      message:
        `Here ${ahead === 1 ? 'is 1 commit' : `are ${ahead} commits`} that ${upstream.name} doesn't have, and it has ` +
        `${plural(behind, 'new commit')}. Nothing was changed yet.\n\n` +
        'Merge joins them with a merge commit. Rebase puts your commits on top of theirs.',
      choices: [
        { label: 'Merge', value: merge },
        { label: 'Rebase', value: rebase },
      ],
    });
    return how ? how(upstream) : false;
  }

  // ---- merge, rebase, cherry-pick, revert

  /** Say how something ended that may stop at conflicts. Resolves true when it's complete. */
  function ended(outcome, done) {
    if (!outcome) return false;
    if (outcome.conflicts) {
      host.message('It stopped at conflicts. Settle them, then continue.', 'warn');
      host.showChanges();
      return false;
    }
    host.message(outcome.moved ? done : 'Nothing to do: that is in here already.', outcome.moved ? 'good' : 'info');
    return true;
  }

  const here = () => host.changes()?.branch ?? 'what is checked out';

  async function merge(target) {
    const dir = host.dir();
    const outcome = await host.run('Merging', () => api.gitMerge(dir, target), { files: true });
    return ended(outcome, `Merged ${nameOf(target)} into ${here()}.`);
  }

  async function rebase(target) {
    const dir = host.dir();
    const pushed = await host.run(null, () => api.gitRebaseRewrites(dir, target));
    if (pushed === undefined) return false;
    if (pushed) {
      const ok = await confirmDialog({
        title: 'Rebase commits that were pushed?',
        message:
          `${plural(pushed, 'commit')} of ${here()} ${pushed === 1 ? 'is' : 'are'} on a remote already. A rebase makes ` +
          `${pushed === 1 ? 'it' : 'them'} anew, and then only a force push can send the branch, which CLI Workspaces ` +
          'never does: you would have to do that in a terminal. Merging avoids it.',
        confirmLabel: 'Rebase anyway',
        danger: true,
      });
      if (!ok) return false;
    }
    const outcome = await host.run('Rebasing', () => api.gitRebase(dir, target), { files: true });
    return ended(outcome, `Rebased ${here()} onto ${nameOf(target)}.`);
  }

  async function pickAnd(title, placeholder, action) {
    const picked = await pick(title, placeholder, (branches) =>
      targets(branches, ['branch', 'remote', 'tag'], (name, kind) => kind === 'branch' && name === branches.current),
    );
    if (picked) await action(picked.value);
  }

  async function undoCommit() {
    await host.caughtUp(); // or it would take the last commit for the one before
    const dir = host.dir();
    const { commit } = host.changes();
    const message = await host.run('Undoing', () => api.gitUndoCommit(dir, commit), {
      done: () => `Took back ${commit}. Its changes are staged.`,
    });
    if (message !== undefined) host.giveMessage(message);
  }

  /** The menu of a commit in History: { id, subject, refs }. */
  async function commitMenu({ id, refs = [] }, anchor) {
    const dir = host.dir();
    const target = { kind: 'commit', name: id };
    const short = id.slice(0, 7);
    const names = refs
      .filter((ref) => !ref.current && ref.kind !== 'head')
      .slice(0, 5)
      .map((ref) => ({ label: `Check out ${ref.name}`, value: () => switchTo({ kind: ref.kind, name: ref.name }) }));
    const pickCommit = (what, call, done) => async () =>
      ended(await host.run(what, () => call(dir, id), { files: true }), done);
    const action = await showMenu({
      anchor,
      title: short,
      items: [
        ...names,
        { label: 'Check out this commit', detail: 'on no branch', value: () => switchTo(target), separatorBefore: true },
        { label: 'New branch here…', value: () => newBranch(target) },
        { label: 'New tag here…', value: () => newTag(id) },
        {
          label: 'Cherry-pick',
          detail: `onto ${here()}`,
          value: pickCommit('Cherry-picking', api.gitCherryPick, `Cherry-picked ${short}.`),
          separatorBefore: true,
        },
        {
          label: 'Revert',
          detail: 'commits the opposite',
          value: pickCommit('Reverting', api.gitRevert, `Reverted ${short}.`),
        },
      ],
    });
    await action?.();
  }

  // ---- the stash

  async function stash(what) {
    const dir = host.dir();
    const [title, message] = {
      tracked: ['Stash changes', 'Puts the changes of files git knows aside, staged ones too. New files stay.'],
      all: ['Stash changes and new files', 'Puts all changes aside, and new files too. Ignored files stay.'],
      staged: ['Stash what is staged', 'Puts only the staged changes aside.'],
    }[what];
    const saved = await promptDialog({
      title,
      message,
      fields: [{ name: 'message', label: 'Message (optional)', placeholder: 'What is it?', optional: true }],
      confirmLabel: 'Stash',
      busyLabel: 'Stashing…',
      save: (values) => host.run('Stashing', () => api.gitStash(dir, values.message, what), { files: true, strict: true }),
    });
    if (saved) host.message('Stashed. It is listed under your changes.', 'good');
  }

  async function unstash({ id }, drop) {
    const dir = host.dir();
    const outcome = await host.run('Unstashing', () => api.gitUnstash(dir, id, drop), { files: true });
    if (!outcome) return;
    if (outcome.conflicts) {
      host.message('It conflicts with what is here. Settle the conflicts; the stash stays.', 'warn');
      host.showChanges();
    } else {
      host.message(drop ? 'The changes are back, and the stash is gone.' : 'The changes are back. The stash stays.', 'good');
    }
  }

  async function dropStashes(list) {
    const dir = host.dir();
    const one = list.length === 1;
    const ok = await confirmDialog({
      title: one ? 'Drop this stash?' : `Drop all ${list.length} stashes?`,
      message:
        (one ? `“${stashName(list[0])}” is thrown away.` : `They are thrown away:\n\n${listFiles(list.map(stashName))}`) +
        '\n\nAll worktrees of this repository share the list.',
      confirmLabel: 'Drop',
      danger: true,
    });
    if (!ok) return;
    await host.run('Dropping', () => api.gitDropStashes(dir, list.map((stash) => stash.id)), {
      done: () => (one ? 'Dropped the stash.' : `Dropped ${list.length} stashes.`),
    });
  }

  // ---- tags and remotes

  async function newTag(at = null) {
    const dir = host.dir();
    const saved = await promptDialog({
      title: 'New tag',
      message: at ? `At commit ${at.slice(0, 7)}. It stays here until you push it.` : 'At what is checked out. It stays here until you push it.',
      fields: [
        { name: 'name', label: 'Name', mono: true, placeholder: 'e.g. v1.2.0', clean: dashes },
        { name: 'message', label: 'Message (optional)', optional: true },
      ],
      confirmLabel: 'Create',
      save: ({ name, message }) => host.run('Tagging', () => api.gitAddTag(dir, name, message, at), { strict: true }),
    });
    if (saved) host.message('Made the tag.', 'good');
  }

  const pickTag = (title, more = []) =>
    pick(title, 'Type the name of the tag', (branches) => [...targets(branches, ['tag']), ...more]);

  /** The remote to use: the only one, or the one the user picks. */
  async function pickRemote(remotes, title) {
    if (remotes.length === 1) return remotes[0].name;
    if (!remotes.length) {
      host.message('This repository has no remote yet. Add one in the ⋯ menu.', 'warn');
      return null;
    }
    const picked = await pickDialog({
      title,
      placeholder: 'Type the name of the remote',
      items: remotes.map(({ name, url }) => ({ label: name, detail: url, icon: 'cloud', value: name })),
    });
    return picked?.value ?? null;
  }

  async function deleteTag() {
    const dir = host.dir();
    const picked = await pickTag('Delete a tag here');
    if (!picked) return;
    const { name } = picked.value;
    const ok = await confirmDialog({
      title: `Delete the tag ${name}?`,
      message: 'Only here: on a remote it stays.',
      confirmLabel: 'Delete',
      danger: true,
    });
    if (ok) await host.run('Deleting', () => api.gitDeleteTag(dir, name), { done: () => `Deleted the tag ${name}.` });
  }

  async function pushTag() {
    const dir = host.dir();
    const picked = await pickTag('Push a tag');
    const remote = picked && (await pickRemote(picked.branches.remotes, 'Push it to which remote?'));
    if (!remote) return;
    const { name } = picked.value;
    await host.run('Pushing', () => api.gitPushTag(dir, remote, name), { done: () => `Pushed ${name} to ${remote}.` });
  }

  async function deleteRemoteTag() {
    const dir = host.dir();
    // One that is gone here already can be typed.
    const other = { label: 'The name I typed', icon: 'pencil', value: OTHER, always: true, heading: '' };
    const picked = await pickTag('Delete a tag on a remote', [other]);
    const name = picked?.value === OTHER ? picked.text : picked?.value.name;
    const remote = name && (await pickRemote(picked.branches.remotes, 'Delete it on which remote?'));
    if (!remote) return;
    const ok = await confirmDialog({
      title: `Delete ${name} on ${remote}?`,
      message: 'It is deleted for everyone who uses that remote.',
      confirmLabel: 'Delete',
      danger: true,
    });
    if (ok) await host.run('Deleting', () => api.gitDeleteRemoteTag(dir, remote, name), { done: () => `Deleted ${name} on ${remote}.` });
  }

  async function addRemote() {
    const dir = host.dir();
    const saved = await promptDialog({
      title: 'Add a remote',
      message: 'Another copy of this repository. Its branches are fetched right away.',
      fields: [
        { name: 'url', label: 'Address', mono: true, placeholder: 'https://github.com/owner/repository.git' },
        { name: 'name', label: 'Name', mono: true, value: host.changes()?.hasUpstream ? '' : 'origin', placeholder: 'e.g. upstream', clean: dashes },
      ],
      confirmLabel: 'Add and fetch',
      busyLabel: 'Fetching…',
      save: ({ name, url }) => host.run('Fetching', () => api.gitAddRemote(dir, name, url), { strict: true }),
    });
    if (saved) host.message('Added the remote.', 'good');
  }

  async function removeRemote() {
    const dir = host.dir();
    const branches = await host.run(null, () => api.gitBranches(dir));
    if (!branches) return;
    const picked = await pickDialog({
      title: 'Remove a remote',
      placeholder: 'Type the name of the remote',
      items: branches.remotes.map(({ name, url }) => ({ label: name, detail: url, icon: 'cloud', value: name })),
    });
    if (!picked) return;
    const ok = await confirmDialog({
      title: `Remove ${picked.value}?`,
      message: 'This repository forgets it and its branches. Nothing is deleted over there.',
      confirmLabel: 'Remove',
      danger: true,
    });
    if (ok) await host.run('Removing', () => api.gitRemoveRemote(dir, picked.value), { done: () => `Removed ${picked.value}.` });
  }

  const fetchAll = (prune) => {
    const dir = host.dir();
    return host.run('Fetching', () => api.gitFetch(dir, { all: true, prune }), { done: () => 'Fetched from every remote.' });
  };

  // ---- menus

  /** A menu whose values are functions, or lists for another menu in the same place. */
  async function choose(anchor, title, items) {
    const picked = await showMenu({
      anchor,
      title,
      items: items.map((item) => (Array.isArray(item.value) ? { ...item, detail: '▸' } : item)),
    });
    if (Array.isArray(picked)) await choose(anchor, items.find((item) => item.value === picked).label, picked);
    else await picked?.();
  }

  /** The ⋯ menu. */
  function openMenu(anchor) {
    const changes = host.changes();
    if (!changes) return Promise.resolve();
    const { branch, commit, hasUpstream, staged, unstaged } = changes;
    const none = !commit;
    const stashes = host.stashes();
    const tracked = staged.length || unstaged.some((file) => file.kind !== 'untracked' && file.kind !== 'repository');
    return choose(anchor, branch ?? 'No branch', [
      { label: 'Switch branch…', value: checkout },
      { label: 'New branch…', value: () => newBranch(HEAD) },
      {
        label: 'Branch',
        value: [
          { label: 'New branch from…', value: () => newBranchFrom(), disabled: none },
          { label: 'Rename this branch…', value: renameBranch, disabled: !branch || none },
          { label: 'Push branch', detail: hasUpstream ? 'it was already' : '', value: push, disabled: !branch || none || hasUpstream },
          { label: 'Delete a branch…', value: deleteBranch, disabled: none, separatorBefore: true },
          { label: 'Delete a branch on its remote…', value: deleteRemoteBranch, disabled: none },
        ],
      },
      {
        label: 'Merge into this branch…',
        value: () => pickAnd(`Merge into ${here()}`, 'Type the branch to merge', merge),
        disabled: none,
        separatorBefore: true,
      },
      {
        label: 'Rebase this branch…',
        value: () => pickAnd(`Rebase ${here()} onto…`, 'Type the branch that comes first', rebase),
        disabled: none,
      },
      { label: 'Undo last commit', detail: 'back to staged', value: undoCommit, disabled: none },
      {
        label: 'Stash',
        separatorBefore: true,
        value: [
          { label: 'Stash changes…', value: () => stash('tracked'), disabled: none || !tracked },
          { label: 'Stash changes and new files…', value: () => stash('all'), disabled: none || !(staged.length + unstaged.length) },
          { label: 'Stash what is staged…', value: () => stash('staged'), disabled: none || !staged.length },
          { label: 'Apply the latest', detail: 'it stays', value: () => unstash(stashes[0], false), disabled: !stashes.length, separatorBefore: true },
          { label: 'Pop the latest', detail: 'it goes', value: () => unstash(stashes[0], true), disabled: !stashes.length },
          { label: 'Drop all stashes…', value: () => dropStashes(stashes), disabled: !stashes.length },
        ],
      },
      {
        label: 'Tags',
        value: [
          { label: 'New tag…', value: () => newTag(), disabled: none },
          { label: 'Push a tag…', value: pushTag },
          { label: 'Delete a tag here…', value: deleteTag, separatorBefore: true },
          { label: 'Delete a tag on a remote…', value: deleteRemoteTag },
        ],
      },
      {
        label: 'Remotes',
        value: [
          { label: 'Fetch from every remote', value: () => fetchAll(false) },
          { label: 'Fetch and tidy up', detail: 'forgets branches deleted there', value: () => fetchAll(true) },
          { label: 'Add a remote…', value: addRemote, separatorBefore: true },
          { label: 'Remove a remote…', value: removeRemote },
        ],
      },
      { label: 'Sync', detail: 'pull, then push', value: sync, disabled: !branch || none, separatorBefore: true },
    ]);
  }

  /** The menu next to Commit. */
  function openCommitMenu(anchor) {
    const item = (label, options, then, extra = {}) => {
      const why = host.canCommit(options);
      return { label, detail: why ?? '', disabled: why !== null, value: () => host.commit(options, then), ...extra };
    };
    return choose(anchor, 'Commit', [
      item('Commit everything', { all: true }),
      item('Commit, then push', {}, push, { separatorBefore: true }),
      item('Commit, then sync', {}, sync),
      item('Commit, signed off', { signoff: true }, undefined, { separatorBefore: true }),
    ]);
  }

  return { checkout, commitMenu, dropStashes, openCommitMenu, openMenu, pull, push, sync, unstash };
}
