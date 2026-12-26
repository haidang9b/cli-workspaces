// What can run in a pane, and where. A launch is { kind: 'shell' }, { kind: 'tool', tool, profile } or
// { kind: 'command', name }, as the backend takes it. A target is the directory, and the workspace it belongs to.

import { cssColor, folderName } from './parts.js';

export const SHELL = Object.freeze({ kind: 'shell' });

/** Not a launch yet: which saved session is asked next (resumeSaved). */
export const RESUME = Object.freeze({ kind: 'resume' });

export function isLaunch(value) {
  if (value?.kind === 'command') return typeof value.name === 'string';
  return Boolean(value) && (value.kind === 'shell' || (value.kind === 'tool' && typeof value.tool === 'string'));
}

/** Written as `cliws` does: "shell", "claude", "claude:work", "run:dev". */
export function launchLabel(launch) {
  if (launch?.kind === 'command') return `run:${launch.name}`;
  if (!launch || launch.kind !== 'tool') return 'shell';
  return launch.profile ? `${launch.tool}:${launch.profile}` : launch.tool;
}

/** What is saved of a launch, in a layout or a remembered tab: its CLI and profile, never which conversation it was. */
export function savedLaunch(launch) {
  if (!launch?.resume) return launch;
  const { resume: _id, ...rest } = launch;
  return rest;
}

/** What the tab started: "api: claude", or "api: claude + shell + gemini" for a split tab. */
export function tabLaunches(tab) {
  const labels = tab.panes.filter((pane) => pane.launch).map((pane) => launchLabel(pane.launch));
  return `${tab.target.name}: ${labels.length ? labels.join(' + ') : 'empty'}`;
}

export function toolName(overview, id) {
  return overview?.tools.find((tool) => tool.id === id)?.name ?? id;
}

export function resumeItem() {
  return { label: 'Resume…', value: RESUME, detail: 'a saved session', separatorBefore: true };
}

/**
 * The Open menu's items: Shell, each tool, each profile, each command saved in the workspace
 * `ws` (null for a folder without one), and RESUME. The other values are `launch` objects.
 */
export function launchItems(overview, ws) {
  const items = [{ label: 'Shell', detail: overview.shell, value: { kind: 'shell' } }];
  overview.tools.forEach((tool, index) => {
    items.push({
      label: tool.name || tool.id,
      value: { kind: 'tool', tool: tool.id, profile: null },
      detail: tool.installed ? '' : 'not installed',
      disabled: !tool.installed,
      separatorBefore: index === 0,
    });
  });
  overview.profiles.forEach((profile, index) => {
    items.push({
      label: `${toolName(overview, profile.tool)} · profile ${profile.name}`,
      value: { kind: 'tool', tool: profile.tool, profile: profile.name },
      detail: profile.installed ? '' : 'not installed',
      disabled: !profile.installed,
      separatorBefore: index === 0,
    });
  });
  ws?.commands.forEach((command, index) => {
    items.push({
      label: command.name,
      value: { kind: 'command', name: command.name },
      detail: command.value,
      separatorBefore: index === 0,
    });
  });
  items.push(resumeItem());
  return items;
}

export function workspaceTarget(ws) {
  return { dir: ws.dir, workspace: ws.name, name: ws.name, symbol: ws.symbol || null, hex: cssColor(ws.hex) };
}

export function folderTarget(dir) {
  return { dir, workspace: null, name: folderName(dir), symbol: null, hex: null };
}
