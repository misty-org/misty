import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type { LocalWorkspaceEntry } from "./catalog";
import { WorkspaceMaintenancePanel } from "./WorkspaceMaintenancePanel";
import { rememberSession, sessionKey } from "./workspace_sessions";

const host = vi.hoisted(() => ({
  invoke: vi.fn(),
  tabs: vi.fn(),
  settings: vi.fn(),
  pending: vi.fn(),
  bindFolder: vi.fn(),
  removeWorkspace: vi.fn(),
  updateWorkspace: vi.fn(),
  worktreesRun: vi.fn(),
  catalogItems: [] as LocalWorkspaceEntry[],
  folders: {} as Record<string, string>,
  drafts: new Map<string, unknown>(),
  byProjectId: { allowed: "/linked", other: "/other-space" } as Record<string, string>,
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/features/agents", () => ({
  terminalAPI: { modeTabs: host.tabs },
  useTerminalLive: { getState: () => ({ byId: { "mode-terminal-agent": { agent: "claude" } } }) },
}));
vi.mock("@/features/settings", () => ({ openSettings: host.settings }));
vi.mock("@/features/agents/project_repository", () => ({
  hasPendingChatEditsIn: host.pending,
  useDirtyChatPaths: () => ({}),
}));
vi.mock("@/features/spaces", () => ({
  useProjectRepositoryStore: Object.assign(
    (pick: (state: typeof host) => unknown) => pick(host),
    { getState: () => host },
  ),
}));
vi.mock("./catalog", () => ({
  getWorkspaceCatalog: () => ({ items: host.catalogItems, groupBy: "none" }),
  removeLocalWorkspace: host.removeWorkspace,
  updateLocalWorkspace: host.updateWorkspace,
  worktreesChanged: { run: host.worktreesRun },
}));
vi.mock("./workspace_folder", () => ({
  useWorkspaceFolders: () => host.folders,
  getWorkspaceFolders: () => host.folders,
  bindWorkspaceFolder: host.bindFolder,
}));
vi.mock("./files/workspace_drafts", () => ({
  useWorkspaceDrafts: Object.assign(
    (pick: (state: typeof host) => unknown) => pick(host),
    { getState: () => host },
  ),
}));

const scope = JSON.stringify(["owner", "profile", "window-400", "team"]);
const props = {
  account: "owner",
  scope,
  projects: [{ id: "allowed", name: "Project" }],
  pinned: ["local:a"],
  onOpen: vi.fn(),
  onClose: vi.fn(),
  onInspector: vi.fn(),
  onBoard: vi.fn(),
};
const day = 86400000;
const item = (id: string, details: Partial<LocalWorkspaceEntry> = {}): LocalWorkspaceEntry => ({
  id,
  name: "Workspace " + id,
  status: "todo",
  lastActivityAt: Date.now() - 31 * day,
  ...details,
});
const clean = {
  worktree: false,
  changed: 0,
  untracked: 0,
  conflicts: 0,
  ahead: 0,
  detached: false,
  operation: false,
};
const cleanWorktree = {
  ...clean,
  worktree: true,
  locked: false,
  isProjectRoot: false,
  writable: true,
  branch: "feat",
  head: "abc123",
};
const dirty = {
  ...clean,
  worktree: true,
  changed: 5,
  untracked: 1,
  conflicts: 2,
  ahead: 4,
  operation: true,
};
const button = (name: string) => screen.getByRole("button", { name });
const pane = (entries: LocalWorkspaceEntry[], owner = scope) => (
  <TooltipProvider>
    <WorkspaceMaintenancePanel {...props} entries={entries} scope={owner} />
  </TooltipProvider>
);

beforeEach(() => {
  vi.clearAllMocks();
  host.folders = {};
  host.catalogItems = [];
  host.drafts.clear();
  host.tabs.mockResolvedValue([]);
  host.invoke.mockImplementation((cmd: string) => {
    if (cmd === "project_terminal_ports") return Promise.resolve([]);
    return Promise.resolve(clean);
  });
  host.pending.mockReturnValue(false);
});
afterEach(() => {
  cleanup();
  sessionStorage.clear();
});

