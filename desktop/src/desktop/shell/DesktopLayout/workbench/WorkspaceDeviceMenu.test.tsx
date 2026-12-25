import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { TrustedDeviceRecord } from "@misty/work/devices/device_trust_types";
import { sessionDevices } from "@/features/environment";
import { WorkspaceDeviceMenu, type DeviceReadiness } from "./WorkspaceDeviceMenu";

function makeTrusted(
  overrides: Partial<TrustedDeviceRecord> & { device_id: string; name: string },
): TrustedDeviceRecord {
  return {
    platform: "macos",
    main: false,
    remote_control: true,
    online: true,
    host_online: true,
    confirmed_at: "2026-12-01T00:00:00Z",
    confirmed_by_device_id: "dev_a",
    user_present_jkt: "j1",
    background_jkt: "j2",
    capabilities: {
      providers: {
        claude: { installed: true, signed_in: true },
        codex: { installed: true, signed_in: true },
      },
      workspace_ids: ["ws_1"],
      browser_available: true,
      command_lock: "macos_seatbelt",
      biometric_step_up: true,
      misty_version: "1.0.0",
      supported_ops: [],
    },
    revoked_at: null,
    last_seen_at: "2026-12-23T00:00:00Z",
    ...overrides,
  };
}

describe("WorkspaceDeviceMenu", () => {
  beforeEach(() => {
    sessionDevices.set("sess_picker", "dev_linux");
  });

  afterEach(() => {
    cleanup();
  });

  it("lists only reachable computers without ranking and greys out unmet prerequisites", () => {
    const onReadinessChange = vi.fn<(r: DeviceReadiness) => void>();
    const devices: TrustedDeviceRecord[] = [
      makeTrusted({
        device_id: "dev_offline",
        name: "Sleeping iMac",
        host_online: false,
        online: false,
      }),
      makeTrusted({
        device_id: "dev_linux",
        name: "Linux Box",
        platform: "linux",
        capabilities: {
          providers: { codex: { installed: false, signed_in: false } },
          workspace_ids: [],
          browser_available: false,
          command_lock: "none",
          biometric_step_up: false,
          misty_version: "1.0.0",
          supported_ops: [],
        },
      }),
      makeTrusted({
        device_id: "dev_mac",
        name: "MacBook",
      }),
    ];

    render(
      <WorkspaceDeviceMenu
        scope="scope_1"
        sessionId="sess_picker"
        localDevice={{ platform: "mac", label: "MacBook" }}
        trustedDevices={devices}
        requirements={{
          provider: "codex",
          workspaceId: "ws_1",
          needsBrowser: true,
          needsCommandLock: true,
        }}
        iconOnly={false}
        disabled={false}
        onReadinessChange={onReadinessChange}
      />,
    );

    // Open menu (Radix DropdownMenu opens on pointerDown)
    fireEvent.pointerDown(screen.getByRole("button", { name: /Thread execution device/i }));

    // Offline device is NEVER listed
    expect(screen.queryByText("Sleeping iMac")).toBeNull();

    // Reachable device with unmet prerequisites is shown with exact unmet reasons
    expect(screen.getByText(/Codex isn't installed/i)).toBeTruthy();
    expect(screen.getByText(/This project isn't on Linux Box/i)).toBeTruthy();
    expect(screen.getByText(/Websites need a Mac/i)).toBeTruthy();
    expect(screen.getByText(/Command lock isn't available there/i)).toBeTruthy();

    // Readiness disables sending for ineligible chosen device
    expect(onReadinessChange).toHaveBeenLastCalledWith(
      expect.objectContaining({
        canSend: false,
        selectedDeviceId: "dev_linux",
      }),
    );
  });

  it('shows "Choose a device" and disables sending without auto-switching when chosen device goes unreachable', () => {
    sessionDevices.set("sess_unreachable", "dev_gone");
    const onReadinessChange = vi.fn<(r: DeviceReadiness) => void>();
    const devices: TrustedDeviceRecord[] = [
      makeTrusted({ device_id: "dev_mac", name: "MacBook" }),
      makeTrusted({
        device_id: "dev_gone",
        name: "Studio Mac",
        host_online: false,
        online: false,
      }),
    ];

    render(
      <WorkspaceDeviceMenu
        scope="scope_1"
        sessionId="sess_unreachable"
        localDevice={{ platform: "mac", label: "MacBook" }}
        trustedDevices={devices}
        iconOnly={false}
        disabled={false}
        onReadinessChange={onReadinessChange}
      />,
    );

    expect(screen.getByText("Choose a device")).toBeTruthy();
    expect(onReadinessChange).toHaveBeenLastCalledWith(
      expect.objectContaining({
        canSend: false,
        selectedDeviceId: null,
        label: "Choose a device",
      }),
    );
  });

  it("sends to the SSH server a folder is on, though the account has no such device", () => {
    const onReadinessChange = vi.fn<(r: DeviceReadiness) => void>();
    render(
      <WorkspaceDeviceMenu
        scope="scope_1"
        sessionId="sess_server"
        folderHost={{ id: "ssh:buildbox", label: "buildbox", online: true }}
        localDevice={{ platform: "mac", label: "MacBook" }}
        trustedDevices={[makeTrusted({ device_id: "dev_mac", name: "MacBook" })]}
        requirements={{ provider: "claude", workspaceId: "ws_1" }}
        iconOnly={false}
        disabled={false}
        onReadinessChange={onReadinessChange}
      />,
    );

    expect(onReadinessChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ canSend: true, selectedDeviceId: "ssh:buildbox" }),
    );
  });

  it("sends to the paired computer a folder is on before that computer reports its projects", () => {
    const onReadinessChange = vi.fn<(r: DeviceReadiness) => void>();
    const studio = makeTrusted({ device_id: "dev_studio", name: "Studio" });
    render(
      <WorkspaceDeviceMenu
        scope="scope_1"
        sessionId="sess_paired"
        folderHost={{ id: "device:dev_studio", label: "Studio", online: true }}
        localDevice={{ platform: "mac", label: "MacBook" }}
        trustedDevices={[
          { ...studio, capabilities: { ...studio.capabilities, workspace_ids: [] } },
        ]}
        requirements={{ provider: "claude", workspaceId: "ws_1" }}
        iconOnly={false}
        disabled={false}
        onReadinessChange={onReadinessChange}
      />,
    );

    expect(onReadinessChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ canSend: true, selectedDeviceId: "dev_studio" }),
    );
  });
});
