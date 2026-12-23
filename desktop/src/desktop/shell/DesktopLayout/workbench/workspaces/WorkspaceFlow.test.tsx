import { act, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import {
  allLayoutViews,
  switchSpaceWindow,
  workspaceSurfaceFromRoute,
} from "@/features/app-windows";
import {
  active,
  button,
  open,
  scope,
  setUpWorkspaceFlow,
  start,
  store,
} from "@/tests/workspace_flow";
import { WorkspaceCommands } from "./WorkspaceCommands";
import {
  normalizeCatalog,
  requestWorkspace,
  updateLocalWorkspace,
  useWorkspaceCatalog,
  useWorkspaceBoardButton,
  workspacePath,
  workspaceRouteId,
} from "./catalog";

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

it("offers the scoped composer without starting a shell or leaving another page", async () => {
  const previous = store().addSurface(workspaceSurfaceFromRoute("/spaces/alpha/tasks")!);
  render(<WorkspaceCommands onOpen={open} />);
  act(() => requestWorkspace.run(scope("other-account"), { kind: "new" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  act(() => requestWorkspace.run(scope(), { kind: "new", suggestedName: "Launch" }));
  expect(((await screen.findByRole("textbox")) as HTMLInputElement).value).toBe("Launch");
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

it("drops the draft when switching sides and keeps Personal catalog independent of Space and account", async () => {
  start("Private release");
  const view = render(<WorkspaceCommands onOpen={open} />);
  act(() => requestWorkspace.run(scope(), { kind: "new", suggestedName: "Sensitive draft" }));
  expect(await screen.findByDisplayValue("Sensitive draft")).toBeTruthy();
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
  expect(await screen.findByRole("dialog", { name: "Workspace board" })).toBeTruthy();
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
