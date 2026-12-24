import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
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
  granted: vi.fn(),
  places: vi.fn(),
  names: vi.fn(),
  shown: vi.fn(),
}));

vi.mock("@/native/invoke", () => ({ invoke: calls.invoke }));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "u1" } }) }));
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
vi.mock("@/desktop/shell/DesktopLayout/space_navigation", () => ({
  openWorkspaceRoute: (route: string) => calls.routes.push(route),
  openWorkspaceRouteIn: (route: string, place: string) => calls.routes.push(`${place}:${route}`),
}));
vi.mock("@/features/files", () => ({
  FileNameIcon: () => null,
  disk: { granted: calls.granted, places: calls.places, search: calls.names },
}));
vi.mock("@/features/file-manager/show_in_files", () => ({ showInFiles: calls.shown }));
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
    TaskPreview: () => null,
    useSpacesStore: (select: (state: typeof spaces) => unknown) => select(spaces),
    kindIcon: { chat: kind, note: kind, image: kind, file: kind },
    searchSpaceText: async (_space: string, words: string) => {
      calls.searched.push(words);
      return [];
    },
    useSpaceGallery: () => ({ items: [], loading: false }),
    useSearchableArtifacts: () => found,
    useWindowSpace: () => ({ id: "s1" }),
  };
});

