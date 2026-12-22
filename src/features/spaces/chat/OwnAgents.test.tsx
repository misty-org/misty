import { act, cleanup, renderHook } from "@testing-library/react";
import { usePersonalAgentsStore } from "@/features/agents";
import { useBotsStore } from "@/features/sessions/bots_store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useMentionableAgents } from "./own_agents";

vi.mock("@/features/agents", async () => {
  const { create: createStore } = await import("zustand");
  const usePersonalAgentsStore = createStore(() => ({
    accountId: "acct",
    agents: [] as {
      id: string;
      name: string;
      enabled: boolean;
      system_managed?: boolean;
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
  useBotsStore.setState({
    account: "acct",
    hydrated: true,
    botsById: {
      "bot-1": {
        botId: "bot-1",
        account: "acct",
        name: "BuildBot",
        avatar: null,
        deviceId: "dev-1",
        deviceName: "mac-mini",
        locationOverride: null,
        provider: "claude",
        model: "",
        instructions: "",
        sessionId: "sess-1",
        archived: false,
        createdAt: 1,
        updatedAt: 10,
      },
    },
  });
});

afterEach(cleanup);

describe("agents to mention", () => {
  it("lists the caller's Work agents (including Misty across spaces) and Bots from useBotsStore", () => {
    const { result } = renderHook(() => useMentionableAgents("me", "s"));
    expect(load).toHaveBeenCalledWith("acct");
    act(() => {
      agentsStore.setState({
        agents: [
          { id: "misty", name: "Misty", enabled: true, system_managed: true, space_id: "" },
          { id: "a1", name: "Scout", enabled: true, space_id: "s", owner_user_id: "me" },
          { id: "a2", name: "Off", enabled: false, space_id: "s", owner_user_id: "me" },
          { id: "a3", name: "Elsewhere", enabled: true, space_id: "t", owner_user_id: "me" },
          { id: "a4", name: "Bo's", enabled: true, space_id: "s", owner_user_id: "bo" },
        ],
      });
    });
    expect(result.current).toEqual([
      { agent_id: "misty", agent_name: "Misty", owner_user_id: "me", kind: "agent" },
      { agent_id: "a1", agent_name: "Scout", owner_user_id: "me", kind: "agent" },
      { agent_id: "a3", agent_name: "Elsewhere", owner_user_id: "me", kind: "agent" },
      {
        agent_id: "bot-1",
        agent_name: "BuildBot",
        owner_user_id: "me",
        kind: "bot",
        detail: "Bot · mac-mini",
      },
    ]);
  });

  it("offers nobody while signed out", () => {
    expect(renderHook(() => useMentionableAgents(undefined, "s")).result.current).toEqual([]);
  });
});
