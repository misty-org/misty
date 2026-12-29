/** What the background program puts into the JavaScript runtime before anything else. */
export interface Native {
  send(kind: string, id: number, body: string): void;
  /** The parts of an address as JSON, or nothing for one that can't be read. */
  urlParse(href: string, base?: string): string | undefined;
  urlSet(href: string, part: string, value: string): string | undefined;
  utf8Encode(text: string): Uint8Array;
  utf8Decode(bytes: Uint8Array): string;
  base64Encode(bytes: Uint8Array): string;
  base64Decode(text: string): Uint8Array;
  hash(kind: string, key: Uint8Array | undefined, bytes: Uint8Array): Uint8Array;
  random(count: number): Uint8Array;
}

export const native = (globalThis as unknown as { __native: Native }).__native;

let count = 0;
const waiting = new Map<number, { resolve(value: unknown): void; reject(error: Error): void }>();

/** Asks the background program for something and waits for its answer. */
export function ask<T>(kind: string, body: unknown): Promise<T> {
  const id = ++count;
  return new Promise<T>((resolve, reject) => {
    waiting.set(id, { resolve: resolve as (value: unknown) => void, reject });
    native.send(kind, id, JSON.stringify(body ?? null));
  });
}

/** Tells it something, without an answer. */
export const tell = (kind: string, body: unknown): void =>
  native.send(kind, 0, JSON.stringify(body ?? null));

Object.assign(globalThis, {
  __deliver(id: number, ok: boolean, body: string) {
    const each = waiting.get(id);
    if (!each) return;
    waiting.delete(id);
    if (ok) each.resolve(JSON.parse(body));
    else each.reject(new Error(body));
  },
});
