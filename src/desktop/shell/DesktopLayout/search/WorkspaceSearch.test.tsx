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
  asked: [] as [string, string][],
  found: [] as [string, string][],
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
}));
vi.mock("@/features/agents", () => {
  const agents = [
    { id: "a1", name: "Codex", engine: "codex", enabled: true, system_managed: false },
  ];
  const channels = {
    ch1: {
      place: { spaceId: "s1", channelId: "ch1", projectId: "p1", agentId: "a1" },
      threads: [{ id: "c1", main: false, updated_at: "2026-11-10T10:00:00Z" }],
      titles: { c1: "Release notes" },
      loaded: true,
    },
  };
  const threads = {
    c1: {
      messages: [
        {
          nonce: "m1",
          row: { id: "r1" },
          text: "We should ship the quarterly budget review on Friday",
        },
      ],
    },
  };
  const store = <T,>(state: T) => {
    const hook = (select: (value: T) => unknown) => select(state);
    hook.getState = () => state;
    return hook;
  };
  return {
    defaultAgentOf: (list: typeof agents) => list.find((agent) => agent.engine),
    defaultEngineAgent: () => undefined,
    folderName: (path: string) => path,
    openAgentsHub: vi.fn(),
    AgentAvatar: () => <span />,
    agentThreadPath: (space: string, channel: string, thread?: string) =>
      `/spaces/${space}/chat?conversation=${channel}${thread ? `&thread=${thread}` : ""}`,
    askAgentInThread: async (agent: string, prompt: string) => {
      calls.asked.push([agent, prompt]);
      return { spaceId: "s1", channelId: "ch1", projectId: "p1", agentId: agent, threadId: "c9" };
    },
    openAgentThread: vi.fn(),
    messageSearchText: (message: { content: string }) => message.content,
    openFolderFile: calls.fileOpen,
    readDeviceState: async () => null,
    requestChatFind: (chat: string, words: string) => calls.found.push([chat, words]),
    searchFolderFiles: calls.fileSearch,
    shortAgo: () => "1d",
    updateDeviceState: async () => ({}),
    usePersonalAgentsStore: store({ agents }),
    useThreadStore: store({ channels, threads }),
  };
});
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
  workspacePath,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import type { WorkspaceView } from "@/features/app-windows";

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

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  Element.prototype.scrollIntoView ??= () => undefined;
  calls.routes.length = 0;
  calls.asked.length = 0;
  calls.found.length = 0;
  calls.searched.length = 0;
  calls.invoke.mockReset();
  calls.selected.mockClear();
  calls.fileOpen.mockReset().mockReturnValue("/agents");
  calls.fileSearch.mockReset().mockResolvedValue([]);
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  act(() => root.render(<WorkspaceSearch onOpen={() => undefined} />));
  act(() => useSearchDialog.getState().setOpen(true));
});

afterEach(() => {
  act(() => useSearchDialog.getState().setOpen(false));
  act(() => root.unmount());
  host.remove();
  useFileTarget.setState({ source: undefined });
  vi.useRealTimers();
});

