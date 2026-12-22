import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useUserStore } from "@/features/account/core";
import {
  dispatchRealtimeExtra,
  setRealtimeConnectionId,
  setRealtimeSender,
} from "@/api/realtime/realtime_extras";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";
import { threadAPI } from "./thread_api";
import { threadConversation } from "./thread_conversation";
import { handleThreadEvent } from "./thread_runtime";
import { sendThreadMessage } from "./thread_runner";
import {
  loadChannel,
  loadThread,
  patchThreadRow,
  rememberRow,
  setLive,
  threadRowOf,
  useThreadStore,
} from "./thread_store";
import type { AgentThreadMessageRow, AgentThreadRow } from "./thread_types";

const host = vi.hoisted(() => ({
  start: vi.fn(async () => ({ invocationId: "run", eventsUrl: "url" })),
  cancel: vi.fn(async () => undefined),
  notify: vi.fn(),
  onEvent: null as ((event: AiInvocationEvent) => void) | null,
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: host.notify,
}));
vi.mock("./host_realtime", () => ({
  hostConnectionId: () => null,
  holdThroughHost: vi.fn(),
  releaseThroughHost: vi.fn(),
  sendThroughHost: vi.fn(),
  storeTurnThroughHost: vi.fn(),
  watchHostRealtime: vi.fn(),
}));
vi.mock("./thread_folder_sync", () => ({
  syncThreadFolder: vi.fn(),
  syncLoadedThreadsOnReconnect: vi.fn(),
  noteThreadFolderPending: vi.fn(),
  noteThreadFolderPushed: vi.fn(),
}));
vi.mock("./thread_folder", () => ({
  threadFolderPull: async () => ({ stayed_elsewhere: [] }),
  threadFolderPush: async () => ({ version: 1, stayed_elsewhere: [] }),
  threadFolderRestore: vi.fn(),
  threadFolderVersions: vi.fn(),
}));
vi.mock("@/features/agents/agents_runtime", () => ({
  runtimeAiAPI: {
    createInvocation: host.start,
    cancelInvocation: host.cancel,
  },
  subscribeAgentsInvocation: (
    _url: string,
    handlers: { onEvent: (event: AiInvocationEvent) => void },
  ) => {
    host.onEvent = handlers.onEvent;
    return () => {
      host.onEvent = null;
    };
  },
}));
vi.mock("@/features/agents/local_run", () => ({ admitLocalTurn: async () => {} }));
vi.mock("@/features/agents/plans/agent_collaboration", () => ({ turnModes: () => ({}) }));
vi.mock("@/features/agents/personal/device_grants", () => ({ chatDeviceGrants: async () => [] }));
vi.mock("@/features/agents/personal/use_agents_store", () => ({
  thisComputerDeviceId: async () => "device_here",
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: {
    getState: () => ({ agents: [{ id: "agent", enabled: true, name: "main" }] }),
  },
}));
vi.mock("@/features/agents/kit/agent_kit", () => ({
  computerKit: async () => ({}),
  kitOf: () => ({}),
  missingKit: () => [],
}));
vi.mock("@/features/agents/threads/last_ran_thread", () => ({ noteRanThread: vi.fn() }));
vi.mock("@/native/invoke", () => ({ invoke: async () => undefined }));

const place = {
  spaceId: "space",
  channelId: "channel",
  projectId: "project",
  agentId: "agent",
  threadId: "thread",
};

const people = { me: "me", nameOf: () => "User", versionOf: () => undefined };

function threadRow(overrides: Partial<AgentThreadRow> = {}): AgentThreadRow {
  return {
    id: place.threadId,
    space_id: place.spaceId,
    conversation_id: place.channelId,
    maker_user_id: "me",
    main: true,
    open: true,
    title: "main",
    title_by: null,
    session_version: 0,
    last_seq: 2,
    read_seq: 2,
    lease_user_id: null,
    run_message_id: null,
    run_sender_user_id: null,
    active_turn_id: null,
    queued: 0,
    members: ["me"],
    created_at: "2026-12-17T09:22:00Z",
    updated_at: "2026-12-17T09:22:20Z",
    ...overrides,
  };
}

