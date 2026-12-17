import type { OrchestratorRunHost } from "@misty/sdk";
import { useUserStore } from "@/features/account/core";
import { useHostedRunsStore } from "@/features/agents";
import { hubAPI } from "./hub_api";
import { createHubRunHost } from "./hub_run_host";
import { syncHubAgent } from "./hub_channel";

interface SpaceRunHost extends OrchestratorRunHost {
  listMemories(): ReturnType<typeof hubAPI.listMemories>;
  saveMemory(
    input: Parameters<typeof hubAPI.createMemory>[1],
  ): ReturnType<typeof hubAPI.createMemory>;
}

export async function hubRunContext(
  spaceId: string,
  agentId: string,
  tool: string,
  input: unknown,
): Promise<SpaceRunHost | undefined> {
  const action = String((input as { action?: unknown } | null)?.action ?? "");
  const deletes = action.includes("delete");
  if (tool !== "agents" && !deletes) return undefined;
  const hub = await hubAPI.get(spaceId).catch(() => null);
  if (!hub?.agent_id || hub.agent_id !== agentId) return undefined;
  if (deletes) throw new Error("The Orchestrator cannot delete items.");
  const host = createHubRunHost();
  const user = useUserStore.getState();
  const asker = Object.values(useHostedRunsStore.getState().runs).find(
    (run) => run.spaceId === spaceId && run.channelId === hub.conversation_id,
  );
  const requestedByUserId = asker?.requesterUserId || user.me?.id || user.accountId || "";
  const requestedBy = asker?.requesterName || user.me?.username || user.me?.email || "";
  return {
    listMemories: () => hubAPI.listMemories(spaceId),
    async saveMemory({ title, content, category }) {
      const memory = await hubAPI.createMemory(spaceId, {
        title,
        content,
        ...(category ? { category } : {}),
      });
      await syncHubAgent(spaceId, hub).catch(() => undefined);
      return memory;
    },
    channelDevices: (request) => host.channelDevices(request),
    runStatus: (request) => host.runStatus(request),
    runRead: (request) => host.runRead(request),
    async startRun(request) {
      const started = await host.startRun({ ...request, requestedBy, requestedByUserId });
      if (started.threadId && started.status !== "needs_device") {
        await hubAPI
          .postReply(spaceId, `Started ${started.threadTitle || "a task"}.`, {
            tasks: [
              {
                taskId: started.taskId || started.threadId,
                channelId: started.channelId,
                channelName: started.channelName,
                threadId: started.threadId,
                threadTitle: started.threadTitle,
                device: started.device,
                status: started.status,
                requestedBy,
                requestedByUserId,
              },
            ],
          })
          .catch(() => undefined);
      }
      return started;
    },
  };
}
