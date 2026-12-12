import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceChannelCategory, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { forgetSpaceResources } from "@/features/spaces/api/space_resource";

const api = vi.hoisted(() => ({
  conversations: vi.fn(),
  placeConversation: vi.fn(),
  updateCategory: vi.fn(),
}));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));

import { canDragChannel, dropCategory, dropChannel, neighbour } from "./channel_drag";
import { useSpaceConversations } from "./use_space_conversations";

const channel = (id: string, patch: Partial<SpaceConversation> = {}) =>
  ({
    id,
    kind: "text",
    title: id,
    category_id: null,
    position: 0,
    created_at: "2026-01-01",
    updated_at: "2026-01-01",
    participants: [],
    ...patch,
  }) as SpaceConversation;
const category = (id: string, position: number) =>
  ({ id, name: id, position, created_at: "2026-01-01" }) as SpaceChannelCategory;

let n = 0;
let spaceId = "";

async function mount() {
  const hook = renderHook(() => useSpaceConversations(spaceId));
  await waitFor(() => expect(hook.result.current.conversations).toHaveLength(3));
  return hook;
}

beforeEach(() => {
  forgetSpaceResources();
  n += 1;
  spaceId = `space-${n}`;
  Object.values(api).forEach((mock) => mock.mockReset());
  ui.notify.mockReset();
  api.conversations.mockResolvedValue({
    conversations: [
      channel("a", { position: 0 }),
      channel("b", { position: 1 }),
      channel("c", { position: 2 }),
    ],
    categories: [category("x", 0), category("y", 1)],
  });
  api.placeConversation.mockResolvedValue(channel("a"));
  api.updateCategory.mockResolvedValue(category("x", 0));
});

afterEach(cleanup);

describe("dragging channels", () => {
  it("moves a channel below another, shows the new order at once and saves it", async () => {
    const hook = await mount();
    const channels = hook.result.current.conversations;
    act(() => dropChannel(spaceId, "x", channels, "a", "c", true));
    const moved = hook.result.current.conversations.find((item) => item.id === "a")!;
    expect(moved.category_id).toBe("x");
    expect(moved.position).toBe(2);
    expect(api.placeConversation).toHaveBeenCalledWith(spaceId, "a", "x", "c");
    await waitFor(() => expect(api.conversations).toHaveBeenCalledTimes(2));
  });

  it("places a channel at the top when dropped before the first", async () => {
    const hook = await mount();
    act(() => dropChannel(spaceId, null, hook.result.current.conversations, "c", "a", false));
    expect(api.placeConversation).toHaveBeenCalledWith(spaceId, "c", null, null);
  });

  it("drops onto a category heading at its end, even with no target", async () => {
    const hook = await mount();
    act(() => dropChannel(spaceId, "y", hook.result.current.conversations.slice(1), "a", "", true));
    expect(api.placeConversation).toHaveBeenCalledWith(spaceId, "a", "y", "c");
  });

  it("moves a person's own direct chat only among their own private channels", async () => {
    const hook = await mount();
    const channels = [
      ...hook.result.current.conversations,
      channel("d1", { audience: "direct", position: 0 }),
      channel("d2", { audience: "direct", position: 1 }),
    ];
    act(() => dropChannel(spaceId, null, channels, "d2", "b", true));
    expect(api.placeConversation).toHaveBeenCalledWith(spaceId, "d2", null, null);
    act(() => dropChannel(spaceId, null, channels, "d1", "d2", true));
    expect(api.placeConversation).toHaveBeenLastCalledWith(spaceId, "d1", null, "d2");
  });

  it("lets anyone drag their own private channels, and only managers the Space's", () => {
    expect(canDragChannel(channel("g"), false)).toBe(false);
    expect(canDragChannel(channel("g"), true)).toBe(true);
    expect(canDragChannel(channel("s", { audience: "single", kind: "agent" }), false)).toBe(true);
  });

  it("does nothing when the channel lands where it already was", async () => {
    const hook = await mount();
    act(() => dropChannel(spaceId, null, hook.result.current.conversations, "b", "a", true));
    expect(api.placeConversation).not.toHaveBeenCalled();
  });

  it("says so when the move couldn't be saved", async () => {
    api.placeConversation.mockRejectedValue(new Error("down"));
    const hook = await mount();
    act(() => dropChannel(spaceId, null, hook.result.current.conversations, "a", "c", true));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "The channel couldn't be moved. Try again.",
        tone: "error",
      }),
    );
  });

  it("reorders categories and saves where the moved one goes", async () => {
    const hook = await mount();
    act(() => dropCategory(spaceId, hook.result.current.categories, "x", "y", true));
    const order = [...hook.result.current.categories].sort((l, r) => l.position - r.position);
    expect(order.map((item) => item.id)).toEqual(["y", "x"]);
    expect(api.updateCategory).toHaveBeenCalledWith(spaceId, "x", { afterId: "y" });
  });

  it("leaves categories alone when nothing moves, and reports a failed move", async () => {
    const hook = await mount();
    act(() => dropCategory(spaceId, hook.result.current.categories, "x", "y", false));
    expect(api.updateCategory).not.toHaveBeenCalled();
    api.updateCategory.mockRejectedValue(new Error("down"));
    act(() => dropCategory(spaceId, hook.result.current.categories, "y", "x", false));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "The category couldn't be moved. Try again.",
        tone: "error",
      }),
    );
  });

  it("finds the item beside another", () => {
    const items = [{ id: "a" }, { id: "b" }];
    expect(neighbour(items, "a", 1)).toEqual({ id: "b" });
    expect(neighbour(items, "a", -1)).toBeUndefined();
    expect(neighbour(items, "z", 1)).toBeUndefined();
  });
});

