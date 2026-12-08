import { useEffect } from "react";
import { onRealtimeConnection, useSpacesStore } from "@/features/spaces";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { moveLocalChats } from "./move_local_chats";

export function useMoveLocalChats() {
  const account = useAgentAccountId();
  const ready = useSpacesStore((state) => state.snapshotReady && !state.referenceOnly);
  useEffect(() => {
    if (!account || !ready || !hasTauriInternals()) return;
    void moveLocalChats();
    return onRealtimeConnection((connectionId) => {
      if (connectionId) void moveLocalChats();
    });
  }, [account, ready]);
}
