import type * as SpacesAPIModule from "@/features/spaces/api/api";
import { act, cleanup, renderHook } from "@testing-library/react";
import { usePersonalAgentsStore } from "@/features/agents";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useBringMentionedAgents, useOwnMentionableAgents } from "./own_agents";

vi.mock("@/features/agents", async () => {
  const { create: createStore } = await import("zustand");
  const usePersonalAgentsStore = createStore(() => ({
    agents: [] as { id: string; name: string; enabled: boolean; space_id: string }[],
    load: vi.fn(async () => undefined),
  }));
  return { useAgentAccountId: () => "acct", usePersonalAgentsStore };
});

const api = vi.hoisted(() => ({ addConversationAgent: vi.fn(async () => undefined) }));

vi.mock("@/features/spaces/api/api", async (importOriginal) => ({
  ...(await importOriginal<typeof SpacesAPIModule>()),
  spacesAPI: api,
}));

const personalAgents = usePersonalAgentsStore as unknown as {
  setState: (state: object) => void;
  getState: () => { load: ReturnType<typeof vi.fn> };
};
const load = personalAgents.getState().load;

beforeEach(() => {
  load.mockClear();
  api.addConversationAgent.mockClear();
  personalAgents.setState({ agents: [] });
});

afterEach(cleanup);

describe("the person's own agents to mention", () => {
  it("loads them once when none are known and lists the enabled ones in this Space", () => {
    const initialProps: { user?: string; space?: string } = { user: "me", space: "s" };
    const { result, rerender } = renderHook(
      (props: { user?: string; space?: string }) =>
        useOwnMentionableAgents(props.user, props.space),
      { initialProps },
    );
    expect(load).toHaveBeenCalledWith("acct");
    act(() => {
      personalAgents.setState({
        agents: [
          { id: "a1", name: "Scout", enabled: true, space_id: "s" },
          { id: "a2", name: "Off", enabled: false, space_id: "s" },
          { id: "a3", name: "Elsewhere", enabled: true, space_id: "t" },
        ],
      });
    });
    expect(result.current).toEqual([{ agent_id: "a1", agent_name: "Scout", owner_user_id: "me" }]);
    rerender({ user: "me", space: undefined });
    expect(result.current.map((agent) => agent.agent_id)).toEqual(["a1", "a3"]);
    rerender({ user: undefined, space: undefined });
    expect(result.current).toEqual([]);
  });
});

describe("bringing mentioned agents into a group", () => {
  const mine = [
    { agent_id: "a1", agent_name: "Scout" },
    { agent_id: "a2", agent_name: "Writer" },
  ];

  it("adds each mentioned agent to the conversation once", async () => {
    const { result } = renderHook(() => useBringMentionedAgents("s", mine, "g"));
    const content = [
      { type: "mention", agent_id: "a1", label: "Scout" },
      { type: "text", text: " hi" },
    ] as never;
    await act(async () => {
      await result.current(content);
      await result.current(content);
    });
    expect(api.addConversationAgent).toHaveBeenCalledTimes(1);
    expect(api.addConversationAgent).toHaveBeenCalledWith("s", "g", "a1", "Scout");
  });

  it("brings nobody into the Space chat", async () => {
    const { result } = renderHook(() => useBringMentionedAgents("s", mine));
    await act(async () => {
      await result.current([{ type: "mention", agent_id: "a1", label: "Scout" }] as never);
    });
    expect(api.addConversationAgent).not.toHaveBeenCalled();
  });
});
