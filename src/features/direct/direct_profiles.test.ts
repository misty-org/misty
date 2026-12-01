import { renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const realtime = vi.hoisted(() => ({
  handlers: new Map<string, (message: Record<string, unknown>) => void>(),
}));
vi.mock("@/features/spaces", async (original) => ({
  ...(await original<object>()),
  onRealtimeMessage: (type: string, handler: (message: Record<string, unknown>) => void) => {
    realtime.handlers.set(type, handler);
    return () => realtime.handlers.delete(type);
  },
}));
vi.mock("./api", async (original) => ({
  ...(await original<object>()),
  directApi: {
    dms: vi.fn(async () => []),
    friends: vi.fn(),
    mutualFriends: vi.fn(),
    sharedSpaces: vi.fn(),
  },
}));

import { useUserStore } from "@/features/account";
import { peekSpaceResource, setSpaceResource, useSpacesStore } from "@/features/spaces";
import { directApi, type FriendsList, type Person, type SharedSpace } from "./api";
import {
  reloadDms,
  reloadFriends,
  updateDms,
  useDmListUpdates,
  useDms,
  useFriends,
  useMutualFriends,
  useProfileUpdates,
  useSharedSpaces,
} from "./direct_data";

const api = vi.mocked(directApi);

const person = (user_id: string, username: string): Person => ({
  user_id,
  username,
  avatar_version: 1,
  since: "2026-11-01T00:00:00Z",
});

const ana = person("ana", "Ana");
const ben = person("ben", "Ben");

const profile = (detail: Record<string, unknown>) =>
  realtime.handlers.get("profile")?.({ profile: detail });

beforeEach(() => {
  api.mutualFriends.mockResolvedValue([ana]);
  api.sharedSpaces.mockResolvedValue([{ id: "sp_1", name: "Studio", avatar_version: 1 }]);
  api.friends.mockResolvedValue({ friends: [ana], incoming: [], outgoing: [], blocked: [] });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("loading people", () => {
  it("loads friends, conversations, mutual friends and shared Spaces", async () => {
    const friends = renderHook(() => useFriends());
    const dms = renderHook(() => useDms());
    const mutual = renderHook(() => useMutualFriends("ben"));
    const shared = renderHook(() => useSharedSpaces("ben"));
    await waitFor(() => expect(friends.result.current.data?.friends).toEqual([ana]));
    await waitFor(() => expect(dms.result.current.data).toEqual([]));
    await waitFor(() => expect(mutual.result.current.data).toEqual([ana]));
    await waitFor(() => expect(shared.result.current.data?.[0]?.name).toBe("Studio"));
    expect(api.mutualFriends).toHaveBeenCalledWith("ben");
    api.friends.mockResolvedValue({ friends: [ana, ben], incoming: [], outgoing: [], blocked: [] });
    await reloadFriends();
    expect(peekSpaceResource<FriendsList>("/friends")?.friends).toHaveLength(2);
    await reloadDms();
    expect(api.dms).toHaveBeenCalled();
  });
});

describe("profile changes pushed over realtime", () => {
  it("updates someone's picture everywhere they show, including me", async () => {
    const mutual = renderHook(() => useMutualFriends("ben"));
    await waitFor(() => expect(mutual.result.current.data).toEqual([ana]));
    useSpacesStore.setState({
      membersBySpace: { sp_1: [{ user_id: "ana", name: "Ana" }], sp_2: [] } as never,
    });
    useUserStore.setState({ me: { id: "ana", username: "Ana" } as never });
    const { unmount } = renderHook(() => useProfileUpdates("me"));
    profile({ user_id: "ana", avatar_version: 7 });
    expect(peekSpaceResource<Person[]>("/people/ben/mutual-friends")?.[0]?.avatar_version).toBe(7);
    const members = useSpacesStore.getState().membersBySpace.sp_1 as unknown as Person[];
    expect(members[0]?.avatar_version).toBe(7);
    expect((useUserStore.getState().me as { avatar_version?: number }).avatar_version).toBe(7);
    unmount();
    expect(realtime.handlers.has("profile")).toBe(false);
  });

  it("ignores a profile with nothing to change or no one named", () => {
    const { unmount } = renderHook(() => useProfileUpdates("me"));
    const before = useSpacesStore.getState().membersBySpace;
    profile({ user_id: "ana" });
    profile({ avatar_version: 3 });
    realtime.handlers.get("profile")?.({});
    expect(useSpacesStore.getState().membersBySpace).toBe(before);
    unmount();
  });

  it("does nothing while signed out", () => {
    realtime.handlers.clear();
    renderHook(() => useProfileUpdates(undefined));
    expect(realtime.handlers.size).toBe(0);
  });

  it("updates a Space's picture in shared Spaces lists", async () => {
    const shared = renderHook(() => useSharedSpaces("ben"));
    await waitFor(() => expect(shared.result.current.data).toHaveLength(1));
    const { unmount } = renderHook(() => useProfileUpdates("me"));
    window.dispatchEvent(
      new CustomEvent("misty:space-profile", { detail: { spaceId: "sp_1", avatar_version: 4 } }),
    );
    window.dispatchEvent(new CustomEvent("misty:space-profile", { detail: { spaceId: "sp_1" } }));
    window.dispatchEvent(new CustomEvent("misty:avatar-decoration", { detail: {} }));
    expect(peekSpaceResource<SharedSpace[]>("/people/ben/shared-spaces")?.[0]?.avatar_version).toBe(
      4,
    );
    unmount();
    setSpaceResource<SharedSpace[]>("/people/ben/shared-spaces", []);
  });
});

describe("reading a conversation partway", () => {
  it("reloads the list soon after when not caught up, but not for a channel's thread", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    updateDms(() => [
      {
        id: "dm_1",
        kind: "direct",
        members: [ana],
        unread_count: 2,
        read_only: false,
        created_at: "",
        updated_at: "",
      },
    ]);
    api.dms.mockClear();
    const { unmount } = renderHook(() => useDmListUpdates());
    window.dispatchEvent(
      new CustomEvent("misty:space-read-event", {
        detail: { spaceId: "dm_1", conversationId: "c" },
      }),
    );
    window.dispatchEvent(
      new CustomEvent("misty:space-read-event", { detail: { spaceId: "dm_1" } }),
    );
    await vi.advanceTimersByTimeAsync(300);
    expect(api.dms).toHaveBeenCalledTimes(1);
    unmount();
  });
});
