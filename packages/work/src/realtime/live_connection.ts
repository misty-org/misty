import type { LiveMessage, SpaceEvent } from "./live_types";

/** The part of a WebSocket this uses. */
export interface LiveSocket {
  readonly readyState: number;
  onopen: ((event: never) => void) | null;
  onmessage: ((event: never) => void) | null;
  onclose: ((event: never) => void) | null;
  onerror: ((event: never) => void) | null;
  send: (text: string) => void;
  close: () => void;
}

export type LiveState = "off" | "connecting" | "connected" | "waiting";

export interface LivePort {
  /** The address of the server's API, such as `https://api.example.com/v1`. */
  base: () => string;
  /** Asks for a ticket that opens one connection, and says from which event on it should tell. */
  ticket: (after: number) => Promise<string>;
  open: (url: string) => LiveSocket;
  /** The last event this device has read. It is kept between starts. */
  cursor: { read: () => number; keep: (id: number) => void };
  /** How long to stay away after the server refused, in milliseconds. */
  waitAfter?: (reason: unknown) => number;
}

export interface LiveListeners {
  onState?: (state: LiveState) => void;
  /** `replayed` is true for what happened while nobody listened. */
  onEvent: (event: SpaceEvent, replayed: boolean) => void;
  /** More was missed than the server keeps, so everything shown has to be read again. */
  onMissed: () => void;
  /** Everything else, such as who is typing and what a computer answers. */
  onMessage: (message: Record<string, unknown>) => void;
  /** The connection ended, and what was open on it with it. */
  onLost: () => void;
}

export interface LiveConnection {
  start: () => void;
  stop: () => void;
  send: (message: Record<string, unknown>) => boolean;
  /** Makes sure the connection still works, as after the device slept. */
  wake: () => void;
  state: () => LiveState;
}

const OPEN = 1;
const OPEN_TIMEOUT_MS = 12_000;
const PONG_TIMEOUT_MS = 6_000;
/** The server's own pings can't be seen here, so a quiet connection is asked. */
const QUIET_MS = 45_000;
const STABLE_MS = 30_000;
const LONGEST_WAIT_MS = 30_000;
const SEEN_KEPT = 1_000;

/** Where a ticket is used. */
export function liveAddress(base: string, ticket: string): string {
  const [, secure, rest = ""] = /^http(s?):\/\/(.+?)\/*$/.exec(base) ?? [];
  if (secure === undefined) throw new Error("That isn't a server's address.");
  return `ws${secure}://${rest}/realtime?ticket=${encodeURIComponent(ticket)}`;
}

/** Keeps one connection to the server open while it is wanted, and tells each event once. */
export function createLiveConnection(port: LivePort, listeners: LiveListeners): LiveConnection {
  let state: LiveState = "off";
  let socket: LiveSocket | null = null;
  /** Counts the starts and stops, so nothing of an earlier one is listened to. */
  let turn = 0;
  let failures = 0;
  let openedAt = 0;
  let heardAt = 0;
  let retry: ReturnType<typeof setTimeout> | undefined;
  let opening: ReturnType<typeof setTimeout> | undefined;
  let quiet: ReturnType<typeof setInterval> | undefined;
  let probe: ReturnType<typeof setTimeout> | undefined;
  let seen = new Set<number>();

  const become = (next: LiveState) => {
    if (state === next) return;
    state = next;
    listeners.onState?.(next);
  };

  const clearTimers = () => {
    clearTimeout(retry);
    clearTimeout(opening);
    clearTimeout(probe);
    clearInterval(quiet);
    retry = opening = quiet = probe = undefined;
  };

  /** Events can come twice, once live and once in a replay, and not always in order. */
  const tell = (event: SpaceEvent, replayed: boolean) => {
    if (!Number.isSafeInteger(event?.id) || seen.has(event.id)) return;
    seen.add(event.id);
    if (seen.size > SEEN_KEPT) seen = new Set([...seen].slice(-SEEN_KEPT / 2));
    if (event.id > port.cursor.read()) port.cursor.keep(event.id);
    listeners.onEvent(event, replayed);
  };

  const hear = (text: string) => {
    let message: LiveMessage;
    try {
      message = JSON.parse(text) as LiveMessage;
    } catch {
      return;
    }
    switch (message.type) {
      case "replay": {
        for (const event of message.events ?? []) tell(event, true);
        if (!message.resync_required) return;
        if (typeof message.newest_event_id === "number") port.cursor.keep(message.newest_event_id);
        return listeners.onMissed();
      }
      case "event":
        return tell(message.event, false);
      default:
        return listeners.onMessage(message as Record<string, unknown>);
    }
  };

  const again = (after = 0) => {
    clearTimers();
    become("waiting");
    const longest = Math.min(LONGEST_WAIT_MS, 1_000 * 2 ** Math.min(failures++, 5));
    retry = setTimeout(connect, Math.max(after, longest / 2 + Math.random() * (longest / 2)));
  };

  const lose = (lost: LiveSocket) => {
    if (socket !== lost) return;
    socket = null;
    lost.onopen = lost.onmessage = lost.onclose = lost.onerror = null;
    try {
      lost.close();
    } catch {
      // It was closed already.
    }
    if (openedAt && Date.now() - openedAt >= STABLE_MS) failures = 0;
    const was = openedAt;
    openedAt = 0;
    if (was) listeners.onLost();
  };

  const ask = (open: LiveSocket) => {
    if (probe) return;
    const asked = Date.now();
    try {
      open.send('{"type":"ping"}');
    } catch {
      lose(open);
      return again();
    }
    probe = setTimeout(() => {
      probe = undefined;
      if (socket !== open || heardAt >= asked) return;
      lose(open);
      again();
    }, PONG_TIMEOUT_MS);
  };

  function connect() {
    clearTimers();
    const mine = turn;
    become("connecting");
    port.ticket(port.cursor.read()).then(
      (ticket) => {
        if (mine !== turn || socket) return;
        const next = port.open(liveAddress(port.base(), ticket));
        socket = next;
        opening = setTimeout(() => {
          lose(next);
          again();
        }, OPEN_TIMEOUT_MS);
        next.onopen = () => {
          if (socket !== next) return;
          clearTimeout(opening);
          openedAt = heardAt = Date.now();
          quiet = setInterval(() => {
            if (Date.now() - heardAt >= QUIET_MS) ask(next);
          }, QUIET_MS / 3);
          become("connected");
        };
        next.onmessage = (event: { data?: unknown }) => {
          if (socket !== next) return;
          heardAt = Date.now();
          hear(String(event.data));
        };
        next.onclose = next.onerror = () => {
          if (socket !== next) return;
          lose(next);
          again();
        };
      },
      (reason: unknown) => {
        if (mine === turn) again(port.waitAfter?.(reason));
      },
    );
  }

  return {
    state: () => state,
    start: () => {
      if (state !== "off") return;
      turn++;
      failures = 0;
      connect();
    },
    stop: () => {
      turn++;
      clearTimers();
      if (socket) lose(socket);
      seen.clear();
      become("off");
    },
    wake: () => {
      if (state === "waiting") {
        failures = 0;
        connect();
      } else if (state === "connected" && socket) ask(socket);
    },
    send: (message) => {
      if (!openedAt || socket?.readyState !== OPEN) return false;
      try {
        socket.send(JSON.stringify(message));
        return true;
      } catch {
        return false;
      }
    },
  };
}
