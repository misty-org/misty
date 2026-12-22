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
