import { sessionDestination } from "./workbench/workspaces/open_workspace_session";
vi.mock("./workbench/workspaces/open_workspace_session", () => ({
  sessionDestination: vi.fn(() => "/work?workspace=task"),
}));
import { useContext } from "react";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, it, expect, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { deferred } from "@/tests/deferred";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { dispatchShortcutEvent, invokeShortcutCommand } from "@/features/shortcuts";
import { AgentDashboardContext, BottomBarModeContext } from "./bottom_bar_open_context";
import { AgentDashboardHost } from "./AgentDashboardHost";

const state = vi.hoisted(() => ({
  account: "account",
  identity: { spaceId: "space" },
  read: vi.fn(),
  control: vi.fn(),
  mode: vi.fn(),
  threads: vi.fn(),
  suspend: vi.fn(),
  reveal: vi.fn(),
}));
vi.mock("@/features/agents", () => ({
  readResourceSessions: state.read,
  controlResourceSession: state.control,
}));
vi.mock("@/features/spaces", () => ({
  useWindowSpace: () => ({ id: "space" }),
  useDashboardThreads: state.threads,
}));
vi.mock("@/features/app-windows", () => ({
  setBrowserWebviewsSuspended: state.suspend,
  useSpaceWindowStore: (get: (s: typeof state) => string) => get(state),
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("./shell_modes", () => ({
  navigationKey: (...args: string[]) => args.join("-"),
  globalScopeKey: (a: string, p: string, w: string) => [a, p, w, state.identity.spaceId].join("-"),
  globalPagePath: (page: string) => state.identity.spaceId + "/" + page,
  localPagePath: (space: string, page: string) => space + "/" + page,
  useNavigationOwner: () => ({ account: state.account, profile: "profile", windowId: "window" }),
}));
vi.mock("./use_shell_navigation", () => ({ revealDestination: state.reveal }));
vi.mock("@/features/settings", () => ({
  useSettingsStore: {
    getState: () => ({
      shortcuts: {
        detectedPlatform: "macos",
        overrides: [],
        effectiveBindings: [{ commandId: "dashboard.toggle", primary: "Cmd+F9", alternate: null }],
      },
    }),
  },
  settingsBoolean: () => false,
}));
const key = { code: "F9", key: "F9", metaKey: true };
const shell = {
  id: "pty",
  folder: "folder",
  label: "Review",
  workspace: "project",
  agent: "Claude",
  state: "working",
};
function Trigger() {
  const show = useContext(AgentDashboardContext)?.show;
  return (
    <button type="button" disabled={!show} onClick={show}>
      Review agents
    </button>
  );
}
function fixture(mode: "humans" | "workbench" = "workbench", hidden = false) {
  return (
    <TooltipProvider>
      <BottomBarModeContext.Provider value={{ mode, openSurface: state.mode }}>
        <AgentDashboardHost>{hidden ? null : <Trigger />}</AgentDashboardHost>
      </BottomBarModeContext.Provider>
    </TooltipProvider>
  );
}
const runtime = (event: KeyboardEvent) => dispatchShortcutEvent(event);
beforeEach(() => {
  state.account = "account";
  state.identity.spaceId = "space";
  state.control.mockResolvedValue(undefined);
  state.read.mockResolvedValue([
    shell,
    { ...shell, id: "other", label: "Private", agent: null },
    { ...shell, id: "unknown", label: "Inactive", state: "unknown" },
  ]);
  state.threads.mockImplementation(
    (_account: string, _space: string, reveal: (r: string) => void) => ({
      cards: [
        {
          id: "thread",
          source: "thread",
          title: "Build",
          detail: "Pending",
          agent: "Codex",
          lane: "attention",
          onOpen: () => reveal("space/agent/thread"),
        },
      ],
      loading: false,
    }),
  );
  window.addEventListener("keydown", runtime, true);
});
afterEach(() => {
  window.removeEventListener("keydown", runtime, true);
  cleanup();
  vi.resetAllMocks();
});

it("opens on the customized key without a status item, filters scoped sessions and closes in the field", async () => {
  render(fixture("workbench", true));
  expect(state.read).not.toHaveBeenCalled();
  expect(state.threads).not.toHaveBeenCalled();
  expect(fireEvent.keyDown(document.body, key)).toBe(false);
  await screen.findByText("Review");
  expect(state.read).toHaveBeenCalledExactlyOnceWith("account-profile-window-space");
  expect(state.threads).toHaveBeenCalledWith("account", "space", expect.any(Function));
  expect(screen.queryByText("Private")).toBeNull();
  expect(screen.queryByText("Inactive")).toBeNull();
  const field = screen.getByLabelText("Find agent sessions");
  expect(fireEvent.keyDown(field, { ...key, repeat: true })).toBe(false);
  expect(screen.getByRole("dialog")).toBeTruthy();
  expect(fireEvent.keyDown(field, key)).toBe(false);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(state.suspend.mock.calls).toEqual([
    [true, "agent-dashboard"],
    [false, "agent-dashboard"],
  ]);
  expect(state.control).not.toHaveBeenCalled();
});

it("rechecks the precise shell before revealing and opens an existing thread by its route", async () => {
  render(fixture());
  fireEvent.click(screen.getByText("Review agents"));
  fireEvent.click(await screen.findByText("Review"));
  expect(state.control).toHaveBeenCalledExactlyOnceWith(
    "account-profile-window-space",
    shell,
    "reveal",
    expect.any(Function),
  );
  await waitFor(() =>
    expect(sessionDestination).toHaveBeenCalledExactlyOnceWith("account-profile-window-space", shell),
  );
  expect(screen.queryByRole("dialog")).toBeNull();
  act(() => {
    expect(invokeShortcutCommand("dashboard.toggle")).toBe(true);
  });
  fireEvent.click(await screen.findByText("Build"));
  expect(state.reveal).toHaveBeenLastCalledWith("space/agent/thread", expect.any(Function));
  expect(state.control).toHaveBeenCalledOnce();
});

it("drops pending shell navigation after a switch and clears an open dashboard on sign-out", async () => {
  const pending = deferred<void>();
  state.control.mockReturnValue(pending.promise);
  const view = render(fixture());
  fireEvent.click(screen.getByText("Review agents"));
  fireEvent.click(await screen.findByText("Review"));
  const current = state.control.mock.calls[0]![3];
  expect(current()).toBe(true);
  state.account = "new-account";
  view.rerender(fixture());
  expect(current()).toBe(false);
  await act(async () => pending.resolve());
  expect(state.mode).not.toHaveBeenCalled();
  expect(screen.queryByRole("dialog")).toBeNull();
  fireEvent.click(screen.getByText("Review agents"));
  await screen.findByText("Review");
  act(() => window.dispatchEvent(new Event(apiSessionInvalidEvent)));
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("stays available across social views and disables controls with incomplete Space ownership", () => {
  const view = render(fixture("humans"));
  expect(invokeShortcutCommand("dashboard.toggle")).toBe(true);
  state.identity.spaceId = "other";
  view.rerender(fixture("workbench"));
  expect(invokeShortcutCommand("dashboard.toggle")).toBe(false);
  fireEvent.click(screen.getByText("Review agents"));
  expect(state.read).not.toHaveBeenCalled();
  expect(state.threads).not.toHaveBeenCalled();
});
