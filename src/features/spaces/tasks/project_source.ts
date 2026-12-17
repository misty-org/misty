// Keep private credentials off the wire even on invalid input. The authoritative
// parser in agent_channel_repository.go enforces these rules again on save.
export function shareableRemote(raw: string): boolean {
  const value = raw.trim();
  if (!value || value.startsWith("-") || value.includes("::") || /[\s\\%?#]/.test(value))
    return false;
  if (!value.includes("://")) {
    const match = /^(?:[a-z0-9._~-]+@)?([a-z0-9][a-z0-9.-]+):(.+)$/i.exec(value);
    const path = match?.[2]?.replace(/^\/+|\/+$/g, "").replace(/^~\//, "");
    return !!path && !path.startsWith("-");
  }
  const parsed =
    /^(https|ssh):\/\/(?:([a-z0-9._~-]+)@)?([a-z0-9][a-z0-9.-]*)(?::\d+)?\/(.+)$/i.exec(value);
  if (!parsed || (parsed[2] && parsed[1]?.toLowerCase() !== "ssh")) return false;
  const path = parsed[4]?.replace(/^\/+|\/+$/g, "");
  return !!path && !path.startsWith("-");
}

export function normalizeGithubRepo(raw: string): { url: string; suggestedName: string } | null {
  const cleaned = raw
    .trim()
    .replace(/^https?:\/\/github\.com\//i, "")
    .replace(/^git@github\.com:/i, "")
    .replace(/^\/+|\/+$/g, "")
    .replace(/\.git$/i, "");
  const parts = cleaned.split("/").filter(Boolean);
  if (
    parts.length !== 2 ||
    parts.some((part) => !/^[a-z0-9_.-]+$/i.test(part) || /^\.{1,2}$/.test(part))
  )
    return null;
  return {
    url: `https://github.com/${parts[0]}/${parts[1]}.git`,
    suggestedName: parts[1],
  };
}

// This only offers the read-only provider action. The native command validates
// the complete owner, host and path and pins every returned item to that repo.
export function trackerProvider(raw?: string) {
  const remote = raw?.trim();
  if (!remote || !shareableRemote(remote)) return null;
  const host =
    /^(?:(?:https:\/\/|ssh:\/\/git@)(github\.com|gitlab\.com)\/|git@(github\.com|gitlab\.com):)([^/]+\/.+)$/i.exec(
      remote,
    );
  if (!host) return null;
  return (host[1] ?? host[2])?.toLowerCase() === "github.com" ? "GitHub" : "GitLab";
}
