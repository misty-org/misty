import { describe, expect, it } from "vitest";
import { sideThreadKey } from "./side_thread";

describe("side threads", () => {
  it("keys a side thread by what it shows", () => {
    expect(sideThreadKey(null)).toBe("");
    expect(
      sideThreadKey({ kind: "helper", conversationId: "c", messageId: "m", helperId: "h" }),
    ).toBe("helper:m:h");
    expect(sideThreadKey({ kind: "thread", conversationId: "c", threadId: "t" })).toBe("thread:t");
  });
});
