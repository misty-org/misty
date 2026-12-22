import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  loadRunEntry: vi.fn(),
}));

vi.mock("@/features/agents", () => ({
  loadRunEntry: mocks.loadRunEntry,
}));
vi.mock("@/shared/lib/live_agents_port", () => ({
  liveAgentName: (id: string) => (id === "agent-1" ? "Scout" : ""),
}));

import { agentOfRun } from "./app_agents";

beforeEach(() => {
  mocks.loadRunEntry.mockReset();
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
