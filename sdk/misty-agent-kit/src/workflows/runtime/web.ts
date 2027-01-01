import { Buffer, join, toBytes } from "./bytes.ts";
import { ask, native } from "./native.ts";
import type { HttpAnswer } from "../host.ts";

const encode = (text: string) =>
  encodeURIComponent(text)
    .replace(/%20/g, "+")
    .replace(/[!'()~]/g, (char) => `%${char.charCodeAt(0).toString(16).toUpperCase()}`);
const decode = (text: string) => {
  try {
    return decodeURIComponent(text.replace(/\+/g, " "));
  } catch {
    return text;
  }
};

export class URLSearchParams {
  private list: [string, string][] = [];
  /** Keeps the address it belongs to in step. */
  changed?: () => void;

  constructor(from?: unknown) {
    if (from === undefined || from === null) return;
    if (typeof from === "string") this.read(from);
    else if (typeof (from as Iterable<unknown>)[Symbol.iterator] === "function")
      this.list = [...(from as Iterable<[unknown, unknown]>)].map(([key, value]) => [
        String(key),
        String(value),
      ]);
    else this.list = Object.entries(from as object).map(([key, value]) => [key, String(value)]);
  }
  read(text: string): void {
    this.list = text
      .replace(/^\?/, "")
      .split("&")
      .filter(Boolean)
      .map((pair) => {
        const at = pair.indexOf("=");
        return at < 0
          ? [decode(pair), ""]
          : [decode(pair.slice(0, at)), decode(pair.slice(at + 1))];
      });
  }
  private set_(list: [string, string][]): void {
    this.list = list;
    this.changed?.();
  }
  get size(): number {
    return this.list.length;
  }
  append(key: string, value: unknown): void {
    this.set_([...this.list, [String(key), String(value)]]);
  }
  delete(key: string): void {
    this.set_(this.list.filter(([each]) => each !== key));
  }
  get(key: string): string | null {
    return this.list.find(([each]) => each === key)?.[1] ?? null;
  }
  getAll(key: string): string[] {
    return this.list.filter(([each]) => each === key).map(([, value]) => value);
  }
  has(key: string): boolean {
    return this.list.some(([each]) => each === key);
  }
  set(key: string, value: unknown): void {
    const at = this.list.findIndex(([each]) => each === key);
    if (at < 0) return this.append(key, value);
    this.set_(
      this.list
        .map((pair, index): [string, string] => (index === at ? [key, String(value)] : pair))
        .filter(([each], index) => index === at || each !== key),
    );
  }
  sort(): void {
    this.set_([...this.list].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)));
  }
  forEach(each: (value: string, key: string, all: URLSearchParams) => void): void {
    for (const [key, value] of this.list) each(value, key, this);
  }
  keys() {
    return this.list.map(([key]) => key)[Symbol.iterator]();
  }
  values() {
    return this.list.map(([, value]) => value)[Symbol.iterator]();
  }
  entries() {
    return [...this.list][Symbol.iterator]();
  }
  [Symbol.iterator]() {
    return this.entries();
  }
  toString(): string {
    return this.list.map(([key, value]) => `${encode(key)}=${encode(value)}`).join("&");
  }
}

const urlParts = [
  "protocol",
  "username",
  "password",
  "host",
  "hostname",
  "port",
  "pathname",
  "search",
  "hash",
] as const;
type Parts = Record<(typeof urlParts)[number] | "href" | "origin", string>;

export class URL {
  private parts: Parts;
  readonly searchParams: URLSearchParams;

  constructor(href: unknown, base?: unknown) {
    const parts = native.urlParse(String(href), base === undefined ? undefined : String(base));
    if (!parts) throw new TypeError(`Invalid URL: ${String(href)}`);
    this.parts = JSON.parse(parts) as Parts;
    this.searchParams = new URLSearchParams(this.parts.search);
    this.searchParams.changed = () => this.write("search", this.searchParams.toString());
  }
  static canParse(href: unknown, base?: unknown): boolean {
    return Boolean(native.urlParse(String(href), base === undefined ? undefined : String(base)));
  }
  private write(part: string, value: string): void {
    const parts = native.urlSet(this.parts.href, part, value);
    if (parts) this.parts = JSON.parse(parts) as Parts;
  }
  get href(): string {
    return this.parts.href;
  }
  get origin(): string {
    return this.parts.origin;
  }
  toString(): string {
    return this.parts.href;
  }
  toJSON(): string {
    return this.parts.href;
  }
  static {
    for (const part of urlParts)
      Object.defineProperty(URL.prototype, part, {
        get(this: URL) {
          return this.parts[part];
        },
        set(this: URL, value: unknown) {
          this.write(part, String(value));
          if (part === "search") this.searchParams.read(this.parts.search);
        },
      });
  }
}

