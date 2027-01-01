import type { ServerRequest } from "@misty/live/conversation/conversationsApi";
import type { HostSigning } from "@misty/agent-kit/host/hostConnection";
import { phoneWord } from "@/app/shell/thisPhone";
import * as engine from "../../modules/session";
import { useAccount } from "./accountStore";
import { apiOf } from "./servers";

const BASE64_ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

function encodeBase64(bytes: Uint8Array): string {
  let out = "";
  for (let i = 0; i < bytes.length; i += 3) {
    const a = bytes[i] ?? 0;
    const b = bytes[i + 1] ?? 0;
    const c = bytes[i + 2] ?? 0;
    const triple = (a << 16) | (b << 8) | c;
    out += BASE64_ALPHABET[(triple >> 18) & 63];
    out += BASE64_ALPHABET[(triple >> 12) & 63];
    out += i + 1 < bytes.length ? BASE64_ALPHABET[(triple >> 6) & 63] : "=";
    out += i + 2 < bytes.length ? BASE64_ALPHABET[triple & 63] : "=";
  }
  return out;
}

export class ServerError extends Error {
  constructor(
    message: string,
    readonly status: number,
    readonly code?: string,
  ) {
    super(message);
  }
}

const fieldOf = (body: unknown, key: string): unknown =>
  body && typeof body === "object" ? (body as Record<string, unknown>)[key] : undefined;

const textOf = (value: unknown): string => (typeof value === "string" ? value.trim() : "");

/** An answer that says no, as an error whose message can be shown. */
export function errorFromAnswer(answer: engine.Answer): ServerError {
  if (answer.ended && useAccount.getState().account) {
    useAccount.setState({ stop: "expired" });
  }
  const code = textOf(fieldOf(answer.body, "code")) || undefined;
  const message =
    textOf(fieldOf(answer.body, "message")) ||
    textOf(fieldOf(answer.body, "error")) ||
    (typeof answer.body === "string" && answer.body.trim().length > 0 && answer.body.trim().length <= 240
      ? answer.body.trim()
      : "");
  if (answer.ended) {
    return new ServerError("Your session ended. Sign in again.", answer.status, code ?? "not_authenticated");
  }
  if (answer.status === 429) {
    const mins = Math.max(1, Math.ceil((answer.retryAfter ?? 60) / 60));
    return new ServerError(`Too many requests. Try again in ${mins} ${mins === 1 ? "minute" : "minutes"}.`, 429, code);
  }
  if (answer.status >= 500) {
    return new ServerError(message || "Misty's server had a problem. Try again in a moment.", answer.status, code);
  }
  if (code === "device_confirmation_required") {
    return new ServerError("Scan the QR code on your computer first.", answer.status, code);
  }
  return new ServerError(message || code || `Request failed (${answer.status}).`, answer.status, code);
}

/** Current server API base URL (`.../v1`). */
export const currentApiBase = () => apiOf(useAccount.getState().server);

/**
 * Authenticated HTTP client backed by `modules/session` (`engine.request` with DPoP + automatic
 * token refresh). Tokens never enter JavaScript.
 */
export const server: ServerRequest = async <T>(
  path: string,
  init: {
    method?: string;
    headers?: Record<string, string>;
    body?: string | Uint8Array<ArrayBuffer>;
  } = {},
): Promise<T> => {
  const method = (init.method ?? "GET").toUpperCase() as NonNullable<engine.Ask["method"]>;
  const headers = init.headers ? { ...init.headers } : undefined;
  let once: string | undefined;
  if (headers) {
    for (const key of Object.keys(headers)) {
      if (key.toLowerCase() === "idempotency-key") {
        once = headers[key];
        delete headers[key];
      }
    }
  }

  let body: unknown;
  let bytesBase64: string | undefined;
  if (typeof init.body === "string") {
    try {
      body = JSON.parse(init.body);
    } catch {
      body = init.body;
    }
  } else if (init.body instanceof Uint8Array) {
    bytesBase64 = encodeBase64(init.body);
  }

  let answer: engine.Answer;
  try {
    answer = await engine.request(currentApiBase(), path, {
      method,
      ...(body !== undefined ? { body } : {}),
      ...(bytesBase64 !== undefined ? { bytesBase64 } : {}),
      ...(headers && Object.keys(headers).length > 0 ? { headers } : {}),
      ...(once ? { once } : {}),
    });
  } catch (reason) {
    if (reason instanceof engine.NoAnswer) {
      if (reason.why === "unreachable") {
        throw new ServerError("Misty can't be reached. Check your connection and try again.", 0, "unreachable");
      }
      if (reason.why === "locked") {
        throw new ServerError(`Unlock your ${phoneWord}, then try again.`, 0, "locked");
      }
      if (reason.why === "aborted") {
        throw new ServerError("The request was canceled.", 0, "aborted");
      }
    }
    throw reason;
  }

  if (answer.status >= 300) {
    throw errorFromAnswer(answer);
  }
  return answer.body as T;
};

/** Signs a `misty-host+jwt` proof for a remote computer request or queued message. */
export function signHostProof(input: HostSigning): Promise<string> {
  return engine.hostProof(currentApiBase(), input);
}
