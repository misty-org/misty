import { act, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({
  searched: [] as string[],
  commandMenu: vi.fn(),
  shortcuts: new Map<string, () => unknown>(),
  invoke: vi.fn(),
  fileSearch: vi.fn(),
  fileOpen: vi.fn(),
  selected: vi.fn(),
  routes: [] as string[],
}));

vi.mock("@/native/invoke", () => ({ invoke: calls.invoke }));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "u1" } }) }));
const owner = vi.hoisted(() => ({ account: "alice", profile: "profile", windowId: "window" }));
vi.mock("@/desktop/shell/DesktopLayout/navbar/shellModes", async (original) => ({
  ...(await original<object>()),
  useNavigationOwner: () => owner,
}));
vi.mock("@/features/shortcuts", () => ({
  ShortcutText: () => null,
  registerShortcutHandler: (id: string, fn: () => unknown) => {
    calls.shortcuts.set(id, fn);
    return () => calls.shortcuts.delete(id);
  },
  useShortcutHandler: (id: string, run: () => void) => {
    if (id === "workspace.show_commands") calls.commandMenu.mockImplementation(run);
  },
}));
vi.mock("@/features/commands", () => ({
  useCommands: () => [
    { id: "theme", title: () => "Toggle theme", keywords: () => ["dark"], run: vi.fn() },
  ],
}));
vi.mock("@/features/settings", () => ({
  openSettings: vi.fn(),
  searchSettings: () => [],
  useSettingsStore: (select: (state: { settings: null }) => unknown) => select({ settings: null }),
}));
vi.mock("@/desktop/shell/DesktopLayout/navbar/spaceNavigation", () => ({
  openWorkspaceRoute: (route: string) => calls.routes.push(route),
  openWorkspaceRouteIn: (route: string, place: string) => calls.routes.push(`${place}:${route}`),
}));
vi.mock("@/features/file-access", () => ({ FileNameIcon: () => null }));
vi.mock("@/features/agents", () => ({
  folderName: (path: string) => path,
  openFolderFile: calls.fileOpen,
  readDeviceState: async () => null,
  searchFolderFiles: calls.fileSearch,
  shortAgo: () => "1d",
  updateDeviceState: async () => ({}),
}));
vi.mock("@/features/spaces", () => {
  const Icon = () => null;
  const kind = { Icon, tone: "neutral", label: "Note" };
  const spaces = { spaces: [{ id: "s1", name: "Home", updated_at: "" }] };
  const found = { artifacts: [], loading: false };
  return {
    appRoute: (space: string, app: string) => `/spaces/${space}/apps/${app}`,
    MessageContextPreview: () => null,
    spaceNavigationName: (space: { name?: string }) => space.name ?? "",
    TaskPreview: () => null,
    useSpacesStore: (select: (state: typeof spaces) => unknown) => select(spaces),
    kindIcon: { chat: kind, note: kind, image: kind, file: kind },
    searchSpaceText: async (_space: string, words: string) => {
      calls.searched.push(words);
      return [];
    },
    useSpaceGallery: () => ({ items: [], loading: false }),
    useSpaceConversationList: () => ({ data: [] }),
    useSearchableArtifacts: () => found,
    useWindowSpace: () => ({ id: "s1" }),
    conversationPath: (space: string, conv: { id: string }) => `/spaces/${space}/chat/${conv.id}`,
    spaceChatPath: (space: string) => `/spaces/${space}/chat`,
    spacesAPI: {
      createConversation: async () => ({ id: "dm1", title: "DM" }),
    },
  };
});

import { useSearchDialog } from "./searchStore";
import { WorkspaceSearch } from "./WorkspaceSearch";
import { useFileTarget } from "@/desktop/shell/DesktopLayout/build-page/workspaces/files/workspaceFileTarget";
import {
  archiveBuildThread,
  buildThreadPath,
  createBuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import type { WorkspaceView } from "@/features/app-windows";
import { globalScopeKey } from "@/desktop/shell/DesktopLayout/navbar/shellModes";

let host: HTMLDivElement;
let root: Root;

const input = () => document.querySelector<HTMLInputElement>(".misty-search-input")!;
const rows = () =>
  [...document.querySelectorAll<HTMLElement>(".misty-search-item")].map(
    (row) => row.querySelector(".misty-search-title")?.textContent ?? "",
  );
const show = (search: ReactNode) => act(() => root.render(<MemoryRouter>{search}</MemoryRouter>));
const type = (text: string) =>
  act(() => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input(), text);
    input().dispatchEvent(new Event("input", { bubbles: true }));
  });