export class Headers {
  private readonly map = new Map<string, string>();
  constructor(from?: unknown) {
    if (!from) return;
    const pairs =
      typeof (from as Iterable<unknown>)[Symbol.iterator] === "function"
        ? [...(from as Iterable<[string, string]>)]
        : Object.entries(from as Record<string, string>);
    for (const [key, value] of pairs) this.append(key, value);
  }
  append(key: string, value: unknown): void {
    const before = this.get(key);
    this.set(key, before === null ? value : `${before}, ${String(value)}`);
  }
  set(key: string, value: unknown): void {
    this.map.set(String(key).toLowerCase(), String(value));
  }
  get(key: string): string | null {
    return this.map.get(String(key).toLowerCase()) ?? null;
  }
  has(key: string): boolean {
    return this.map.has(String(key).toLowerCase());
  }
  delete(key: string): void {
    this.map.delete(String(key).toLowerCase());
  }
  forEach(each: (value: string, key: string) => void): void {
    this.map.forEach((value, key) => each(value, key));
  }
  keys() {
    return this.map.keys();
  }
  values() {
    return this.map.values();
  }
  entries() {
    return this.map.entries();
  }
  [Symbol.iterator]() {
    return this.map.entries();
  }
}

export class Blob {
  protected readonly data: Uint8Array;
  readonly type: string;
  constructor(parts: readonly unknown[] = [], options: { type?: string } = {}) {
    this.data = join(parts.map((part) => (part instanceof Blob ? part.data : toBytes(part))));
    this.type = options.type ?? "";
  }
  get size(): number {
    return this.data.length;
  }
  async arrayBuffer(): Promise<ArrayBuffer> {
    return this.data.slice().buffer as ArrayBuffer;
  }
  async bytes(): Promise<Uint8Array> {
    return this.data.slice();
  }
  async text(): Promise<string> {
    return native.utf8Decode(this.data);
  }
  slice(from?: number, to?: number, type?: string): Blob {
    return new Blob([this.data.slice(from, to)], { type });
  }
}

export class File extends Blob {
  readonly name: string;
  readonly lastModified: number;
  constructor(
    parts: readonly unknown[],
    name: string,
    options: { type?: string; lastModified?: number } = {},
  ) {
    super(parts, options);
    this.name = name;
    this.lastModified = options.lastModified ?? Date.now();
  }
}

export class FormData {
  private list: [string, string | Blob, string?][] = [];
  append(key: string, value: unknown, name?: string): void {
    this.list.push([key, value instanceof Blob ? value : String(value), name]);
  }
  set(key: string, value: unknown, name?: string): void {
    this.delete(key);
    this.append(key, value, name);
  }
  get(key: string): string | Blob | null {
    return this.list.find(([each]) => each === key)?.[1] ?? null;
  }
  getAll(key: string): (string | Blob)[] {
    return this.list.filter(([each]) => each === key).map(([, value]) => value);
  }
  has(key: string): boolean {
    return this.list.some(([each]) => each === key);
  }
  delete(key: string): void {
    this.list = this.list.filter(([each]) => each !== key);
  }
  entries() {
    return this.list
      .map(([key, value]): [string, string | Blob] => [key, value])
      [Symbol.iterator]();
  }
  [Symbol.iterator]() {
    return this.entries();
  }
  async write(): Promise<{ type: string; bytes: Uint8Array }> {
    const mark = `----misty${crypto.randomUUID().replace(/-/g, "")}`;
    const quote = (text: string) =>
      text.replace(/"/g, "%22").replace(/\r/g, "%0D").replace(/\n/g, "%0A");
    const parts: Uint8Array[] = [];
    for (const [key, value, name] of this.list) {
      const file = value instanceof Blob;
      const called = name ?? (value instanceof File ? value.name : "file");
      parts.push(
        toBytes(
          `--${mark}\r\nContent-Disposition: form-data; name="${quote(key)}"` +
            (file
              ? `; filename="${quote(called)}"\r\nContent-Type: ${value.type || "application/octet-stream"}`
              : "") +
            "\r\n\r\n",
        ),
        file ? await value.bytes() : toBytes(value),
        toBytes("\r\n"),
      );
    }
    parts.push(toBytes(`--${mark}--\r\n`));
    return { type: `multipart/form-data; boundary=${mark}`, bytes: join(parts) };
  }
}

async function bodyBytes(body: unknown): Promise<{ type?: string; bytes: Uint8Array }> {
  if (body instanceof FormData) return body.write();
  if (body instanceof Blob) return { type: body.type || undefined, bytes: await body.bytes() };
  if (body instanceof URLSearchParams)
    return {
      type: "application/x-www-form-urlencoded;charset=UTF-8",
      bytes: toBytes(body.toString()),
    };
  return { bytes: toBytes(body) };
}

interface ResponseOptions {
  status?: number;
  statusText?: string;
  headers?: unknown;
}

export class Response {
  readonly status: number;
  readonly statusText: string;
  readonly headers: Headers;
  readonly redirected = false;
  readonly type = "basic";
  url = "";
  bodyUsed = false;
  private readonly source: Promise<{ type?: string; bytes: Uint8Array }>;

