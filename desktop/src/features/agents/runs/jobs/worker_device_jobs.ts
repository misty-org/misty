export function isBrowserSnapshotStale(error: unknown): boolean {
  const message = error instanceof Error ? error.message : String(error);
  return message.startsWith("browser_snapshot_stale:");
}
