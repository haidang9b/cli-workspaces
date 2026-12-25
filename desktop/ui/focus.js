// For what takes the keyboard focus only after waiting for something: a file, the editor, a program that
// starts. The user may have gone elsewhere meanwhile, and what they type belongs there, not in a file or a
// session that took the focus late.

let acts = 0;
for (const type of ['pointerdown', 'keydown']) window.addEventListener(type, () => acts++, true);

/**
 * Call it when the user asks for something, before waiting. The answer says later whether it may take the
 * focus: when the user did nothing since, or when the focus is nowhere.
 */
export function askFocus() {
  const asked = acts;
  return () => asked === acts || document.activeElement === document.body;
}
