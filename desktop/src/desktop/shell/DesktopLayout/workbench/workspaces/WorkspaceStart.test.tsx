import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { WorkspaceSetup } from "./WorkspaceSetup";
import { startCreatedWorkspace } from "./workspace_start";
import { sessionIds, sessionKey } from "./workspace_sessions";
import { useFileTarget } from "./files/workspace_file_target";

const f = vi.hoisted(() => ({
  active: "card",
  engines: vi.fn(),
  extras: vi.fn(),
  agent: vi.fn(),
  terminal: vi.fn(),
  scratch: vi.fn(),
  linked: vi.fn(),
  show: vi.fn(),
  createTree: vi.fn(),
  branches: vi.fn(),
  prefs: { branchPrefix: "", startFromRemote: false },
  verified: vi.fn(),
  save: vi.fn(),
}));
vi.mock("@/features/agents/project_repository", () => ({
  repositoryForgeAPI: { branches: f.branches },
}));
vi.mock("@/features/settings", () => ({ useWorktreeDefaults: () => f.prefs }));
vi.mock("@/features/app-windows", () => ({
  activeLayoutView: () => ({ route: f.active }),
  useWorkspaceStore: { getState: () => ({ layout: {} }) },
}));
vi.mock("@/features/agents", () => ({
  listEngines: f.engines,
  listTerminalAgents: f.extras,
  openLinkedTerminal: f.linked,
  openScratchTerminal: f.scratch,
  openWorkspaceAgent: f.agent,
}));
vi.mock("./agent_terminal", () => ({ showAgentTerminal: f.terminal }));
vi.mock("@/features/engine-config/channels", () => ({
  OFFERED_ENGINES: ["codex", "claude", "gemini"],
  ENGINE_NAMES: { codex: "Codex", claude: "Claude Code", gemini: "Gemini CLI" },
}));
vi.mock("@/features/spaces", () => ({ useProjectRepositoryStore: () => undefined }));
vi.mock("./workspace_session_view", () => ({ showWorkspaceSession: f.show }));
vi.mock("@/desktop/shell/DesktopLayout/workbench/worktrees", () => ({
  failureText: String,
  allowedWorkspaceRef: () => true,
  useWorktrees: () => ({ rows: [] }),
  addWorktree: f.createTree,
  worktreePath: (root: string, name: string) => root + "/" + name,
  worktreeFolderName: (value: string) => value,
}));
vi.mock("./workspace_folder", () => ({
  folderSourceName: () => "Demo",
  useWorkspaceFolder: () => undefined,
  useVerifiedFolder: (_account: string, path?: string) => ({
    folder: path ? { path, git: { branch: "main", repo_name: "Test" } } : undefined,
  }),
  readWorkspaceFolder: f.verified,
  pickWorkspaceFolder: async () => ({ path: "/approved" }),
}));
vi.mock("./files/workspace_drafts", () => ({ hasWorkspaceDraft: () => false }));
vi.mock("./catalog", () => ({
  workspaceRouteId: (route: string) => route,
  getWorkspaceCatalog: () => ({ items: [] }),
  updateLocalWorkspace: vi.fn(),
  worktreesChanged: { run: vi.fn() },
}));
const name = "card";
const scope = "owner";
const props = {
  account: "alice",
  scope,
  spaceId: "alpha",
  entries: [],
  projects: [],
  onClose: vi.fn(),
  onSave: f.save,
};
const button = (name: string) => screen.getByRole("button", { name });
const choose = async (name: string) => {
  const linked = screen.queryByRole("button", { name: "After creation" });
  if (linked) fireEvent.click(linked);
  else
    fireEvent.keyDown(screen.getByRole("combobox", { name: "After creation" }), { key: "Enter" });
  await waitFor(() =>
    expect(screen.getByRole("option", { name }).getAttribute("aria-disabled")).not.toBe("true"),
  );
  fireEvent.click(screen.getByRole("option", { name }));
};
beforeEach(() => {
  vi.clearAllMocks();
  f.active = name;
  f.extras.mockResolvedValue([]);
  f.prefs = { branchPrefix: "", startFromRemote: false };
  f.engines.mockResolvedValue([
    { id: "codex", installed: true },
    { id: "claude", installed: false },
  ]);
  f.agent.mockResolvedValue("mode-terminal-agent-123");
  f.scratch.mockResolvedValue("mode-terminal-scratch-new");
  f.verified.mockResolvedValue({ path: "/source", git: { branch: "main" } });
  f.createTree.mockResolvedValue({ path: "/approved/feature" });
  if (!Element.prototype.scrollIntoView) Element.prototype.scrollIntoView = () => {};
});
afterEach(() => {
  cleanup();
  sessionStorage.removeItem(sessionKey(scope, name));
  useFileTarget.setState({ source: undefined });
});
it("does not offer standalone terminals during workspace creation", async () => {
  render(<WorkspaceSetup {...props} />);
  await choose("Open workspace");
  expect(screen.queryByText("Open private terminal")).toBeNull();
  expect(f.scratch).not.toHaveBeenCalled();
});
it("inherits worktree settings in the workspace form without launching or creating anything", async () => {
  f.prefs = { branchPrefix: "feat", startFromRemote: true };
  f.branches.mockResolvedValue({
    current: "main",
    head: "a",
    branches: [{ name: "origin/main", localName: "main", occupied: false, remote: true, oid: "b" }],
  });
  render(<WorkspaceSetup {...props} initialFolder="/source" newWorktree />);
  const input = (name: string) => screen.getByRole("textbox", { name }) as HTMLInputElement;
  expect(input("New branch name").value).toBe("feat/");
  await waitFor(() => expect(input("Start from").value).toBe("refs/remotes/origin/main"));
  expect(f.branches).toHaveBeenCalledExactlyOnceWith("/source", "alice");
  expect(f.createTree).not.toHaveBeenCalled();
  expect(f.save).not.toHaveBeenCalled();
  expect(f.agent).not.toHaveBeenCalled();
});
it("respects explicit pull request branch and commit without resolving defaults", () => {
  f.prefs = { branchPrefix: "feat", startFromRemote: true };
  const source = { branch: "review-pr-4", base: "a".repeat(40) };
  render(
    <WorkspaceSetup {...props} initialFolder="/source" newWorktree repositorySource={source} />,
  );
  const input = (name: string) => screen.getByRole("textbox", { name }) as HTMLInputElement;
  expect(input("New branch name").value).toBe(source.branch);
  expect(input("Start from").value).toBe(source.base);
  expect(f.branches).not.toHaveBeenCalled();
  expect(f.createTree).not.toHaveBeenCalled();
});
it("never applies new-branch defaults to an existing branch", async () => {
  f.prefs = { branchPrefix: "feat", startFromRemote: true };
  render(<WorkspaceSetup {...props} initialFolder="/source" />);
  fireEvent.keyDown(screen.getByRole("combobox", { name: "Checkout" }), { key: "Enter" });
  fireEvent.click(
    await screen.findByRole("option", { name: "New worktree on an existing branch" }),
  );
  const existing = screen.getByRole("textbox", {
    name: "Existing branch name",
  }) as HTMLInputElement;
  expect(existing.value).toBe("");
  expect(screen.queryByRole("textbox", { name: "Start from" })).toBeNull();
  fireEvent.change(existing, { target: { value: "release" } });
  fireEvent.click(button("Choose worktree parent"));
  await waitFor(() => expect(button("Create").hasAttribute("disabled")).toBe(false));
  fireEvent.click(button("Create"));
  await waitFor(() =>
    expect(f.createTree).toHaveBeenCalledExactlyOnceWith(
      "alice",
      "/source",
      "/approved",
      "release",
      {
        newBranch: false,
        directory: "release",
        base: undefined,
      },
    ),
  );
  expect(f.branches).not.toHaveBeenCalled();
});
it("launches in the newly created worktree, never the repository or its parent", async () => {
  render(
    <WorkspaceSetup
      {...props}
      newWorktree
      initialFolder="/source"
      repositorySource={{ branch: "feature" }}
    />,
  );
  fireEvent.click(button("Choose worktree parent"));
  await waitFor(() => expect(button("Create").hasAttribute("disabled")).toBe(false));
  await choose("Codex · Terminal");
  expect(f.agent).not.toHaveBeenCalled();
  expect(f.createTree).not.toHaveBeenCalled();
  fireEvent.click(button("Create"));
  await waitFor(() =>
    expect(f.save).toHaveBeenCalledWith(expect.anything(), "/approved/feature", "codex"),
  );
  // A chat starts no terminal. An agent that is only its own CLI starts one in the worktree.
  await startCreatedWorkspace(scope, name, "/approved/feature", "codex", () => true);
  expect(f.agent).not.toHaveBeenCalled();
  expect(sessionIds(sessionKey(scope, name))).toHaveLength(1);
  await startCreatedWorkspace(scope, name, "/approved/feature", "amp", () => true);
  expect(f.agent).toHaveBeenCalledExactlyOnceWith(
    scope,
    "/approved/feature",
    "amp",
    expect.any(Function),
  );
  expect(sessionIds(sessionKey(scope, name))).toContain("mode-terminal-agent-123");
  expect(f.linked).not.toHaveBeenCalled();
});
it("only opens files for the new view's matching, verified root and stops listening afterward", async () => {
  const open = vi.fn();
  const source = {
    scope,
    id: name,
    account: "alice",
    viewId: "view",
    root: "/verified",
    recent: () => [],
    open,
  };
  await startCreatedWorkspace(scope, name, source.root, "files", () => true);
  useFileTarget.setState({ source: { ...source, scope: "other" } });
  useFileTarget.setState({ source: { ...source, root: "/elsewhere" } });
  expect(open).not.toHaveBeenCalled();
  useFileTarget.setState({ source });
  useFileTarget.setState({ source });
  expect(open).toHaveBeenCalledOnce();
});
it("opens the terminal of an agent that has no chat", async () => {
  await startCreatedWorkspace(scope, name, "/project", "codex", () => true);
  expect(f.show).toHaveBeenLastCalledWith(scope, name, expect.objectContaining({ mode: "chat" }));
  expect(f.terminal).not.toHaveBeenCalled();
  await startCreatedWorkspace(scope, name, "/project", "amp", () => true);
  expect(f.show).toHaveBeenLastCalledWith(
    scope,
    name,
    expect.objectContaining({ title: "Amp", mode: "terminal" }),
  );
  expect(f.terminal).toHaveBeenCalledOnce();
});
it("does not launch after leaving the newly created view", async () => {
  f.active = "other";
  await startCreatedWorkspace(scope, name, "/project", "codex", () => true);
  expect(f.agent).not.toHaveBeenCalled();
  expect(f.show).not.toHaveBeenCalled();
});

