import { cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceConversation } from "@/features/spaces/api/dto/conversation_types";

const api = vi.hoisted(() => ({ deleteOrClearConversation: vi.fn() }));
const list = vi.hoisted(() => ({
  value: {
    data: undefined as SpaceConversation[] | undefined,
    loading: false,
    error: "",
    reload: vi.fn(),
  },
}));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/features/spaces/chat/space_conversations_resource", () => ({
  useSpaceConversationList: () => list.value,
}));

import { useSpaceGallery } from "./use_space_gallery";

const chat = (id: string, creator: string) =>
  ({
    id,
    title: id,
    kind: "group",
    created_by_user_id: creator,
    participants: [],
    updated_at: "2026-11-30T00:00:00Z",
  }) as unknown as SpaceConversation;

beforeEach(() => {
  api.deleteOrClearConversation.mockReset();
  list.value = { data: undefined, loading: false, error: "", reload: vi.fn() };
});

afterEach(cleanup);

describe("a Space's gallery of chats", () => {
  it("lets people delete only the chats they made", async () => {
    list.value.data = [chat("mine", "me"), chat("theirs", "ana")];
    const { result } = renderHook(() => useSpaceGallery("sp", "me"));
    const [mine, theirs] = result.current.items;
    expect(mine?.removeLabel).toBe("Delete");
    expect(theirs?.remove).toBeUndefined();
    await mine!.remove!();
    expect(api.deleteOrClearConversation).toHaveBeenCalledWith("sp", "mine");
  });

  it("lets the Space's owner delete any chat", () => {
    list.value.data = [chat("theirs", "ana")];
    const { result } = renderHook(() => useSpaceGallery("sp", "me", true));
    expect(result.current.items[0]?.removeLabel).toBe("Delete");
  });

  it("says chats failed and are unavailable until they load, and reloads", () => {
    list.value.error = "down";
    const { result } = renderHook(() => useSpaceGallery("sp", "me"));
    expect(result.current.failed).toEqual(["chats"]);
    expect(result.current.unavailable).toBe(true);
    result.current.reload();
    expect(list.value.reload).toHaveBeenCalled();
  });
});
