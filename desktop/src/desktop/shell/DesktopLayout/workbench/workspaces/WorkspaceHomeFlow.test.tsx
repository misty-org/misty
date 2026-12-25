import { act, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces";
import { allLayoutViews, workspaceSurfaceFromRoute } from "@/features/app-windows";
import {
  active,
  button,
  closeLast,
  draftTab,
  open,
  scope,
  setUpWorkspaceFlow,
  start,
  store,
} from "@/tests/workspace_flow";
import { bindWorkspaceFolder, useWorkspaceFolder } from "./workspace_folder";
import { WorkspaceCommands } from "./WorkspaceCommands";
import { WorkspaceHome } from "./WorkspaceHome";
import { requestWorkspace, updateLocalWorkspace, workspacePath, workspaceRouteId } from "./catalog";
import { currentWorkspaceSession } from "./workspace_session_view";

const { host, agentsMock, spacesMock, shortcutsMock } = await vi.hoisted(
  () => import("@/tests/mocks/WorkspaceFlowMocks"),
);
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
vi.mock("@/features/agents/work_screens", () => import("@/features/agents"));
vi.mock("@/features/spaces/space_screens", () => import("@/features/spaces"));
vi.mock("@/features/agents", () => agentsMock());
vi.mock("@/features/spaces", async () => {
  const { spaceWindow } = await import("@/features/app-windows");
  return spacesMock(() => spaceWindow().spaceId);
});
vi.mock("@/features/shortcuts", () => shortcutsMock());

setUpWorkspaceFlow();

/** Opens a new tab from the New chat menu, as an agent's chat or as its own CLI. */
async function newTab(name: string, as: "Chat" | "TUI" = "Chat") {
  fireEvent.keyDown(button("New chat"), { key: "Enter" });
  fireEvent.keyDown(await screen.findByRole("menuitem", { name: as }), { key: "ArrowRight" });
  fireEvent.click(await screen.findByRole("menuitem", { name }));
}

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
  await newTab("Codex");
  expect((screen.getByLabelText("Workspace prompt") as HTMLTextAreaElement).value).toBe("");
  fireEvent.change(screen.getByLabelText("Workspace prompt"), { target: { value: "Second" } });
  fireEvent.click(draftTab("Codex"));
  expect(((await screen.findByLabelText("Workspace prompt")) as HTMLTextAreaElement).value).toBe(
    "Keep this",
  );
  expect(host.linked).not.toHaveBeenCalled();
  expect(host.control).not.toHaveBeenCalled();
});

it("keeps running sessions in Overview outside the agent chat", async () => {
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
  expect(overview.contains(await screen.findByText("Running sessions"))).toBe(true);
  expect(overview.contains(screen.getByText("Build"))).toBe(true);
});

