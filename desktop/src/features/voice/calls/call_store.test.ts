import { afterEach, expect, it, vi } from "vitest";

vi.mock("@misty/work/calls/call_api", () => ({ callAPI: { callConfig: vi.fn() } }));

import { useCallStore, voiceRoom } from "@misty/work/calls/call_store";

afterEach(() => {
  useCallStore.setState({ active: null });
});

it("joins a voice channel's room, and leaves it", () => {
  const place = { kind: "voice", spaceId: "sp_1", channelId: "ch_1", name: "General" } as const;
  useCallStore.getState().join(place, voiceRoom("sp_1", "ch_1"));
  const active = useCallStore.getState().active;
  expect(active?.room).toBe("space:sp_1:voice:ch_1");
  expect(active?.place).toEqual(place);
  expect(active?.answered).toBe(true);
  useCallStore.getState().leave();
  expect(useCallStore.getState().active).toBeNull();
});

it("joins nothing while already in a call", () => {
  useCallStore
    .getState()
    .join(
      { kind: "voice", spaceId: "sp_1", channelId: "ch_1", name: "General" },
      voiceRoom("sp_1", "ch_1"),
    );
  useCallStore
    .getState()
    .join(
      { kind: "voice", spaceId: "sp_1", channelId: "ch_2", name: "Music" },
      voiceRoom("sp_1", "ch_2"),
    );
  expect(useCallStore.getState().active?.room).toBe("space:sp_1:voice:ch_1");
});
