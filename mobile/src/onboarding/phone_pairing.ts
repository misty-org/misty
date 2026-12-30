import { pairVerificationDigits } from "@misty/work/devices/pair_verification";
import { Platform } from "react-native";
import { client, useAccount } from "@/model/account_store";
import type { Account } from "@/model/account_types";
import { apiOf } from "@/model/servers";
import { phoneName, phoneWord } from "@/shell/this_phone";
import * as engine from "../../modules/session";

const PAIRING_ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const PAIRING_CODE_LENGTH = 8;

export type PairingErrorKind =
  | "invalid_code"
  | "revoked"
  | "mismatch"
  | "refused"
  | "expired"
  | "network"
  | "other";

export class PairingError extends Error {
  constructor(
    readonly kind: PairingErrorKind,
    message: string,
  ) {
    super(message);
    this.name = "PairingError";
  }
}

export type ClaimedPhonePairing = {
  id: string;
  code: string;
  digits: string;
  expiresAt: number;
  keys: engine.DeviceKeysResult;
};

export type ManualConfirmationWait = {
  code: string;
  expiresAt: number;
};

function cleanPairingLetters(raw: string): string {
  return [...raw.toUpperCase()].filter((ch) => PAIRING_ALPHABET.includes(ch)).join("");
}

function formatCode(clean: string): string {
  return clean.length > 4 ? `${clean.slice(0, 4)}-${clean.slice(4)}` : clean;
}

/**
 * Extracts a Misty pairing code from a scanned QR code (`misty://pair?code=XXXX-XXXX`) or
 * manually typed/pasted code. Never accepts a server host, token, or extra parameters.
 */
