import { Refused } from "./refused";
import { canonicalizeJsonValue, canonicalJsonStringify } from "./canonical_json";
import type { HostStreamHandle } from "./host_types";
import { pieceOf, PieceReader } from "./host_pieces";

export interface HostStreamHandlers<TEvent> {
  onData: (event: TEvent) => void;
  onClose?: (reason: string) => void;
}

/** What a device signs so that a computer knows who asks for what. `args` is the exact text that is signed. */
export interface HostSigning {
  requestId: string;
  targetDeviceId: string;
  op: string;
  args: string;
}

export interface HostConnectionPort {
  /** Sends a message to the server, and answers false when there is no connection. */
  send: (message: Record<string, unknown>) => boolean;
  sign: (request: HostSigning) => Promise<string>;
}

export interface HostConnection {
  request<T = unknown>(
    targetDeviceId: string,
    op: string,
    args?: Record<string, unknown>,
  ): Promise<T>;
  stream<TInitial = unknown, TEvent = unknown>(
    targetDeviceId: string,
    op: string,
    args: Record<string, unknown>,
    handlers: HostStreamHandlers<TEvent>,
  ): Promise<HostStreamHandle<TInitial>>;
  /** Takes a message of one of the `hostMessageTypes`. */
  receive: (message: Record<string, unknown>) => void;
  /** Ends every request and stream, because their connection is gone or the account signed out. */
  disconnect: (reason: "disconnected" | "signed_out") => void;
}

export const hostMessageTypes = [
  "host.answer",
  "host.unavailable",
  "host.stream",
  "host.stream_close",
] as const;

interface Answer {
  result: unknown;
  streamId?: string;
}

