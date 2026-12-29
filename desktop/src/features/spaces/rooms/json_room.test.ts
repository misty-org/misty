import { afterEach, beforeEach, expect, it, vi } from "vitest";
import * as Y from "yjs";

let doc = new Y.Doc();
let role = "edit";
const saveVersion = vi.fn();
const bytes = vi.fn();
const content = vi.fn();
const origin = {};
vi.mock("@misty/runtime", () => ({
  FILE_META: "misty:file",
  openRoomClient: () => ({
    doc,
    origin,
    awareness: null,
    latest: { role },
    synced: Promise.resolve(),
    onConnection: () => () => undefined,
    onProblem: () => () => undefined,
    close: () => undefined,
  }),
}));
vi.mock("@/features/spaces/rooms/room_transport", () => ({ roomTransport: async () => ({}) }));
vi.mock("@/features/spaces/api/artifacts", () => ({
  artifactsAPI: {
    saveVersion: (...args: unknown[]) => saveVersion(...args),
    bytes: (...args: unknown[]) => bytes(...args),
    content: (...args: unknown[]) => content(...args),
  },
}));

const { openJsonRoom } = await import("./json_room");
const { spaceArtifactEvent } = await import("@/features/spaces/artifacts/artifact_events");

beforeEach(() => {
  vi.useFakeTimers();
  doc = new Y.Doc();
  role = "edit";
  doc.getMap("misty:file").set("loaded", 1);
  for (const call of [saveVersion, bytes, content]) call.mockReset();
});
afterEach(() => vi.useRealTimers());