import { useSearchDialog } from "./search_store";
import { WorkspaceSearch } from "./WorkspaceSearch";
import { useFileTarget } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/workspace_file_target";
import {
  createLocalWorkspace,
  updateLocalWorkspace,
  editorPath,
  workspacePath,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import type { WorkspaceView } from "@/features/app-windows";
import { globalScopeKey } from "@/desktop/shell/DesktopLayout/shell_modes";

let host: HTMLDivElement;
let root: Root;

const input = () => document.querySelector<HTMLInputElement>(".misty-search-input")!;
const rows = () =>
  [...document.querySelectorAll<HTMLElement>(".misty-search-item")].map(
    (row) => row.querySelector(".misty-search-title")?.textContent ?? "",
  );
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
  calls.fileOpen.mockReset().mockReturnValue("/agents");
  calls.fileSearch.mockReset().mockResolvedValue([]);
  calls.granted.mockReset().mockResolvedValue("off");
  calls.places.mockReset().mockResolvedValue({ home: "/Users/me", drives: [] });
  calls.names.mockReset().mockResolvedValue([]);
  calls.shown.mockReset();
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  act(() => root.render(<WorkspaceSearch onOpen={() => undefined} />));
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
const windowScope = (space = "s1") =>
  JSON.stringify(["alice", crypto.randomUUID(), "window", space]);
function jump(scope: string, tabs: WorkspaceView[] = []) {
  act(() =>
    root.render(
      <WorkspaceSearch
        onOpen={calls.selected}
        jump={{ scope, spaceId: "s1", current: "active", tabs }}
      />,
    ),
  );
}

describe("Workbench Quick Open", () => {
  it("shows scoped workspace names and skips archived or unrelated tabs without sending search terms", async () => {
    const scope = windowScope();
    const id = createLocalWorkspace(scope, { name: "Launch review", status: "todo" });
    const archived = createLocalWorkspace(scope, { name: "Launch archive", status: "todo" });
    updateLocalWorkspace(scope, archived, { archived: true });
    createLocalWorkspace(windowScope(), { name: "Launch outside", status: "todo" });
    jump(scope, [
      tab("archive", "Launch stale", workspacePath("s1", archived)),
      tab("outside", "Launch outside", "/spaces/s12/settings"),
      tab("personal", "Launch personal", "/chats"),
    ]);
    type("w: launch");
    await settle();
    expect(rows()).toEqual(["Launch review"]);
    expect(calls.searched).toEqual([]);
    expect(calls.fileSearch).not.toHaveBeenCalled();
    act(() => document.querySelector<HTMLElement>(".misty-search-item")!.click());
    expect(calls.routes).toEqual([workspacePath("s1", id)]);
  });
  it("rejects a mismatched Space while layout is settling", async () => {
    const scope = windowScope("s2");
    createLocalWorkspace(scope, { name: "Private note", status: "todo" });
    jump(scope, [tab("private", "Private journal", "/spaces/s1/note")]);
    type("w: private");
    await settle();
    expect(rows()).toEqual([]);
    expect(calls.searched).toEqual([]);
  });
  it("switches search filters in place and suppresses underlying number commands", async () => {
    jump(windowScope(), [tab("review", "Budget review", "/spaces/s1/notes")]);
    type("budget");
    act(() => document.querySelector<HTMLElement>("button[aria-label=Workspaces]")!.click());
    expect(input().value).toBe("w:budget");
    expect(document.activeElement).toBe(input());
    act(() => {
      calls.shortcuts.get("workspace.tab_1")?.();
    });
    expect(calls.selected).not.toHaveBeenCalled();
    act(() => document.querySelector<HTMLElement>("button[aria-label=Commands]")!.click());
    expect(input().value).toBe("/budget");
    await settle();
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
    expect(calls.routes).toEqual(["/agents"]);
  });
});

it("opens a relative path, line and column in the focused worktree, keeping the query local", async () => {
  const scope = windowScope();
  const id = createLocalWorkspace(scope, { name: "Fix", status: "todo" });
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
  jump(scope, [tab("active", "Fix", workspacePath("s1", id))]);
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

it.each([
  ["Editor", editorPath, null],
  ["Editor", editorPath, "s1"],
  ["Work", workspacePath, null],
  ["Work", workspacePath, "s1"],
] as const)("finds files from %s with the scope the app gives it", async (_, path, spaceId) => {
  const scope = globalScopeKey("alice", crypto.randomUUID(), "window");
  const id = createLocalWorkspace(scope, { name: "Fix", status: "todo" });
  const other = createLocalWorkspace(scope, { name: "Next", status: "todo" });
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
  const tabs = [tab("active", "Fix", path(spaceId, id))];
  act(() =>
    root.render(
      <WorkspaceSearch
        onOpen={calls.selected}
        jump={{ scope, spaceId, current: "active", tabs }}
      />,
    ),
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
  expect(calls.routes).toEqual([path(spaceId, other)]);
});

it("cannot reuse a file target from a background pane, account or Space", async () => {
  const scope = windowScope();
  const id = createLocalWorkspace(scope, { name: "Fix", status: "todo" });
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
  jump(scope, [tab("active", "Fix", workspacePath("s1", id))]);
  for (const patch of [{ viewId: "other" }, { account: "other" }, { scope: windowScope("s2") }]) {
    act(() => useFileTarget.setState({ source: { ...source, ...patch } }));
    type("~ private");
    await settle();
    expect(rows()).not.toContain("private.txt");
    expect(calls.invoke).not.toHaveBeenCalledWith("project_file_index", expect.anything());
  }
});

describe("the person's own files", () => {
  const file = {
    name: "budget.xlsx",
    path: "/Users/me/Documents/budget.xlsx",
    kind: "file",
    size: 1,
    modifiedMs: 1,
    createdMs: 0,
    hidden: false,
  };

  it("asks for nothing and shows nothing before they let Files in", async () => {
    calls.names.mockResolvedValue([file]);
    type("budget");
    await settle();
    expect(calls.granted).toHaveBeenCalled();
    expect(calls.names).not.toHaveBeenCalled();
    expect(calls.places).not.toHaveBeenCalled();
    expect(rows()).not.toContain("budget.xlsx");
    type("trash");
    await settle();
    expect(rows()).not.toContain("Trash");
  });

  it("finds a file by name and shows it in its folder in Files", async () => {
    calls.granted.mockResolvedValue("on");
    calls.names.mockResolvedValue([file]);
    type("budget");
    await settle();
    expect(rows()).toContain("budget.xlsx");
    act(() => document.querySelector<HTMLElement>(".misty-search-item")!.click());
    expect(calls.shown).toHaveBeenCalledWith({ kind: "disk", path: "/Users/me/Documents" }, [
      file.path,
    ]);
    expect(calls.routes).toEqual(["/files"]);
  });

  it("goes to one of Files' places", async () => {
    calls.granted.mockResolvedValue("system");
    calls.places.mockResolvedValue({
      home: "/Users/me",
      drives: [{ path: "/Volumes/Backup", name: "Backup" }],
    });
    type("~ backup");
    await settle();
    expect(rows()).toEqual(["Backup"]);
    act(() => document.querySelector<HTMLElement>(".misty-search-item")!.click());
    expect(calls.shown).toHaveBeenCalledWith({ kind: "disk", path: "/Volumes/Backup" }, undefined);
  });

  it("keeps out of a search for commands", async () => {
    calls.granted.mockResolvedValue("on");
    type("/ dark");
    await settle();
    expect(calls.granted).not.toHaveBeenCalled();
  });
});
