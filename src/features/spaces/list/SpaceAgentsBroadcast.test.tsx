import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useSpacesStore } from "./use_spaces_store";
import { SpaceAgentsBroadcast } from "./SpaceAgentsBroadcast";
import { clearMemberAgents, useMemberAgents } from "./member_agents";

const mocks = vi.hoisted(() => ({
  space: { id: "s1", is_shared: true } as { id: string; is_shared: boolean } | undefined,
  agents: [] as unknown[],
  conversations: [{ id: "c1", spaceId: "s1" }],
  showTeammates: vi.fn(),
  send: vi.fn(),
  picture: vi.fn(async (userId: string) => `pic:${userId}`),
}));

vi.mock("@/features/agents", () => ({
  useAgentsNow: () => ({ agents: mocks.agents }),
  useMistyStore: (select: (state: { conversations: unknown[] }) => unknown) =>
    select({ conversations: mocks.conversations }),
  useTeammateAgents: { getState: () => ({ show: mocks.showTeammates }) },
}));
vi.mock("@/features/spaces/components/space-row/use_window_space", () => ({
  useWindowSpace: () => mocks.space,
}));
vi.mock("@/features/spaces/overview/use_space_item_creator", () => ({
  useSpaceItemCreator: () => (userId: string) => ({ id: userId, name: `Person ${userId}` }),
}));
vi.mock("@/features/spaces/members/member_pictures", () => ({ memberPicture: mocks.picture }));
vi.mock("./create_spaces_realtime_actions", async (load) => ({
  ...(await load<object>()),
  sendAgentStatuses: mocks.send,
}));

async function settle() {
  await act(async () => {
    for (let i = 0; i < 5; i += 1) await Promise.resolve();
  });
}

describe("broadcasting what the person's agents are doing", () => {
  beforeEach(() => {
    mocks.space = { id: "s1", is_shared: true };
    mocks.agents = [
      {
        agent: { id: "a1", name: "Scout" },
        state: "working",
        doingCode: "web",
        files: ["notes.md"],
        conversationId: "c1",
      },
    ];
    mocks.send.mockClear();
    mocks.showTeammates.mockClear();
    mocks.picture.mockClear();
    useSpacesStore.setState({
      membersBySpace: { s1: [{ user_id: "u2", name: "Ana", avatar_version: 2 }] as never },
    });
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    clearMemberAgents();
    useSpacesStore.setState({ membersBySpace: {} });
  });

  it("tells a shared Space what its agents are doing, and again every half minute", async () => {
    vi.useFakeTimers();
    render(<SpaceAgentsBroadcast />);
    expect(mocks.send).toHaveBeenCalledWith("s1", [
      { id: "a1", name: "Scout", state: "working", doing: "web", files: ["notes.md"] },
    ]);
    await act(async () => vi.advanceTimersByTimeAsync(30_000));
    expect(mocks.send).toHaveBeenCalledTimes(2);
  });

  it("says nothing to a Space that isn't shared", () => {
    mocks.space = { id: "s1", is_shared: false };
    render(<SpaceAgentsBroadcast />);
    expect(mocks.send).not.toHaveBeenCalled();
  });

  it("shows teammates' agents with their person's name and face", async () => {
    useMemberAgents.getState().receive("s1", "u2", [
      { id: "b1", name: "Helper", state: "working", doing: "shell", files: ["a.ts"] },
      { id: "b2", name: "Sleepy", state: "resting", doing: "", files: ["b.ts"] },
    ]);
    render(<SpaceAgentsBroadcast />);
    await settle();
    const shown = mocks.showTeammates.mock.calls.at(-1)?.[0];
    expect(shown).toEqual([
      {
        key: "u2:b1",
        userId: "u2",
        agentId: "b1",
        name: "Helper",
        owner: { id: "u2", name: "Person u2" },
        ownerPicture: "pic:u2",
        state: "working",
        doing: "Running a command",
        files: ["a.ts"],
      },
      expect.objectContaining({ agentId: "b2", doing: "", files: [] }),
    ]);
    expect(mocks.picture).toHaveBeenCalledTimes(1);
    expect(mocks.picture).toHaveBeenCalledWith("u2", 2);
  });
});
