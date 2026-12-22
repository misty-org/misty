import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MemoryRouter } from "react-router-dom";
import { devicePlatform } from "@misty/ui";
import { WorkspaceDeviceMenu } from "./WorkspaceDeviceMenu";
import { ConnectBotHostDialog } from "./ConnectBotHostDialog";
import { getRemoteBots, removeRemoteBot } from "./bot_registry";

const mocks = vi.hoisted(() => ({
  devices: [
    {
      id: "this-mac",
      name: "This MacBook",
      platform: "macos",
      online: true,
      remote_control: true,
      is_main: true,
    },
    {
      id: "mac-mini",
      name: "Mac mini",
      platform: "macos",
      online: true,
      remote_control: true,
      is_main: false,
    },
  ],
  sessions: [{ id: "sess-1", device_id: "this-mac", current: true }],
  sshRemotes: [
    {
      name: "This machine",
      target: "local",
      local: true,
      online: true,
      session: "default",
      forward_agent: false,
      terminals: 0,
      running: 0,
      waiting: 0,
      bootstrap_command: "",
    },
  ],
  saveSshRemote: vi.fn(async () => []),
  openSettings: vi.fn(),
}));

vi.mock("@/features/account", async () => {
  const actual = await vi.importActual<{
    computerDevicesOf: (devices: typeof mocks.devices) => typeof mocks.devices;
  }>("@/features/account/devices/remote_control");
  return {
    computerDevicesOf: actual.computerDevicesOf,
    useHostsStore: (selector: (s: { devices: typeof mocks.devices }) => unknown) =>
      selector({ devices: mocks.devices }),
    useSessionsStore: (selector: (s: { sessions: typeof mocks.sessions }) => unknown) =>
      selector({ sessions: mocks.sessions }),
  };
});

vi.mock("@/desktop/shell/DesktopLayout/workbench/ssh_hosts", () => ({
  readHostRemotesStatus: vi.fn(async () => mocks.sshRemotes),
  saveSshRemote: mocks.saveSshRemote,
  validateSshTarget: (raw: string) => (raw.trim() && !raw.startsWith("-") ? raw.trim() : null),
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/settings", () => ({ openSettings: mocks.openSettings }));

describe("ConnectBotHostDialog", () => {
  const scope = JSON.stringify(["acct-2", "personal", "win-1", "global"]);

  beforeEach(() => {
    vi.clearAllMocks();
    for (const bot of getRemoteBots(scope)) {
      removeRemoteBot(scope, bot.id);
    }
  });

  afterEach(cleanup);

  it("opens the remote picker from the composer computer name", async () => {
    render(
      <MemoryRouter>
        <WorkspaceDeviceMenu
          scope={scope}
          localDevice={{ platform: devicePlatform("macos"), label: "Mac" }}
          iconOnly={false}
          disabled={false}
        />
      </MemoryRouter>,
    );
    const trigger = screen.getByRole("button", { name: "Devices" });
    expect(trigger.textContent).toContain("Mac");
    fireEvent.keyDown(trigger, { key: "Enter" });
    fireEvent.click(await screen.findByText("Connect device"));
    expect(await screen.findByText("Mac mini")).toBeTruthy();
  });

  it("excludes this device and creates a remote paired bot through the 3-step wizard", async () => {
    const onCreated = vi.fn();
    const onClose = vi.fn();
    render(<ConnectBotHostDialog open scope={scope} onClose={onClose} onCreated={onCreated} />);

    expect(screen.queryByText("This MacBook")).toBeNull();
    fireEvent.click(screen.getByText("Mac mini"));
    fireEvent.click(screen.getByRole("button", { name: "Next" }));

    const nameInput = screen.getByLabelText("Bot name");
    fireEvent.change(nameInput, { target: { value: "Mini Runner" } });
    fireEvent.change(screen.getByLabelText("Remote folder"), { target: { value: "/Users/bot" } });
    fireEvent.click(screen.getByRole("button", { name: "Next" }));

    fireEvent.click(screen.getByRole("button", { name: "Create bot" }));
    await waitFor(() => expect(onCreated).toHaveBeenCalledOnce());
    expect(onCreated).toHaveBeenCalledWith(
      expect.objectContaining({
        name: "Mini Runner",
        hostId: "device:mac-mini",
        hostLabel: "Mac mini",
        folder: "/Users/bot",
      }),
    );
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("rejects loopback SSH targets in the SSH host form", async () => {
    render(<ConnectBotHostDialog open scope={scope} onClose={() => {}} onCreated={() => {}} />);
    fireEvent.click(screen.getByRole("radio", { name: "SSH host" }));
    fireEvent.click(screen.getByRole("button", { name: "Add SSH host" }));
    fireEvent.change(screen.getByLabelText("Host name"), { target: { value: "box1" } });
    fireEvent.change(screen.getByLabelText("SSH target"), { target: { value: "dev@localhost" } });
    fireEvent.click(screen.getByRole("button", { name: "Save SSH host" }));
    expect((await screen.findByRole("alert")).textContent).toMatch(/loopback/i);
    expect(mocks.saveSshRemote).not.toHaveBeenCalled();
  });
});
