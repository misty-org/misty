import { sha256HexSync } from "../hashes/sha256";

/**
 * Deterministically derives the two-digit verification number (`00`–`99`) from the displayed
 * pairing code and the claiming phone's device ID and two named keys. Both desktop and phone
 * compute this locally so a MITM or key substitution causes a visible mismatch.
 */
export function pairVerificationDigits(
  code: string,
  targetDeviceId: string,
  userPresentJkt: string,
  backgroundJkt: string,
): string {
  const normalizedCode = code.replace(/[^A-Za-z0-9]/g, "").toUpperCase();
  const payload = [
    "misty.pair.verify.v1",
    normalizedCode,
    targetDeviceId.trim().toLowerCase(),
    userPresentJkt.trim(),
    backgroundJkt.trim(),
  ].join("\n");
  const hex = sha256HexSync(new TextEncoder().encode(payload));
  const value = Number.parseInt(hex.slice(0, 8), 16) % 100;
  return String(value).padStart(2, "0");
}
