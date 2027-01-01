import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import type { WaitingItem } from "@misty/agent-kit/bots/waiting";
import { expect, it } from "vitest";
import { askedOf } from "./botNews";

const asks = (id: string, session_id: string) => ({ id, session_id }) as BotApprovalQuestion;
const waits = (id: string, conversation_id: string, question: BotApprovalQuestion) => ({ id, conversation_id, question }) as WaitingItem;

it("takes a question once, also when it is in both lists", () => {
  const [first, second] = [asks("q1", "a"), asks("q2", "b")];
  expect(askedOf([waits("1", "a", first)], [first, second]).map(({ id }) => id)).toEqual(["q1", "q2"]);
});
