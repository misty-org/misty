import type { ShellMode } from "./shell_modes";

// An expansion is a round-trip within a single live navigation owner. The
// object dies on an account, profile, window or Space change. Never persist
// a return request, a paired target or a command to run.
export function createTerminalHandoff(scope: string) {
  let expanded = false;
  let attached: symbol | undefined;
  let returnToPanel: (() => boolean) | undefined;
  return {
    scope,
    carry() {
      expanded = true;
    },
    attach() {
      const owner = Symbol();
      attached = owner;
      return () => {
        if (attached === owner) attached = undefined;
      };
    },
    switchMode(from: ShellMode, to: ShellMode, canOpen: () => boolean) {
      returnToPanel =
        expanded && attached && from === "terminal" && to === "workbench" ? canOpen : undefined;
      if (to !== "terminal") expanded = false;
    },
    shouldOpen() {
      return Boolean(returnToPanel?.());
    },
    consumed() {
      returnToPanel = undefined;
      expanded = false;
    },
  };
}

export type TerminalHandoff = ReturnType<typeof createTerminalHandoff>;
