import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import {
  DOMAIN_BOT_CARD,
  DOMAIN_DEVICE_CONFIRM,
  DOMAIN_DEVICE_REVOKE,
  botCardSignPayload,
  deviceConfirmSignPayload,
  deviceRevokeSignPayload,
} from "@misty/work/devices/signed_records";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  logout: vi.fn(),
  host: { readTrustedDevices: vi.fn(), trustDevice: vi.fn() },
  loadHosts: vi.fn(),
  devices: [
    {
      id: "dev_mac",
      name: "Work Mac",
      platform: "macos",
      online: true,
      host_online: true,
      remote_control: true,
      main: true,
      confirmed_at: "2026-12-20T00:00:00Z",
      revoked_at: null,
    },
  ],
  trustAPI: {
    getCurrentConfirmation: vi.fn(),
    listConfirmations: vi.fn(),
    confirmDevice: vi.fn(),
    refuseDevice: vi.fn(),
    removeDeviceWithResult: vi.fn(),
    listOwnerBots: vi.fn(),
    resignOwnerBot: vi.fn(),
    getBotControls: vi.fn(),
    stopAllBots: vi.fn(),
    listRecoveryRequests: vi.fn(),
    startRecovery: vi.fn(),
    cancelRecovery: vi.fn(),
    completeRecovery: vi.fn(),
  },
  native: {
    checkBiometricAvailability: vi.fn(),
    readLocalDeviceKeys: vi.fn(),
    signDeviceRecordWithBiometrics: vi.fn(),
    recordLocalDeviceRevocation: vi.fn(),
    stopAllBotsLocal: vi.fn(),
  },
}));

vi.mock("@/features/account/api/device_trust", () => ({
  deviceTrustAPI: mocks.trustAPI,
  isDeviceConfirmationRequiredError: (err: unknown) =>
    Boolean(
      err &&
      typeof err === "object" &&
      (err as { code?: string }).code === "device_confirmation_required",
    ),
}));
vi.mock("@/features/account/devices/host_remote_control", () => mocks.host);
vi.mock("@/features/account/devices/remote_control", () => ({
  useHostsStore: (
    selector: (s: { devices: typeof mocks.devices; load: typeof mocks.loadHosts }) => unknown,
  ) => selector({ devices: mocks.devices, load: mocks.loadHosts }),
}));
vi.mock("@/features/account/sessions/auth_state", () => ({
  useAuth: () => ({ logout: mocks.logout }),
}));
vi.mock("@/features/account/sessions/use_user_store", () => ({
  useUserStore: (selector: (s: { me: { id: string }; accountId: string }) => unknown) =>
    selector({ me: { id: "user-1" }, accountId: "user-1" }),
}));
vi.mock("@/shared/lib/agent_control_port", () => mocks.native);

import { AccountRecoverySection } from "./AccountRecoverySection";
import { DeviceTrustSection } from "./DeviceTrustSection";

beforeEach(() => {
  vi.clearAllMocks();
  mocks.native.checkBiometricAvailability.mockResolvedValue({
    available: true,
    platform: "macos",
    can_raise_bot_powers: true,
    reason: "",
  });
  mocks.native.signDeviceRecordWithBiometrics.mockResolvedValue({
    signature: "sig.biometric.v1",
    signer_device_id: "dev_mac",
    signer_jkt: "jkt_mac",
    issued_at: 1700000000,
  });
  mocks.native.recordLocalDeviceRevocation.mockResolvedValue(undefined);
  mocks.native.stopAllBotsLocal.mockResolvedValue({ stopped_runs: 2 });
  mocks.native.readLocalDeviceKeys.mockResolvedValue({
    device_id: "dev_new",
    user_present_jkt: "jkt_up",
    user_present_jwk: { kty: "EC" },
    background_jkt: "jkt_bg",
    background_jwk: { kty: "EC" },
  });
  mocks.trustAPI.getCurrentConfirmation.mockResolvedValue({ confirmed: true });
  mocks.trustAPI.listConfirmations.mockResolvedValue([]);
  mocks.trustAPI.getBotControls.mockResolvedValue({
    stop_all_bots_epoch: 0,
    stop_all_bots_at: null,
    bots_require_reconfirm: false,
    bot_to_bot_enabled: false,
    global_daily_minutes_limit: 120,
    updated_at: "2026-12-23T00:00:00Z",
  });
  mocks.trustAPI.stopAllBots.mockResolvedValue({
    stop_all_bots_epoch: 1,
    stop_all_bots_at: "2026-12-23T12:00:00Z",
    bots_require_reconfirm: true,
    bot_to_bot_enabled: false,
    global_daily_minutes_limit: 120,
    updated_at: "2026-12-23T12:00:00Z",
  });
  mocks.trustAPI.listRecoveryRequests.mockResolvedValue([]);
  mocks.host.readTrustedDevices.mockResolvedValue({});
  mocks.host.trustDevice.mockResolvedValue(undefined);
});

