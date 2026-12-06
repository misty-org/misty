import { describe, expect, it } from "vitest";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import { latestReply, liveStep } from "./run_status";

const reply = (fields: Partial<GlobalAiMessage>): GlobalAiMessage => ({
  id: "a",
  role: "assistant",
  mode: "ask",
  content: "",
  createdAt: "2026-11-11T00:00:00Z",
  ...fields,
});

describe("run status", () => {
  it("names the running step of a live reply", () => {
    const message = reply({
      state: "streaming",
      progress: [
        { type: "tool", id: "1", name: "web_search", state: "completed" },
        { type: "tool", id: "2", name: "Read", state: "running", path: "src/a.ts" },
      ],
    });
    expect(liveStep(latestReply([message]))).toBe("Reading src/a.ts");
    expect(liveStep(reply({ state: "completed" }))).toBeUndefined();
  });
});
