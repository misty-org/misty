// Adapted from T3 Code composerShortcuts.ts and ChatComposer.tsx (3230a8a3).
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.

type Control = {
  open(): void;
  openEffort?(): boolean;
  stepEffort?(direction: 1 | -1): boolean;
};
const controls = new WeakMap<HTMLElement, Control>();

// ActionBar also renders inert copies for measuring both button sizes.
export function registerComposerControl(node: HTMLElement, control: Control) {
  controls.set(node, control);
  return () => {
    if (controls.get(node) === control) controls.delete(node);
  };
}
