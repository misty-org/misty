import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SharedChat, SharedTurn } from "@misty/work/spaces/shared_workspaces";
import { at, recordOfTurn, testTurn, testWorkspace } from "./shared.test_fixtures";
import { answersFor, titleOf, useSharedChat } from "./use_shared_chat";
import { sharedConversation } from "./shared_transcript";

const server = vi.hoisted(() => ({ startChat: vi.fn(), ask: vi.fn() }));
vi.mock("./shared_api", () => ({ sharedWorkspacesAPI: server }));
const native = vi.hoisted(() => ({ approve: vi.fn(), answer: vi.fn() }));
vi.mock("./shared_native", () => ({ sharedHere: native }));
const remote = vi.hoisted(() => ({ sendHostRequest: vi.fn() }));
vi.mock("@/features/account", async (original) => ({
  ...(await original<object>()),
  ...remote,
}));
const store = vi.hoisted(() => ({ chat: vi.fn(), turn: vi.fn(), older: vi.fn() }));
vi.mock("./shared_store", () => ({
  keepSharedChat: store.chat,
  keepSharedTurn: store.turn,
  loadOlderTurns: store.older,
}));
const open = vi.hoisted(() => ({
  known: {} as Record<string, unknown>,
  asked: vi.fn(),
  refresh: vi.fn(),
}));
vi.mock("./use_shared_workspaces", () => ({
  refreshSharedWorkspaces: open.refresh,
  useOpenSharedWorkspace: (...args: unknown[]) => {
    open.asked(...args);
    return open.known;
  },
}));
const steps = vi.hoisted(() => ({ live: vi.fn(), over: vi.fn() }));
vi.mock("@/features/agents/transcript", () => ({
  baseTurnItems: steps.live,
  seedTurnItems: steps.over,
}));
const notify = vi.hoisted(() => vi.fn());
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify }));

const people = { nameOf: () => "Someone", avatarOf: () => 0 };
const chat = (id: string, minute = 0): SharedChat => ({
  id,
  title: id,
  created_by: "ana",
  created_at: at(minute),
});
const show = (known: { chats?: SharedChat[]; turns?: SharedTurn[]; queue?: SharedTurn[] } = {}) => {
  open.known = {
    chats: [],
    turns: [],
    queue: [],
    chatsLoaded: true,
    turnsLoaded: true,
    hasOlder: false,
    ...known,
  };
  const workspace = testWorkspace();
  return renderHook(
    ({ chatId }: { chatId?: string }) =>
      useSharedChat({ workspace, chatId, userId: "ana", deviceId: "mac", people }),
    { initialProps: {} },
  ).result;
};

beforeEach(() => {
  for (const call of [
    ...Object.values(server),
    ...Object.values(native),
    ...Object.values(remote),
    ...Object.values(store),
  ])
    call.mockReset().mockResolvedValue(undefined);
  open.refresh.mockReset().mockResolvedValue(undefined);
  notify.mockReset();
  server.ask.mockImplementation(async (_space, _workspace, asked) => testTurn(asked.id, asked));
});

describe("sending to a shared chat", () => {
  it("starts the first chat with the first message, named after it", async () => {
    const result = show();
    const key = result.current.chatKey;
    await act(async () => expect(await result.current.send("Fix it\nplease")).toBe("sent"));
    expect(server.startChat).toHaveBeenCalledExactlyOnceWith("s", "w", {
      id: key,
      title: "Fix it",
    });
    expect(server.ask).toHaveBeenCalledExactlyOnceWith(
      "s",
      "w",
      expect.objectContaining({ chat_id: key, text: "Fix it\nplease", engine_id: "claude" }),
    );
    expect(store.turn).toHaveBeenCalledWith("w", expect.objectContaining({ chat_id: key }));
  });

  it("writes to the newest chat until another one is picked", async () => {
    const result = show({ chats: [chat("old"), chat("new", 1)] });
    expect(result.current.chat?.id).toBe("new");
    act(() => result.current.pick("old"));
    await act(async () => void (await result.current.send("Hi")));
    expect(server.startChat).not.toHaveBeenCalled();
    expect(server.ask.mock.calls[0]![2]).toMatchObject({ chat_id: "old" });
  });

  it("makes a new chat only once its first message is sent", async () => {
    const result = show({ chats: [chat("old")] });
    act(() => result.current.newChat());
    const made = result.current.chat!.id;
    expect(made).not.toBe("old");
    expect(result.current.chats.map((item) => item.id)).toEqual(["old", made]);
    expect(server.startChat).not.toHaveBeenCalled();
    await act(async () => void (await result.current.send("Hi")));
    expect(server.startChat).toHaveBeenCalledExactlyOnceWith("s", "w", { id: made, title: "Hi" });
  });

  it("says when joining isn't done, and why anything else failed", async () => {
    const result = show({ chats: [chat("old")] });
    server.ask.mockRejectedValueOnce(Object.assign(new Error("Not ready"), { code: "not_ready" }));
    await act(async () => expect(await result.current.send("Hi")).toBe("not_ready"));
    expect(open.refresh).toHaveBeenCalledWith("s");
    expect(notify).not.toHaveBeenCalled();
    server.ask.mockRejectedValueOnce(new Error("offline"));
    await act(async () => expect(await result.current.send("Hi")).toBe("failed"));
    expect(notify).toHaveBeenCalledWith({ tone: "error", message: "offline" });
  });
});

