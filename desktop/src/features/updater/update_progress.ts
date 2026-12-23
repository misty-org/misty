export function isNoReleaseError(error: unknown): boolean {
  const message = error instanceof Error ? error.message : String(error);
  return /valid release JSON/i.test(message);
}

export function readableUpdateError(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  if (/not configured|pubkey|endpoint/i.test(message)) {
    return "Updates are not configured in this development build.";
  }
  if (/network|fetch|connect|timed? ?out/i.test(message)) {
    return "Could not reach the update service. Check your connection and try again.";
  }
  return "Misty could not check for updates. Please try again.";
}