describe("a Space's channel list", () => {
  it("adds, replaces and removes channels and categories", async () => {
    const hook = await mount();
    act(() => hook.result.current.upsert(channel("d")));
    expect(hook.result.current.conversations[0].id).toBe("d");
    act(() => hook.result.current.upsert(channel("d", { title: "Renamed" })));
    expect(hook.result.current.conversations.find((item) => item.id === "d")?.title).toBe(
      "Renamed",
    );
    act(() => hook.result.current.remove("d"));
    expect(hook.result.current.conversations.map((item) => item.id)).toEqual(["a", "b", "c"]);

    act(() => hook.result.current.upsertCategory(category("z", 3)));
    expect(hook.result.current.categories.map((item) => item.id)).toEqual(["x", "y", "z"]);
    act(() => hook.result.current.upsertCategory({ ...category("z", 3), name: "Zed" }));
    expect(hook.result.current.categories.at(-1)?.name).toBe("Zed");
  });

  it("moves a deleted category's channels out of it", async () => {
    api.conversations.mockResolvedValue({
      conversations: [channel("a", { category_id: "x" }), channel("b"), channel("c")],
      categories: [category("x", 0)],
    });
    const hook = await mount();
    act(() => hook.result.current.removeCategory("x"));
    expect(hook.result.current.categories).toEqual([]);
    expect(hook.result.current.conversations[0].category_id).toBeNull();
  });

  it("reloads when a conversation event names this Space, and not for another", async () => {
    await mount();
    window.dispatchEvent(
      new CustomEvent("misty:space-conversation-event", { detail: { space_id: "other" } }),
    );
    expect(api.conversations).toHaveBeenCalledTimes(1);
    window.dispatchEvent(
      new CustomEvent("misty:space-conversation-event", { detail: { space_id: spaceId } }),
    );
    await waitFor(() => expect(api.conversations).toHaveBeenCalledTimes(2));
  });

  it("says the chats couldn't load and tries again", async () => {
    api.conversations.mockRejectedValueOnce(new Error("down"));
    const hook = renderHook(() => useSpaceConversations(spaceId));
    await waitFor(() => expect(hook.result.current.error).toBe("Chats could not be loaded."));
    expect(hook.result.current.conversations).toEqual([]);
    act(() => hook.result.current.retry());
    await waitFor(() => expect(hook.result.current.conversations).toHaveLength(3));
    expect(hook.result.current.error).toBe("");
    await act(() => hook.result.current.reload());
    expect(api.conversations).toHaveBeenCalledTimes(3);
  });
});
