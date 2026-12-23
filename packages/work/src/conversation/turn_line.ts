import { plainLine } from "../progress/step_view";
import { turnPhrase } from "../progress/turn_model";
import { requestWords, turnBody } from "../turns/turn_body";
import { questionWaiting, type TurnView } from "../turns/turn_view";
import { visibleConversationContent } from "./conversation_turns";
import { splitFailure } from "./failure_summary";
import type { TurnStatus } from "./saved_turns";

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
