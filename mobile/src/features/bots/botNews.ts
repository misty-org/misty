import { hasNews, type BotConversation } from "@misty/agent-kit/bots/botConversations";
import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import type { WaitingItem } from "@misty/agent-kit/bots/waiting";

/** What Bots and agents ask, each once: what the list of waiting things holds, and any other question that was read. */
export function askedOf(waiting: readonly WaitingItem[], questions: readonly BotApprovalQuestion[]): BotApprovalQuestion[] {
  const listed = waiting.flatMap(({ question }) => (question ? [question] : []));
  return [...listed, ...questions.filter(({ id }) => !listed.some((question) => question.id === id))];
}

/** How many things about the Bots are worth a look: what waits, and chats with something new. One that is both counts once. */
export function botNews(conversations: readonly BotConversation[], waiting: readonly WaitingItem[], questions: readonly BotApprovalQuestion[] = []): number {
  const done = waiting.filter((item) => !item.question);
  const asked = askedOf(waiting, questions);
  const listed = new Set([...waiting.map((item) => item.conversation_id), ...asked.map((question) => question.session_id)]);
  return done.length + asked.length + conversations.filter((item) => hasNews(item) && !listed.has(item.id)).length;
}
