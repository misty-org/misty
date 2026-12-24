import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createLiveConnection, liveAddress, type LiveSocket } from "./live_connection";
import type { SpaceEvent } from "./live_types";

class FakeSocket implements LiveSocket {
  readyState = 0;
  onopen: LiveSocket["onopen"] = null;
  onmessage: LiveSocket["onmessage"] = null;
  onclose: LiveSocket["onclose"] = null;
  onerror: LiveSocket["onerror"] = null;
  sent: string[] = [];
  closed = false;
  send = (text: string) => void this.sent.push(text);
  close = () => {
    this.closed = true;
  };
  opens() {
    this.readyState = 1;
    this.onopen?.(undefined as never);
  }
  says(message: unknown) {
    this.onmessage?.({ data: JSON.stringify(message) } as never);
  }
  drops() {
    this.readyState = 3;
    this.onclose?.(undefined as never);
  }
}

const event = (id: number, type = "message.created"): SpaceEvent => ({
  id,
  type,
  space_id: "space",
  payload: {},
  created_at: "",
});

let sockets: FakeSocket[] = [];
let cursor = 0;
const ticket = vi.fn(async (_after: number) => "one-use");
const told = {
  onEvent: vi.fn(),
  onMissed: vi.fn(),
  onMessage: vi.fn(),
  onLost: vi.fn(),
  onState: vi.fn(),
};
const make = () =>
  createLiveConnection(
    {
      base: () => "https://api.example.com/v1/",
      ticket,
      open: () => {
        const socket = new FakeSocket();
        sockets.push(socket);
        return socket;
      },
      cursor: { read: () => cursor, keep: (id) => (cursor = id) },
    },
    told,
  );
const settle = () => vi.advanceTimersByTimeAsync(0);

beforeEach(() => {
  vi.useFakeTimers();
  sockets = [];
  cursor = 7;
  ticket.mockClear().mockResolvedValue("one-use");
  for (const listener of Object.values(told)) listener.mockClear();
});
afterEach(() => vi.useRealTimers());

it("uses a secure socket for a secure server", () => {
  expect(liveAddress("https://a.test/v1/", "a b")).toBe("wss://a.test/v1/realtime?ticket=a%20b");
  expect(liveAddress("http://localhost:8081/v1", "t")).toBe(
    "ws://localhost:8081/v1/realtime?ticket=t",
  );
});

it("catches up from the last event it read, and tells each event once", async () => {
  const live = make();
  live.start();
  await settle();
  expect(ticket).toHaveBeenCalledWith(7);
  sockets[0]!.opens();
  sockets[0]!.says({ type: "replay", events: [event(8), event(9)], resync_required: false });
  sockets[0]!.says({ type: "event", event: event(9) });
  sockets[0]!.says({ type: "event", event: event(10) });
  expect(told.onEvent.mock.calls.map(([one, replayed]) => [one.id, replayed])).toEqual([
    [8, true],
    [9, true],
    [10, false],
  ]);
  expect(cursor).toBe(10);
});

it("says when more was missed than the server keeps", async () => {
  make().start();
  await settle();
  sockets[0]!.opens();
  sockets[0]!.says({ type: "replay", events: [], resync_required: true, newest_event_id: 90 });
  expect(told.onMissed).toHaveBeenCalledOnce();
  expect(cursor).toBe(90);
});

it("connects again after a drop, with a new ticket", async () => {
  const live = make();
  live.start();
  await settle();
  sockets[0]!.opens();
  sockets[0]!.drops();
  expect(told.onLost).toHaveBeenCalledOnce();
  expect(live.send({ type: "ping" })).toBe(false);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(sockets).toHaveLength(2);
  expect(ticket).toHaveBeenCalledTimes(2);
});

it("replaces a connection that no longer answers after the device slept", async () => {
  const live = make();
  live.start();
  await settle();
  sockets[0]!.opens();
  await vi.advanceTimersByTimeAsync(10);
  live.wake();
  expect(sockets[0]!.sent).toEqual(['{"type":"ping"}']);
  await vi.advanceTimersByTimeAsync(8_000);
  expect(sockets[0]!.closed).toBe(true);
  expect(sockets).toHaveLength(2);
});

it("keeps a connection that answers", async () => {
  const live = make();
  live.start();
  await settle();
  sockets[0]!.opens();
  await vi.advanceTimersByTimeAsync(10);
  live.wake();
  sockets[0]!.says({ type: "pong" });
  await vi.advanceTimersByTimeAsync(8_000);
  expect(sockets).toHaveLength(1);
});

it("doesn't come back once it is stopped", async () => {
  const live = make();
  live.start();
  await settle();
  sockets[0]!.opens();
  live.stop();
  await vi.advanceTimersByTimeAsync(120_000);
  expect(sockets).toHaveLength(1);
  expect(live.state()).toBe("off");
});
