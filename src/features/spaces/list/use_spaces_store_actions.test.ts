import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resetSpacesAccountState, useSpacesStore } from "./use_spaces_store";
import { SpaceRequestError } from "@/features/spaces/api/api";
import type { Space, SpaceMessage } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  create: vi.fn(),
  rename: vi.fn(),
  invite: vi.fn(),
  respondInvite: vi.fn(),
  removeMember: vi.fn(),
  leave: vi.fn(),
  transfer: vi.fn(),
  delete: vi.fn(),
  sendMessage: vi.fn(),
  updateMessage: vi.fn(),
  deleteMessage: vi.fn(),
  addMessageReaction: vi.fn(),
  removeMessageReaction: vi.fn(),
  markRead: vi.fn(),
  resolve: vi.fn(),
  snapshot: vi.fn(),
  members: vi.fn(),
  messages: vi.fn(),
  nodes: vi.fn(),
  realtimeTicket: vi.fn(),
}));

vi.mock("@/features/spaces/api/api", () => ({
  resolveSpacesAPIBase: vi.fn(async () => "https://spaces.test"),
  spaceRequest: vi.fn(),
  SpaceRequestError: class SpaceRequestError extends Error {
    constructor(
      message: string,
      readonly status: number,
    ) {
      super(message);
    }
  },
  spacesAPI: api,
}));

const opened = vi.hoisted(() => vi.fn(async () => undefined));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: opened }));

const session = vi.hoisted(() => vi.fn());
vi.mock("@/api/client/session", async (load) => ({
  ...(await load<object>()),
  notifyAPISessionInvalid: session,
}));

function space(id: string, patch: Partial<Space> = {}): Space {
  return {
    id,
    is_default: false,
    owner_user_id: "owner",
    name: id,
    role: "owner",
    member_count: 1,
    pending_count: 0,
    is_shared: true,
    created_at: "2026-07-15T00:00:00Z",
    updated_at: "2026-07-15T00:00:00Z",
    ...patch,
  };
}

function message(seq: number, patch: Partial<SpaceMessage> = {}): SpaceMessage {
  return {
    seq,
    id: `m${seq}`,
    space_id: "s1",
    sender_user_id: "me",
    sender_name: "Me",
    sender_kind: "person",
    content: [{ type: "text", text: `Message ${seq}` }],
    artifacts: [],
    created_at: "2026-07-15T00:00:00Z",
    ...patch,
  } as SpaceMessage;
}

const snapshot = { spaces: [space("s1")], invitations: [], limits: null };

