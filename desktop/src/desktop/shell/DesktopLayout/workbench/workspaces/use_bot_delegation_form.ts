import { useState } from "react";
import { notify } from "@misty/ui";
import type { BotRecord } from "@/features/sessions";
import { errorText } from "@/shared/lib/format";
import type { BotAuthorizedCatalog, BotCatalogWorkspace } from "./bot_catalog";
import { useBotControllerStore } from "./bot_controller";
import { makeBotId } from "./bot_records";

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
      const parentRequestId = makeBotId("parent");
      const childRequestId = makeBotId("child");
      await useBotControllerStore.getState().dispatchDelegation({
        botId: bot.botId,
        botHostDeviceId: bot.deviceId,
        parentRequestId,
        childRequestId,
        targetDeviceId: targetWs.deviceId,
        targetDeviceName: targetWs.deviceName,
        targetWorkspaceId: targetWs.workspaceId,
        targetWorkspaceName: targetWs.name,
        targetSessionId: `sess_${targetWs.workspaceId}_${childRequestId}`,
        provider: bot.provider,
        model: bot.model || undefined,
        location: targetWs.folder,
        prompt: promptText,
      });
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
