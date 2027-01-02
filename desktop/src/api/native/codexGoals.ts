import { getCurrentWebview } from "@tauri-apps/api/webview";
import { hasTauriInternals } from "@shared/platform/tauri";
import { invoke } from "./invoke";

export type CodexGoalStatus =
  | "active"
  | "paused"
  | "blocked"
  | "usageLimited"
  | "budgetLimited"
  | "complete"
  | "unknown";

export interface CodexGoalRecord {
  conversationId: string;
  objective: string;
  status: CodexGoalStatus;
  tokenBudget: number | null;
  tokensUsed: number;
  timeUsedSeconds: number;
  updatedAt: number;
  startedAt?: number;
  syncedWithCodex?: boolean;
}

export interface CodexGoalUpdatedEvent {
  conversationId: string;
  goal: CodexGoalRecord | null;
}

const CODEX_GOAL_EVENT = "misty://codex-goal-updated";

export async function codexGoalGet(
  conversationId: string,
  refresh = false,
): Promise<CodexGoalRecord | null> {
  if (!conversationId || !hasTauriInternals()) return null;
  return invoke<CodexGoalRecord | null>("codex_goal_get", {
    conversationId,
    refresh,
  });
}

export async function codexGoalSet(
  conversationId: string,
  objective: string,
  tokenBudget: number | null = null,
): Promise<CodexGoalRecord> {
  if (!hasTauriInternals()) {
    throw new Error("Codex goals require the Misty desktop app.");
  }
  return invoke<CodexGoalRecord>("codex_goal_set", {
    conversationId,
    objective,
    tokenBudget,
  });
}

export async function codexGoalPause(conversationId: string): Promise<CodexGoalRecord> {
  if (!hasTauriInternals()) {
    throw new Error("Codex goals require the Misty desktop app.");
  }
  return invoke<CodexGoalRecord>("codex_goal_pause", { conversationId });
}

export async function codexGoalResume(conversationId: string): Promise<CodexGoalRecord> {
  if (!hasTauriInternals()) {
    throw new Error("Codex goals require the Misty desktop app.");
  }
  return invoke<CodexGoalRecord>("codex_goal_resume", { conversationId });
}

export async function codexGoalClear(conversationId: string): Promise<void> {
  if (!hasTauriInternals()) return;
  await invoke<void>("codex_goal_clear", { conversationId });
}

export function onCodexGoalUpdated(listener: (event: CodexGoalUpdatedEvent) => void): () => void {
  if (!hasTauriInternals()) return () => {};
  let disposed = false;
  let unlisten: (() => void) | undefined;
  void getCurrentWebview()
    .listen<CodexGoalUpdatedEvent>(CODEX_GOAL_EVENT, ({ payload }) => {
      if (!disposed && payload) listener(payload);
    })
    .then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    })
    .catch(() => undefined);
  return () => {
    disposed = true;
    unlisten?.();
  };
}
