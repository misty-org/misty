import type { TerminalAgentId } from "./terminal_catalog";
import { officialGemini } from "@/features/engine-config/gemini";
import { invoke } from "@/native/invoke";
import { terminalAPI } from "./terminal_api";
import { revealLocalShell } from "./paired_selection";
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

export const openScratchTerminal = (scope: string, current: () => boolean) =>
  openLinkedTerminal(scope, "", current);
