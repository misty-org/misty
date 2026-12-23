import { describe, expect, it } from "vitest";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { directClosedLine } from "./DirectChat";

const direct = (patch: Partial<SpaceConversation> = {}) =>
  ({
    id: "d",
    kind: "text",
    audience: "direct",
    title: "ana",
    participants: [],
    created_at: "",
    updated_at: "",
    ...patch,
  }) as SpaceConversation;

describe("a direct chat that can't be written to", () => {
  it("says the other person left the Space", () => {
    expect(directClosedLine(direct({ left_at: "2026-01-01", left_name: "ana" }), "Ana")).toBe(
      "ana left the Space",
    );
  });

  it("says nothing more than that it's closed when either has blocked the other", () => {
    expect(directClosedLine(direct(), "Ana")).toBe("You can't send messages here");
  });
});
