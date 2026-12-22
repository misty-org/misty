import { describe, expect, it } from "vitest";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import { conversationTurns } from "./conversation_turns";

function message(overrides: Partial<GlobalAiMessage>): GlobalAiMessage {
  return {
    id: "m1",
    role: "assistant",
    mode: "ask",
    content: "",
    createdAt: "2026-12-17T00:00:00.000Z",
    state: "completed",
    ...overrides,
  };
}

describe("conversationTurns", () => {
  it("keeps empty canceled and failed assistant messages so run outcomes render", () => {
    const turns = conversationTurns([
      message({ id: "u1", role: "user", content: "hello" }),
      message({ id: "a1", role: "assistant", content: "", state: "canceled" }),
      message({ id: "u2", role: "user", content: "again" }),
      message({ id: "a2", role: "assistant", content: "", state: "failed" }),
    ]);

    expect(turns).toHaveLength(2);
    expect(turns[0].answer?.id).toBe("a1");
    expect(turns[0].answer?.state).toBe("canceled");
    expect(turns[1].answer?.id).toBe("a2");
    expect(turns[1].answer?.state).toBe("failed");
  });

  it("still drops empty completed assistant messages", () => {
    const turns = conversationTurns([
      message({ id: "u1", role: "user", content: "hello" }),
      message({ id: "a1", role: "assistant", content: "   ", state: "completed" }),
    ]);

    expect(turns).toHaveLength(1);
    expect(turns[0].answer).toBeUndefined();
  });
});