it("restores only live scoped shells, without launching a process or granting access on mount", async () => {
  const id = start("Session", "secret-project");
  const live = { id: "mode-terminal-present", label: "Build" };
  const extra = { id: "mode-terminal-unlinked", label: "Other terminal" };
  const key = "misty.workspace.shells.v1." + JSON.stringify([scope(), id]);
  sessionStorage.setItem(key, JSON.stringify([live.id, "mode-terminal-stale"]));
  host.list.mockResolvedValue([live, extra]);

  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  expect(await screen.findByText("Build")).toBeTruthy();
  expect(host.list).toHaveBeenCalledWith(scope());
  expect(screen.queryByText("Other terminal")).toBeNull();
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

it("creates the isolated branch only on explicit submit and opens the worktree in review", async () => {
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
  expect(button("Create").hasAttribute("disabled")).toBe(true);
  host.selectFolder.mockResolvedValueOnce(["/trees"]);
  fireEvent.click(button("Choose worktree parent"));
  expect(await screen.findByText("/trees/preview")).toBeTruthy();
  expect(host.invoke.mock.calls.map((c) => c[0])).not.toContain("host_worktree_add");
  fireEvent.click(button("Create"));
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
  expect(host.linked).not.toHaveBeenCalled();
  fireEvent.click(button("Show changes"));
  expect(await screen.findByText("Reviewing /trees/preview")).toBeTruthy();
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
  expect(await screen.findByLabelText("Workspace prompt")).toBeTruthy();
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
  expect(await screen.findByTestId("files-tool")).toBeTruthy();
  expect(host.selectFolder).not.toHaveBeenCalled();
  expect(host.linked).not.toHaveBeenCalled();
  fireEvent.click(button("Show changes"));
  await screen.findByText("Reviewing /project");
  act(() => bindWorkspaceFolder(scope(), id, "/trees/preview"));
  await screen.findByText("Reviewing /trees/preview");
  expect(screen.queryByText("Reviewing /project")).toBeNull();
  expect(host.selectFolder).not.toHaveBeenCalled();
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

it("blocks launch with no installed engines and preserves submitted prompts when launching a workspace agent", async () => {
  const id = start("misty-ui");
  bindWorkspaceFolder(scope(), id, "/project");
  const view = render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  await screen.findByLabelText("Workspace prompt");
  expect(button("Send prompt").hasAttribute("disabled")).toBe(true);
  expect(button("Manage engines")).toBeTruthy();
  expect(screen.queryByRole("tab")).toBeNull();
  expect(host.linked).not.toHaveBeenCalled();

  host.engines = [{ id: "claude", name: "Claude Code", installed: true, version: "1.0.0" }];
  view.rerender(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  expect(button("Send prompt").hasAttribute("disabled")).toBe(false);
  fireEvent.change(screen.getByLabelText("Workspace prompt"), { target: { value: "Keep draft" } });
  await newTab("Claude Code");
  expect((screen.getByLabelText("Workspace prompt") as HTMLTextAreaElement).value).toBe("");
  fireEvent.change(screen.getByRole("textbox", { name: "Workspace prompt" }), {
    target: { value: "Explain the layout" },
  });
  fireEvent.click(button("Send prompt"));
  await waitFor(() =>
    expect(currentWorkspaceSession(scope(), id)).toMatchObject({
      provider: "claude",
      mode: "chat",
    }),
  );
  fireEvent.click(draftTab("Claude Code"));
  expect((screen.getByLabelText("Workspace prompt") as HTMLTextAreaElement).value).toBe(
    "Keep draft",
  );
  // A chat runs on the engine, so it starts no terminal.
  expect(host.linked).not.toHaveBeenCalled();
});

it("presets the composer for each engine without launching or overwriting another draft", async () => {
  const id = start("Engines");
  bindWorkspaceFolder(scope(), id, "/project");
  host.engines = [
    { id: "codex", name: "Codex", installed: true },
    { id: "claude", name: "Claude Code", installed: true },
  ];
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  await screen.findByLabelText("Workspace prompt");
  fireEvent.change(screen.getByLabelText("Workspace prompt"), { target: { value: "Unsent" } });
  for (const name of ["Claude Code", "Codex"]) {
    await newTab(name);
    expect(screen.queryByText("Blank chat")).toBeNull();
    expect(screen.getByPlaceholderText("Message " + name + " in Engines…")).toBeTruthy();
    expect(screen.queryByTestId("terminal-view")).toBeNull();
  }
  closeLast("Codex");
  expect(screen.getByPlaceholderText("Message Claude Code in Engines…")).toBeTruthy();
  closeLast("Claude Code");
  expect((screen.getByLabelText("Workspace prompt") as HTMLTextAreaElement).value).toBe("Unsent");
  closeLast("Claude Code");
  expect(screen.queryByRole("tab")).toBeNull();
  await newTab("Claude Code");
  expect(screen.getByPlaceholderText("Message Claude Code in Engines…")).toBeTruthy();
  expect(host.linked).not.toHaveBeenCalled();
  expect(host.write).not.toHaveBeenCalled();
});

it("starts an agent's own CLI only from the TUI list", async () => {
  const id = start("Terminal tab");
  bindWorkspaceFolder(scope(), id, "/project");
  host.engines = [{ id: "codex", name: "Codex", installed: true }];
  host.linked.mockResolvedValueOnce("mode-terminal-agent-1");
  render(
    <MemoryRouter>
      <WorkspaceHome id={id} scope={scope()} />
    </MemoryRouter>,
  );
  await screen.findByLabelText("Workspace prompt");
  await newTab("Codex", "TUI");
  await waitFor(() =>
    expect(host.linked).toHaveBeenCalledExactlyOnceWith(
      scope(),
      "/project",
      "codex",
      expect.any(Function),
    ),
  );
  expect(currentWorkspaceSession(scope(), id)).toMatchObject({
    target: "mode-terminal-agent-1",
    mode: "terminal",
  });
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
  fireEvent.click(button("Close Review"));
  expect(screen.queryByRole("tab", { name: "Review" })).toBeNull();
  fireEvent.click(await screen.findByText("Resume"));
  expect(await screen.findByRole("tab", { name: "Review" })).toBeTruthy();
  expect(host.linked).not.toHaveBeenCalled();
  expect(host.control).not.toHaveBeenCalled();
});
