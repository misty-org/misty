import { shareableRemote } from "@misty/work/tasks/project_source";
import { repoWebUrl, shortRepoName } from "./project_repository_store";

export type ReviewRemote = { webUrl: string; repoLabel: string; defaultBranch: string };

// A workspace may have no linked Project, or may be a fork. Resolve its
// own origin on demand and never display raw CLI errors or credential URLs.
export function reviewRemote(raw: string, defaultBranch: string): ReviewRemote | null {
  if (!shareableRemote(raw)) return null;
  const url = repoWebUrl(raw.trim().replace(/^ssh:\/\/(?:git@)?([^/:]+)\//i, "git@$1:"));
  if (!url) return null;
  try {
    const { hostname, pathname } = new URL(url);
    if (
      !/(^|\.)(github|gitlab)\./i.test(hostname) ||
      pathname.split("/").filter(Boolean).length < 2
    )
      return null;
    return { webUrl: url, repoLabel: shortRepoName(url), defaultBranch };
  } catch {
    return null;
  }
}