const settle = () =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(250);
  });

beforeEach(async () => {
  // The page has loaded it by the time anybody searches.
  await import("./SearchBody");
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  Element.prototype.scrollIntoView ??= () => undefined;
  calls.routes.length = 0;
  calls.searched.length = 0;
  calls.invoke.mockReset();
  calls.selected.mockClear();
  calls.fileOpen.mockReset().mockReturnValue("/build");
  calls.fileSearch.mockReset().mockResolvedValue([]);
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  show(<WorkspaceSearch onOpen={() => undefined} />);
  await act(async () => useSearchDialog.getState().setOpen(true));
});

afterEach(() => {
  act(() => useSearchDialog.getState().setOpen(false));
  act(() => root.unmount());
  host.remove();
  useFileTarget.setState({ source: undefined });
  vi.useRealTimers();
});

describe("search", () => {
  it("opens the command-only launcher directly with the desktop command", async () => {
    act(() => useSearchDialog.getState().setOpen(false));
    act(() => {
      calls.commandMenu();
    });
    await settle();
    expect(useSearchDialog.getState().initial).toBe("/");
    expect(rows()).toContain("Toggle theme");
  });

  it("finds commands", async () => {
    type("/ dark");
    await settle();
    expect(rows()).toEqual(["Toggle theme"]);
  });
});

function tab(id: string, title: string, route: string, lastFocusedAt = 2): WorkspaceView {
  return {
    id,
    title,
    route,
    surfaceId: "space",
    groupKey: "space:s1",
    instanceKey: id,
    sidebarVisible: true,
    state: null,
    createdAt: 1,
    lastFocusedAt,
  };
}
const thread = (scope: string, title: string) =>
  createBuildThread(scope, { folderId: "repo-shop", folderPath: "/approved/shop", title }).id;
/** A fresh profile, and the scope its Build threads are kept in. */
const buildScope = () => {
  owner.profile = crypto.randomUUID();
  return globalScopeKey(owner.account, owner.profile, owner.windowId);
};
const windowScope = (space = "s1") =>
  JSON.stringify(["alice", crypto.randomUUID(), "window", space]);
function jump(scope: string, tabs: WorkspaceView[] = []) {
  show(
    <WorkspaceSearch
      onOpen={calls.selected}
      jump={{ scope, spaceId: "s1", current: "active", tabs }}
    />,
  );
}

describe("Workbench Quick Open", () => {
  it("shows this window's threads, archived ones last, and skips tabs without sending search terms", async () => {
    thread(buildScope(), "Launch outside");
    const scope = buildScope();
    const id = thread(scope, "Launch review");
    const archived = thread(scope, "Launch archive");
    archiveBuildThread(scope, archived);
    jump(scope, [
      tab("archive", "Launch stale", buildThreadPath(archived)),
      tab("outside", "Launch outside", "/spaces/s12/settings"),
      tab("personal", "Launch personal", "/chats"),
    ]);
    type("w: launch");
    await settle();
    expect(rows()).toEqual(["Launch review", "Launch archive"]);
    expect(calls.searched).toEqual([]);
    expect(calls.fileSearch).not.toHaveBeenCalled();
    act(() => document.querySelector<HTMLElement>(".misty-search-item")!.click());
    expect(calls.routes).toEqual([buildThreadPath(id)]);
  });
  it("rejects a mismatched Space while layout is settling", async () => {
    buildScope();
    jump(windowScope("s2"), [tab("private", "Private journal", "/spaces/s1/note")]);
    type("w: private");
    await settle();
    expect(rows()).toEqual([]);
    expect(calls.searched).toEqual([]);
  });
  it("narrows by a prefix, widens on Backspace, and suppresses underlying number commands", async () => {
    jump(windowScope(), [tab("review", "Budget review", "/spaces/s1/notes")]);
    type("/theme");
    expect(input().value).toBe("theme");
    await settle();
    expect(rows()).toEqual(["Toggle theme"]);
    act(() => {
      calls.shortcuts.get("workspace.tab_1")?.();
    });
    expect(calls.selected).not.toHaveBeenCalled();
    type("");
    act(() => {
      input().dispatchEvent(new KeyboardEvent("keydown", { key: "Backspace", bubbles: true }));
    });
    type("budget");
    await settle();
    expect(rows()).toContain("Budget review");
  });
  it("searches already authorized local files with ~ and skips Space text requests", async () => {
    calls.fileSearch.mockResolvedValue([
      { name: "budget.txt", path: "/approved/budget.txt", rel: "budget.txt", match: 1 },
    ]);
    jump(windowScope());
    type("~ budget");
    await settle();
    expect(rows()).toEqual(["budget.txt"]);
    expect(calls.searched).toEqual([]);
    act(() => document.querySelector<HTMLElement>(".misty-search-item")!.click());
    expect(calls.fileOpen).toHaveBeenCalledWith("/approved/budget.txt");
    expect(calls.routes).toEqual(["/build"]);
  });
});