it("uses the selected remote reference only after explicit worktree creation", async () => {
  f.branches.mockResolvedValue({
    current: "main",
    head: "a",
    branches: [
      { name: "main", localName: "main", oid: "a", occupied: false, remote: false },
      { name: "origin/topic", localName: "topic", oid: "b", occupied: false, remote: true },
    ],
  });
  render(
    <WorkspaceSetup
      {...props}
      newWorktree
      initialFolder="/source"
      repositorySource={{ branch: "feature" }}
    />,
  );
  expect(f.branches).not.toHaveBeenCalled();
  fireEvent.click(button("Choose starting branch"));
  fireEvent.click(await screen.findByText("origin/topic"));
  expect(f.branches).toHaveBeenCalledExactlyOnceWith("/source", "alice");
  expect((screen.getByRole("textbox", { name: "Start from" }) as HTMLInputElement).value).toBe(
    "refs/remotes/origin/topic",
  );
  expect(f.createTree).not.toHaveBeenCalled();
  expect(f.save).not.toHaveBeenCalled();
  fireEvent.click(button("Choose worktree parent"));
  await waitFor(() => expect(button("Create").hasAttribute("disabled")).toBe(false));
  fireEvent.click(button("Create"));
  await waitFor(() =>
    expect(f.createTree).toHaveBeenCalledExactlyOnceWith(
      "alice",
      "/source",
      "/approved",
      "feature",
      {
        newBranch: true,
        directory: "feature",
        base: "refs/remotes/origin/topic",
      },
    ),
  );
});

