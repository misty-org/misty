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
