import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Button, TooltipProvider } from "@misty/ui";
import { api } from "@/features/agents/context-panel/terminal/ModeTerminal.fixture";
import {
  ModeTerminal,
  openTerminalFolder,
  useModeTerminalTabs,
} from "@/features/agents/context-panel/terminal/ModeTerminal";
import { useTerminalStore } from "@/features/agents/context-panel/terminal/terminal_store";
import {
  activeLayoutView,
  allLayoutViews,
  spaceWindow,
  startWorkspaceSides,
  switchSpaceWindow,
  useProfileWindowStore,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
} from "@/features/app-windows";
import { invokeShortcutCommand } from "@/features/shortcuts";
import { receiveTerminalState } from "@/features/agents/context-panel/terminal/terminal_live";
import { ContinueInWorkbench } from "./ContinueInWorkbench";
import { BottomBarModeContext } from "./bottom_bar_open_context";
import { FloatingTerminalStatus } from "./FloatingTerminalStatus";
import { navigationKey } from "./shell_modes";
import { useShellNavigation } from "./use_shell_navigation";

// Real mode navigation, Workbench title bar, shell tabs and Herdr selections.
// Stop at the PTY boundary. No desktop window or profile is needed here.
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<Record<string, unknown>>()),
  invoke: vi.fn(async () => undefined),
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<Record<string, unknown>>()),
  setBrowserWebviewsSuspended: vi.fn(),
}));
vi.mock("@/features/agents", () => ({
  useAgentAccountId: () => "account",
  get ModeTerminal() {
    return ModeTerminal;
  },
  get useModeTerminalTabs() {
    return useModeTerminalTabs;
  },
}));
vi.mock("@/features/spaces", () => ({
  useWindowSpace: () => ({ id: spaceWindow().spaceId }),
  useSpaceConversationList: () => ({ data: [] }),
  spaceChatPath: (space: string) => `/spaces/${space}/chat`,
}));

const workspace = useWorkspaceStore.getState;
const active = () => activeLayoutView(workspace().layout);
const scope = navigationKey("account", "profile", "window", "alpha");
const button = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const radio = (name: string) => fireEvent.click(screen.getByRole("radio", { name }));

function Shell() {
  const navigation = useShellNavigation((view) => workspace().focusView(view.id));
  return (
    <TooltipProvider>
      <BottomBarModeContext.Provider value={navigation}>
        <Button onClick={() => navigation.switchMode("workbench")}>Workbench</Button>
        <Button onClick={() => navigation.switchMode("terminal")}>Terminal mode</Button>
        {navigation.terminalFocused && (
          <ModeTerminal
            scope={navigation.scope}
            workbenchAction={<ContinueInWorkbench scope={navigation.scope} />}
          />
        )}
        <FloatingTerminalStatus />
      </BottomBarModeContext.Provider>
    </TooltipProvider>
  );
}

let stop: () => void;
beforeEach(() => {
  useProfileWindowStore.setState({
    windowId: "window",
    profile: { id: "profile", name: "Test", order: 0 },
  });
  workspace().reset();
  switchSpaceWindow("alpha");
  stop = startWorkspaceSides();
  workspace().addSurface(workspaceSurfaceFromRoute("/spaces/alpha/workbench")!);
});
afterEach(() => {
  cleanup();
  stop();
  workspace().reset();
  switchSpaceWindow(null);
});

