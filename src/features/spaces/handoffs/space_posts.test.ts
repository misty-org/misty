import { describe, expect, it } from "vitest";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import {
  handoffBody,
  handoffIsFor,
  incomingHandoffs,
  pendingHandoffs,
  readSpacePost,
} from "./space_posts";

const now = Date.parse("2026-11-11T12:00:00Z");
let next = 0;

function message(text: string, over: Partial<SpaceMessage> = {}): SpaceMessage {
  next += 1;
  return {
    seq: next,
    id: `m${next}`,
    space_id: "s1",
    sender_user_id: "ana",
    sender_name: "Ana",
    sender_kind: "person",
    content: [{ type: "text", text }],
    artifacts: [],
    created_at: new Date(now - 60_000).toISOString(),
    ...over,
  };
}

describe("readSpacePost", () => {
  it("reads what handoffBody writes, and a claim", () => {
    expect(readSpacePost(message(handoffBody("  Check the login page\nand report  ")))).toEqual({
      kind: "handoff",
      text: "Check the login page\nand report",
    });
    expect(readSpacePost(message("Working on: the  login\npage"))).toEqual({
      kind: "claim",
      text: "the login page",
    });
  });

  it("ignores case and leading space, and wants words after the mark", () => {
    expect(readSpacePost(message("  handoff: do this"))?.kind).toBe("handoff");
    expect(readSpacePost(message("WORKING ON: tests"))?.kind).toBe("claim");
    expect(readSpacePost(message("Handoff:"))).toBeUndefined();
    expect(readSpacePost(message("About the handoff: fine"))).toBeUndefined();
  });

  it("never reads an agent's or the system's message as either", () => {
    expect(readSpacePost(message("Handoff: do this", { sender_kind: "agent" }))).toBeUndefined();
    expect(readSpacePost(message("Handoff: do this", { sender_kind: "system" }))).toBeUndefined();
    expect(
      readSpacePost(message("Working on: x", { origin: { kind: "misty_assistant" } })),
    ).toBeUndefined();
  });
});

describe("handoffs", () => {
  it("is for me in a direct message from someone else", () => {
    const sent = message("Handoff: review this");
    expect(handoffIsFor(sent, "ben", true)).toBe(true);
    expect(handoffIsFor(sent, "ana", true)).toBe(false);
    expect(handoffIsFor(sent, "ben", false)).toBe(false);
    expect(handoffIsFor(sent, "", true)).toBe(false);
    expect(
      handoffIsFor(message("Handoff: x", { local_delivery_state: "sending" }), "ben", true),
    ).toBe(false);
  });

  it("is for me outside a direct message only when it mentions me", () => {
    const mentioned = message("", {
      content: [
        { type: "text", text: "Handoff: " },
        { type: "mention", user_id: "ben", label: "Ben" },
        { type: "text", text: " review this" },
      ],
    });
    expect(handoffIsFor(mentioned, "ben", false)).toBe(true);
    expect(handoffIsFor(mentioned, "cal", false)).toBe(false);
    expect(incomingHandoffs([mentioned], "ben", false)[0]).toMatchObject({
      fromUserId: "ana",
      fromName: "Ana",
      text: "@Ben review this",
      conversationId: "",
    });
  });

  it("keeps what is not handled, once each, newest first", () => {
    const older = message("Handoff: one", { created_at: "2026-11-10T08:00:00Z" });
    const newer = message("Handoff: two", { created_at: "2026-11-11T08:00:00Z" });
    const done = message("Handoff: three");
    const all = incomingHandoffs([older, message("hello"), newer, done, newer], "ben", true);
    expect(pendingHandoffs(all, [done.id]).map((handoff) => handoff.text)).toEqual(["two", "one"]);
  });
});
