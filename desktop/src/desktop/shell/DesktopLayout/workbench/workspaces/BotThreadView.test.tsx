import { finished, writing } from "@/tests/bot_events";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useHostsStore } from "@/features/account/devices/remote_control";
import type { HostStreamEvent } from "@misty/work/host/host_types";
import {
  defaultBotCard,
  useBotsStore,
  useSessionRegistry,
  type StoredBotRecord,
} from "@/features/sessions";
import { useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import { useBotControllerStore } from "./bot_controller";
import { BotThreadView } from "./BotThreadView";

const mocks = vi.hoisted(() => ({
  hostRemoteTurnStart: vi.fn(),
  hostRemoteTurnAnswer: vi.fn(),
  hostStopTurn: vi.fn(),
  hostSteerTurn: vi.fn(),
  hostSubscribe: vi.fn(),
  hostEnvironmentGet: vi.fn(),
  hostProvidersProbe: vi.fn(),
  listDevices: vi.fn(),
  listJobs: vi.fn(),
  createJob: vi.fn(),
  stopJob: vi.fn(),
  listQuestions: vi.fn(),
  listQueuedMessages: vi.fn(),
  listTurns: vi.fn(),
  invoke: vi.fn(),
  notify: vi.fn(),
  streamHandlers: new Map<
    string,
    { onData: (ev: HostStreamEvent) => void; onClose?: (reason: string) => void }
  >(),
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

vi.mock("@/native/invoke", () => ({
  invoke: mocks.invoke,
}));

vi.mock("@/features/account/devices/host_transport", () => ({
  hostRemoteTurnStart: mocks.hostRemoteTurnStart,
  hostRemoteTurnAnswer: mocks.hostRemoteTurnAnswer,
  hostStopTurn: mocks.hostStopTurn,
  hostSubscribe: mocks.hostSubscribe,
  hostEnvironmentGet: mocks.hostEnvironmentGet,
  hostProvidersProbe: mocks.hostProvidersProbe,
}));

vi.mock("@misty/work/host/host_requests", async (original) => ({
  ...(await original<object>()),
  hostRemoteTurnStart: mocks.hostRemoteTurnStart,
  hostRemoteTurnAnswer: mocks.hostRemoteTurnAnswer,
  hostStopTurn: mocks.hostStopTurn,
  hostSteerTurn: mocks.hostSteerTurn,
  hostSubscribe: mocks.hostSubscribe,
  hostEnvironmentGet: mocks.hostEnvironmentGet,
  hostProvidersProbe: mocks.hostProvidersProbe,
}));

vi.mock("@misty/work/devices/device_trust_api", () => ({
  createDeviceTrustApi: () => ({
    listDevices: mocks.listDevices,
  }),
}));

vi.mock("@misty/work/bots/bot_jobs_api", () => ({
  createBotJobsApi: () => ({
    listJobs: mocks.listJobs,
    createJob: mocks.createJob,
    stopJob: mocks.stopJob,
    listQuestions: mocks.listQuestions,
    getDailyUsage: vi.fn().mockResolvedValue([]),
    listAuditLog: vi.fn().mockResolvedValue([]),
  }),
}));

vi.mock("@misty/work/host/queued_messages", async (original) => ({
  ...(await original<object>()),
  listQueuedMessages: mocks.listQueuedMessages,
}));

vi.mock("@misty/work/conversation/conversations_api", async (original) => ({
  ...(await original<object>()),
  listTurns: mocks.listTurns,
}));

vi.mock("./WorkComposerControls", () => ({
  useWorkComposerControls: () => ({
    items: [],
    deviceControl: null,
    deviceReadiness: { canSend: true, selectedDeviceId: "dev_mac", label: "MacBook" },
  }),
}));

vi.mock("@/features/agents/work_screens", () => import("@/features/agents"));
vi.mock("@/features/agents", async () =>
  (await import("@/tests/mocks/BotThreadMocks")).agentsMock(),
);

vi.mock("@/features/agents/conversations/view/AgentConversationTranscript", async () =>
  (await import("@/tests/mocks/BotThreadMocks")).transcriptMock(),
);

function makeBot(overrides: Partial<StoredBotRecord> = {}): StoredBotRecord {
  return {
    botId: overrides.botId ?? "bot_ops",
    account: overrides.account ?? "acc_1",
    name: overrides.name ?? "Ops Bot",
    avatar: null,
    deviceId: overrides.deviceId ?? "dev_mac",
    deviceName: overrides.deviceName ?? "MacBook",
    locationOverride: null,
    provider: overrides.provider ?? "claude",
    model: overrides.model ?? "claude-opus-4-6",
    instructions: overrides.instructions ?? "",
    sessionId: overrides.sessionId ?? "sess_bot_ops",
    archived: false,
    createdAt: 100,
    updatedAt: 100,
    default_device_id: overrides.default_device_id ?? "dev_mac",
    usual_space_id: "space_1",
    permission_mode: "ask",
    daily_minutes_limit: 60,
    daily_usd_limit_cents: 0,
    card_version: 1,
    card: defaultBotCard({ job: "Check deployments" }),
    card_signature: "sig_1",
    signed_by_device_id: "dev_mac",
    signed_at: "2026-12-23T00:00:00Z",
    requires_reconfirm: false,
    disabled_at: null,
    revision: 1,
    ...overrides,
  };
}

describe("BotThreadView", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.streamHandlers.clear();
    useBotControllerStore.getState().resetAll();
    useTurnItemsStore.setState({ byRun: {} });
    useBotsStore.setState({ account: "acc_1", botsById: {}, signedById: {}, hydrated: true });
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
    useHostsStore.setState({
      devices: [],
      loaded: true,
      load: vi.fn().mockResolvedValue([]),
    });
    mocks.listDevices.mockResolvedValue([
      {
        device_id: "dev_mac",
        name: "MacBook",
        platform: "macos",
        main: true,
        remote_control: true,
        online: true,
        host_online: true,
        confirmed_at: "2026-12-01T00:00:00Z",
        confirmed_by_device_id: "dev_mac",
        user_present_jkt: "j1",
        background_jkt: "j2",
        capabilities: {
          providers: { claude: { installed: true, signed_in: true } },
          workspace_ids: [],
          browser_available: true,
          command_lock: "macos_seatbelt",
          biometric_step_up: true,
          misty_version: "1.0.0",
          supported_ops: [],
        },
        revoked_at: null,
        last_seen_at: "2026-12-23T00:00:00Z",
      },
    ]);
    mocks.listJobs.mockResolvedValue([]);
    mocks.createJob.mockResolvedValue({ id: "job_1", bot_id: "bot_ops" });
    mocks.stopJob.mockResolvedValue({ id: "job_1", bot_id: "bot_ops" });
    mocks.listQuestions.mockResolvedValue([]);
    mocks.listQueuedMessages.mockResolvedValue([]);
    mocks.listTurns.mockResolvedValue({ turns: [], change: 0, hasMore: false });
    mocks.hostEnvironmentGet.mockResolvedValue({
      root: "/srv/ops",
      sandboxProfile: "default",
      approvalPolicy: "supervised",
    });
    mocks.hostProvidersProbe.mockResolvedValue({
      providers: [{ id: "claude", installed: true, authState: "signed_in" }],
    });
    mocks.hostSubscribe.mockImplementation(async (hostId, handlers) => {
      mocks.streamHandlers.set(hostId, handlers);
      return {
        initial: { status: {}, runs: {}, terminals: [] },
        streamId: `stream_${hostId}`,
        close: () => {
          mocks.streamHandlers.delete(hostId);
        },
      };
    });
    mocks.hostRemoteTurnAnswer.mockResolvedValue({ ok: true });
  });

  afterEach(() => {
    cleanup();
  });

  it("streams structured events, handles inline approval, and keeps composer usable while working", async () => {
    const bot = makeBot();
    useBotsStore.setState({ botsById: { [bot.botId]: bot } });
    useSessionRegistry.getState().upsertSession({
      sessionId: bot.sessionId,
      account: bot.account,
      workspaceId: `bot:${bot.botId}`,
      workspaceName: bot.name,
      checkoutId: "bot",
      activeDeviceId: "dev_mac",
      activeDeviceName: "MacBook",
      agentName: bot.name,
      provider: bot.provider,
      model: bot.model,
      status: "idle",
      statusDetail: "",
    });

    mocks.hostRemoteTurnStart.mockImplementation(async (_hostId, params) => ({
      accepted: true,
      session: params.session,
      run_id: params.run_id,
      request_id: params.request_id,
      outcome: "accepted",
      raw: "SHOULD_NEVER_BE_SHOWN_AS_COMPLETED_ANSWER",
    }));

    render(<BotThreadView botId={bot.botId} />);

    expect(screen.getByTestId("misty-composer")).toBeTruthy();
    await waitFor(() => {
      expect(mocks.hostSubscribe).toHaveBeenCalledWith("dev_mac", expect.any(Object));
    });

    fireEvent.change(screen.getByLabelText("Bot composer"), {
      target: { value: "Check Orbit deployments" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send composer" }));

    await waitFor(() => {
      expect(mocks.hostRemoteTurnStart).toHaveBeenCalledTimes(1);
    });

    const activeRun = useBotControllerStore.getState().threadsByBotId[bot.botId]?.runs[0];
    expect(activeRun?.status).toBe("accepted");
    expect(screen.queryByText(/SHOULD_NEVER_BE_SHOWN_AS_COMPLETED_ANSWER/)).toBeNull();
    // Composer remains ENABLED while working!
    expect((screen.getByLabelText("Bot composer") as HTMLInputElement).disabled).toBe(false);

    const handler = mocks.streamHandlers.get("dev_mac");
    act(() => {
      handler?.onData(writing(bot.sessionId, "Checking Orbit..."));
    });

    await waitFor(() => {
      expect(screen.getByText("Checking Orbit...")).toBeTruthy();
    });

    act(() => {
      handler?.onData({
        event: "engine.gate",
        session: bot.sessionId,
        run_id: activeRun!.run.id,
        request_id: "apr_deploy_1",
        gate: { tool: "bash", summary: "Run kubectl get pods" },
      });
    });

    await waitFor(() => {
      expect(screen.getByTestId("inline-approval-apr_deploy_1")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Approve once" }));
    await waitFor(() => {
      expect(mocks.hostRemoteTurnAnswer).toHaveBeenCalledWith("dev_mac", {
        session: bot.sessionId,
        request_id: "apr_deploy_1",
        answer: { kind: "approval", answer: { decision: "allow_once" } },
      });
    });

    act(() => {
      finished(bot.sessionId, activeRun!.run.id, "All pods healthy.").forEach((event) =>
        handler?.onData(event),
      );
    });

    await waitFor(() => {
      expect(screen.getByText("All pods healthy.")).toBeTruthy();
    });
    expect(useBotControllerStore.getState().threadsByBotId[bot.botId]?.runs[0]?.status).toBe(
      "completed",
    );
  });

  it("renders BotCodeReviewCard inside BotThreadView when a job report contains code review metadata", async () => {
    const bot = makeBot();
    useBotsStore.setState({ botsById: { [bot.botId]: bot } });
    mocks.listJobs.mockResolvedValue([
      {
        id: "job_review_1",
        bot_id: bot.botId,
        session_id: bot.sessionId,
        device_id: "dev_mac",
        queue_entry_id: "",
        state: "completed",
        card_version: 1,
        title: "Fix retry backoff",
        plan: [],
        done_when: [],
        recorded_facts: [],
        taint_private: false,
        taint_outside: false,
        taint_sources: [],
        working_seconds: 30,
        cost_cents: 10,
        stuck_turns: 0,
        parent_job_id: "",
        origin_kind: "user",
        origin_bot_id: "",
        stop_reason: "",
        started_at: "2026-12-23T10:00:00Z",
        last_heartbeat_at: null,
        finished_at: "2026-12-23T10:00:30Z",
        created_at: "2026-12-23T10:00:00Z",
        updated_at: "2026-12-23T10:00:30Z",
        report: {
          done: "Updated retry backoff on feature branch.",
          proof: [
            {
              at: "2026-12-23T10:00:25Z",
              kind: "test",
              summary: "vitest run",
              exit_code: 0,
              passed: true,
            },
          ],
          code_review: {
            branch: "feat/retry-backoff",
            patch: [
              "diff --git a/src/retry.ts b/src/retry.ts",
              "--- a/src/retry.ts",
              "+++ b/src/retry.ts",
              "@@ -1,1 +1,2 @@",
              " export const retries = 3;",
              "+export const backoffMs = 250;",
            ].join("\n"),
          },
          skipped: [],
          needs_you: [],
          working_seconds: 30,
          cost_cents: 10,
        },
      },
    ]);
    mocks.hostRemoteTurnStart.mockResolvedValue({
      accepted: true,
      session: bot.sessionId,
      run_id: "brun_push",
      request_id: "req_push",
    });

    render(<BotThreadView botId={bot.botId} />);

    const reviewCard = await screen.findByTestId("bot-code-review-job_review_1");
    expect(reviewCard.textContent).toContain("feat/retry-backoff");
    expect(reviewCard.textContent).toContain("Tests passed");

    fireEvent.click(screen.getByRole("button", { name: "Push branch" }));
    await waitFor(() => {
      expect(mocks.hostRemoteTurnStart).toHaveBeenCalledWith(
        "dev_mac",
        expect.objectContaining({
          prompt: expect.stringContaining("feat/retry-backoff"),
        }),
      );
    });
  });
});
