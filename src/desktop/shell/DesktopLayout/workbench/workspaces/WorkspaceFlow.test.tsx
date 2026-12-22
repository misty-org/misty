import { useContext, type ReactNode } from "react";
import { WorkspaceToolsContext } from "@/features/agents/context-panel/workspace_tools";
import type { Space } from "@/features/spaces";
import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import {
  activeLayoutView,
  allLayoutViews,
  spaceWindow,
  startWorkspaceSides,
  switchSpaceWindow,
  useProfileWindowStore,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type WorkspaceView,
} from "@/features/app-windows";

import { globalScopeKey } from "@/desktop/shell/DesktopLayout/shell_modes";
import { bindWorkspaceFolder, useWorkspaceFolder } from "./workspace_folder";
import { WorkspaceCommands } from "./WorkspaceCommands";
import { WorkspaceHome } from "./WorkspaceHome";
import {
  createLocalWorkspace,
  normalizeCatalog,
  requestWorkspace,
  updateLocalWorkspace,
  useWorkspaceCatalog,
  useWorkspaceBoardButton,
  workspacePath,
  workspaceRouteId,
} from "./catalog";
const host = vi.hoisted(() => ({
  account: "",
  invoke: vi.fn(),
  selectFolder: vi.fn(),
  status: vi.fn(),
  open: vi.fn(),
  pick: vi.fn(),
  linked: vi.fn(),
  extras: vi.fn(),
  list: vi.fn(),
  control: vi.fn(),
  write: vi.fn(),
  openPane: vi.fn(),
  shortcuts: new Map<string, () => unknown>(),
  engines: [] as Array<{ id: string; name: string; installed: boolean; version?: string | null }>,
  conversations: [] as Array<{
    id: string;
    kind: string;
    title: string;
    agent_id?: string;
    project_id?: string;
    readable?: boolean;
    archived_at?: string | null;
  }>,
  agentChannelPage: undefined as
    ((props: { spaceId: string; channel: { id: string; title: string } }) => ReactNode) | undefined,
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ listen: async () => () => {} }),
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/lib/file_pick", () => ({ pickPaths: host.selectFolder }));
vi.mock("@/features/agents/project_repository", async (original) => ({
  ...(await original<object>()),
  repositoryForgeAPI: { status: host.status },
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: () => Promise.reject(new Error("Offline")),
}));
vi.mock("@/features/agents", async () => ({
  WorkspaceToolsContext: (await import("@/features/agents/context-panel/workspace_tools"))
    .WorkspaceToolsContext,
  modeTerminalFolder: () => undefined,
  useAgentAccountId: () => host.account,
  useEnginesList: () => ({ data: host.engines, loading: false, error: null }),
  listTerminalAgents: host.extras,
  openWorkspaceAgent: host.linked,
  openScratchTerminal: host.open,
  openTerminalFolder: host.pick,
  openLinkedTerminal: host.linked,
  terminalAPI: { write: host.write },
  useTerminalChat: () => ({ actions: { showingChat: false }, view: null }),
  TerminalView: ({ id, cwd, projection }: { id: string; cwd: string; projection?: ReactNode }) => (
    <div data-testid="terminal-view">
      {id}:{cwd}
      {projection}
    </div>
  ),
  useTerminalLive: () => ({}),
  TERMINAL_CLOSED_EVENT: "closed",
  controlResourceSession: host.control,
  readResourceSessions: host.list,
  useSidePanel: Object.assign(
    (selector: (s: { panes: string[]; activity: boolean }) => unknown) =>
      selector({ panes: [], activity: false }),
    {
      getState: () => ({
        open: host.openPane,
        toggle: vi.fn(),
        toggleActivity: vi.fn(),
        togglePanel: vi.fn(),
      }),
    },
  ),
  sidePanelShown: () => false,
  sidePanelWidened: () => false,
  chatToolInfo: {
    activity: { name: "Overview", icon: () => null, command: "" },
    changes: { name: "Changes", icon: () => null, command: "" },
    files: { name: "Files", icon: () => null, command: "" },
    terminal: { name: "Terminal", icon: () => null, command: "" },
    browser: { name: "Browser", icon: () => null, command: "" },
    ports: { name: "Ports & Terminals", icon: () => null, command: "" },
    tasks: { name: "Background tasks", icon: () => null, command: "" },
    plugins: { name: "Plugin Panels", icon: () => null, command: "" },
  },
  AgentAvatar: () => null,
  AgentWorkspaceFrame: ({
    header,
    children,
    overview,
  }: {
    header?: ReactNode;
    children: ReactNode;
    overview?: ReactNode;
  }) => (
    <div>
      {header}
      {children}
      <aside>{overview}</aside>
      <ToolkitProbe />
    </div>
  ),
  DraftDictation: () => null,
  MistyComposer: ({
    value,
    onChange,
    onSubmit,
    placeholder,
    validationMessage,
    sendBlocked,
  }: {
    value: string;
    onChange(v: string): void;
    onSubmit(): void;
    placeholder?: string;
    validationMessage?: string;
    sendBlocked?: boolean;
  }) => (
    <div>
      <textarea
        aria-label="Workspace prompt"
        placeholder={placeholder}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
      <button type="button" disabled={sendBlocked} onClick={onSubmit}>
        Send prompt
      </button>
      {validationMessage ? <div role="alert">{validationMessage}</div> : null}
    </div>
  ),
}));
vi.mock("@/features/spaces", () => ({
  ProjectDiffsView: ({ checkout }: { checkout: string }) => <div>Reviewing {checkout}</div>,
  agentChannelPagePort: { maybe: () => host.agentChannelPage },
  useSpaceConversationList: () => ({ data: host.conversations, error: null }),
  useSpacesStore: (select: (state: { spaces: Space[] }) => unknown) => select({ spaces: [] }),
  useWindowSpace: () => {
    const id = spaceWindow().spaceId;
    return id ? { id } : undefined;
  },
  useProjectListResource: () => ({
    data: [
      { id: "secret-project", space_id: "foreign", name: "Confidential" },
      { id: "archived", space_id: "alpha", name: "Old", archived_at: "yesterday" },
      { id: "valid", space_id: "alpha", name: "Website" },
    ],
  }),
  useProjectRepositoryStore: (select: (state: unknown) => unknown) =>
    select({ byProjectId: { "secret-project": "/secret", valid: "/project" } }),
}));
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: (id: string, handle: () => unknown, enabled: boolean) =>
    enabled ? host.shortcuts.set(id, handle) : host.shortcuts.delete(id),
  useShortcutLabel: () => undefined,
}));
// Exercise the workspace tools provided to the frame without mounting native views.
function ToolkitProbe() {
  const tools = useContext(WorkspaceToolsContext);
  return (
    <>
      {tools.terminal?.again && <button onClick={tools.terminal.again}>Another terminal</button>}
      {tools.simulator && <div data-testid="simulator-tool" />}
      {tools.files && <div data-testid="files-tool" />}
      {host.openPane.mock.calls.at(-1)?.[0] === "changes" && tools.changes?.render()}
    </>
  );
}
const store = useWorkspaceStore.getState;
const active = () => activeLayoutView(store().layout);
const open = (view: WorkspaceView) => store().focusView(view.id);
const scope = (account: string = host.account) => globalScopeKey(account, "profile", "desktop");
const button = (name: string) => screen.getByRole("button", { name });
const start = (name: string, projectId?: string) =>
  createLocalWorkspace(scope(), { name, status: "todo", projectId });
