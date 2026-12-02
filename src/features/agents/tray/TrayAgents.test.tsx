import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { GlobalAiConversation } from "@/features/agents/conversations/state/conversation_types";

const mocks = vi.hoisted(() => ({
  native: true,
  invoke: vi.fn(async () => undefined),
  statuses: {} as Record<string, string>,
  activity: vi.fn(),
  cancel: vi.fn(),
  notify: vi.fn(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
      mocks.listeners.set(name, handler);
      return () => mocks.listeners.delete(name);
    },
  }),
}));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => mocks.native }));
vi.mock("@/features/agents/page/use_chat_statuses", () => ({
  useChatStatuses: () => mocks.statuses,
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", async () => {
  const { create } = await import("zustand");
  return { useMistyStore: create(() => ({ conversations: [] as unknown[] })) };
});
vi.mock("@/features/agents/personal/personal_agents_store", async () => {
  const { create } = await import("zustand");
  return {
    usePersonalAgentsStore: create(() => ({
      agents: [
        { id: "misty", name: "Misty", system_managed: true },
        { id: "scout", name: "Scout" },
      ],
    })),
  };
});
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: { activity: mocks.activity, cancelInvocation: mocks.cancel },
}));
vi.mock("@misty/ui", () => ({ notify: mocks.notify }));

const { useMistyStore } = await import("@/features/agents/conversations/state/use_misty_store");
const { TrayAgentsSync } = await import("./tray_agents");

const chat = (id: string, updatedAt: string, agentId = "scout"): GlobalAiConversation => ({
  id,
  title: `Chat ${id}`,
  agentId,
  createdAt: updatedAt,
  updatedAt,
  messages: [],
  remote: false,
});

beforeEach(() => {
  mocks.native = true;
  mocks.invoke.mockClear();
  mocks.notify.mockClear();
  mocks.listeners.clear();
  mocks.statuses = {};
  mocks.activity.mockReset();
  mocks.cancel.mockReset().mockResolvedValue(undefined);
  useMistyStore.setState({ conversations: [] });
});
afterEach(cleanup);

describe("tray agents", () => {
  it("tells the tray the chats that work or wait, newest first, at most six", () => {
    const chats = Array.from({ length: 8 }, (_, index) =>
      chat(`c${index}`, `2026-11-30T10:0${index}:00Z`),
    );
    useMistyStore.setState({
      conversations: [
        ...chats,
        chat("idle", "2026-11-30T11:00:00Z"),
        chat("own", "2026-11-30T09:00:00Z", ""),
        chat("gone", "2026-11-30T12:00:00Z", "ghost"),
      ],
    });
    mocks.statuses = Object.fromEntries([
      ...chats.map((one) => [one.id, "working"]),
      ["own", "needs-you"],
      ["gone", "working"],
    ]);
    mocks.statuses.c7 = "needs-you";
    render(<TrayAgentsSync onOpenChat={vi.fn()} onNewChat={vi.fn()} />);
    const [, args] = mocks.invoke.mock.calls.at(-1)! as unknown as [
      string,
      { chats: Array<{ id: string; status: string; agentName: string }> },
    ];
    expect(args.chats.map((one) => one.id)).toEqual(["c7", "c6", "c5", "c4", "c3", "c2"]);
    expect(args.chats[0]).toMatchObject({ status: "needs-you", agentName: "Scout" });
  });

  it("names the default agent for a chat with no agent of its own", () => {
    useMistyStore.setState({ conversations: [chat("own", "2026-11-30T09:00:00Z", "")] });
    mocks.statuses = { own: "working" };
    render(<TrayAgentsSync onOpenChat={vi.fn()} onNewChat={vi.fn()} />);
    expect(mocks.invoke).toHaveBeenCalledWith("tray_agents", {
      chats: [
        { id: "own", agentId: "misty", title: "Chat own", agentName: "Misty", status: "working" },
      ],
    });
  });

  it("opens a chat and starts a new one from the tray", async () => {
    const open = vi.fn();
    const make = vi.fn();
    render(<TrayAgentsSync onOpenChat={open} onNewChat={make} />);
    await act(async () => undefined);
    mocks.listeners.get("misty://tray-open-chat")!({ payload: { id: "c1", agentId: "scout" } });
    mocks.listeners.get("misty://tray-new-chat")!({ payload: null });
    expect(open).toHaveBeenCalledWith("scout", "c1");
    expect(make).toHaveBeenCalled();
  });

  it("stops every live top-level run from the tray and says how many", async () => {
    mocks.activity.mockResolvedValue({
      entries: [
        { id: "i1", run_id: "r1", state: "running" },
        { id: "i2", run_id: "", state: "awaiting_approval" },
        { id: "i3", run_id: "r3", state: "running", parent_run_id: "r1" },
        { id: "i4", run_id: "r4", state: "completed" },
      ],
    });
    render(<TrayAgentsSync onOpenChat={vi.fn()} onNewChat={vi.fn()} />);
    await act(async () => undefined);
    await act(async () => mocks.listeners.get("misty://tray-stop-agents")!({ payload: null }));
    await vi.waitFor(() =>
      expect(mocks.notify).toHaveBeenCalledWith({ message: "Stopped 2 agents" }),
    );
    expect(mocks.cancel.mock.calls.map(([id]) => id)).toEqual(["r1", "i2"]);
  });

  it("says when some agents couldn't be stopped, or the list couldn't be read", async () => {
    mocks.activity.mockResolvedValue({ entries: [{ id: "i1", run_id: "r1", state: "queued" }] });
    mocks.cancel.mockRejectedValue(new Error("gone"));
    render(<TrayAgentsSync onOpenChat={vi.fn()} onNewChat={vi.fn()} />);
    await act(async () => undefined);
    await act(async () => mocks.listeners.get("misty://tray-stop-agents")!({ payload: null }));
    await vi.waitFor(() =>
      expect(mocks.notify).toHaveBeenCalledWith({
        message: "Some agents couldn't be stopped.",
        tone: "error",
      }),
    );
    mocks.activity.mockRejectedValue(new Error("offline"));
    await act(async () => mocks.listeners.get("misty://tray-stop-agents")!({ payload: null }));
    await vi.waitFor(() =>
      expect(mocks.notify).toHaveBeenCalledWith({
        message: "Couldn't stop the agents. Try again.",
        tone: "error",
      }),
    );
  });

  it("stops one agent and says so in the singular", async () => {
    mocks.activity.mockResolvedValue({
      entries: [{ id: "i1", run_id: "r1", state: "awaiting_intervention" }],
    });
    render(<TrayAgentsSync onOpenChat={vi.fn()} onNewChat={vi.fn()} />);
    await act(async () => undefined);
    await act(async () => mocks.listeners.get("misty://tray-stop-agents")!({ payload: null }));
    await vi.waitFor(() =>
      expect(mocks.notify).toHaveBeenCalledWith({ message: "Stopped 1 agent" }),
    );
  });

  it("does nothing outside the desktop app", () => {
    mocks.native = false;
    render(<TrayAgentsSync onOpenChat={vi.fn()} onNewChat={vi.fn()} />);
    expect(mocks.invoke).not.toHaveBeenCalled();
    expect(mocks.listeners.size).toBe(0);
  });
});
