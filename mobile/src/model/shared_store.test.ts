import type { SharedTurn, SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  server: vi.fn(),
  hostRemoteTurnAnswer: vi.fn(),
  userId: "user_me",
  computers: [] as { id: string; name: string; online: boolean }[],
}));

vi.mock("./owner_server", () => ({ ownerServer: mocks.server }));
vi.mock("./server", () => ({
  ServerError: class ServerError extends Error {
    constructor(
      message: string,
      readonly status: number,
      readonly code?: string,
    ) {
      super(message);
    }
  },
}));
vi.mock("./chat_store", () => ({ currentUserId: () => mocks.userId }));
vi.mock("./store", () => ({ useStore: { getState: () => ({ computers: mocks.computers }) } }));
vi.mock("./on_screen", () => ({ isOnScreen: () => false, onScreen: () => [] }));
vi.mock("@misty/work/host/host_requests", () => ({ hostRemoteTurnAnswer: mocks.hostRemoteTurnAnswer }));

import { sharedTurnSession, useShared } from "./shared_store";

const makeWorkspace = (spaceId: string, id: string): SharedWorkspace => ({
  id,
  space_id: spaceId,
  name: id,
  repo_url: "https://example.com/repo.git",
  base_branch: "main",
  branch: "misty/shared/dev",
  setup: [],
  setup_version: 1,
  engine_id: "claude",
  created_by: "user_me",
  state: "active",
  stop_reason: "",
  stopped_by_turn: "",
  created_at: "2026-12-27T00:00:00Z",
  members: [],
  online: [],
});

const makeTurn = (overrides: Partial<SharedTurn> = {}): SharedTurn => ({
  id: "turn_1",
  chat_id: "chat_1",
  user_id: "user_me",
  device_id: "mac_1",
  engine_id: "claude",
  text: "Run tests",
  state: "running",
  reason: "",
  position: 0,
  commit: "",
  change: 1,
  created_at: "2026-12-27T00:00:00Z",
  ...overrides,
});

beforeEach(() => {
  vi.clearAllMocks();
  mocks.userId = "user_me";
  mocks.computers = [{ id: "mac_1", name: "MacBook", online: true }];
  useShared.setState({ bySpace: {}, chats: {}, queue: {}, turns: {}, problems: {} });
});

it("drops all cached shared workspace state for a left Space without touching other Spaces", () => {
  useShared.setState({
    bySpace: {
      sp_left: [makeWorkspace("sp_left", "ws_left")],
      sp_keep: [makeWorkspace("sp_keep", "ws_keep")],
    },
    chats: {
      ws_left: [{ id: "chat_left", title: "Left chat", created_by: "user_me", created_at: "2026-12-27T00:00:00Z" }],
      ws_keep: [{ id: "chat_keep", title: "Keep chat", created_by: "user_me", created_at: "2026-12-27T00:00:00Z" }],
    },
    queue: { ws_left: [makeTurn({ id: "t_left", chat_id: "chat_left" })], ws_keep: [] },
    turns: {
      chat_left: { turns: [makeTurn({ id: "t_left", chat_id: "chat_left" })], change: 1, hasOlder: false },
      chat_keep: { turns: [], change: 0, hasOlder: false },
    },
    problems: { sp_left: "err", ws_left: "err", chat_left: "err", sp_keep: "keep_err" },
  });

  useShared.getState().forgetSpace("sp_left");

  const state = useShared.getState();
  expect(state.bySpace).toEqual({ sp_keep: [makeWorkspace("sp_keep", "ws_keep")] });
  expect(Object.keys(state.chats)).toEqual(["ws_keep"]);
  expect(Object.keys(state.queue)).toEqual(["ws_keep"]);
  expect(Object.keys(state.turns)).toEqual(["chat_keep"]);
  expect(state.problems).toEqual({ sp_keep: "keep_err" });
});

it("answers sender approvals on the shared turn session and scopes allow_always to allow_thread", async () => {
  mocks.hostRemoteTurnAnswer.mockResolvedValue({ ok: true });
  mocks.server.mockResolvedValue({ turns: [], has_more: false });
  const ws = makeWorkspace("sp_1", "ws_1");
  const turn = makeTurn({ id: "turn_99", chat_id: "chat_1" });

  await useShared.getState().answerTurn(ws, turn, "req_1", {
    kind: "approval",
    answer: { decision: "allow_always" },
  });

  expect(mocks.hostRemoteTurnAnswer).toHaveBeenCalledWith("mac_1", {
    session: sharedTurnSession("turn_99"),
    request_id: "req_1",
    answer: { kind: "approval", answer: { decision: "allow_thread" } },
  });
});

it("refuses answering another teammate's turn or answering while the sender's computer is offline", async () => {
  const ws = makeWorkspace("sp_1", "ws_1");
  await expect(
    useShared.getState().answerTurn(ws, makeTurn({ user_id: "user_other" }), "req_1", {
      kind: "approval",
      answer: { decision: "allow_once" },
    }),
  ).rejects.toThrow(/only the person/i);

  mocks.computers = [{ id: "mac_1", name: "MacBook", online: false }];
  await expect(
    useShared.getState().answerTurn(ws, makeTurn(), "req_1", {
      kind: "approval",
      answer: { decision: "allow_once" },
    }),
  ).rejects.toThrow(/asleep or offline/i);
  expect(mocks.hostRemoteTurnAnswer).not.toHaveBeenCalled();
});
