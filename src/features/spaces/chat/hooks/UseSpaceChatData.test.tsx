import { cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type {
  SpaceConversation,
  SpaceMember,
  SpaceMessage,
} from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useSpaceChatScope, useSpaceChatStore } from "./use_space_chat_data";

const members = [
  { user_id: "me", name: "Me" },
  { user_id: "ana", name: "Ana" },
  { user_id: "bo", name: "Bo" },
] as SpaceMember[];
const spaceMessages = [{ id: "m1" }] as SpaceMessage[];
const conversationMessages = [{ id: "c1" }] as SpaceMessage[];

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

afterEach(cleanup);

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
    expect(result.directRecipient).toBeUndefined();
  });

  it("narrows a conversation to its people and names the other in a direct message", () => {
    const result = scope("dm", [conversation("dm", "dm", ["me", "ana"])]);
    expect(result.messages).toBe(conversationMessages);
    expect(result.members.map((member) => member.user_id)).toEqual(["me", "ana"]);
    expect(result.directRecipient).toEqual({ userId: "ana", name: "ana" });
  });

  it("has no single recipient in a group or a channel", () => {
    expect(
      scope("g", [conversation("g", "dm", ["me", "ana", "bo"])]).directRecipient,
    ).toBeUndefined();
    expect(
      scope("ch", [conversation("ch", "channel", ["me", "ana"])]).directRecipient,
    ).toBeUndefined();
  });

  it("is empty for a Space it knows nothing of", () => {
    const result = scope("", [], "unknown");
    expect(result.members).toEqual([]);
    expect(result.messages).toEqual([]);
    expect(result.nodes).toEqual([]);
  });
});
