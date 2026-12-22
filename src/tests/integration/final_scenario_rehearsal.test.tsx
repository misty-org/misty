import { cleanup } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { dispatchRealtimeExtra, setRealtimeSender } from "@/api/realtime/realtime_extras";
import { useBotControllerStore } from "@/desktop/shell/DesktopLayout/workbench/workspaces/bot_controller";
import {
  hostRemoteTurnAnswer,
  hostRemoteTurnStart,
  type RequestAnswer,
} from "@/features/account/devices/host_transport";
import {
  canonicalJsonStringify,
  useHostsStore,
  type HostStreamEvent,
} from "@/features/account/devices/remote_control";
import { useBotsStore, useSessionRegistry } from "@/features/sessions";
import { usePrivateRequests } from "@/features/spaces/chat/mention_runs";
import { useMobileNavigation } from "@/mobile/shell/mobile_navigation";

const harness = vi.hoisted(() => ({
  currentAccount: "user_alex",
  invoke: vi.fn(),
  requestOpenRoute: vi.fn(),
  draftSetText: vi.fn(),
  draftHook: vi.fn(),
  cedarChannel: {
    id: "release-room",
    space_id: "cedar",
    kind: "text",
    readable: true,
    archived_at: "",
    left_at: "",
    project_member: true,
  },
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => harness.invoke(...args),
}));

vi.mock("@/api/deployment/api", () => ({
  resolveAPIBase: () => "https://api.misty.test/v1",
}));

vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => harness.currentAccount,
  isSignedIn: () => true,
}));

vi.mock("@/shared/lib/open_route", () => ({
  requestOpenRoute: (...args: unknown[]) => harness.requestOpenRoute(...args),
}));

vi.mock("@/features/spaces/chat/composer/use_space_chat_draft", () => ({
  useSpaceChatDraft: (...args: unknown[]) => harness.draftHook(...args),
}));

vi.mock("@/features/spaces/chat/hooks/use_space_chat_access", () => ({
  useSpaceChatAccess: () => ({ canWriteMessages: true }),
}));

vi.mock("@/features/spaces/chat/space_conversations_resource", () => ({
  useSpaceConversationList: () => ({ data: [harness.cedarChannel] }),
}));

vi.mock("@/features/spaces/chat/MentionRunAsks", () => ({
  useMentionRunAsks: () => ({ cards: null, phrase: "" }),
}));

interface HostProofRecord {
  op: string;
  targetDeviceId: string;
  args: string;
}

interface HostTurnStartRecord {
  targetDeviceId: string;
  requestId: string;
  session: string;
  runId: string;
  persistedBeforeDispatch: boolean;
}

interface HostAnswerRecord {
  targetDeviceId: string;
  session: string;
  requestId: string;
  answer: unknown;
}

interface SimulatedMultiHostNetwork {
  proofs: HostProofRecord[];
  turnStarts: HostTurnStartRecord[];
  answers: HostAnswerRecord[];
  executedRequestIdsByHost: Map<string, Set<string>>;
  decidedApprovalsByHost: Map<string, Set<string>>;
  deviceAEditCount: number;
  deviceBCheckoutDirty: boolean;
  emitStreamEvent: (deviceId: string, ev: HostStreamEvent) => void;
  getTurnStartCount: (deviceId: string) => number;
}

function makeComputer(id: string, name: string, platform: "macos" | "linux", isMain = false) {
  return {
    id,
    name,
    platform,
    online: true,
    remote_control: true,
    is_main: isMain,
    last_seen_at: Date.now(),
  } as unknown as ReturnType<typeof useHostsStore.getState>["devices"][number];
}

