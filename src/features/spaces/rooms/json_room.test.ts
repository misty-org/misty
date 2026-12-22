import { afterEach, beforeEach, expect, it, vi } from "vitest";
import * as Y from "yjs";

const doc = new Y.Doc();
const saveVersion = vi.fn();
vi.mock("@misty/runtime", () => ({
  FILE_META: "meta",
  openRoomClient: () => ({
    doc,
    awareness: null,
    synced: Promise.resolve(),
    onConnection: () => () => undefined,
    onProblem: () => () => undefined,
    close: () => undefined,
  }),
}));
vi.mock("@/features/spaces/rooms/room_transport", () => ({ roomTransport: async () => ({}) }));
vi.mock("@/features/spaces/artifacts/artifact_events", () => ({ announceArtifact: vi.fn() }));
vi.mock("@/features/spaces/api/artifacts", () => ({
  artifactsAPI: { saveVersion: (...args: unknown[]) => saveVersion(...args), content: vi.fn() },
}));

const { openJsonRoom } = await import("./json_room");

beforeEach(() => {
  vi.useFakeTimers();
  doc.getMap("meta").set("loaded", 1);
});
afterEach(() => vi.useRealTimers());

it("is unsaved from an edit until the save lands, and says once when it can't save", async () => {
  const notice = vi.fn();
  const room = await openJsonRoom(
    "space",
    "file",
    "canvas",
    { load: () => undefined, save: () => "{}" },
    { notice },
  );
  await room.ready;
  const edit = () => doc.getMap("body").set("n", Math.random());

  saveVersion.mockRejectedValue(new Error("offline"));
  edit();
  expect(room.state().unsaved).toBe(true);
  await vi.advanceTimersByTimeAsync(3000);
  edit();
  await vi.advanceTimersByTimeAsync(3000);
  expect(room.state().unsaved).toBe(true);
  expect(notice).toHaveBeenCalledTimes(1);

  saveVersion.mockResolvedValue({ id: "file" });
  edit();
  await vi.advanceTimersByTimeAsync(3000);
  expect(room.state().unsaved).toBe(false);
  room.close();
});