export function parsePairingCode(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;

  const linkMatch = /^misty(?:-dev)?:\/\/([^?#]+)\?([^#]+)$/i.exec(trimmed);
  if (linkMatch) {
    const target = (linkMatch[1] ?? "").replace(/\/+$/, "").toLowerCase();
    const query = linkMatch[2] ?? "";
    if (target !== "pair" && target !== "link") return null;
    const params = query.split("&").filter(Boolean);
    if (params.length !== 1) return null;
    const [key = "", ...rest] = (params[0] ?? "").split("=");
    if (key.toLowerCase() !== "code") return null;
    let decoded = "";
    try {
      decoded = decodeURIComponent(rest.join("="));
    } catch {
      return null;
    }
    if (!/^[A-Za-z0-9]{4}[- ]?[A-Za-z0-9]{4}$/.test(decoded.trim())) return null;
    const clean = cleanPairingLetters(decoded);
    return clean.length === PAIRING_CODE_LENGTH ? formatCode(clean) : null;
  }

  // Reject arbitrary URLs (such as https://... or unknown schemes) that aren't Misty pairing links.
  if (trimmed.includes("://")) return null;
  if (!/^[A-Za-z0-9-\s]+$/.test(trimmed)) return null;
  const clean = cleanPairingLetters(trimmed);
  return clean.length === PAIRING_CODE_LENGTH ? formatCode(clean) : null;
}

/** Formats manual text input or a pasted Misty pairing link into `XXXX-XXXX`. */
export function formatPairingCodeInput(raw: string): string {
  const fromLink = raw.includes("://") ? parsePairingCode(raw) : null;
  if (fromLink) return fromLink;
  const clean = cleanPairingLetters(raw).slice(0, PAIRING_CODE_LENGTH);
  return formatCode(clean);
}

function fieldOf(body: unknown, name: string): unknown {
  return body && typeof body === "object" ? (body as Record<string, unknown>)[name] : undefined;
}

function textOf(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function pause(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise<void>((resolve) => {
    if (signal.aborted) {
      resolve();
      return;
    }
    const timer = setTimeout(resolve, ms);
    signal.addEventListener(
      "abort",
      () => {
        clearTimeout(timer);
        resolve();
      },
      { once: true },
    );
  });
}

function currentApi(): string {
  return apiOf(useAccount.getState().server);
}

function platformName(): "ios" | "android" {
  return Platform.OS === "android" ? "android" : "ios";
}

function mapClaimFailure(answer: engine.Answer): PairingError {
  const code = textOf(fieldOf(answer.body, "code")) || textOf(answer.body);
  if (code === "pairing_code_invalid" || code === "not_found" || answer.status === 404) {
    return new PairingError(
      "invalid_code",
      "That pairing code is invalid or expired. Show a new QR code on your computer and try again.",
    );
  }
  if (code === "device_revoked") {
    return new PairingError(
      "revoked",
      `This ${phoneWord} was removed from the account and cannot sign in again.`,
    );
  }
  if (code === "device_mismatch") {
    return new PairingError(
      "mismatch",
      `Another sign-in on this ${phoneWord} is still in use. Remove the old session on your computer and try again.`,
    );
  }
  if (answer.status === 429) {
    return new PairingError("other", "Too many tries. Wait a minute, then try again.");
  }
  if (answer.status >= 500) {
    return new PairingError("network", "Misty's server has a problem. Try again in a moment.");
  }
  const message = textOf(fieldOf(answer.body, "message")) || textOf(fieldOf(answer.body, "error"));
  return new PairingError("other", message || "Couldn't use that pairing code. Try again.");
}

/**
 * Claims a desktop pairing QR code using this phone's DPoP-bound background key and
 * hardware-backed user-presence key, then locally derives the two-digit match number.
 */
export async function claimPairingCode(rawInput: string): Promise<ClaimedPhonePairing> {
  const code = parsePairingCode(rawInput);
  if (!code) {
    throw new PairingError(
      "invalid_code",
      "That QR code isn't a Misty sign-in code. Open Pair phone on your computer and scan the code shown there.",
    );
  }

  const api = currentApi();
  await engine.readyToSignIn(api);
  const keys = await engine.deviceKeys(api);

  let answer: engine.Answer;
  try {
    answer = await engine.request(api, "/auth/device", {
      method: "POST",
      body: {
        name: phoneName,
        client: "mobile",
        pairing_code: code,
        device_id: keys.deviceId,
        platform: platformName(),
        user_present_jkt: keys.userPresentJkt,
        user_present_jwk: keys.userPresentJwk,
        background_jkt: keys.backgroundJkt,
        background_jwk: keys.backgroundJwk,
      },
    });
  } catch (cause) {
    if (cause instanceof engine.NoAnswer) {
      if (cause.why === "unreachable") {
        throw new PairingError(
          "network",
          "Misty can't be reached. Check your connection and try again.",
        );
      }
      if (cause.why === "locked") {
        throw new PairingError("other", `Unlock your ${phoneWord}, then try again.`);
      }
    }
    throw cause;
  }

  if (answer.status >= 300) {
    throw mapClaimFailure(answer);
  }

  const id = textOf(fieldOf(answer.body, "id"));
  if (!id) {
    throw new PairingError("other", "Misty's server returned an incomplete pairing response.");
  }
  const expiresInRaw = fieldOf(answer.body, "expires_in");
  const expiresIn = typeof expiresInRaw === "number" && expiresInRaw > 0 ? expiresInRaw : 180;
  const expiresAt = Date.now() + expiresIn * 1_000;
  const digits = pairVerificationDigits(code, keys.deviceId, keys.userPresentJkt, keys.backgroundJkt);

  return { id, code, digits, expiresAt, keys };
}

type ConfirmationStatusBody = {
  confirmed?: boolean;
  confirmation?: { state?: string; expires_at?: string } | null;
  short_code?: string;
};

async function confirmDeviceTrustAfterApproval(
  api: string,
  keys: engine.DeviceKeysResult,
  signal: AbortSignal,
  onNeedsManualConfirm?: (info: ManualConfirmationWait) => void,
): Promise<void> {
  const introduce = async (): Promise<ConfirmationStatusBody> => {
    const res = await engine.request(api, "/me/device-confirmations/current", {
      method: "POST",
      body: {
        device_id: keys.deviceId,
        name: phoneName,
        platform: platformName(),
        user_present_jkt: keys.userPresentJkt,
        user_present_jwk: keys.userPresentJwk,
        background_jkt: keys.backgroundJkt,
        background_jwk: keys.backgroundJwk,
      },
      signal,
    });
    if (res.status >= 300) {
      throw mapClaimFailure(res);
    }
    return (res.body ?? {}) as ConfirmationStatusBody;
  };

  let given = await introduce();
  while (!given.confirmed) {
    const code = textOf(given.short_code);
    const expiresRaw = given.confirmation?.expires_at;
    const expiresAt = expiresRaw ? Date.parse(expiresRaw) : Date.now() + 15 * 60 * 1_000;
    if (!code) {
      throw new PairingError("other", `This ${phoneWord} couldn't be confirmed. Try again.`);
    }
    onNeedsManualConfirm?.({ code, expiresAt });

    let current = given;
    while (!current.confirmed && Date.now() < expiresAt) {
      await pause(3_000, signal);
      if (signal.aborted) {
        throw new PairingError("refused", `This ${phoneWord} wasn't confirmed, so it isn't signed in.`);
      }
      const polled = await engine
        .request(api, "/me/device-confirmations/current", { signal })
        .catch(() => undefined);
      if (!polled || polled.status === 429 || polled.status >= 500) continue;
      const body = (polled.body ?? {}) as ConfirmationStatusBody;
      if (polled.ended || body.confirmation?.state === "refused") {
        throw new PairingError(
          "refused",
          `Your other device refused this ${phoneWord}, so it isn't signed in.`,
        );
      }
      if (polled.status >= 300) {
        throw mapClaimFailure(polled);
      }
      current = body;
    }
    given = current.confirmed ? current : await introduce();
  }
}

/**
 * Waits for desktop approval over the DPoP-bound SSE stream, confirms device trust,
 * and returns the signed-in account ready for `useAccount.getState().signedIn(account)`.
 */
export async function waitForPairingApproval(
  claimed: ClaimedPhonePairing,
  signal: AbortSignal,
  onNeedsManualConfirm?: (info: ManualConfirmationWait) => void,
): Promise<Account> {
  const api = currentApi();
  const waitSeconds = Math.max(20, Math.ceil((claimed.expiresAt - Date.now()) / 1_000) + 15);
  const result = await engine.approval(api, claimed.id, waitSeconds, signal);

  if (result === "refused") {
    throw new PairingError(
      "refused",
      "Your computer declined this sign-in request. Scan a new QR code to try again.",
    );
  }
  if (result !== "approved") {
    throw new PairingError(
      "expired",
      "This pairing request expired before it was approved. Scan a new QR code on your computer.",
    );
  }

  try {
    await confirmDeviceTrustAfterApproval(api, claimed.keys, signal, onNeedsManualConfirm);
    return await client.account();
  } catch (cause) {
    await engine.signOut(api).catch(() => undefined);
    throw cause;
  }
}
