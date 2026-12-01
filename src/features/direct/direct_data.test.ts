import { renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./api", async (original) => ({
  ...(await original<object>()),
  directApi: {
    dms: vi.fn(async () => []),
    friends: vi.fn(),
    renameGroupDm: vi.fn(),
  },
}));

import { peekSpaceResource, setSpaceResource } from "@/features/spaces";
import { directApi, type DirectConversation, type FriendsList, type Person } from "./api";
import {
  dmName,
  isDmId,
  peekDm,
  renameGroupDm,
  updateDms,
  useDmListUpdates,
  useProfileUpdates,
} from "./direct_data";
import { renameDm } from "./dm_local";

const api = vi.mocked(directApi);

const person = (user_id: string, username: string): Person => ({
  user_id,
  username,
  avatar_version: 1,
  since: "2026-11-01T00:00:00Z",
});

const me = person("me", "Me");
const ana = person("ana", "Ana");
const ben = person("ben", "Ben");

function dm(id: string, more: Partial<DirectConversation> = {}): DirectConversation {
  return {
    id,
    kind: "direct",
    members: [me, ana],
    unread_count: 0,
    read_only: false,
    created_at: "2026-11-01T00:00:00Z",
    updated_at: "2026-11-01T00:00:00Z",
    ...more,
  };
}

const dms = () => peekSpaceResource<DirectConversation[]>("/dms") ?? [];

function fire(name: string, detail: unknown) {
  window.dispatchEvent(new CustomEvent(name, { detail }));
}

beforeEach(() => {
  updateDms(() => []);
  api.dms.mockClear();
});

describe("direct message names", () => {
  it("names a direct message after the other person, or what I called it", () => {
    const chat = dm("dm-1");
    expect(dmName(chat, "me")).toBe("Ana");
    renameDm("dm-1", "  Ana from work ");
    expect(dmName(chat, "me")).toBe("Ana from work");
    renameDm("dm-1", "");
    expect(dmName(chat, "me")).toBe("Ana");
  });

  it("names a group by its name, else by everyone else in it", () => {
    const group = dm("g-1", { kind: "group", members: [me, ana, ben] });
    expect(dmName(group, "me")).toBe("Ana, Ben");
    expect(dmName({ ...group, name: "Launch crew" }, "me")).toBe("Launch crew");
    expect(dmName({ ...group, members: [me] }, "me")).toBe("Just you");
  });
});

describe("direct message list", () => {
  it("knows which Spaces are direct messages", () => {
    updateDms(() => [dm("dm-1")]);
    expect(isDmId("dm-1")).toBe(true);
    expect(isDmId("team")).toBe(false);
    expect(peekDm("dm-1")?.members).toHaveLength(2);
  });

  it("puts a renamed group in the list", async () => {
    updateDms(() => [dm("g-1", { kind: "group", members: [me, ana, ben] }), dm("dm-1")]);
    api.renameGroupDm.mockResolvedValue(
      dm("g-1", { kind: "group", name: "Launch crew", members: [me, ana, ben] }),
    );
    await renameGroupDm("g-1", "Launch crew");
    expect(dms().map((item) => item.name)).toEqual(["Launch crew", undefined]);
  });
});

describe("direct message updates", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("clears a direct message's unread count once it is read to the end", () => {
    updateDms(() => [dm("dm-1", { unread_count: 3 }), dm("dm-2", { unread_count: 2 })]);
    const { unmount } = renderHook(() => useDmListUpdates());
    fire("misty:space-read-event", { spaceId: "dm-1", caughtUp: true });
    expect(dms().map((item) => item.unread_count)).toEqual([0, 2]);
    unmount();
  });

  it("leaves the count alone for a thread read inside the message", () => {
    updateDms(() => [dm("dm-1", { unread_count: 3 })]);
    const { unmount } = renderHook(() => useDmListUpdates());
    fire("misty:space-read-event", {
      spaceId: "dm-1",
      caughtUp: true,
      event: { payload: { thread_root_id: "root-1" } },
    });
    expect(dms()[0]?.unread_count).toBe(3);
    unmount();
  });

  it("reloads the list once after a burst of new messages", async () => {
    updateDms(() => [dm("dm-1")]);
    const { unmount } = renderHook(() => useDmListUpdates());
    fire("misty:space-message-event", { spaceId: "dm-1" });
    fire("misty:space-message-event", { spaceId: "dm-1" });
    fire("misty:direct-event", {});
    fire("misty:space-message-event", { spaceId: "team" });
    expect(api.dms).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(300);
    expect(api.dms).toHaveBeenCalledTimes(1);
    unmount();
  });

  it("shows someone's new outline in direct messages and friends", () => {
    updateDms(() => [dm("dm-1"), dm("dm-2", { members: [me, ben] })]);
    setSpaceResource<FriendsList>("/friends", {
      friends: [ana, ben],
      incoming: [],
      outgoing: [],
      blocked: [],
    });
    const { unmount } = renderHook(() => useProfileUpdates("me"));
    fire("misty:avatar-decoration", { userId: "ana", avatar_decoration: { outline: "#ff8800" } });

    const anaInDm = dms()[0]?.members.find((member) => member.user_id === "ana");
    expect(anaInDm?.avatar_decoration).toEqual({ outline: "#ff8800" });
    expect(dms()[1]?.members.every((member) => !member.avatar_decoration)).toBe(true);
    const friends = peekSpaceResource<FriendsList>("/friends")!.friends;
    expect(friends.find((friend) => friend.user_id === "ana")?.avatar_decoration).toEqual({
      outline: "#ff8800",
    });
    expect(friends.find((friend) => friend.user_id === "ben")?.avatar_decoration).toBeUndefined();
    unmount();
  });
});
