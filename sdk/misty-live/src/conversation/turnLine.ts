import { plainLine } from "@misty/agent-kit/progress/stepView";
import { turnPhrase } from "@misty/agent-kit/progress/turnModel";
import { requestWords, turnBody } from "@misty/agent-kit/turns/turnBody";
import { questionWaiting, type TurnView } from "@misty/agent-kit/turns/turnView";
import { visibleConversationContent } from "./conversationTurns";
import { splitFailure } from "./failureSummary";
import type { TurnStatus } from "./savedTurns";

const lowered = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);

/** Where a turn stands, in one line for a list: what it asks, what it does now, or how it ended. */
export function turnLine(
  view: TurnView | undefined,
  status: TurnStatus,
  content: string,
  body = turnBody(view?.items ?? []),
): string {
  if (status === "failed") return splitFailure(content).reason || "This task didn’t finish";
  if (status === "canceled") return "Stopped";
  if (status === "completed") {
    const last = view?.items.findLast(
      (item) => item.type === "assistant_message" && item.text.trim(),
    );
    const said = last?.type === "assistant_message" ? last.text : content;
    return (
      plainLine(visibleConversationContent(said, "assistant").trim().split("\n", 1)[0] ?? "") ||
      "Finished"
    );
  }
  const approval = view?.approvals[0];
  if (approval?.kind === "mcp-elicitation") return plainLine(approval.prompt);
  if (approval) return `Wants to ${lowered(requestWords[approval.kind])}`;
  const question = view?.questions.find(questionWaiting)?.questions[0];
  if (question) return plainLine(question.question);
  const writing = body.segments.at(-1)?.kind === "text";
  return turnPhrase({ progress: body.progress, engine: view, writing }).phrase;
}