function personRow(id: string, seq: number, text = "hello"): AgentThreadMessageRow {
  return {
    id,
    seq,
    thread_id: place.threadId,
    sender_user_id: "me",
    runner_user_id: null,
    kind: "person",
    reply_to: null,
    body: { v: 1, text },
    client_nonce: `msg_${id}`,
    created_at: "2026-12-17T09:22:20Z",
    edited_at: null,
    stopped_by: null,
  };
}

function agentRow(
  id: string,
  seq: number,
  options: { done: boolean; replyTo?: string; nonce?: string; content?: string } = { done: false },
): AgentThreadMessageRow {
  return {
    id,
    seq,
    thread_id: place.threadId,
    sender_user_id: "me",
    runner_user_id: "me",
    kind: "agent",
    reply_to: options.replyTo ?? "p1",
    body: {
      v: 2,
      invocationId: `inv_${id}`,
      items: [],
      liveSeq: 0,
      done: options.done,
      message: {
        role: "assistant",
        mode: "ask",
        content: options.content ?? "",
        createdAt: "2026-12-17T09:22:21Z",
        state: options.done ? "completed" : "pending",
      },
    },
    turn_nonce: options.nonce ?? `turn_${id}`,
    created_at: "2026-12-17T09:22:21Z",
    edited_at: null,
    stopped_by: null,
  };
}

function seedChannel(row: AgentThreadRow) {
  useThreadStore.setState({
    channels: {
      [place.channelId]: {
        place: {
          spaceId: place.spaceId,
          channelId: place.channelId,
          projectId: place.projectId,
          agentId: place.agentId,
        },
        threads: [row],
        titles: { [row.id]: row.title ?? "" },
        loaded: true,
      },
    },
  });
}

beforeEach(() => {
  vi.clearAllMocks();
  host.onEvent = null;
  useUserStore.setState({ accountId: "me" });
  setRealtimeSender(() => true);
  setRealtimeConnectionId("desktop");
  useThreadStore.setState({ channels: {}, threads: {} });
  vi.spyOn(threadAPI, "queue").mockResolvedValue({ entries: [] });
  vi.spyOn(threadAPI, "pins").mockResolvedValue({ pins: [] });
});

afterEach(() => {
  setRealtimeSender(null);
  useThreadStore.setState({ channels: {}, threads: {} });
  useUserStore.setState({ accountId: "" });
  vi.restoreAllMocks();
});

it("does not resurrect an orphaned unfinished turn into live state when there is no lease", async () => {
  seedChannel(threadRow({ lease_user_id: null }));
  const orphaned = agentRow("a1", 2, { done: false, replyTo: "p1", nonce: "turn_orphan" });
  vi.spyOn(threadAPI, "messages").mockResolvedValue({
    messages: [personRow("p1", 1, "what are you workign on"), orphaned],
  });

  await loadThread(place);
  await rememberRow(place, orphaned);

  const entry = useThreadStore.getState().threads[place.threadId]!;
  expect(entry.live).toEqual({});

  const conversation = threadConversation(
    entry,
    threadRowOf(place.threadId),
    "agent",
    "main",
    people,
  );
  const reply = conversation.messages.find((message) => message.role === "assistant");
  expect(reply?.state).toBe("failed");
  expect(reply?.content).toBe("This turn stopped before it finished.");
});

it("rebases only the active unfinished turn when a lease is held and marks older unfinished turns orphaned", async () => {
  const row = threadRow({
    lease_user_id: "other",
    run_message_id: "p2",
    active_turn_id: "a2",
  });
  seedChannel(row);
  const older = agentRow("a1", 2, { done: false, replyTo: "p1", nonce: "turn_old" });
  const active = agentRow("a2", 4, { done: false, replyTo: "p2", nonce: "turn_active" });
  vi.spyOn(threadAPI, "messages").mockResolvedValue({
    messages: [personRow("p1", 1), older, personRow("p2", 3), active],
  });

  await loadThread(place);

  const entry = useThreadStore.getState().threads[place.threadId]!;
  expect(Object.keys(entry.live)).toEqual(["turn_active"]);

  const conversation = threadConversation(
    entry,
    threadRowOf(place.threadId),
    "agent",
    "main",
    people,
  );
  const replies = conversation.messages.filter((message) => message.role === "assistant");
  expect(replies[0]?.state).toBe("failed");
  expect(replies[1]?.state).toBe("pending");
});

