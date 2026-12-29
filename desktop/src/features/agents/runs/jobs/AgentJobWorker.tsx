import { hasTauriInternals } from "@/shared/platform/tauri";
import { useEffect, useState } from "react";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { endAllHostedSessions } from "@/features/agents/runs/hosted-sessions/hosted_sessions";
import { startLocalToolHost } from "@/features/agents/tools/host";
import { startLocalRunWork } from "@/features/agents/tools";
import { followChatPages } from "@/features/agents/tabs/chat_pages";
import { watchLocalExecutionForKeepAwake } from "./keep_awake";
import { useLocalExecution } from "@/features/agents/runs/local-execution/local_execution_state";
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
    const stopRunWork = startLocalRunWork();
    const unwatch = watchLocalExecutionForKeepAwake((listener) => {
      const running = (state: ReturnType<typeof useLocalExecution.getState>) =>
        state.execution?.state === "running" || state.execution?.state === "waiting";
      listener(running(useLocalExecution.getState()));
      return useLocalExecution.subscribe((state) => listener(running(state)));
    });
    return () => {
      stopRunWork();
      unwatch();
      void endAllHostedSessions();
    };
  }, [host, accountId]);
  useEffect(() => {
    if (!hasTauriInternals() || !host) return;
    return startLocalToolHost();
  }, [host]);
  // A chat's pages lie in the window that shows the chat, whichever one that is.
  useEffect(() => followChatPages(), []);
  return null;
}