it("deduplicates roots, checks current projects only, and reports local Git, draft and live terminal holds without revealing paths", async () => {
  host.folders = { a: "/linked" };
  host.invoke.mockImplementation((cmd: string) => {
    if (cmd === "project_terminal_ports") return Promise.resolve([]);
    return Promise.resolve(dirty);
  });
  host.pending.mockReturnValue(true);
  host.tabs.mockResolvedValue([
    { id: "mode-terminal-agent", folder: "/linked", running: true },
    { id: "tui-client", folder: "/linked", running: true },
    { id: "mode-terminal-shell", folder: "/linked", running: true },
    { id: "mode-terminal-stopped", folder: "/linked", running: false },
    { id: "unrelated", folder: "/linked", running: true },
  ]);
  for (const [id, owner] of [
    ["ours", { workspaceId: "a", scope, account: "owner", root: "/linked" }],
    ["other", { workspaceId: "a", scope: "different", account: "owner", root: "/linked" }],
    ["foreign", { workspaceId: "a", scope, account: "anonymous", root: "/linked" }],
  ] as const)
    host.drafts.set(id, { owner, relative: "private-" + id, text: "do not display" });
  render(
    pane([
      item("a", { projectId: "allowed" }),
      item("b", { projectId: "allowed" }),
      item("z", { projectId: "other" }),
    ]),
  );
  await waitFor(() => expect(screen.getAllByText(/2 conflicts/)).toHaveLength(2));
  expect(host.invoke).toHaveBeenCalledWith("project_workspace_maintenance", {
    account: "owner",
    workspaceRoot: "/linked",
  });
  expect(host.invoke).toHaveBeenCalledWith("project_terminal_ports", {
    modeScope: scope,
    device: false,
    terminalIds: ["mode-terminal-agent", "mode-terminal-shell"],
  });
  expect(host.tabs).toHaveBeenCalledExactlyOnceWith(scope);
  const text = document.body.textContent!;
  for (const warning of [
    "Pinned",
    "Linked worktree",
    "Shared checkout",
    "1 agent terminal",
    "1 running shell",
    "1 Herdr client",
    "1 unsaved file",
    "Unsaved chat editor changes",
    "Git operation in progress",
    "5 changed files (1 untracked)",
    "4 commits ahead",
    "No linked folder",
  ])
    expect(text).toContain(warning);
  expect(text).not.toMatch(/private-|do not display|\/linked|\/other-space|2 unsaved/);
  expect(props.onOpen).not.toHaveBeenCalled();
  fireEvent.click(button("Open workspace Workspace b"));
  expect(props.onOpen).toHaveBeenCalledExactlyOnceWith("b");
  fireEvent.click(button("Inspect terminals"));
  expect(props.onInspector).toHaveBeenCalledOnce();
  fireEvent.click(button("Workspace board"));
  expect(props.onBoard).toHaveBeenCalledOnce();
  fireEvent.click(button("Disk usage"));
  expect(props.onClose).toHaveBeenCalledOnce();
  expect(host.settings).toHaveBeenCalledWith("maintenance", "Workspace storage");
  expect(host.invoke).toHaveBeenCalledTimes(2);
});

it("distinguishes denied folder, unknown sessions and absent Git, then refreshes without trusting saved ids", async () => {
  host.folders = { a: "/denied", b: "/plain" };
  host.invoke
    .mockRejectedValueOnce(Error("internal /denied"))
    .mockResolvedValueOnce(null)
    .mockResolvedValue(clean);
  host.tabs.mockRejectedValueOnce(Error("private"));
  rememberSession(sessionKey(scope, "a"), "mode-terminal-stale");
  render(pane([item("a", { projectId: "allowed" }), item("b", { archived: true })]));
  await screen.findByText(/Git status unavailable/);
  expect(screen.getAllByText(/Session status unavailable/)).toHaveLength(2);
  expect(screen.getByText(/Folder without Git/)).toBeTruthy();
  expect(host.invoke.mock.calls.map(([, o]) => o.workspaceRoot)).toEqual(["/denied", "/plain"]);
  expect(host.pending).toHaveBeenCalledExactlyOnceWith("/plain");
  expect(document.body.textContent).not.toMatch(/internal|No local Git changes|private|\/denied/);
  expect(screen.queryByRole("button", { name: "Open workspace Workspace b" })).toBeNull();
  fireEvent.click(button("Refresh workspace review"));
  await waitFor(() => expect(screen.getAllByText(/No local Git changes/)).toHaveLength(2));
  expect(screen.queryByText(/Session status unavailable|running shell/)).toBeNull();
});

it("updates the inactivity filter from the newest activity or visit and searches warning text", async () => {
  host.folders = { a: "/linked" };
  host.invoke.mockResolvedValue(dirty);
  render(
    pane([item("a"), item("b", { visitedAt: Date.now() - day }), item("c", { lastActivityAt: 0 })]),
  );
  await screen.findByText(/2 conflicts/);
  fireEvent.click(screen.getByRole("radio", { name: "Idle 30d (1)" }));
  expect(screen.getByText("Workspace a")).toBeTruthy();
  expect(screen.queryByText("Workspace b")).toBeNull();
  expect(screen.queryByText("Workspace c")).toBeNull();
  fireEvent.change(screen.getByLabelText("Filter workspace review"), {
    target: { value: "untracked" },
  });
  expect(screen.getByText("Workspace a")).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Filter workspace review"), {
    target: { value: "missing" },
  });
  expect(screen.getByText(/No workspaces match/)).toBeTruthy();
});

