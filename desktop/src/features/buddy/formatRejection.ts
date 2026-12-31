/** What to say when something was refused: its own words, or the fallback. */
export function formatRejection(err: unknown, fallback: string): string {
  if (typeof err === "string" && err.trim()) return err;
  if (err instanceof Error && err.message.trim()) return err.message;
  return fallback;
}
