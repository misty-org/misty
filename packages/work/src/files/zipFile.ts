/** What can be downloaded together as one ZIP. */
export const libraryExportLimit = { count: 100, bytes: 32 * 1024 * 1024 };

/** A flat name every computer can write, and that no other file in the same ZIP has. */
export function zipEntryName(raw: string, taken: Set<string>) {
  // Flat portable file names. No hidden entries, absolute paths, device
  // aliases, bidi controls, separators or collisions on case-folding volumes.
  const name =
    Array.from(
      raw
        .normalize("NFKC")
        .replace(/[<>:"/\\|?*\p{Cc}\p{Cf}]/gu, "_")
        .replace(/^[.\s]+|[.\s]+$/g, ""),
    )
      .slice(0, 56)
      .join("")
      .replace(/[.\s]+$/g, "") || "File";
  const dot = name.lastIndexOf(".");
  const ext = dot > 0 ? name.slice(dot) : "";
  const base = dot > 0 ? name.slice(0, dot) : name;
  const stem = /^(?:com[0-9]|lpt[0-9]|con|prn|aux|nul|clock\$)(?:\s*\.|\s*$)/i.test(name)
    ? "_" + base
    : base;
  let label = stem + ext;
  for (let i = 2; taken.has(label.toLowerCase()); i++) label = stem + " (" + i + ")" + ext;
  taken.add(label.toLowerCase());
  return label;
}

const table = Array.from({ length: 256 }, (_, start) => {
  let value = start;
  for (let bit = 0; bit < 8; bit++) value = value & 1 ? (value >>> 1) ^ 0xedb88320 : value >>> 1;
  return value >>> 0;
});

function checksum(bytes: Uint8Array): number {
  let value = 0xffffffff;
  for (const byte of bytes) value = (value >>> 8) ^ table[(value ^ byte) & 0xff]!;
  return (value ^ 0xffffffff) >>> 0;
}

/** Packs files into one ZIP as they are, without squeezing them, which Misty's files already are. */
export function zipFile(
  files: readonly { name: string; bytes: Uint8Array }[],
  now = new Date(),
): Uint8Array<ArrayBuffer> {
  const day = ((now.getFullYear() - 1980) << 9) | ((now.getMonth() + 1) << 5) | now.getDate();
  const time = (now.getHours() << 11) | (now.getMinutes() << 5) | (now.getSeconds() >> 1);
  const named = files.map(({ name, bytes }) => ({
    name: new TextEncoder().encode(name),
    bytes,
    sum: checksum(bytes),
  }));
  const size = named.reduce(
    (total, { name, bytes }) => total + 76 + name.length * 2 + bytes.length,
    22,
  );
  const out = new Uint8Array(new ArrayBuffer(size));
  const view = new DataView(out.buffer);
  let at = 0;
  const short = (value: number) => {
    view.setUint16(at, value, true);
    at += 2;
  };
  const long = (value: number) => {
    view.setUint32(at, value, true);
    at += 4;
  };
  const put = (bytes: Uint8Array) => {
    out.set(bytes, at);
    at += bytes.length;
  };
  /** The part that a file's own header and the list at the end share. */
  const facts = ({ name, bytes, sum }: (typeof named)[number]) => {
    short(20);
    short(0x0800); // Names are UTF-8.
    short(0); // Stored as it is.
    short(time);
    short(day);
    long(sum);
    long(bytes.length);
    long(bytes.length);
    short(name.length);
    short(0);
  };
  const starts = named.map((file) => {
    const start = at;
    long(0x04034b50);
    facts(file);
    put(file.name);
    put(file.bytes);
    return start;
  });
  const list = at;
  named.forEach((file, index) => {
    long(0x02014b50);
    short(20);
    facts(file);
    short(0);
    short(0);
    short(0);
    long(0);
    long(starts[index]!);
    put(file.name);
  });
  const listed = at - list;
  long(0x06054b50);
  short(0);
  short(0);
  short(named.length);
  short(named.length);
  long(listed);
  long(list);
  short(0);
  return out;
}
