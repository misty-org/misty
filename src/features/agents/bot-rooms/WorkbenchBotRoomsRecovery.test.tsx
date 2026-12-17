import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { WorkbenchBotRooms } from "./WorkbenchBotRooms";
import type { Room } from "./room_records";

const owner = { account: "me", profile: "default", spaceId: "space-1" };

const mocks = vi.hoisted(() => ({
  list: vi.fn(),
  read: vi.fn(),
  save: vi.fn(),
  discard: vi.fn(),
}));

vi.mock("@/features/agents/conversations/ask/draft_records", () => ({
  currentDraftOwner: () => owner,
  assertDraftOwner: () => undefined,
}));

vi.mock("@/features/app-windows", () => ({
  onSpaceWindowSwitch: () => () => undefined,
  useProfileWindowStore: { subscribe: () => () => undefined },
}));

vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: Object.assign(
    (selector: (state: { loading: boolean; accountId: string; agents: unknown[] }) => unknown) =>
      selector({ loading: false, accountId: "me", agents: [] }),
    { getState: () => ({ load: vi.fn() }) },
  ),
}));

vi.mock("./room_records", () => ({
  botRooms: mocks,
}));

vi.mock("./use_room_turn", () => ({
  useRoomTurn: () => ({
    busy: false,
    draft: "",
    setDraft: vi.fn(),
    mode: "all",
    setMode: vi.fn(),
    live: undefined,
    review: undefined,
    setReview: vi.fn(),
    history: undefined,
    setHistory: vi.fn(),
    running: false,
    error: "",
    setError: vi.fn(),
    send: vi.fn(),
    stop: vi.fn(),
    check: vi.fn(),
  }),
}));

describe("WorkbenchBotRooms crash recovery", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => cleanup());

  it("recovers interrupted replies on load, persists via botRooms.save, and shows a notice", async () => {
    const crashedRoom: Room = {
      id: "room-1",
      name: "Pair review",
      botIds: ["bot-1"],
      mode: "all",
      savedAt: 2,
      revision: "rev-1",
      turns: [
        {
          id: "turn-1",
          prompt: "Audit auth",
          replies: [
            {
              id: "bot-1",
              name: "Scout",
              engine: "gemini",
              phase: "running",
              text: "Partial output",
            },
          ],
        },
      ],
    };

    mocks.list.mockResolvedValue([{ id: "room-1", name: "Pair review", updatedAt: 2 }]);
    mocks.read.mockResolvedValue(crashedRoom);
    mocks.save.mockImplementation(async (_owner: unknown, next: Room) => ({
      ...next,
      revision: "rev-2",
    }));

    render(
      <WorkbenchBotRooms
        account="me"
        profile="default"
        spaceId="space-1"
        roomId="room-1"
        onOpen={vi.fn()}
        onBusyChange={vi.fn()}
      />,
    );

    await waitFor(() =>
      expect(
        screen.getByText(/Recovered 1 interrupted reply \(Gemini CLI\)\. Retry to continue\./),
      ).toBeTruthy(),
    );

    expect(mocks.save).toHaveBeenCalledTimes(1);
    const savedArg = mocks.save.mock.calls[0]![1] as Room;
    expect(savedArg.turns[0]!.replies[0]!.phase).toBe("failed");
    expect(savedArg.turns[0]!.replies[0]!.text).toContain("Partial output");
  });
});
