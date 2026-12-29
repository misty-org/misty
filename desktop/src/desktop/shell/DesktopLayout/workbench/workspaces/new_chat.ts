import { createLogicalSessionId, useSessionRegistry } from "@/features/sessions";

/**
 * Records a new chat with an agent and gives the ID that stands for it. A chat has no terminal
 * behind it: its turns run on the agent's engine as messages are sent, here or on the computer
 * its folder is on.
 */
export function registerNewChat(input: {
  account?: string;
  /** Optional explicit session ID (used by Build threads where thread ID === session ID). */
  sessionId?: string;
  workspaceId: string;
  workspaceName?: string;
  /** The checkout's branch, when the folder is one. */
  checkout?: string;
  agentName: string;
  engine: string;
  /** The other computer the agent runs on. This computer when left out. */
  device?: { id: string; name: string };
  /** The Space whose tools the agent gets. */
  spaceId?: string;
  /** Whether a first message goes out with it. */
  working?: boolean;
}): string {
  const sessionId = input.sessionId || createLogicalSessionId();
  const registry = useSessionRegistry.getState();
  if (typeof registry?.upsertSession !== "function") return sessionId;
  registry.upsertSession({
    sessionId,
    account: input.account || registry.account || "local",
    workspaceId: input.workspaceId,
    workspaceName: input.workspaceName || input.workspaceId,
    checkoutId: input.checkout || "default",
    checkoutLabel: input.checkout || "default",
    activeDeviceId: input.device?.id ?? "local",
    activeDeviceName: input.device?.name ?? "Local",
    agentName: input.agentName,
    provider: input.engine,
    model: "",
    status: input.working ? "working" : "idle",
    statusDetail: "",
    linkedTaskId: null,
    linkedSpaceId: input.spaceId || null,
    linkedTaskKey: null,
    bindings: [],
  });
  return sessionId;
}
