import type { ComponentProps } from "react";
import { ToolSuspense, lazyTool } from "@misty-ui/desktop";
import { repoWebUrl } from "./projectRepositoryStore";
import type { ProjectRepoSurface } from "./ProjectRepositoryViews";

export function forgeUrl(raw: string, surface: ProjectRepoSurface) {
  const root = repoWebUrl(raw);
  if (!root) return null;
  try {
    const url = new URL(root);
    if ((url.protocol !== "https:" && url.protocol !== "http:") || url.username || url.password)
      return null;
    const gitlab = url.hostname === "gitlab.com" || url.hostname.startsWith("gitlab.");
    if (gitlab || url.hostname === "github.com") {
      const tab = surface === "prs" ? (gitlab ? "merge_requests" : "pulls") : surface;
      url.pathname = url.pathname.replace(/\/+$/, "") + (gitlab ? "/-/" : "/") + tab;
    }
    return url.href;
  } catch {
    return null;
  }
}

const Views = lazyTool(async () => ({
  default: (await import("./ProjectRepositoryViews")).ProjectRepositoryViews,
}));

export function ProjectRepositorySurface(props: ComponentProps<typeof Views>) {
  return (
    <ToolSuspense label="Loading the repository" what="the repository">
      <Views {...props} />
    </ToolSuspense>
  );
}
