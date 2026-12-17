// Adapted from Orca shared/orchestration/workers/nested-worker-depth.ts.
// MIT © 2026 Lovecast Inc. Misty's local host also enforces a ceiling of four.
export const NESTED_WORKER_MAX_DEPTH_DEFAULT = 4;
export const ROOT_DISPATCH_DEPTH = 0;

export function resolveNestedWorkerMaxDepth(raw: unknown): number {
  if (typeof raw !== "number" || !Number.isSafeInteger(raw) || raw < 1)
    return NESTED_WORKER_MAX_DEPTH_DEFAULT;
  return Math.min(NESTED_WORKER_MAX_DEPTH_DEFAULT, raw);
}
