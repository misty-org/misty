import { create } from "zustand";
import type { TeamRequest } from "./chat_agent_ports";

// Kept in this window only. The route contains a random lookup key, never a
// message, result or agent name. Loading or replaying a chat cannot create work.
export interface PrivateRequest extends TeamRequest {
  id: string;
  session: number;
  owner: string;
  prompt: string;
  result: string;
  status: "draft" | "running" | "review";
  runId?: string;
  error?: string;
}

export const usePrivateRequests = create<{ entries: Record<string, PrivateRequest> }>(() => ({
  entries: {},
}));
