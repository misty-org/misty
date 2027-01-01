import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import type { WaitingItem } from "@misty/agent-kit/bots/waiting";

/** What Bots and agents ask, each once: what the list of waiting things holds, and any other question that was read. */
export function askedOf(waiting: readonly WaitingItem[], questions: readonly BotApprovalQuestion[]): BotApprovalQuestion[] {
  const listed = waiting.flatMap(({ question }) => (question ? [question] : []));
  return [...listed, ...questions.filter(({ id }) => !listed.some((question) => question.id === id))];
}
