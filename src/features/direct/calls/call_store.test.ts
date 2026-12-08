import { afterEach, expect, it, vi } from "vitest";

vi.mock("@/features/direct/api", () => ({ directAPI: { callConfig: vi.fn() } }));
vi.mock("./call_support", () => ({ callEncryptionSupported: () => true }));

import { useCallStore, voiceRoom } from "./call_store";

afterEach(() => {
  useCallStore.setState({ active: null });
});

it("joins a voice channel's room with the key it holds, and leaves it", () => {
  const key = new Uint8Array(32);
  const place = { kind: "voice", spaceId: "sp_1", channelId: "ch_1", name: "General" } as const;
  useCallStore.getState().join(place, voiceRoom("sp_1", "ch_1"), key);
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
      new Uint8Array(32),
    );
  useCallStore
    .getState()
    .join(
      { kind: "voice", spaceId: "sp_1", channelId: "ch_2", name: "Music" },
      voiceRoom("sp_1", "ch_2"),
      new Uint8Array(32),
    );
  expect(useCallStore.getState().active?.room).toBe("space:sp_1:voice:ch_1");
});
