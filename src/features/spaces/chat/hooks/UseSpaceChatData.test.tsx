import { cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  SpaceConversation,
  SpaceMember,
  SpaceMessage,
} from "@/features/spaces/api/dto/entities";
const blocks = vi.hoisted(() => ({ ids: new Set<string>() as ReadonlySet<string> }));
vi.mock("@/features/spaces/members/blocks", async (original) => ({
  ...(await original<object>()),
  useBlockedIds: () => blocks.ids,
}));

import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useSpaceChatScope, useSpaceChatStore } from "./use_space_chat_data";

const members = [
  { user_id: "me", name: "Me" },
  { user_id: "ana", name: "Ana" },
  { user_id: "bo", name: "Bo" },
] as SpaceMember[];
const spaceMessages = [{ id: "m1", sender_user_id: "ana" }] as SpaceMessage[];
const conversationMessages = [
  { id: "c1", sender_user_id: "ana" },
  { id: "c2", sender_user_id: "bo" },
] as SpaceMessage[];

function conversation(id: string, kind: string, people: string[]): SpaceConversation {
  return {
    id,
    kind,
    participants: [
      ...people.map((user_id) => ({ kind: "person", user_id, name: user_id })),
      { kind: "agent", agent_id: "a", name: "Scout" },
    ],
  } as unknown as SpaceConversation;
}

beforeEach(() => {
  useSpacesStore.setState({
    membersBySpace: { s: members },
    messagesBySpace: { s: spaceMessages },
    nodesBySpace: {
      s: [
        { id: "n1", kind: "link" },
        { id: "n2", kind: "note" },
      ],
    },
  } as never);
});

afterEach(() => {
  cleanup();
  blocks.ids = new Set();
});

function scope(conversationId: string, conversations: SpaceConversation[], spaceId = "s") {
  return renderHook(() => {
    const store = useSpaceChatStore();
    return useSpaceChatScope({
      spaceId,
      conversationId,
      currentUserId: "me",
      conversations,
      conversationMessages,
      store,
    });
  }).result.current;
}

describe("a chat's scope", () => {
  it("shows the Space's chat with everyone in it and only its links", () => {
    const result = scope("", []);
    expect(result.messages).toBe(spaceMessages);
    expect(result.members).toEqual(members);
    expect(result.nodes.map((node) => node.id)).toEqual(["n1"]);
  });

  it("narrows a conversation to its people", () => {
    const result = scope("ch", [conversation("ch", "text", ["me", "ana"])]);
    expect(result.messages).toBe(conversationMessages);
    expect(result.members.map((member) => member.user_id)).toEqual(["me", "ana"]);
  });

  it("leaves out what a blocked person said", () => {
    blocks.ids = new Set(["bo"]);
    const result = scope("ch", [conversation("ch", "text", ["me", "ana", "bo"])]);
    expect(result.messages.map((message) => message.id)).toEqual(["c1"]);
    expect(scope("", []).messages).toEqual(spaceMessages);
  });

  it("is empty for a Space it knows nothing of", () => {
    const result = scope("", [], "unknown");
    expect(result.members).toEqual([]);
    expect(result.messages).toEqual([]);
    expect(result.nodes).toEqual([]);
  });
});
