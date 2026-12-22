const RETRY_FLOOR_MS = 100;
const RETRY_BASE_MS = 500;
const RETRY_CAP_MS = 30_000;

export function retryDelay(attempt: number, base = RETRY_BASE_MS, cap = RETRY_CAP_MS): number {
  return RETRY_FLOOR_MS + Math.random() * Math.min(cap, base * 2 ** Math.min(attempt, 20));
}
