import type { TerminalAgentId } from "./terminal_catalog";
import { officialGemini } from "@/features/engine-config/gemini";
import { invoke } from "@/native/invoke";
import { agentAccountId, isSignedIn } from "@/features/agents/personal/agent_account";
import { initialHerdrGrid, pixelArgs } from "./herdr_launch_grid";
import type { TerminalGrid } from "./terminal_rendering";
import { chooseTerminalFolder } from "./choose_terminal_folder";
import { terminalAPI } from "./terminal_api";
import { revealLocalShell } from "./paired_selection";
import { herdrClientId, selectHerdrClient } from "./terminal_surface";
import { modeTerminalKey, useTerminalStore } from "./terminal_store";
import { modeIdPrefix, newModePaneId, recoverModeTabs } from "./mode_sessions";

/** User-selected existing project. Refusal to open must never grant a new folder. */
export async function openLinkedTerminal(
  scope: string,
  folder: string,
  current: () => boolean = () => true,
) {
  return openTerminal(scope, folder, current);
}

/** Workspace agents are fresh, private local PTYs. Neither data nor commands
 * enter a running shell. A tab restore can only attach to that living PTY. */
export async function openWorkspaceAgent(
  scope: string,
  folder: string,
  engine: TerminalAgentId,
  current: () => boolean,
) {
  if (!scope || !folder) throw new Error("Choose a linked workspace for this agent.");
  if (engine === "gemini") {
    if (!current()) return;
    const channels = await invoke<Parameters<typeof officialGemini>[0]>("engine_channels_list");
    if (!officialGemini(channels)) throw new Error("Enable Gemini CLI’s own sign-in in Settings.");
  }
  return openTerminal(scope, folder, current, engine);
}

async function openTerminal(
  scope: string,
  folder: string,
  current: () => boolean,
  engine?: TerminalAgentId,
  guarded = false,
) {
  if (!current()) return;
  const chat = modeTerminalKey(scope);
  if (!useTerminalStore.getState().tabsByChat[chat]) {
    const kept = await terminalAPI.modeTabs(scope);
    if (!current()) return;
    recoverModeTabs(chat, kept);
  }
  if (!current()) return;
  const id = engine ? modeIdPrefix + "agent-" + crypto.randomUUID() : newModePaneId(folder);
  if (engine) await terminalAPI.startAgent(id, folder, scope, engine);
  else await terminalAPI.open(id, folder, 100, 30, false, false, scope);
  // A reviewed quick command is bound to its exact source pane. Retire
  // only this fresh, empty shell if the source changed before it opened.
  if (guarded && !current()) {
    await terminalAPI.close(id).catch(() => undefined);
    return;
  }
  useTerminalStore.getState().reopenTab(chat, id, folder);
  if (current()) revealLocalShell(scope);
  return id;
}

export const openQuickTerminal = (scope: string, current: () => boolean) =>
  openTerminal(scope, "", current, undefined, true);

export const openScratchTerminal = (scope: string, current: () => boolean) =>
  openLinkedTerminal(scope, "", current);

// A transition can briefly mount two viewers. Share only a pending launch
// within one owner. Once it settles the host inventory is authoritative again.
const starting = new Map<string, Promise<{ id: string; folder: string }>>();
export function startPrivateHerdr(scope: string, grid: TerminalGrid) {
  const pending = starting.get(scope);
  if (pending) return pending;
  const pane = { id: "tui-" + crypto.randomUUID(), folder: "" };
  const opening = terminalAPI
    .open(pane.id, pane.folder, grid.cols, grid.rows, false, false, scope, ...pixelArgs(grid))
    .then(() => pane)
    .finally(() => starting.delete(scope));
  starting.set(scope, opening);
  return opening;
}

/** Switch an existing shell's approved project to its private Herdr client. */
export async function openLinkedHerdr(
  scope: string,
  folder: string,
  current: () => boolean,
  stage: HTMLElement | null = null,
) {
  const clients = await terminalAPI.modeTabs(scope);
  if (!current()) return;
  const existing = clients.find(
    (entry) => entry.running && herdrClientId.test(entry.id) && entry.folder === folder,
  );
  if (existing) {
    selectHerdrClient(scope, { id: existing.id, folder });
    return;
  }
  const grid = await initialHerdrGrid(stage);
  if (!current()) return;
  const pane = folder
    ? { id: "tui-" + crypto.randomUUID(), folder }
    : await startPrivateHerdr(scope, grid);
  if (folder)
    await terminalAPI.open(
      pane.id,
      folder,
      grid.cols,
      grid.rows,
      false,
      false,
      scope,
      ...pixelArgs(grid),
    );
  if (current()) selectHerdrClient(scope, { id: pane.id, folder });
}

export async function openTerminalFolder(scope: string, mounted: () => boolean) {
  const chat = modeTerminalKey(scope);
  if (!useTerminalStore.getState().tabsByChat[chat]) {
    const kept = await terminalAPI.modeTabs(scope);
    if (!mounted()) return;
    recoverModeTabs(chat, kept);
  }
  const pane = await chooseTerminalFolder(scope, mounted, modeIdPrefix);
  // A scoped shell opened just before a view change remains reachable in its original Space.
  if (!pane) return;
  useTerminalStore.getState().reopenTab(chat, pane.id, pane.folder);
  if (mounted()) revealLocalShell(scope);
  return pane.id;
}

export function canChooseComputer(scope: string) {
  try {
    const key: unknown = JSON.parse(scope);
    return (
      Array.isArray(key) &&
      key.length === 4 &&
      key[3] === null &&
      key.slice(0, 3).every((field) => typeof field === "string" && field.length > 0) &&
      key[0] === agentAccountId() &&
      isSignedIn()
    );
  } catch {
    return false;
  }
}