describe("changing Spaces", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-07-15T00:00:00Z"));
    resetSpacesAccountState();
    Object.values(api).forEach((mock) => mock.mockReset());
    api.snapshot.mockResolvedValue(snapshot);
    api.members.mockResolvedValue({ members: [] });
    session.mockClear();
    opened.mockClear();
  });

  afterEach(() => {
    resetSpacesAccountState();
    vi.useRealTimers();
  });

  function later(ms = 20_000) {
    vi.setSystemTime(Date.now() + ms);
  }

  it("creates a Space and loads the new list", async () => {
    api.create.mockResolvedValue({ space: space("new") });
    const result = await useSpacesStore.getState().createSpace({ name: "New" } as never);
    expect(result).toEqual({ space: space("new") });
    expect(api.snapshot).toHaveBeenCalled();
    expect(useSpacesStore.getState().spaces).toEqual(snapshot.spaces);
  });

  it.each([
    ["createSpace", "create", [{ name: "x" }]],
    ["renameSpace", "rename", ["s1", "x"]],
    ["invite", "invite", ["s1", "a@b.c"]],
    ["respondInvite", "respondInvite", ["i1", true]],
    ["removeMember", "removeMember", ["s1", "u2"]],
    ["leaveSpace", "leave", ["s1"]],
    ["transferOwner", "transfer", ["s1", "u2"]],
    ["deleteSpace", "delete", ["s1", "s1"]],
    ["updateMessage", "updateMessage", ["s1", "m1", "x"]],
    ["deleteMessage", "deleteMessage", ["s1", "m1"]],
    ["toggleMessageReaction", "addMessageReaction", ["s1", "m1", "👍", false]],
  ] as const)("shows the server's error when %s fails", async (action, call, args) => {
    api[call].mockRejectedValue(new Error(`${call} refused`));
    const run = (useSpacesStore.getState()[action] as (...a: unknown[]) => Promise<unknown>)(
      ...args,
    );
    await expect(run).rejects.toThrow(`${call} refused`);
    expect(useSpacesStore.getState().error).toBe(`${call} refused`);
  });

  it("invites someone, reloads the people and hands back the invite link", async () => {
    api.invite.mockResolvedValueOnce({ link: "https://join" }).mockResolvedValueOnce({});
    await expect(useSpacesStore.getState().invite("s1", "a@b.c")).resolves.toBe("https://join");
    expect(api.members).toHaveBeenCalledWith("s1", expect.any(Function));
    later();
    await expect(useSpacesStore.getState().invite("s1", "c@d.e")).resolves.toBe("");
  });

  it("answers an invitation and refreshes the Space list", async () => {
    api.respondInvite.mockResolvedValue(undefined);
    await useSpacesStore.getState().respondInvite("i1", false);
    expect(api.respondInvite).toHaveBeenCalledWith("i1", false);
    expect(api.snapshot).toHaveBeenCalled();
  });

  it("removes a member and hands ownership over, reloading the people each time", async () => {
    api.removeMember.mockResolvedValue(undefined);
    api.transfer.mockResolvedValue(undefined);
    await useSpacesStore.getState().removeMember("s1", "u2");
    later();
    await useSpacesStore.getState().transferOwner("s1", "u3");
    expect(api.removeMember).toHaveBeenCalledWith("s1", "u2");
    expect(api.transfer).toHaveBeenCalledWith("s1", "u3");
    expect(api.members).toHaveBeenCalledTimes(2);
  });

  it("sends nothing for an empty message", async () => {
    await expect(useSpacesStore.getState().sendMessage("s1", "   ")).resolves.toBeUndefined();
    expect(api.sendMessage).not.toHaveBeenCalled();
  });

  it("sends a typed message and adds what the server saved", async () => {
    const saved = message(3);
    api.sendMessage.mockResolvedValue({ message: saved });
    const result = await useSpacesStore
      .getState()
      .sendMessage("s1", " Hello ", ["a1"], ["f1"], "m1");
    expect(result).toBe(saved);
    expect(api.sendMessage).toHaveBeenCalledWith(
      "s1",
      [{ type: "text", text: "Hello" }],
      ["a1"],
      ["f1"],
      "m1",
      undefined,
    );
    expect(useSpacesStore.getState().messagesBySpace.s1).toEqual([saved]);
    expect(useSpacesStore.getState().sending).toBe(false);
  });

  it("sends a file alone without any text", async () => {
    api.sendMessage.mockResolvedValue({ message: message(4) });
    await useSpacesStore.getState().sendMessage("s1", "", [], ["f1"]);
    expect(api.sendMessage).toHaveBeenCalledWith("s1", [], [], ["f1"], "", undefined);
  });

  it("fails a send without leaving anything pending", async () => {
    api.sendMessage.mockRejectedValue(new Error("offline"));
    await expect(useSpacesStore.getState().sendMessage("s1", "Hi")).rejects.toThrow("offline");
    expect(useSpacesStore.getState().sending).toBe(false);
    expect(useSpacesStore.getState().error).toBe("offline");
  });

  it("deletes a message from the chat", async () => {
    useSpacesStore.setState({ messagesBySpace: { s1: [message(1), message(2)] } });
    api.deleteMessage.mockResolvedValue(undefined);
    await useSpacesStore.getState().deleteMessage("s1", "m1");
    expect(useSpacesStore.getState().messagesBySpace.s1.map((m) => m.id)).toEqual(["m2"]);
  });

  it("adds and takes back a reaction", async () => {
    useSpacesStore.setState({ messagesBySpace: { s1: [message(1)] } });
    const reacted = message(1, { reactions: [{ emoji: "👍", count: 1, mine: true }] } as never);
    api.addMessageReaction.mockResolvedValue(reacted);
    api.removeMessageReaction.mockResolvedValue(message(1));
    await useSpacesStore.getState().toggleMessageReaction("s1", "m1", "👍", false);
    expect(useSpacesStore.getState().messagesBySpace.s1[0]).toMatchObject({
      reactions: [{ emoji: "👍" }],
    });
    await useSpacesStore.getState().toggleMessageReaction("s1", "m1", "👍", true);
    expect(api.removeMessageReaction).toHaveBeenCalledWith("s1", "m1", "👍");
  });

  it("marks the chat read up to a message", async () => {
    api.markRead.mockResolvedValue(undefined);
    await useSpacesStore.getState().markRead("s1", 9);
    expect(api.markRead).toHaveBeenCalledWith("s1", 9);
  });

  it("opens a file through a short-lived link on the server", async () => {
    api.resolve.mockResolvedValue({ url: "/files/abc" });
    await useSpacesStore.getState().openNode("s1", "n1");
    await useSpacesStore.getState().openNode("s1", "n2", "download");
    expect(api.resolve).toHaveBeenNthCalledWith(1, "s1", "n1", "open");
    expect(api.resolve).toHaveBeenNthCalledWith(2, "s1", "n2", "download");
    expect(opened).toHaveBeenCalledWith("https://spaces.test/files/abc");
  });

  it("clears an error", () => {
    useSpacesStore.setState({ error: "x" });
    useSpacesStore.getState().clearError();
    expect(useSpacesStore.getState().error).toBeNull();
  });
});

