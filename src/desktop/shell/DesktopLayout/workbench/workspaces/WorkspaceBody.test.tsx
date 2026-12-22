import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { WorkspaceEntry } from "@misty/ui";
import { WorkspaceBody } from "./WorkspaceBody";
import { leaveWorkspaceSession, showWorkspaceSession } from "./workspace_session_view";

const panel = vi.hoisted(() => ({ open: false }));
const agentA = "mode-terminal-agent-11111111-1111-4111-8111-111111111111";
const agentB = "mode-terminal-agent-22222222-2222-4222-8222-222222222222";
const scope = '["me","p1","w1",null]';
const entry: WorkspaceEntry = {
  id: "local-11111111-1111-4111-8111-111111111111",
  name: "misty-ui",
  status: "in-progress",
  archived: false,
  lastActivityAt: 1,
};

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/lib/checkout_updates", () => ({ useCheckoutUpdates: () => {} }));
vi.mock("./workspace_checkout_status", () => ({ useWorkspaceCheckoutStatus: () => {} }));
vi.mock("./files/workspace_drafts", () => ({
  useWorkspaceDrafts: Object.assign(() => ({}), { getState: () => ({ drafts: new Map() }) }),
}));
vi.mock("./files/use_file_commands", () => ({ useFileCommands: () => ({ current: null }) }));
vi.mock("./files/workspace_file_target", () => ({
  useWorkspaceFileTarget: () => ({ unavailable: [], request: undefined, close: () => {} }),
}));
vi.mock("./WorkspacePreview", () => ({
  useWorkspacePreview: () => ({ surface: undefined, recovery: null }),
}));
vi.mock("./workspace_folder", () => ({
  useWorkspaceFolder: () => "/repo",
  useVerifiedFolder: () => ({
    folder: { path: "/repo", git: null },
    error: undefined,
    refresh: () => {},
    busy: false,
  }),
  readWorkspaceFolder: vi.fn(),
}));
vi.mock("./use_workspace_sessions", () => ({
  useWorkspaceSessions: () => ({
    sessions: [
      { id: agentA, label: "Claude Code", agent: "claude", state: "idle", folder: "/repo" },
      { id: agentB, label: "Codex", agent: "codex", state: "idle", folder: "/repo" },
    ],
    error: undefined,
    refresh: () => Promise.resolve(),
    stop: () => Promise.resolve(),
  }),
  copySessionId: () => Promise.resolve(),
}));
vi.mock("./workspace_terminals", () => ({
  dropWorkspaceShell: () => {},
  readWorkspaceShells: () => Promise.resolve([]),
  selectWorkspaceShell: () => {},
  showWorkspaceShell: () => {},
  useWorkspaceShells: () => ({ items: [], active: undefined }),
}));
vi.mock("./use_workspace_agent_launcher", () => ({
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
vi.mock("./use_chat_drafts", () => ({
  useChatDrafts: () => ({
    items: [],
    current: undefined,
    prompt: "",
    setPrompt: () => {},
    create: () => {},
    remove: () => {},
  }),
}));
vi.mock("@/desktop/shell/DesktopLayout/shell_modes", () => ({
  useNavigationOwner: () => ({ account: "me", profile: "p1", windowId: "w1" }),
}));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewShown: () => true,
  useWorkspaceViewFocused: () => true,
  spaceWindow: () => ({ spaceId: null }),
  useSpaceWindowStore: Object.assign(
    (selector: (s: { identity: { spaceId: null } }) => unknown) =>
      selector({ identity: { spaceId: null } }),
    {
      subscribe: () => () => {},
      getState: () => ({ identity: { spaceId: null } }),
    },
  ),
}));
vi.mock("@/features/spaces", () => ({
  ProjectDiffsView: () => null,
  agentChannelPagePort: { maybe: () => undefined },
  useProjectListResource: () => ({ data: [] }),
  useProjectRepositoryStore: () => undefined,
  useSpaceConversationList: () => ({ data: [] }),
}));
vi.mock("@/features/settings", async (original) => ({
  ...(await original<object>()),
  openSettings: () => {},
}));
vi.mock("@/features/settings/chat_options", () => ({
  useChatOptions: () => ({ workLayout: "chat" }),
}));
vi.mock("@/features/sessions", () => ({
  useSessionRegistry: (selector: (s: { findByRuntimeId: () => undefined }) => unknown) =>
    selector({ findByRuntimeId: () => undefined }),
}));
vi.mock("@/features/devices/hub", () => ({ SimulatorSection: () => null }));
vi.mock("@/desktop/shell/DesktopLayout/workbench/WorkspaceDeviceMenu", () => ({
  WorkspaceDeviceMenu: () => <button type="button">Mac</button>,
}));
vi.mock("@/features/agents/work_screens", () => import("@/features/agents"));
vi.mock("@/features/spaces/space_screens", () => import("@/features/spaces"));
vi.mock("@/features/agents", async () => {
  const { useContext } = await import("react");
  const { WorkspaceToolsContext } = await import("@/features/agents/context-panel/workspace_tools");
  const { useTerminalLive } =
    await import("@/features/agents/context-panel/terminal/terminal_live");
  return {
    WorkspaceToolsContext,
    AgentAvatar: () => null,
    AgentWorkspaceFrame: ({ children }: { children: React.ReactNode }) => {
      const tools = useContext(WorkspaceToolsContext);
      return (
        <div>
          {children}
          {panel.open && <aside>{tools.terminal?.render()}</aside>}
        </div>
      );
    },
    DraftDictation: () => null,
    MistyComposer: () => <div data-testid="misty-composer" />,
    TerminalView: ({ id, projection }: { id: string; projection?: React.ReactNode }) => (
      <div data-testid={`terminal-${id}`} data-has-projection={String(projection !== null)}>
        terminal:{id}
      </div>
    ),
    chatToolInfo: { activity: { name: "Overview", icon: () => null } },
    controlResourceSession: vi.fn(),
    modeTerminalFolder: () => undefined,
    openLinkedTerminal: vi.fn(),
    openScratchTerminal: vi.fn(),
    readResourceSessions: () => Promise.resolve([]),
    sidePanelShown: () => false,
    sidePanelWidened: () => false,
    subscribeTerminalOutput: () => () => {},
    aiSurfaceAPI: { cancelInvocation: vi.fn().mockResolvedValue({ state: "canceled" }) },
    runOnEngine: vi.fn().mockResolvedValue({ runId: "run-1", text: "" }),
    watchTurnItems: vi.fn(),
    terminalAPI: { close: vi.fn(), write: vi.fn() },
    useSidePanel: Object.assign(
      (selector: (s: { panes: string[]; activity: boolean }) => unknown) =>
        selector({ panes: panel.open ? ["terminal"] : [], activity: false }),
      {
        getState: () => ({
          open: () => {},
          close: () => {},
          toggleActivity: () => {},
          togglePanel: () => {},
        }),
      },
    ),
    useTerminalChat: () => ({ view: undefined }),
    useTerminalLive,
  };
});

