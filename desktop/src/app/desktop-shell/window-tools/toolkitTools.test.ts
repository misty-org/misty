import { beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  front: "chat" as string | undefined,
  showThread: vi.fn(),
  openFile: vi.fn(),
  browser: { tabs: [] as Record<string, unknown>[], active: null as string | null },
  pages: { chat: null, open: null, onScreen: false } as Record<string, unknown>,
}));
const thread = { id: "chat", title: "Shop", checkoutPath: "/shop" };

vi.mock("@shared/platform/os", () => ({ browserAvailable: () => true }));
vi.mock("@features/agents", async () => ({
  ...(await import("@features/agents/context-panel/sidePanelStore")),
  ...(await import("@features/agents/context-panel/chatToolsHelpers")),
  useAgentBrowser: { getState: () => ({ chats: {}, tabs: {} }) },
}));
vi.mock("@features/browser", () => ({
  useAgentPages: { getState: () => mocks.pages },
  useBrowserTabs: { getState: () => mocks.browser },
}));
vi.mock("@features/build/workspaces/files", () => ({
  useFileTarget: {
    getState: () => ({ source: { id: "chat", scope: "s", root: "/shop", open: mocks.openFile } }),
  },
}));
vi.mock("@features/build/workspaces/workspaceTerminals", () => ({
  readWorkspaceShells: async () => [],
}));
vi.mock("@misty/agent-kit/build/swarms", () => ({ swarmOf: async () => ({ swarm: null }) }));
vi.mock("./terminalTools", () => ({ openTerminal: vi.fn() }));
vi.mock("./askedChat", () => ({
  text: (value: unknown) => (typeof value === "string" ? value.trim() : ""),
  threadOf: async () => thread,
  threadInFront: () => (mocks.front === thread.id ? thread : undefined),
  showThread: mocks.showThread,
}));

import { useSidePanel } from "@features/agents/context-panel/sidePanelStore";
import { useAskedChanges } from "@shared/lib/askedChanges";
import { pathIn, toolkitTools, webpagesInFront } from "./toolkitTools";

const here = { spaceId: undefined, buildScope: "s", runId: "r", cancelled: () => false };
const open = (input: Record<string, unknown>) => toolkitTools["toolkit.open"](input, here);

beforeEach(() => {
  vi.clearAllMocks();
  mocks.front = "chat";
  mocks.browser = { tabs: [], active: null };
  mocks.pages = { chat: null, open: null, onScreen: false };
  useAskedChanges.setState({ byChat: {} });
  useSidePanel.setState({
    tabs: [],
    activeTabId: null,
    panes: [],
    active: null,
    panelOpen: false,
    parked: false,
    activity: false,
  });
});

it("adds a pane without opening a shut toolkit or taking the front", async () => {
  await open({ kind: "tasks" });
  expect(useSidePanel.getState()).toMatchObject({ panes: ["tasks"], parked: true });
  await open({ kind: "changes", show: true });
  await open({ kind: "ports" });
  expect(useSidePanel.getState()).toMatchObject({
    panes: ["tasks", "changes", "ports"],
    active: "changes",
    parked: false,
  });
});

it("shows a file at a line, and the changes of one file or of all", async () => {
  await open({ kind: "files", path: "/shop/src/cart.ts", line: 12 });
  expect(mocks.openFile).toHaveBeenCalledWith({ relative: "src/cart.ts", line: 12, behind: true });
  await open({ kind: "changes", path: "src/cart.ts" });
  expect(useAskedChanges.getState().byChat.chat).toEqual({ path: "src/cart.ts" });
  await open({ kind: "changes" });
  expect(useAskedChanges.getState().byChat.chat).toEqual({ path: null });
  for (const path of ["/etc/hosts", "../other", "~/x", "C:\\x"])
    expect(() => pathIn("/shop", path), path).toThrow(/folder/);
});

it("touches the toolkit of a chat behind only when asked to show it", async () => {
  mocks.front = undefined;
  await expect(open({ kind: "changes" })).rejects.toThrow(/show true/);
  expect(useSidePanel.getState().panes).toEqual([]);
  await open({ kind: "changes", show: true });
  expect(mocks.showThread).toHaveBeenCalledWith(thread, "s");
});

it("tells the browser beside a chat from the Browser page, and keeps private tabs private", async () => {
  mocks.browser = {
    active: "1",
    tabs: [{ id: "1", url: "https://shop.test/a?token=x", title: "Shop" }],
  };
  await open({ kind: "browser", show: true });
  expect(webpagesInFront(thread as never)).toEqual([
    {
      where: "toolkit beside the chat",
      threadId: "chat",
      openedBy: "owner",
      title: "Shop",
      site: "shop.test",
    },
  ]);
  mocks.browser.tabs[0]!.private = true;
  mocks.pages = { chat: null, open: null, onScreen: true };
  const [page] = webpagesInFront(undefined);
  expect(page).toMatchObject({ where: "Browser page", title: null });
  expect(JSON.stringify(page)).not.toContain("shop.test");
});

it("closes only a pane it has", () => {
  expect(() => toolkitTools["toolkit.close"]({ paneId: "files" })).toThrow(/toolkit_list/);
});