it("only offers compatible Gemini after linking a checkout and selecting the start action", async () => {
  f.engines.mockResolvedValue([{ id: "gemini", installed: true, version: "0.68.0" }]);
  render(<WorkspaceSetup {...props} initialFolder="/source" />);
  expect(f.engines).not.toHaveBeenCalled();
  await choose("Gemini CLI · Terminal");
  expect(f.agent).not.toHaveBeenCalled();
  fireEvent.click(button("Create"));
  await waitFor(() => expect(f.save).toHaveBeenCalledWith(expect.anything(), "/source", "gemini"));
  expect(f.agent).not.toHaveBeenCalled();
});

it("finds installed extra tools on demand, preserving create-before-launch for the approved folder", async () => {
  f.extras.mockResolvedValue([{ id: "opencode", name: "OpenCode" }]);
  render(<WorkspaceSetup {...props} initialFolder="/source" />);
  expect(f.engines).not.toHaveBeenCalled();
  expect(f.extras).not.toHaveBeenCalled();
  fireEvent.click(button("After creation"));
  const input = screen.getByPlaceholderText("Search actions and agents");
  fireEvent.change(input, { target: { value: "opencode" } });
  fireEvent.click(await screen.findByRole("option", { name: "OpenCode · Terminal" }));
  expect(f.extras).toHaveBeenCalledExactlyOnceWith(scope);
  expect(f.agent).not.toHaveBeenCalled();
  expect(f.save).not.toHaveBeenCalled();
  fireEvent.click(button("Create"));
  await waitFor(() =>
    expect(f.save).toHaveBeenCalledWith(expect.anything(), "/source", "opencode"),
  );
  await startCreatedWorkspace(scope, name, "/source", "opencode", () => true);
  expect(f.agent).not.toHaveBeenCalled();
  expect(f.show).toHaveBeenCalledExactlyOnceWith(
    scope,
    name,
    expect.objectContaining({ provider: "opencode", mode: "chat" }),
  );
});
it("keeps standard engines selectable when the host lacks terminal discovery", async () => {
  f.extras.mockRejectedValueOnce(new Error("old host"));
  render(<WorkspaceSetup {...props} initialFolder="/source" />);
  await choose("Codex · Terminal");
  expect(button("After creation").textContent).toContain("Codex");
  expect(f.agent).not.toHaveBeenCalled();
});