  constructor(body?: unknown, options: ResponseOptions = {}) {
    this.status = options.status ?? 200;
    this.statusText = options.statusText ?? "";
    this.headers =
      options.headers instanceof Headers ? options.headers : new Headers(options.headers);
    this.source = bodyBytes(body);
  }
  static json(value: unknown, options: ResponseOptions = {}): Response {
    return new Response(JSON.stringify(value), {
      ...options,
      headers: { "content-type": "application/json" },
    });
  }
  get ok(): boolean {
    return this.status >= 200 && this.status < 300;
  }
  get body() {
    let read = false;
    const next = async () => {
      if (read) return { done: true as const, value: undefined };
      read = true;
      return { done: false as const, value: (await this.source).bytes };
    };
    return {
      getReader: () => ({ read: next, releaseLock() {}, cancel: async () => {} }),
      cancel: async () => {},
      [Symbol.asyncIterator]: () => ({ next }),
    };
  }
  clone(): Response {
    const copy = Object.create(this) as Response;
    copy.bodyUsed = false;
    return copy;
  }
  async bytes(): Promise<Uint8Array> {
    this.bodyUsed = true;
    return (await this.source).bytes;
  }
  async arrayBuffer(): Promise<ArrayBuffer> {
    return (await this.bytes()).slice().buffer as ArrayBuffer;
  }
  async text(): Promise<string> {
    return native.utf8Decode(await this.bytes());
  }
  async json(): Promise<unknown> {
    return JSON.parse(await this.text());
  }
  async blob(): Promise<Blob> {
    return new Blob([await this.bytes()], { type: this.headers.get("content-type") ?? "" });
  }
}

export class Request {
  readonly url: string;
  readonly method: string;
  readonly headers: Headers;
  readonly body: unknown;
  constructor(url: unknown, options: { method?: string; headers?: unknown; body?: unknown } = {}) {
    this.url = String(url);
    this.method = options.method ?? "GET";
    this.headers = new Headers(options.headers);
    this.body = options.body;
  }
}

export async function fetch(
  target: unknown,
  options: { method?: string; headers?: unknown; body?: unknown; signal?: AbortSignal } = {},
): Promise<Response> {
  const from = target instanceof Request ? target : undefined;
  options.signal?.throwIfAborted();
  const headers = new Headers(options.headers ?? from?.headers);
  const body = options.body ?? from?.body;
  const sent = body === undefined || body === null ? undefined : await bodyBytes(body);
  if (sent?.type && !headers.has("content-type")) headers.set("content-type", sent.type);
  const answer = await ask<HttpAnswer>("http", {
    url: from?.url ?? String(target),
    method: (options.method ?? from?.method ?? "GET").toUpperCase(),
    headers: Object.fromEntries(headers),
    ...(sent ? { bodyBase64: native.base64Encode(sent.bytes) } : {}),
  });
  const response = new Response(Buffer.from(answer.bodyBase64, "base64"), answer);
  response.url = answer.url;
  return response;
}

export class AbortSignal {
  aborted = false;
  reason: unknown;
  private readonly listeners = new Set<() => void>();
  onabort: (() => void) | null = null;
  static timeout(ms: number): AbortSignal {
    const control = new AbortController();
    setTimeout(() => control.abort(new Error("It took too long.")), ms);
    return control.signal;
  }
  static abort(reason?: unknown): AbortSignal {
    const control = new AbortController();
    control.abort(reason);
    return control.signal;
  }
  static any(signals: readonly AbortSignal[]): AbortSignal {
    const control = new AbortController();
    for (const signal of signals) {
      if (signal.aborted) control.abort(signal.reason);
      else signal.addEventListener("abort", () => control.abort(signal.reason));
    }
    return control.signal;
  }
  addEventListener(_kind: string, listener: () => void): void {
    this.listeners.add(listener);
  }
  removeEventListener(_kind: string, listener: () => void): void {
    this.listeners.delete(listener);
  }
  throwIfAborted(): void {
    if (this.aborted) throw this.reason;
  }
  stop(reason: unknown): void {
    if (this.aborted) return;
    this.aborted = true;
    this.reason = reason;
    this.onabort?.();
    for (const listener of this.listeners) listener();
  }
}

export class AbortController {
  readonly signal = new AbortSignal();
  abort(reason: unknown = new Error("It was stopped.")): void {
    this.signal.stop(reason);
  }
}
