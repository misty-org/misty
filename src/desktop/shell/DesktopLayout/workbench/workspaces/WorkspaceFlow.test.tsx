import type { Space } from "@/features/spaces";
import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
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
import { showFloatingTerminal } from "@/desktop/shell/DesktopLayout/floating_terminal_open";
import { navigationKey } from "@/desktop/shell/DesktopLayout/shell_modes";
import { bindWorkspaceFolder, useWorkspaceFolder } from "./workspace_folder";
import { WorkspaceCommands } from "./WorkspaceCommands";
import { WorkspaceHome } from "./WorkspaceHome";
import { workspaceSections } from "./WorkspaceSections";
import {
  createLocalWorkspace,
  normalizeCatalog,
  requestWorkspace,
  setWorkspaceGrouping,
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
  list: vi.fn(),
  control: vi.fn(),
  shortcuts: new Map<string, () => unknown>(),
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
vi.mock("@/features/agents", () => ({
  useAgentAccountId: () => host.account,
  openScratchTerminal: host.open,
  openTerminalFolder: host.pick,
  openLinkedTerminal: host.linked,
  useTerminalLive: () => ({}),
  TERMINAL_CLOSED_EVENT: "closed",
  controlResourceSession: host.control,
  readResourceSessions: host.list,
}));
vi.mock("@/features/spaces", () => ({
  ProjectDiffsView: ({ checkout }: { checkout: string }) => <div>Reviewing {checkout}</div>,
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
const store = useWorkspaceStore.getState;
const active = () => activeLayoutView(store().layout);
const open = (view: WorkspaceView) => store().focusView(view.id);
const scope = (id: string | null = "alpha") =>
  navigationKey(host.account, "profile", "desktop", id);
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
it("offers the scoped composer without starting a shell or replacing an existing tab", () => {
  const previous = store().addSurface(workspaceSurfaceFromRoute("/spaces/alpha/agents")!);
  render(<WorkspaceCommands onOpen={open} />);
  act(() => requestWorkspace.run(scope("foreign"), { kind: "new" }));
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
  expect(active()?.route).toMatch(/^\/home\/workbench\?workspace=local-/);
  const { result } = renderHook(() => [
    useWorkspaceCatalog(scope()),
    useWorkspaceCatalog(scope(null)),
    useWorkspaceCatalog(navigationKey("other", "profile", "desktop", "alpha")),
  ]);
  expect(result.current.map((c) => c.items.map((i) => i.name))).toEqual([
    ["Private release"],
    ["Personal"],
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
  setWorkspaceGrouping(scope(), "workspace-status");
  render(<WorkspaceCommands onOpen={open} />);
  const { result } = renderHook(() => useWorkspaceCatalog(scope()));
  const sections = workspaceSections(scope(), "alpha", result.current, [], undefined, open);
  expect(sections.map((s) => s.title)).toEqual(["Todo", "In review"]);
  const next = () => act(() => host.shortcuts.get("workspace.next_local")?.());
  next();
  expect(active()?.route).toBe(workspacePath("alpha", first));
  const tab = active()?.id;
  next();
  expect(active()?.route).toBe(workspacePath("alpha", second));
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
  expect(workspaceRouteId("/home/agents?workspace=" + id)).toBeUndefined();
  expect(workspaceRouteId("/home/workbench?workspace=../private")).toBeUndefined();
});
it("restores only live scoped shells, without launching a process or granting access on mount", async () => {
  const id = start("Session", "secret-project");
  const live = { id: "mode-terminal-present", label: "Build" };
  const extra = { id: "mode-terminal-unlinked", label: "Other terminal" };
  const key = "misty.workspace.shells.v1." + JSON.stringify([scope(), id]);
  sessionStorage.setItem(key, JSON.stringify([live.id, "mode-terminal-stale", "tui-special"]));
  host.list.mockResolvedValue([live, extra, { id: "tui-special", label: "Herdr" }]);
  const shown = vi.fn();
  const off = showFloatingTerminal.listen(shown);
  try {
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
    await waitFor(() => expect(shown).toHaveBeenCalledExactlyOnceWith(scope()));
    expect(host.control).toHaveBeenCalledExactlyOnceWith(
      scope(),
      live,
      "reveal",
      expect.any(Function),
    );
    fireEvent.click(button("New terminal"));
    await waitFor(() => expect(shown).toHaveBeenCalledTimes(2));
    expect(host.open).toHaveBeenCalledExactlyOnceWith(scope(), expect.any(Function));
    expect(host.pick).not.toHaveBeenCalled();
    expect(JSON.parse(sessionStorage.getItem(key)!)[0]).toBe("mode-terminal-scratch-new");
  } finally {
    off();
  }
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
  fireEvent.click(button("Review changes"));
  expect(await screen.findByText("Reviewing /trees/preview")).toBeTruthy();
  fireEvent.click(button("Back to workspace"));
  await waitFor(() =>
    expect(button("Open workspace terminal").hasAttribute("disabled")).toBe(false),
  );
  host.linked.mockResolvedValue("mode-terminal-preview");
  fireEvent.click(button("Open workspace terminal"));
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
  expect(await screen.findByRole("button", { name: "Review changes" })).toBeTruthy();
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
  expect(button("New terminal")).toBeTruthy();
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
  await screen.findByRole("button", { name: "Browse files" });
  expect(host.status).toHaveBeenCalledWith("/project");
  expect(host.selectFolder).not.toHaveBeenCalled();
  expect(host.linked).not.toHaveBeenCalled();
  fireEvent.click(button("Review changes"));
  await screen.findByText("Reviewing /project");
  act(() => bindWorkspaceFolder(scope(), id, "/trees/preview"));
  await screen.findByRole("button", { name: "Open workspace terminal" });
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

it("reorders only the visible workspace slots without overwriting newer or archived rows", () => {
  const first = start("First"),
    hidden = start("Archived"),
    last = start("Last");
  updateLocalWorkspace(scope(), hidden, { archived: true });
  const { result } = renderHook(() => useWorkspaceCatalog(scope()));
  const group = workspaceSections(scope(), "alpha", result.current, [], undefined, open)[0]!;
  const order = group.rows.map((row) => row.id);
  expect(order).toEqual(["local:" + last, "local:" + first]);
  act(() => group.onReorder!(order, [...order].reverse()));
  const ids = () => result.current.items.map((row) => row.id);
  expect(ids()).toEqual([first, hidden, last]);
  act(() => group.onReorder!(order, order));
  expect(ids()).toEqual([first, hidden, last]);
  expect(result.current.items[1]?.archived).toBe(true);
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
it("opens one separate Simulator tab in a workspace without a checkout", () => {
  const id = start("Mobile");
  const original = store().addSurface(workspaceSurfaceFromRoute(workspacePath("alpha", id))!);
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} space={{ id: "alpha" } as Space} />
    </MemoryRouter>,
  );
  for (let attempt = 0; attempt < 2; attempt++) fireEvent.click(button("Simulator"));
  const views = allLayoutViews(store().layout);
  expect(active()?.route).toBe("/spaces/alpha/workbench?simulator=" + id);
  expect(views.filter((v) => v.route === active()?.route)).toHaveLength(1);
  expect(views.some((v) => v.id === original.id)).toBe(true);
  expect(host.selectFolder).not.toHaveBeenCalled();
});
