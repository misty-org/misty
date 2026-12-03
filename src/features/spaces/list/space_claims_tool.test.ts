import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useSpacesStore } from "./use_spaces_store";
import { registerSpaceClaimsTool, spaceClaimsTool } from "./space_claims_tool";
import { clearMemberAgents, useMemberAgents } from "./member_agents";

const agents = vi.hoisted(() => {
  class LocalToolRejected extends Error {
    constructor(
      readonly code: string,
      message: string,
    ) {
      super(message);
    }
  }
  return {
    LocalToolRejected,
    loadRunEntry: vi.fn(),
    agentAccountId: vi.fn(() => "me"),
    registerLocalTools: vi.fn(),
    unregisterLocalTools: vi.fn(),
  };
});
vi.mock("@/features/agents", () => agents);

const run = (input: Record<string, unknown> = {}) =>
  spaceClaimsTool({ runId: "run-1", input } as never);

describe("the space.claims tool", () => {
  beforeEach(() => {
    agents.loadRunEntry.mockResolvedValue({ spaceId: "s1" });
    useSpacesStore.setState({
      membersBySpace: {
        s1: [
          { user_id: "u2", name: " Ana " },
          { user_id: "u3", name: "" },
        ] as never,
      },
    });
  });

  afterEach(() => clearMemberAgents());

  it("takes no arguments", async () => {
    await expect(run({ x: 1 })).rejects.toMatchObject({ code: "invalid_input" });
  });

  it("refuses a chat that isn't in a Space", async () => {
    agents.loadRunEntry.mockResolvedValue(null);
    await expect(run()).rejects.toMatchObject({ code: "no_space" });
  });

  it("lists the files other people's working agents are changing", async () => {
    const receive = useMemberAgents.getState().receive;
    receive("s1", "me", [
      { id: "a0", name: "Mine", state: "working", doing: "files", files: ["a.ts"] },
    ]);
    receive("s1", "u2", [
      { id: "a1", name: "Scout", state: "working", doing: "shell", files: ["src/app.ts"] },
      { id: "a2", name: "Idle", state: "resting", doing: "", files: ["x.ts"] },
      { id: "a3", name: "Thinker", state: "working", doing: "thinking" },
    ]);
    receive("s1", "u3", [
      { id: "a4", name: "Asker", state: "needs-you", doing: "", files: ["README.md"] },
    ]);
    expect(await run()).toEqual({
      claims: [
        { agent: "Scout", person: "Ana", doing: "Running a command", files: ["src/app.ts"] },
        {
          agent: "Asker",
          person: "A member",
          doing: "Waiting for its person",
          files: ["README.md"],
        },
      ],
    });
  });

  it("says so when no other agent is working", async () => {
    expect(await run()).toEqual({
      claims: [],
      note: "No other agent is working in this Space right now.",
    });
  });

  it("registers itself and takes itself back", () => {
    const stop = registerSpaceClaimsTool();
    expect(agents.registerLocalTools).toHaveBeenCalledWith({ "space.claims": spaceClaimsTool });
    stop();
    expect(agents.unregisterLocalTools).toHaveBeenCalledWith(["space.claims"]);
  });
});