it("discards late inventory and cancels queued work on scope changes and close", async () => {
  const gates: ((result: typeof clean) => void)[] = [];
  host.folders = { a: "/one", b: "/two", c: "/three" };
  host.invoke.mockImplementation(() => new Promise((r) => gates.push(r)));
  const first = [item("a"), item("b"), item("c")];
  const view = render(pane(first));
  expect(host.invoke).toHaveBeenCalledTimes(2);
  host.folders = { a: "/next" };
  view.rerender(pane([item("a")], "different scope"));
  expect(host.invoke).toHaveBeenCalledTimes(3);
  await act(async () => {
    gates[0]!(dirty);
    gates[1]!(dirty);
    gates[2]!(clean);
  });
  expect(host.invoke).toHaveBeenCalledTimes(3);
  await screen.findByText(/No local Git changes/);
  expect(screen.queryByText(/2 conflicts/)).toBeNull();
  host.folders = { a: "/one", b: "/two", c: "/three" };
  view.rerender(pane(first));
  view.unmount();
  await act(async () => {
    gates[3]!(dirty);
    gates[4]!(dirty);
  });
  expect(host.invoke).toHaveBeenCalledTimes(5);
});

it("times out an unresponsive local scan, leaving incomplete checks visible and refusing late evidence", async () => {
  host.folders = { a: "/first", b: "/second", c: "/third" };
  let resolve!: (value: typeof clean) => void;
  const slow = new Promise<typeof clean>((done) => {
    resolve = done;
  });
  host.invoke.mockReturnValue(slow);
  vi.useFakeTimers();
  try {
    render(pane([item("a"), item("b"), item("c")]));
    await act(() => vi.advanceTimersByTimeAsync(8001));
    expect(screen.getByText(/3 with incomplete checks/)).toBeTruthy();
    expect(screen.getAllByText(/Git status unavailable/)).toHaveLength(3);
    await act(async () => {
      resolve(clean);
    });
    expect(host.invoke).toHaveBeenCalledTimes(2);
    expect(screen.queryByText(/No local Git changes/)).toBeNull();
    expect((button("Refresh workspace review") as HTMLButtonElement).disabled).toBe(false);
  } finally {
    vi.useRealTimers();
  }
});

it("executes confirmed worktree removal and stale pruning, and keeps ancestors when a child drifts", async () => {
  const parent = item("p1");
  const child = item("c1", { parentId: "p1" });
  const cleanSolo = item("s1");
  host.catalogItems = [parent, child, cleanSolo];
  host.folders = { p1: "/wt/parent", c1: "/wt/child", s1: "/wt/solo" };
  let childChecks = 0;
  host.invoke.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "project_terminal_ports") return Promise.resolve([]);
    if (cmd === "project_workspace_maintenance") {
      if (args?.workspaceRoot === "/wt/child") {
        childChecks++;
        if (childChecks > 1) return Promise.resolve({ ...cleanWorktree, head: "drifted999" });
      }
      if (args?.workspaceRoot === "/wt/solo") {
        return Promise.resolve({
          ...cleanWorktree,
          staleWorktrees: [{ name: "gone-wt", path: "/wt/gone" }],
        });
      }
      return Promise.resolve(cleanWorktree);
    }
    if (cmd === "project_workspace_cleanup") return Promise.resolve({ status: "done" });
    return Promise.resolve(null);
  });

  render(pane([parent, child, cleanSolo]));
  await waitFor(() =>
    expect(
      (screen.getByRole("checkbox", { name: "Select workspace Workspace s1" }) as HTMLButtonElement)
        .disabled,
    ).toBe(false),
  );
  expect(document.body.textContent).not.toContain("/wt/gone");

  fireEvent.click(screen.getByRole("checkbox", { name: "Select workspace Workspace p1" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Select workspace Workspace c1" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Select workspace Workspace s1" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Select stale worktree gone-wt" }));
  fireEvent.click(button("Review cleanup (4)"));
  fireEvent.click(button("Confirm cleanup"));

  await screen.findByText("Workspace cleanup summary");
  expect(screen.getByText(/Worktree branch or commit changed since review/)).toBeTruthy();
  expect(screen.getByText(/A child workspace was not cleaned up/)).toBeTruthy();
  expect(host.removeWorkspace).toHaveBeenCalledExactlyOnceWith(scope, "s1");
  expect(host.bindFolder).toHaveBeenCalledExactlyOnceWith(scope, "s1", undefined);
  expect(host.worktreesRun).toHaveBeenCalledWith(scope);
  expect(host.invoke).toHaveBeenCalledWith(
    "project_workspace_cleanup",
    expect.objectContaining({
      account: "owner",
      action: expect.objectContaining({ kind: "pruneStaleWorktree", name: "gone-wt" }),
    }),
  );
});
