// Adapted to the output grammar of Herdr fc0f99a5, kitty_graphics.rs::write_kitty_data,
// encode_display_placement, encode_delete_placement, and client/frame_output.rs.
// A receiver for the local client's inline, quiet output only. There is no input,
// path, clipboard, shared-memory or URL interface.
export const imagePixels = 2_097_152;
const maxBytes = imagePixels * 4;
const chunkBytes = 3072;
const maxPacket = 4096 + 256;
const escape = "\x1b";
const apc = new RegExp(escape + "_|\x9f", "g");
const end = new RegExp(escape + "\\\\|\x9c", "g");
const alternate = new RegExp(escape + "(?:\\[\\?(?:1049|1047|47)[hl]|c)", "g");
const cursor = new RegExp(escape + "\\[([1-9]\\d{0,2});([1-9]\\d{0,2})H$");
const upload = /^a=t,t=d,f=(24|32|100),s=(\d{1,4}),v=(\d{1,4}),i=(\d{1,10}),q=2,m=([01])$/;
const place =
  /^a=p,i=(\d{1,10}),p=(\d{1,10}),c=(\d{1,3}),r=(\d{1,3}),z=(-?\d{1,10}),C=1,q=2(?:,x=(\d{1,4}))?(?:,y=(\d{1,4}))?(?:,w=(\d{1,4}))?(?:,h=(\d{1,4}))?(?:,X=(\d{1,3}))?(?:,Y=(\d{1,3}))?$/;
const remove = /^a=d,d=([Ii]),i=(\d{1,10})(?:,p=(\d{1,10}))?,q=2$/;

export type ImageHeader = { id: number; width: number; height: number; format: number };
export type Placement = {
  id: number;
  key: number;
  col: number;
  row: number;
  cols: number;
  rows: number;
  z: number;
  x: number;
  y: number;
  w: number;
  h: number;
  offsetX: number;
  offsetY: number;
};

interface Display {
  clear(): void;
  upload(header: ImageHeader, bytes: Uint8Array<ArrayBuffer>): void;
  place(p: Placement): void;
  remove(id: number, key?: number): void;
}

function transfer(header: ImageHeader) {
  const { width, height, format } = header;
  if (!width || !height || width > 4096 || height > 4096 || width * height > imagePixels) return;
  const expected = format === 100 ? 0 : width * height * (format / 8);
  const chunks: string[] = [];
  let bytes = 0;
  return (encoded: string, more: boolean, display: Display) => {
    if (!/^[a-zA-Z0-9+/]+={0,2}$/.test(encoded) || encoded.length % 4 || encoded.length > 4096)
      return false;
    let part: string;
    try {
      part = atob(encoded);
    } catch {
      return false;
    }
    bytes += part.length;
    if (bytes > (expected || maxBytes) || (more && part.length !== chunkBytes)) return false;
    chunks.push(part);
    if (more) return bytes < (expected || maxBytes);
    if (expected && bytes !== expected) return false;
    const pixels = new Uint8Array(bytes);
    let offset = 0;
    for (const chunk of chunks)
      for (let i = 0; i < chunk.length; i++) pixels[offset++] = chunk.charCodeAt(i);
    display.upload(header, pixels);
    return false;
  };
}

export function herdrGraphicsStream(display: Display) {
  let pending: ReturnType<typeof transfer>;
  let packet: string | undefined;
  let overflow = false;
  let trailingEscape = "";
  let tail = "";
  let active = false;
  const clear = () => {
    pending = undefined;
    packet = undefined;
    trailingEscape = "";
    tail = "";
    overflow = active = false;
    display.clear();
  };
  const text = (value: string) => {
    if (!value) return;
    // Only the alternate buffer belongs to the TUI. The cursor address is
    // explicit immediately before every placement, including clipped pieces.
    const combined = tail + value;
    alternate.lastIndex = 0;
    for (let match; (match = alternate.exec(combined));) {
      if (alternate.lastIndex <= tail.length) continue;
      display.clear();
      pending = undefined;
      active = match[0].endsWith("h");
    }
    tail = combined.slice(-12);
    if (pending) pending = undefined;
  };
  const dispatch = (body: string) => {
    const current = pending;
    pending = undefined;
    if (!active || !body.startsWith("G")) return;
    const split = body.indexOf(";");
    if (split < 2 || split > 256) return;
    const fields = body.slice(1, split);
    const data = body.slice(split + 1);
    if (fields === "m=0" || fields === "m=1") {
      if (current?.(data, fields === "m=1", display)) pending = current;
      return;
    }
    const first = upload.exec(fields);
    if (first) {
      const [, format, width, height, id, more] = first.map(Number);
      if (!id || id > 0xffffffff) return;
      const next = transfer({ format, width, height, id });
      if (next?.(data, more === 1, display)) pending = next;
      return;
    }
    if (data) return;
    const deletion = remove.exec(fields);
    if (deletion) {
      if (deletion[1] === "I" && !deletion[3]) display.remove(Number(deletion[2]));
      if (deletion[1] === "i" && deletion[3])
        display.remove(Number(deletion[2]), Number(deletion[3]));
      return;
    }
    const origin = cursor.exec(tail);
    const controls = origin && place.exec(fields);
    if (!controls) return;
    const [, id, key, cols, rows, z, x, y, w, h, offsetX, offsetY] = controls.map((v) =>
      Number(v || 0),
    );
    const col = Number(origin[2]) - 1;
    const row = Number(origin[1]) - 1;
    if (
      !id ||
      !key ||
      id > 0xffffffff ||
      key > 0xffffffff ||
      z < -2147483648 ||
      z > 2147483647 ||
      !cols ||
      !rows ||
      col + cols > 500 ||
      row + rows > 250
    )
      return;
    display.place({ id, key, col, row, cols, rows, z, x, y, w, h, offsetX, offsetY });
  };

  return {
    clear,
    // Keep only a single possibly split escape and one short APC packet.
    // Discard oversized/unknown APC through ST, including any embedded input
    // queries. A fixed inert APC separates the surrounding xterm sequences.
    filter(data: string) {
      const stream = trailingEscape + data;
      trailingEscape = "";
      const output: string[] = [];
      let index = 0;
      while (index < stream.length) {
        const marker = packet === undefined ? apc : end;
        marker.lastIndex = index;
        const match = marker.exec(stream);
        const limit = match?.index ?? stream.length - Number(stream.endsWith(escape));
        const value = stream.slice(index, limit);
        if (packet === undefined) {
          text(value);
          output.push(value);
          if (match) packet = "";
        } else {
          if (value.length > maxPacket - packet.length) overflow = true;
          if (!overflow) packet += value;
          if (match) {
            dispatch(overflow ? "" : packet);
            output.push("\x1b_\x1b\\");
            packet = undefined;
            overflow = false;
            tail = "";
          }
        }
        if (!match) {
          trailingEscape = stream.slice(limit);
          break;
        }
        index = marker.lastIndex;
      }
      return output.join("");
    },
  };
}
