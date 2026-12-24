import { tookText } from "../progress/step_view";
import { formatCost, formatTokens } from "./chat_usage";
import type { GlobalAiMessage } from "./conversation_types";

/** When a reply came, how long it took and what it used, in one line. */
export function replyDetails(message: GlobalAiMessage, when: string) {
  const usage = message.usage;
  const cost = usage?.costUsd;
  return [
    when,
    message.durationMs ? `worked for ${tookText(message.durationMs)}` : "",
    usage?.output ? tokenBreakdown(usage) : "",
    typeof cost === "number" && cost > 0 ? formatCost(cost) : "",
  ]
    .filter(Boolean)
    .join(", ");
}

function tokenBreakdown(usage: NonNullable<GlobalAiMessage["usage"]>) {
  return [
    usage.input ? `${formatTokens(usage.input)} in` : "",
    usage.output ? `${formatTokens(usage.output)} out` : "",
    usage.reasoning ? `${formatTokens(usage.reasoning)} reasoning` : "",
    usage.cacheRead ? `${formatTokens(usage.cacheRead)} cached` : "",
  ]
    .filter(Boolean)
    .join(", ");
}