beforeEach(() => {
  leaveWorkspaceSession(scope, entry.id);
});

afterEach(() => {
  panel.open = false;
  cleanup();
  leaveWorkspaceSession(scope, entry.id);
});

it("mounts retained local agent terminals into the workspace dock so the pane is never blank", () => {
  showWorkspaceSession(scope, entry.id, {
    kind: "agent",
    title: "Claude Code",
    target: agentA,
    mode: "chat",
  });

  const { rerender } = render(
    <MemoryRouter>
      <WorkspaceBody entry={entry} entries={[entry]} scope={scope} />
    </MemoryRouter>,
  );

  const dock = document.querySelector('[data-slot="retained-terminals"]');
  expect(dock).toBeTruthy();

  const first = screen.getByTestId(`terminal-${agentA}`);
  const second = screen.getByTestId(`terminal-${agentB}`);
  expect(dock!.contains(first)).toBe(true);
  expect(dock!.contains(second)).toBe(true);
  expect(first.parentElement!.hidden).toBe(false);
  expect(second.parentElement!.hidden).toBe(true);
  expect(first.dataset.hasProjection).toBe("false");
  expect(first.closest("[hidden]")).not.toBeNull();
  panel.open = true;
  rerender(
    <MemoryRouter>
      <WorkspaceBody entry={entry} entries={[entry]} scope={scope} />
    </MemoryRouter>,
  );
  expect(screen.getByRole("complementary").contains(first)).toBe(true);
  expect(screen.getByTestId(`terminal-${agentA}`)).toBe(first);
  expect(screen.getByTestId("misty-composer")).toBeTruthy();

  showWorkspaceSession(scope, entry.id, {
    kind: "agent",
    title: "Codex",
    target: agentB,
    mode: "chat",
  });
  rerender(
    <MemoryRouter>
      <WorkspaceBody entry={entry} entries={[entry]} scope={scope} />
    </MemoryRouter>,
  );

  expect(first.parentElement!.hidden).toBe(true);
  expect(second.parentElement!.hidden).toBe(false);
});
