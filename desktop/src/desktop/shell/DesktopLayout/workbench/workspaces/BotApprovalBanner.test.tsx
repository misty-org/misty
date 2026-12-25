import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BotApprovalQuestion } from "@misty/work/bots/bot_job_types";
import {
  DOMAIN_BOT_APPROVAL,
  DOMAIN_BOT_CARD,
  botApprovalSignPayload,
  botCardSignPayload,
} from "@misty/work/devices/signed_records";
import { defaultBotCard, useBotsStore, type StoredBotRecord } from "@/features/sessions";
import { useBotControllerStore } from "./bot_controller";
import { BotApprovalBanner } from "./BotApprovalBanner";

const mocks = vi.hoisted(() => ({
  answerQuestion: vi.fn(),
  saveSignedBot: vi.fn(),
  checkBiometricAvailability: vi.fn(),
  signDeviceRecordWithBiometrics: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

vi.mock("@misty/work/bots/bot_jobs_api", () => ({
  createBotJobsApi: () => ({
    answerQuestion: mocks.answerQuestion,
  }),
}));

vi.mock("@misty/work/bots/bots_api", () => ({
  saveSignedBot: mocks.saveSignedBot,
}));

vi.mock("@/native/agent_control", () => ({
  checkBiometricAvailability: mocks.checkBiometricAvailability,
  signDeviceRecordWithBiometrics: mocks.signDeviceRecordWithBiometrics,
}));

vi.mock("@/desktop/shell/DesktopLayout/workbench/bot_registry", () => ({
  useCurrentDeviceId: () => "dev_mac",
}));

const bot: StoredBotRecord = {
  botId: "bot_1",
  account: "acc_1",
  name: "Release Bot",
  avatar: null,
  deviceId: "dev_mac",
  deviceName: "MacBook",
  locationOverride: null,
  provider: "claude",
  model: "",
  instructions: "Ship releases",
  sessionId: "sess_1",
  archived: false,
  createdAt: 1,
  updatedAt: 1,
  default_device_id: "dev_mac",
  usual_space_id: "space_1",
  permission_mode: "ask",
  daily_minutes_limit: 60,
  daily_usd_limit_cents: 0,
  card_version: 2,
  card: defaultBotCard({ job: "Ship releases" }),
  card_signature: "sig_prev",
  signed_by_device_id: "dev_mac",
  signed_at: "2026-12-23T00:00:00Z",
  requires_reconfirm: false,
  disabled_at: null,
  revision: 4,
};

const question: BotApprovalQuestion = {
  id: "bask_1",
  bot_id: "bot_1",
  job_id: "job_1",
  action: "browser.click",
  summary: "Click Publish release on GitHub",
  details: { origin: "https://github.com" },
  taint_sources: ["web"],
  audience: "github.com",
  target_version: 1,
  state: "pending",
  answered_by_device_id: "",
  expires_at: new Date(Date.now() + 280_000).toISOString(),
  created_at: "2026-12-23T12:00:00Z",
  answered_at: null,
};

describe("BotApprovalBanner", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useBotControllerStore.getState().resetAll();
    useBotsStore.setState({
      account: "acc_1",
      botsById: { [bot.botId]: bot },
      signedById: {},
      hydrated: true,
    });
    mocks.checkBiometricAvailability.mockResolvedValue({
      available: true,
      platform: "macos",
      can_raise_bot_powers: true,
      reason: "",
    });
    mocks.answerQuestion.mockResolvedValue({ ...question, state: "allowed_once" });
    mocks.saveSignedBot.mockResolvedValue({
      id: bot.botId,
      server_id: "srv_1",
      owner_user_id: "acc_1",
      name: bot.name,
      avatar: "",
      thread_id: bot.sessionId,
      provider: bot.provider,
      model: bot.model,
      instructions: bot.instructions,
      default_device_id: bot.default_device_id,
      usual_space_id: bot.usual_space_id,
      permission_mode: bot.permission_mode,
      daily_minutes_limit: bot.daily_minutes_limit,
      daily_usd_limit_cents: bot.daily_usd_limit_cents,
      card_version: 3,
      card: { ...bot.card, approved_actions: ["browser.click"] },
      card_signature: "sig_card_v3",
      signed_by_device_id: "dev_mac",
      signed_at: "2026-12-23T12:01:00Z",
      requires_reconfirm: false,
      disabled_at: null,
      revision: 5,
      archived_at: null,
      created_at: "2026-12-23T00:00:00Z",
      updated_at: "2026-12-23T12:01:00Z",
    });
  });

  afterEach(() => {
    cleanup();
  });

  it.each([
    ["helpers.start", ["Don’t allow", "Allow once"]],
    ["helpers.permission", ["Don’t allow", "Allow once", "Allow for this run"]],
  ])("never offers to always allow %s", (action, answers) => {
    render(<BotApprovalBanner bot={bot} questions={[{ ...question, action }]} />);
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual(answers);
  });

  it.each([
    ["Allow once", "allowed_once"],
    ["Allow for this run", "allowed_run"],
    ["Don’t allow", "refused"],
  ] as const)("signs misty.bot.approval.v1 for %s (%s)", async (label, decision) => {
    mocks.signDeviceRecordWithBiometrics.mockResolvedValueOnce({
      signature: `sig_approval_${decision}`,
      signer_device_id: "dev_mac",
      signer_jkt: "jkt_mac",
      issued_at: 1700000000,
    });

    render(<BotApprovalBanner bot={bot} questions={[question]} />);
    fireEvent.click(screen.getByRole("button", { name: label }));

    await waitFor(() => {
      expect(mocks.signDeviceRecordWithBiometrics).toHaveBeenCalledTimes(1);
      expect(mocks.signDeviceRecordWithBiometrics).toHaveBeenCalledWith(
        expect.objectContaining({
          accountId: "acc_1",
          domain: DOMAIN_BOT_APPROVAL,
          payloadJson: botApprovalSignPayload("bask_1", decision),
          version: 1,
          requireBiometric: true,
        }),
      );
      expect(mocks.answerQuestion).toHaveBeenCalledWith("bask_1", {
        decision,
        device_id: "dev_mac",
        answer_signature: `sig_approval_${decision}`,
      });
    });
    expect(mocks.saveSignedBot).not.toHaveBeenCalled();
  });

  it("separately signs misty.bot.card.v1 and misty.bot.approval.v1 for allowed_always without reusing card signature", async () => {
    mocks.signDeviceRecordWithBiometrics
      .mockResolvedValueOnce({
        signature: "sig_card_v3",
        signer_device_id: "dev_mac",
        signer_jkt: "jkt_mac",
        issued_at: 1700000000,
      })
      .mockResolvedValueOnce({
        signature: "sig_approval_always",
        signer_device_id: "dev_mac",
        signer_jkt: "jkt_mac",
        issued_at: 1700000001,
      });

    render(<BotApprovalBanner bot={bot} questions={[question]} />);
    fireEvent.click(screen.getByRole("button", { name: "Always for this Bot" }));

    const expectedNextCard = { ...bot.card, approved_actions: ["browser.click"] };

    await waitFor(() => {
      expect(mocks.signDeviceRecordWithBiometrics).toHaveBeenCalledTimes(2);
      expect(mocks.signDeviceRecordWithBiometrics).toHaveBeenNthCalledWith(
        1,
        expect.objectContaining({
          accountId: "acc_1",
          domain: DOMAIN_BOT_CARD,
          payloadJson: botCardSignPayload("bot_1", 3, expectedNextCard),
          version: 3,
          requireBiometric: true,
        }),
      );
      expect(mocks.saveSignedBot).toHaveBeenCalledWith(
        expect.anything(),
        expect.objectContaining({
          id: "bot_1",
          card_version: 3,
          card_signature: "sig_card_v3",
          signed_by_device_id: "dev_mac",
        }),
      );
      expect(mocks.signDeviceRecordWithBiometrics).toHaveBeenNthCalledWith(
        2,
        expect.objectContaining({
          accountId: "acc_1",
          domain: DOMAIN_BOT_APPROVAL,
          payloadJson: botApprovalSignPayload("bask_1", "allowed_always"),
          version: 1,
          requireBiometric: true,
        }),
      );
      expect(mocks.answerQuestion).toHaveBeenCalledWith("bask_1", {
        decision: "allowed_always",
        device_id: "dev_mac",
        answer_signature: "sig_approval_always",
      });
    });
  });
});
