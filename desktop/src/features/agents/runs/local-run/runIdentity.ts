async function stableUuid(seed: string): Promise<string> {
  const digest = new Uint8Array(
    await crypto.subtle.digest("SHA-256", new TextEncoder().encode(seed)),
  );
  const hex = Array.from(digest.slice(0, 16), (byte) => byte.toString(16).padStart(2, "0")).join(
    "",
  );
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

export const runIdFor = async (account: string, idempotencyKey: string) =>
  `invocation_${await stableUuid(`run\n${account}\n${idempotencyKey}`)}`;

export const conversationIdFor = async (account: string, idempotencyKey: string) =>
  `conversation_${await stableUuid(`conversation\n${account}\n${idempotencyKey}`)}`;

export const followAddress = (runId: string) => `agent-run:${runId}`;

export function runIdOfFollowAddress(address: string): string {
  return address.startsWith("agent-run:") ? address.slice("agent-run:".length) : address;
}
