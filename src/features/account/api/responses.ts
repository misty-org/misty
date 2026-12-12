import { accountLimitMessage } from "@/api/client/account_limits";

export class AccountAPIError extends Error {
  name = "AccountAPIError";
  constructor(
    message: string,
    readonly status?: number,
    readonly code?: string,
  ) {
    super(message);
  }
}
export class SecondFactorRequired extends AccountAPIError {
  name = "SecondFactorRequired";
  constructor(readonly challenge: string) {
    super("Enter the code from your authenticator app.", 401, "second_factor_required");
  }
}
const secondFactorMessages: Record<string, string> = {
  wrong_code: "That code didn't work. Check it and try again.",
  second_factor_expired: "That took too long. Sign in again.",
  second_factor_on: "Two-factor is already on.",
  second_factor_off: "Two-factor is off.",
};
export function isAccountUnauthorizedError(error: unknown): boolean {
  return error instanceof AccountAPIError && error.status === 401;
}
export async function parseResponse<T>(
  response: Response,
  method: string,
  path: string,
  url: string,
): Promise<T> {
  const payload = await parsePayload(response, method, path);
  if (!response.ok) {
    const code = responseCode(payload);
    const challenge = responseChallenge(payload);
    if (response.status === 401 && code === "second_factor_required" && challenge)
      throw new SecondFactorRequired(challenge);
    const message =
      typeof payload === "string"
        ? payload.trim()
        : secondFactorMessages[code] ||
          accountLimitMessage(code) ||
          responseMessage(payload) ||
          responseError(payload);
    const requestUrl = response.url || url;
    const fallback = `${method} ${requestUrl} failed: ${response.status} ${response.statusText || "HTTP error"}`;
    const errorMessage = message || fallback;
    recordAccountAPIDebugEvent({
      level: "error",
      scope: "account-api",
      message: errorMessage,
      detail: `${fallback}\n${payloadDetail(payload)}`,
    });
    throw new AccountAPIError(errorMessage, response.status, code || undefined);
  }
  return payload as T;
}
async function parsePayload(response: Response, method: string, path: string): Promise<unknown> {
  const text = await response.text();
  const contentType = response.headers.get("Content-Type") ?? "";
  if (!contentType.includes("application/json")) return text;
  if (!text.trim()) return null;
  try {
    return JSON.parse(text);
  } catch (error) {
    const firstJsonValue = firstJsonValueText(text);
    if (firstJsonValue) return JSON.parse(firstJsonValue);
    throw new AccountAPIError(
      `Misty server returned malformed JSON for ${method} ${path}: ${textPreview(text)}${error instanceof Error ? ` (${error.message})` : ""}`,
      response.status,
    );
  }
}
export function recordAccountAPIDebugEvent(event: {
  level: "info" | "warn" | "error";
  scope: string;
  message: string;
  detail?: string;
}): void {
  if (!import.meta.env.DEV && import.meta.env.VITE_MISTY_DEBUG !== "1") {
    return;
  }
  void import("@/shared/platform/client_debug").then(({ recordClientDebugEvent }) => {
    recordClientDebugEvent(event);
  });
}
function textPreview(value: string): string {
  return value.replace(/\s+/g, " ").trim().slice(0, 160) || "empty response";
}
function firstJsonValueText(value: string): string | null {
  const start = value.search(/[[{]/);
  if (start < 0) return null;
  let depth = 0;
  let inString = false;
  let escaped = false;
  for (let index = start; index < value.length; index += 1) {
    const char = value[index];
    if (inString) {
      if (escaped) escaped = false;
      else if (char === "\\") escaped = true;
      else if (char === '"') inString = false;
      continue;
    }
    if (char === '"') {
      inString = true;
      continue;
    }
    if (char === "{" || char === "[") depth += 1;
    else if (char === "}" || char === "]") {
      depth -= 1;
      if (depth === 0) return value.slice(start, index + 1);
      if (depth < 0) return null;
    }
  }
  return null;
}
function responseCode(payload: unknown): string {
  if (!payload || typeof payload !== "object") return "";
  const code = (payload as { code?: unknown }).code;
  return typeof code === "string" ? code : "";
}
function responseChallenge(payload: unknown): string {
  if (!payload || typeof payload !== "object") return "";
  const challenge = (payload as { challenge?: unknown }).challenge;
  return typeof challenge === "string" ? challenge : "";
}
function responseMessage(payload: unknown): string {
  if (!payload || typeof payload !== "object") return "";
  const message = (
    payload as {
      message?: unknown;
    }
  ).message;
  return typeof message === "string" ? message : "";
}
function responseError(payload: unknown): string {
  if (!payload || typeof payload !== "object") return "";
  const error = (
    payload as {
      error?: unknown;
    }
  ).error;
  return typeof error === "string" ? error : "";
}
export function errorMessage(error: unknown): string {
  if (error instanceof Error && error.message) return error.message;
  if (typeof error === "string") return error;
  return "Network request failed.";
}
function payloadDetail(payload: unknown): string {
  if (typeof payload === "string") return payload.slice(0, 800);
  try {
    return JSON.stringify(payload, null, 2).slice(0, 800);
  } catch {
    return "";
  }
}
