import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { MemoryRouter, useLocation } from "react-router-dom";
import type { WorkspaceView } from "@/features/app-windows";
import { ShellPage } from "@/desktop/shell/DesktopLayout/ShellPage";

vi.mock("@/desktop/shell/DesktopLayout/bots/BotsPage", () => ({
  BotsPage: ({ route }: { route: string }) => <div>Bot at {route}</div>,
}));
vi.mock("./BuildThreadView", () => ({
  BuildThreadHome: ({ threadId }: { threadId: string }) => <div>Thread {threadId}</div>,
}));
const owner = vi.hoisted(() => ({ space: "sample", shown: true }));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  useSpaceWindowStore: () => owner.space,
  useWorkspaceViewShown: () => owner.shown,
}));
const desktop = vi.hoisted(() => ({ native: false }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => desktop.native }));
vi.mock("@/features/spaces", async (original) => ({
  ...(await original<object>()),
  ...(await import("@/features/spaces/routes/space_route")),
  ...(await import("@/features/spaces/tasks/tasks_route")),
  useWindowSpace: () => (owner.space ? { id: owner.space } : undefined),
  useSpacesStore: (select: (s: { spaces: { id: string }[] }) => unknown) =>
    select({ spaces: owner.space ? [{ id: owner.space }] : [] }),
  spaceCan: () => true,
}));
vi.mock("@/shared/lib/workspace_title_port", () => ({ useWorkspaceViewTitleSafe: () => {} }));
vi.mock("@/desktop/shell/DesktopLayout/navbar/shell_modes", () => ({
  globalPagePath: (page: string) =>
    page === "workbench" ? "/build" : page === "agent-tasks" ? "/tasks" : `/${page}`,
  globalScopeKey: () => "global-scope",
  localPagePath: () => "/workbench",
  navigationKey: () => owner.space,
  useNavigationOwner: () => ({ account: "me", profile: "one", windowId: "desktop" }),
}));

function CurrentRoute() {
  const { pathname, search } = useLocation();
  return <output>{pathname + search}</output>;
}

function landing(route = "/build", page: "workbench" | "bots" = "workbench") {
  return render(
    <MemoryRouter>
      <ShellPage page={page} tab={{ id: "tab", route } as WorkspaceView} />
      <CurrentRoute />
    </MemoryRouter>,
  );
}

beforeEach(() => {
  Object.assign(owner, { space: "sample", shown: true });
  desktop.native = false;
});
afterEach(cleanup);

it("shows Build project actions instead of Tasks board creation on desktop", async () => {
  desktop.native = true;
  landing();
  expect(await screen.findByText("Open a folder to start building")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Add project" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Add board" })).toBeNull();
});

it("opens Build without needing a Space", async () => {
  owner.space = "";
  desktop.native = true;
  landing();
  expect(await screen.findByText("Open a folder to start building")).toBeTruthy();
});

it("opens a Build thread directly from /build?thread=<id>", async () => {
  landing("/build?thread=bthr_12345678");
  expect(await screen.findByText("Thread bthr_12345678")).toBeTruthy();
});

it("shows a Bot on the Bots page", async () => {
  landing("/bots?bot=b1", "bots");
  expect(await screen.findByText("Bot at /bots?bot=b1")).toBeTruthy();
});
