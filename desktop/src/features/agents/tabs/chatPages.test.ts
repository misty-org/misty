import { afterEach, beforeEach, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({
  list: [] as Array<{ command: string; args: any }>,
  heard: new Map<string, (event: { payload: any }) => void>(),
  run: undefined as undefined | ((runId: string, event: { type: string }) => void),
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string, args: any) => {
    calls.list.push({ command, args });
    if (command === "system_memory_pressure") return "normal";
    if (command === "browser_webview_sleep") return { closed: true };
    return undefined;
  }),
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    label: "main",
    listen: async (name: string, heard: (event: { payload: any }) => void) => {
      calls.heard.set(name, heard);
      return () => calls.heard.delete(name);
    },
  }),
}));
vi.mock("@shared/platform/tauri", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  hasTauriInternals: () => true,
}));
vi.mock("@features/agents/runs/local-run/localRunEvents", () => ({
  watchAllRunEvents: (watcher: typeof calls.run) => {
    calls.run = watcher;
    return () => (calls.run = undefined);
  },
}));
vi.mock("@features/agents/agent-browser/agentPageEvents", () => ({
  followAgentPages: () => undefined,
}));

import {
  resetAgentBrowser,
  useAgentBrowser,
} from "@features/agents/agent-browser/agentBrowserStore";
import { useAgentBrowserPip } from "@features/agents/agent-browser/agentBrowserPipStore";
import { useSidePanel } from "@features/agents/context-panel/sidePanelStore";
import { useAgentPages } from "@features/browser";
import { useSessionRegistry, type AgentSession } from "@features/agents/sessions";
import { agentTab, closeAgentTab, resetAgentTabs, sleepAgentTab, wakeAgentTab } from "./agentTabs";
import { followChatPages, type ChatPageChange } from "./chatPages";

const commands = (name: string) => calls.list.filter((call) => call.command === name);
const tell = (payload: ChatPageChange) => calls.heard.get("misty://agent-chat-page")!({ payload });
const opened = (tabId: string, more: Partial<ChatPageChange> = {}) =>
  tell({
    change: "opened",
    tabId,
    viewId: "agent-1",
    conversationId: "chat-1",
    runId: "run-1",
    url: "https://example.com/",
    ...more,
  } as ChatPageChange);
const views = () => useAgentBrowser.getState().chats["chat-1"]?.views ?? [];
const session = (archived: boolean) =>
  ({ sessionId: "chat-1", archived }) as unknown as AgentSession;

let stop: () => void;
afterEach(async () => {
  stop();
  await vi.waitFor(() => expect(calls.heard.size).toBe(0));
});
beforeEach(() => {
  resetAgentTabs();
  resetAgentBrowser();
  useSessionRegistry.setState({ sessionsById: {} });
  useAgentBrowserPip.setState({ shown: {}, closed: {}, pinned: null, popped: null });
  useAgentPages.setState({ chat: null, open: null, onScreen: false });
  useSidePanel.setState({ tabs: [], activeTabId: null, panes: [], active: null, panelOpen: false });
  calls.list.length = 0;
  stop = followChatPages();
});

it("shows a page an agent opens beside its chat, until the run is over", () => {
  opened("chat-page-1");
  opened("chat-page-2", { viewId: "agent-2" });
  expect(views()).toMatchObject([
    { tabs: ["chat-page-1", "chat-page-2"], shownScope: "chat-page-2", status: "working" },
  ]);
  tell({ change: "acting", tabId: "chat-page-1", runId: "run-1", busy: true });
  expect(agentTab("chat-page-1")?.busy).toBe(1);
  expect(views()[0]!.shownScope).toBe("chat-page-1");
  tell({ change: "acting", tabId: "chat-page-1", runId: "run-1", busy: false });
  calls.run!("another", { type: "invocation.completed" });
  expect(views()[0]!.status).toBe("working");
  calls.run!("run-1", { type: "invocation.completed" });
  expect(views()[0]!.status).toBe("done");
  // The pages stay for the chat's next message.
  expect(views()[0]!.tabs).toHaveLength(2);
  opened("chat-page-3", { viewId: "agent-3", runId: "run-2" });
  expect(views()).toHaveLength(1);
  expect(views()[0]!.tabs).toHaveLength(3);
});

