import { finished, said } from "@/tests/bot_events";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useHostsStore } from "@/features/account/devices/remote_control";
import type { HostStreamEvent } from "@misty/work/host/host_types";
import { useBotsStore, useSessionRegistry, type BotRecord } from "@/features/sessions";
import type { HostScheduledRun } from "@misty/work/host/host_types";
import { discoverBotCatalog } from "./bot_catalog";
import { useBotControllerStore } from "./bot_controller";

const mocks = vi.hoisted(() => ({
  hostRemoteTurnStart: vi.fn(),
  hostRemoteTurnAnswer: vi.fn(),
  hostStopTurn: vi.fn(),
  hostSubscribe: vi.fn(),
  streamHandlers: new Map<
    string,
    Array<{ onData: (ev: HostStreamEvent) => void; onClose?: (reason: string) => void }>
  >(),
}));

vi.mock("@/features/account/devices/host_transport", () => ({
  hostRemoteTurnStart: mocks.hostRemoteTurnStart,
  hostRemoteTurnAnswer: mocks.hostRemoteTurnAnswer,
  hostStopTurn: mocks.hostStopTurn,
  hostSubscribe: mocks.hostSubscribe,
}));
vi.mock("@misty/work/host/host_requests", async (original) => ({
  ...(await original<object>()),
  hostRemoteTurnStart: mocks.hostRemoteTurnStart,
  hostRemoteTurnAnswer: mocks.hostRemoteTurnAnswer,
  hostStopTurn: mocks.hostStopTurn,
  hostSubscribe: mocks.hostSubscribe,
}));
vi.mock("@misty/work/host/app_requests", async (original) => ({
  ...(await original<object>()),
  askApp: vi.fn(async () => ({ folder: "/work/orbit" })),
}));

function makeHost(id: string, name: string, online = true, remote_control = true) {
  return {
    id,
    name,
    platform: "linux",
    kind: "computer",
    online,
    remote_control,
    is_main: false,
    last_seen_at: Date.now(),
  } as unknown as ReturnType<typeof useHostsStore.getState>["devices"][number];
}

