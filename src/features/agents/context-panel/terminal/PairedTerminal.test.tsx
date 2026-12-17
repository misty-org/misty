import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { HerdrLaunchFrame } from "./HerdrLaunchFrame";
import * as measurement from "./herdr_launch_grid";
import PairedTerminal from "./PairedTerminal";
import type { PairedShell } from "./paired_terminal";

const api = vi.hoisted(() => ({
  list: vi.fn(),
  open: vi.fn(),
  close: vi.fn(),
  load: vi.fn(),
  confirm: vi.fn(),
  local: "local",
  control: true,
}));

vi.mock("@/features/account", () => ({
  computerDevicesOf: (devices: unknown) => devices,
  useRemoteDevicesStore: Object.assign(
    () => [
      { id: "local", name: "Me", online: true, remote_control: true },
      { id: "other", name: "Studio", online: true, remote_control: api.control },
      { id: "away", name: "Travel", online: false, remote_control: true },
    ],
    { getState: () => ({ load: api.load }) },
  ),
}));
vi.mock("@/features/agents/personal/use_agents_store", () => ({
  thisComputerDeviceId: async () => api.local,
}));
vi.mock("@/features/agents/engines/engines_api", () => ({
  folderName: (path: string) => path.split("/").at(-1),
}));
vi.mock("@/features/shortcuts", () => ({ claimShortcuts: () => () => {} }));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: api.confirm }));
vi.mock("./paired_terminal", () => ({
  pairedInventory: api.list,
  openPairedShell: api.open,
  closePairedShell: api.close,
  isPairedHerdr: (id: string) => id.includes("-herdr-"),
}));
vi.mock("./TerminalView", () => ({
  TerminalView: ({ pairedHerdr, id }: { pairedHerdr: boolean; id: string }) => (
    <div>{pairedHerdr ? "Paired Herdr " + id : "Plain shell " + id}</div>
  ),
}));

const scope = JSON.stringify(["me", "profile", "main", null]);
const machine = { id: "other", name: "Studio" };
const folder = "/project";
const client = { id: "tui-paired-herdr-existing", folder, machine, scope };

function Picker() {
  const [shell, select] = useState<PairedShell>();
  const [picking, setPicking] = useState(true);
  return (
    <HerdrLaunchFrame portaled shells={false} picking={picking}>
      <PairedTerminal
        scope={scope}
        shell={shell}
        picking={picking}
        onPick={setPicking}
        onSelect={select}
      />
    </HerdrLaunchFrame>
  );
}

beforeEach(() => {
  vi.resetAllMocks();
  api.control = true;
  api.local = "local";
});
afterEach(cleanup);
afterEach(() => vi.restoreAllMocks());

it("requires choosing another online computer and an approved project before starting Herdr", async () => {
  api.list.mockResolvedValue({ folders: [folder], shells: [], herdr: true });
  api.open.mockResolvedValue(client);
  const grid = { cols: 132, rows: 41 };
  const measured = vi.spyOn(measurement, "initialHerdrGrid").mockResolvedValue(grid);
  const { container } = render(<Picker />);
  const stage = container.querySelector(
    "[data-misty-herdr]:not([data-herdr-portaled]) > [data-herdr-measure]",
  );
  expect(stage).toBeTruthy();
  const computer = await screen.findByRole("button", { name: "Studio" });
  expect(screen.queryByText("Me")).toBeNull();
  expect(screen.getByRole("button", { name: "Travel" }).hasAttribute("disabled")).toBe(true);
  expect(api.list).not.toHaveBeenCalled();
  fireEvent.click(computer);
  const start = await screen.findByRole("button", { name: "Start Herdr" });
  expect(api.list).toHaveBeenCalledExactlyOnceWith(scope, machine);
  expect(api.open).not.toHaveBeenCalled();
  fireEvent.click(start);
  await screen.findByText("Paired Herdr " + client.id);
  expect(measured).toHaveBeenCalledExactlyOnceWith(stage);
  expect(api.open).toHaveBeenCalledExactlyOnceWith(scope, machine, folder, true, grid);
  expect(screen.getByRole("radio", { name: "Herdr" }).getAttribute("aria-checked")).toBe("true");
  fireEvent.click(screen.getByRole("button", { name: "Detach and return to this computer" }));
  expect(api.close).not.toHaveBeenCalled();
});

it("shows the paired project on hover without reconnecting or opening the picker", async () => {
  const pick = vi.fn();
  const select = vi.fn();
  render(
    <TooltipProvider delayDuration={0}>
      <PairedTerminal
        scope={scope}
        shell={client}
        picking={false}
        onPick={pick}
        onSelect={select}
      />
    </TooltipProvider>,
  );
  fireEvent.pointerMove(screen.getByText("project on Studio"), { pointerType: "mouse" });
  expect(await screen.findByRole("tooltip", { name: "/project on Studio" })).toBeTruthy();
  expect(pick).not.toHaveBeenCalled();
  expect(select).not.toHaveBeenCalled();
  expect(api.list).not.toHaveBeenCalled();
  expect(api.open).not.toHaveBeenCalled();
});

