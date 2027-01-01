import { native } from "./native.ts";

export type Bytes = string | ArrayBuffer | ArrayBufferView | number[] | undefined | null;

export function toBytes(value: unknown): Uint8Array {
  if (value === undefined || value === null) return new Uint8Array();
  if (typeof value === "string") return native.utf8Encode(value);
  if (value instanceof ArrayBuffer) return new Uint8Array(value);
  if (ArrayBuffer.isView(value))
    return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
  if (Array.isArray(value)) return Uint8Array.from(value as number[]);
  return native.utf8Encode(String(value));
}

export function join(parts: readonly Uint8Array[]): Uint8Array {
  const all = new Uint8Array(parts.reduce((size, part) => size + part.length, 0));
  let at = 0;
  for (const part of parts) {
    all.set(part, at);
    at += part.length;
  }
  return all;
}

const hex = (bytes: Uint8Array) =>
  Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const latin = (bytes: Uint8Array) => {
  let text = "";
  for (let at = 0; at < bytes.length; at += 8192)
    text += String.fromCharCode(...bytes.subarray(at, at + 8192));
  return text;
};
const fromLatin = (text: string) => Uint8Array.from(text, (char) => char.charCodeAt(0) & 255);

function read(text: string, encoding = "utf8"): Uint8Array {
  if (encoding === "base64" || encoding === "base64url") return native.base64Decode(text);
  if (encoding === "hex")
    return Uint8Array.from(text.match(/[\da-f]{2}/gi) ?? [], (pair) => Number.parseInt(pair, 16));
  if (encoding === "latin1" || encoding === "binary" || encoding === "ascii")
    return fromLatin(text);
  return native.utf8Encode(text);
}

/** The parts of Node's Buffer that the services' own code uses. */
export class Buffer extends Uint8Array {
  static override from(value: unknown, encoding?: unknown): Buffer {
    const bytes =
      typeof value === "string" ? read(value, encoding as string | undefined) : toBytes(value);
    const made = new Buffer(bytes.length);
    made.set(bytes);
    return made;
  }
  static alloc(size: number, value = 0): Buffer {
    const made = new Buffer(size);
    made.fill(value);
    return made;
  }
  static concat(parts: readonly Uint8Array[]): Buffer {
    return Buffer.from(join(parts));
  }
  static isBuffer(value: unknown): boolean {
    return value instanceof Buffer;
  }
  static byteLength(value: unknown, encoding?: string): number {
    return typeof value === "string" ? read(value, encoding).length : toBytes(value).length;
  }
  override toString(encoding = "utf8"): string {
    if (encoding === "hex") return hex(this);
    if (encoding === "base64") return native.base64Encode(this);
    if (encoding === "base64url")
      return native.base64Encode(this).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
    if (encoding === "latin1" || encoding === "binary" || encoding === "ascii") return latin(this);
    return native.utf8Decode(this);
  }
  equals(other: Uint8Array): boolean {
    return this.length === other.length && this.every((byte, at) => byte === other[at]);
  }
  toJSON() {
    return { type: "Buffer", data: Array.from(this) };
  }
}

export class TextEncoder {
  readonly encoding = "utf-8";
  encode(text = ""): Uint8Array {
    return native.utf8Encode(String(text));
  }
}

export class TextDecoder {
  readonly encoding: string;
  constructor(encoding = "utf-8") {
    this.encoding = encoding.toLowerCase();
  }
  decode(value?: unknown): string {
    const bytes = toBytes(value);
    if (/latin1|8859-1|1252|ascii/.test(this.encoding)) return latin(bytes);
    const mark = bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf;
    return native.utf8Decode(mark ? bytes.subarray(3) : bytes);
  }
}

export const btoa = (text: string): string => native.base64Encode(fromLatin(String(text)));
export const atob = (text: string): string => latin(native.base64Decode(String(text)));

const hashName = (name: unknown) =>
  String((name as { name?: string })?.name ?? name)
    .toLowerCase()
    .replace(/[^a-z0-9]/g, "");

class Hash {
  private readonly parts: Uint8Array[] = [];
  private readonly kind: string;
  private readonly key: Uint8Array | undefined;
  constructor(kind: string, key?: Uint8Array) {
    this.kind = hashName(kind);
    this.key = key;
  }
  update(value: unknown, encoding?: string): this {
    this.parts.push(typeof value === "string" ? read(value, encoding) : toBytes(value));
    return this;
  }
  digest(encoding?: string): Buffer | string {
    const made = Buffer.from(native.hash(this.kind, this.key, join(this.parts)));
    return encoding ? made.toString(encoding) : made;
  }
}

function randomUUID(): string {
  const bytes = native.random(16);
  bytes[6] = (bytes[6]! & 15) | 64;
  bytes[8] = (bytes[8]! & 63) | 128;
  const text = hex(bytes);
  return [8, 12, 16, 20, 32].map((end, at) => text.slice([0, 8, 12, 16, 20][at], end)).join("-");
}

const buffer = (bytes: Uint8Array) => bytes.slice().buffer;

export const crypto = {
  randomUUID,
  getRandomValues<T extends ArrayBufferView>(into: T): T {
    toBytes(into).set(native.random(into.byteLength));
    return into;
  },
  subtle: {
    digest: async (kind: unknown, value: unknown) =>
      buffer(native.hash(hashName(kind), undefined, toBytes(value))),
    importKey: async (_format: string, key: unknown, kind: { hash?: unknown }) => ({
      key: toBytes(key),
      hash: hashName(kind.hash ?? "sha256"),
    }),
    sign: async (_kind: unknown, key: { key: Uint8Array; hash: string }, value: unknown) =>
      buffer(native.hash(key.hash, key.key, toBytes(value))),
  },
};

export const nodeCrypto = {
  createHash: (kind: string) => new Hash(kind),
  createHmac: (kind: string, key: unknown) => new Hash(kind, toBytes(key)),
  randomBytes: (count: number) => Buffer.from(native.random(count)),
  randomUUID,
  timingSafeEqual: (a: Uint8Array, b: Uint8Array) => Buffer.from(a).equals(b),
  webcrypto: crypto,
  getRandomValues: crypto.getRandomValues,
};
