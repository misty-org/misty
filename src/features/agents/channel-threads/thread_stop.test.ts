import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useUserStore } from "@/features/account/core";
import {
  dispatchRealtimeExtra,
  setRealtimeSender,
  setRealtimeConnectionId,
} from "@/api/realtime/realtime_extras";
import { threadAPI } from "./thread_api";
import { handleThreadEvent } from "./thread_runtime";
import {
  queuedSteeringTarget,
  sendThreadMessage,
  stopCoreTask,
  stopThreadTurn,
} from "./thread_runner";
import { useThreadStore, threadRowOf, patchThreadRow } from "./thread_store";
import type { AgentThreadMessageRow, AgentThreadRow } from "./thread_types";

const host = vi.hoisted(() => ({
  start: vi.fn(async () => ({ invocationId: "run", eventsUrl: "url" })),
  connection: vi.fn<() => string | null>(() => null),
  hold: vi.fn(),
  store: vi.fn(),
  receive: vi.fn(),
  cancel: vi.fn(),
  send: vi.fn(),
  notify: vi.fn(),
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: host.notify,
}));
vi.mock("./host_realtime", () => ({
  hostConnectionId: host.connection,
  holdThroughHost: host.hold,
  storeTurnThroughHost: host.store,
  watchHostRealtime: (handlers: { message: (frame: unknown) => void }) =>
    host.receive.mockImplementation(handlers.message),
}));
vi.mock("./thread_folder_sync", () => ({
  syncThreadFolder: vi.fn(),
  syncLoadedThreadsOnReconnect: vi.fn(),
}));
vi.mock("./thread_folder", () => ({ threadFolderPull: async () => ({ stayed_elsewhere: [] }) }));
vi.mock("@/features/agents/agents_runtime", () => ({
  runtimeAiAPI: {
    createInvocation: host.start,
    cancelInvocation: host.cancel,
  },
  subscribeAgentsInvocation: () => () => {},
}));
vi.mock("@/features/agents/local_run", () => ({ admitLocalTurn: async () => {} }));
vi.mock("@/features/agents/plans/agent_collaboration", () => ({ turnModes: () => ({}) }));
vi.mock("@/features/agents/personal/device_grants", () => ({ chatDeviceGrants: async () => [] }));
vi.mock("@/features/agents/personal/use_agents_store", () => ({
  thisComputerDeviceId: async () => "device_here",
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: {
    getState: () => ({ agents: [{ id: "agent", enabled: true, name: "Ada" }] }),
  },
}));
vi.mock("@/features/agents/kit/agent_kit", () => ({
  computerKit: async () => ({}),
  kitOf: () => ({}),
  missingKit: () => false,
}));
vi.mock("@/features/agents/threads/last_ran_thread", () => ({ noteRanThread: vi.fn() }));
vi.mock("@/native/invoke", () => ({ invoke: async () => undefined }));

const place = { spaceId: "s", channelId: "c", threadId: "t", agentId: "agent", projectId: "p" };
const lease = {
  id: "t",
  space_id: "s",
  conversation_id: "c",
  lease_user_id: "me",
  run_message_id: "prompt",
  run_sender_user_id: "me",
} as AgentThreadRow;
const prompt = {
  id: "prompt",
  thread_id: "t",
  kind: "person",
  sender_user_id: "me",
  body: {
    v: 1,
    text: "Hi",
    coreTask: { taskId: "task", coreSpaceId: "s", requestedByUserId: "me" },
  },
} as AgentThreadMessageRow;
const frame = { type: "agent_stop", thread_id: "t", message_id: "prompt" };
beforeEach(() => {
  vi.clearAllMocks();
  host.connection.mockReturnValue(null);
  useUserStore.setState({ accountId: "me" });
  host.cancel.mockResolvedValue(undefined);
  host.send.mockReturnValue(true);
  setRealtimeSender(
    (payload) => JSON.parse(payload).type === "device.readiness" || host.send(payload),
  );
  setRealtimeConnectionId("desktop");
  useThreadStore.setState({
    channels: { c: { place, threads: [lease], titles: {}, loaded: true } },
    threads: {
      t: {
        place,
        loaded: true,
        messages: [{ row: prompt, nonce: "p" }],
        hasOlder: false,
        queue: [],
        pins: {},
        pinned: [],
        pinsLoaded: true,
        live: {},
        pending: [],
      },
    },
  });
});
afterEach(() => {
  setRealtimeSender(null);
  useThreadStore.setState({ channels: {}, threads: {} });
  useUserStore.setState({ accountId: "" });
});

it("updates the exact stop target on grant and clears it on release", () => {
  const event = (fields: Record<string, unknown>) =>
    handleThreadEvent({
      type: "agent_thread.lease",
      space_id: "s",
      payload: { thread_id: "t", conversation_id: "c", ...fields },
    });
  event({ user_id: "me", run_message_id: "next", run_sender_user_id: "me" });
  event({
    conversation_id: "foreign",
    user_id: "me",
    run_message_id: "other",
    run_sender_user_id: "me",
  });
  stopThreadTurn(place, "prompt");
  expect(host.send).not.toHaveBeenCalled();
  stopThreadTurn(place, "next");
  expect(host.send).toHaveBeenCalledExactlyOnceWith(
    JSON.stringify({ ...frame, message_id: "next" }),
  );
  event({ user_id: null });
  expect(threadRowOf("t")).toMatchObject({ run_message_id: null, run_sender_user_id: null });
  stopThreadTurn(place, "next");
  expect(host.send).toHaveBeenCalledTimes(1);
});