afterEach(() => {
  cleanup();
});

describe("DeviceTrustSection & AccountRecoverySection", () => {
  it("lets a device control this computer only after its check code was compared", async () => {
    const [mac] = mocks.devices;
    const keyed = { ...mac!, user_present_jkt: "present", background_jkt: "background" };
    mocks.devices.splice(0, 1, keyed);
    try {
      render(<DeviceTrustSection />, { wrapper: TooltipProvider });
      expect(await screen.findByText("macos, Can't control this computer yet")).toBeTruthy();
      fireEvent.click(screen.getByRole("button", { name: "Allow…" }));
      const dialog = await screen.findByRole("dialog");
      expect(within(dialog).getByText("e917 7975 7fb0 559c")).toBeTruthy();
      expect(mocks.host.trustDevice).not.toHaveBeenCalled();

      mocks.host.readTrustedDevices.mockResolvedValue({ dev_mac: "present" });
      fireEvent.click(within(dialog).getByRole("button", { name: "Codes are the same" }));
      await screen.findByText("macos, Trusted");
      expect(mocks.host.trustDevice).toHaveBeenCalledWith({
        id: "dev_mac",
        userPresentJkt: "present",
        backgroundJkt: "background",
      });
    } finally {
      mocks.devices.splice(0, 1, mac!);
    }
  });

  it("shows the 8-char confirmation code banner and Sign Out when device confirmation is required", async () => {
    mocks.trustAPI.getCurrentConfirmation.mockResolvedValue({
      confirmed: false,
      short_code: "ABCD1234",
      confirmation: {
        id: "conf-1",
        target_device_id: "dev_new",
        target_name: "New Laptop",
        target_platform: "macos",
        state: "pending",
        confirmed_by_device_id: "",
        signed_note: "",
        expires_at: "2026-12-23T23:00:00Z",
        confirmed_at: null,
        created_at: "2026-12-23T22:45:00Z",
      },
    });

    render(
      <TooltipProvider shortcutHints={false}>
        <DeviceTrustSection />
      </TooltipProvider>,
    );

    expect(await screen.findByText("ABCD-1234")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    expect(mocks.logout).toHaveBeenCalledTimes(1);
  });

  it("confirms a pending device with biometric signature and triggers Stop all Bots both locally and remotely", async () => {
    mocks.trustAPI.listConfirmations.mockResolvedValue([
      {
        id: "conf-2",
        target_device_id: "dev_ipad",
        target_name: "iPad Pro",
        target_platform: "ios",
        user_present_jkt: "jkt_ipad_up",
        background_jkt: "jkt_ipad_bg",
        state: "pending",
        confirmed_by_device_id: "",
        signed_note: "",
        expires_at: "2026-12-23T23:00:00Z",
        confirmed_at: null,
        created_at: "2026-12-23T22:45:00Z",
      },
    ]);
    mocks.trustAPI.confirmDevice.mockResolvedValue({ id: "conf-2", state: "confirmed" });

    render(
      <TooltipProvider shortcutHints={false}>
        <DeviceTrustSection />
      </TooltipProvider>,
    );

    fireEvent.click(await screen.findByRole("button", { name: "Review" }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(within(dialog).getByLabelText("8-character confirmation code"), {
      target: { value: "WXYZ-6789" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Confirm device" }));

    await waitFor(() =>
      expect(mocks.native.signDeviceRecordWithBiometrics).toHaveBeenCalledWith(
        expect.objectContaining({
          domain: DOMAIN_DEVICE_CONFIRM,
          payloadJson: deviceConfirmSignPayload({
            confirmationId: "conf-2",
            targetDeviceId: "dev_ipad",
            userPresentJkt: "jkt_ipad_up",
            backgroundJkt: "jkt_ipad_bg",
          }),
          requireBiometric: true,
          accountId: "user-1",
        }),
      ),
    );
    await waitFor(() =>
      expect(mocks.trustAPI.confirmDevice).toHaveBeenCalledWith("conf-2", {
        short_code: "WXYZ6789",
        signed_note: "sig.biometric.v1",
      }),
    );

    fireEvent.click(screen.getByRole("button", { name: "Stop all Bots" }));
    await waitFor(() => expect(mocks.native.stopAllBotsLocal).toHaveBeenCalledWith("user-1"));
    await waitFor(() => expect(mocks.trustAPI.stopAllBots).toHaveBeenCalledTimes(1));
  });

  it("requires password re-entry to remove a device, records local revocation, and offers Re-sign affected Bots", async () => {
    mocks.trustAPI.removeDeviceWithResult.mockResolvedValue({
      device_id: "dev_mac",
      signed_out: false,
      affected_bot_ids: ["bot-school"],
      refused_queue_count: 0,
    });
    mocks.trustAPI.listOwnerBots.mockResolvedValue([
      {
        id: "bot-school",
        name: "School Bot",
        default_device_id: "dev_mac",
        card_version: 2,
        card_json: { name: "School Bot" },
        revision: 4,
      },
    ]);
    mocks.trustAPI.resignOwnerBot.mockResolvedValue({ id: "bot-school", name: "School Bot" });

    render(
      <TooltipProvider shortcutHints={false}>
        <DeviceTrustSection />
      </TooltipProvider>,
    );

    fireEvent.click(await screen.findByRole("button", { name: "Remove this device" }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(within(dialog).getByLabelText("Current password"), {
      target: { value: "correct-horse-battery" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Remove device" }));

    await waitFor(() =>
      expect(mocks.trustAPI.removeDeviceWithResult).toHaveBeenCalledWith("dev_mac", {
        password: "correct-horse-battery",
        signed_note: "sig.biometric.v1",
      }),
    );
    expect(mocks.native.signDeviceRecordWithBiometrics).toHaveBeenCalledWith(
      expect.objectContaining({
        domain: DOMAIN_DEVICE_REVOKE,
        payloadJson: deviceRevokeSignPayload("dev_mac"),
        requireBiometric: true,
      }),
    );
    expect(mocks.native.recordLocalDeviceRevocation).toHaveBeenCalledWith({
      accountId: "user-1",
      deviceId: "dev_mac",
    });

    expect(await within(dialog).findByText("Re-sign affected Bots")).toBeTruthy();
    expect(within(dialog).getByText("School Bot")).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Re-sign Bots" }));

    await waitFor(() =>
      expect(mocks.trustAPI.resignOwnerBot).toHaveBeenCalledWith(
        expect.objectContaining({
          id: "bot-school",
          card_version: 3,
          card_signature: "sig.biometric.v1",
          requires_reconfirm: false,
        }),
      ),
    );
    expect(mocks.native.signDeviceRecordWithBiometrics).toHaveBeenLastCalledWith(
      expect.objectContaining({
        domain: DOMAIN_BOT_CARD,
        payloadJson: botCardSignPayload("bot-school", 3, { name: "School Bot" }),
        version: 3,
        requireBiometric: true,
      }),
    );
  });

  it("starts 24-hour lost-last-device recovery and displays countdown banner with Cancel and Bot-off notice", async () => {
    const waiting = {
      id: "rec-1",
      new_device_id: "dev_new",
      new_device_name: "Replacement Mac",
      new_device_platform: "macos" as const,
      state: "waiting" as const,
      ready_at: new Date(Date.now() + 24 * 3600 * 1000).toISOString(),
      completed_at: null,
      canceled_at: null,
      created_at: new Date().toISOString(),
    };
    mocks.trustAPI.startRecovery.mockResolvedValue(waiting);
    mocks.trustAPI.cancelRecovery.mockResolvedValue({ ...waiting, state: "canceled" });

    render(
      <TooltipProvider shortcutHints={false}>
        <AccountRecoverySection />
      </TooltipProvider>,
    );

    fireEvent.click(await screen.findByRole("button", { name: "Start recovery…" }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(within(dialog).getByLabelText("Backup code"), {
      target: { value: "AAAA-BBBB-CCCC-DDDD" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Start 24-hour wait" }));

    await waitFor(() =>
      expect(mocks.trustAPI.startRecovery).toHaveBeenCalledWith(
        expect.objectContaining({
          backup_code: "AAAA-BBBB-CCCC-DDDD",
          device_id: "dev_new",
        }),
      ),
    );

    expect(await screen.findByText("24-hour device recovery in progress")).toBeTruthy();
    expect(screen.getByText(/All Bots stay off until you re-confirm them/i)).toBeTruthy();
    expect(
      (screen.getByRole("button", { name: "Complete recovery" }) as HTMLButtonElement).disabled,
    ).toBe(true);

    fireEvent.click(screen.getByRole("button", { name: "Cancel recovery" }));
    await waitFor(() => expect(mocks.trustAPI.cancelRecovery).toHaveBeenCalledWith("rec-1"));
  });
});
