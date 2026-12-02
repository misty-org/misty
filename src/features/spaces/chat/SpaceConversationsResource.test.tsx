import type * as SpacesAPIModule from "@/features/spaces/api/api";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { forgetSpaceResources } from "@/features/spaces/api/space_resource";
import {
  applySpaceChatReadMarker,
  markSpaceChatReadLocally,
  reloadSpaceConversations,
  spaceChatReadSaved,
  updateSpaceChannelCategories,
  updateSpaceConversations,
  useSpaceChannelCategoryList,
  useSpaceConversationList,
  useSpaceEveryoneUnread,
} from "./space_conversations_resource";

const api = vi.hoisted(() => ({ conversations: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (importOriginal) => ({
  ...(await importOriginal<typeof SpacesAPIModule>()),
  spacesAPI: api,
}));

const channel = (id: string, unread = 0) => ({ id, unread_count: unread }) as SpaceConversation;

let space = 0;
let spaceId = "";

beforeEach(() => {
  forgetSpaceResources();
  space += 1;
  spaceId = `space-${space}`;
  api.conversations.mockReset();
  api.conversations.mockResolvedValue({
    conversations: [channel("c1", 3), channel("c2")],
    categories: [{ id: "cat", name: "Text" }],
    everyone_unread_count: 4,
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("a Space's conversations", () => {
  it("loads the conversations, their categories and the Space chat's unread count", async () => {
    const list = renderHook(() => useSpaceConversationList(spaceId));
    await waitFor(() => expect(list.result.current.data).toHaveLength(2));
    const unread = renderHook(() => useSpaceEveryoneUnread(spaceId));
    expect(unread.result.current).toBe(4);
    const categories = renderHook(() => useSpaceChannelCategoryList(spaceId));
    await waitFor(() =>
      expect(categories.result.current.data).toEqual([{ id: "cat", name: "Text" }]),
    );
    act(() =>
      updateSpaceChannelCategories(spaceId, (current) => [...current, { id: "n" } as never]),
    );
    expect(categories.result.current.data).toHaveLength(2);
  });

  it("asks for nothing without a Space", () => {
    renderHook(() => useSpaceConversationList(""));
    expect(api.conversations).not.toHaveBeenCalled();
  });

  it("clears a conversation's unread count when it is read here", async () => {
    const list = renderHook(() => useSpaceConversationList(spaceId));
    await waitFor(() => expect(list.result.current.data).toHaveLength(2));
    const unread = renderHook(() => useSpaceEveryoneUnread(spaceId));
    act(() => markSpaceChatReadLocally(spaceId, "c1"));
    expect(list.result.current.data?.[0].unread_count).toBe(0);
    const before = list.result.current.data;
    act(() => markSpaceChatReadLocally(spaceId, "c2"));
    expect(list.result.current.data).toBe(before);
    act(() => markSpaceChatReadLocally(spaceId, ""));
    expect(unread.result.current).toBe(0);
  });

  it("only changes a list it already has", () => {
    updateSpaceConversations(spaceId, () => [channel("x")]);
    const list = renderHook(() => useSpaceConversationList(spaceId));
    expect(list.result.current.data).toBeUndefined();
  });

  it("reloads once after another device's read marker settles", async () => {
    vi.useFakeTimers();
    await reloadSpaceConversations(spaceId);
    api.conversations.mockClear();
    applySpaceChatReadMarker(spaceId, "c1", false);
    applySpaceChatReadMarker(spaceId, "c1", false);
    await vi.advanceTimersByTimeAsync(1_100);
    expect(api.conversations).toHaveBeenCalledTimes(1);
    applySpaceChatReadMarker(spaceId, "", true);
    expect(api.conversations).toHaveBeenCalledTimes(1);
  });

  it("follows a saved read with any reload already waiting", async () => {
    let release: () => void = () => {};
    api.conversations.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          release = () => resolve({ conversations: [channel("c1", 1)] });
        }),
    );
    vi.useFakeTimers();
    applySpaceChatReadMarker(spaceId, "c1", false);
    await vi.advanceTimersByTimeAsync(1_100);
    expect(api.conversations).toHaveBeenCalledTimes(1);
    spaceChatReadSaved(spaceId, "c1");
    release();
    await vi.runAllTimersAsync();
    expect(api.conversations).toHaveBeenCalledTimes(2);
    spaceChatReadSaved(spaceId, "c1");
    await vi.runAllTimersAsync();
    expect(api.conversations).toHaveBeenCalledTimes(2);
  });
});
