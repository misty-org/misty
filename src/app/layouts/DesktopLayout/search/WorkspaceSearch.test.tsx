import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({
  searched: [] as string[],
  routes: [] as string[],
  asked: [] as [string, string][],
  found: [] as [string, string][],
}));

vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "u1" } }) }));
vi.mock("@/features/shortcuts", () => ({
  ShortcutText: () => null,
  useShortcutHandler: () => undefined,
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
vi.mock("@/app/layouts/DesktopLayout/space_navigation", () => ({
  openWorkspaceRoute: (route: string) => calls.routes.push(route),
  openWorkspaceRouteIn: (route: string, place: string) => calls.routes.push(`${place}:${route}`),
}));
vi.mock("@/native/registry", () => ({
  useRegistry: (select: (state: { categories: [] }) => unknown) => select({ categories: [] }),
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
    openFolderFile: vi.fn(),
    readDeviceState: async () => null,
    requestChatFind: (chat: string, words: string) => calls.found.push([chat, words]),
    searchFolderFiles: async () => [],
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
  return {
    appRoute: (space: string, app: string) => `/spaces/${space}/apps/${app}`,
    MessageContextPreview: () => null,
    TaskPreview: () => null,
    useLauncherApps: () => [],
    useRegistryApps: () => [],
    useSpacesStore: (select: (state: typeof spaces) => unknown) => select(spaces),
    kindIcon: { chat: kind, note: kind, image: kind, file: kind },
    searchSpaceText: async (_space: string, words: string) => {
      calls.searched.push(words);
      return [];
    },
    useSpaceGallery: () => ({ items: [], loading: false }),
    useWindowSpace: () => ({ id: "s1" }),
  };
});

import { useSearchDialog } from "./search_store";
import { WorkspaceSearch } from "./WorkspaceSearch";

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
    expect(calls.found).toEqual([["c1", "budget"]]);
    expect(calls.routes).toEqual(["/spaces/s1/chat?conversation=ch1&thread=c1"]);
  });

  it("finds commands", async () => {
    type("/ dark");
    await settle();
    expect(rows()).toEqual(["Toggle theme"]);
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