describe("search", () => {
  it("finds a chat by what was said in it and opens it at the words", async () => {
    type("budget");
    await settle();
    expect(rows()).toContain("Release notes");
    const excerpt = document.querySelector(".misty-search-excerpt mark");
    expect(excerpt?.textContent).toBe("budget");
    const chat = [...document.querySelectorAll<HTMLElement>(".misty-search-item")].find((row) =>
      row.textContent?.includes("Release notes"),
    )!;
    act(() => chat.click());
    expect(calls.found).toEqual([["ch1", "budget"]]);
    expect(calls.routes).toEqual(["/spaces/s1/chat?conversation=ch1&thread=c1"]);
  });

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

  it.each([
    ["workflow definitions", "Open workflows", "?view=workflows"],
    ["needs you", "Open workflows", "?view=workflows"],
    ["schedule runs", "Schedule runs", "?view=runs"],
    ["open schedules", "Open schedules", ""],
  ])("opens %s from command search without starting a run", async (query, label, suffix) => {
    type("/ " + query);
    await settle();
    const row = [...document.querySelectorAll<HTMLElement>(".misty-search-item")].find((item) =>
      item.textContent?.includes(label),
    );
    expect(row).toBeTruthy();
    act(() => row!.click());
    expect(calls.routes).toEqual(["/spaces/s1/automations" + suffix]);
    expect(calls.asked).toHaveLength(0);
  });

  it("opens the current Space's agent threads through the command palette", async () => {
    type("/ agent threads");
    await settle();
    const row = [...document.querySelectorAll<HTMLElement>(".misty-search-item")].find((item) =>
      item.textContent?.includes("Agent threads"),
    );
    expect(row).toBeTruthy();
    act(() => row!.click());
    expect(calls.routes).toEqual(["/spaces/s1/agent-threads"]);
    expect(calls.asked).toHaveLength(0);
  });

  it("asks the usual agent from the results", async () => {
    type("summarize the week");
    await settle();
    const ask = [...document.querySelectorAll<HTMLElement>(".misty-search-item")].find((row) =>
      row.textContent?.includes("Ask Codex: summarize the week"),
    )!;
    await act(async () => ask.click());
    expect(calls.asked).toEqual([["a1", "summarize the week"]]);
    expect(calls.routes).toEqual(["/spaces/s1/chat?conversation=ch1&thread=c9"]);
  });

  it("opens the highlighted result in a new tab with ⌘↵", async () => {
    type("budget");
    await settle();
    await act(async () => {
      input().dispatchEvent(
        new KeyboardEvent("keydown", { key: "Enter", metaKey: true, bubbles: true }),
      );
    });
    expect(calls.routes).toEqual(["tab:/spaces/s1/chat?conversation=ch1&thread=c1"]);
  });

  it("lists what can be done with a result on Tab", async () => {
    type("budget");
    await settle();
    await act(async () => {
      input().dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", bubbles: true }));
    });
    const labels = [...document.querySelectorAll<HTMLElement>("[cmdk-item]")].map(
      (row) => row.textContent ?? "",
    );
    expect(labels.some((label) => label.startsWith("Open in new tab"))).toBe(true);
    expect(labels.some((label) => label.startsWith("Ask Codex about it"))).toBe(true);
  });

  it("opens a result on the side picked with ⌥↵ and an arrow", async () => {
    type("budget");
    await settle();
    const press = (init: KeyboardEventInit) =>
      act(async () => {
        input().dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, ...init }));
      });
    await press({ key: "Enter", altKey: true });
    await press({ key: "ArrowDown" });
    expect(calls.routes).toEqual(["down:/spaces/s1/chat?conversation=ch1&thread=c1"]);
  });

  it("never sends what is asked of an agent to the server", async () => {
    type("@Codex draft the launch email");
    await settle();
    expect(rows()[0]).toBe("Ask Codex: draft the launch email");
    expect(calls.searched).toEqual([]);
    type("launch email");
    await settle();
    expect(calls.searched).toEqual(["launch email"]);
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
      tab("personal", "Launch personal", "/home"),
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
  it("switches to the exact last tab using its number without opening a duplicate", async () => {
    const newest = tab("newest", "Second tab", "/spaces/s1/notes", 4);
    jump(windowScope(), [
      tab("old", "First tab", newest.route),
      newest,
      tab("active", "Current tab", "/spaces/s1/inbox", 20),
    ]);
    await settle();
    expect(rows()).toContain("Second tab");
    expect(rows()).not.toContain("Current tab");
    act(() => {
      calls.shortcuts.get("workspace.tab_1")?.();
    });
    expect(calls.selected).toHaveBeenCalledWith(newest);
    expect(calls.routes).toEqual([]);
    expect(calls.shortcuts.size).toBe(0);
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
