import type { ThreadPlace } from "@/features/agents/channel-threads/thread_types";

const key = (account: string) => `misty:last-ran-thread:v1:${account}`;

function read(account: string): Record<string, ThreadPlace> {
  try {
    const stored = window.localStorage.getItem(key(account));
    return stored ? (JSON.parse(stored) as Record<string, ThreadPlace>) : {};
  } catch {
    return {};
  }
}

export function noteRanThread(account: string, place: ThreadPlace) {
  if (!account) return;
  try {
    window.localStorage.setItem(
      key(account),
      JSON.stringify({ ...read(account), [place.agentId]: place }),
    );
  } catch {}
}

export function lastRanThread(account: string, agentId: string): ThreadPlace | undefined {
  return account ? read(account)[agentId] : undefined;
}
