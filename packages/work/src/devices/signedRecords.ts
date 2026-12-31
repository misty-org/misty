/**
 * Canonical JSON serialization and signed-record payload builders shared by
 * Desktop, Mobile, Rust host, and Go server for all 5 long-lived ES256 domains:
 * - `misty.bot.card.v1`
 * - `misty.device.confirm.v1`
 * - `misty.device.revoke.v1`
 * - `misty.bot.approval.v1`
 * - `misty.permissions.v1`
 */

export const DOMAIN_DEVICE_CONFIRM = "misty.device.confirm.v1";
export const DOMAIN_DEVICE_REVOKE = "misty.device.revoke.v1";
export const DOMAIN_BOT_CARD = "misty.bot.card.v1";
export const DOMAIN_BOT_APPROVAL = "misty.bot.approval.v1";
export const DOMAIN_PERMISSIONS = "misty.permissions.v1";

/** Recursively sorts object keys alphabetically and emits compact JSON with no whitespace. */
export function canonicalJson(value: unknown): string {
  return JSON.stringify(canonicalizeValue(value));
}

function canonicalizeValue(value: unknown): unknown {
  if (Array.isArray(value)) {
    return value.map(canonicalizeValue);
  }
  if (value !== null && typeof value === "object") {
    const out: Record<string, unknown> = {};
    for (const key of Object.keys(value as Record<string, unknown>).sort()) {
      const v = (value as Record<string, unknown>)[key];
      if (v !== undefined) {
        out[key] = canonicalizeValue(v);
      }
    }
    return out;
  }
  return value;
}

/** `misty.bot.card.v1` canonical payload: `{"bot_id":...,"card":...,"card_version":...}` */
export function botCardSignPayload(botId: string, cardVersion: number, card: unknown): string {
  return canonicalJson({
    bot_id: botId.trim(),
    card,
    card_version: cardVersion,
  });
}

/** `misty.device.confirm.v1` canonical payload. */
export function deviceConfirmSignPayload(input: {
  confirmationId: string;
  targetDeviceId: string;
  userPresentJkt: string;
  backgroundJkt?: string;
}): string {
  return canonicalJson({
    background_jkt: (input.backgroundJkt ?? "").trim(),
    confirmation_id: input.confirmationId.trim(),
    target_device_id: input.targetDeviceId.trim(),
    user_present_jkt: input.userPresentJkt.trim(),
  });
}

/** `misty.device.revoke.v1` canonical payload. */
export function deviceRevokeSignPayload(targetDeviceId: string): string {
  return canonicalJson({
    target_device_id: targetDeviceId.trim(),
  });
}

/** `misty.bot.approval.v1` canonical payload: `{"decision":...,"question_id":...}`. */
export function botApprovalSignPayload(questionId: string, decision: string): string {
  return canonicalJson({
    decision: decision.trim(),
    question_id: questionId.trim(),
  });
}
