import type { Host } from "../host.ts";

export type Params = Record<string, unknown>;
type Json = Record<string, unknown>;

export interface Sent {
  method?: string;
  token?: string;
  headers?: Record<string, string>;
  json?: unknown;
  form?: Record<string, unknown>;
  parts?: FormData;
  bytes?: Uint8Array;
  text?: string;
}

export interface Answer {
  status: number;
  headers: Record<string, string>;
  bytes: Uint8Array;
}

/** A file a block hands on: `data` is base64, `content` is text. */
export interface FileValue {
  name: string;
  mimeType: string;
  bytes: Uint8Array;
}

export const fromBase64 = (text: string) =>
  Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/").replace(/\s/g, "")), (char) =>
    char.charCodeAt(0),
  );

export function toBase64(bytes: Uint8Array): string {
  let text = "";
  for (let at = 0; at < bytes.length; at += 8192)
    text += String.fromCharCode(...bytes.subarray(at, at + 8192));
  return btoa(text);
}

export const utf8 = (text: string) => new TextEncoder().encode(text);

export const said = (params: Params, key: string) => {
  const value = params[key];
  return value === undefined || value === null
    ? ""
    : typeof value === "string"
      ? value
      : String(value);
};

/** A part of an address. What someone typed never adds a part of its own. */
export const part = (params: Params, key: string) => {
  const value = said(params, key).trim();
  if (!value || value === "." || value === "..") throw new Error(`${key} is missing.`);
  return encodeURIComponent(value);
};

/** Names parted by commas, or a list of them. */
export const names = (value: unknown): string[] =>
  (Array.isArray(value) ? value : String(value ?? "").split(","))
    .map((each) => String(each).trim())
    .filter(Boolean);

export function filesOf(value: unknown): FileValue[] {
  if (!value) return [];
  if (typeof value === "string") {
    try {
      return filesOf(JSON.parse(value));
    } catch {
      throw new Error("Use a file an earlier block answered with, like <file>.");
    }
  }
  return (Array.isArray(value) ? value : [value]).map((each: Json) => {
    const inner = (each?.file && typeof each.file === "object" ? each.file : each) as Json;
    const data = inner?.data ?? inner?.base64;
    if (typeof data !== "string" && typeof inner?.content !== "string")
      throw new Error("One of the files has nothing in it.");
    const name = String(inner.name ?? inner.filename ?? "file").replace(/[\r\n"\\/]/g, "_");
    return {
      name,
      mimeType: String(inner.mimeType ?? inner.type ?? "application/octet-stream").replace(
        /[\r\n]/g,
        "",
      ),
      bytes: typeof data === "string" ? fromBase64(data) : utf8(inner.content as string),
    };
  });
}

export const fileValue = (name: string, mimeType: string, bytes: Uint8Array) => ({
  name,
  mimeType,
  data: toBase64(bytes),
  size: bytes.length,
});

export function withFiles(
  fields: Record<string, string>,
  files: readonly FileValue[],
  key: (at: number) => string,
) {
  const form = new FormData();
  for (const [name, value] of Object.entries(fields)) form.append(name, value);
  files.forEach((file, at) =>
    form.append(key(at), new Blob([file.bytes as BlobPart], { type: file.mimeType }), file.name),
  );
  return form;
}

function problemIn(text: string): string {
  try {
    const data = JSON.parse(text) as Json;
    const error = data.error as Json | string | undefined;
    const errors = data.errors as { message?: string }[] | undefined;
    const found =
      (typeof error === "string" ? undefined : error?.message) ??
      data.message ??
      data.error_summary ??
      data.description ??
      errors?.[0]?.message ??
      error;
    if (typeof found === "string") return found;
  } catch {
    // It isn't JSON; its words are shown instead.
  }
  return text.slice(0, 300).trim();
}

/** Sends requests for one action. A refusal is an error with the service's own words. */
export class Sender {
  private readonly host: Host;
  constructor(host: Host) {
    this.host = host;
  }

  async raw(url: string, sent: Sent = {}): Promise<Answer> {
    const headers: Record<string, string> = { ...sent.headers };
    if (sent.token) headers.Authorization ??= `Bearer ${sent.token}`;
    let body = sent.text;
    let bytes = sent.bytes;
    if (sent.json !== undefined) {
      headers["Content-Type"] = "application/json";
      body = JSON.stringify(sent.json);
    } else if (sent.form) {
      headers["Content-Type"] = "application/x-www-form-urlencoded";
      const pairs = Object.entries(sent.form).filter(
        ([, value]) => value !== undefined && value !== "",
      );
      body = new URLSearchParams(
        pairs.map(([key, value]) => [
          key,
          typeof value === "object" ? JSON.stringify(value) : String(value),
        ]),
      ).toString();
    } else if (sent.parts) {
      const written = await (
        sent.parts as unknown as { write(): Promise<{ type: string; bytes: Uint8Array }> }
      ).write();
      headers["Content-Type"] = written.type;
      bytes = written.bytes;
    }
    const answer = await this.host.http({
      url,
      method: sent.method ?? (body !== undefined || bytes ? "POST" : "GET"),
      headers,
      ...(bytes ? { bodyBase64: toBase64(bytes) } : body === undefined ? {} : { body }),
    });
    const got = fromBase64(answer.bodyBase64);
    if (answer.status < 200 || answer.status >= 300) {
      const words = problemIn(new TextDecoder().decode(got));
      throw new Error(
        words ? `It answered ${answer.status}: ${words}` : `It answered ${answer.status}.`,
      );
    }
    const lower = Object.fromEntries(
      Object.entries(answer.headers).map(([key, value]) => [key.toLowerCase(), value]),
    );
    return { status: answer.status, headers: lower, bytes: got };
  }

  async json<T = Json>(url: string, sent: Sent = {}): Promise<T> {
    const { bytes } = await this.raw(url, sent);
    return (bytes.length ? JSON.parse(new TextDecoder().decode(bytes)) : {}) as T;
  }
}

/** An action done by asking the service itself, and what it answers with. */
export type Direct = (params: Params, send: Sender) => Promise<Json>;
