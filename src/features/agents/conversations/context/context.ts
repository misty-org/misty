import type { AiContextReference } from "@/features/agents/runs/invocations/invocation_types";
import type { GlobalAiContextRef } from "@/features/agents/conversations/state/conversation_types";

export function mistyContextRef(ref: AiContextReference): GlobalAiContextRef {
  return { ...ref, source: "current", attached: true };
}
