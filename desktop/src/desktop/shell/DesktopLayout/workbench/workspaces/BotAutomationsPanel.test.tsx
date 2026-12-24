import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { BotAutomationRecord } from "@misty/work/bots/bot_automation_types";
import type { ReachableDeviceOption } from "@misty/work/devices/device_picker";
import type { TrustedDeviceRecord } from "@misty/work/devices/device_trust_types";
import {
  DOMAIN_AUTOMATION_SCRIPT,
  automationScriptSignPayload,
  computeAutomationScriptSha256,
} from "@misty/work/devices/signed_records";
import { defaultBotCard, type StoredBotRecord } from "@/features/sessions";
import { BotAutomationsPanel } from "./BotAutomationsPanel";

const mocks = vi.hoisted(() => ({
  list: vi.fn(),
  save: vi.fn(),
  setEnabled: vi.fn(),
  approveScript: vi.fn(),
  trash: vi.fn(),
  runNow: vi.fn(),
  history: vi.fn(),
  signDeviceRecordWithBiometrics: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

vi.mock("@misty/work/bots/bot_automations_api", () => ({
  createBotAutomationsApi: () => ({
    list: mocks.list,
    save: mocks.save,
    setEnabled: mocks.setEnabled,
    approveScript: mocks.approveScript,
    trash: mocks.trash,
    runNow: mocks.runNow,
    history: mocks.history,
  }),
}));

vi.mock("@/native/agent_control", () => ({
  signDeviceRecordWithBiometrics: mocks.signDeviceRecordWithBiometrics,
}));

const macMini: TrustedDeviceRecord = {
  device_id: "dev_mini",
  name: "Mac mini",
  platform: "macos",
  main: true,
  remote_control: true,
  online: true,
  host_online: true,
  confirmed_at: "2026-12-01T00:00:00Z",
  confirmed_by_device_id: "dev_mini",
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
  last_seen_at: "2026-12-23T10:00:00Z",
};

const bot: StoredBotRecord = {
  botId: "bot_1",
  account: "acc_1",
  name: "Ops Bot",
  avatar: null,
  deviceId: "dev_mini",
  deviceName: "Mac mini",
  locationOverride: null,
  provider: "claude",
  model: "",
  instructions: "Check CI",
  sessionId: "sess_1",
  archived: false,
  createdAt: 1,
  updatedAt: 1,
  default_device_id: "dev_mini",
  usual_space_id: "space_1",
  permission_mode: "bypass",
  daily_minutes_limit: 60,
  daily_usd_limit_cents: 0,
  card_version: 1,
  card: defaultBotCard({ job: "Check CI", permission_mode: "bypass" }),
  card_signature: "sig",
  signed_by_device_id: "dev_mini",
  signed_at: "2026-12-23T00:00:00Z",
  requires_reconfirm: false,
  disabled_at: null,
  revision: 1,
};

const reachable: ReachableDeviceOption[] = [{ device: macMini, eligible: true, unmetReasons: [] }];

function makeAutomation(overrides: Partial<BotAutomationRecord> = {}): BotAutomationRecord {
  return {
    id: "auto_1",
    bot_id: "bot_1",
    device_id: "dev_mini",
    name: "Nightly check",
    cron_expr: "0 9 * * 1-5",
    timezone: "UTC",
    enabled: true,
    prompt: "Check build status",
    script_text: "echo old",
    script_tools: [],
    script_sha256: "sha_old",
    script_approved_sha256: "sha_old",
    script_approved_by_device_id: "dev_mini",
    pending_script_text: "echo new",
    pending_script_sha256: "sha_new",
    time_limit_seconds: 300,
    creator_kind: "owner",
    card_version: 1,
    last_claimed_time: null,
    next_run_at: "2026-12-24T09:00:00Z",
    late_after: "2026-12-23T08:00:00Z",
    last_run_at: null,
    last_result: "",
    consecutive_failures: 0,
    quiet_streak: 4,
    revision: 2,
    deleted_at: null,
    created_at: "2026-12-20T00:00:00Z",
    updated_at: "2026-12-23T08:00:00Z",
    ...overrides,
  };
}

describe("BotAutomationsPanel", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.signDeviceRecordWithBiometrics.mockResolvedValue({
      signature: "script_sig_1",
      signer_device_id: "dev_mini",
      signer_jkt: "j1",
      issued_at: Date.now(),
    });
    mocks.approveScript.mockImplementation(async (id: string) =>
      makeAutomation({
        id,
        script_text: "echo new",
        script_sha256: "sha_new",
        script_approved_sha256: "sha_new",
        pending_script_text: "",
        pending_script_sha256: "",
      }),
    );
    mocks.setEnabled.mockImplementation(async (id: string, enabled: boolean) =>
      makeAutomation({ id, enabled, consecutive_failures: 0, pending_script_sha256: "" }),
    );
    mocks.history.mockResolvedValue([]);
  });

  afterEach(() => {
    cleanup();
  });

  it("shows script diff approval card even in Bypass mode, quiet streak, waiting banner, and signs approval", async () => {
    mocks.list.mockResolvedValue([makeAutomation()]);

    render(
      <BotAutomationsPanel bot={bot} trustedDevices={[macMini]} reachableOptions={reachable} />,
    );

    expect(await screen.findByText("Nightly check")).toBeTruthy();
    expect(screen.getByText("Quiet 4")).toBeTruthy();
    expect(screen.getByTestId("automation-waiting-banner-auto_1").textContent).toMatch(
      /Waiting for Mac mini since/i,
    );
    expect(screen.getByTestId("automation-script-approval-auto_1").textContent).toMatch(
      /applies even in Bypass mode/i,
    );

    // Run now is disabled while script awaits owner signature
    expect((screen.getByRole("button", { name: "Run now" }) as HTMLButtonElement).disabled).toBe(
      true,
    );

    fireEvent.click(screen.getByRole("button", { name: "Approve script" }));

    await waitFor(() => {
      expect(mocks.signDeviceRecordWithBiometrics).toHaveBeenCalledWith(
        expect.objectContaining({
          domain: DOMAIN_AUTOMATION_SCRIPT,
          payloadJson: automationScriptSignPayload("sha_new"),
          requireBiometric: true,
        }),
      );
      expect(mocks.approveScript).toHaveBeenCalledWith("auto_1", {
        device_id: "dev_mini",
        script_approval_sig: "script_sig_1",
      });
    });
  });

  it("computes SHA-256 locally when script hashes are absent before signing", async () => {
    const scriptText = "#!/usr/bin/env bash\necho fresh";
    const expectedSha = await computeAutomationScriptSha256(scriptText, ["git"]);
    mocks.list.mockResolvedValue([
      makeAutomation({
        id: "auto_compute",
        script_text: scriptText,
        script_tools: ["git"],
        script_sha256: "",
        script_approved_sha256: "stale_sha",
        pending_script_text: "",
        pending_script_sha256: "",
        late_after: null,
      }),
    ]);

    render(
      <BotAutomationsPanel bot={bot} trustedDevices={[macMini]} reachableOptions={reachable} />,
    );

    fireEvent.click(await screen.findByRole("button", { name: "Approve script" }));

    await waitFor(() => {
      expect(mocks.signDeviceRecordWithBiometrics).toHaveBeenCalledWith(
        expect.objectContaining({
          domain: DOMAIN_AUTOMATION_SCRIPT,
          payloadJson: automationScriptSignPayload(expectedSha),
          requireBiometric: true,
        }),
      );
    });
  });

  it("displays the 5-failure auto-disabled banner and allows re-enabling", async () => {
    mocks.list.mockResolvedValue([
      makeAutomation({
        id: "auto_fail",
        enabled: false,
        consecutive_failures: 5,
        pending_script_text: "",
        pending_script_sha256: "",
        late_after: null,
      }),
    ]);

    render(
      <BotAutomationsPanel bot={bot} trustedDevices={[macMini]} reachableOptions={reachable} />,
    );

    expect(await screen.findByTestId("automation-disabled-banner-auto_fail")).toBeTruthy();
    expect(screen.getByText(/Paused after 5 consecutive failures/i)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Re-enable" }));
    await waitFor(() => {
      expect(mocks.setEnabled).toHaveBeenCalledWith("auto_fail", true);
    });
  });
});
