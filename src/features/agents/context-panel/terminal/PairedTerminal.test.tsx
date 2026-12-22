import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import PairedTerminal from "./PairedTerminal";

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
const client = { id: "tui-paired-existing", folder, machine, scope };

beforeEach(() => {
  vi.resetAllMocks();
  api.control = true;
  api.local = "local";
});
afterEach(cleanup);
afterEach(() => vi.restoreAllMocks());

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
