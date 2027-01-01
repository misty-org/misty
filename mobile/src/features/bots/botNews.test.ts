import type { BotConversation } from "@misty/agent-kit/bots/botConversations";
import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import type { WaitingItem } from "@misty/agent-kit/bots/waiting";
import { expect, it } from "vitest";
import { askedOf, botNews } from "./botNews";

const talk = (id: string, change: Partial<BotConversation> = {}) => ({ id, unread: true, archived_at: null, ...change }) as BotConversation;
const asks = (id: string, session_id: string) => ({ id, session_id }) as BotApprovalQuestion;
const waits = (id: string, conversation_id: string, question: BotApprovalQuestion | null = null) => ({ id, conversation_id, question }) as WaitingItem;

it("counts what waits and what is new, each conversation once", () => {
  expect(botNews([talk("a"), talk("b"), talk("c", { unread: false })], [waits("1", "a"), waits("2", "")])).toBe(3);
});

it("leaves out conversations that were put away", () => {
  expect(botNews([talk("a", { archived_at: "2026-12-26T00:00:00Z" })], [])).toBe(0);
});

it("takes a question once, also when it is in both lists", () => {
  const [first, second] = [asks("q1", "a"), asks("q2", "b")];
  expect(askedOf([waits("1", "a", first)], [first, second]).map(({ id }) => id)).toEqual(["q1", "q2"]);
  expect(botNews([talk("a"), talk("b")], [waits("1", "a", first)], [first, second])).toBe(2);
});
