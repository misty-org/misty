import { openRoomMessage, roomAddressIn, roomCloses, roomSocketUrl, type RoomOptions } from "@misty/work/realtime/room_wire";
import { currentApiBase, server, ServerError } from "./server";

/** What a file's live room says. It is over after `closed`. */
export type RoomEvents = {
  /** The room let this phone in, and says as what. */
  opened: (message: Record<string, unknown>) => void;
  text: (message: Record<string, unknown>) => void;
  frame: (bytes: Uint8Array) => void;
  closed: (code: number, reason: string) => void;
};
export type RoomLink = {
  sendFrame: (bytes: Uint8Array) => void;
  sendText: (message: Record<string, unknown>) => void;
  leave: () => void;
};

/** Where each server's rooms are, once it said so. */
const addresses = new Map<string, string>();
async function roomAddress() {
  const base = currentApiBase();
  const known = addresses.get(base);
  if (known) return known;
  const found = roomAddressIn(await server<unknown>("/health")) ?? base;
  addresses.set(base, found);
  return found;
}

const parsed = (text: string) => {
  try {
    const value: unknown = JSON.parse(text);
    return typeof value === "object" && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null;
  } catch {
    return null;
  }
};

/**
 * Joins the live room of a file. This is the only place that opens a socket for one. The room is let
 * in with a ticket that is good for a minute, so the sign-in itself never goes to it.
 */
export function joinRoom(spaceId: string, options: RoomOptions, events: RoomEvents, address?: string): RoomLink {
  let socket: WebSocket | undefined;
  let left = false;
  let inside = false;
  let renewed = false;
  const over = (code: number, reason: string) => {
    if (left) return;
    left = true;
    events.closed(code, reason);
  };
  const start = async () => {
    try {
      const [where, { ticket }] = await Promise.all([address ?? roomAddress(), server<{ ticket: string }>("/rooms/tickets", { method: "POST" })]);
      if (left) return;
      const made = new WebSocket(roomSocketUrl(where));
      socket = made;
      made.binaryType = "arraybuffer";
      made.onopen = () => made.send(JSON.stringify(openRoomMessage(spaceId, options, ticket)));
      made.onmessage = ({ data }: { data?: unknown }) => {
        if (left || socket !== made) return;
        if (data instanceof ArrayBuffer) return events.frame(new Uint8Array(data));
        const message = typeof data === "string" ? parsed(data) : null;
        if (!message) return;
        if (inside || message.type !== "opened") return events.text(message);
        inside = true;
        events.opened(message);
      };
      made.onclose = ({ code, reason }) => {
        if (left || socket !== made) return;
        // A ticket can run out on its way. One new one is worth trying.
        if (code === roomCloses.unauthorized && !inside && !renewed) {
          renewed = true;
          return void start();
        }
        over(code || roomCloses.lost, reason ?? "");
      };
    } catch (reason) {
      const refused = reason instanceof ServerError && (reason.status === 401 || reason.status === 403);
      over(refused ? roomCloses.unauthorized : roomCloses.lost, reason instanceof Error ? reason.message : "");
    }
  };
  void start();
  const open = () => !left && inside && socket?.readyState === 1;
  return {
    sendFrame: (bytes) => {
      // A view of a larger buffer would send all of it.
      if (open()) socket!.send(bytes.slice().buffer as ArrayBuffer);
    },
    sendText: (message) => {
      if (open()) socket!.send(JSON.stringify(message));
    },
    leave: () => {
      if (left) return;
      left = true;
      socket?.close(1000);
    },
  };
}
