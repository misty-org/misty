import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { defaultBotCard, useSessionRegistry, type StoredBotRecord } from "@/features/sessions";
import { Refused } from "@misty/work/host/refused";
import { useBotControllerStore } from "./bot_controller";
import { useBotTurns } from "./use_bot_turns";

const mocks = vi.hoisted(() => ({
  hostRemoteTurnStart: vi.fn(),
  hostRemoteTurnAnswer: vi.fn(),
  hostStopTurn: vi.fn(),
  hostSteerTurn: vi.fn(),
  createJob: vi.fn(),
  stopJob: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

vi.mock("@/features/account/remote_devices", () => ({
  hostRemoteTurnStart: mocks.hostRemoteTurnStart,
  hostRemoteTurnAnswer: mocks.hostRemoteTurnAnswer,
  hostStopTurn: mocks.hostStopTurn,
}));

vi.mock("@misty/work/host/host_requests", async (original) => ({
  ...(await original<object>()),
  hostSteerTurn: mocks.hostSteerTurn,
}));

vi.mock("@misty/work/bots/bot_jobs_api", () => ({
  createBotJobsApi: () => ({
    createJob: mocks.createJob,
    stopJob: mocks.stopJob,
  }),
}));

const bot: StoredBotRecord = {
  botId: "bot_1",
  account: "acc_1",
  name: "Build Bot",
  avatar: null,
  deviceId: "dev_macbook",
  deviceName: "MacBook",
  locationOverride: null,
  provider: "claude",
  model: "",
  instructions: "",
  sessionId: "sess_bot_1",
  archived: false,
  createdAt: 1,
  updatedAt: 1,
  default_device_id: "dev_macbook",
  usual_space_id: "space_1",
  permission_mode: "ask",
  daily_minutes_limit: 60,
  daily_usd_limit_cents: 0,
  card_version: 1,
  card: defaultBotCard({ job: "Build and test" }),
  card_signature: "sig_1",
  signed_by_device_id: "dev_macbook",
  signed_at: "2026-12-23T00:00:00Z",
  requires_reconfirm: false,
  disabled_at: null,
  revision: 1,
};

describe("useBotTurns", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.clearAllMocks();
    useBotControllerStore.getState().resetAll();
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
    mocks.createJob.mockResolvedValue({ id: "job_1", bot_id: "bot_1" });
    mocks.stopJob.mockResolvedValue({ id: "job_1", bot_id: "bot_1" });
    mocks.hostRemoteTurnStart.mockResolvedValue({
      accepted: true,
      session: bot.sessionId,
      run_id: "brun_active",
      request_id: "req_1",
    });
    mocks.hostStopTurn.mockResolvedValue({ ok: true });
    mocks.hostSteerTurn.mockRejectedValue(new Error("steer unavailable"));
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("never drops messages while busy: queues next_pause, supports New job, and supports Tell it now interrupt", async () => {
    useBotControllerStore.getState().startBotRun(
      bot.botId,
      {
        id: "brun_active",
        owner_user_id: "acc_1",
        session_id: bot.sessionId,
        prompt: "Initial task",
      },
      "req_init",
    );

    const { result } = renderHook(() =>
      useBotTurns({
        bot,
        activeRunId: "brun_active",
        viewerUserId: "acc_1",
        selectedDeviceId: "dev_macbook",
        selectedDeviceName: "MacBook",
        deviceOnline: true,
        root: "/work",
      }),
    );

    // Send while busy (steer fails -> falls back to busy queue, never dropped!)
    await act(async () => {
      const ok = await result.current.deliverPrompt("Check logs too");
      expect(ok).toBe(true);
    });
    expect(result.current.busyQueue).toHaveLength(1);
    expect(result.current.busyQueue[0]).toMatchObject({
      text: "Check logs too",
      mode: "next_pause",
    });

    // Queue a separate new job behind active run
    await act(async () => {
      const ok = await result.current.enqueueNewJob("Draft changelog next");
      expect(ok).toBe(true);
    });
    expect(result.current.busyQueue).toHaveLength(2);
    expect(result.current.busyQueue[1]).toMatchObject({
      text: "Draft changelog next",
      mode: "new_job",
    });

    // "Tell it now" immediately interrupts the active turn and queues priority message
    await act(async () => {
      const ok = await result.current.tellItNow("Stop and fix tests first");
      expect(ok).toBe(true);
    });
    expect(mocks.hostStopTurn).toHaveBeenCalledWith("dev_macbook", {
      session: bot.sessionId,
      run_id: "brun_active",
      force: false,
    });
    expect(result.current.busyQueue.some((i) => i.text === "Stop and fix tests first")).toBe(true);
  });

  it("keeps one job per run, and closes it when the host says no but not when the connection is lost", async () => {
    const { result } = renderHook(() =>
      useBotTurns({
        bot,
        activeRunId: null,
        viewerUserId: "acc_1",
        selectedDeviceId: "dev_macbook",
        selectedDeviceName: "MacBook",
        deviceOnline: true,
        root: "/work",
      }),
    );
    mocks.hostRemoteTurnStart.mockRejectedValueOnce(new Refused("Too slow", "no_answer"));
    await act(async () => {
      await result.current.deliverPrompt("One");
    });
    expect(mocks.stopJob).not.toHaveBeenCalled();

    mocks.hostRemoteTurnStart.mockRejectedValueOnce(new Refused("Not signed", "card_refused"));
    await act(async () => {
      await result.current.deliverPrompt("Two");
    });
    const runId = mocks.hostRemoteTurnStart.mock.calls[1][1].run_id;
    expect(mocks.createJob.mock.calls[1][1].id).toBe(runId);
    expect(mocks.stopJob).toHaveBeenCalledExactlyOnceWith("bot_1", runId, "Not signed");
  });

  it("implements Honest Stop: never fabricates local canceled, escalates to force: true, and waits for host confirmation", async () => {
    useBotControllerStore.getState().startBotRun(
      bot.botId,
      {
        id: "brun_active",
        owner_user_id: "acc_1",
        session_id: bot.sessionId,
        prompt: "Long task",
      },
      "req_init",
    );

    // First hostStopTurn rejects (unreachable) -> truthfully says "Stopping when MacBook answers"
    mocks.hostStopTurn.mockRejectedValueOnce(new Error("timeout"));

    const { result } = renderHook(() =>
      useBotTurns({
        bot,
        activeRunId:
          useBotControllerStore.getState().threadsByBotId[bot.botId]?.activeRunId ?? null,
        viewerUserId: "acc_1",
        selectedDeviceId: "dev_macbook",
        selectedDeviceName: "MacBook",
        deviceOnline: true,
        root: "/work",
      }),
    );

    await act(async () => {
      await result.current.handleStop();
    });

    // Must STILL be active (never fabricated local "canceled"!)
    const threadAfterFirstStop = useBotControllerStore.getState().threadsByBotId[bot.botId];
    expect(threadAfterFirstStop?.activeRunId).toBe("brun_active");
    expect(threadAfterFirstStop?.runs[0]?.status).toBe("accepted");
    expect(result.current.stopLabel).toBe("Stopping when MacBook answers");

    // Second click escalates to force: true
    mocks.hostStopTurn.mockResolvedValueOnce({ ok: true });
    await act(async () => {
      await result.current.handleStop();
    });

    expect(mocks.hostStopTurn).toHaveBeenLastCalledWith("dev_macbook", {
      session: bot.sessionId,
      run_id: "brun_active",
      force: true,
    });
    expect(result.current.stopLabel).toBe("Force stopping on MacBook");
    expect(useBotControllerStore.getState().threadsByBotId[bot.botId]?.activeRunId).toBe(
      "brun_active",
    );

    // Only once the host sends a real terminal event does stopping & activeRunId clear!
    act(() => {
      useBotControllerStore
        .getState()
        .appendBotEvent(bot.botId, "brun_active", "canceled", { reason: "interrupted" });
    });

    expect(useBotControllerStore.getState().threadsByBotId[bot.botId]?.activeRunId).toBeNull();
    expect(useBotControllerStore.getState().stoppingByBotId[bot.botId]).toBeNull();
  });
});
