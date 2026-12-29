import type { RunContextOfChat as RunContext } from "@/features/agents/tools/run_contexts";

export function notebookKey(runId: string, context: RunContext): string {
  const key = context.notebookKey?.trim();
  if (key) return key;
  return context.conversationId ? `conversation:${context.conversationId}` : `invocation:${runId}`;
}
