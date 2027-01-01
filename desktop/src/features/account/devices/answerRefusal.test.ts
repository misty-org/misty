import { Refused } from "@misty/agent-kit/host/refused";
import { expect, it } from "vitest";
import { answerRefusal } from "./answerRefusal";

it.each([
  ["not_found", "The engine session is no longer active.", "That agent isn’t running anymore."],
  [
    "failed",
    "not allowed: that isn't an answer: unknown variant `allow`",
    "Studio couldn’t use that answer. Open the conversation there to see what the agent asks.",
  ],
  [
    "remote_control_off",
    "Remote control is off on this device.",
    "Remote control is off on Studio. Turn it on in its Settings.",
  ],
  ["internal_error", "internal_error", "Studio didn’t take the answer. Try again."],
  ["no_answer", "That device did not answer in time.", "That device did not answer in time."],
])("says %s in a plain sentence", (code, said, words) => {
  expect(answerRefusal("Studio", new Refused(said, code))).toBe(words);
});
