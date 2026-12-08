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

const toBen = (text: string, over: Partial<SpaceMessage> = {}) =>
  message("", {
    content: [
      { type: "text", text },
      { type: "mention", user_id: "ben", label: "Ben" },
    ],
    ...over,
  });

describe("handoffs", () => {
  it("is for me only when it mentions me", () => {
    const mentioned = message("", {
      content: [
        { type: "text", text: "Handoff: " },
        { type: "mention", user_id: "ben", label: "Ben" },
        { type: "text", text: " review this" },
      ],
    });
    expect(handoffIsFor(mentioned, "ben")).toBe(true);
    expect(handoffIsFor(mentioned, "cal")).toBe(false);
    expect(handoffIsFor(message("Handoff: review this"), "ben")).toBe(false);
    expect(handoffIsFor(mentioned, "")).toBe(false);
    expect(handoffIsFor(toBen("Handoff: x", { local_delivery_state: "sending" }), "ben")).toBe(
      false,
    );
    expect(incomingHandoffs([mentioned], "ben")[0]).toMatchObject({
      fromUserId: "ana",
      fromName: "Ana",
      text: "review this",
      conversationId: "",
    });
  });

  it("keeps what is not handled, once each, newest first", () => {
    const older = toBen("Handoff: one\n", { created_at: "2026-11-10T08:00:00Z" });
    const newer = toBen("Handoff: two\n", { created_at: "2026-11-11T08:00:00Z" });
    const done = toBen("Handoff: three\n");
    const all = incomingHandoffs([older, message("hello"), newer, done, newer], "ben");
    expect(pendingHandoffs(all, [done.id]).map((handoff) => handoff.text)).toEqual(["two", "one"]);
  });
});