describe("loading Spaces", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    resetSpacesAccountState();
    Object.values(api).forEach((mock) => mock.mockReset());
    api.snapshot.mockResolvedValue(snapshot);
    session.mockClear();
  });

  afterEach(() => {
    resetSpacesAccountState();
    vi.useRealTimers();
  });

  it("shows the saved list while the server answers", async () => {
    let answer: (value: unknown) => void = () => {};
    api.snapshot.mockImplementation((saved: (s: typeof snapshot) => void) => {
      saved({ spaces: [space("saved")], invitations: [], limits: null });
      return new Promise((done) => (answer = done));
    });
    const loading = useSpacesStore.getState().load();
    expect(useSpacesStore.getState().spaces.map((s) => s.id)).toEqual(["saved"]);
    expect(useSpacesStore.getState().snapshotReady).toBe(true);
    answer(snapshot);
    await loading;
    expect(useSpacesStore.getState().spaces.map((s) => s.id)).toEqual(["s1"]);
  });

  it("doesn't ask again for the list within a moment unless forced", async () => {
    await useSpacesStore.getState().load();
    await useSpacesStore.getState().load();
    expect(api.snapshot).toHaveBeenCalledTimes(1);
    await useSpacesStore.getState().load({ force: true });
    expect(api.snapshot).toHaveBeenCalledTimes(2);
  });

  it("signs the person out when the server no longer knows their session", async () => {
    api.snapshot.mockRejectedValue(new SpaceRequestError("Signed out", 401));
    await useSpacesStore.getState().load();
    expect(session).toHaveBeenCalled();
    expect(useSpacesStore.getState().error).toBe("Signed out");
    await vi.advanceTimersByTimeAsync(60_000);
    expect(api.snapshot).toHaveBeenCalledTimes(1);
  });

  it("falls back to reference mode when the server is busy, then retries", async () => {
    api.snapshot.mockRejectedValueOnce(new SpaceRequestError("Busy", 429));
    await useSpacesStore.getState().load();
    expect(useSpacesStore.getState().referenceOnly).toBe(true);
    expect(useSpacesStore.getState().error).toBeNull();
    await useSpacesStore.getState().load({ force: true });
    expect(api.snapshot).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(10_500);
    expect(api.snapshot).toHaveBeenCalledTimes(2);
    expect(useSpacesStore.getState().referenceOnly).toBe(false);
  });

  it("runs one forced reload after a load already under way", async () => {
    let answer: (value: unknown) => void = () => {};
    api.snapshot.mockImplementationOnce(() => new Promise((done) => (answer = done)));
    const first = useSpacesStore.getState().load();
    const forced = useSpacesStore.getState().load({ force: true });
    const again = useSpacesStore.getState().load({ force: true });
    answer(snapshot);
    await Promise.all([first, forced, again]);
    expect(api.snapshot).toHaveBeenCalledTimes(2);
  });

  it("forgets a Space that the fresh list no longer holds", async () => {
    useSpacesStore.setState({
      membersBySpace: { gone: [] },
      messagesBySpace: { gone: [] },
      nodesBySpace: { gone: [] },
    });
    await useSpacesStore.getState().loadSpace("gone");
    const state = useSpacesStore.getState();
    expect(state.membersBySpace).not.toHaveProperty("gone");
    expect(state.messagesBySpace).not.toHaveProperty("gone");
    expect(state.nodesBySpace).not.toHaveProperty("gone");
    expect(state.loading).toBe(false);
  });

  it("shows why the people of a Space could not load", async () => {
    api.members.mockRejectedValue(new Error("No people"));
    await useSpacesStore.getState().loadSpace("s1");
    expect(useSpacesStore.getState().error).toBe("No people");
  });

  it("doesn't ask for a Space's people while only the reference list is shown", async () => {
    api.snapshot.mockImplementation((saved: (s: typeof snapshot) => void) => {
      saved(snapshot);
      return Promise.reject(new SpaceRequestError("Down", 503));
    });
    await useSpacesStore.getState().loadSpace("s1");
    expect(api.members).not.toHaveBeenCalled();
  });

  it("loads files and people, and the saved copies first", async () => {
    api.nodes.mockImplementation(async (_id: string, saved: (s: unknown) => void) => {
      saved({ nodes: [{ id: "cached" }] });
      expect(useSpacesStore.getState().nodesBySpace.s1).toEqual([{ id: "cached" }]);
      return { nodes: [{ id: "fresh" }] };
    });
    api.members.mockImplementation(async (_id: string, saved: (s: unknown) => void) => {
      saved({ members: [{ user_id: "cached" }] });
      return { members: [{ user_id: "fresh" }] };
    });
    await useSpacesStore.getState().loadNodes("s1");
    await useSpacesStore.getState().loadMembers("s1");
    expect(useSpacesStore.getState().nodesBySpace.s1).toEqual([{ id: "fresh" }]);
    expect(useSpacesStore.getState().membersBySpace.s1).toEqual([{ user_id: "fresh" }]);
  });

  it("drops a Space the person lost access to and reloads the list", async () => {
    useSpacesStore.setState({ nodesBySpace: { s1: [] }, membersBySpace: { s1: [] } });
    api.nodes.mockRejectedValue(new SpaceRequestError("Gone", 404));
    api.members.mockRejectedValue(new SpaceRequestError("Gone", 403));
    api.messages.mockRejectedValue(new SpaceRequestError("Gone", 404));
    await useSpacesStore.getState().loadNodes("s1");
    await useSpacesStore.getState().loadMembers("s1");
    await useSpacesStore.getState().loadMessages("s1");
    expect(useSpacesStore.getState().nodesBySpace).not.toHaveProperty("s1");
    expect(useSpacesStore.getState().membersBySpace).not.toHaveProperty("s1");
    expect(api.snapshot).toHaveBeenCalled();
  });

  it("passes on other failures to load files and people", async () => {
    api.nodes.mockRejectedValue(new Error("nodes down"));
    api.members.mockRejectedValue(new Error("members down"));
    await expect(useSpacesStore.getState().loadNodes("s1")).rejects.toThrow("nodes down");
    await expect(useSpacesStore.getState().loadMembers("s1")).rejects.toThrow("members down");
  });

  it("shows the saved messages first, then the newest page", async () => {
    api.messages.mockImplementation(
      async (_id: string, _after: number, saved: (s: unknown) => void) => {
        saved({ messages: [message(2), message(1)] });
        expect(useSpacesStore.getState().messagesBySpace.s1.map((m) => m.seq)).toEqual([1, 2]);
        return { messages: [message(3), message(2), message(1)] };
      },
    );
    await useSpacesStore.getState().loadMessages("s1");
    expect(useSpacesStore.getState().messagesBySpace.s1.map((m) => m.seq)).toEqual([1, 2, 3]);
    expect(useSpacesStore.getState().messageLoadingBySpace.s1).toBe(false);
  });

  it("loads older messages above the oldest one shown", async () => {
    useSpacesStore.setState({
      messagesBySpace: { s1: [message(5), message(6)] },
      messageHistoryBySpace: { s1: "more" },
    });
    api.messages.mockResolvedValue({ messages: [message(4), message(3)] });
    await useSpacesStore.getState().loadOlderMessages("s1");
    expect(api.messages).toHaveBeenCalledWith("s1", 5);
    expect(useSpacesStore.getState().messagesBySpace.s1.map((m) => m.seq)).toEqual([3, 4, 5, 6]);
    expect(useSpacesStore.getState().messageHistoryBySpace.s1).toBe("complete");
  });

  it("only loads older messages while there are more to load", async () => {
    useSpacesStore.setState({ messageHistoryBySpace: { s1: "complete" } });
    await useSpacesStore.getState().loadOlderMessages("s1");
    useSpacesStore.setState({ messageHistoryBySpace: { s1: "more" }, messagesBySpace: { s1: [] } });
    await useSpacesStore.getState().loadOlderMessages("s1");
    expect(api.messages).not.toHaveBeenCalled();
  });

  it("lets the person try older messages again after a failure", async () => {
    useSpacesStore.setState({
      messagesBySpace: { s1: [message(5)] },
      messageHistoryBySpace: { s1: "more" },
    });
    api.messages.mockRejectedValue(new Error("offline"));
    await useSpacesStore.getState().loadOlderMessages("s1");
    expect(useSpacesStore.getState().messageHistoryBySpace.s1).toBe("more");
  });

  it("drops an older page when the chat moved on while it loaded", async () => {
    useSpacesStore.setState({
      messagesBySpace: { s1: [message(5)] },
      messageHistoryBySpace: { s1: "more" },
    });
    api.messages.mockImplementation(async () => {
      useSpacesStore.setState({ messagesBySpace: { s1: [message(9)] } });
      return { messages: [message(4)] };
    });
    await useSpacesStore.getState().loadOlderMessages("s1");
    expect(useSpacesStore.getState().messagesBySpace.s1.map((m) => m.seq)).toEqual([9]);
    expect(useSpacesStore.getState().messageHistoryBySpace.s1).toBe("more");
  });
});