const show = (place: string) =>
  calls.heard.get("misty://agent-page-show")!({
    payload: {
      tabId: "chat-page-1",
      viewId: "agent-1",
      conversationId: "chat-1",
      runId: "run-1",
      url: "https://example.com/",
      place,
    },
  });
const chat = () => useAgentBrowser.getState().chats["chat-1"]!;

it("opens a page behind what the person looks at", () => {
  useAgentBrowserPip.getState().chatShown("chat-1");
  opened("chat-page-1");
  expect(chat().expanded).toBe(false);
  expect(useSidePanel.getState().panes).toEqual([]);
  expect(useAgentPages.getState().chat).toBeNull();
});

it("shows a page where the agent is told to, and moves only the window with its chat", () => {
  opened("chat-page-1");
  opened("chat-page-2", { viewId: "agent-2" });
  show("chat");
  expect(chat()).toMatchObject({ expanded: true, views: [{ shownScope: "chat-page-1" }] });
  expect(useSidePanel.getState().panes).toEqual([]);
  useAgentBrowserPip.getState().chatShown("chat-1");
  show("chat");
  expect(useSidePanel.getState().active).toBe("browser");
  show("browser");
  expect(useAgentPages.getState().chat).toBe("chat-1");
  show("float");
  expect(useAgentBrowserPip.getState().pinned).toEqual({
    conversationId: "chat-1",
    scope: "chat-page-1",
  });
});

it("wakes a page as the chat's own, never with the person's sign-ins", async () => {
  opened("chat-page-1");
  await sleepAgentTab("chat-page-1", true);
  expect(agentTab("chat-page-1")?.viewId).toBe("");
  // The person looks at it.
  expect(await wakeAgentTab("chat-page-1")).toBe(true);
  const [made] = commands("browser_webview_create");
  expect(made!.args.request).toMatchObject({ scopeId: "chat-page-1", url: "https://example.com/" });
  expect(made!.args.request.personStore).toBeUndefined();
  // The agent woke it: it is the same tab, not a second one.
  await sleepAgentTab("chat-page-1", true);
  opened("chat-page-1", { viewId: "agent-9", runId: "run-2" });
  expect(views()[0]!.tabs).toEqual(["chat-page-1"]);
  expect(agentTab("chat-page-1")).toMatchObject({ viewId: "agent-9", runId: "run-2" });
});

it("ends a page the person closes, also one that sleeps", async () => {
  opened("chat-page-1");
  opened("chat-page-2", { viewId: "agent-2" });
  await sleepAgentTab("chat-page-2", true);
  await closeAgentTab("chat-page-1");
  await closeAgentTab("chat-page-2");
  expect(commands("browser_webview_close").map((call) => call.args.request.id)).toEqual([
    "agent-1",
    "chat-page-2",
  ]);
  expect(views()[0]!.tabs).toEqual([]);
  expect(agentTab("chat-page-1")).toBeUndefined();
});

it("takes away a page the agent closed", () => {
  opened("chat-page-1");
  tell({ change: "closed", tabId: "chat-page-1" });
  expect(views()[0]!.tabs).toEqual([]);
  expect(commands("browser_webview_close")).toHaveLength(0);
});

it("closes a chat's pages when the chat is archived or deleted", async () => {
  useSessionRegistry.setState({ sessionsById: { "chat-1": session(false) } });
  opened("chat-page-1");
  useSessionRegistry.setState({ sessionsById: { "chat-1": { ...session(false) } } });
  expect(commands("browser_webview_close")).toHaveLength(0);
  useSessionRegistry.setState({ sessionsById: { "chat-1": session(true) } });
  await vi.waitFor(() => expect(views()[0]!.tabs).toEqual([]));
  expect(commands("browser_webview_close")).toHaveLength(1);
});
