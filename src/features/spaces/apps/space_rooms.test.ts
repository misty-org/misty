import { beforeEach, describe, expect, it, vi } from "vitest";

type Events = {
  opened(said: unknown): void;
  binary(frame: Uint8Array): void;
  text(message: Record<string, unknown>): void;
  closed(code: number, reason: string): void;
};

const mocks = vi.hoisted(() => ({
  bridge: undefined as undefined | Record<string, unknown>,
  bridgeSubscribe: vi.fn(() => () => {}),
  agentsChanged: vi.fn(),
  fileDeps: undefined as undefined | Record<string, unknown>,
  openClient: vi.fn((options: unknown) => ({ client: options })),
  links: [] as {
    request: Record<string, unknown>;
    events: Events;
    link: Record<string, ReturnType<typeof vi.fn>>;
  }[],
  read: vi.fn(),
  write: vi.fn(),
  transport: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("@misty/sdk", async (original) => ({
  ...(await original<object>()),
  createRoomBridge: (options: Record<string, unknown>) => {
    mocks.bridge = options;
    return {
      calls: { "room.open": vi.fn() },
      subscribe: mocks.bridgeSubscribe,
      agentsChanged: mocks.agentsChanged,
    };
  },
  fileRoomOpener: (deps: Record<string, unknown>) => {
    mocks.fileDeps = deps;
    return { open: vi.fn() };
  },
  openRoomClient: mocks.openClient,
  bridgeRoomOf: (client: unknown) => ({ bridged: client }),
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: mocks.notify }));
vi.mock("./room_transport", () => ({ roomTransport: mocks.transport }));
vi.mock("./artifact_file_store", () => ({
  artifactFileStore: () => ({}),
  liveTextName: () => null,
}));

import { FILE_TEXT, type Identity } from "@misty/sdk";
import { createSpaceRooms } from "./space_rooms";

const SPACE = "space-1";
const identity: Identity = { user_id: "me", name: "Me", tone: "blue" };

function transport() {
  return {
    open: (request: Record<string, unknown>, events: Events) => {
      const link = { sendBinary: vi.fn(), sendText: vi.fn(), close: vi.fn() };
      mocks.links.push({ request, events, link });
      return link;
    },
    request: { read: mocks.read, write: mocks.write },
  };
}

function rooms() {
  return createSpaceRooms(SPACE, "sketch", {
    identity,
    agents: () => [{ id: "a", name: "Ada" }],
  });
}

beforeEach(() => {
  mocks.links.length = 0;
  mocks.read.mockReset();
  mocks.write.mockReset();
  mocks.openClient.mockClear();
  mocks.transport.mockReset();
  mocks.transport.mockImplementation(async () => transport());
  mocks.bridgeSubscribe.mockClear();
});

describe("the room bridge", () => {
  it("opens an app's rooms under the app's own keys", async () => {
    rooms();
    const bridge = mocks.bridge as {
      identity(): unknown;
      agents(): unknown;
      source(id: string, options: Record<string, unknown>): Promise<unknown>;
    };
    expect(bridge.identity()).toEqual({ user_id: "me", id: "me", name: "Me", tone: "blue" });
    expect(bridge.agents()).toEqual([{ id: "a", name: "Ada" }]);
    await expect(bridge.source("board", { gc: true })).resolves.toEqual({
      bridged: { client: expect.objectContaining({ key: "app:sketch:board", options: {} }) },
    });
    await bridge.source("ignored", { key: "notes", history: true });
    expect(mocks.openClient).toHaveBeenLastCalledWith(
      expect.objectContaining({
        space: SPACE,
        key: "app:sketch:notes",
        options: { gc: false, history: true },
        identity,
      }),
    );
  });

  it("refuses keys that are empty, hold control characters or are too long", async () => {
    rooms();
    const source = (mocks.bridge as { source(id: string, options: object): Promise<unknown> })
      .source;
    await expect(source("", {})).rejects.toMatchObject({ code: "invalid" });
    await expect(source("a\u0007b", {})).rejects.toMatchObject({ code: "invalid" });
    await expect(source("x".repeat(300), {})).rejects.toThrow("That room key is too long.");
  });

  it("opens a file's live document under the file's own key", async () => {
    rooms();
    const deps = mocks.fileDeps as {
      open(opened: Record<string, unknown>): Promise<unknown>;
      notice(message: string): void;
    };
    await deps.open({ key: "art_1", file: "art_1", text: FILE_TEXT });
    expect(mocks.openClient).toHaveBeenLastCalledWith(
      expect.objectContaining({
        key: "art_1",
        options: { file: "art_1", text: FILE_TEXT, gc: false },
      }),
    );
    await deps.open({ key: "draft", file: "art_2", history: false, gc: true });
    expect(mocks.openClient).toHaveBeenLastCalledWith(
      expect.objectContaining({
        key: "app:sketch:draft",
        options: { file: "art_2", history: false },
      }),
    );
    deps.notice("Saved a copy");
    expect(mocks.notify).toHaveBeenCalledWith({ message: "Saved a copy" });
  });

  it("hands other topics to the bridge and tells it about agents", () => {
    const made = rooms();
    const emit = vi.fn();
    const end = vi.fn();
    made.subscribe("room", { key: "board" }, emit, end);
    expect(mocks.bridgeSubscribe).toHaveBeenCalledWith({ key: "board" }, emit, end);
    made.agentsChanged();
    expect(mocks.agentsChanged).toHaveBeenCalled();
    expect(Object.keys(made.calls)).toEqual(
      expect.arrayContaining(["room.open", "room.frame", "room.read", "room.change"]),
    );
  });
});

describe("raw room frames", () => {
  it("relays frames both ways while the connection is open", async () => {
    const made = rooms();
    const emit = vi.fn();
    const end = vi.fn();
    made.subscribe(
      "room.frames",
      { key: "board", options: { history: true, gc: false } },
      emit,
      end,
    );
    await vi.waitFor(() => expect(mocks.links).toHaveLength(1));
    const { request, events, link } = mocks.links[0]!;
    expect(request).toEqual({
      space: SPACE,
      key: "app:sketch:board",
      options: { history: true, gc: false },
    });
    events.opened({ ready: true });
    const conn = (emit.mock.calls[0]![0] as { conn: string }).conn;
    expect(emit.mock.calls[0]![0]).toEqual({ type: "opened", conn, opened: { ready: true } });
    await made.calls["room.frame"]({ conn, frame: new Uint8Array([1, 2]) });
    await made.calls["room.frame"]({ conn, frame: new Uint8Array([3]).buffer });
    await made.calls["room.frame"]({ conn, message: { type: "awareness" } });
    expect(link.sendBinary).toHaveBeenCalledTimes(2);
    expect(link.sendText).toHaveBeenCalledWith({ type: "awareness" });
    events.binary(new Uint8Array([9]));
    events.text({ type: "note" });
    expect(emit).toHaveBeenCalledWith({ type: "binary", frame: new Uint8Array([9]) });
    expect(emit).toHaveBeenCalledWith({ type: "text", message: { type: "note" } });
    events.closed(1000, "bye");
    expect(emit).toHaveBeenLastCalledWith({ type: "closed", code: 1000, reason: "bye" });
    expect(end).toHaveBeenCalledWith();
    await expect(
      made.calls["room.frame"]({ conn, frame: new Uint8Array([1]) }),
    ).rejects.toMatchObject({
      code: "closed",
    });
  });

  it("refuses frames an app may not send", async () => {
    const made = rooms();
    made.subscribe(
      "room.frames",
      { key: "board" },
      vi.fn((data) => data),
      vi.fn(),
    );
    await vi.waitFor(() => expect(mocks.links).toHaveLength(1));
    const emit = vi.fn();
    const stop = made.subscribe("room.frames", { key: "b2" }, emit, vi.fn());
    await vi.waitFor(() => expect(mocks.links).toHaveLength(2));
    mocks.links[1]!.events.opened({});
    const conn = (emit.mock.calls[0]![0] as { conn: string }).conn;
    await expect(
      made.calls["room.frame"]({ conn, message: { type: "open" } }),
    ).rejects.toMatchObject({
      code: "invalid",
    });
    await expect(
      made.calls["room.frame"]({ conn, message: { option: "file" } }),
    ).rejects.toMatchObject({
      code: "invalid",
    });
    await expect(made.calls["room.frame"]({ conn, message: [] })).rejects.toMatchObject({
      code: "invalid",
    });
    await expect(made.calls["room.frame"]({ conn, frame: "text" })).rejects.toMatchObject({
      code: "invalid",
    });
    await expect(made.calls["room.frame"]({})).rejects.toMatchObject({ code: "closed" });
    stop();
    expect(mocks.links[1]!.link.close).toHaveBeenCalled();
    mocks.links[1]!.events.text({ type: "late" });
    mocks.links[1]!.events.binary(new Uint8Array());
    mocks.links[1]!.events.closed(1000, "");
    expect(emit).toHaveBeenCalledOnce();
  });

  it("follows a room that moved to another address", async () => {
    const made = rooms();
    made.subscribe("room.frames", { key: "board" }, vi.fn(), vi.fn());
    await vi.waitFor(() => expect(mocks.links).toHaveLength(1));
    mocks.links[0]!.events.text({ type: "moved", url: "wss://other.test/room" });
    mocks.links[0]!.events.closed(4000, "moved");
    made.subscribe("room.frames", { key: "board" }, vi.fn(), vi.fn());
    await vi.waitFor(() => expect(mocks.links).toHaveLength(2));
    expect(mocks.links[1]!.request.url).toBe("wss://other.test/room");
  });

  it("ends the subscription when no transport can be had", async () => {
    mocks.transport.mockRejectedValue(new Error("no server"));
    const end = vi.fn();
    rooms().subscribe("room.frames", { key: "board" }, vi.fn(), end);
    await vi.waitFor(() => expect(end).toHaveBeenCalledWith(new Error("no server")));
  });

  it("opens nothing for a subscription stopped before the transport came", async () => {
    const stop = rooms().subscribe("room.frames", { key: "board" }, vi.fn(), vi.fn());
    stop();
    await new Promise((resolve) => setTimeout(resolve, 5));
    expect(mocks.links).toHaveLength(0);
  });

  it("refuses to open a file as a plain room", () => {
    expect(() =>
      rooms().subscribe(
        "room.frames",
        { key: "board", options: { file: "art_1" } },
        vi.fn(),
        vi.fn(),
      ),
    ).toThrow("A file opens as a live document through its own room.");
    expect(() =>
      rooms().subscribe("room.frames", { key: "board", options: "x" }, vi.fn(), vi.fn()),
    ).toThrow("The room's options is missing.");
  });
});

describe("reading and changing a room", () => {
  it("reads a room as JSON or as an update", async () => {
    const made = rooms();
    mocks.read.mockResolvedValueOnce({ title: "Board" }).mockResolvedValueOnce(new Uint8Array([1]));
    await expect(made.calls["room.read"]({ key: "board", as: "json" })).resolves.toEqual({
      json: { title: "Board" },
    });
    await expect(made.calls["room.read"]({ key: "board" })).resolves.toEqual({
      update: new Uint8Array([1]),
    });
    mocks.read.mockResolvedValueOnce(null);
    await expect(made.calls["room.read"]({ key: "board" })).resolves.toBeNull();
    expect(mocks.read).toHaveBeenCalledWith({ space: SPACE, key: "app:sketch:board", as: "json" });
  });

  it("writes an update to a room with its options", async () => {
    const made = rooms();
    await made.calls["room.change"]({ key: "board", update: new Uint8Array([5]) });
    await made.calls["room.change"]({
      key: "board",
      update: new Uint8Array([6]),
      options: { history: false },
    });
    expect(mocks.write.mock.calls).toEqual([
      [{ space: SPACE, key: "app:sketch:board", update: new Uint8Array([5]) }],
      [
        {
          space: SPACE,
          key: "app:sketch:board",
          update: new Uint8Array([6]),
          options: { history: false },
        },
      ],
    ]);
    await expect(made.calls["room.change"]({ key: "board" })).rejects.toMatchObject({
      code: "invalid",
    });
  });
});
