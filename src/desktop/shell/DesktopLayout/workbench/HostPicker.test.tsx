import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { HostPickerDialog } from "./HostPicker";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  devices: [{ id: "dev-2", name: "Mac Studio", online: true, remote_control: true }],
  listCloudVMs: vi.fn(),
  createCloudVM: vi.fn(),
  deleteCloudVM: vi.fn(),
}));

vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/account", () => ({
  useHostsStore: (selector: (s: { devices: typeof mocks.devices }) => unknown) =>
    selector({ devices: mocks.devices }),
}));
vi.mock("./cloud_vms", () => ({
  cloudVMHostId: (id: string) => `cloud:${id}`,
  listCloudVMs: mocks.listCloudVMs,
  createCloudVM: mocks.createCloudVM,
  deleteCloudVM: mocks.deleteCloudVM,
}));

beforeEach(() => {
  vi.clearAllMocks();
  mocks.listCloudVMs.mockResolvedValue({ vms: [], configured: false });
  mocks.invoke.mockImplementation(async (command: string) => {
    if (command === "host_remotes_status") {
      return [
        {
          name: "This machine",
          target: "local",
          local: true,
          online: true,
          session: "default",
          forward_agent: false,
          terminals: 2,
          running: 1,
          waiting: 0,
          bootstrap_command: "",
        },
        {
          name: "Buildbox",
          target: "dev@buildbox",
          local: false,
          online: true,
          session: "default",
          forward_agent: false,
          terminals: 1,
          running: 0,
          waiting: 0,
          bootstrap_command: "",
        },
      ];
    }
    if (command === "host_remotes_save") return [];
    return true;
  });
});

afterEach(() => cleanup());

describe("HostPickerDialog", () => {
  it("renders local, SSH remotes, paired computers, and unconfigured Cloud VMs without Coming soon", async () => {
    const onSelect = vi.fn();
    const onClose = vi.fn();
    render(
      <HostPickerDialog open selectedHostId="local" onSelect={onSelect} onClose={onClose} />,
    );

    await waitFor(() => expect(screen.getByText("Buildbox")).toBeTruthy());
    expect(screen.getByText("This machine")).toBeTruthy();
    expect(screen.getByText("Mac Studio")).toBeTruthy();
    expect(screen.getByText("Cloud VMs")).toBeTruthy();
    expect(screen.queryByText("Coming soon")).toBeNull();
    await waitFor(() => expect(screen.getByText(/MISTY_VM_DRIVER/)).toBeTruthy());

    const useButtons = screen.getAllByRole("button", { name: "Use" });
    fireEvent.click(useButtons[0]);
    expect(onSelect).toHaveBeenCalledWith("ssh:Buildbox");
    expect(onClose).toHaveBeenCalled();
  });

  it("launches and selects an ephemeral cloud VM when configured", async () => {
    const onSelect = vi.fn();
    const onClose = vi.fn();
    mocks.listCloudVMs.mockResolvedValue({ vms: [], configured: true });
    mocks.createCloudVM.mockResolvedValue({
      id: "vm_0123456789abcdef01234567",
      label: "PR Sandbox",
      driver: "fly",
      region: "sjc",
      ssh_host: "vm.internal",
      ssh_port: 22,
      ssh_user: "misty",
      status: "running",
    });

    render(
      <HostPickerDialog
        open
        selectedHostId="local"
        worktreeId="repo-1/feat"
        onSelect={onSelect}
        onClose={onClose}
      />,
    );

    await waitFor(() => {
      const btn = screen.getByRole("button", { name: /New cloud VM/i }) as HTMLButtonElement;
      expect(btn.disabled).toBe(false);
    });
    fireEvent.click(screen.getByRole("button", { name: /New cloud VM/i }));
    fireEvent.change(screen.getByPlaceholderText("Feature sandbox"), {
      target: { value: "PR Sandbox" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Launch VM" }));

    await waitFor(() => {
      expect(mocks.createCloudVM).toHaveBeenCalledWith({
        worktreeId: "repo-1/feat",
        label: "PR Sandbox",
        region: "",
      });
      expect(onSelect).toHaveBeenCalledWith("cloud:vm_0123456789abcdef01234567");
    });
  });

  it("rejects SSH flag injection when adding a host", async () => {
    render(<HostPickerDialog open onClose={vi.fn()} manageOnly />);
    await waitFor(() => expect(screen.getByText("Buildbox")).toBeTruthy());

    fireEvent.click(screen.getByRole("button", { name: /Add SSH host/i }));
    fireEvent.change(screen.getByPlaceholderText("Buildbox"), { target: { value: "Evil" } });
    fireEvent.change(screen.getByPlaceholderText("dev@buildbox.internal"), {
      target: { value: "-oProxyCommand=sh" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save host" }));

    expect(screen.getByRole("alert").textContent).toContain("valid SSH target");
    expect(mocks.invoke).not.toHaveBeenCalledWith("host_remotes_save", expect.anything());
  });
});
