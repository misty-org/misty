import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { HubTerminalPane } from "./HubTerminalPane";
import { HubControlBar } from "./HubControlBar";
import { defaultWorkspaceState } from "./hub_workspaces";

const host = vi.hoisted(() => ({
  folder: "",
  loaded: true,
  failed: false,
  close: vi.fn(),
  seen: vi.fn(),
  refresh: vi.fn(),
}));
vi.mock("@/features/agents", () => ({
  useChatFolder: () => host,
  useTerminalLive: () => ({}),
  terminalAPI: { close: host.close },
  ModeTerminal: ({ scope }: { scope: string }) => <div>Scoped {scope}</div>,
  TerminalView: (props: { id: string; cwd: string; attachOnly: boolean; onGone: () => void }) => {
    host.seen(props);
    return (
      <div>
        <span>{props.id}</span>
        <span>{props.cwd}</span>
        <button onClick={props.onGone}>End fixture</button>
      </div>
    );
  },
}));
const kept = { id: "kept", folder: "/local/project", title: "Work", shown: true, running: true };
const common = {
  scope: "space-a",
  paneKey: "pane",
  conversationId: "chat",
  onTerminalsChanged: host.refresh,
  terminals: [kept],
};
const attached = { ...common, initialTerminalId: kept.id, initialFolder: kept.folder };
afterEach(cleanup);
beforeEach(() => {
  vi.clearAllMocks();
  host.folder = "";
  host.loaded = true;
  host.failed = false;
  host.close.mockResolvedValue(undefined);
});
it("opens the scoped terminal without choosing a folder, including when the chat folder lookup fails", () => {
  const view = render(<HubTerminalPane {...common} />);
  expect(screen.getByText("Scoped space-a")).toBeTruthy();
  host.failed = true;
  host.loaded = false;
  view.rerender(<HubTerminalPane {...common} scope="space-b" conversationId="different" />);
  expect(screen.getByText("Scoped space-b")).toBeTruthy();
  expect(host.seen).not.toHaveBeenCalled();
});
it("matches saved links against local terminal inventory and never opens a stale folder", () => {
  host.folder = "/other";
  const view = render(<HubTerminalPane {...attached} terminals={[]} />);
  expect(host.seen).not.toHaveBeenCalled();
  view.rerender(<HubTerminalPane {...attached} initialFolder="/other" />);
  expect(host.seen).not.toHaveBeenCalled();
  view.rerender(<HubTerminalPane {...attached} />);
  expect(host.seen).toHaveBeenLastCalledWith(
    expect.objectContaining({ id: "kept", cwd: kept.folder, attachOnly: true }),
  );
  view.rerender(<HubTerminalPane {...attached} scope="space-b" terminals={[]} />);
  expect(screen.queryByText(kept.folder)).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Show Terminal" }));
  expect(screen.getByText("Scoped space-b")).toBeTruthy();
  expect(host.close).not.toHaveBeenCalled();
});
it("never relaunches an ended shell when the user opens a saved layout", () => {
  const view = render(<HubTerminalPane {...attached} />);
  fireEvent.click(screen.getByRole("button", { name: "End fixture" }));
  expect(host.refresh).toHaveBeenCalledOnce();
  view.rerender(<HubTerminalPane {...attached} terminals={[]} />);
  expect(screen.getByText("This shell is unavailable")).toBeTruthy();
  expect(screen.queryByText(kept.folder)).toBeNull();
  expect(host.close).not.toHaveBeenCalled();
});
it("requires a separate action to open a detached shell that might need to start again", () => {
  render(<HubTerminalPane {...attached} terminals={[{ ...kept, shown: false }]} />);
  expect(host.seen).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Open shell" }));
  expect(host.seen).toHaveBeenLastCalledWith(
    expect.objectContaining({ id: "kept", cwd: kept.folder, attachOnly: false }),
  );
});
it("offers local project shells under This computer and can add a new scoped terminal pane", async () => {
  const { workspaces } = defaultWorkspaceState();
  const onAddPane = vi.fn();
  render(
    <TooltipProvider>
      <HubControlBar
        workspaces={workspaces}
        activeWorkspace={workspaces[0]!}
        focusedLabel="main"
        orchestratorName="main"
        hasBackdrop={false}
        terminals={[]}
        needsYouThreads={[]}
        recentThreads={[]}
        onSelectWorkspace={vi.fn()}
        onCreateWorkspace={vi.fn()}
        onRenameWorkspace={vi.fn()}
        onDeleteWorkspace={vi.fn()}
        onResetWorkspace={vi.fn()}
        onAddPane={onAddPane}
        onAttachTerminal={vi.fn()}
        onOpenThread={vi.fn()}
      />
    </TooltipProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Terminals on This computer, 0 shells" }));
  expect(await screen.findByText("No open project shells on this computer.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Add terminal pane" }));
  expect(onAddPane).toHaveBeenCalledWith("terminal");
});
