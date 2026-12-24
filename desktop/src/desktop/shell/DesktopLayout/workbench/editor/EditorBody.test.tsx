import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useContext, type ReactNode } from "react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider, type WorkspaceEntry } from "@misty/ui";
import { openTool, ToolHostContext } from "@/features/agents/tool_host";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import {
  leaveWorkspaceSession,
  showWorkspaceSession,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_session_view";
import { EditorBody } from "./EditorBody";

const scope = '["me","p1","w1",null]';
const target = "sess_11111111";
const entry: WorkspaceEntry = {
  id: "local-11111111-1111-4111-8111-111111111111",
  name: "misty-ui",
  status: "in-progress",
  archived: false,
  lastActivityAt: 1,
};
const refreshFolder = vi.hoisted(() => vi.fn());
const folder = vi.hoisted(() => ({ path: "/repo", git: null }));
const verified = vi.hoisted(() => ({ error: undefined as string | undefined }));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/os", async (original) => ({
  ...(await original<object>()),
  browserAvailable: () => false,
}));
vi.mock("@/shared/lib/checkout_updates", () => ({
  useCheckoutUpdates: () => {},
  useLiveCheckout: () => {},
  checkoutFilesChanged: () => {},
  checkoutChanged: () => {},
}));
vi.mock(`@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_checkout_status`, () => ({
  useWorkspaceCheckoutStatus: () => {},
}));
vi.mock(`@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspacePreview`, () => ({
  useWorkspacePreview: () => ({ surface: null, recovery: null }),
}));
vi.mock(`@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_folder`, () => ({
  useWorkspaceFolder: () => "/repo",
  useVerifiedFolder: () => ({
    folder: verified.error ? undefined : folder,
    error: verified.error,
    refresh: refreshFolder,
    busy: false,
  }),
  readWorkspaceFolder: vi.fn(),
  getWorkspaceFolders: () => ({}),
}));
vi.mock(`@/desktop/shell/DesktopLayout/workbench/workspaces/use_workspace_sessions`, () => ({
  useWorkspaceSessions: () => ({
    sessions: [],
    error: undefined,
    refresh: () => Promise.resolve(),
    stop: () => Promise.resolve(),
  }),
  copySessionId: () => Promise.resolve(),
}));
vi.mock(`@/desktop/shell/DesktopLayout/workbench/workspaces/use_workspace_agent_launcher`, () => ({
  useWorkspaceAgentLauncher: () => ({
    options: [],
    discover: () => {},
    discovering: false,
    launching: false,
    start: () => Promise.resolve(false),
    loading: false,
    error: null,
  }),
}));
vi.mock(`@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceChatTabs`, () => ({
  WorkspaceChatTabs: () => null,
}));
vi.mock(`@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceTerminal`, () => ({
  WorkspaceTerminal: () => <div>shell</div>,
}));
vi.mock(`@/desktop/shell/DesktopLayout/workbench/workspaces/RetainedTerminals`, () => ({
  DockSlot: () => null,
  RetainedTerminals: () => null,
  createTerminalDock: () => document.createElement("div"),
  isScopedTerminalId: () => false,
}));
vi.mock(`@/desktop/shell/DesktopLayout/workbench/workspaces/files/WorkspaceFileTreeBlock`, () => ({
  WorkspaceFileTreeBlock: () => <div>file tree</div>,
}));
vi.mock(`@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceChangesPane`, () => ({
  WorkspaceChangesPane: () => <div>changed files</div>,
}));
vi.mock("@/desktop/shell/DesktopLayout/shell_modes", async (original) => ({
  ...(await original<object>()),
  useNavigationOwner: () => ({ account: "me", profile: "p1", windowId: "w1" }),
}));
vi.mock("@/features/spaces", () => ({
  useProjectListResource: () => ({ data: [] }),
  useProjectRepositoryStore: () => undefined,
}));
vi.mock("@/features/devices/hub", () => ({ SimulatorSection: () => <div>phone</div> }));
// A light frame with a real field: only what the chat shows matters here.
vi.mock("./EditorAgentBlock", async () => {
  const { useSessionDraft } =
    await import("@/desktop/shell/DesktopLayout/workbench/workspaces/use_session_draft");
  function Chat(): ReactNode {
    const [draft, setDraft] = useSessionDraft(scope, entry.id, target);
    const hosted = useContext(ToolHostContext) !== null;
    return (
      <div data-testid="chat" data-hosted={String(hosted)}>
        <input aria-label="message" value={draft} onChange={(e) => setDraft(e.target.value)} />
      </div>
    );
  }
  return { EditorAgentBlock: Chat };
});

const page = () => (
  <MemoryRouter>
    <TooltipProvider>
      <EditorBody entry={entry} entries={[entry]} scope={scope} tabId="tab" />
    </TooltipProvider>
  </MemoryRouter>
);
const press = (key: string, code: string, extra: KeyboardEventInit = {}) =>
  act(() => {
    dispatchShortcutEvent(
      new KeyboardEvent("keydown", { key, code, metaKey: true, cancelable: true, ...extra }),
    );
  });

afterEach(() => {
  cleanup();
  verified.error = undefined;
  refreshFolder.mockClear();
  leaveWorkspaceSession(scope, entry.id);
  useSidePanel.setState({ tabs: [], panes: [], active: null, activeTabId: null });
});

it("shows and hides a block without losing the message being written", async () => {
  showWorkspaceSession(scope, entry.id, { kind: "agent", title: "Claude", target, mode: "chat" });
  render(page());
  const field = await screen.findByLabelText("message");
  fireEvent.change(field, { target: { value: "half a thought" } });
  press("å", "KeyA", { altKey: true });
  expect(screen.queryByLabelText("message")).toBeNull();
  press("å", "KeyA", { altKey: true });
  expect((screen.getByLabelText("message") as HTMLInputElement).value).toBe("half a thought");
});

it("draws the chat's tools as blocks, never as a side panel in the chat", async () => {
  render(page());
  expect((await screen.findByTestId("chat")).dataset.hosted).toBe("true");
  expect(screen.queryByText("phone")).toBeNull();
  act(() => openTool("simulator"));
  expect(screen.getByText("phone")).toBeTruthy();
  expect(useSidePanel.getState().panes).toEqual([]);
});

it("checks the folder again on return and offers a retry when it is gone", async () => {
  verified.error = "This folder is gone.";
  render(page());
  fireEvent(window, new Event("focus"));
  expect(refreshFolder).toHaveBeenCalledTimes(1);
  fireEvent.click(await screen.findByText("Folder unavailable. Retry"));
  expect(refreshFolder).toHaveBeenCalledTimes(2);
});