it("strips cached lease fields on loadChannel, drops watched live turns when idle, and rebases active turns after loadThread", async () => {
  const unfinished = agentRow("a3", 2, { done: false, replyTo: "p1", nonce: "turn_1" });
  vi.spyOn(threadAPI, "messages").mockResolvedValue({
    messages: [personRow("p1", 1), unfinished],
  });
  await loadThread(place);
  expect(useThreadStore.getState().threads[place.threadId]?.live).toEqual({});

  let cachedStateLease: string | null | undefined;
  vi.spyOn(threadAPI, "list").mockImplementationOnce(async (_space, _channel, onCached) => {
    onCached?.({
      threads: [
        threadRow({
          lease_user_id: "stale",
          run_message_id: "p1",
          run_sender_user_id: "stale",
          active_turn_id: "a3",
        }),
      ],
    });
    cachedStateLease = threadRowOf(place.threadId)?.lease_user_id;
    return {
      threads: [threadRow({ lease_user_id: "other", run_message_id: "p1", active_turn_id: "a3" })],
    };
  });

  await loadChannel(place);
  expect(cachedStateLease).toBeNull();
  expect(Object.keys(useThreadStore.getState().threads[place.threadId]?.live ?? {})).toEqual([
    "turn_1",
  ]);

  setLive(place.threadId, {
    nonce: "turn_mine",
    invocationId: "inv_mine",
    userId: "me",
    mine: true,
    message: {
      id: "turn_mine",
      role: "assistant",
      mode: "ask",
      content: "",
      createdAt: "2026-12-17T09:22:21Z",
      state: "pending",
    },
    seq: 0,
    batches: [],
  });

  vi.spyOn(threadAPI, "list").mockResolvedValueOnce({
    threads: [threadRow({ lease_user_id: null })],
  });
  await loadChannel(place);
  expect(Object.keys(useThreadStore.getState().threads[place.threadId]?.live ?? {})).toEqual([
    "turn_mine",
  ]);
});

it("clears active_turn_id on lease release and drops watched turns queued via agent_turn_event", async () => {
  seedChannel(
    threadRow({
      lease_user_id: "other",
      run_message_id: "p1",
      active_turn_id: "a1",
    }),
  );
  useThreadStore.setState((state) => ({
    threads: {
      ...state.threads,
      [place.threadId]: {
        place,
        messages: [],
        hasOlder: false,
        loaded: true,
        queue: [],
        pins: {},
        pinned: [],
        pinsLoaded: true,
        live: {},
        pending: [],
      },
    },
  }));

  const frame: Record<string, unknown> = {
    type: "agent_turn_event",
    thread_id: place.threadId,
    turn_nonce: "turn_stream",
    user_id: "other",
    event: {
      v: 2,
      seq: 1,
      invocationId: "inv_stream",
      createdAt: "2026-12-17T09:22:21Z",
      events: [{ type: "response.delta", delta: "hi" }],
      upserts: [],
      deltas: [],
    },
  };
  dispatchRealtimeExtra(frame);

  handleThreadEvent({
    type: "agent_thread.lease",
    space_id: place.spaceId,
    payload: { thread_id: place.threadId, conversation_id: place.channelId, user_id: null },
  });

  expect(threadRowOf(place.threadId)?.active_turn_id).toBeNull();
  await vi.waitFor(() => {
    expect(useThreadStore.getState().threads[place.threadId]?.live).toEqual({});
  });
});

