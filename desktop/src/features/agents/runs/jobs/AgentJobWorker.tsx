import { hasTauriInternals } from "@/shared/platform/tauri";
import { useEffect, useState } from "react";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { startLocalToolHost } from "@/features/agents/tools/host";
import { startLocalRunWork } from "@/features/agents/tools";
import { followChatPages } from "@/features/agents/tabs/chat_pages";
import { isHostWindow, onHostWindow } from "@/features/app-windows";

function useHostWindow() {
  const [host, setHost] = useState(false);
  useEffect(() => {
    let active = true;
    void isHostWindow().then((value) => active && setHost(value));
    const stop = onHostWindow(() => void isHostWindow().then((value) => active && setHost(value)));
    return () => {
      active = false;
      stop();
    };
  }, []);
  return host;
}

export function AgentJobWorker() {
  const accountId = useAgentAccountId();
  const host = useHostWindow();

  useEffect(() => {
    if (!hasTauriInternals() || !host) return;
    return startLocalRunWork();
  }, [host, accountId]);
  useEffect(() => {
    if (!hasTauriInternals() || !host) return;
    return startLocalToolHost();
  }, [host]);
  // A chat's pages lie in the window that shows the chat, whichever one that is.
  useEffect(() => followChatPages(), []);
  return null;
}
