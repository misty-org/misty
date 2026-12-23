// Keep the Settings editor, saved values and host-facing form on the same
// conservative subset of Git names. A slash never becomes a folder separator.
export function isSimpleBranch(branch: string) {
  return (
    /^[A-Za-z0-9_][A-Za-z0-9_.-]{0,100}$/.test(branch) &&
    !branch.includes("..") &&
    !branch.endsWith(".") &&
    !branch.endsWith(".lock")
  );
}

export function worktreePrefix(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  if (!trimmed) return "";
  // Leave room for the slash and at least one character of the branch name.
  const prefix = trimmed.replace(/\/$/, "");
  return prefix.length <= 99 && prefix.split("/").every(isSimpleBranch) ? prefix : null;
}
