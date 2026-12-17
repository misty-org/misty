// Mirror the encrypted draft check in src-tauri/src/agents/local_drafts.rs.
// Do not log, reflect or resolve matches. This is a guard against accidental
// inclusion of common credential formats, not a substitute for user review.
export function containsReviewCredential(text: string) {
  return (
    /(?:^|[^\w])(?:sk-(?:proj-)?|gh[pousr]_|github_pat_|glpat-|xox[baprs]-|AKIA|ASIA)[a-z0-9_-]{12,}/i.test(
      text,
    ) ||
    /(?:^|[^\w])(?:bearer|basic)\s+[\w.+/=-]{8,}/i.test(text) ||
    /(?:password|passwd|client[_-]?secret|api[_-]?key|auth[_-]?token|access[_-]?token|refresh[_-]?token|authorization|session[_-]?cookie)["']?\s*[:=]\s*\S+/i.test(
      text,
    ) ||
    /-----BEGIN[\w\s]*PRIVATE\sKEY-----/i.test(text) ||
    /(?:^|[^\w+.-])[a-z][a-z0-9+.-]*:\/\/[^/\s@]+:[^/\s@]+@/i.test(text) ||
    /(?:^|[^\w])eyJ[\w-]{6,}\.[\w-]{6,}\.[\w-]{12,}/i.test(text)
  );
}
