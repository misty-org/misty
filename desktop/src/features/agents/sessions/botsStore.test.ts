import { beforeEach, describe, expect, it } from "vitest";
import type { SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import { botWorkspaceId, parseBotWorkspaceId, useBotsStore, useSessionRegistry } from "./index";

describe("useBotsStore", () => {
  beforeEach(() => {
    useBotsStore.setState({ account: "acc_1", botsById: {}, signedById: {}, hydrated: true });
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
  });

  const signed = (more: Partial<SignedBotRecord>) =>
    ({
      id: "bot_1",
      owner_user_id: "acc_1",
      name: "Researcher",
      avatar: "",
      thread_id: "sess_1",
      provider: "claude",
      model: "",
      instructions: "Keep answers short.",
      default_device_id: "dev_mac_studio",
      usual_space_id: "space_1",
      permission_mode: "ask",
      card_version: 1,
      card_signature: "sig_v1",
      signed_by_device_id: "dev_mac",
      archived_at: null,
      created_at: "2026-12-01T00:00:00Z",
      updated_at: "2026-12-01T00:00:00Z",
      ...more,
    }) as SignedBotRecord;

  it("keeps a signed Bot with no computer picked yet", () => {
    const bot = useBotsStore.getState().applySignedBot(signed({ default_device_id: null }));
    expect(bot.defaultDeviceId).toBeNull();
    expect(bot.usualSpaceId).toBe("space_1");
    expect(bot.permissionMode).toBe("ask");
    expect(bot.cardSignature).toBe("sig_v1");
    expect(useBotsStore.getState().signedById[bot.botId]?.card_signature).toBe("sig_v1");
  });

  it("syncs to SessionRegistry, and archives a deleted Bot's thread", async () => {
    const bot = useBotsStore.getState().applySignedBot(signed({}));
    expect(parseBotWorkspaceId(botWorkspaceId(bot.botId))).toBe(bot.botId);

    const regSession = useSessionRegistry.getState().sessionsById[bot.sessionId];
    expect(regSession?.workspaceId).toBe(botWorkspaceId(bot.botId));
    expect(regSession?.activeDeviceId).toBe("dev_mac_studio");

    await useBotsStore.getState().deleteBot(bot.botId);
    expect(useBotsStore.getState().botsById).toEqual({});
    expect(useSessionRegistry.getState().sessionsById[bot.sessionId]?.archived).toBe(true);
  });
});
