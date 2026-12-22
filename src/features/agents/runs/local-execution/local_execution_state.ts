import { create } from "zustand";
import type { AiInvocationDeviceContext } from "@/features/agents/runs/invocations/invocation_types";
import type { GlobalAiContextRef } from "@/features/agents/conversations/state/conversation_types";

export interface Execution {
  taskId: string;
  conversationId?: string;
  accountId: string;
  agentId: string;
  spaceId: string;
  state: "running" | "waiting" | "paused" | "finished";
  views: string[];
  childViews?: string[];
  autopilot?: boolean;
  desktopControl?: boolean;
  ready?: boolean;
  context: GlobalAiContextRef[];
  deviceContexts: AiInvocationDeviceContext[];
}
export const useLocalExecution = create<{ execution: Execution | null }>(() => ({
  execution: null,
}));
