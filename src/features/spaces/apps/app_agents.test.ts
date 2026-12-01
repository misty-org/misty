import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  loadRunEntry: vi.fn(),
  agents: [] as { id: string; name: string }[],
}));

vi.mock("@/features/agents", () => ({
  loadRunEntry: mocks.loadRunEntry,
  usePersonalAgentsStore: { getState: () => ({ agents: mocks.agents }) },
}));

import { agentOfRun, appAgents, forgetAppAgents, noteAppAgent, onAppAgents } from "./app_agents";

beforeEach(() => {
  mocks.loadRunEntry.mockReset();
  mocks.agents = [{ id: "agent-1", name: "Scout" }];
});

describe("agentOfRun", () => {
  it("names the agent a run belongs to", async () => {
    mocks.loadRunEntry.mockResolvedValue({ agentId: "agent-1" });
    await expect(agentOfRun("run-1")).resolves.toEqual({ id: "agent-1", name: "Scout" });
  });

  it("falls back to the run itself and a plain name", async () => {
    mocks.loadRunEntry.mockRejectedValue(new Error("no entry"));
    await expect(agentOfRun("run-9")).resolves.toEqual({ id: "run-9", name: "Agent" });
  });
});

describe("agents in an app instance", () => {
  it("keeps each agent once and tells listeners when the list changes", () => {
    const listener = vi.fn();
    const stop = onAppAgents("inst", listener);
    noteAppAgent("inst", { id: "a", name: "Ada" });
    noteAppAgent("inst", { id: "a", name: "Ada" });
    noteAppAgent("inst", { id: "a", name: "Ada L" });
    noteAppAgent("inst", { id: "b", name: "Bo" });
    expect(appAgents("inst")).toEqual([
      { id: "a", name: "Ada L" },
      { id: "b", name: "Bo" },
    ]);
    expect(listener).toHaveBeenCalledTimes(3);
    forgetAppAgents("inst");
    forgetAppAgents("inst");
    expect(appAgents("inst")).toEqual([]);
    expect(listener).toHaveBeenCalledTimes(4);
    stop();
    noteAppAgent("inst", { id: "c", name: "Cy" });
    expect(listener).toHaveBeenCalledTimes(4);
    forgetAppAgents("inst");
  });
});
