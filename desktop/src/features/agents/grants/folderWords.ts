export const folderName = (path: string) => {
  const trimmed = path.replace(/[\\/]+$/, "");
  return trimmed.split(/[\\/]/).pop() || trimmed || path;
};

/** What Misty said went wrong, or the fallback when it said nothing. */
export const messageOf = (cause: unknown, fallback: string) =>
  (cause instanceof Error ? cause.message : typeof cause === "string" ? cause : "").trim() ||
  fallback;