it("opens a relative path, line and column in the focused worktree, keeping the query local", async () => {
  const scope = windowScope();
  const id = thread(scope, "Fix");
  const open = vi.fn();
  const source = {
    id,
    scope,
    account: "alice",
    viewId: "active",
    root: "/approved/trees/feature",
    recent: () => ["src/WorkspaceList.tsx", "missing/WorkspaceList.tsx"],
    open,
  };
  calls.invoke.mockResolvedValue([{ rel: "src/WorkspaceList.tsx", isDir: false }]);
  act(() => useFileTarget.setState({ source }));
  jump(scope, [tab("active", "Fix", buildThreadPath(id))]);
  type("~ work list:38:7");
  await settle();
  expect(calls.invoke).toHaveBeenCalledWith("project_file_index", {
    account: "alice",
    path: source.root,
    workspaceRoot: source.root,
  });
  expect(rows().filter((name) => name === "WorkspaceList.tsx")).toHaveLength(1);
  expect(document.body.textContent).toContain("Recent files");
  expect(calls.searched).toEqual([]);
  act(() => document.querySelector<HTMLElement>(".misty-search-item")!.click());
  expect(open).toHaveBeenCalledExactlyOnceWith({
    relative: "src/WorkspaceList.tsx",
    line: 38,
    column: 7,
  });
  expect(calls.routes).toEqual([]);
  expect(calls.fileOpen).not.toHaveBeenCalled();
});

it.each([null, "s1"])("finds files with the scope the app gives it (Space %s)", async (spaceId) => {
  const scope = buildScope();
  const id = thread(scope, "Fix");
  const other = thread(scope, "Next");
  const open = vi.fn();
  const source = {
    id,
    scope,
    account: "alice",
    viewId: "active",
    root: "/approved/project",
    recent: () => [],
    open,
  };
  calls.invoke.mockResolvedValue([{ rel: "src/math.ts", isDir: false }]);
  act(() => useFileTarget.setState({ source }));
  const tabs = [tab("active", "Fix", buildThreadPath(id))];
  show(
    <WorkspaceSearch onOpen={calls.selected} jump={{ scope, spaceId, current: "active", tabs }} />,
  );
  type("~ math");
  await settle();
  expect(rows()).toEqual(["math.ts"]);
  act(() => document.querySelector<HTMLElement>(".misty-search-item")!.click());
  expect(open).toHaveBeenCalledWith({ relative: "src/math.ts" });
  act(() => useSearchDialog.getState().setOpen(true));
  type("w: next");
  await settle();
  act(() => document.querySelector<HTMLElement>(".misty-search-item")!.click());
  expect(calls.routes).toEqual([buildThreadPath(other)]);
});

it("cannot reuse a file target from a background pane, account or Space", async () => {
  const scope = windowScope();
  const id = thread(scope, "Fix");
  const source = {
    id,
    scope,
    account: "alice",
    viewId: "active",
    root: "/approved/project",
    recent: () => [],
    open: vi.fn(),
  };
  calls.invoke.mockResolvedValue([{ rel: "private.txt", isDir: false }]);
  jump(scope, [tab("active", "Fix", buildThreadPath(id))]);
  for (const patch of [{ viewId: "other" }, { account: "other" }, { scope: windowScope("s2") }]) {
    act(() => useFileTarget.setState({ source: { ...source, ...patch } }));
    type("~ private");
    await settle();
    expect(rows()).not.toContain("private.txt");
    expect(calls.invoke).not.toHaveBeenCalledWith("project_file_index", expect.anything());
  }
});
