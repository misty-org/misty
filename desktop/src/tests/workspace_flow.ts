import { cleanup, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, vi } from "vitest";
import {
  activeLayoutView,
  startWorkspaceSides,
  switchSpaceWindow,
  useProfileWindowStore,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { globalScopeKey } from "@/desktop/shell/DesktopLayout/shell_modes";
import { createLocalWorkspace } from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import { host } from "./mocks/WorkspaceFlowMocks";

export const store = useWorkspaceStore.getState;
export const active = () => activeLayoutView(store().layout);
export const open = (view: WorkspaceView) => store().focusView(view.id);
export const scope = (account: string = host.account) =>
  globalScopeKey(account, "profile", "desktop");
export const button = (name: string) => screen.getByRole("button", { name });
export const draftTab = (name: string) =>
  screen.getAllByRole("tab", { name }).find((tab) => tab.getAttribute("aria-selected") !== "true")!;
export const closeLast = (name: string) =>
  fireEvent.click(screen.getAllByRole("button", { name: "Close " + name }).at(-1)!);
export const start = (name: string, projectId?: string) =>
  createLocalWorkspace(scope(), { name, status: "todo", projectId });

/** A fresh account, window and native host for each test. */
export function setUpWorkspaceFlow() {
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
      if (command === "host_worktree_add")
        return { path: params.path, branch: "refs/heads/preview" };
      throw new Error("Unexpected command " + command);
    });
    host.shortcuts.clear();
    host.engines = [];
    host.extras.mockResolvedValue([]);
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
}
