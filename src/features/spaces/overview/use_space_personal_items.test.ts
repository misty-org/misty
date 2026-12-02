import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const items = vi.hoisted(() => ({ list: vi.fn(), update: vi.fn() }));
const events = vi.hoisted(() => ({
  listeners: [] as ((event: { topic: string }) => void)[],
  unsubscribe: vi.fn(),
}));
const auth = vi.hoisted(() => ({ user: { id: "me" } as { id: string } | null }));

vi.mock("@/features/spaces/api/personal_items", () => ({ spacePersonalItemsAPI: items }));
vi.mock("@/api/account_events", () => ({
  subscribeAccountEvents: (_id: string, listener: (event: { topic: string }) => void) => {
    events.listeners.push(listener);
    return events.unsubscribe;
  },
}));
vi.mock("@/features/account", () => ({ useAuth: () => auth }));

import { useSpacePersonalItems } from "./use_space_personal_items";

const opened = (key: string) => ({ item_key: key, favorite: false, opened_at: "2026-11-30" });

let spaces = 0;
let spaceId = "";

beforeEach(() => {
  spaces += 1;
  spaceId = `space-${spaces}`;
  items.list.mockReset();
  items.update.mockReset();
  events.listeners.length = 0;
  events.unsubscribe.mockReset();
  auth.user = { id: "me" };
});

afterEach(cleanup);

describe("a Space's recent items", () => {
  it("reads the items once ready", async () => {
    items.list.mockResolvedValue({ items: [opened("a")] });
    const { result } = renderHook(() => useSpacePersonalItems(spaceId));
    expect(result.current.ready).toBe(false);
    await waitFor(() => expect(result.current.ready).toBe(true));
    expect(result.current.items).toEqual([opened("a")]);
    expect(items.list).toHaveBeenCalledWith(spaceId);
  });

  it("reads nothing while signed out", () => {
    auth.user = null;
    const { result } = renderHook(() => useSpacePersonalItems(spaceId));
    expect(items.list).not.toHaveBeenCalled();
    expect(result.current.items).toEqual([]);
  });

  it("says when the items couldn't load, and tries again", async () => {
    items.list.mockRejectedValueOnce(new Error("down")).mockResolvedValue({ items: [opened("b")] });
    const { result } = renderHook(() => useSpacePersonalItems(spaceId));
    await waitFor(() => expect(result.current.error).toBe("Recent items couldn’t load."));
    act(() => result.current.retry());
    await waitFor(() => expect(result.current.items).toEqual([opened("b")]));
    expect(result.current.error).toBe("");
  });

  it("reads again when the account says the items changed", async () => {
    items.list.mockResolvedValueOnce({ items: [] }).mockResolvedValue({ items: [opened("c")] });
    const { result } = renderHook(() => useSpacePersonalItems(spaceId));
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => events.listeners.forEach((listener) => listener({ topic: "space-personal-items" })));
    await waitFor(() => expect(result.current.items).toEqual([opened("c")]));
    act(() => events.listeners.forEach((listener) => listener({ topic: "other" })));
    expect(items.list).toHaveBeenCalledTimes(2);
  });

  it("shows an opened item at once and keeps it after the next read", async () => {
    items.list.mockResolvedValue({ items: [opened("a")] });
    items.update.mockResolvedValue(opened("d"));
    const { result } = renderHook(() => useSpacePersonalItems(spaceId));
    await waitFor(() => expect(result.current.ready).toBe(true));
    items.list.mockResolvedValue({ items: [opened("a"), opened("d")] });
    await act(async () => {
      await result.current.update("d", { opened: true });
    });
    expect(items.update).toHaveBeenCalledWith(spaceId, "d", { opened: true });
    await waitFor(() =>
      expect(result.current.items.map((item) => item.item_key)).toEqual(["a", "d"]),
    );
  });

  it("ignores changes in other Spaces", async () => {
    items.list.mockResolvedValue({ items: [] });
    const { result } = renderHook(() => useSpacePersonalItems(spaceId));
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      window.dispatchEvent(
        new CustomEvent("misty:space-personal-items", {
          detail: { spaceId: "elsewhere", item: opened("x") },
        }),
      );
    });
    expect(result.current.items).toEqual([]);
    expect(items.list).toHaveBeenCalledTimes(1);
  });

  it("reads again when the window gets focus", async () => {
    items.list.mockResolvedValue({ items: [] });
    const { result } = renderHook(() => useSpacePersonalItems(spaceId));
    await waitFor(() => expect(result.current.ready).toBe(true));
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(items.list).toHaveBeenCalledTimes(2);
  });

  it("says why a change wasn't saved and passes the failure on", async () => {
    items.list.mockResolvedValue({ items: [] });
    items.update.mockRejectedValue(new Error("Not allowed"));
    const { result } = renderHook(() => useSpacePersonalItems(spaceId));
    await waitFor(() => expect(result.current.ready).toBe(true));
    await act(async () => {
      await expect(result.current.update("a", { opened: true })).rejects.toThrow("Not allowed");
    });
    expect(result.current.error).toBe("Not allowed");
  });

  it("stops listening when it goes", async () => {
    items.list.mockResolvedValue({ items: [] });
    const { unmount } = renderHook(() => useSpacePersonalItems(spaceId));
    unmount();
    expect(events.unsubscribe).toHaveBeenCalled();
  });
});