let stop: () => void;
let count = 0;
beforeAll(() => {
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
});
beforeEach(() => {
  vi.clearAllMocks();
  host.selectFolder.mockResolvedValue([]);
  host.status.mockResolvedValue({
    staged: [{ path: "page.ts" }],
    unstaged: [{ path: "page.ts" }],
    untracked: ["readme"],
    ahead: 1,
    behind: 0,
  });
  host.invoke.mockImplementation(async (command: string, params: { path: string }) => {
    if (command === "host_git_info")
      return params.path === "/trees"
        ? null
        : {
            repo_root: params.path,
            repo_name: "Website",
            branch: params.path === "/project" ? "main" : "preview",
            linked_worktree: params.path.startsWith("/trees/"),
            bare: false,
          };
    if (command === "host_worktree_list") return [];
    if (command === "host_worktree_add") return { path: params.path, branch: "refs/heads/preview" };
    throw new Error("Unexpected command " + command);
  });
  host.shortcuts.clear();
  host.engines = [];
  host.extras.mockResolvedValue([]);
  host.conversations = [];
  host.agentChannelPage = undefined;
  host.write.mockReset().mockResolvedValue(undefined);
  host.account = "me-" + ++count;
  host.open.mockResolvedValue("mode-terminal-scratch-new");
  host.list.mockResolvedValue([]);
  useProfileWindowStore.setState({
    windowId: "desktop",
    profile: { id: "profile", name: "Personal", order: 0 },
  });
  store().reset();
  switchSpaceWindow("alpha");
  stop = startWorkspaceSides();
});
afterEach(() => {
  cleanup();
  stop();
  store().reset();
  switchSpaceWindow(null);
  sessionStorage.clear();
});
it("offers the scoped composer without starting a shell or leaving another page", () => {
  const previous = store().addSurface(workspaceSurfaceFromRoute("/spaces/alpha/tasks")!);
  render(<WorkspaceCommands onOpen={open} />);
  act(() => requestWorkspace.run(scope("other-account"), { kind: "new" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  act(() => requestWorkspace.run(scope(), { kind: "new", suggestedName: "Launch" }));
  expect((screen.getByRole("textbox") as HTMLInputElement).value).toBe("Launch");
  expect(screen.queryByText("Confidential")).toBeNull();
  expect(screen.queryByText("Old")).toBeNull();
  fireEvent.click(button("Create workspace"));
  const id = workspaceRouteId(active()?.route);
  expect(id).toMatch(/^local-/);
  expect(active()?.route).toBe(workspacePath("alpha", id!));
  expect(
    allLayoutViews(store().layout).some(
      (item) => item.id === previous.id && item.route === previous.route,
    ),
  ).toBe(true);
  expect(host.open).not.toHaveBeenCalled();
  expect(host.pick).not.toHaveBeenCalled();
  const { result } = renderHook(() => useWorkspaceCatalog(scope()));
  expect(result.current.items[0]).toMatchObject({ id, name: "Launch", status: "todo" });
  act(() => host.shortcuts.get("workspace.rename_local")?.());
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "Publish" } });
  fireEvent.click(button("Save changes"));
  expect(result.current.items[0]).toMatchObject({ id, name: "Publish" });
});
it("drops the draft when switching sides and keeps Personal catalog independent of Space and account", () => {
  start("Private release");
  const view = render(<WorkspaceCommands onOpen={open} />);
  act(() => requestWorkspace.run(scope(), { kind: "new", suggestedName: "Sensitive draft" }));
  expect(screen.getByDisplayValue("Sensitive draft")).toBeTruthy();
  act(() => switchSpaceWindow(null));
  expect(screen.queryByRole("dialog")).toBeNull();
  act(() => host.shortcuts.get("workspace.new_local")?.());
  expect(screen.queryByDisplayValue("Sensitive draft")).toBeNull();
  expect(screen.queryByRole("combobox", { name: "Project" })).toBeNull();
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "Personal" } });
  fireEvent.click(button("Create workspace"));
  expect(active()?.route).toMatch(/^\/work\?workspace=local-/);
  const { result } = renderHook(() => [
    useWorkspaceCatalog(scope()),
    useWorkspaceCatalog(scope("other")),
  ]);
  expect(result.current.map((c) => c.items.map((i) => i.name))).toEqual([
    ["Personal", "Private release"],
    [],
  ]);
  view.unmount();
});
it("cycles visible grouped workspaces, restores archived entries, and reuses existing tabs", async () => {
  const first = start("Todo"),
    second = start("Pending"),
    hidden = start("Closed");
  updateLocalWorkspace(scope(), second, { status: "in-review" });
  updateLocalWorkspace(scope(), hidden, { archived: true });
  render(<WorkspaceCommands onOpen={open} />);
  const { result } = renderHook(() => useWorkspaceCatalog(scope()));
  const next = () => act(() => host.shortcuts.get("workspace.next_local")?.());
  next();
  expect(active()?.route).toBe(workspacePath("alpha", second));
  const tab = active()?.id;
  next();
  expect(active()?.route).toBe(workspacePath("alpha", first));
  next();
  expect(active()?.id).toBe(tab);
  act(() => host.shortcuts.get("workspace.jump_local")?.());
  fireEvent.click(await screen.findByText("Restore Closed"));
  expect(active()?.route).toBe(workspacePath("alpha", hidden));
  expect(result.current.items.find((item) => item.id === hidden)?.archived).toBe(false);
});
it("normalizes opaque identifiers, removes duplicates and ignores stored paths, prompts or invalid routes", () => {
  const id = start("Real");
  const item = {
    id,
    name: "  Planning  ",
    status: "invalid",
    prompt: "secret",
    folder: "/private",
    lastActivityAt: -1,
  };
  const restored = normalizeCatalog({
    items: [null, item, item, { ...item, id: "bad" }],
    groupBy: "bad",
    folder: "/private",
  });
  expect(restored).toEqual({
    items: [{ name: "Planning", status: "todo", id, lastActivityAt: 0, archived: false }],
    groupBy: "none",
  });
  expect(workspaceRouteId("/agents?workspace=" + id)).toBeUndefined();
  expect(workspaceRouteId("/work?workspace=../private")).toBeUndefined();
});
it("switches workspace chat tabs without dropping the draft or starting another PTY", async () => {
  host.engines = [{ id: "codex", name: "Codex", installed: true }];
  const id = start("Workspace tabs");
  bindWorkspaceFolder(scope(), id, "/trees/preview");
  const live = { id: "mode-terminal-agent-review", label: "Code review", agent: "codex" };
  sessionStorage.setItem(
    "misty.workspace.shells.v1." + JSON.stringify([scope(), id]),
    JSON.stringify([live.id]),
  );
  host.list.mockResolvedValue([live]);
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  const tab = await screen.findByRole("tab", { name: "Code review" });
  fireEvent.change(screen.getByLabelText("Workspace prompt"), { target: { value: "Keep this" } });
  expect(screen.queryByRole("button", { name: "Workspace actions" })).toBeNull();
  fireEvent.click(tab);
  expect((await screen.findByTestId("terminal-view")).textContent).toContain(live.id);
  fireEvent.keyDown(button("New chat"), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Codex" }));
  expect((screen.getByLabelText("Workspace prompt") as HTMLTextAreaElement).value).toBe("");
  fireEvent.change(screen.getByLabelText("Workspace prompt"), { target: { value: "Second" } });
  fireEvent.click(screen.getByRole("tab", { name: "Keep this" }));
  expect(((await screen.findByLabelText("Workspace prompt")) as HTMLTextAreaElement).value).toBe(
    "Keep this",
  );
  expect(host.linked).not.toHaveBeenCalled();
  expect(host.control).not.toHaveBeenCalled();
});
it("keeps checkout and running sessions in Overview outside the agent chat", async () => {
  const id = start("Review");
  bindWorkspaceFolder(scope(), id, "/trees/preview");
  const live = { id: "mode-terminal-present", label: "Build" };
  sessionStorage.setItem(
    "misty.workspace.shells.v1." + JSON.stringify([scope(), id]),
    JSON.stringify([live.id]),
  );
  host.list.mockResolvedValue([live]);
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  const overview = screen.getByRole("complementary");
  expect(overview.contains(await screen.findByText("2 changed files, ↑1"))).toBe(true);
  expect(overview.contains(await screen.findByText("Running sessions"))).toBe(true);
  expect(overview.contains(screen.getByText("Build"))).toBe(true);
});
it("restores only live scoped shells, without launching a process or granting access on mount", async () => {
  const id = start("Session", "secret-project");
  const live = { id: "mode-terminal-present", label: "Build" };
  const extra = { id: "mode-terminal-unlinked", label: "Other terminal" };
  const key = "misty.workspace.shells.v1." + JSON.stringify([scope(), id]);
  sessionStorage.setItem(key, JSON.stringify([live.id, "mode-terminal-stale", "tui-special"]));
  host.list.mockResolvedValue([live, extra, { id: "tui-special", label: "Herdr" }]);

  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  expect(await screen.findByText("Build")).toBeTruthy();
  expect(host.list).toHaveBeenCalledWith(scope());
  expect(screen.queryByText("Other terminal")).toBeNull();
  expect(screen.queryByText("Herdr")).toBeNull();
  expect(screen.queryByText("Open project terminal")).toBeNull();
  expect(host.open).not.toHaveBeenCalled();
  expect(host.pick).not.toHaveBeenCalled();
  expect(host.control).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Resume"));
  await waitFor(() => expect(host.openPane).toHaveBeenCalledExactlyOnceWith("terminal"));
  expect(host.control).toHaveBeenCalledExactlyOnceWith(
    scope(),
    live,
    "reveal",
    expect.any(Function),
  );
  fireEvent.click(button("Another terminal"));
  await waitFor(() => expect(host.openPane).toHaveBeenCalledTimes(2));
  expect(host.open).toHaveBeenCalledExactlyOnceWith(scope(), expect.any(Function));
  expect(host.pick).not.toHaveBeenCalled();
  expect(JSON.parse(sessionStorage.getItem(key)!)[0]).toBe("mode-terminal-scratch-new");
});

it("creates the isolated branch only on explicit submit and opens the worktree in T3 review", async () => {
  const commands = render(<WorkspaceCommands onOpen={open} />);
  act(() =>
    requestWorkspace.run(scope(), {
      kind: "new",
      folder: "/project",
      isolated: true,
      projectId: "valid",
    }),
  );
  const branch = await screen.findByRole("textbox", { name: "New branch name" });
  fireEvent.change(branch, { target: { value: "preview" } });
  fireEvent.change(screen.getByRole("textbox", { name: "Start from" }), {
    target: { value: "origin/main" },
  });
  expect((screen.getByRole("textbox", { name: "Workspace name" }) as HTMLInputElement).value).toBe(
    "preview",
  );
  expect(button("Create worktree and workspace").hasAttribute("disabled")).toBe(true);
  host.selectFolder.mockResolvedValueOnce(["/trees"]);
  fireEvent.click(button("Choose worktree parent"));
  expect(await screen.findByText("/trees/preview")).toBeTruthy();
  expect(host.invoke.mock.calls.map((c) => c[0])).not.toContain("host_worktree_add");
  fireEvent.click(button("Create worktree and workspace"));
  await waitFor(() => expect(workspaceRouteId(active()?.route)).toBeTruthy());
  expect(host.invoke).toHaveBeenCalledWith("host_worktree_add", {
    account: host.account,
    repo: "/project",
    path: "/trees/preview",
    branch: "preview",
    newBranch: true,
    base: "origin/main",
  });
  expect(host.invoke.mock.calls.map((c) => c[0])).not.toContain("space_folder_grant");
  const id = workspaceRouteId(active()?.route)!;
  expect(active()?.route).not.toContain("preview");
  commands.unmount();
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  expect(await screen.findByText("2 changed files, ↑1")).toBeTruthy();
  expect(host.status).toHaveBeenCalledWith("/trees/preview");
  expect(host.linked).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("2 changed files, ↑1"));
  expect(await screen.findByText("Reviewing /trees/preview")).toBeTruthy();
  expect(host.openPane).toHaveBeenCalledWith("changes");
  await waitFor(() => expect(button("Another terminal").hasAttribute("disabled")).toBe(false));
  host.linked.mockResolvedValue("mode-terminal-preview");
  fireEvent.click(button("Another terminal"));
  await waitFor(() =>
    expect(host.linked).toHaveBeenCalledWith(scope(), "/trees/preview", expect.any(Function)),
  );
  act(() => updateLocalWorkspace(scope(), id, { archived: true }));
  const { result } = renderHook(() => [
    useWorkspaceFolder(scope(), id),
    useWorkspaceFolder(scope("other"), id),
  ]);
  expect(result.current).toEqual(["/trees/preview", undefined]);
  expect(host.invoke.mock.calls.map((c) => c[0])).not.toContain("host_worktree_remove");
  fireEvent.click(button("Restore workspace"));
  expect(await screen.findByText("2 changed files, ↑1")).toBeTruthy();
});
it("keeps revoked folders closed and offers a new private terminal without a new grant", async () => {
  const id = start("Revoked");
  bindWorkspaceFolder(scope(), id, "/private");
  host.invoke.mockRejectedValueOnce("That path isn't in a linked folder.");
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  expect(await screen.findByText("Folder unavailable. Retry")).toBeTruthy();
  expect(screen.queryByText("/private")).toBeNull();
  expect(screen.queryByText("Review changes")).toBeNull();
  expect(button("Another terminal")).toBeTruthy();
  expect(host.status).not.toHaveBeenCalled();
  expect(host.selectFolder).not.toHaveBeenCalled();
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("host_git_info", {
    account: host.account,
    path: "/private",
  });
});
it("uses the already linked project until a workspace explicitly chooses another checkout", async () => {
  const id = start("Project workspace", "valid");
  const space = { id: "alpha" } as Space;
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} space={space} />
    </MemoryRouter>,
  );
  await screen.findByText("2 changed files, ↑1");
  expect(screen.getByTestId("files-tool")).toBeTruthy();
  expect(host.status).toHaveBeenCalledWith("/project");
  expect(host.selectFolder).not.toHaveBeenCalled();
  expect(host.linked).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("2 changed files, ↑1"));
  await screen.findByText("Reviewing /project");
  act(() => bindWorkspaceFolder(scope(), id, "/trees/preview"));
  await screen.findByText("Reviewing /trees/preview");
  expect(screen.queryByText("Reviewing /project")).toBeNull();
  await waitFor(() => expect(host.status).toHaveBeenCalledWith("/trees/preview"));
  expect(host.selectFolder).not.toHaveBeenCalled();
});
it("discards a pending folder selection on a Space change before any grant or workspace mutation", async () => {
  let finish!: (paths: string[]) => void;
  host.selectFolder.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  render(<WorkspaceCommands onOpen={open} />);
  act(() => requestWorkspace.run(scope(), { kind: "new" }));
  fireEvent.click(button("Link folder"));
  act(() => switchSpaceWindow("other"));
  await act(async () => finish(["/secret"]));
  expect(host.invoke).not.toHaveBeenCalled();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(workspaceRouteId(active()?.route)).toBeUndefined();
});