describe("bot_controller", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.streamHandlers.clear();
    useBotControllerStore.getState().resetAll();
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
    useHostsStore.setState({
      devices: [
        makeHost("dev-a", "Device A", true, true),
        makeHost("dev-b", "Device B", true, true),
      ],
      loaded: true,
      load: vi.fn().mockResolvedValue([]),
    });

    mocks.hostSubscribe.mockImplementation(async (hostId, handlers) => {
      const list = mocks.streamHandlers.get(hostId) ?? [];
      list.push(handlers);
      mocks.streamHandlers.set(hostId, list);
      return {
        initial: { status: {}, runs: {}, terminals: [] },
        streamId: `stream_${hostId}_${list.length}`,
        close: () => {
          const cur = mocks.streamHandlers.get(hostId) ?? [];
          mocks.streamHandlers.set(
            hostId,
            cur.filter((h) => h !== handlers),
          );
        },
      };
    });

    mocks.hostRemoteTurnStart.mockImplementation(async (_hostId, params) => ({
      accepted: true,
      session: params.session,
      run_id: params.run_id,
      request_id: params.request_id,
    }));
    mocks.hostRemoteTurnAnswer.mockResolvedValue({ ok: true });
    mocks.hostStopTurn.mockResolvedValue({ ok: true });
  });

  it("discovers account-wide catalog preserving distinct IDs for same-named workspaces and labeling shell-only targets separately", () => {
    useSessionRegistry.getState().upsertSession({
      sessionId: "sess_orbit_a",
      account: "acc_1",
      workspaceId: "ORBIT-A",
      workspaceName: "Orbit",
      checkoutId: "main",
      activeDeviceId: "dev-a",
      activeDeviceName: "Device A",
      agentName: "Orbit Agent A",
      provider: "claude",
      model: "claude-opus-4-6",
      status: "working",
      statusDetail: "",
    });

    const catalog = discoverBotCatalog({
      account: "acc_1",
      botId: "bot_1",
      syncedWorkspaces: [
        { workspaceId: "ORBIT-A", name: "Orbit", deviceId: "dev-a", deviceName: "Device A" },
        { workspaceId: "ORBIT-B", name: "Orbit", deviceId: "dev-b", deviceName: "Device B" },
      ],
    });

    expect(catalog.workspaces).toHaveLength(2);
    expect(catalog.workspaces.map((w) => w.workspaceId)).toEqual(["ORBIT-A", "ORBIT-B"]);
    expect(catalog.workspaces.map((w) => w.label)).toEqual([
      "Orbit (Device A)",
      "Orbit (Device B)",
    ]);
    expect(catalog.devices).toHaveLength(2);
    expect(catalog.sessions).toHaveLength(1);
  });

  it("delegates independently to ORBIT-A and ORBIT-B, routes approve/deny to exact child workers, and restores across reopen", async () => {
    const store = useBotControllerStore.getState();

    const delA = await store.dispatchDelegation({
      botId: "bot_1",
      parentRequestId: "parent_req_1",
      childRequestId: "child_orbit_a",
      targetDeviceId: "dev-a",
      targetDeviceName: "Device A",
      targetWorkspaceId: "ORBIT-A",
      targetWorkspaceName: "Orbit",
      targetSessionId: "sess_a",
      provider: "claude",
      prompt: "Run tests on Orbit A",
    });

    const delB = await store.dispatchDelegation({
      botId: "bot_1",
      parentRequestId: "parent_req_1",
      childRequestId: "child_orbit_b",
      targetDeviceId: "dev-b",
      targetDeviceName: "Device B",
      targetWorkspaceId: "ORBIT-B",
      targetWorkspaceName: "Orbit",
      targetSessionId: "sess_b",
      provider: "claude",
      prompt: "Run tests on Orbit B",
    });

    // Idempotent re-dispatch with same childRequestId does not invoke hostRemoteTurnStart again.
    const dupA = await store.dispatchDelegation({
      botId: "bot_1",
      parentRequestId: "parent_req_1",
      childRequestId: "child_orbit_a",
      targetDeviceId: "dev-a",
      targetWorkspaceId: "ORBIT-A",
      targetWorkspaceName: "Orbit",
      targetSessionId: "sess_a",
      provider: "claude",
      prompt: "Run tests on Orbit A",
    });
    expect(dupA.delegationId).toBe(delA.delegationId);
    expect(mocks.hostRemoteTurnStart).toHaveBeenCalledTimes(2);

    // Both children ask for approval independently.
    mocks.streamHandlers.get("dev-a")?.[0]?.onData({
      event: "engine.gate",
      session: "sess_a",
      run_id: delA.runId,
      request_id: "apr_a",
      gate: { tool: "bash", summary: "Run vitest on A" },
    });
    mocks.streamHandlers.get("dev-b")?.[0]?.onData({
      event: "engine.gate",
      session: "sess_b",
      run_id: delB.runId,
      request_id: "apr_b",
      gate: { tool: "bash", summary: "Run vitest on B" },
    });

    expect(useBotControllerStore.getState().delegationsById[delA.delegationId]?.status).toBe(
      "needs_input",
    );
    expect(useBotControllerStore.getState().delegationsById[delB.delegationId]?.status).toBe(
      "needs_input",
    );

    // Approve A and deny B — each routes canonical RequestAnswer to its exact child worker only.
    await useBotControllerStore
      .getState()
      .answerDelegationApproval(delA.delegationId, "apr_a", "allow_once");
    await useBotControllerStore
      .getState()
      .answerDelegationApproval(delB.delegationId, "apr_b", "deny");

    expect(mocks.hostRemoteTurnAnswer).toHaveBeenCalledWith("dev-a", {
      session: "sess_a",
      request_id: "apr_a",
      answer: { kind: "approval", answer: { decision: "allow_once" } },
    });
    expect(mocks.hostRemoteTurnAnswer).toHaveBeenCalledWith("dev-b", {
      session: "sess_b",
      request_id: "apr_b",
      answer: { kind: "approval", answer: { decision: "deny" } },
    });

    // Denying B cancels only B; A remains running and completes cleanly.
    expect(useBotControllerStore.getState().delegationsById[delB.delegationId]?.status).toBe(
      "canceled",
    );
    expect(useBotControllerStore.getState().delegationsById[delA.delegationId]?.status).toBe(
      "running",
    );

    for (const event of finished("sess_a", delA.runId, "Orbit A: 42 passed")) {
      mocks.streamHandlers.get("dev-a")?.[0]?.onData(event);
    }

    expect(useBotControllerStore.getState().delegationsById[delA.delegationId]?.status).toBe(
      "completed",
    );
    expect(useBotControllerStore.getState().delegationsById[delA.delegationId]?.output).toBe(
      "Orbit A: 42 passed",
    );

    // Simulate client close/reopen by clearing in-memory state and hydrating from localStorage.
    useBotControllerStore.setState({ threadsByBotId: {}, delegationsById: {}, schedulesById: {} });
    useBotControllerStore.getState().hydrateFromStorage();

    const restoredA = useBotControllerStore.getState().delegationsById[delA.delegationId];
    const restoredB = useBotControllerStore.getState().delegationsById[delB.delegationId];
    expect(restoredA?.status).toBe("completed");
    expect(restoredA?.output).toBe("Orbit A: 42 passed");
    expect(restoredB?.status).toBe("canceled");
  });

  it("blocks offline/revoked Device B without fallback while sibling Device A still completes", async () => {
    useHostsStore.setState({
      devices: [
        makeHost("dev-a", "Device A", true, true),
        makeHost("dev-b", "Device B", false, false),
      ],
    });

    const delA = await useBotControllerStore.getState().dispatchDelegation({
      botId: "bot_1",
      parentRequestId: "parent_req_2",
      targetDeviceId: "dev-a",
      targetWorkspaceId: "ORBIT-A",
      targetWorkspaceName: "Orbit",
      targetSessionId: "sess_a",
      provider: "claude",
      prompt: "Check A",
    });

    const delB = await useBotControllerStore.getState().dispatchDelegation({
      botId: "bot_1",
      parentRequestId: "parent_req_2",
      targetDeviceId: "dev-b",
      targetWorkspaceId: "ORBIT-B",
      targetWorkspaceName: "Orbit",
      targetSessionId: "sess_b",
      provider: "claude",
      prompt: "Check B",
    });

    expect(delB.status).toBe("offline_blocked");
    expect(delB.error).toMatch(/Nothing was sent to another computer/);
    // hostRemoteTurnStart was called ONLY for dev-a, never falling back for dev-b!
    expect(mocks.hostRemoteTurnStart).toHaveBeenCalledTimes(1);
    expect(mocks.hostRemoteTurnStart).toHaveBeenCalledWith("dev-a", expect.any(Object));

    for (const event of finished("sess_a", delA.runId, "A done")) {
      mocks.streamHandlers.get("dev-a")?.[0]?.onData(event);
    }
    expect(useBotControllerStore.getState().delegationsById[delA.delegationId]?.status).toBe(
      "completed",
    );
  });

  it("keeps a delegated run going until its turn ends, not its first message", async () => {
    const run = await useBotControllerStore.getState().dispatchDelegation({
      botId: "bot_1",
      parentRequestId: "parent",
      targetDeviceId: "dev-a",
      targetWorkspaceId: "ws",
      targetWorkspaceName: "Orbit",
      targetSessionId: "sess_a",
      provider: "claude",
      prompt: "Fix it",
    });
    const now = () => useBotControllerStore.getState().delegationsById[run.delegationId];
    const send = mocks.streamHandlers.get("dev-a")![0]!.onData;
    send(said("sess_a", run.runId, "m0", "Looking first."));
    expect(now()?.status).toBe("running");
    finished("sess_a", run.runId, "Fixed.").forEach(send);
    expect(now()).toMatchObject({ status: "completed", output: "Fixed." });
  });

  it("shows a scheduled run once, in time order, and never ends the run in progress", () => {
    useBotsStore.setState({
      botsById: { bot_1: { botId: "bot_1", sessionId: "s", account: "acc_1" } as BotRecord },
    });
    const store = useBotControllerStore.getState();
    store.startBotRun(
      "bot_1",
      { id: "mine", owner_user_id: "acc_1", session_id: "s", prompt: "Hi" },
      "req",
    );
    const scheduled: HostScheduledRun = {
      occurrence_id: "sched_1:9",
      schedule_id: "sched_1",
      bot_id: "bot_1",
      run_id: "nightly",
      due_iso: "2026-01-01T09:00:00Z",
      prompt: "Check the build",
      outcome: "running",
      reply: "",
      started_at_ms: Date.parse("2026-01-01T09:00:00Z"),
    };
    store.showScheduledRuns("bot_1", [scheduled]);
    const done = { ...scheduled, outcome: "completed" as const, reply: "All green." };
    store.showScheduledRuns("bot_1", [done]);
    store.showScheduledRuns("bot_1", [done]);

    const thread = useBotControllerStore.getState().threadsByBotId.bot_1!;
    expect(thread.runs.map((r) => [r.run.id, r.status])).toEqual([
      ["nightly", "completed"],
      ["mine", "accepted"],
    ]);
    expect(thread.runs[0]!.events.map((e) => e.kind)).toEqual(["accepted", "completed"]);
    expect(thread.activeRunId).toBe("mine");
  });
});
