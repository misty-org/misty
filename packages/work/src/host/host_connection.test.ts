import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createHostConnection } from "./host_connection";

const send = vi.fn<(message: Record<string, unknown>) => boolean>();
const sign = vi.fn(async () => "proof");
let connection = createHostConnection({ send, sign });

const settle = () => vi.advanceTimersByTimeAsync(0);
const sent = (type: string) =>
  send.mock.calls.map(([message]) => message).filter((message) => message.type === type);
const answer = (more: Record<string, unknown>) =>
  connection.receive({
    type: "host.answer",
    request_id: sent("host.request").at(-1)?.request_id,
    ok: true,
    ...more,
  });
const item = (seq: number, data: unknown) =>
  connection.receive({ type: "host.stream", stream_id: "s1", seq, data });

/** Splits a value the way a computer does: base64 pieces of its JSON text. */
function pieces(value: unknown, size = 7) {
  const bytes = new TextEncoder().encode(JSON.stringify(value));
  const count = Math.ceil(bytes.length / size);
  return Array.from({ length: count }, (_, piece) => ({
    piece,
    pieces: count,
    data: btoa(String.fromCharCode(...bytes.slice(piece * size, (piece + 1) * size))),
  }));
}

beforeEach(() => {
  vi.useFakeTimers();
  send.mockReset().mockReturnValue(true);
  connection = createHostConnection({ send, sign });
});
afterEach(() => vi.useRealTimers());

it("puts a large answer back together, also when its pieces arrive out of order", async () => {
  const file = { text: "Grüße 👋 from a long file" };
  const asked = connection.request("mac", "files.read", { path: "a.md" });
  await settle();
  answer({ result: { in_pieces: true }, stream_id: "s1" });
  const parts = pieces(file);
  item(2, parts[1]);
  item(1, parts[0]);
  parts.slice(2).forEach((part, index) => item(index + 3, part));
  await expect(asked).resolves.toEqual(file);
});

it("gives a stream its large first answer and then its events, small and large", async () => {
  const onData = vi.fn();
  const opened = connection.stream("mac", "host.subscribe", {}, { onData });
  await settle();
  answer({ result: { in_pieces: true }, stream_id: "s1" });
  const parts = [...pieces({ sessions: ["one", "two"] }), { event: "small" }];
  parts.push(...(pieces({ event: "a large one" }) as never[]));
  parts.forEach((part, index) => item(index + 1, part));
  await expect(opened).resolves.toMatchObject({ initial: { sessions: ["one", "two"] } });
  expect(onData.mock.calls).toEqual([[{ event: "small" }], [{ event: "a large one" }]]);
});

it("fails a large answer that breaks off, and hangs up when a piece doesn't belong", async () => {
  const closed = connection.request("mac", "files.read");
  const refusedClosed = expect(closed).rejects.toThrow("stopped before it answered");
  await settle();
  answer({ result: { in_pieces: true }, stream_id: "s1" });
  connection.receive({ type: "host.stream_close", stream_id: "s1" });
  await refusedClosed;

  const wrong = connection.request("mac", "files.read");
  const refusedWrong = expect(wrong).rejects.toThrow("stopped before it answered");
  await settle();
  answer({ result: { in_pieces: true }, stream_id: "s1" });
  item(1, { piece: 3, pieces: 9, data: "" });
  await refusedWrong;
  expect(sent("host.stream_close")).toEqual([{ type: "host.stream_close", stream_id: "s1" }]);
});

it("doesn't wait forever for a large answer that stops arriving", async () => {
  const asked = connection.request("mac", "files.read");
  const refused = expect(asked).rejects.toThrow();
  await settle();
  answer({ result: { in_pieces: true }, stream_id: "s1" });
  item(1, pieces({ a: "long value" })[0]);
  await vi.advanceTimersByTimeAsync(31_000);
  await refused;
});