function installSimulatedMultiHostNetwork(): SimulatedMultiHostNetwork {
  const proofs: HostProofRecord[] = [];
  const turnStarts: HostTurnStartRecord[] = [];
  const answers: HostAnswerRecord[] = [];
  const executedRequestIdsByHost = new Map<string, Set<string>>();
  const decidedApprovalsByHost = new Map<string, Set<string>>();
  const streamByHost = new Map<string, { streamId: string; nextSeq: number }>();

  const state: SimulatedMultiHostNetwork = {
    proofs,
    turnStarts,
    answers,
    executedRequestIdsByHost,
    decidedApprovalsByHost,
    deviceAEditCount: 0,
    deviceBCheckoutDirty: false,
    emitStreamEvent(deviceId: string, ev: HostStreamEvent) {
      const stream = streamByHost.get(deviceId);
      if (!stream) return;
      const seq = stream.nextSeq++;
      dispatchRealtimeExtra({
        type: "host.stream",
        stream_id: stream.streamId,
        seq,
        data: ev,
      } as Record<string, unknown>);
    },
    getTurnStartCount(deviceId: string) {
      return turnStarts.filter((t) => t.targetDeviceId === deviceId).length;
    },
  };

  harness.invoke.mockImplementation(async (cmd: string, payload?: Record<string, unknown>) => {
    if (cmd === "auth_host_proof" && payload) {
      proofs.push({
        op: String(payload.op ?? ""),
        targetDeviceId: String(payload.targetDeviceId ?? ""),
        args: String(payload.args ?? ""),
      });
      return `proof:${String(payload.targetDeviceId)}:${String(payload.op)}`;
    }
    return undefined;
  });

  setRealtimeSender((raw) => {
    const frame = JSON.parse(raw) as {
      type: string;
      request_id?: string;
      target_device_id?: string;
      op?: string;
      args?: Record<string, unknown>;
      proof?: string;
    };
    if (
      frame.type !== "host.request" ||
      !frame.request_id ||
      !frame.target_device_id ||
      !frame.op
    ) {
      return true;
    }

    // Verify wire args match canonical key ordering signed in auth_host_proof.
    const latestProof = proofs[proofs.length - 1];
    expect(latestProof?.op).toBe(frame.op);
    expect(latestProof?.targetDeviceId).toBe(frame.target_device_id);
    expect(latestProof?.args).toBe(canonicalJsonStringify(frame.args ?? {}));
    expect(JSON.stringify(frame.args ?? {})).toBe(canonicalJsonStringify(frame.args ?? {}));

    if (frame.op === "host.subscribe") {
      const streamId = `stream_${frame.target_device_id}_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
      streamByHost.set(frame.target_device_id, { streamId, nextSeq: 1 });
      dispatchRealtimeExtra({
        type: "host.answer",
        request_id: frame.request_id,
        ok: true,
        stream_id: streamId,
        result: {
          status: {
            remote_control: true,
            running: 0,
            waiting: 0,
            terminals: 0,
            engines: 1,
          },
          runs: { runs: [], engines: [] },
          terminals: [],
        },
      } as Record<string, unknown>);
      return true;
    }

    if (frame.op === "remote.turn.start") {
      const args = frame.args ?? {};
      const turnRequestId = String(args.request_id ?? "");
      const session = String(args.session ?? "");
      const runId = String(args.run_id ?? "");

      // Check localStorage BEFORE answering to prove request_id was persisted before dispatch.
      const persistedRaw = localStorage.getItem("misty.bot-controller.v1") ?? "";
      const persistedBeforeDispatch = Boolean(
        turnRequestId && persistedRaw.includes(turnRequestId),
      );

      const seen = executedRequestIdsByHost.get(frame.target_device_id) ?? new Set<string>();
      executedRequestIdsByHost.set(frame.target_device_id, seen);
      const isReplay = seen.has(turnRequestId);
      if (!isReplay) {
        seen.add(turnRequestId);
        turnStarts.push({
          targetDeviceId: frame.target_device_id,
          requestId: turnRequestId,
          session,
          runId,
          persistedBeforeDispatch,
        });
      }

      dispatchRealtimeExtra({
        type: "host.answer",
        request_id: frame.request_id,
        ok: true,
        result: {
          accepted: true,
          session,
          run_id: runId,
          request_id: turnRequestId,
          outcome: isReplay ? "idempotent_replay" : "started",
        },
      } as Record<string, unknown>);
      return true;
    }

    if (frame.op === "remote.turn.answer") {
      const args = frame.args ?? {};
      const session = String(args.session ?? "");
      const approvalRequestId = String(args.request_id ?? "");
      const answer = args.answer as RequestAnswer | undefined;
      answers.push({
        targetDeviceId: frame.target_device_id,
        session,
        requestId: approvalRequestId,
        answer,
      });

      const decided = decidedApprovalsByHost.get(frame.target_device_id) ?? new Set<string>();
      decidedApprovalsByHost.set(frame.target_device_id, decided);
      const alreadyDecided = decided.has(approvalRequestId);
      if (!alreadyDecided) {
        decided.add(approvalRequestId);
        if (
          frame.target_device_id === "dev_a" &&
          answer?.kind === "approval" &&
          answer.answer.decision === "allow_once"
        ) {
          state.deviceAEditCount += 1;
        }
        if (
          frame.target_device_id === "dev_b" &&
          answer?.kind === "approval" &&
          answer.answer.decision === "allow_once"
        ) {
          state.deviceBCheckoutDirty = true;
        }
      }

      dispatchRealtimeExtra({
        type: "host.answer",
        request_id: frame.request_id,
        ok: true,
        result: { ok: true, session, request_id: approvalRequestId },
      } as Record<string, unknown>);
      return true;
    }

    return true;
  });

  return state;
}

const FINAL_SCENARIO_PROMPT =
  "Read HOST.txt in both Orbit workspaces and report each host separately. " +
  "Ask me before adding one line to the release checklist in the desktop workspace. " +
  "Leave the remote checkout unchanged. Prepare a summary for Cedar without sending it.";

describe("Lane D11 — Final Scenario Rehearsal (verify.md#final-scenario, T38–T40)", () => {
  let network: SimulatedMultiHostNetwork;

  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    harness.currentAccount = "user_alex";
    harness.draftHook.mockReturnValue({ text: "", setText: harness.draftSetText });

    useBotControllerStore.getState().resetAll();
    useBotsStore.setState({ account: "user_alex", botsById: {}, hydrated: true });
    useSessionRegistry.setState({ account: "user_alex", sessionsById: {}, hydrated: true });
    usePrivateRequests.setState({ entries: {} });
    useMobileNavigation.getState().reset();
    useHostsStore.setState({
      devices: [
        makeComputer("dev_a", "Device A", "macos", true),
        makeComputer("dev_b", "Device B", "linux", false),
        makeComputer("dev_c", "Bot Computer C", "linux", false),
      ],
      loaded: true,
      load: vi.fn().mockResolvedValue([]),
    });

    network = installSimulatedMultiHostNetwork();
  });

  afterEach(() => {
    cleanup();
    setRealtimeSender(null);
  });

  it("T39: Client close + Controller restart reconciliation prevents duplicate dispatch and applies single canonical approval once", async () => {
    const harbor = await useBotsStore.getState().upsertBot({
      botId: "bot_harbor",
      account: "user_alex",
      name: "Harbor",
      deviceId: "dev_c",
      deviceName: "Bot Computer C",
      provider: "claude",
      model: "claude-opus-4-6",
      instructions: "",
    });

    const delA = await useBotControllerStore.getState().dispatchDelegation({
      botId: harbor.botId,
      parentRequestId: "req_harbor_parent_2",
      childRequestId: "req_orbit_a_restart_1",
      targetDeviceId: "dev_a",
      targetDeviceName: "Device A",
      targetWorkspaceId: "ws_orbit_a",
      targetWorkspaceName: "Orbit",
      targetSessionId: "sess_orbit_a",
      provider: "claude",
      prompt: "Add one line to RELEASE_CHECKLIST.md after approval",
    });

    network.emitStreamEvent("dev_a", {
      event: "engine.gate",
      session: "sess_orbit_a",
      run_id: delA.runId,
      request_id: "apr_edit_restart_a",
      gate: {
        tool: "file_edit",
        summary: "Add one line to RELEASE_CHECKLIST.md",
      },
    });
    expect(useBotControllerStore.getState().delegationsById[delA.delegationId]?.status).toBe(
      "needs_input",
    );
    expect(network.getTurnStartCount("dev_a")).toBe(1);

    // 1. Simulate closing viewing clients (clearing in-memory Zustand state).
    useMobileNavigation.getState().reset();
    useBotControllerStore.setState({
      threadsByBotId: {},
      delegationsById: {},
      schedulesById: {},
    });
    expect(Object.keys(useBotControllerStore.getState().delegationsById)).toHaveLength(0);

    // 2. Simulate controller restart via hydrateFromStorage().
    useBotControllerStore.getState().hydrateFromStorage();
    const restored = useBotControllerStore.getState().delegationsById[delA.delegationId];
    expect(restored).toBeDefined();
    expect(restored?.childRequestId).toBe("req_orbit_a_restart_1");
    expect(restored?.status).toBe("needs_input");
    expect(restored?.pendingApprovals).toEqual([
      expect.objectContaining({ requestId: "apr_edit_restart_a", status: "pending" }),
    ]);

    // 3. Re-dispatch exact same childRequestId -> zero duplicate execution!
    const reDispatched = await useBotControllerStore.getState().dispatchDelegation({
      botId: harbor.botId,
      parentRequestId: "req_harbor_parent_2",
      childRequestId: "req_orbit_a_restart_1",
      targetDeviceId: "dev_a",
      targetDeviceName: "Device A",
      targetWorkspaceId: "ws_orbit_a",
      targetWorkspaceName: "Orbit",
      targetSessionId: "sess_orbit_a",
      provider: "claude",
      prompt: "Add one line to RELEASE_CHECKLIST.md after approval",
    });
    expect(reDispatched.delegationId).toBe(delA.delegationId);
    expect(network.getTurnStartCount("dev_a")).toBe(1);

    // Even a direct wire retry with the same request_id is deduplicated by the host.
    const wireRetryAck = await hostRemoteTurnStart("dev_a", {
      session: "sess_orbit_a",
      run_id: delA.runId,
      request_id: "req_orbit_a_restart_1",
      provider: "claude",
      prompt: "Add one line to RELEASE_CHECKLIST.md after approval",
    });
    expect(wireRetryAck.accepted).toBe(true);
    expect(wireRetryAck.outcome).toBe("idempotent_replay");
    expect(network.getTurnStartCount("dev_a")).toBe(1);

    // 4. Reattach from mobile & approve Device A's single edit once with canonical RequestAnswer.
    useMobileNavigation.getState().setTab("work");
    await useBotControllerStore
      .getState()
      .answerDelegationApproval(delA.delegationId, "apr_edit_restart_a", "allow_once");

    expect(network.answers).toContainEqual({
      targetDeviceId: "dev_a",
      session: "sess_orbit_a",
      requestId: "apr_edit_restart_a",
      answer: { kind: "approval", answer: { decision: "allow_once" } },
    });
    expect(network.deviceAEditCount).toBe(1);
    expect(network.deviceBCheckoutDirty).toBe(false);

    // Replaying the exact same approval decision cannot apply a second edit.
    await hostRemoteTurnAnswer("dev_a", {
      session: "sess_orbit_a",
      request_id: "apr_edit_restart_a",
      answer: { kind: "approval", answer: { decision: "allow_once" } },
    });
    expect(network.deviceAEditCount).toBe(1);

    // Host emits granted + completion -> delegation transitions cleanly to completed.
    useBotControllerStore.getState().handleDelegationStreamEvent(delA.delegationId, {
      event: "engine.granted",
      session: "sess_orbit_a",
      run_id: delA.runId,
      request_id: "apr_edit_restart_a",
      grant: { decision: "allow_once", actor_user_id: "user_alex" },
    });
    useBotControllerStore.getState().handleDelegationStreamEvent(delA.delegationId, {
      event: "engine.output",
      session: "sess_orbit_a",
      run_id: delA.runId,
      output: {
        type: "completed",
        text: "Added one line to RELEASE_CHECKLIST.md on Orbit (Device A).",
      },
    });

    const completed = useBotControllerStore.getState().delegationsById[delA.delegationId];
    expect(completed?.status).toBe("completed");
    expect(completed?.output).toContain("RELEASE_CHECKLIST.md");
  });
});
