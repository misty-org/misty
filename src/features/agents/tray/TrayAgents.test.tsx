import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  native: true,
  invoke: vi.fn(async () => undefined),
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
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

const { TrayAgentsSync } = await import("./tray_agents");

beforeEach(() => {
  mocks.native = true;
  mocks.invoke.mockClear();
  mocks.notify.mockClear();
  mocks.listeners.clear();
  mocks.activity.mockReset();
  mocks.cancel.mockReset().mockResolvedValue(undefined);
});
afterEach(cleanup);

describe("tray agents", () => {
  it("opens a chat from the tray", async () => {
    const open = vi.fn();
    render(<TrayAgentsSync onOpenChat={open} />);
    await act(async () => undefined);
    mocks.listeners.get("misty://tray-open-chat")!({ payload: { id: "c1", agentId: "scout" } });
    expect(open).toHaveBeenCalledWith("scout", "c1");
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
    render(<TrayAgentsSync onOpenChat={vi.fn()} />);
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
    render(<TrayAgentsSync onOpenChat={vi.fn()} />);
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
    render(<TrayAgentsSync onOpenChat={vi.fn()} />);
    await act(async () => undefined);
    await act(async () => mocks.listeners.get("misty://tray-stop-agents")!({ payload: null }));
    await vi.waitFor(() =>
      expect(mocks.notify).toHaveBeenCalledWith({ message: "Stopped 1 agent" }),
    );
  });

  it("does nothing outside the desktop app", () => {
    mocks.native = false;
    render(<TrayAgentsSync onOpenChat={vi.fn()} />);
    expect(mocks.invoke).not.toHaveBeenCalled();
    expect(mocks.listeners.size).toBe(0);
  });
});
