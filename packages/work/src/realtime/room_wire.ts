/** What a file's live room is asked for. A document's room merges edits, an office file's only passes them on. */
export type RoomOptions = { file: string; gc?: boolean; mode?: "oplog" };

const roomSchemes = new Set(["https:", "http:", "wss:", "ws:"]);

/** Where the server says its rooms are, or null when it says nothing usable. */
export function roomAddressIn(value: unknown): string | null {
  if (typeof value !== "object" || value === null) return null;
  const said = (value as { collab_url?: unknown }).collab_url;
  if (typeof said !== "string" || !said.trim()) return null;
  try {
    const url = new URL(said.trim());
    if (!roomSchemes.has(url.protocol) || url.username || url.password) return null;
    return url.toString().replace(/\/+$/, "");
  } catch {
    return null;
  }
}

/** The address a room's socket opens, from the API's own or the one the server gave for rooms. */
export function roomSocketUrl(address: string): string {
  const url = new URL(address.trim());
  const path = url.pathname.replace(/\/+$/, "").replace(/\/v1(\/collab.*)?$/, "");
  return `${url.protocol.replace(/^http/, "ws")}//${url.host}${path}/v1/collab`;
}

export const openRoomMessage = (
  spaceId: string,
  options: RoomOptions,
  token: string,
): Record<string, unknown> => ({
  type: "open",
  v: 1,
  space: spaceId,
  key: `file:${options.file}`,
  options,
  token,
  client: "misty",
});

export const roomCloses = { lost: 1006, unauthorized: 4001, moved: 4010, reauth: 4014 } as const;
/** After these, joining again would only be refused again. */
export const finalRoomCloses: ReadonlySet<number> = new Set([
  4000, 4001, 4003, 4004, 4006, 4011, 4012, 4013,
]);

const awarenessFrame = 1;
/** Asks the room who is in it. */
export const askWhoIsIn = () => new Uint8Array([3]);
export const asksWhoIsIn = (frame: Uint8Array) => frame[0] === 3;

const encoder = () => {
  const bytes: number[] = [];
  const number = (value: number) => {
    let left = value;
    while (left > 0x7f) {
      bytes.push((left % 0x80) | 0x80);
      left = Math.floor(left / 0x80);
    }
    bytes.push(left);
  };
  const block = (part: Uint8Array) => {
    number(part.length);
    for (const byte of part) bytes.push(byte);
  };
  return { number, block, done: () => new Uint8Array(bytes) };
};

function decoder(bytes: Uint8Array) {
  let at = 0;
  const number = () => {
    let value = 0;
    let scale = 1;
    for (;;) {
      const byte = bytes[at++];
      if (byte === undefined) throw new Error("The room sent something unreadable.");
      value += (byte & 0x7f) * scale;
      if (byte < 0x80) return value;
      scale *= 0x80;
    }
  };
  const block = () => {
    const length = number();
    if (at + length > bytes.length) throw new Error("The room sent something unreadable.");
    at += length;
    return bytes.subarray(at - length, at);
  };
  return { number, block };
}

/** Says how one client is, as Yjs's awareness protocol writes it. `null` says that it left. */
export function awarenessOf(client: number, clock: number, state: unknown): Uint8Array {
  const update = encoder();
  update.number(1);
  update.number(client);
  update.number(clock);
  update.block(new TextEncoder().encode(JSON.stringify(state)));
  const frame = encoder();
  frame.number(awarenessFrame);
  frame.block(update.done());
  return frame.done();
}

/** Takes in what the room says about who is in it. Answers whether that changed anything. */
export function readAwareness(
  frame: Uint8Array,
  states: Map<number, unknown>,
  clocks: Map<number, number>,
): boolean {
  if (frame[0] !== awarenessFrame) return false;
  try {
    const outer = decoder(frame);
    outer.number();
    const update = decoder(outer.block());
    let changed = false;
    for (let left = update.number(); left > 0; left--) {
      const client = update.number();
      const clock = update.number();
      const state: unknown = JSON.parse(new TextDecoder().decode(update.block()));
      const known = clocks.get(client) ?? -1;
      // A client that leaves says so with the clock it already had.
      if (clock < known || (clock === known && !(state === null && states.has(client)))) continue;
      clocks.set(client, clock);
      if (state === null) states.delete(client);
      else states.set(client, state);
      changed = true;
    }
    return changed;
  } catch {
    return false;
  }
}
