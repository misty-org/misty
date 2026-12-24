import { beforeEach, describe, expect, it } from "vitest";
import { useBotsStore, useSessionRegistry } from "@/features/sessions";
import { discoverBotCatalog } from "./bot_catalog";
import { useBotControllerStore } from "./bot_controller";

describe("bot_controller", () => {
  beforeEach(() => {
    useBotControllerStore.getState().resetAll();
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
    useBotsStore.setState({ account: "acc_1", botsById: {}, signedById: {}, hydrated: true });
  });

  it("discovers account-wide catalog preserving distinct IDs for same-named workspaces", () => {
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
    expect(catalog.sessions).toHaveLength(1);
  });

  it("maintains busy queue and clears stopping status only on terminal host events", () => {
    const store = useBotControllerStore.getState();
    store.startBotRun(
      "bot_1",
      { id: "run_1", owner_user_id: "acc_1", session_id: "sess_1", prompt: "First" },
      "req_1",
    );
    store.setStopping("bot_1", {
      runId: "run_1",
      deviceId: "dev_mac",
      deviceLabel: "MacBook",
      startedAt: 100,
      escalated: false,
      hostResponded: true,
    });
    store.enqueueBusyMessage("bot_1", {
      id: "bq_1",
      text: "Follow up",
      mode: "next_pause",
      deviceId: "dev_mac",
      createdAt: 101,
    });

    expect(useBotControllerStore.getState().busyQueueByBotId.bot_1).toHaveLength(1);
    expect(useBotControllerStore.getState().stoppingByBotId.bot_1?.runId).toBe("run_1");

    // Non-terminal events keep stopping state active
    store.appendBotEvent("bot_1", "run_1", "text_delta", { delta: "still running" });
    expect(useBotControllerStore.getState().stoppingByBotId.bot_1?.runId).toBe("run_1");

    // Terminal event clears stopping and activeRunId
    store.appendBotEvent("bot_1", "run_1", "canceled", { reason: "interrupted" });
    expect(useBotControllerStore.getState().stoppingByBotId.bot_1).toBeNull();
    expect(useBotControllerStore.getState().threadsByBotId.bot_1?.activeRunId).toBeNull();

    const popped = store.popNextBusyMessage("bot_1");
    expect(popped?.text).toBe("Follow up");
    expect(useBotControllerStore.getState().busyQueueByBotId.bot_1).toHaveLength(0);
  });
});
