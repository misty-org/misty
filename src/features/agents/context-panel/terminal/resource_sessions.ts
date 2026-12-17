import type { ResourceSession } from "@misty/ui";
import { folderName } from "@/features/agents/engines/engines_api";
import {
  editLayout,
  endModePane,
  modeIdPrefix,
  recoverModeTabs,
  scratchTerminalLabel,
} from "./mode_sessions";
import { clearTerminalSessionState } from "./sessions";
import { terminalAPI, type KeptTerminal } from "./terminal_api";
import { useTerminalLive } from "./terminal_live";
import { modeTerminalKey, terminalPanes, useTerminalStore } from "./terminal_store";
import { revealLocalShell } from "./paired_selection";
import { focusPane } from "./tile_layout";

// The host checks the exact window, account, profile and Space. Never fall back
// to the unscoped list or offer Herdr's private tui-* clients as shell tabs.
async function liveShells(scope: string) {
  if (!scope) throw new Error("Choose a workspace to see its terminals.");
  const kept = await terminalAPI.modeTabs(scope);
  return kept.filter(({ id, running }) => running && id.startsWith(modeIdPrefix));
}

function tabFor(chat: string, id: string) {
  return useTerminalStore
    .getState()
    .tabsByChat[chat]?.find((tab) => terminalPanes(tab).some((pane) => pane.id === id));
}

function describeShell(chat: string, shell: KeptTerminal): ResourceSession {
  const { id, folder } = shell;
  const tab = tabFor(chat, id);
  const live = useTerminalLive.getState().byId[id];
  const workspace = folder ? folderName(folder) : scratchTerminalLabel;
  return {
    id,
    folder,
    workspace,
    label: live?.customLabel || tab?.title || live?.title || shell.title || workspace,
    agent: live?.agent ?? null,
    state: live?.state ?? "unknown",
    // A not-yet-mounted Terminal may still have a restorable split tree.
    binding: tab ? "bound" : useTerminalStore.getState().tabsByChat[chat] ? "unbound" : "pending",
  };
}

export async function readResourceSessions(scope: string) {
  const chat = modeTerminalKey(scope);
  return (await liveShells(scope)).map((shell) => describeShell(chat, shell));
}

/** Ending requires a person's confirmation in the resource or workspace session list. */
export async function controlResourceSession(
  scope: string,
  session: ResourceSession,
  action: "reveal" | "end",
  isCurrent: () => boolean,
) {
  const kept = await liveShells(scope);
  if (!isCurrent()) return;
  const shell = kept.find(({ id, folder }) => id === session.id && folder === session.folder);
  if (!shell) throw new Error("That terminal is no longer available in this workspace.");
  const { id, folder } = shell;
  const chat = modeTerminalKey(scope);
  if (action === "end") {
    const current = describeShell(chat, shell);
    if (
      current.binding !== session.binding ||
      current.label !== session.label ||
      current.state !== session.state ||
      current.agent !== session.agent
    ) {
      throw new Error("This terminal changed. Review it before ending the session.");
    }
    const tab = tabFor(chat, id);
    if (tab) await endModePane(chat, tab.id, id);
    else {
      await terminalAPI.close(id);
      clearTerminalSessionState(id);
    }
    return;
  }

  // Reconstruct saved layouts only on an explicit jump. Reading the footer
  // must never change the active tab or make a new terminal.
  recoverModeTabs(chat, kept);
  if (!tabFor(chat, id)) useTerminalStore.getState().reopenTab(chat, id, folder);
  const tab = tabFor(chat, id);
  if (!tab) throw new Error("Couldn't locate that terminal tab.");
  editLayout(chat, tab.id, (layout) => focusPane(layout, id));
  useTerminalStore.getState().selectTab(chat, tab.id);
  revealLocalShell(scope);
}
