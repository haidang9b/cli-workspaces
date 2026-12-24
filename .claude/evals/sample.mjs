// A small made-up feature, "pins", for the evals that need a spec and tickets.

export const BEHAVIORS = [
  '`cliws ws pin <name>` pins a workspace, and `cliws ws unpin <name>` takes the pin away.',
  'Pinned workspaces come first in `cliws ws list`, before the most recently used ones.',
  'Pinning a workspace that does not exist is refused, and nothing is saved.',
  'The TUI sidebar shows pinned workspaces first too, with a pin after the name.',
  'Removing a workspace removes its pin.',
];

const SEAMS = `| Core functions | B1, B2, B3, B5 |
| TUI frame | B4 |
| End to end, commands: pin a workspace, see it first in the list, unpin it | B1, B2 |`;

export function spec({ status = 'agreed', behaviors = BEHAVIORS, seams = SEAMS, questions = 'None.' } = {}) {
  return `# Pins

Status: ${status}
Milestone: none
Written: 2026-12-24

## Problem

With many workspaces, the two or three used every day move around in the list.

## What you get

Pin a workspace, and it stays at the top of the list.

## Behaviors

${behaviors.map((text, i) => `- **B${i + 1}.** ${text}`).join('\n')}

## Hard rules

| Rule | Here |
|---|---|
| Wrap, never rewrite | Not affected |
| No credentials, no secrets stored or logged | Not affected: only workspace names are saved |
| Nothing typed into a session | Not affected |
| No network | Not affected |

## Where it lives

Pins are kept in \`state.json\`, not in \`config.toml\`. The order is made in the core library, so the commands and the TUI share it.

## Test seams

| Seam | Covers |
|---|---|
${seams}

## Out of scope

- Pinning folders.
- The desktop window.

## Open questions

${questions}
`;
}

export function ticket({ title, status = 'todo', blockedBy = 'none', covers, done }) {
  const tick = status === 'done' ? 'x' : ' ';
  return `# ${title}

Status: ${status}
Blocked by: ${blockedBy}
Covers: ${covers}

## Done when

${done.map((text) => `- [${tick}] ${text}`).join('\n')}

## Notes
`;
}
