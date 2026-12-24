import { cleanup, render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useUserStore } from "@/features/account/core";
import { defaultBotCard, type StoredBotRecord } from "@/features/sessions";
import { BotSitesPanel } from "./BotSitesPanel";

const mocks = vi.hoisted(() => ({
  listBotSitesLocal: vi.fn(),
  openBotSiteSignIn: vi.fn(),
  clearBotSiteSignIn: vi.fn(),
  setBotSiteClickAllowed: vi.fn(),
  captureBotWatchFrame: vi.fn(),
  takeOverBotBrowser: vi.fn(),
}));

vi.mock("@/native/agent_control", () => mocks);
vi.mock("@/shared/platform/os", () => ({
  browserAvailable: () => true,
}));

function makeBot(account: string): StoredBotRecord {
  return {
    botId: "bot_1",
    account,
    name: "Research Bot",
    avatar: null,
    deviceId: "dev_mac",
    deviceName: "MacBook",
    locationOverride: null,
    provider: "claude",
    model: "",
    instructions: "",
    sessionId: "sess_1",
    archived: false,
    createdAt: 1,
    updatedAt: 1,
    default_device_id: "dev_mac",
    usual_space_id: "space_1",
    permission_mode: "ask",
    daily_minutes_limit: 60,
    daily_usd_limit_cents: 0,
    card_version: 1,
    card: defaultBotCard({ job: "Check sites" }),
    card_signature: "sig",
    signed_by_device_id: "dev_mac",
    signed_at: null,
    requires_reconfirm: false,
    disabled_at: null,
    revision: 1,
  };
}

describe("BotSitesPanel", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.listBotSitesLocal.mockResolvedValue([]);
    useUserStore.setState({ me: null, accountId: "" });
  });

  afterEach(() => {
    cleanup();
    useUserStore.setState({ me: null, accountId: "" });
  });

  it("reads active user ID from useUserStore before falling back to local", async () => {
    useUserStore.setState({ me: { id: "user_active" } as never, accountId: "user_active" });
    render(<BotSitesPanel bot={makeBot("")} />);

    await waitFor(() => {
      expect(mocks.listBotSitesLocal).toHaveBeenCalledWith({
        accountId: "user_active",
        botId: "bot_1",
      });
    });
  });

  it("falls back to local only when both bot.account and useUserStore are empty", async () => {
    render(<BotSitesPanel bot={makeBot("")} />);

    await waitFor(() => {
      expect(mocks.listBotSitesLocal).toHaveBeenCalledWith({
        accountId: "local",
        botId: "bot_1",
      });
    });
  });
});