it("is unsaved from an edit until the save lands, and says once when it can't save", async () => {
  const notice = vi.fn();
  const room = await openJsonRoom(
    "space",
    "file",
    "page",
    { load: () => undefined, save: () => "{}" },
    { version: 1, notice },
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

/** A kind of file that keeps its document whole, as pages do. */
const whole = {
  load: (into: Y.Doc, text: string) => void Y.applyUpdate(into, stateOf(text)),
  save: (from: Y.Doc) => JSON.stringify([...Y.encodeStateAsUpdate(from)]),
  state: (text: string) => stateOf(text),
};
const stateOf = (text: string) => new Uint8Array(JSON.parse(text) as number[]);
const fileOf = (from: Y.Doc) => new TextEncoder().encode(whole.save(from));
const text = (from: Y.Doc) => from.getText("body").toString();

/** The file as an agent saves it: what was saved before, and its own words after that. */
function agentWrites(saved: Uint8Array, words: string): Uint8Array {
  const copy = new Y.Doc();
  Y.applyUpdate(copy, stateOf(new TextDecoder().decode(saved)));
  copy.getText("body").insert(copy.getText("body").length, words);
  return fileOf(copy);
}

let events = 100;
function saved(version: number, more: Record<string, unknown> = {}) {
  window.dispatchEvent(
    new CustomEvent(spaceArtifactEvent, {
      detail: {
        id: (events += 1),
        space_id: "space",
        type: "artifact.changed",
        payload: { artifact: { id: "file", space_id: "space", current_version: version }, ...more },
        created_at: "",
      },
    }),
  );
}

async function openWhole() {
  doc.getText("body").insert(0, "Hello.");
  const first = fileOf(doc);
  bytes.mockResolvedValueOnce(first);
  const notice = vi.fn();
  const room = await openJsonRoom("space", "file", "page", whole, { version: 1, notice });
  await room.ready;
  await vi.advanceTimersByTimeAsync(0);
  bytes.mockClear();
  return { room, first, notice };
}

it("merges what an agent saved with typing that isn't saved yet, and saves both once", async () => {
  const { room, first } = await openWhole();
  saveVersion.mockResolvedValue({ id: "file", space_id: "space", current_version: 3 });
  doc.getText("body").insert(0, "Me: ");
  bytes.mockResolvedValue(agentWrites(first, " Agent."));

  saved(2, { by_agent: true });
  await vi.advanceTimersByTimeAsync(0);
  expect(bytes.mock.calls).toEqual([["space", "file", 2]]);
  expect(text(doc)).toBe("Me: Hello. Agent.");
  expect(room.state().unsaved).toBe(true);

  // The same version said again, as by a rename, is read once.
  saved(2, { by_agent: true });
  await vi.advanceTimersByTimeAsync(6000);
  expect(bytes).toHaveBeenCalledTimes(1);
  expect(saveVersion).toHaveBeenCalledTimes(1);
  const file = new Y.Doc();
  whole.load(file, await (saveVersion.mock.calls[0]![2] as Blob).text());
  expect(text(file)).toBe("Me: Hello. Agent.");
  expect(room.state().unsaved).toBe(false);
  room.close();
});

it("makes no version of its own out of what an agent saved", async () => {
  const { room, first } = await openWhole();
  const copy = new Y.Doc();
  Y.applyUpdate(copy, Y.encodeStateAsUpdate(doc));
  copy.getText("body").delete(0, 5);
  copy.getText("body").insert(0, "Goodbye");
  bytes.mockResolvedValue(fileOf(copy));
  expect(first).not.toEqual(fileOf(copy));

  saved(2, { by_agent: true });
  await vi.advanceTimersByTimeAsync(6000);
  expect(text(doc)).toBe("Goodbye.");
  expect(room.state().unsaved).toBe(false);
  expect(saveVersion).not.toHaveBeenCalled();
  room.close();
});

it("doesn't count that the room was filled from its file as something to save", async () => {
  doc = new Y.Doc();
  const file = agentWrites(fileOf(doc), "Hello.");
  content.mockResolvedValue(new Blob([file as Uint8Array<ArrayBuffer>]));
  const room = await openJsonRoom("space", "file", "page", whole, { version: 1, notice: vi.fn() });
  await room.ready;
  expect(doc.getMap("misty:file").has("loaded")).toBe(true);

  bytes.mockResolvedValue(agentWrites(file, " Agent."));
  saved(2, { by_agent: true });
  await vi.advanceTimersByTimeAsync(6000);
  expect(text(doc)).toBe("Hello. Agent.");
  expect(saveVersion).not.toHaveBeenCalled();
  room.close();
});

it("leaves the versions people save to the live room", async () => {
  const { room } = await openWhole();
  saved(2);
  saved(2, { by_agent: true });
  await vi.advanceTimersByTimeAsync(6000);
  expect(bytes).not.toHaveBeenCalled();
  expect(saveVersion).not.toHaveBeenCalled();
  room.close();
});

it("saves again when an agent saved while the person's save was on its way", async () => {
  const { room } = await openWhole();
  let land!: (made: unknown) => void;
  saveVersion.mockImplementationOnce(() => new Promise((resolve) => (land = resolve)));
  saveVersion.mockResolvedValue({ id: "file", space_id: "space", current_version: 4 });
  doc.getText("body").insert(0, "Me: ");
  await vi.advanceTimersByTimeAsync(3000);
  bytes.mockResolvedValue(agentWrites(fileOf(doc), " Agent."));
  saved(2, { by_agent: true });
  await vi.advanceTimersByTimeAsync(0);
  land({ id: "file", space_id: "space", current_version: 3 });
  await vi.advanceTimersByTimeAsync(3000);
  expect(saveVersion).toHaveBeenCalledTimes(2);
  const file = new Y.Doc();
  whole.load(file, await (saveVersion.mock.calls[1]![2] as Blob).text());
  expect(text(file)).toBe("Me: Hello. Agent.");
  expect(room.state().unsaved).toBe(false);
  room.close();
});

it("doesn't save over an agent's version that it couldn't read", async () => {
  const { room, first, notice } = await openWhole();
  saveVersion.mockResolvedValue({ id: "file", space_id: "space", current_version: 3 });
  bytes.mockRejectedValue(new Error("offline"));
  saved(2, { by_agent: true });
  doc.getText("body").insert(0, "Me: ");
  await vi.advanceTimersByTimeAsync(3000);
  expect(saveVersion).not.toHaveBeenCalled();
  expect(room.state().unsaved).toBe(true);
  expect(notice).toHaveBeenCalledWith("What an agent just changed here couldn't be loaded.");

  bytes.mockResolvedValue(agentWrites(first, " Agent."));
  doc.getText("body").insert(0, "To all, ");
  await vi.advanceTimersByTimeAsync(3000);
  expect(text(doc)).toBe("To all, Me: Hello. Agent.");
  expect(saveVersion).toHaveBeenCalledTimes(1);
  room.close();
});

it("takes in what an agent saved while nobody had the page open", async () => {
  doc.getText("body").insert(0, "Hello.");
  bytes.mockResolvedValue(agentWrites(fileOf(doc), " Agent."));
  const room = await openJsonRoom("space", "file", "page", whole, { version: 2, notice: vi.fn() });
  await room.ready;
  await vi.advanceTimersByTimeAsync(6000);
  expect(text(doc)).toBe("Hello. Agent.");
  expect(saveVersion).not.toHaveBeenCalled();
  room.close();
});

it("sends nothing to the room for somebody who may only look", async () => {
  role = "view";
  const { room, first } = await openWhole();
  const origins: unknown[] = [];
  doc.on("update", (_update: Uint8Array, by: unknown) => origins.push(by));
  bytes.mockResolvedValue(agentWrites(first, " Agent."));
  saved(2, { by_agent: true });
  await vi.advanceTimersByTimeAsync(6000);
  expect(text(doc)).toBe("Hello. Agent.");
  // What came from the room isn't sent back to it.
  expect(origins).toEqual([origin]);
  expect(saveVersion).not.toHaveBeenCalled();
  room.close();
});