it("reloads loaded channels on misty:spaces-resync and drops stale watched turns", async () => {
  seedChannel(threadRow({ lease_user_id: "other", run_message_id: "p1" }));
  useThreadStore.setState((state) => ({
    threads: {
      ...state.threads,
      [place.threadId]: {
        place,
        messages: [],
        hasOlder: false,
        loaded: true,
        queue: [],
        pins: {},
        pinned: [],
        pinsLoaded: true,
        live: {
          turn_stale: {
            nonce: "turn_stale",
            invocationId: "inv_stale",
            userId: "other",
            mine: false,
            message: {
              id: "turn_stale",
              role: "assistant",
              mode: "ask",
              content: "",
              createdAt: "2026-12-17T09:22:21Z",
              state: "pending",
            },
            seq: 1,
            batches: [],
          },
        },
        pending: [],
      },
    },
  }));

  const list = vi
    .spyOn(threadAPI, "list")
    .mockResolvedValue({ threads: [threadRow({ lease_user_id: null })] });

  window.dispatchEvent(new Event("misty:spaces-resync"));

  await vi.waitFor(() => {
    expect(list).toHaveBeenCalledOnce();
    expect(threadRowOf(place.threadId)?.lease_user_id).toBeNull();
    expect(useThreadStore.getState().threads[place.threadId]?.live).toEqual({});
  });
});

it("follows up duplicate-nonce final POST with PATCH and clears matching local lease only", async () => {
  const prompt = personRow("p1", 1, "hi");
  seedChannel(threadRow({ lease_user_id: "me", run_message_id: "p1", run_sender_user_id: "me" }));
  useThreadStore.setState((state) => ({
    threads: {
      ...state.threads,
      [place.threadId]: {
        place,
        messages: [],
        hasOlder: false,
        loaded: true,
        queue: [],
        pins: {},
        pinned: [],
        pinsLoaded: true,
        live: {},
        pending: [],
      },
    },
  }));

  vi.spyOn(threadAPI, "send").mockResolvedValue({ lease: true, message: prompt });
  vi.spyOn(threadAPI, "session").mockResolvedValue({ body: {}, version: 0 });
  const stored = agentRow("a1", 2, { done: false, replyTo: "p1" });
  const finalized = agentRow("a1", 2, { done: true, replyTo: "p1", content: "done" });
  const postTurn = vi
    .spyOn(threadAPI, "postTurn")
    .mockRejectedValueOnce(new Error("network lost"))
    .mockResolvedValueOnce({ message: stored, lease: true });
  const patchTurn = vi
    .spyOn(threadAPI, "patchTurn")
    .mockResolvedValueOnce({ message: finalized, lease: false });

  await sendThreadMessage(place, "agent", "hi");
  await vi.waitFor(() => expect(host.onEvent).not.toBeNull());
  host.onEvent!({ id: "e1", type: "invocation.completed", state: "completed" });

  await vi.waitFor(() => expect(patchTurn).toHaveBeenCalledOnce());
  expect(postTurn).toHaveBeenCalledTimes(2);
  expect(threadRowOf(place.threadId)?.lease_user_id).toBeNull();

  // A newer prompt's lease must not be cleared when an earlier turn finishes.
  const prompt2 = personRow("p2", 3, "second");
  patchThreadRow(place.threadId, {
    lease_user_id: "me",
    run_message_id: "p2",
    run_sender_user_id: "me",
  });
  vi.spyOn(threadAPI, "send").mockResolvedValueOnce({ lease: true, message: prompt2 });
  postTurn.mockResolvedValueOnce({
    message: agentRow("a2", 4, { done: false, replyTo: "p2" }),
    lease: true,
  });
  patchTurn.mockImplementationOnce(async () => {
    patchThreadRow(place.threadId, {
      lease_user_id: "other",
      run_message_id: "p3",
      run_sender_user_id: "other",
    });
    return { message: agentRow("a2", 4, { done: true, replyTo: "p2" }), lease: false };
  });

  await sendThreadMessage(place, "agent", "second");
  await vi.waitFor(() => expect(host.onEvent).not.toBeNull());
  host.onEvent!({ id: "e1", type: "invocation.completed", state: "completed" });

  await vi.waitFor(() => expect(patchTurn).toHaveBeenCalledTimes(2));
  expect(threadRowOf(place.threadId)).toMatchObject({
    lease_user_id: "other",
    run_message_id: "p3",
  });
});
