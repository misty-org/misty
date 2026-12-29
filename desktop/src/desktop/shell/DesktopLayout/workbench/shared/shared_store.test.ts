import { beforeEach, describe, expect, it, vi } from "vitest";
import { resetCoalescedReloads } from "@misty/work/realtime/coalesced_reload";
import { at, testTurn } from "./shared.test_fixtures";
import {
  forgetSharedWorkspace,
  keepQueueOrder,
  keepSharedChat,
  keepSharedTurn,
  knownTurn,
  loadOlderTurns,
  loadSharedChats,
  loadSharedQueue,
  loadSharedTurns,
  useSharedStore,
} from "./shared_store";

const api = vi.hoisted(() => ({ chats: vi.fn(), queue: vi.fn(), turns: vi.fn() }));
vi.mock("./shared_api", () => ({ sharedWorkspacesAPI: api }));

const account = vi.hoisted(() => ({ reset: () => {} }));
vi.mock("@/features/account", () => ({
  accountResets: { listen: (hear: () => void) => (account.reset = hear) },
}));

const spaces = vi.hoisted(() => ({ store: {} as { setState(state: object): void } }));
vi.mock("@/features/spaces", async () => {
  const { create } = await import("zustand");
  const useSpacesStore = create(() => ({ spaces: [{ id: "s" }] }));
  spaces.store = useSpacesStore;
  return { useSpacesStore };
});

const state = () => useSharedStore.getState();
const ids = (turns: readonly { id: string }[] = []) => turns.map((turn) => turn.id);
const page = (turns: ReturnType<typeof testTurn>[], hasMore = false) => ({ turns, hasMore });
const denied = Object.assign(new Error("You aren't in this Space."), { status: 403 });

beforeEach(() => {
  Object.values(api).forEach((call) => call.mockReset());
  resetCoalescedReloads();
  spaces.store.setState({ spaces: [{ id: "s" }] });
  account.reset();
});

describe("a chat's turns", () => {
  it("reads the newest first, and then only what changed", async () => {
    api.turns.mockResolvedValueOnce(page([testTurn("a", { change: 4 })]));
    await loadSharedTurns("s", "w", "chat");
    expect(api.turns).toHaveBeenLastCalledWith("s", "w", "chat");

    const later = testTurn("b", { change: 6, created_at: at(1) });
    api.turns
      .mockResolvedValueOnce(page([testTurn("a", { change: 5, state: "running" })], true))
      .mockResolvedValueOnce(page([later]));
    await loadSharedTurns("s", "w", "chat");
    expect(api.turns).toHaveBeenNthCalledWith(2, "s", "w", "chat", { after_change: 4 });
    expect(api.turns).toHaveBeenNthCalledWith(3, "s", "w", "chat", { after_change: 5 });
    expect(state().turns.chat).toMatchObject({ change: 6, hasOlder: false });
    expect(ids(state().turns.chat?.turns)).toEqual(["a", "b"]);
    expect(state().turns.chat?.turns[0]?.state).toBe("running");
  });

  it("leaves a change further back for its own page", async () => {
    api.turns.mockResolvedValueOnce(page([testTurn("b", { change: 2, created_at: at(5) })], true));
    await loadSharedTurns("s", "w", "chat");
    const older = testTurn("a", { change: 3, created_at: at(1) });
    api.turns.mockResolvedValueOnce(page([older]));
    await loadSharedTurns("s", "w", "chat");
    expect(ids(state().turns.chat?.turns)).toEqual(["b"]);
    expect(state().turns.chat?.change).toBe(3);

    api.turns.mockResolvedValueOnce(page([older]));
    await loadOlderTurns("s", "w", "chat");
    expect(api.turns).toHaveBeenLastCalledWith("s", "w", "chat", { before: "b" });
    expect(ids(state().turns.chat?.turns)).toEqual(["a", "b"]);
    expect(state().turns.chat?.hasOlder).toBe(false);
  });
});

describe("what is kept", () => {
  const readAll = async () => {
    api.chats.mockResolvedValue([
      { id: "second", title: "Two", created_by: "ana", created_at: at(2) },
      { id: "chat", title: "One", created_by: "ana", created_at: at(1) },
    ]);
    api.queue.mockResolvedValue([testTurn("q")]);
    api.turns.mockResolvedValue(page([testTurn("a", { state: "done" })]));
    await loadSharedChats("s", "w");
    await loadSharedQueue("s", "w");
    await loadSharedTurns("s", "w", "chat");
  };

  it("finds a turn in any chat, and in the queue", async () => {
    await readAll();
    expect(ids(state().chats.w)).toEqual(["chat", "second"]);
    expect(knownTurn(state(), "w", "a")?.id).toBe("a");
    expect(knownTurn(state(), "w", "q")?.id).toBe("q");
    expect(knownTurn(state(), "w", "nobody")).toBeUndefined();
  });

  it("drops everything when the workspace can't be read anymore", async () => {
    await readAll();
    api.queue.mockRejectedValue(denied);
    await loadSharedQueue("s", "w");
    expect(state()).toEqual({
      chats: {},
      queue: {},
      turns: {},
      problems: { w: "You aren't in this Space." },
    });
  });

  it("keeps what is there when the connection drops", async () => {
    await readAll();
    api.queue.mockRejectedValue(new Error("offline"));
    await loadSharedQueue("s", "w");
    expect(ids(state().queue.w)).toEqual(["q"]);
    expect(state().problems.w).toBe("offline");
  });

  it("drops everything of a Space that was left", async () => {
    await readAll();
    spaces.store.setState({ spaces: [] });
    expect(state()).toEqual({ chats: {}, queue: {}, turns: {}, problems: {} });
  });

  it("doesn't show an answer that comes after another account signed in", async () => {
    let answer = (_turns: unknown[]) => {};
    api.queue.mockReturnValue(new Promise((done) => (answer = done)));
    const reading = loadSharedQueue("s", "w");
    account.reset();
    answer([testTurn("q")]);
    await reading;
    expect(state().queue).toEqual({});
  });
});

describe("what shows before the server says so", () => {
  it("puts a sent message in the queue and its chat", async () => {
    api.turns.mockResolvedValue(page([]));
    await loadSharedTurns("s", "w", "chat");
    keepSharedChat("w", { id: "chat", title: "One", created_by: "ana", created_at: at(0) });
    keepSharedTurn("w", testTurn("a"));
    expect(ids(state().queue.w)).toEqual(["a"]);
    expect(ids(state().turns.chat?.turns)).toEqual(["a"]);
    keepSharedTurn("w", testTurn("a", { state: "canceled", change: 2 }));
    expect(state().queue.w).toEqual([]);
    forgetSharedWorkspace("w");
    expect(state().turns).toEqual({});
  });

  it("reorders the queue behind the running turn", () => {
    for (const turn of [testTurn("r", { state: "running" }), testTurn("a"), testTurn("b")])
      keepSharedTurn("w", turn);
    keepQueueOrder("w", ["b", "a"]);
    expect(ids(state().queue.w)).toEqual(["r", "b", "a"]);
  });
});
