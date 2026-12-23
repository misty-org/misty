import { beforeEach, describe, expect, it } from "vitest";
import {
  botWorkspaceId,
  isDedicatedBotHost,
  parseBotWorkspaceId,
  useBotsStore,
  useSessionRegistry,
} from "./index";

describe("useBotsStore", () => {
  beforeEach(() => {
    useBotsStore.setState({ account: "acc_1", botsById: {}, hydrated: true });
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
  });

  it("enforces dedicated remote computer host identity", () => {
    expect(isDedicatedBotHost("homelab-1")).toBe(true);
    expect(isDedicatedBotHost("local")).toBe(false);
    expect(isDedicatedBotHost("  local  ")).toBe(false);
    expect(isDedicatedBotHost("")).toBe(false);
    expect(isDedicatedBotHost("   ")).toBe(false);
  });

  it("rejects creating a new Bot on local", async () => {
    await expect(
      useBotsStore.getState().upsertBot({
        account: "acc_1",
        name: "LocalBot",
        deviceId: "local",
        deviceName: "This computer",
        provider: "claude",
        model: "",
        instructions: "",
      }),
    ).rejects.toThrow(/dedicated remote computer/i);
  });

  it("creates, syncs to SessionRegistry, and archives a persistent Bot thread", async () => {
    const bot = await useBotsStore.getState().upsertBot({
      account: "acc_1",
      name: "Researcher",
      deviceId: "homelab-1",
      deviceName: "Homelab",
      locationOverride: "/srv/work",
      provider: "claude",
      model: "claude-opus-4-6",
      instructions: "Keep answers short.",
    });

    expect(bot.botId).toMatch(/^bot_/);
    expect(bot.sessionId).toMatch(/^sess_/);
    expect(parseBotWorkspaceId(botWorkspaceId(bot.botId))).toBe(bot.botId);

    const regSession = useSessionRegistry.getState().sessionsById[bot.sessionId];
    expect(regSession?.workspaceId).toBe(botWorkspaceId(bot.botId));
    expect(regSession?.activeDeviceId).toBe("homelab-1");

    await useBotsStore.getState().deleteBot(bot.botId);
    expect(useBotsStore.getState().listBots()).toHaveLength(0);
    expect(useSessionRegistry.getState().sessionsById[bot.sessionId]?.archived).toBe(true);
  });
});
