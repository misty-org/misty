import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DOMAIN_BOT_CARD, botCardSignPayload } from "@misty/work/devices/signed_records";
import { useHostsStore } from "@/features/account/devices/remote_control";
import { useSpacesStore } from "@/features/spaces";
import { BotEditorDialog } from "./BotEditorDialog";

const mocks = vi.hoisted(() => ({
  listDevices: vi.fn(),
  checkBiometricAvailability: vi.fn(),
  signDeviceRecordWithBiometrics: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

vi.mock("@misty/work/devices/device_trust_api", () => ({
  createDeviceTrustApi: () => ({
    listDevices: mocks.listDevices,
  }),
}));

vi.mock("@/native/agent_control", () => ({
  checkBiometricAvailability: mocks.checkBiometricAvailability,
  signDeviceRecordWithBiometrics: mocks.signDeviceRecordWithBiometrics,
}));

describe("BotEditorDialog", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.listDevices.mockResolvedValue([
      {
        device_id: "dev_mac",
        name: "MacBook Pro",
        platform: "macos",
        main: true,
        remote_control: true,
        online: true,
        host_online: true,
        confirmed_at: "2026-12-01T00:00:00Z",
        confirmed_by_device_id: "dev_mac",
        user_present_jkt: "jkt1",
        background_jkt: "jkt2",
        capabilities: {
          providers: {
            claude: { installed: true, signed_in: true },
            codex: { installed: true, signed_in: true },
          },
          workspace_ids: [],
          browser_available: true,
          command_lock: "macos_seatbelt",
          biometric_step_up: true,
          misty_version: "1.0.0",
          supported_ops: [],
        },
        revoked_at: null,
        last_seen_at: "2026-12-23T00:00:00Z",
      },
    ]);
    mocks.checkBiometricAvailability.mockResolvedValue({
      available: true,
      platform: "macos",
      can_raise_bot_powers: true,
      reason: "",
    });
    mocks.signDeviceRecordWithBiometrics.mockResolvedValue({
      signature: "signed_card_v1",
      signer_device_id: "dev_mac",
      signer_jkt: "jkt1",
      issued_at: 1700000000,
    });
    useHostsStore.setState({
      devices: [],
      loaded: true,
      load: vi.fn().mockResolvedValue([]),
    });
    useSpacesStore.setState({ spaces: [] });
  });

  afterEach(() => {
    cleanup();
  });

  it("requires at least one Space before creating a Bot", async () => {
    const onSave = vi.fn().mockResolvedValue(undefined);
    render(<BotEditorDialog open account="acc_1" onSave={onSave} onClose={vi.fn()} />);

    expect(screen.getByTestId("bot-requires-space-notice")).toBeTruthy();
    expect(screen.getByText(/at least one Space before creating a Bot/i)).toBeTruthy();
    await waitFor(() => {
      expect(mocks.listDevices).toHaveBeenCalled();
      expect(mocks.checkBiometricAvailability).toHaveBeenCalled();
    });
    expect(onSave).not.toHaveBeenCalled();
  });

  it("walks through conversational job description to signed BotCard confirmation", async () => {
    useSpacesStore.setState({
      spaces: [{ id: "space_eng", name: "Engineering" }] as never,
    });
    const onSave = vi.fn().mockResolvedValue(undefined);
    const onClose = vi.fn();

    render(<BotEditorDialog open account="acc_1" onSave={onSave} onClose={onClose} />);

    fireEvent.change(screen.getByPlaceholderText("Release Assistant"), {
      target: { value: "Release Bot" },
    });
    fireEvent.change(
      screen.getByPlaceholderText("Tell this Bot what it should do in plain words."),
      {
        target: { value: "Draft weekly release notes from merged PRs." },
      },
    );
    fireEvent.click(screen.getByRole("button", { name: "Review card" }));

    expect(await screen.findByText("Draft weekly release notes from merged PRs.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Confirm" }));

    await waitFor(() => {
      expect(onSave).toHaveBeenCalledWith(
        expect.objectContaining({
          botId: expect.stringMatching(/^bot_/),
          name: "Release Bot",
          usual_space_id: "space_eng",
          permission_mode: "ask",
          card_version: 1,
          card_signature: "signed_card_v1",
          signed_by_device_id: "dev_mac",
          signed_at: new Date(1700000000 * 1000).toISOString(),
        }),
      );
      const savedInput = onSave.mock.calls[0]![0];
      expect(mocks.signDeviceRecordWithBiometrics).toHaveBeenCalledWith(
        expect.objectContaining({
          domain: DOMAIN_BOT_CARD,
          payloadJson: botCardSignPayload(savedInput.botId, 1, savedInput.card),
          version: 1,
          requireBiometric: true,
        }),
      );
    });
    expect(onClose).toHaveBeenCalled();
  });
});
