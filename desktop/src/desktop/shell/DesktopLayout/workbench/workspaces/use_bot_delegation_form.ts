import { useState } from "react";
import { notify } from "@misty/ui";
import type { BotRecord } from "@/features/sessions";
import { errorText } from "@/shared/lib/format";
import type { BotAuthorizedCatalog, BotCatalogWorkspace } from "./bot_catalog";
import { useBotControllerStore } from "./bot_controller";
import { handedTo } from "@misty/work/bots/delegations";

export type BotDelegationForm = ReturnType<typeof useBotDelegationForm>;

/** Workspaces on two computers can share an id, so a pick names both. */
export function workspaceKey(ws: BotCatalogWorkspace): string {
  return `${ws.deviceId}::${ws.workspaceId}`;
}

/** Work being handed to another workspace; it outlives the panel it is written in. */
export function useBotDelegationForm(
  bot: BotRecord | undefined,
  catalog: BotAuthorizedCatalog | null,
) {
  const [expandedDelegations, setExpandedDelegations] = useState<Record<string, boolean>>({});
  const [addingDelegation, setAddingDelegation] = useState(false);
  const [delegationPrompt, setDelegationPrompt] = useState("");
  const [delegationTargetKey, setDelegationTargetKey] = useState("");
  const [dispatchingDelegation, setDispatchingDelegation] = useState(false);

  async function dispatch() {
    if (!bot || !catalog) return;
    const promptText = delegationPrompt.trim();
    const targetWs =
      catalog.workspaces.find((ws) => workspaceKey(ws) === delegationTargetKey) ??
      catalog.workspaces[0];
    if (!targetWs || !promptText) {
      notify({ tone: "error", message: "Choose a workspace and enter a delegation prompt." });
      return;
    }
    setDispatchingDelegation(true);
    try {
      await useBotControllerStore.getState().dispatchDelegation(
        handedTo(
          bot,
          {
            computer: { id: targetWs.deviceId, name: targetWs.deviceName },
            workspace: { id: targetWs.workspaceId, name: targetWs.name },
            folder: targetWs.folder,
          },
          promptText,
        ),
      );
      setDelegationPrompt("");
      setAddingDelegation(false);
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
    } finally {
      setDispatchingDelegation(false);
    }
  }

  return {
    expandedDelegations,
    setExpandedDelegations,
    addingDelegation,
    setAddingDelegation,
    delegationPrompt,
    setDelegationPrompt,
    delegationTargetKey,
    setDelegationTargetKey,
    dispatchingDelegation,
    dispatch,
  };
}
