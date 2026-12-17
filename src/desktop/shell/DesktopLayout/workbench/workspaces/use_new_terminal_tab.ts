import { useLayoutEffect, useRef } from "react";
import { notify } from "@misty/ui";
import { useShortcutHandler } from "@/features/shortcuts";
import { openScratchTerminal } from "@/features/agents";
import { useWorkspaceStore } from "@/features/app-windows";
import { showFloatingTerminal } from "@/desktop/shell/DesktopLayout/floating_terminal_open";
import { failureText } from "@/desktop/shell/DesktopLayout/workbench/worktrees";

// Orca tab.newTerminal in Workbench. Each launch gets a new private tab,
// even if a connected shell, Herdr session or agent already has focus.
export function useNewTerminalTab(scope: string, enabled: boolean) {
  const launch = useRef<object | undefined>(undefined);
  const side = useWorkspaceStore((s) => s.side);
  useLayoutEffect(
    () => () => {
      launch.current = undefined;
    },
    [side, scope, enabled],
  );
  useShortcutHandler(
    "tab.newTerminal",
    () => {
      if (!enabled || launch.current || side !== useWorkspaceStore.getState().side) return false;
      const token = {};
      launch.current = token;
      const current = () => launch.current === token && side === useWorkspaceStore.getState().side;
      void openScratchTerminal(scope, current)
        .then((id) => {
          if (id && current()) showFloatingTerminal.run(scope);
        })
        .catch((error) => {
          if (current()) notify({ tone: "error", message: failureText(error) });
        })
        .finally(() => {
          if (launch.current === token) launch.current = undefined;
        });
    },
    enabled,
  );
}
