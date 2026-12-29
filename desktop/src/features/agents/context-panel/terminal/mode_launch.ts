import { terminalAPI } from "./terminal_api";
import { initialTerminalGrid } from "./terminal_rendering";
import { modeTerminalKey, useTerminalStore } from "./terminal_store";
import { newModePaneId, recoverModeTabs } from "./mode_sessions";

/** User-selected existing project. Refusal to open must never grant a new folder. */
export async function openLinkedTerminal(
  scope: string,
  folder: string,
  current: () => boolean = () => true,
) {
  if (!current()) return;
  const chat = modeTerminalKey(scope);
  if (!useTerminalStore.getState().tabsByChat[chat]) {
    const kept = await terminalAPI.modeTabs(scope);
    if (!current()) return;
    recoverModeTabs(chat, kept);
  }
  if (!current()) return;
  const id = newModePaneId(folder);
  const grid = initialTerminalGrid();
  await terminalAPI.open(
    id,
    folder,
    grid.cols,
    grid.rows,
    false,
    false,
    scope,
    grid.pixelWidth,
    grid.pixelHeight,
  );
  useTerminalStore.getState().reopenTab(chat, id, folder);
  return id;
}

export const openScratchTerminal = (scope: string, current: () => boolean) =>
  openLinkedTerminal(scope, "", current);