it("reconnects to the original client and keeps a workspace switch on that machine", async () => {
  api.list.mockResolvedValue({ folders: [folder], shells: [client], herdr: true });
  render(<Picker />);
  fireEvent.click(await screen.findByRole("button", { name: "Studio" }));
  const resume = await screen.findByRole("button", { name: "Reconnect" });
  expect(screen.queryByRole("button", { name: "Start Herdr" })).toBeNull();
  fireEvent.click(resume);
  await screen.findByText("Paired Herdr " + client.id);
  fireEvent.click(screen.getByRole("radio", { name: "Shells" }));
  await screen.findByRole("button", { name: "New shell" });
  expect(api.list).toHaveBeenCalledTimes(2);
  expect(api.list).toHaveBeenLastCalledWith(scope, machine);
  expect(api.open).not.toHaveBeenCalled();
  expect(api.close).not.toHaveBeenCalled();
});

it("refreshes the selected computer and drops stale grants without opening a session", async () => {
  api.list.mockResolvedValueOnce({ folders: [folder], shells: [client], herdr: true });
  let finish!: (inventory: unknown) => void;
  api.list.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  render(<Picker />);
  fireEvent.click(await screen.findByRole("button", { name: "Refresh computers" }));
  fireEvent.click(await screen.findByRole("button", { name: "Studio" }));
  await screen.findByRole("button", { name: "Reconnect" });
  fireEvent.click(screen.getByRole("button", { name: "Refresh projects and sessions" }));
  expect(screen.queryByText(folder)).toBeNull();
  expect(screen.queryByRole("button", { name: "Reconnect" })).toBeNull();
  await act(async () => finish({ folders: ["/new"], shells: [], herdr: false }));
  await screen.findByText("/new");
  expect(await screen.findByText(/Update Misty on Studio/)).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Start Herdr" })).toBeNull();
  expect(api.open).not.toHaveBeenCalled();
  expect(api.close).not.toHaveBeenCalled();
  expect(api.load).toHaveBeenCalledTimes(4);
  expect(api.list).toHaveBeenCalledTimes(2);
});

it("invalidates the open inventory on revoked control and requires a fresh check", async () => {
  api.list.mockResolvedValueOnce({ folders: [folder], shells: [client], herdr: true });
  api.list.mockResolvedValueOnce({ folders: [], shells: [], herdr: true });
  const { rerender } = render(<Picker />);
  fireEvent.click(await screen.findByRole("button", { name: "Studio" }));
  await screen.findByRole("button", { name: "Reconnect" });
  api.control = false;
  rerender(<Picker />);
  await screen.findByText(/remote control is enabled/);
  expect(screen.queryByRole("button", { name: "Reconnect" })).toBeNull();
  api.control = true;
  rerender(<Picker />);
  expect(screen.queryByText(folder)).toBeNull();
  expect(api.list).toHaveBeenCalledTimes(1);
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await screen.findByText("No active personal projects");
  expect(api.list).toHaveBeenCalledTimes(2);
  expect(api.open).not.toHaveBeenCalled();
});

it("does not use an older computer list to connect to the local identity", async () => {
  render(<Picker />);
  const computer = await screen.findByRole("button", { name: "Studio" });
  api.local = "OTHER";
  fireEvent.click(computer);
  await screen.findByRole("button", { name: "Try again" });
  expect(api.list).not.toHaveBeenCalled();
  expect(api.open).not.toHaveBeenCalled();
});

it("suppresses the previous Personal session after the scope changes", () => {
  render(
    <PairedTerminal
      scope="another"
      shell={client}
      picking={false}
      onPick={vi.fn()}
      onSelect={vi.fn()}
    />,
  );
  expect(screen.queryByText("Paired Herdr " + client.id)).toBeNull();
});

it("does not start a paired Herdr client if control is revoked during measurement", async () => {
  api.list.mockResolvedValue({ folders: [folder], shells: [], herdr: true });
  let finish!: (grid: { cols: number; rows: number }) => void;
  vi.spyOn(measurement, "initialHerdrGrid").mockImplementation(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  const { rerender } = render(<Picker />);
  fireEvent.click(await screen.findByRole("button", { name: "Studio" }));
  fireEvent.click(await screen.findByRole("button", { name: "Start Herdr" }));
  api.control = false;
  rerender(<Picker />);
  await screen.findByText(/remote control is enabled/);
  await act(async () => finish({ cols: 120, rows: 40 }));
  expect(api.open).not.toHaveBeenCalled();
});