it("round-trips the same Herdr client through Workbench without changing a draft", async () => {
  const editor = active()!;
  workspace().updateViewState(editor.id, { draft: "pending" });
  const client = { id: "tui-" + crypto.randomUUID(), folder: "/project", running: true };
  const peer = { id: "tui-" + crypto.randomUUID(), folder: "/other", running: true };
  api.modeTabs.mockResolvedValueOnce([client, peer]).mockResolvedValue([peer, client]);
  render(<Shell />);
  button("Terminal mode");
  await screen.findByText("Attached to " + client.id);
  const terminal = active()!;
  button("Workbench");
  expect(active()?.id).toBe(editor.id);
  button("Show floating terminal");
  await screen.findByText("Attached to " + client.id);
  expect(screen.getByRole("radio", { name: "Herdr", checked: true })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Choose computer" })).toBeNull();
  button("Open in Terminal mode");
  await screen.findByText("Attached to " + client.id);
  expect(active()?.id).toBe(terminal.id);
  expect(screen.queryByRole("dialog", { name: "Local terminal" })).toBeNull();
  button("Workbench");
  expect(screen.getByRole("dialog", { name: "Local terminal" })).toBeTruthy();
  await screen.findByText("Attached to " + client.id);
  expect(active()?.state).toEqual({ draft: "pending" });
  expect(allLayoutViews(workspace().layout)).toHaveLength(2);
  expect(api.modeTabs.mock.calls).toEqual([[scope], [scope], [scope], [scope]]);
  expect(api.open).not.toHaveBeenCalled();
  expect(api.close).not.toHaveBeenCalled();
  expect(api.pick).not.toHaveBeenCalled();
  expect(api.invoke).not.toHaveBeenCalled();
});

it("shows a requested shell in the panel without replacing the previously selected Herdr client", async () => {
  const client = { id: "tui-" + crypto.randomUUID(), folder: "/work/repo", running: true };
  api.modeTabs.mockResolvedValue([client]);
  render(<Shell />);
  button("Show floating terminal");
  radio("Herdr");
  await screen.findByText("Attached to " + client.id);
  await act(async () => {
    await openTerminalFolder(scope, () => true);
  });
  await screen.findByText(/Attached to mode-terminal-/);
  expect(screen.getByRole("radio", { name: "Shells", checked: true })).toBeTruthy();
  radio("Herdr");
  await screen.findByText("Attached to " + client.id);
  expect(api.open).toHaveBeenCalledExactlyOnceWith(
    expect.stringMatching(/^mode-terminal-/),
    "/work/repo",
    100,
    30,
    false,
    false,
    scope,
  );
  expect(api.close).not.toHaveBeenCalled();
  expect(api.invoke).not.toHaveBeenCalled();
});

it("starts one private Herdr client from Workbench and preserves its detach across expansion", async () => {
  render(<Shell />);
  button("Show floating terminal");
  radio("Herdr");
  fireEvent.click(await screen.findByRole("button", { name: "Start Herdr" }));
  await screen.findByText(/Attached to tui-/);
  const id = api.open.mock.calls[0]![0];
  expect(api.open).toHaveBeenCalledExactlyOnceWith(id, "", 100, 30, false, false, scope);
  api.modeTabs.mockResolvedValue([{ id, folder: "", running: true }]);
  button("Detach Herdr");
  button("Open in Terminal mode");
  await screen.findByRole("button", { name: "Reattach" });
  expect(screen.queryByText(/Attached to/)).toBeNull();
  button("Reattach");
  await screen.findByText("Attached to " + id);
  button("Workbench");
  expect(screen.getByRole("dialog", { name: "Local terminal" })).toBeTruthy();
  await screen.findByText("Attached to " + id);
  act(() => switchSpaceWindow("beta"));
  expect(screen.queryByText(/Attached to/)).toBeNull();
  api.modeTabs.mockResolvedValue([]);
  button("Workbench");
  expect(screen.queryByRole("dialog", { name: "Local terminal" })).toBeNull();
  button("Show floating terminal");
  expect(screen.queryByText(/Attached to/)).toBeNull();
  expect(screen.getByRole("radio", { name: "Shells", checked: true })).toBeTruthy();
  expect(api.modeTabs).toHaveBeenLastCalledWith(
    navigationKey("account", "profile", "window", "beta"),
  );
  expect(api.open).toHaveBeenCalledOnce();
  expect(api.close).not.toHaveBeenCalled();
  expect(api.pick).not.toHaveBeenCalled();
  expect(api.invoke).not.toHaveBeenCalled();
});

it("carries the focused split and explicit shell detach between the two modes", async () => {
  const legacy = useTerminalStore.getState().newTab("t3", "/legacy");
  render(<Shell />);
  button("Show floating terminal");
  button("New terminal");
  await screen.findByText(/Attached to mode-terminal-scratch-/);
  button("Split right");
  await waitFor(() => expect(screen.getAllByText(/Attached to/)).toHaveLength(2));
  const second = api.open.mock.calls[1]![0];
  const focused = () =>
    document
      .querySelector("[data-terminal-pane][data-focused]")
      ?.getAttribute("data-terminal-pane");
  expect(focused()).toBe(second);
  button("Open in Terminal mode");
  expect(focused()).toBe(second);
  expect(screen.getByRole("radio", { name: "Shells", checked: true })).toBeTruthy();
  const target = screen.getByText("Attached to " + second);
  fireEvent.keyDown(target, { key: "b", ctrlKey: true });
  fireEvent.keyDown(target, { key: "q" });
  button("Workbench");
  expect(screen.queryByRole("dialog", { name: "Local terminal" })).toBeNull();
  button("Show floating terminal");
  expect(screen.queryByText(/Attached to/)).toBeNull();
  button("Reattach");
  expect(focused()).toBe(second);
  expect(useTerminalStore.getState().activeByChat.t3).toBe(legacy);
  expect(api.open).toHaveBeenCalledTimes(2);
  expect(api.close).not.toHaveBeenCalled();
  expect(api.invoke).not.toHaveBeenCalled();
});

it("continues the selected local client with the toolbar and floating terminal shortcut", async () => {
  const editor = active()!;
  const client = { id: "tui-" + crypto.randomUUID(), folder: "", running: true };
  api.modeTabs.mockResolvedValue([client]);
  render(<Shell />);
  button("Terminal mode");
  await screen.findByText("Attached to " + client.id);
  button("Continue in Workbench");
  expect(active()?.id).toBe(editor.id);
  await screen.findByText("Attached to " + client.id);
  button("Open in Terminal mode");
  await screen.findByText("Attached to " + client.id);
  act(() => {
    expect(invokeShortcutCommand("workspace.floating_terminal")).toBe(true);
  });
  expect(active()?.id).toBe(editor.id);
  expect(screen.getByRole("dialog", { name: "Local terminal" })).toBeTruthy();
  await screen.findByText("Attached to " + client.id);
  expect(api.open).not.toHaveBeenCalled();
  expect(api.close).not.toHaveBeenCalled();
  expect(api.invoke).not.toHaveBeenCalled();
  expect(api.pick).not.toHaveBeenCalled();
});

it("preserves manual terminal presentation and verifies fresh chat on a local handoff", async () => {
  render(<Shell />);
  button("Show floating terminal");
  await act(async () => {
    await openTerminalFolder(scope, () => true);
  });
  const id = api.open.mock.calls[0]![0];
  const state = { id, agent: "codex", state: "idle" as const, title: "Code" };
  const projection = (text: string) => ({
    engine: "codex",
    title: "Test",
    messages: [{ role: "assistant", text }],
  });
  api.chat.mockResolvedValue(projection("Old answer"));
  act(() => receiveTerminalState(state));
  await screen.findByText("Old answer");
  button("Back to terminal");
  api.chat.mockResolvedValue(projection("New answer"));
  button("Open in Terminal mode");
  await waitFor(() =>
    expect(screen.getByRole("radio", { name: "Chat" }).hasAttribute("disabled")).toBe(false),
  );
  expect(screen.getByRole("radio", { name: "Terminal", checked: true })).toBeTruthy();
  expect(screen.queryByText("New answer")).toBeNull();
  radio("Chat");
  expect(screen.getByText("New answer")).toBeTruthy();
  api.chat.mockResolvedValue(null);
  button("Continue in Workbench");
  await screen.findByText("Attached to " + id);
  expect(screen.queryByText("New answer")).toBeNull();
  expect(api.open).toHaveBeenCalledTimes(1);
  expect(api.close).not.toHaveBeenCalled();
});

it("keeps one terminal viewer when Workbench is in another split", async () => {
  const editor = active()!;
  const editorPane = workspace().layout.focusedPaneId;
  const id = "tui-" + crypto.randomUUID();
  api.modeTabs.mockResolvedValue([{ id, folder: "", running: true }]);
  render(<Shell />);
  button("Terminal mode");
  await screen.findByText("Attached to " + id);
  const terminal = active()!;
  act(() => {
    const side = workspace().splitPane(editorPane, "right", terminal.id);
    expect(side).toBeTruthy();
    workspace().focusView(terminal.id);
  });
  button("Continue in Workbench");
  expect(active()?.id).toBe(editor.id);
  expect(screen.queryByRole("dialog", { name: "Local terminal" })).toBeNull();
  expect(api.modeTabs).toHaveBeenCalledOnce();
  expect(api.open).not.toHaveBeenCalled();
  expect(api.close).not.toHaveBeenCalled();
});

it("searches only local Shells tabs and jumps to a split without starting another session", async () => {
  if (!Element.prototype.scrollIntoView) Element.prototype.scrollIntoView = () => {};
  if (!globalThis.ResizeObserver)
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
  const legacy = useTerminalStore.getState().newTab("t3", "/legacy", "T3 private");
  useTerminalStore.getState().newTab("mode-terminal:beta", "/elsewhere", "Other Space");
  render(<Shell />);
  button("Show floating terminal");
  button("New terminal");
  const pane = await screen.findByText(/Attached to mode-terminal-scratch-/);
  const first = api.open.mock.calls[0]![0];
  act(() =>
    receiveTerminalState({
      id: first,
      agent: "codex",
      state: "blocked",
      customLabel: "Review pending",
      title: "Terminal",
    }),
  );
  button("Split right");
  await waitFor(() => expect(screen.getAllByText(/Attached to/)).toHaveLength(2));
  button("New terminal");
  await waitFor(() => expect(screen.getAllByText(/Attached to/)).toHaveLength(1));
  expect(pane.isConnected).toBe(false);
  const target = screen.getByText(/Attached to/);
  fireEvent.keyDown(target, { key: "b", ctrlKey: true });
  fireEvent.keyDown(target, { key: "w" });
  const input = await screen.findByPlaceholderText("Find a tab, pane, folder or agent");
  expect(screen.getAllByRole("option")).toHaveLength(3);
  expect(screen.queryByText("T3 private")).toBeNull();
  expect(screen.queryByText("Other Space")).toBeNull();
  fireEvent.change(input, { target: { value: "waiting codex" } });
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
  fireEvent.keyDown(input, { key: "Enter" });
  await waitFor(() =>
    expect(screen.queryByPlaceholderText("Find a tab, pane, folder or agent")).toBeNull(),
  );
  expect(screen.getByRole("dialog", { name: "Local terminal" })).toBeTruthy();
  const focused = () =>
    document
      .querySelector("[data-terminal-pane][data-focused]")
      ?.getAttribute("data-terminal-pane");
  expect(focused()).toBe(first);
  button("Open in Terminal mode");
  expect(focused()).toBe(first);
  expect(useTerminalStore.getState().activeByChat.t3).toBe(legacy);
  expect(api.open).toHaveBeenCalledTimes(3);
  expect(api.close).not.toHaveBeenCalled();
  expect(api.pick).not.toHaveBeenCalled();
  expect(api.invoke).not.toHaveBeenCalled();
  vi.unstubAllGlobals();
});

it("keeps the floating Herdr client open while renaming it, then carries its label into Terminal", async () => {
  const id = "tui-" + crypto.randomUUID();
  api.modeTabs.mockResolvedValue([{ id, folder: "", running: true }]);
  render(<Shell />);
  button("Show floating terminal");
  radio("Herdr");
  await screen.findByText("Attached to " + id);
  fireEvent.keyDown(screen.getByRole("button", { name: "Herdr sessions" }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Rename Herdr session" }));
  fireEvent.change(await screen.findByRole("textbox", { name: "Name" }), {
    target: { value: "Review" },
  });
  button("Save");
  await waitFor(() => expect(screen.queryByRole("textbox")).toBeNull());
  expect(api.label).toHaveBeenCalledExactlyOnceWith(scope, id, "Review");
  act(() =>
    receiveTerminalState({ id, agent: null, state: "idle", title: null, customLabel: "Review" }),
  );
  expect(screen.getByText("Review")).toBeTruthy();
  expect(screen.getByRole("dialog", { name: "Local terminal" })).toBeTruthy();
  button("Open in Terminal mode");
  await screen.findByText("Attached to " + id);
  expect(screen.getByText("Review")).toBeTruthy();
  expect(api.open).not.toHaveBeenCalled();
  expect(api.close).not.toHaveBeenCalled();
  expect(api.invoke).not.toHaveBeenCalled();
});
