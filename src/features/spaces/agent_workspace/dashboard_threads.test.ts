import { cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import type { HubThreadRow } from "./hub_live";
import { dashboardThreads, useDashboardThreads } from "./dashboard_threads";

const mock = vi.hoisted(() => ({
  current: true,
  list: vi.fn(),
  channels: vi.fn(),
}));
vi.mock("@/features/agents", () => ({
  agentThreadPath: (space: string, channel: string, thread: string) =>
    [space, channel, thread].join("/"),
}));
vi.mock("./linked_thread", () => ({
  linkedOwner: (account: string, spaceId: string) => ({ account, spaceId }),
  currentLinkedOwner: () => mock.current,
}));
vi.mock("./hub_live", () => ({ useHubThreads: mock.list }));
vi.mock("@/features/spaces/chat/space_conversations_resource", () => ({
  useSpaceConversationList: mock.channels,
}));

const channel = {
  id: "channel",
  title: "Claude",
  agent_id: "agent",
  kind: "agent",
  readable: true,
  space_id: "project",
} as SpaceConversation;

function thread(patch: Partial<HubThreadRow> = {}): HubThreadRow {
  return {
    conversation_id: "channel",
    id: "review",
    agent_id: "agent",
    title: "Review",
    lease_user_id: null,
    lease_device_id: null,
    run_sender_user_id: null,
    run_state: null,
    can_approve: false,
    last_outcome_by: "me",
    last_outcome: "done",
    last_outcome_at: null,
    last_activity_at: "",
    ...patch,
  };
}
afterEach(() => {
  cleanup();
  mock.current = true;
  vi.resetAllMocks();
});

it("projects only my own sessions under readable matching Space channels", () => {
  const blocked = [
    thread({ conversation_id: "elsewhere" }),
    thread({ agent_id: "another" }),
    thread({ lease_user_id: "peer" }),
    thread({ run_state: "working" }),
    thread({ last_outcome_by: "peer" }),
    thread({ archived_at: "today" }),
    thread({ importing: true }),
    thread({ space_id: "elsewhere" }),
  ];
  const cards = dashboardThreads("me", "project", [channel], blocked, vi.fn());
  expect(cards).toEqual([]);
  for (const patch of [
    { kind: "chat" },
    { readable: false },
    { archived_at: "today" },
    { space_id: "other" },
  ]) {
    const absent = dashboardThreads(
      "me",
      "project",
      [{ ...channel, ...patch } as SpaceConversation],
      [thread()],
      vi.fn(),
    );
    expect(absent).toEqual([]);
  }
});

it("distinguishes waiting, running, completed and idle states and opens the exact existing thread", () => {
  const show = vi.fn();
  const cards = dashboardThreads(
    "me",
    "project",
    [channel],
    [
      thread({ lease_user_id: "me", run_state: "approval" }),
      thread({ lease_user_id: "me", run_state: "input" }),
      thread({ lease_user_id: "me", run_state: "working" }),
      thread({ last_outcome: "failed" }),
      thread({ last_outcome: "limited" }),
      thread({ read_seq: 1, last_seq: 3 }),
      thread({ read_seq: 4, last_seq: 4 }),
      thread({ last_outcome: "stopped" }),
    ],
    show,
  );
  expect(cards.map((card) => card.lane)).toEqual([
    "attention",
    "attention",
    "working",
    "attention",
    "attention",
    "done",
    "idle",
    "idle",
  ]);
  expect(show).not.toHaveBeenCalled();
  cards[2]!.onOpen();
  expect(show).toHaveBeenCalledExactlyOnceWith("project/channel/review");
});

it("rejects stale account actions and stops loading the index after a scope change", () => {
  const show = vi.fn(),
    more = vi.fn(),
    reload = vi.fn();
  mock.channels.mockReturnValue({ data: [channel] });
  mock.list.mockReturnValue({ threads: [thread()], hasMore: true, more, reload });
  const { result, rerender } = renderHook(() => useDashboardThreads("me", "project", show));
  const rows = result.current;
  expect(mock.list).toHaveBeenCalledWith("project", false);
  expect(rows.cards).toHaveLength(1);
  rows.more?.();
  expect(more).toHaveBeenCalledOnce();
  mock.current = false;
  rows.cards[0]!.onOpen();
  rows.more?.();
  rows.reload();
  expect(more).toHaveBeenCalledOnce();
  expect(reload).not.toHaveBeenCalled();
  expect(show).not.toHaveBeenCalled();
  rerender();
  expect(mock.list).toHaveBeenLastCalledWith("", false);
  expect(result.current.cards).toEqual([]);
});

it("never falls back to a Space in Personal or shows cached content when read access fails", () => {
  mock.channels.mockReturnValue({ data: [channel] });
  mock.list.mockReturnValue({ threads: [thread()], error: "denied", hasMore: true });
  const { result } = renderHook(() => useDashboardThreads("me", null, vi.fn()));
  expect(result.current.cards).toEqual([]);
  expect(mock.list).toHaveBeenCalledWith("", false);
  const project = renderHook(() => useDashboardThreads("me", "project", vi.fn()));
  expect(project.result.current.failed).toBe(true);
  expect(project.result.current.cards).toEqual([]);
  expect(project.result.current.more).toBeUndefined();
});
