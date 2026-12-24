import { accountLimitMessage } from "./account_limits";

export class APIRequestError extends Error {
  constructor(
    message: string,
    readonly status: number,
    readonly code?: string,
    readonly responseText = "",
    readonly retryAfterMs?: number,
  ) {
    super(message);
    this.name = "APIRequestError";
  }
}

function apiErrorMessage(code: string | undefined, fallback: string): string {
  const messages: Record<string, string> = {
    device_confirmation_required: "Confirm this computer on another of your devices first.",
    not_authenticated: "Your Misty session is unavailable. Sign out, then sign in again.",
    forbidden: "You do not have permission to perform that action.",
    not_found: "That Misty resource no longer exists.",
    account_changed: "Wait for the account switch to finish.",
    invalid_request: "Misty could not validate that request.",
    internal_error: "Misty could not complete that request. Try again in a moment.",
    model_key_needed: "Pick a default engine in Settings › Agents.",
    mail_provider_mailbox_unavailable:
      "This Microsoft account has no Outlook mailbox. Use it in Files for OneDrive, or connect an Outlook.com or Microsoft 365 mailbox.",
    mail_provider_authorization_failed: "Reconnect this email account.",
    mail_capability_required: "Reconnect this account to grant email permissions.",
    reauthorization_required: "Reconnect this email account.",
    refresh_failed: "Session expired. Reconnect this email account.",
    mail_provider_rate_limited: "Email provider rate limit reached. Try again in a moment.",
    mail_provider_unavailable:
      "Email provider is temporarily unavailable. Try refreshing in a moment.",
  };
  const limit = accountLimitMessage(code);
  if (limit) return limit;
  return code && messages[code] ? messages[code] : fallback.trim() || "The Misty request failed.";
}

export function decodeAPIError(text: string): { code?: string; message: string } {
  try {
    const decoded = JSON.parse(text) as {
      code?: unknown;
      message?: unknown;
      error?: unknown;
    };
    const code = typeof decoded.code === "string" ? decoded.code : undefined;
    const message =
      typeof decoded.message === "string"
        ? decoded.message
        : typeof decoded.error === "string"
          ? decoded.error
          : "";
    return { code, message: apiErrorMessage(code, message) };
  } catch {
    return { message: apiErrorMessage(undefined, text) };
  }
}

export function parseRetryAfter(value: string | null): number | undefined {
  if (!value?.trim()) return undefined;
  const seconds = Number(value);
  if (Number.isFinite(seconds)) return Math.max(0, seconds * 1000);
  const date = Date.parse(value);
  return Number.isFinite(date) ? Math.max(0, date - Date.now()) : undefined;
}