interface Waiting {
  /** Set when the caller asked for a stream. */
  handlers?: HostStreamHandlers<unknown>;
  resolve: (answer: Answer) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

interface Stream {
  nextSeq: number;
  buffered: Map<number, unknown>;
  gapTimer?: ReturnType<typeof setTimeout>;
  /** Runs while the first answer is still arriving in pieces, and starts again with each one. */
  answerTimer?: ReturnType<typeof setTimeout>;
  pieces: PieceReader;
  onData: (data: unknown) => void;
  onClose?: (reason: string) => void;
}

const REQUEST_TIMEOUT_MS = 30_000;
const GAP_TIMEOUT_MS = 15_000;
const MOST_BUFFERED = 512;

const text = (value: unknown) => (typeof value === "string" ? value : "");

const inPieces = (result: unknown) =>
  (result as { in_pieces?: unknown } | null | undefined)?.in_pieces === true;

export function randomRequestId(): string {
  const bytes = new Uint8Array(18);
  crypto.getRandomValues(bytes);
  let out = "req_";
  for (const byte of bytes) out += byte.toString(16).padStart(2, "0");
  return out;
}

/** Asks the owner's computers for things over the connection to the server. */
export function createHostConnection(port: HostConnectionPort): HostConnection {
  const pending = new Map<string, Waiting>();
  const streams = new Map<string, Stream>();
  let generation = 0;

  const release = (streamId: string, stream: Stream) => {
    if (streams.get(streamId) !== stream) return false;
    streams.delete(streamId);
    if (stream.gapTimer !== undefined) clearTimeout(stream.gapTimer);
    if (stream.answerTimer !== undefined) clearTimeout(stream.answerTimer);
    stream.buffered.clear();
    return true;
  };

  const hangUp = (streamId: string, stream: Stream) => {
    if (!release(streamId, stream)) return false;
    port.send({ type: "host.stream_close", stream_id: streamId });
    return true;
  };

  const lose = (streamId: string, stream: Stream) => {
    if (hangUp(streamId, stream)) stream.onClose?.("sequence_gap");
  };

  const awaitAnswer = (streamId: string, stream: Stream) => {
    if (stream.answerTimer !== undefined) clearTimeout(stream.answerTimer);
    stream.answerTimer = setTimeout(() => lose(streamId, stream), REQUEST_TIMEOUT_MS);
  };

  const deliver = (streamId: string, stream: Stream, data: unknown) => {
    stream.nextSeq += 1;
    if (stream.answerTimer !== undefined) awaitAnswer(streamId, stream);
    const piece = pieceOf(data);
    if (!piece) return stream.onData(data);
    const whole = stream.pieces.add(piece);
    if (whole === "broken") lose(streamId, stream);
    else if (whole) stream.onData(whole.value);
  };

  const deliverOrdered = (streamId: string, stream: Stream, seq: number, data: unknown) => {
    // A missing first packet never reaches the terminal's snapshot reader.
    // Bound the reorder queue and force a fresh attachment on a permanent gap.
    if (!Number.isSafeInteger(seq) || seq < 1 || seq - stream.nextSeq > MOST_BUFFERED)
      return lose(streamId, stream);
    if (seq < stream.nextSeq) return;
    if (seq > stream.nextSeq) {
      stream.buffered.set(seq, data);
      stream.gapTimer ??= setTimeout(() => lose(streamId, stream), GAP_TIMEOUT_MS);
      return;
    }
    deliver(streamId, stream, data);
    while (stream.buffered.has(stream.nextSeq)) {
      const next = stream.buffered.get(stream.nextSeq);
      stream.buffered.delete(stream.nextSeq);
      deliver(streamId, stream, next);
    }
    if (!stream.buffered.size && stream.gapTimer !== undefined) {
      clearTimeout(stream.gapTimer);
      stream.gapTimer = undefined;
    }
  };

  const settle = (requestId: string): Waiting | undefined => {
    const waiting = pending.get(requestId);
    if (!waiting) return undefined;
    pending.delete(requestId);
    clearTimeout(waiting.timer);
    return waiting;
  };

  const answered = (requestId: string, message: Record<string, unknown>) => {
    const waiting = settle(requestId);
    if (!waiting) return;
    if (message.ok !== true) {
      const failure = message.error as { code?: string; message?: string } | undefined;
      waiting.reject(
        new Refused(failure?.message || failure?.code || "Remote request failed.", failure?.code),
      );
      return;
    }
    const streamId = text(message.stream_id) || undefined;
    const split = inPieces(message.result);
    if (!streamId || !(waiting.handlers || split)) {
      waiting.resolve({ result: message.result, streamId });
      return;
    }
    if (streams.has(streamId)) {
      waiting.reject(new Error("That host stream is already open."));
      return;
    }
    // Register immediately, before a queued initial redraw can arrive.
    const { handlers } = waiting;
    const stream: Stream = {
      nextSeq: 1,
      buffered: new Map(),
      pieces: new PieceReader(),
      onData: (data) => handlers?.onData(data),
      onClose: handlers?.onClose,
    };
    streams.set(streamId, stream);
    if (!split) {
      waiting.resolve({ result: message.result, streamId });
      return;
    }
    // The result itself is the first thing on the stream, and events come after it.
    const events = { onData: stream.onData, onClose: stream.onClose };
    awaitAnswer(streamId, stream);
    stream.onData = (result) => {
      if (stream.answerTimer !== undefined) clearTimeout(stream.answerTimer);
      Object.assign(stream, events, { answerTimer: undefined });
      waiting.resolve({ result, streamId });
    };
    stream.onClose = () => waiting.reject(new Error("The computer stopped before it answered."));
  };

  const receive = (message: Record<string, unknown>) => {
    const streamId = text(message.stream_id);
    const stream = streams.get(streamId);
    switch (message.type) {
      case "host.answer":
        return answered(text(message.request_id), message);
      case "host.unavailable": {
        const words =
          message.reason === "asleep"
            ? "That device is asleep."
            : message.reason === "off"
              ? "Remote control is off on that device."
              : "That device is not reachable right now.";
        settle(text(message.request_id))?.reject(new Refused(words, "unavailable"));
        return;
      }
      case "host.stream": {
        if (!stream) return;
        const seq = typeof message.seq === "number" ? message.seq : stream.nextSeq;
        deliverOrdered(streamId, stream, seq, message.data);
        return;
      }
      case "host.stream_close":
        if (stream && release(streamId, stream)) stream.onClose?.(text(message.reason) || "closed");
    }
  };

  const ask = async (
    targetDeviceId: string,
    op: string,
    args: Record<string, unknown>,
    handlers?: HostStreamHandlers<unknown>,
  ): Promise<Answer> => {
    const asked = generation;
    const requestId = randomRequestId();
    const proof = await port.sign({
      requestId,
      targetDeviceId,
      op,
      args: canonicalJsonStringify(args),
    });
    if (asked !== generation) throw new Error("The connection changed. Try again.");
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        pending.delete(requestId);
        reject(new Refused("That device did not answer in time.", "no_answer"));
      }, REQUEST_TIMEOUT_MS);
      pending.set(requestId, { resolve, reject, timer, handlers });
      const sent = port.send({
        type: "host.request",
        request_id: requestId,
        target_device_id: targetDeviceId,
        op,
        args: canonicalizeJsonValue(args),
        proof,
      });
      if (!sent)
        settle(requestId)?.reject(
          new Refused("Misty is not connected to the server right now.", "unavailable"),
        );
    });
  };

  return {
    receive,
    request: async <T>(targetDeviceId: string, op: string, args: Record<string, unknown> = {}) =>
      (await ask(targetDeviceId, op, args)).result as T,
    stream: async <TInitial, TEvent>(
      targetDeviceId: string,
      op: string,
      args: Record<string, unknown>,
      handlers: HostStreamHandlers<TEvent>,
    ): Promise<HostStreamHandle<TInitial>> => {
      const { result, streamId } = await ask(
        targetDeviceId,
        op,
        args,
        handlers as HostStreamHandlers<unknown>,
      );
      const stream = streamId ? streams.get(streamId) : undefined;
      if (!streamId || !stream)
        throw new Refused("The host did not open a stream for this request.", "no_stream");
      return {
        initial: result as TInitial,
        streamId,
        close: () => void hangUp(streamId, stream),
      };
    },
    disconnect: (reason) => {
      generation++;
      const message = reason === "signed_out" ? "Signed out." : "The computer disconnected.";
      for (const requestId of [...pending.keys()])
        settle(requestId)?.reject(new Refused(message, "unavailable"));
      const closing = [...streams];
      for (const [id, stream] of closing) release(id, stream);
      for (const [, stream] of closing) stream.onClose?.(reason);
    },
  };
}