it("refuses missing, ambiguous, wrong-account or wrong-Space stops and reports offline delivery", () => {
  stopThreadTurn(place, undefined);
  stopThreadTurn({ ...place, spaceId: "elsewhere" }, "prompt");
  for (const patch of [
    { run_sender_user_id: "other" },
    { lease_user_id: "other" },
    { run_sender_user_id: null },
    { run_message_id: null },
  ]) {
    patchThreadRow("t", { ...lease, ...patch });
    stopThreadTurn(place, "prompt");
  }
  expect(host.send).not.toHaveBeenCalled();
  expect(host.notify).toHaveBeenCalledTimes(6);
  patchThreadRow("t", lease);
  host.send.mockReturnValueOnce(false);
  stopThreadTurn(place, "prompt");
  expect(host.notify).toHaveBeenLastCalledWith(
    expect.objectContaining({ message: expect.stringContaining("offline") }),
  );
});

it("matches Hub requests to the current person prompt, never the task ID or a later prompt", () => {
  stopCoreTask(place, "wrong", "me");
  stopCoreTask(place, "task", "other");
  stopCoreTask(place, "task", "me");
  const current = useThreadStore.getState().threads.t;
  useThreadStore.setState({
    threads: {
      t: {
        ...current,
        messages: [...current.messages, { row: { ...prompt, id: "duplicate" }, nonce: "other" }],
      },
    },
  });
  stopCoreTask(place, "task", "me");
  useThreadStore.setState({ threads: { t: current } });
  patchThreadRow("t", { run_message_id: "later" });
  stopCoreTask(place, "task", "me");
  useThreadStore.setState({ threads: {} });
  stopCoreTask(place, "task", "me");
  expect(host.send).toHaveBeenCalledExactlyOnceWith(JSON.stringify(frame));
});

async function startLocal() {
  vi.spyOn(threadAPI, "send").mockResolvedValue({ lease: true, message: prompt });
  vi.spyOn(threadAPI, "session").mockResolvedValue({ body: {}, version: 0 });
  vi.spyOn(threadAPI, "postTurn").mockReturnValue(new Promise(() => {}));
  await sendThreadMessage(place, "agent", "Hi");
}
it.each(["socket", "host"] as const)(
  "checks ownership and prompt on the %s relay before native cancellation",
  async (via) => {
    await startLocal();
    const receive = (data: typeof frame & { by_user_id: string }) =>
      via === "host" ? host.receive(data) : dispatchRealtimeExtra(data);
    const valid = { ...frame, by_user_id: "me" };
    receive({ ...valid, message_id: "old" });
    receive({ ...valid, message_id: "" });
    receive({ ...valid, by_user_id: "other" });
    receive({ ...valid, thread_id: "wrong" });
    await vi.waitFor(() =>
      expect(Object.values(useThreadStore.getState().threads.t.live)[0]?.invocationId).toBe("run"),
    );
    expect(host.start).toHaveBeenCalledWith(
      expect.objectContaining({
        channelId: place.channelId,
        conversationId: place.threadId,
        threadPromptId: prompt.id,
        originDeviceId: "device_here",
      }),
    );
    expect(host.cancel).not.toHaveBeenCalled();
    receive(valid);
    receive(valid);
    expect(host.cancel).toHaveBeenCalledExactlyOnceWith("run");
  },
);
it("waits for host registration before submitting the first checkpoint", async () => {
  let registered!: () => void;
  host.connection.mockReturnValue("desktop");
  host.hold.mockReturnValueOnce(new Promise<void>((resolve) => (registered = resolve)));
  host.store.mockReturnValueOnce(new Promise(() => {}));
  await startLocal();
  await vi.waitFor(() => expect(host.hold).toHaveBeenCalledWith(place, "run"));
  expect(host.store).not.toHaveBeenCalled();
  registered();
  await vi.waitFor(() =>
    expect(host.store).toHaveBeenCalledWith(
      place,
      expect.objectContaining({ reply_to: "prompt" }),
      undefined,
    ),
  );
});

it("retains a local stop before the CLI has finished starting", async () => {
  await startLocal();
  stopThreadTurn(place, "old");
  stopThreadTurn(place, "prompt");
  await vi.waitFor(() => expect(host.cancel).toHaveBeenCalledExactlyOnceWith("run"));
  expect(host.send).not.toHaveBeenCalled();
});

it("refuses a delayed stop after an account switch, even if the request names the original sender", async () => {
  await startLocal();
  await vi.waitFor(() =>
    expect(Object.values(useThreadStore.getState().threads.t.live)[0]?.invocationId).toBe("run"),
  );
  useUserStore.setState({ accountId: "other" });
  host.receive({ ...frame, by_user_id: "me" });
  host.receive({ ...frame, by_user_id: "other" });
  stopThreadTurn(place, "prompt");
  expect(host.cancel).not.toHaveBeenCalled();
  expect(host.send).not.toHaveBeenCalled();
});

it("only steers the exact private turn on this desktop connection", async () => {
  await startLocal();
  const target = () => queuedSteeringTarget(place, "run", "me");
  await vi.waitFor(() =>
    expect(target()).toMatchObject({ connection_id: "desktop", message_id: "prompt" }),
  );
  for (const key of Object.keys(place)) {
    expect(queuedSteeringTarget({ ...place, [key]: "other" }, "run", "me")).toBeUndefined();
  }
  expect(queuedSteeringTarget(place, "later", "me")).toBeUndefined();
  expect(queuedSteeringTarget(place, "run", "other")).toBeUndefined();
  host.connection.mockReturnValue("desktop");
  expect(target()).toBeUndefined();
  host.connection.mockReturnValue(null);
  setRealtimeConnectionId("later");
  expect(target()).toBeUndefined();
});
