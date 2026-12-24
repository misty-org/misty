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
      default_device_id: null,
      usual_space_id: "space_eng",
      permission_mode: "ask",
      daily_minutes_limit: 90,
      daily_usd_limit_cents: 1500,
      card_version: 1,
      card: defaultBotCard({
        job: "Prepare release notes",
        provider: "claude",
        usual_space_id: "space_eng",
        default_device_id: null,
      }),
      card_signature: "sig_v1",
      signed_by_device_id: "dev_mac",
      provider: "claude",
      model: "",
      instructions: "Prepare release notes",
    });

    expect(bot.botId).toMatch(/^bot_/);
    expect(bot.default_device_id).toBeNull();
    expect(bot.usual_space_id).toBe("space_eng");
    expect(bot.permission_mode).toBe("ask");
    expect(bot.daily_minutes_limit).toBe(90);
    expect(bot.daily_usd_limit_cents).toBe(1500);
    expect(bot.card_version).toBe(1);
    expect(bot.card_signature).toBe("sig_v1");
    expect(bot.signed_by_device_id).toBe("dev_mac");
    expect(useBotsStore.getState().signedById[bot.botId]?.card_signature).toBe("sig_v1");
  });

  it("creates, syncs to SessionRegistry, and archives a signed Bot thread", async () => {
    const bot = await useBotsStore.getState().upsertBot({
      account: "acc_1",
      name: "Researcher",
      deviceId: "dev_mac_studio",
      deviceName: "Mac Studio",
      locationOverride: "/srv/work",
      usual_space_id: "space_1",
      permission_mode: "approved_ahead",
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
