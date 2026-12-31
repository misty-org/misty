/** What a failed call said, or `fallback` when it said nothing. */
export function errorMessageOf(cause: unknown, fallback: string): string {
  if (cause instanceof Error && cause.message.trim()) return cause.message;
  if (typeof cause === "string" && cause.trim()) return cause;
  const record = cause as { message?: unknown } | null;
  return record && typeof record.message === "string" && record.message.trim()
    ? record.message
    : fallback;
}
