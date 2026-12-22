// Adapted from Orca terminal-quick-commands.ts and run-quick-command-in-new-tab.ts,
// 298e0587 (MIT © 2026 Lovecast Inc.). No agent route or shell execution.
import { createContext } from "react";
import { quickCommandIssue, type TerminalQuickCommand as Entry } from "@misty/ui";
import {
  isAPISessionTransitioning,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { agentAccountId, isSignedIn } from "@/features/agents/personal/agent_account";
import { currentProfile, currentWindowId, spaceWindow } from "@/features/app-windows";
import { modeTerminalKey, terminalPanes, useTerminalStore } from "./terminal_store";
import { useTerminalSurface } from "./terminal_surface";
import { useTerminalLive } from "./terminal_live";
import { terminalAPI } from "./terminal_api";

type List = { commands: readonly Entry[]; recent?: string };
export interface CommandOwner {
  scope: string;
  source: string;
  generation: number;
  folder: string;
  key: string;
}
export interface StagedCommand {
  owner: CommandOwner;
  id: string;
  row: Entry;
}
export const QuickCommandsContext = createContext<{
  open?: () => void;
  stage?: StagedCommand;
  dismiss(): void;
} | null>(null);

// The desktop vault stores a single authentication record. Keep command
// text entirely in this renderer, separate from tab/layout restoration.
const saved = new Map<string, List>();
const none: List = { commands: [] };
export function sourcePosition(scope: string) {
  const chat = modeTerminalKey(scope);
  const state = useTerminalStore.getState();
  const tab = state.tabsByChat[chat]?.find((t) => t.id === state.activeByChat[chat]);
  const pane =
    tab &&
    terminalPanes(tab).find((p) => p.id === (tab.layout?.focus ?? tab.activePaneId ?? tab.id));
  return { folder: pane?.folder ?? "", source: JSON.stringify([tab?.id, pane?.id, pane?.folder]) };
}
function ownerMatches(scope: string, generation: number) {
  const account = agentAccountId();
  const view = useTerminalSurface.getState()[scope];
  return (
    !!account &&
    isSignedIn() &&
    readAPIAccountId() === account &&
    !isAPISessionTransitioning() &&
    generation === readAPISessionGeneration() &&
    view?.view !== "herdr" &&
    !view?.shellsDetached &&
    scope ===
      JSON.stringify([account, currentProfile().id, currentWindowId(), spaceWindow().spaceId])
  );
}
export function stagedHere(stage: StagedCommand) {
  const { owner, id, row } = stage;
  const chat = modeTerminalKey(owner.scope);
  const state = useTerminalStore.getState();
  const tab = state.tabsByChat[chat]?.find((t) => t.id === id);
  const live = useTerminalLive.getState().byId[id];
  return (
    ownerMatches(owner.scope, owner.generation) &&
    state.activeByChat[chat] === id &&
    /^mode-terminal-scratch-[0-9a-f-]{36}$/.test(id) &&
    tab?.folder === "" &&
    terminalPanes(tab).length === 1 &&
    sourcePosition(owner.scope).source === JSON.stringify([id, id, ""]) &&
    !live?.agent &&
    live?.state !== "blocked" &&
    live?.state !== "working" &&
    !quickCommandIssue(row) &&
    saved.get(owner.key)?.commands.includes(row) === true
  );
}

export async function checkFreshTab(stage: StagedCommand) {
  if (!stagedHere(stage)) return false;
  const tabs = await terminalAPI.modeTabs(stage.owner.scope);
  const matching = tabs.filter((row) => row.id === stage.id);
  const tab = matching[0];
  return (
    matching.length === 1 && !!tab?.running && tab.shown && tab.folder === "" && stagedHere(stage)
  );
}
