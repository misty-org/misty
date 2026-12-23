import { useEffect, useMemo } from "react";
import { useHostsStore } from "@/features/account/remote_devices";
import {
  parseBotWorkspaceId,
  serverSession,
  useServerConversations,
  useSessionRegistry,
  type AgentSession,
} from "@/features/sessions";
import { useCurrentDeviceId } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";

const unnamed = "Another computer";

/** The account's conversations that other computers run, and those computers' names. */
export function useConversationsElsewhere(account: string): {
  sessions: AgentSession[];
  names: ReadonlyMap<string, string>;
} {
  const here = useCurrentDeviceId();
  const list = useServerConversations((state) => (state.account === account ? state.byId : null));
  const local = useSessionRegistry((state) => state.sessionsById);
  const devices = useHostsStore((state) => state.devices);
  const loadDevices = useHostsStore((state) => state.load);
  const found = useMemo(() => {
    if (!list || !here) return [];
    return Object.values(list).filter(
      (row) => row.device_id !== here && !local[row.id] && !parseBotWorkspaceId(row.workspace_id),
    );
  }, [here, list, local]);
  const any = found.length > 0;
  useEffect(() => {
    if (any) void loadDevices();
  }, [any, loadDevices]);
  return useMemo(() => {
    const names = new Map(
      found.map((row) => [
        row.id,
        devices.find((device) => device.id === row.device_id)?.name || unnamed,
      ]),
    );
    return { sessions: found.map((row) => serverSession(account, row)), names };
  }, [account, devices, found]);
}

/** The name of the computer that runs a conversation, when that is another one. */
export function useConversationDevice(account: string, conversationId: string): string | undefined {
  return useConversationsElsewhere(account).names.get(conversationId);
}
