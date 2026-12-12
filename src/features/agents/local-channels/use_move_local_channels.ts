import { useEffect } from "react";
import { onRealtimeConnection } from "@/api/realtime/realtime_extras";
import { useSpacesReady } from "@/features/agents/spaces-gateway/spaces_gateway";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { moveLocalChannels } from "./move_local_channels";

export function useMoveLocalChannels() {
  const account = useAgentAccountId();
  const ready = useSpacesReady();
  useEffect(() => {
    if (!account || !ready || !hasTauriInternals()) return;
    void moveLocalChannels();
    return onRealtimeConnection((connectionId) => {
      if (connectionId) void moveLocalChannels();
    });
  }, [account, ready]);
}
