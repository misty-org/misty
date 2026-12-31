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
  const [owner, name] = parts;
  if (
    !owner ||
    !name ||
    parts.length !== 2 ||
    parts.some((part) => !/^[a-z0-9_.-]+$/i.test(part) || /^\.{1,2}$/.test(part))
  )
    return null;
  return {
    url: `https://github.com/${owner}/${name}.git`,
    suggestedName: name,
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

export function shortRepoName(url: string | undefined): string {
  if (!url) return "";
  const cleaned = url
    .trim()
    .replace(/\/+$/, "")
    .replace(/\.git$/i, "");
  const match = cleaned.match(/[:/]([^/:]+\/[^/:]+)$/);
  return match?.[1] ?? cleaned;
}

export function repoWebUrl(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (/^https?:\/\//i.test(trimmed)) return trimmed.replace(/\.git$/i, "");
  const ssh = /^git@([^:]+):(.+?)(?:\.git)?$/i.exec(trimmed);
  if (ssh) return `https://${ssh[1]}/${ssh[2]}`;
  return null;
}

/** What a team's repository is, from what a person typed, and why it can't be used. */
export function typedRepository(
  kind: "github" | "url",
  typed: string,
): { url: string; name: string; problem?: string } {
  const found = kind === "github" ? normalizeGithubRepo(typed) : null;
  const url = kind === "github" ? (found?.url ?? "") : typed.trim();
  return {
    url,
    name: found?.suggestedName ?? shortRepoName(url).split("/").pop() ?? "",
    problem:
      kind === "github" && !found
        ? "Enter a GitHub repository as owner/repo."
        : url && !shareableRemote(url)
          ? "Enter an HTTPS or SSH remote without credentials or query parameters."
          : undefined,
  };
}

/** A team's key as it is typed: up to five capital letters and numbers. */
export const typedTeamKey = (typed: string) => typed.toUpperCase().replace(/[^A-Z0-9]/g, "");

/**
 * Canonical lowercase `<host>/<owner>/<repo>` key for matching a local git remote against a Space
 * Project or Team repository across HTTPS, SSH, and GitHub shorthand inputs.
 */
export function canonicalRepoKey(raw: string | undefined): string {
  const value = raw?.trim() ?? "";
  if (!value) return "";
  const cleaned = value.replace(/\/+$/, "").replace(/\.git$/i, "");
  if (!cleaned.includes("://")) {
    const scp = /^(?:[^@\s]+@)?([a-z0-9][a-z0-9.-]+):(.+)$/i.exec(cleaned);
    if (scp) {
      const host = scp[1]!.toLowerCase();
      const path = scp[2]!.replace(/^\/+|\/+$/g, "").toLowerCase();
      return path ? `${host}/${path}` : "";
    }
    const gh = normalizeGithubRepo(cleaned);
    if (gh) return canonicalRepoKey(gh.url);
    return "";
  }
  try {
    const parsed = new URL(cleaned);
    const host = parsed.hostname.toLowerCase();
    const path = parsed.pathname.replace(/^\/+|\/+$/g, "").toLowerCase();
    return host && path ? `${host}/${path}` : "";
  } catch {
    return "";
  }
}
