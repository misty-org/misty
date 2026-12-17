import { act, cleanup, renderHook } from "@testing-library/react";
import { usePersonalAgentsStore } from "@/features/agents";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useMentionableAgents } from "./own_agents";

vi.mock("@/features/agents", async () => {
  const { create: createStore } = await import("zustand");
  const usePersonalAgentsStore = createStore(() => ({
    accountId:"acct",
    agents: [] as {
      id: string;
      name: string;
      enabled: boolean;
      space_id: string;
      owner_user_id?: string;
    }[],
    load: vi.fn(async () => undefined),
  }));
  return { useAgentAccountId: () => "acct", usePersonalAgentsStore };
});

const agentsStore = usePersonalAgentsStore as unknown as {
  setState: (state: object) => void;
  getState: () => { load: ReturnType<typeof vi.fn> };
};
const load = agentsStore.getState().load;

beforeEach(() => {
  load.mockClear();
  agentsStore.setState({ agents: [] });
});

afterEach(cleanup);

describe("agents to mention", () => {
  it("lists every enabled agent in this Space, whoever made it", () => {
    const { result } = renderHook(() => useMentionableAgents("me", "s"));
    expect(load).toHaveBeenCalledWith("acct");
    act(() => {
      agentsStore.setState({
        agents: [
          { id: "a1", name: "Scout", enabled: true, space_id: "s", owner_user_id: "me" },
          { id: "a2", name: "Off", enabled: false, space_id: "s", owner_user_id: "me" },
          { id: "a3", name: "Elsewhere", enabled: true, space_id: "t", owner_user_id: "me" },
          { id: "a4", name: "Bo's", enabled: true, space_id: "s", owner_user_id: "bo" },
        ],
      });
    });
    expect(result.current).toEqual([
      { agent_id: "a1", agent_name: "Scout", owner_user_id: "me" },
      { agent_id: "a4", agent_name: "Bo's", owner_user_id: "bo" },
    ]);
  });

  it("offers nobody while signed out", () => {
    expect(renderHook(() => useMentionableAgents(undefined, "s")).result.current).toEqual([]);
  });
});
