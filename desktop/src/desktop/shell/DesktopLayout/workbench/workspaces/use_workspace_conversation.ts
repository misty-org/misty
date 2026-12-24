import { useMemo } from "react";
import { useHostsStore } from "@/features/account";
import { useServerConversations, useSessionRegistry } from "@/features/sessions";
import { useCurrentDeviceId } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";
import { workspaceChatId } from "./workspace_agent_profile";

/**
 * Resolves the conversation shown for a workspace. Ordinary chats work across all of the
 * owner's computers without pinning to one device; server turns sync in and can continue here.
 */
export function useWorkspaceConversation(
  workspaceId: string,
  target: string | undefined,
  viewerUserId: string,
) {
  const currentDeviceId = useCurrentDeviceId();
  const registrySession = useSessionRegistry((s) =>
    target ? s.findByRuntimeId(target) : undefined,
  );
  const serverRow = useServerConversations((s) =>
    target && s.account === viewerUserId ? s.byId[target] : undefined,
  );
  const devices = useHostsStore((s) => s.devices);

  const serverDeviceId = serverRow?.device_id ?? null;
  const fromAnotherDevice = Boolean(
    serverDeviceId && currentDeviceId && serverDeviceId !== currentDeviceId,
  );
  const previousDeviceName = useMemo(() => {
    if (!serverDeviceId) return undefined;
    return devices.find((item) => item.id === serverDeviceId)?.name || serverDeviceId;
  }, [devices, serverDeviceId]);

  const chat = workspaceChatId(workspaceId);
  const fallbackConversationId = target ? `${chat}:${target}` : chat;
  const effectiveConversationId =
    registrySession?.sessionId ?? (serverRow ? serverRow.id : fallbackConversationId);

  return {
    registrySession,
    serverRow,
    fromAnotherDevice,
    previousDeviceId: serverDeviceId,
    previousDeviceName,
    stillUploading: Boolean(fromAnotherDevice && serverRow?.active_run_id),
    fallbackConversationId,
    effectiveConversationId,
  };
}
