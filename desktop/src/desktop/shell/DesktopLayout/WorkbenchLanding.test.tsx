import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { MemoryRouter, useLocation } from "react-router-dom";
import type { WorkspaceView } from "@/features/app-windows";
import { requestWorkspace } from "./workbench/workspaces/catalog";
import { ShellPage } from "./ShellPage";

vi.mock("@/features/file-manager", () => ({ FilesPage: () => <p>Your files</p> }));
vi.mock("./workbench/workspaces/BotThreadView", () => ({ BotThreadView: () => null }));
vi.mock("./workbench/workspaces/WorkspaceHome", () => ({ WorkspaceHome: () => null }));
vi.mock("./workbench/bot_registry", () => ({
  remoteBotRouteId: () => undefined,
  useRemoteBots: () => [],
}));
vi.mock("@/features/sessions", () => ({
  useBotsStore: () => undefined,
  parseBotWorkspaceId: () => null,
}));
const owner = vi.hoisted(() => ({ space: "sample", create: true, shown: true, hints: true }));
vi.mock("@/features/app-windows", () => ({
  useSpaceWindowStore: () => owner.space,
  useWorkspaceViewShown: () => owner.shown,
}));
const terminal = vi.hoisted(() => ({ desktop: false, scratch: vi.fn(), folder: vi.fn() }));
vi.mock("@/features/agents", () => ({
  openScratchTerminal: terminal.scratch,
  openTerminalFolder: terminal.folder,
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => terminal.desktop }));
vi.mock("@/features/spaces", async () => ({
  ...(await import("@/features/spaces/routes/space_route")),
  ...(await import("@/features/spaces/tasks/tasks_route")),
  useWindowSpace: () => (owner.space ? { id: owner.space, is_personal: false } : undefined),
  useSpacesStore: (select: (s: { spaces: { id: string; is_personal?: boolean }[] }) => unknown) =>
    select({ spaces: owner.space ? [{ id: owner.space, is_personal: false }] : [] }),
  spaceCan: (_space: unknown, permission: string) =>
    permission === "projects.create" && owner.create,
}));
vi.mock("@/features/shortcuts", () => ({
  useShortcutLabel: (id: string) =>
    owner.hints
      ? (
          {
            "workspace.new_tab": "⌘T",
            "app.switch_space": "Ctrl+J",
            "app.previous_mode": "⇧⌘Y",
          } as Record<string, string>
        )[id]
      : "",
}));
vi.mock("@/shared/lib/workspace_title_port", () => ({ useWorkspaceViewTitleSafe: () => {} }));
vi.mock("./shell_modes", () => ({
  globalPagePath: (page: string) =>
    page === "workbench" ? "/work" : page === "agent-tasks" ? "/tasks" : `/${page}`,
  globalScopeKey: () => "global-scope",
  localPagePath: () => "/workbench",
  navigationKey: () => owner.space,
  useNavigationOwner: () => ({ account: "me", profile: "one", windowId: "desktop" }),
}));

function CurrentRoute() {
  const { pathname, search } = useLocation();
  return <output>{pathname + search}</output>;
}
function landing() {
  return render(
    <MemoryRouter>
      <ShellPage page="workbench" tab={{ id: "tab", route: "/work" } as WorkspaceView} />
      <CurrentRoute />
    </MemoryRouter>,
  );
}
beforeEach(() => {
  Object.assign(owner, { space: "sample", create: true, shown: true, hints: true });
  terminal.desktop = false;
  terminal.scratch.mockReset().mockResolvedValue("mode-terminal-scratch-one");
  terminal.folder.mockReset().mockResolvedValue("mode-terminal-two");
});
afterEach(cleanup);

it("creates a local workspace even when project creation is unavailable", () => {
  owner.create = false;
  terminal.desktop = true;
  const request = vi.fn();
  const stop = requestWorkspace.listen(request);
  try {
    landing();
    fireEvent.click(screen.getByRole("button", { name: "Create workspace" }));
    expect(request).toHaveBeenCalledExactlyOnceWith("global-scope", { kind: "new" });
    expect(terminal.scratch).not.toHaveBeenCalled();
    expect(terminal.folder).not.toHaveBeenCalled();
  } finally {
    stop();
  }
});

it("keeps terminal launchers out of the landing page", () => {
  terminal.desktop = true;
  landing();
  expect(screen.queryByRole("button", { name: "New terminal" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Open folder" })).toBeNull();
});

it("renders the Misty landing tile, per-key shortcuts, and board creation route", () => {
  const { container } = landing();
  expect(screen.getByRole("heading", { name: "MISTY" })).toBeTruthy();
  expect(container.querySelector("[data-slot=landing-brand] svg")).toBeTruthy();
  expect(screen.getByText("Select a workspace from the sidebar to begin.")).toBeTruthy();
  expect(Array.from(container.querySelectorAll("kbd")).map((key) => key.textContent)).toEqual([
    "Ctrl",
    "J",
    "⇧",
    "⌘",
    "Y",
  ]);
  fireEvent.click(screen.getByRole("button", { name: "Add board" }));
  expect(screen.getByText("/spaces/sample/tasks?newProject=1")).toBeTruthy();
});

it("opens global Tasks when board creation is unavailable and omits retired Hub", () => {
  owner.create = false;
  landing();
  expect(screen.queryByRole("button", { name: "Add board" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Open tasks" }));
  expect(screen.getByText("/tasks")).toBeTruthy();
});

it("respects disabled shortcut hints and the no-Space fallback", () => {
  owner.hints = false;
  owner.space = "";
  const { container } = landing();
  expect(container.querySelector("kbd")).toBeNull();
  expect(screen.queryByRole("button", { name: "Create workspace" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Open tasks" }));
  expect(screen.getByText("/tasks")).toBeTruthy();
});

it("keeps Files open while another page is in front", async () => {
  const page = () => (
    <MemoryRouter>
      <ShellPage page="files" tab={{ id: "files", route: "/files" } as WorkspaceView} />
    </MemoryRouter>
  );
  const { rerender } = render(page());
  const files = await screen.findByText("Your files");
  owner.shown = false;
  rerender(page());
  expect(screen.getByText("Your files")).toBe(files);
});
