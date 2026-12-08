import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  tauri: true,
  account: "acct" as string | undefined,
  notified: [] as Record<string, unknown>[],
  navigated: [] as string[],
  openListener: undefined as ((event: { payload: { route?: string } }) => void) | undefined,
  unlistened: 0,
  runListener: undefined as ((runId: string, event: unknown) => void) | undefined,
  runStopped: 0,
  pending: [] as Record<string, unknown>[],
  noted: [] as unknown[][],
  activity: 0,
  dnd: false,
  setting: true as boolean | undefined,
  chats: [] as { id: string; title?: string }[],
  stored: undefined as string | undefined | Error,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (_command: string, args: Record<string, unknown>) => {
    host.notified.push(args);
  }),
}));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    listen: async (_event: string, listener: (event: { payload: { route?: string } }) => void) => {
      host.openListener = listener;
      return () => {
        host.unlistened++;
      };
    },
  }),
}));
vi.mock("react-router-dom", () => ({
  useNavigate: () => (route: string) => host.navigated.push(route),
}));
vi.mock("@/features/settings", () => ({
  useDevicePreferences: {
    getState: () => ({ state: host.setting === undefined ? undefined : {} }),
  },
  resolveSetting: () => ({ value: host.setting }),
}));
vi.mock("@/shared/lib/do_not_disturb", () => ({
  useDoNotDisturb: { getState: () => ({ value: host.dnd }) },
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => host.tauri }));
vi.mock("@/features/agents/agents_runtime", () => ({
  runtimeAiAPI: {
    activity: vi.fn(async () => {
      host.activity++;
      return { entries: [] };
    }),
  },
}));
vi.mock("@/features/agents/conversations/state/local_chats", () => ({
  localDocuments: {
    get: vi.fn(async () => {
      if (host.stored instanceof Error) throw host.stored;
      return host.stored;
    }),
  },
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: { getState: () => ({ conversations: host.chats }) },
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  useAgentAccountId: () => host.account,
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: {
    getState: () => ({
      agents: [
        { id: "ada", name: "Ada" },
        { id: "misty", name: "Misty", system_managed: true },
      ],
    }),
  },
}));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  watchAllRunEvents: (listener: (runId: string, event: unknown) => void) => {
    host.runListener = listener;
    return () => {
      host.runStopped++;
    };
  },
}));
vi.mock("./run_notices", () => ({
  RunNoticeTracker: class {
    update() {
      const notices = host.pending;
      host.pending = [];
      return notices;
    }
    noteEvent(...args: unknown[]) {
      host.noted.push(args);
    }
  },
  noticeTitle: (agent: string, kind: string) => `${agent || "Agent"} ${kind}`,
}));
vi.mock("@/features/agents/threads/open_agent_thread", () => ({
  resolveAgentThreadRoute: async (agent: string, thread: string) =>
    `/spaces/s1/chat?conversation=${agent}&thread=${thread}`,
}));

import { RunNotifier } from "./RunNotifier";

beforeEach(() => {
  host.tauri = true;
  host.account = "acct";
  host.notified = [];
  host.navigated = [];
  host.openListener = undefined;
  host.unlistened = 0;
  host.runListener = undefined;
  host.runStopped = 0;
  host.pending = [];
  host.noted = [];
  host.activity = 0;
  host.dnd = false;
  host.setting = true;
  host.chats = [];
  host.stored = undefined;
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("RunNotifier", () => {
  it("tells the person when an agent's run finishes, naming the agent and the chat", async () => {
    host.chats = [{ id: "c1", title: " Launch prep " }];
    host.pending = [{ runId: "r1", kind: "done", agentId: "ada", conversationId: "c1" }];
    render(<RunNotifier />);
    await vi.waitFor(() => expect(host.notified).toHaveLength(1));
    expect(host.notified[0]).toEqual({
      runId: "r1",
      kind: "done",
      title: "Ada done",
      body: "Launch prep",
      route: "/spaces/s1/chat?conversation=ada&thread=c1",
    });
  });

  it("reads a chat's title from the saved chat, and names Misty's own runs", async () => {
    host.stored = JSON.stringify({ title: " Saved title " });
    host.pending = [{ runId: "r1", kind: "failed", agentId: "", conversationId: "c9" }];
    render(<RunNotifier />);
    await vi.waitFor(() => expect(host.notified).toHaveLength(1));
    expect(host.notified[0]).toMatchObject({ title: "Misty failed", body: "Saved title" });
  });

  it("sends an empty body when the chat can't be read", async () => {
    host.stored = new Error("db");
    host.pending = [{ runId: "r1", kind: "done", agentId: "ghost", conversationId: "c9" }];
    render(<RunNotifier />);
    await vi.waitFor(() => expect(host.notified).toHaveLength(1));
    expect(host.notified[0]).toMatchObject({ title: "Agent done", body: "" });
  });

  it("stays quiet with notices off or do not disturb on", async () => {
    host.setting = false;
    host.pending = [{ runId: "r1", kind: "done", agentId: "ada", conversationId: "c1" }];
    const view = render(<RunNotifier />);
    await vi.waitFor(() => expect(host.activity).toBe(1));
    view.unmount();
    host.setting = undefined;
    host.dnd = true;
    host.pending = [{ runId: "r1", kind: "done", agentId: "ada", conversationId: "c1" }];
    render(<RunNotifier />);
    await vi.waitFor(() => expect(host.activity).toBe(2));
    await Promise.resolve();
    expect(host.notified).toEqual([]);
  });

  it("checks again shortly after run events, once per burst", async () => {
    vi.useFakeTimers();
    const view = render(<RunNotifier />);
    await act(async () => undefined);
    expect(host.activity).toBe(1);
    host.runListener!("r1", { type: "a" });
    host.runListener!("r1", { type: "b" });
    expect(host.noted).toHaveLength(2);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(500);
    });
    expect(host.activity).toBe(2);
    view.unmount();
    expect(host.runStopped).toBe(1);
  });

  it("opens only Misty's own pages from a notice", async () => {
    const view = render(<RunNotifier />);
    await vi.waitFor(() => expect(host.openListener).toBeDefined());
    host.openListener!({ payload: { route: "/agents?agent=ada" } });
    host.openListener!({ payload: { route: "/spaces/s1/chat" } });
    host.openListener!({ payload: { route: "https://evil.test" } });
    host.openListener!({ payload: {} });
    expect(host.navigated).toEqual(["/spaces/s1/chat"]);
    view.unmount();
    await vi.waitFor(() => expect(host.unlistened).toBe(1));
  });

  it("does nothing outside the app or while signed out", async () => {
    host.account = undefined;
    const view = render(<RunNotifier />);
    await Promise.resolve();
    expect(host.activity).toBe(0);
    view.unmount();
    host.tauri = false;
    host.account = "acct";
    render(<RunNotifier />);
    await Promise.resolve();
    expect(host.activity).toBe(0);
    expect(host.openListener).toBeDefined();
  });
});
