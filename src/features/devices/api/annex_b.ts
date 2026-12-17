// Android screenrecord writes an unframed Annex B pipe. Reassemble the config
// and access units that Orca's scrcpy transport would otherwise deliver.
const MAX_FRAME = 4 * 1024 * 1024;
const MAX_PARAMETER = 8192;

function invalid(): never {
  throw new Error("Invalid emulator video.");
}

export type AccessUnit = { codec: string; key: boolean; data: Uint8Array<ArrayBuffer> };

export function annexB(emit: (unit: AccessUnit) => void) {
  let tail = new Uint8Array(65536);
  let used = 0;
  let sps: Uint8Array | undefined;
  let pps: Uint8Array | undefined;
  let slices: Uint8Array[] = [];
  let size = 0;
  let key = false;

  function emitPicture() {
    if (!slices.length) return;
    if (!sps || !pps) invalid();
    const codec =
      "avc1." +
      Array.from(sps.subarray(1, 4), (byte) => byte.toString(16).padStart(2, "0")).join("");
    const parts = key ? [sps, pps, ...slices] : slices;
    const bytes = parts.reduce((n, part) => n + part.length + 4, 0);
    if (bytes > MAX_FRAME) invalid();
    const data = new Uint8Array(bytes);
    let offset = 0;
    for (const part of parts) {
      data[offset + 3] = 1;
      data.set(part, offset + 4);
      offset += part.length + 4;
    }
    slices = [];
    size = 0;
    emit({ key, codec, data });
  }

  function nal(end: number) {
    if (!end) return;
    const kind = tail[0] & 31;
    if (tail[0] & 128 || !kind || kind > 12) invalid();
    if (kind === 1 || kind === 5) {
      if (end < 2) invalid();
      // first_mb_in_slice is Exp-Golomb coded. A leading one is macroblock
      // zero, starting a picture. Keep subsequent slices in the same chunk.
      if (tail[1] & 128) emitPicture();
      if (!slices.length) {
        if (!(tail[1] & 128)) invalid();
        key = kind === 5;
      }
      size += end;
      if (size > MAX_FRAME || slices.length >= 256 || key !== (kind === 5)) invalid();
      slices.push(tail.slice(0, end));
      return;
    }
    emitPicture();
    if (kind === 7 || kind === 8) {
      if (end > MAX_PARAMETER || end < (kind === 7 ? 4 : 2)) invalid();
      if (kind === 7) sps = tail.slice(0, end);
      else pps = tail.slice(0, end);
    }
  }

  let started = false;
  return {
    push(chunk: Uint8Array) {
      if (!chunk.length || chunk.length > 65536) invalid();
      for (const byte of chunk) {
        if (byte === 1 && used >= 2 && !tail[used - 1] && !tail[used - 2]) {
          while (used && !tail[used - 1]) used--;
          if (used && !started) invalid();
          nal(used);
          used = 0;
          started = true;
          continue;
        }
        if ((!started && byte) || used >= MAX_FRAME) invalid();
        if (used >= tail.length) {
          const next = new Uint8Array(tail.length * 2);
          next.set(tail);
          tail = next;
        }
        tail[used++] = byte;
      }
    },
    // A static display may finish with the last slice and no next marker.
    drain() {
      if (started && used) {
        nal(used);
        used = 0;
        started = false;
      }
      emitPicture();
    },
  };
}
