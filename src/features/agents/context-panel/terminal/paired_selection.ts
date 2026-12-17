import { useLayoutEffect, useState } from "react";
import type { PairedShell } from "./paired_terminal";
import { selectTerminalSurface } from "./terminal_surface";

// A Terminal tab can stay mounted behind Workbench. An explicit local
// destination must detach that tab's paired viewer even if the shared local
// surface already said "shells". Inventory reads and foreground changes never
// publish a destination. Do not save a peer or close its running processes.
const reveals = new Set<(scope: string) => void>();

export function revealLocalShell(scope: string) {
  selectTerminalSurface(scope, "shells");
  for (const reveal of reveals) reveal(scope);
}

export function usePairedSelection(scope: string) {
  const [picking, setPicking] = useState(false);
  const [shell, setShell] = useState<PairedShell>();
  useLayoutEffect(() => {
    const clear = (owner: string) => {
      if (owner !== scope) return;
      setPicking(false);
      setShell(undefined);
    };
    reveals.add(clear);
    return () => {
      reveals.delete(clear);
    };
  }, [scope]);
  return { picking, setPicking, shell, setShell };
}
