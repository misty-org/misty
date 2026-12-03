import { beforeEach, describe, expect, it, vi } from "vitest";

const registered = vi.hoisted(() => ({
  page: null as null | {
    scopeId: string;
    appId: string;
    appName: string;
    beforeCall(runId: string): Promise<void>;
  },
  unregister: vi.fn(),
}));
const agents: Record<string, { id: string; name: string }> = {
  "run-1": { id: "ag-1", name: "Scout" },
  "run-2": { id: "ag-2", name: "Ada" },
};

vi.mock("@/features/agents", async (original) => ({
  ...(await original<object>()),
  appPageScope: (mount: string) => `app-${mount}`,
  registerAppPage: (page: NonNullable<typeof registered.page>) => {
    registered.page = page;
    return registered.unregister;
  },
}));
vi.mock("./app_agents", () => ({
  agentOfRun: async (runId: string) => agents[runId],
  noteAppAgent: vi.fn(),
}));

import { noteAppAgent } from "./app_agents";
import { watchAppPage } from "./app_page_view";
import { useAppControl } from "./app_screen";

function watch() {
  let pointer: (spot: { agent: string; x: number; y: number }) => void = () => {};
  const unpoint = vi.fn();
  const stop = watchAppPage({
    page: {
      mount: "m1",
      onPoint: (listener) => {
        pointer = listener;
        return unpoint;
      },
    },
    instance: "inst",
    appId: "sketch",
    appName: "Sketch",
  });
  return { stop, unpoint, point: (spot: { agent: string; x: number; y: number }) => pointer(spot) };
}

beforeEach(() => {
  useAppControl.setState({ agents: {}, crew: {}, held: {}, fast: {} });
  registered.unregister.mockReset();
  vi.mocked(noteAppAgent).mockClear();
});

describe("watchAppPage", () => {
  it("offers the app's page to agents under its own scope", () => {
    const { stop, unpoint } = watch();
    expect(registered.page).toMatchObject({
      scopeId: "app-m1",
      appId: "sketch",
      appName: "Sketch",
    });
    stop();
    expect(registered.unregister).toHaveBeenCalled();
    expect(unpoint).toHaveBeenCalled();
  });

  it("notes which agent calls and shows its pointer where it points", async () => {
    const { point } = watch();
    point({ agent: "ag-1", x: 0.1, y: 0.2 });
    expect(useAppControl.getState().agents.inst).toBeUndefined();
    await registered.page!.beforeCall("run-1");
    await registered.page!.beforeCall("run-2");
    expect(noteAppAgent).toHaveBeenCalledWith("inst", { id: "ag-1", name: "Scout" });
    point({ agent: "ag-1", x: 0.3, y: 0.4 });
    expect(useAppControl.getState().agents.inst).toMatchObject({
      agentId: "ag-1",
      name: "Scout",
      runId: "run-1",
      x: 0.3,
      y: 0.4,
    });
    point({ agent: "unknown", x: 0.5, y: 0.6 });
    expect(useAppControl.getState().agents.inst).toMatchObject({ agentId: "ag-2", x: 0.5 });
  });

  it("refuses an agent's call while the person holds control", async () => {
    watch();
    useAppControl.setState({ held: { inst: true } });
    await expect(registered.page!.beforeCall("run-1")).rejects.toMatchObject({
      message:
        "The person is using Sketch now and took control back. Wait for them to hand it back, or ask them in the chat.",
    });
    expect(noteAppAgent).not.toHaveBeenCalled();
  });
});
