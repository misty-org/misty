import { expect, it } from "vitest";
import { conversationOf } from "./computer_words";

const known = [{ id: "sess_1", title: "Fix the login" }, { id: "sess_2", title: "Plan the trip" }];

it("finds the conversation of a run, wherever it was started", () => {
  expect(conversationOf("sess_2", known)?.title).toBe("Plan the trip");
  expect(conversationOf("claude\nacct-1\nsess_1\nrun-7", known)?.title).toBe("Fix the login");
});

it("finds none for a run without a conversation", () => {
  expect(conversationOf("run-7\nrun-7", known)).toBeUndefined();
  expect(conversationOf("claude\nacct-1\nsess_9\nrun-7", known)).toBeUndefined();
});