it("opens the scoped board by command, persists moves and creates a workspace in the selected lane", async () => {
  const id = start("Backlog");
  render(<WorkspaceCommands onOpen={open} />);
  expect(useWorkspaceBoardButton.getState()).toEqual({ scope: scope(), open: false });
  act(() => requestWorkspace.run(scope(), { kind: "board" }));
  expect(useWorkspaceBoardButton.getState().open).toBe(true);
  act(() => requestWorkspace.run(scope(), { kind: "board" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  act(() => host.shortcuts.get("workspace.open_board")?.());
  expect(screen.getByRole("dialog", { name: "Workspace board" })).toBeTruthy();
  fireEvent.keyDown(button("Backlog"), { key: "ArrowRight", altKey: true, shiftKey: true });
  const { result } = renderHook(() => useWorkspaceCatalog(scope()));
  expect(result.current.items.find((item) => item.id === id)?.status).toBe("in-progress");
  fireEvent.click(button("New workspace in In review"));
  fireEvent.change(screen.getByRole("textbox", { name: "Workspace name" }), {
    target: { value: "Review updates" },
  });
  fireEvent.click(button("Create workspace"));
  expect(result.current.items[0]).toMatchObject({ name: "Review updates", status: "in-review" });
  expect(host.open).not.toHaveBeenCalled();
  expect(host.invoke).not.toHaveBeenCalled();
  act(() => host.shortcuts.get("workspace.open_board")?.());
  act(() => switchSpaceWindow("other"));
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("retains the task association only for the selected project and verifies it on resume", () => {
  const intent = { projectId: "valid", taskId: "t" };
  render(<WorkspaceCommands onOpen={open} />);
  act(() => requestWorkspace.run(scope(), { kind: "new", suggestedName: "AL-1", ...intent }));
  fireEvent.click(button("Create workspace"));
  const id = workspaceRouteId(active()?.route)!;
  const { result } = renderHook(() => useWorkspaceCatalog(scope()));
  expect(result.current.items[0]).toMatchObject({ ...intent, id });
  const request = { kind: "resumeTask" as const, id, ...intent };
  const other = store().addSurface(workspaceSurfaceFromRoute("/spaces/alpha/agents")!);
  act(() => requestWorkspace.run(scope(), { ...request, taskId: "other" }));
  expect(active()?.id).toBe(other.id);
  act(() => requestWorkspace.run(scope(), request));
  expect(workspaceRouteId(active()?.route)).toBe(id);
  act(() => updateLocalWorkspace(scope(), id, { projectId: undefined }));
  expect(result.current.items[0]?.taskId).toBeUndefined();
});
it("provides Simulator in Toolkit without creating a page tab or requiring a checkout", () => {
  const id = start("Mobile");
  const original = store().addSurface(workspaceSurfaceFromRoute(workspacePath("alpha", id))!);
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} space={{ id: "alpha" } as Space} />
    </MemoryRouter>,
  );
  expect(screen.getAllByTestId("simulator-tool")).toHaveLength(1);
  expect(allLayoutViews(store().layout).map((view) => view.id)).toEqual([original.id]);
  expect(host.selectFolder).not.toHaveBeenCalled();
});
it("mounts the real AgentChannelPage when the space has a readable agent channel", () => {
  const id = start("App", "valid");
  host.conversations = [
    { id: "ch-main", kind: "agent", title: "main", agent_id: "agent-main", readable: true },
    {
      id: "ch-proj",
      kind: "agent",
      title: "website",
      agent_id: "agent-web",
      project_id: "valid",
      readable: true,
    },
  ];
  host.agentChannelPage = ({ spaceId, channel }) => (
    <div data-testid="real-agent-channel">
      {spaceId}:{channel.id}:{channel.title}
    </div>
  );
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} space={{ id: "alpha" } as Space} />
    </MemoryRouter>,
  );
  expect(screen.getByTestId("real-agent-channel").textContent).toBe("alpha:ch-proj:website");
});
it("keeps unlinked local workspaces isolated instead of falling back to the main agent channel", () => {
  host.engines = [{ id: "codex", name: "Codex", installed: true }];
  const mistyUi = start("misty-ui");
  const moray = start("moray");
  host.conversations = [
    { id: "ch-main", kind: "agent", title: "main", agent_id: "agent-main", readable: true },
  ];
  host.agentChannelPage = ({ spaceId, channel }) => (
    <div data-testid="real-agent-channel">
      {spaceId}:{channel.id}:{channel.title}
    </div>
  );
  const first = render(
    <MemoryRouter>
      <WorkspaceHome id={mistyUi} scope={scope()} space={{ id: "alpha" } as Space} />
    </MemoryRouter>,
  );
  expect(screen.queryByTestId("real-agent-channel")).toBeNull();
  expect(screen.getByRole("tablist", { name: "misty-ui chats" })).toBeTruthy();
  first.unmount();

  render(
    <MemoryRouter>
      <WorkspaceHome id={moray} scope={scope()} />
    </MemoryRouter>,
  );
  expect(screen.queryByTestId("real-agent-channel")).toBeNull();
  expect(screen.getByRole("tablist", { name: "moray chats" })).toBeTruthy();
});
it("does not fall back to main when a workspace project has no matching agent channel", () => {
  host.engines = [{ id: "codex", name: "Codex", installed: true }];
  const id = start("Other", "missing-project");
  host.conversations = [
    { id: "ch-main", kind: "agent", title: "main", agent_id: "agent-main", readable: true },
  ];
  host.agentChannelPage = ({ spaceId, channel }) => (
    <div data-testid="real-agent-channel">
      {spaceId}:{channel.id}:{channel.title}
    </div>
  );
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} space={{ id: "alpha" } as Space} />
    </MemoryRouter>,
  );
  expect(screen.queryByTestId("real-agent-channel")).toBeNull();
  expect(screen.getByRole("tablist", { name: "Other chats" })).toBeTruthy();
});
it("blocks launch with no installed engines and preserves submitted prompts when launching a workspace agent", async () => {
  const id = start("misty-ui");
  bindWorkspaceFolder(scope(), id, "/project");
  const view = render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  await screen.findByText("2 changed files, ↑1");
  expect(button("Send prompt").hasAttribute("disabled")).toBe(true);
  expect(button("Manage engines")).toBeTruthy();
  expect(screen.queryByRole("tab")).toBeNull();
  expect(host.linked).not.toHaveBeenCalled();

  host.engines = [{ id: "claude", name: "Claude Code", installed: true, version: "1.0.0" }];
  host.linked.mockResolvedValueOnce("mode-terminal-agent-1");
  view.rerender(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  expect(button("Send prompt").hasAttribute("disabled")).toBe(false);
  fireEvent.change(screen.getByLabelText("Workspace prompt"), { target: { value: "Keep draft" } });
  fireEvent.keyDown(button("New chat"), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Claude Code" }));
  expect((screen.getByLabelText("Workspace prompt") as HTMLTextAreaElement).value).toBe("");
  fireEvent.change(screen.getByRole("textbox", { name: "Workspace prompt" }), {
    target: { value: "Explain the layout" },
  });
  fireEvent.click(button("Send prompt"));
  await waitFor(() =>
    expect(host.linked).toHaveBeenCalledWith(scope(), "/project", "claude", expect.any(Function)),
  );
  expect(await screen.findByTestId("terminal-view")).toBeTruthy();
  const pendingBar = screen.getByLabelText("Pending prompt");
  expect(within(pendingBar).getByText("Explain the layout")).toBeTruthy();
  fireEvent.click(button("Send"));
  await waitFor(() =>
    expect(host.write).toHaveBeenCalledWith("mode-terminal-agent-1", "Explain the layout\r"),
  );
  expect(screen.queryByLabelText("Pending prompt")).toBeNull();
  fireEvent.click(screen.getByRole("tab", { name: "Keep draft" }));
  expect((screen.getByLabelText("Workspace prompt") as HTMLTextAreaElement).value).toBe(
    "Keep draft",
  );
  expect(host.linked).toHaveBeenCalledTimes(1);
});

it("presets the composer for each engine without launching or overwriting another draft", async () => {
  const id = start("Engines");
  bindWorkspaceFolder(scope(), id, "/project");
  host.engines = [{ id: "codex", name: "Codex", installed: true }];
  host.extras.mockResolvedValue([{ id: "aider", name: "Aider" }]);
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  await screen.findByText("2 changed files, ↑1");
  fireEvent.change(screen.getByLabelText("Workspace prompt"), { target: { value: "Unsent" } });
  for (const name of ["Aider", "Codex"]) {
    fireEvent.keyDown(button("New chat"), { key: "Enter" });
    expect(screen.queryByText("Blank chat")).toBeNull();
    fireEvent.click(await screen.findByRole("menuitem", { name }));
    expect(screen.getByPlaceholderText("Message " + name + " in Engines…")).toBeTruthy();
    expect(screen.queryByTestId("terminal-view")).toBeNull();
  }
  fireEvent.click(button("Close Codex"));
  expect(screen.getByPlaceholderText("Message Aider in Engines…")).toBeTruthy();
  fireEvent.click(button("Close Aider"));
  expect((screen.getByLabelText("Workspace prompt") as HTMLTextAreaElement).value).toBe("Unsent");
  fireEvent.click(button("Close Unsent"));
  expect(screen.queryByRole("tab")).toBeNull();
  fireEvent.keyDown(button("New chat"), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Aider" }));
  expect(screen.getByPlaceholderText("Message Aider in Engines…")).toBeTruthy();
  expect(host.linked).not.toHaveBeenCalled();
  expect(host.write).not.toHaveBeenCalled();
});

it("closes a running tab without ending the agent and reopens it from Overview", async () => {
  const id = start("Close tabs");
  bindWorkspaceFolder(scope(), id, "/project");
  const live = { id: "mode-terminal-agent-review", label: "Review", agent: "codex" };
  sessionStorage.setItem(
    "misty.workspace.shells.v1." + JSON.stringify([scope(), id]),
    JSON.stringify([live.id]),
  );
  host.list.mockResolvedValue([live]);
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  fireEvent.click(await screen.findByRole("tab", { name: "Review" }));
  expect(screen.queryByLabelText("Session view")).toBeNull();
  expect(screen.getByText(/No chat transcript/)).toBeTruthy();
  fireEvent.click(button("Close Review"));
  expect(screen.queryByRole("tab", { name: "Review" })).toBeNull();
  fireEvent.click(await screen.findByText("Resume"));
  expect(await screen.findByRole("tab", { name: "Review" })).toBeTruthy();
  expect(host.linked).not.toHaveBeenCalled();
  expect(host.control).not.toHaveBeenCalled();
});
