import { beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceAgent } from "@/features/agents";

const list = vi.hoisted(() => vi.fn());

vi.mock("@/features/agents", async () => ({
  fromSpace: (await import("@/features/agents/personal/agent_definition")).fromSpace,
  spaceAgentsAPI: { list },
  spaceAgentsChangedEvent: "misty:space-agents-changed",
}));

const { useMobileSpaceAgents } = await import("./space_agents");

function listed(agentId: string, revision: number, engine: string): SpaceAgent {
  return {
    space_id: "s1",
    agent_id: agentId,
    agent_name: `Agent ${agentId}`,
    owner_user_id: "u2",
    engine_id: engine,
    revision,
    role: "",
    description: "",
    instructions: "",
    icon: "",
    avatar: {},
    origin: "",
    skills: [],
    plugins: [],
    mcp_servers: [],
    connectors: [],
    project_id: "",
    can_edit: false,
    added_at: "2026-12-01T00:00:00Z",
    updated_at: "2026-12-01T00:00:00Z",
  } as unknown as SpaceAgent;
}

describe("the Space's agents on the phone", () => {
  beforeEach(() => {
    list.mockReset();
    useMobileSpaceAgents.getState().reset();
  });

  it("reads every agent the Space shows, another member's public one included", async () => {
    list.mockResolvedValue({
      agents: [listed("a1", 0, "codex"), listed("a1", 3, "claude"), listed("a2", 1, "grok")],
    });
    await useMobileSpaceAgents.getState().load("s1");
    expect(list).toHaveBeenCalledWith("s1");
    const shown = useMobileSpaceAgents.getState().bySpace.s1;
    expect(shown && "agents" in shown ? shown.agents.map((a) => [a.id, a.engine]) : shown).toEqual([
      ["a1", "claude"],
      ["a2", "grok"],
    ]);
  });

  it("says when the agents couldn't load rather than waiting", async () => {
    list.mockRejectedValue(new Error("offline"));
    await useMobileSpaceAgents.getState().load("s1");
    expect(useMobileSpaceAgents.getState().bySpace.s1).toEqual({ error: "offline" });
  });

  it("drops what an earlier account loaded", async () => {
    let answer: (value: { agents: SpaceAgent[] }) => void = () => undefined;
    list.mockReturnValue(new Promise((resolve) => (answer = resolve)));
    const loading = useMobileSpaceAgents.getState().load("s1");
    useMobileSpaceAgents.getState().reset();
    answer({ agents: [listed("a1", 1, "claude")] });
    await loading;
    expect(useMobileSpaceAgents.getState().bySpace).toEqual({});
  });
});
