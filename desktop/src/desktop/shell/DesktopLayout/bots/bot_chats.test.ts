import { beforeEach, describe, expect, it, vi } from "vitest";
import { mentionPrompt } from "@misty/work/bots/bot_mentions";
import { isRaisingBotPowers } from "@misty/work/bots/bot_card_words";
import { useBotsStore } from "@/features/sessions";
import { makeBot, makeComputer } from "./bots.test_support";

const mocks = vi.hoisted(() => ({
  sign: vi.fn(),
  biometrics: vi.fn(),
  save: vi.fn(),
  list: vi.fn(),
}));
vi.mock("@/native/agent_control", () => ({
  signDeviceRecordWithBiometrics: mocks.sign,
  checkBiometricAvailability: mocks.biometrics,
}));
vi.mock("@misty/work/bots/bots_api", async (original) => ({
  ...(await original<object>()),
  saveSignedBot: mocks.save,
  listServerBots: mocks.list,
}));

const { botsPath, botsPlace, oldBotRoute } = await import("./bot_chats");
const { changeBot, ensureLeadBot } = await import("./bot_cards");
const { shownPrompt } = await import("./bot_thread_transcript");

beforeEach(() => {
  vi.clearAllMocks();
  mocks.sign.mockResolvedValue({ signature: "sig2", signerDeviceId: "mini" });
  mocks.biometrics.mockResolvedValue({ canRaiseBotPowers: true });
  mocks.save.mockImplementation(async (_request: unknown, input: { id: string }) => ({
    ...input,
    revision: 2,
  }));
  useBotsStore.setState({ account: "me", hydrated: true, botsById: { b1: makeBot() } });
});

describe("addresses of the Bots page", () => {
  it("reads back what it wrote", () => {
    for (const open of [{ bot: "b1", chat: "c1" }, { making: true }, { waiting: "w1" }])
      expect(botsPlace(botsPath(open))).toEqual({
        bot: "",
        chat: "",
        making: false,
        waiting: "",
        ...open,
      });
  });

  it("sends an old link to a Bot in Work to its page", () => {
    expect(oldBotRoute("/work?bot=b1")).toBe(botsPath({ bot: "b1" }));
    expect(oldBotRoute("/work?workspace=bot%3Ab1")).toBe(botsPath({ bot: "b1" }));
    expect(oldBotRoute("/work?workspace=local-1")).toBeUndefined();
  });
});

describe("changing a Bot", () => {
  it("signs quietly when it gets no more power", async () => {
    await changeBot("b1", { name: "Hawk", card: { job: "Review" } });
    expect(mocks.biometrics).not.toHaveBeenCalled();
    expect(mocks.sign).toHaveBeenCalledWith(
      expect.objectContaining({ version: 2, requireBiometric: false }),
    );
    expect(mocks.save.mock.calls[0]![1]).toMatchObject({
      id: "b1",
      name: "Hawk",
      instructions: "Review",
      card_version: 2,
      expected_revision: 1,
    });
  });

  it("asks for Touch ID when it gets more, and saves nothing without it", async () => {
    await changeBot("b1", { card: { command_line_enabled: true } });
    expect(mocks.sign).toHaveBeenLastCalledWith(
      expect.objectContaining({ requireBiometric: true }),
    );
    mocks.save.mockClear();
    mocks.biometrics.mockResolvedValue({ canRaiseBotPowers: false, reason: "No Touch ID." });
    await expect(changeBot("b1", { card: { permission_mode: "bypass" } })).rejects.toThrow(
      "No Touch ID.",
    );
    expect(mocks.save).not.toHaveBeenCalled();
  });

  it("starts a Bot again that was stopped with all others, which takes Touch ID", async () => {
    const stopped = { ...makeBot(), requiresReconfirm: true };
    useBotsStore.setState({ botsById: { b1: stopped } });
    await changeBot("b1", {}, "Confirm Scout again");
    expect(mocks.sign).toHaveBeenCalledWith(expect.objectContaining({ requireBiometric: true }));
    expect(mocks.save.mock.calls[0]![1]).toMatchObject({
      requires_reconfirm: false,
      disabled: false,
    });
    useBotsStore.setState({ botsById: { b1: makeBot() } });
    await changeBot("b1", { name: "Hawk" });
    expect(mocks.save.mock.calls[1]![1]).not.toHaveProperty("requires_reconfirm");
  });
});

describe("the lead Bot", () => {
  it("is made once, on this computer, with little power", async () => {
    mocks.list.mockResolvedValue([]);
    await ensureLeadBot(
      "me",
      [makeComputer("other", { main: true }), makeComputer("mini")],
      "mini",
    );
    const [, saved] = mocks.save.mock.calls[0]!;
    expect(saved).toMatchObject({ is_lead: true, default_device_id: "mini", provider: "claude" });
    expect(isRaisingBotPowers(null, saved.card)).toBe(false);
  });

  it("stays gone when the owner deleted it, and waits for a signed-in agent", async () => {
    mocks.list.mockResolvedValue([{ id: "old", is_lead: true, archived_at: "2026-12-26" }]);
    await ensureLeadBot("me", [makeComputer("mini")], "mini");
    const signedOut = makeComputer("mini");
    signedOut.capabilities.providers = {};
    mocks.list.mockResolvedValue([]);
    await ensureLeadBot("me", [signedOut], "mini");
    expect(mocks.save).not.toHaveBeenCalled();
  });
});

it("shows a mention as the message itself", () => {
  const prompt = mentionPrompt({ spaceId: "s", channel: "#a", messageId: "m", text: "@Scout hi" });
  expect(shownPrompt(prompt)).toBe("@Scout hi");
  expect(shownPrompt("Just this")).toBe("Just this");
});
