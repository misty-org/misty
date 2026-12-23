export function inviteToken(text: string): string {
  const trimmed = text.trim();
  const fromPath = /\/invite\/([^/?#\s]+)/.exec(trimmed)?.[1];
  if (fromPath) return decodeURIComponent(fromPath);
  return /^[A-Za-z0-9_-]{16,}$/.test(trimmed) ? trimmed : "";
}
