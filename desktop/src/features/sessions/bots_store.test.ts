import { beforeEach, describe, expect, it } from "vitest";
import {
  botWorkspaceId,
  defaultBotCard,
  parseBotWorkspaceId,
  useBotsStore,
  useSessionRegistry,
} from "./index";

describe("useBotsStore", () => {
  beforeEach(() => {
    useBotsStore.setState({ account: "acc_1", botsById: {}, signedById: {}, hydrated: true });
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
  });

  it("allows creating a Bot without dedicated-computer restriction or with no default device", async () => {
    const bot = await useBotsStore.getState().upsertBot({
      account: "acc_1",
      name: "Release Assistant",
      defaultDeviceId: null,
      usualSpaceId: "space_eng",
      permissionMode: "ask",
      dailyMinutesLimit: 90,
      dailyUsdLimitCents: 1500,
      cardVersion: 1,
      card: defaultBotCard({
        job: "Prepare release notes",
        provider: "claude",
        usualSpaceId: "space_eng",
        defaultDeviceId: null,
      }),
      cardSignature: "sig_v1",
      signedByDeviceId: "dev_mac",
      provider: "claude",
      model: "",
      instructions: "Prepare release notes",
    });

    expect(bot.botId).toMatch(/^bot_/);
    expect(bot.defaultDeviceId).toBeNull();
    expect(bot.usualSpaceId).toBe("space_eng");
    expect(bot.permissionMode).toBe("ask");
    expect(bot.dailyMinutesLimit).toBe(90);
    expect(bot.dailyUsdLimitCents).toBe(1500);
    expect(bot.cardVersion).toBe(1);
    expect(bot.cardSignature).toBe("sig_v1");
    expect(bot.signedByDeviceId).toBe("dev_mac");
    expect(useBotsStore.getState().signedById[bot.botId]?.card_signature).toBe("sig_v1");
  });

  it("creates, syncs to SessionRegistry, and archives a signed Bot thread", async () => {
    const bot = await useBotsStore.getState().upsertBot({
      account: "acc_1",
      name: "Researcher",
      deviceId: "dev_mac_studio",
      deviceName: "Mac Studio",
      locationOverride: "/srv/work",
      usualSpaceId: "space_1",
      permissionMode: "approved_ahead",
      provider: "claude",
      model: "claude-opus-4-6",
      instructions: "Keep answers short.",
    });

    expect(bot.botId).toMatch(/^bot_/);
    expect(bot.sessionId).toMatch(/^sess_/);
    expect(parseBotWorkspaceId(botWorkspaceId(bot.botId))).toBe(bot.botId);

    const regSession = useSessionRegistry.getState().sessionsById[bot.sessionId];
    expect(regSession?.workspaceId).toBe(botWorkspaceId(bot.botId));
    expect(regSession?.activeDeviceId).toBe("dev_mac_studio");

    await useBotsStore.getState().deleteBot(bot.botId);
    expect(useBotsStore.getState().listBots()).toHaveLength(0);
    expect(useSessionRegistry.getState().sessionsById[bot.sessionId]?.archived).toBe(true);
  });
});