it("knows when this person's agent waits, also in another chat", () => {
  const asks = recordOfTurn("a", [
    ["running", {}],
    ["approval_request", { approval_id: "one", tool: "bash", summary: "Run the tests" }],
  ]);
  const waits = testTurn("a", { chat_id: "other", state: "running", turn: asks });
  const chats = [chat("chat")];
  expect(show({ chats, queue: [waits] }).current.waitingForMe).toBe(true);
  const theirs = { ...waits, user_id: "ben" };
  expect(show({ chats, queue: [theirs] }).current.waitingForMe).toBe(false);
});

describe("answering an agent", () => {
  const running = (over: Partial<SharedTurn> = {}) => {
    const turn = testTurn("a", {
      state: "running",
      turn: recordOfTurn("a", [["running", {}]]),
      ...over,
    });
    return sharedConversation(chat("chat"), [turn], { id: "ana", nameOf: () => "Ana" }).views;
  };

  it("goes to the turn on this person's own computer", async () => {
    const answers = answersFor(running(), "ana", "mac");
    expect(answers.mayAnswer("a")).toBe(true);
    await answers.answer("a", "ask", { decision: "allow_once" });
    expect(native.approve).toHaveBeenCalledWith("a", "ask", { decision: "allow_once" });
    await answers.answerQuestion?.("a", "ask", null);
    expect(native.answer).toHaveBeenCalledWith("a", "ask", null);
  });

  it("routes through remote host control when the sender answers from another device", async () => {
    const answers = answersFor(running(), "ana", "desk");
    expect(answers.mayAnswer("a")).toBe(true);
    await answers.answer("a", "ask", { decision: "allow_once" });
    expect(native.approve).not.toHaveBeenCalled();
    expect(remote.sendHostRequest).toHaveBeenCalledWith("mac", "remote.turn.answer", {
      session: "shared-turn-a",
      request_id: "ask",
      answer: { kind: "approval", answer: { decision: "allow_once" } },
    });
    await answers.answerQuestion?.("a", "ask", { q1: "yes" });
    expect(remote.sendHostRequest).toHaveBeenLastCalledWith("mac", "remote.turn.answer", {
      session: "shared-turn-a",
      request_id: "ask",
      answer: { kind: "input", answer: { q1: "yes" } },
    });
  });

  it("is refused for anyone else's turn, without a device, and once it is over", async () => {
    for (const [views, user, device] of [
      [running({ user_id: "ben" }), "ana", "mac"],
      [running({ device_id: "" }), "ana", "mac"],
      [running({ state: "done" }), "ana", "mac"],
    ] as const) {
      const answers = answersFor(views, user, device);
      expect(answers.mayAnswer("a")).toBe(false);
      await expect(answers.answer("a", "ask", { decision: "allow_once" })).rejects.toThrow(
        "Only the person whose turn it is",
      );
    }
    expect(native.approve).not.toHaveBeenCalled();
    expect(remote.sendHostRequest).not.toHaveBeenCalled();
  });
});

it("names a chat after its first line, without cutting a word", () => {
  expect(titleOf("  Fix   the login \n and more")).toBe("Fix the login");
  const long = titleOf("Make the checkout page faster and show what is in the big basket");
  expect(long).toBe("Make the checkout page faster and show what is in the big");
  expect(titleOf("x".repeat(80))).toHaveLength(60);
});
